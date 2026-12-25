use super::*;
use axum::{
    body::{to_bytes, Body},
    http::{Method, Request, StatusCode},
};
use tower::ServiceExt;
use wavedot_plugin_api::{async_trait, Context, Field, Manifest, Page, Query as Browse, Stream};

struct Fake(&'static str, u32);
#[async_trait]
impl Plugin for Fake {
    fn locales(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("ru", r#"{"choice.language.en":"Английский"}"#),
            ("xx", "invalid"),
        ]
    }

    fn manifest(&self) -> Manifest {
        Manifest {
            search: true,
            lyrics: true,
            section: Some("Records"),
            api: self.1,
            fields: vec![
                Field::new("token", "API key").secret(),
                Field::new("language", "Language").choices(&["en", "ru"]),
            ],
            ..Manifest::new(self.0, "Music", "1")
        }
    }
    async fn load(&self, ctx: &Context) -> Result<()> {
        anyhow::ensure!(ctx.setting("token")? == "test-secret");
        Ok(())
    }
    async fn list(&self, ctx: &Context, _: Browse<'_>, _: Option<&str>) -> Result<Page> {
        assert_eq!(ctx.setting("language")?, "en");
        let mut t = Track::new("7", "Seven", "Band");
        t.id.source = "device".into();
        t.cover = Some("https://example.test/a?token=private".into());
        Ok(Page::new([t]))
    }
    async fn lyrics(&self, _: &Context, _: &Track) -> Result<Option<String>> {
        Ok(Some("Lyrics".into()))
    }
    async fn resolve(&self, _: &Context, _: &str) -> Result<Stream> {
        Stream::remote("https://example.test/media?token=signed")
    }
}

async fn call(
    r: &Router,
    method: Method,
    path: &str,
    body: Body,
    range: Option<&str>,
) -> (StatusCode, Vec<u8>) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json");
    if let Some(value) = range {
        req = req.header("range", value);
    }
    let res = r.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    (status, bytes.to_vec())
}

async fn api(r: &Router, path: &str, p: Value) -> Value {
    let method = if p.is_null() {
        Method::GET
    } else {
        Method::POST
    };
    let (status, result) = call(
        r,
        method,
        &format!("/session/{path}"),
        Body::from(p.to_string()),
        None,
    )
    .await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&result));
    serde_json::from_slice(&result).unwrap()
}

#[tokio::test]
async fn plugin_contract_and_isolation() {
    let root = tempfile::tempdir().unwrap();
    let plugins = || {
        vec![
            Box::new(Fake("valid", 1)) as Box<dyn Plugin>,
            Box::new(Fake("other", 1)),
            Box::new(Fake("valid", 1)),
            Box::new(Fake("../bad", 1)),
            Box::new(Fake("incompatible", 2)),
        ]
    };
    let app = router(root.path().into(), plugins(), "session")
        .await
        .unwrap();
    let before = api(&app, "state", Value::Null).await;
    assert_eq!(before["plugins"].as_array().unwrap().len(), 3);
    assert_eq!(before["plugins"][0]["status"], "Unsupported API");
    let setup = |token: &str| json!({"source":"valid","enabled":true,"values":{"language":"en","token":token}});
    assert_eq!(
        api(&app, "settings", setup("wrong")).await["status"],
        "Connection failed"
    );
    let e = api(&app, "settings", setup("test-secret")).await;
    assert_eq!(e["status"], "Ready");
    assert_eq!(e["locales"]["ru"]["choice.language.en"], "Английский");
    assert!(e["locales"].get("xx").is_none());
    assert_eq!(e["values"]["language"], "en");
    assert!(!e.to_string().contains("test-secret"));
    assert_eq!(
        api(&app, "state", Value::Null).await["plugins"][1]["status"],
        "Setup required"
    );
    let result = api(
        &app,
        "list",
        json!({"source":"valid","kind":"search","term":"x"}),
    )
    .await;
    let track = &result["tracks"][0];
    assert_eq!(track["source"], "valid");
    assert!(track["cover"].is_null());
    assert_eq!(api(&app, "lyrics", track.clone()).await["text"], "Lyrics");
    let ticket = api(&app, "resolve", track.clone()).await;
    assert!(!ticket.to_string().contains("signed"));
    api(&app, "change", json!({"op":"favorite","track":track})).await;
    api(&app, "settings", json!({"source":"valid","enabled":false})).await;
    assert_eq!(
        call(
            &app,
            Method::GET,
            &format!("/session/{}", ticket["stream"].as_str().unwrap()),
            Body::empty(),
            None
        )
        .await
        .0,
        404
    );
    assert_eq!(
        call(
            &app,
            Method::POST,
            "/session/resolve",
            Body::from(track.to_string()),
            None
        )
        .await
        .0,
        400
    );
    assert!(api(&app, "lyrics", track.clone()).await["text"].is_null());
    let saved = std::fs::read_to_string(root.path().join("library.json")).unwrap();
    assert!(!saved.contains("test-secret"));
    let restarted = router(root.path().into(), plugins(), "session")
        .await
        .unwrap();
    let data = api(&restarted, "state", Value::Null).await;
    assert_eq!(data["plugins"][2]["values"]["language"], "en");
    assert_eq!(data["plugins"][2]["enabled"], false);
    assert_eq!(data["library"]["favorites"][0], *track);
    let bare = router(root.path().into(), vec![], "session").await.unwrap();
    assert_eq!(
        api(&bare, "state", Value::Null).await["library"]["favorites"][0],
        *track
    );
}

#[tokio::test]
async fn local_only_player_upload_play_seek_and_restore() {
    let root = tempfile::tempdir().unwrap();
    let app = router(root.path().into(), vec![], "session").await.unwrap();
    assert_eq!(
        call(&app, Method::GET, "/state", Body::empty(), None)
            .await
            .0,
        404
    );
    for path in [
        "index.html",
        "style.css",
        "wave.svg",
        "login.js",
        "i18n.js",
        "picker.js",
        "colors.js",
        "preferences.js",
        "modules.js",
        "sources.js",
        "screens.js",
        "en.json",
        "ru.json",
        "app.js",
        "player.js",
        "station.js",
        "icons.js",
        "mark.svg",
    ] {
        let (status, asset) = call(
            &app,
            Method::GET,
            &format!("/session/{path}"),
            Body::empty(),
            None,
        )
        .await;
        assert_eq!(status, 200);
        assert!(asset.len() > 100);
    }
    for (name, status) in [
        ("../bad.mp3", 400),
        ("x.json", 400),
        ("Artist%20-%20Song.mp3", 200),
        ("Artist%20-%20Song.mp3", 400),
    ] {
        assert_eq!(
            call(
                &app,
                Method::POST,
                &format!("/session/files?name={name}"),
                Body::from("0123456789"),
                None
            )
            .await
            .0,
            status
        );
    }
    let track = &api(&app, "state", Value::Null).await["device"][0];
    assert_eq!(track["artist"], "Artist");
    assert_eq!(track["title"], "Song");
    let result = api(
        &app,
        "change",
        json!({"op":"play","tracks":[track],"index":0}),
    )
    .await;
    assert_eq!(result["play"], true);
    api(
        &app,
        "change",
        json!({"op":"progress","id":track,"position":31}),
    )
    .await;
    let created = api(&app, "change", json!({"op":"create","name":"Mix"})).await;
    let playlist = created["library"]["playlists"][0]["id"].clone();
    api(
        &app,
        "change",
        json!({"op":"add","playlist":playlist,"track":track}),
    )
    .await;
    let response = api(&app, "resolve", track.clone()).await;
    let media = format!("/session/{}", response["stream"].as_str().unwrap());
    for (range, status, bytes) in [
        (None, 200, "0123456789"),
        (Some("bytes=2-5"), 206, "2345"),
        (Some("bytes=-2"), 206, "89"),
        (Some("bytes=10-"), 416, ""),
    ] {
        let (code, data) = call(&app, Method::GET, &media, Body::empty(), range).await;
        assert_eq!(code, status);
        assert_eq!(data, bytes.as_bytes());
    }
    let restored = Snapshot::read(root.path()).await.unwrap();
    assert_eq!(restored.library.playlists[0].title, "Mix");
    assert_eq!(restored.library.playlists[0].tracks.len(), 1);
    assert_eq!(restored.library.queue.position, 31);
}

#[test]
fn stream_schemes_and_artwork() {
    assert!(Stream::remote("file:///etc/hosts").is_err());
    assert!(Stream::remote("https://x:y@example.test").is_err());
    assert!(registry::public_art("https://example.test/cover.jpg"));
    assert!(!registry::public_art(
        "https://example.test/cover.jpg?key=secret"
    ));
}

#[tokio::test]
async fn resolving_across_a_configuration_change_drops_the_old_stream() {
    use tokio::sync::Notify;
    struct Delayed(Arc<Notify>, Arc<Notify>);
    #[async_trait]
    impl Plugin for Delayed {
        fn manifest(&self) -> Manifest {
            Manifest::new("slow", "Slow", "1")
        }

        async fn resolve(&self, _: &Context, _: &str) -> Result<Stream> {
            self.0.notify_one();
            self.1.notified().await;
            Stream::remote("https://example.test/old")
        }
    }
    let root = tempfile::tempdir().unwrap();
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let plugin = Delayed(started.clone(), release.clone());
    let app = router(root.path().into(), vec![Box::new(plugin)], "session")
        .await
        .unwrap();
    let copy = app.clone();
    let pending = tokio::spawn(async move {
        call(
            &copy,
            Method::POST,
            "/session/resolve",
            Body::from(json!({"source":"slow","key":"1"}).to_string()),
            None,
        )
        .await
    });
    tokio::time::timeout(Duration::from_secs(2), started.notified())
        .await
        .unwrap();
    for enabled in [false, true] {
        api(&app, "settings", json!({"source":"slow","enabled":enabled})).await;
    }
    release.notify_one();
    assert_eq!(pending.await.unwrap().0, StatusCode::BAD_REQUEST);
}

#[derive(Default)]
struct DeviceProvider {
    verification: Option<(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>)>,
}
#[async_trait]
impl Plugin for DeviceProvider {
    fn manifest(&self) -> Manifest {
        Manifest {
            device_login: Some(wavedot_plugin_api::DeviceLogin {
                field: "key",
                verification_url: "https://example.test/verify",
            }),
            fields: vec![
                Field::new("key", "Key").secret(),
                Field::new("quality", "Quality").choices(&["hq"]),
            ],
            ..Manifest::new("test-login", "Test login", "1")
        }
    }

    async fn start_login(&self, _: &Context, _: &str) -> Result<wavedot_plugin_api::DeviceCode> {
        Ok(wavedot_plugin_api::DeviceCode {
            device_code: "device-private".into(),
            user_code: "123-456".into(),
            interval: 1,
            expires_in: 30,
        })
    }

    async fn poll_login(&self, _: &Context, code: &str) -> Result<wavedot_plugin_api::LoginResult> {
        assert_eq!(code, "device-private");
        Ok(wavedot_plugin_api::LoginResult::Authorized {
            token: "private-token".into(),
            account: "Alice".into(),
        })
    }

    async fn load(&self, ctx: &Context) -> Result<()> {
        anyhow::ensure!(ctx.setting("key")? == "private-token");
        if let Some((started, release)) = &self.verification {
            started.notify_one();
            release.notified().await;
        }
        Ok(())
    }
}

#[tokio::test]
async fn device_login_cancel_restore_and_sign_out() {
    let dir = tempfile::tempdir().unwrap();
    let start = || {
        router(
            dir.path().into(),
            vec![Box::new(DeviceProvider::default())],
            "session",
        )
    };
    let app = start().await.unwrap();
    let source = json!({"source":"test-login"});
    let first = api(&app, "login/start", source.clone()).await;
    assert!(!first.to_string().contains("device-private"));
    assert_eq!(first["user_code"], "123-456");
    let attempt = json!({"source":"test-login","id":first["id"]});
    assert!(api(&app, "login/poll", attempt.clone()).await["retry_ms"].is_number());
    api(&app, "login/cancel", attempt.clone()).await;
    assert_eq!(
        call(
            &app,
            Method::POST,
            "/session/login/poll",
            Body::from(attempt.to_string()),
            None
        )
        .await
        .0,
        400
    );

    let second = api(&app, "login/start", source.clone()).await;
    let settings = json!({"source":"test-login","enabled":true,"values":{"quality":"hq"}});
    api(&app, "settings", settings).await;
    let stale = json!({"source":"test-login","id":second["id"]});
    assert_eq!(
        call(
            &app,
            Method::POST,
            "/session/login/poll",
            Body::from(stale.to_string()),
            None
        )
        .await
        .0,
        400
    );

    for remember in [false, true] {
        let session = api(&app, "login/start", source.clone()).await;
        tokio::time::sleep(Duration::from_millis(1010)).await;
        let result = api(
            &app,
            "login/poll",
            json!({"source":"test-login","id":session["id"],"remember":remember}),
        )
        .await;
        assert_eq!(result["plugin"]["account"], "Alice");
        assert_eq!(result["plugin"]["status"], "Ready");
        assert!(!result.to_string().contains("private-token"));
        let restarted = start().await.unwrap();
        let data = api(&restarted, "state", Value::Null).await;
        assert!(!data.to_string().contains("private-token"));
        assert_eq!(
            data["plugins"][0]["status"],
            if remember { "Ready" } else { "Setup required" }
        );
        assert!(!std::fs::read_to_string(dir.path().join("library.json"))
            .unwrap()
            .contains("private-token"));
    }
    let signed_out = api(
        &app,
        "settings",
        json!({"source":"test-login","enabled":true,"sign_out":true}),
    )
    .await;
    assert!(signed_out["account"].is_null());
    assert_eq!(signed_out["values"]["quality"], "hq");
    let restarted = start().await.unwrap();
    assert_eq!(
        api(&restarted, "state", Value::Null).await["plugins"][0]["status"],
        "Setup required"
    );
    assert!(!dir.path().join("test-login.session").exists());
}

#[tokio::test]
async fn cancellation_during_account_verification_discards_token() {
    use tokio::sync::Notify;
    let dir = tempfile::tempdir().unwrap();
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let plugin = DeviceProvider {
        verification: Some((started.clone(), release.clone())),
    };
    let app = router(dir.path().into(), vec![Box::new(plugin)], "session")
        .await
        .unwrap();
    let code = api(&app, "login/start", json!({"source":"test-login"})).await;
    let attempt = json!({"source":"test-login","id":code["id"],"remember":true});
    tokio::time::sleep(Duration::from_millis(1010)).await;
    let body = Body::from(attempt.to_string());
    let copy = app.clone();
    let pending =
        tokio::spawn(
            async move { call(&copy, Method::POST, "/session/login/poll", body, None).await },
        );
    tokio::time::timeout(Duration::from_secs(2), started.notified())
        .await
        .unwrap();
    api(&app, "login/cancel", attempt).await;
    release.notify_one();
    assert_eq!(pending.await.unwrap().0, StatusCode::BAD_REQUEST);
    assert!(!dir.path().join("test-login.session").exists());
    assert!(api(&app, "state", Value::Null).await["plugins"][0]["account"].is_null());
}

struct StationProvider(Arc<Mutex<Vec<String>>>);
struct Mix(Arc<Mutex<Vec<String>>>, u64);

#[async_trait]
impl Plugin for StationProvider {
    fn manifest(&self) -> Manifest {
        Manifest {
            station: Some("Personal station"),
            ..Manifest::new("mix", "Test provider", "1")
        }
    }

    fn station(&self, recent: &[Track]) -> Result<Box<dyn wavedot_plugin_api::Station>> {
        assert!(recent.iter().all(|t| t.id.source == "mix"));
        Ok(Box::new(Mix(self.0.clone(), 0)))
    }
}

#[async_trait]
impl wavedot_plugin_api::Station for Mix {
    async fn next(&mut self, _: &Context) -> Result<Vec<Track>> {
        self.1 += 1;
        let mut track = Track::new(self.1.to_string(), "New", "Artist");
        track.id.source = "device".into();
        track.cover = Some("https://example.test/cover?secret=1".into());
        Ok(vec![track, Track::new("", "", "")])
    }
    async fn feedback(
        &mut self,
        _: &Context,
        key: &str,
        event: wavedot_plugin_api::PlaybackEvent,
        seconds: u64,
    ) -> Result<()> {
        self.0
            .lock()
            .await
            .push(format!("{key}:{event:?}:{seconds}"));
        Ok(())
    }
}

#[tokio::test]
async fn station_batches_feedback_and_disable() {
    let dir = tempfile::tempdir().unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let app = router(
        dir.path().into(),
        vec![Box::new(StationProvider(events.clone()))],
        "session",
    )
    .await
    .unwrap();
    let first = api(&app, "station/next", json!({"source":"mix"})).await;
    assert_eq!(first["tracks"].as_array().unwrap().len(), 1);
    let track = &first["tracks"][0];
    assert_eq!(track["source"], "mix");
    assert_eq!(track["key"], "1");
    assert!(track["cover"].is_null());
    let session = &first["session"];
    let next = json!({"source":"mix","session":session});
    let more = api(&app, "station/next", next.clone()).await;
    assert_eq!(more["tracks"][0]["key"], "2");
    let feedback =
        json!({"source":"mix","session":session,"key":"1","event":"skipped","seconds":15});
    api(&app, "station/feedback", feedback.clone()).await;
    assert_eq!(*events.lock().await, vec!["1:Skipped:15"]);
    api(&app, "settings", json!({"source":"mix","enabled":false})).await;
    api(&app, "settings", json!({"source":"mix","enabled":true})).await;
    for (path, body) in [("station/next", next), ("station/feedback", feedback)] {
        assert_eq!(
            call(
                &app,
                Method::POST,
                &format!("/session/{path}"),
                Body::from(body.to_string()),
                None
            )
            .await
            .0,
            400
        );
    }
}

fn module_fixture(id: &str, url: &str) -> Vec<u8> {
    let manifest=json!({"api":1,"id":id,"name":"Radio","description":"Example","version":"1","hosts":["music.example.org"],"search":true,"live":true,"panels":[{"id":"chill","slot":"player","label":"Chill"}]}).to_string();
    let tracks = json!([{"key":"sample","title":"Sample"}]).to_string();
    wat::parse_str(format!(
        r#"(module
        (memory (export "memory") 1)
        (data (i32.const 0) {manifest:?})
        (data (i32.const 512) {tracks:?})
        (data (i32.const 1024) {url:?})
        (func (export "buffer") (result i32) i32.const 2048)
        (func (export "wavedot") (param i32 i32 i32) (result i64)
          local.get 0 i32.eqz if i64.const {} return end
          local.get 0 i32.const 3 i32.eq if i64.const {} return end
          i64.const {}))"#,
        manifest.len(),
        (1024u64 << 32) + url.len() as u64,
        (512u64 << 32) + tracks.len() as u64
    ))
    .unwrap()
}

async fn inspect_module(app: &Router, bytes: Vec<u8>) -> Value {
    let (status, data) = call(
        app,
        Method::POST,
        "/session/plugins/inspect",
        bytes.into(),
        None,
    )
    .await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&data));
    serde_json::from_slice(&data).unwrap()
}

#[tokio::test]
async fn install_update_disable_restore_remove_source() {
    let dir = tempfile::tempdir().unwrap();
    let start = || router(dir.path().into(), vec![], "session");
    let app = start().await.unwrap();
    let id = "wasm-radio";
    let source = json!({"id":id});
    let package = module_fixture(id, "https://music.example.org/test.mp3");
    let preview = inspect_module(&app, package.clone()).await;
    assert_eq!(preview["plugin"]["id"], id);
    assert!(preview["previous"].is_null());
    assert_eq!(api(&app, "state", Value::Null).await["plugins"], json!([]));
    let approve = json!({"id":preview["id"]});
    let added = api(&app, "plugins/install", approve.clone()).await;
    assert_eq!(added["manifest"]["section"], "Radio");
    assert_eq!(
        call(
            &app,
            Method::POST,
            "/session/plugins/install",
            approve.to_string().into(),
            None
        )
        .await
        .0,
        400
    );
    let list = api(
        &app,
        "list",
        json!({"source":id,"kind":"search","term":"Sample"}),
    )
    .await;
    assert_eq!(list["tracks"][0]["source"], id);
    let panel = api(
        &app,
        "list",
        json!({"source":id,"kind":"panel","term":"chill"}),
    )
    .await;
    assert_eq!(panel["tracks"][0]["key"], "sample");
    assert_eq!(
        call(
            &app,
            Method::POST,
            "/session/list",
            json!({"source":id,"kind":"panel","term":"missing"})
                .to_string()
                .into(),
            None
        )
        .await
        .0,
        400
    );
    let media = json!({"source":id,"key":"sample"});
    let ticket = api(&app, "resolve", media.clone()).await;
    let settings = json!({"source":id,"enabled":false});
    api(&app, "settings", settings).await;
    let path = format!("/session/{}", ticket["stream"].as_str().unwrap());
    assert_eq!(
        call(&app, Method::GET, &path, Body::empty(), None).await.0,
        404
    );
    let app = start().await.unwrap();
    assert_eq!(
        api(&app, "state", Value::Null).await["plugins"][0]["enabled"],
        false
    );
    let update = inspect_module(&app, module_fixture(id, "https://other.example.org/music")).await;
    assert_eq!(update["previous"]["id"], id);
    let result = api(&app, "plugins/install", json!({"id":update["id"]})).await;
    assert_eq!(result["enabled"], false);
    api(&app, "settings", json!({"source":id,"enabled":true})).await;
    assert_eq!(
        call(
            &app,
            Method::POST,
            "/session/resolve",
            media.to_string().into(),
            None
        )
        .await
        .0,
        400
    );
    let path = dir
        .path()
        .join("modules")
        .join(format!("{}.wasm", update["sha256"].as_str().unwrap()));
    tokio::fs::write(&path, package).await.unwrap();
    assert_eq!(
        api(&start().await.unwrap(), "state", Value::Null).await["plugins"],
        json!([])
    );
    api(&app, "plugins/remove", source).await;
    assert!(!path.exists());
    assert_eq!(
        api(&start().await.unwrap(), "state", Value::Null).await["plugins"],
        json!([])
    );
}

#[tokio::test]
async fn reject_broken_modules_and_protect_builtins() {
    let dir = tempfile::tempdir().unwrap();
    let app = router(
        dir.path().into(),
        vec![Box::new(Fake("wasm-test", 1))],
        "session",
    )
    .await
    .unwrap();
    let spin = wat::parse_str(
        r#"(module (memory (export "memory") 1)
        (func (export "buffer") (result i32) i32.const 0)
        (func (export "wavedot") (param i32 i32 i32) (result i64)
            (loop br 0) i64.const 0))"#,
    )
    .unwrap();
    for bytes in [
        vec![0; 4],
        module_fixture("wasm-test", ""),
        module_fixture("device", ""),
        spin,
    ] {
        assert_eq!(
            call(
                &app,
                Method::POST,
                "/session/plugins/inspect",
                bytes.into(),
                None
            )
            .await
            .0,
            400
        );
    }
    assert_eq!(
        call(
            &app,
            Method::POST,
            "/session/plugins/inspect",
            vec![0; 1024 * 1024 + 1].into(),
            None
        )
        .await
        .0,
        413
    );
    assert_eq!(
        call(
            &app,
            Method::POST,
            "/session/plugins/remove",
            json!({"id":"wasm-test"}).to_string().into(),
            None
        )
        .await
        .0,
        400
    );
}

struct Ranker;

#[async_trait]
impl Plugin for Ranker {
    fn manifest(&self) -> Manifest {
        Manifest {
            station: Some("Mix"),
            ..Manifest::new("ranker", "Ranker", "1")
        }
    }
    fn mix_scope(&self, _: &Context) -> Option<wavedot_plugin_api::MixScope> {
        Some(wavedot_plugin_api::MixScope::Library)
    }
    async fn recommend(
        &self,
        _: &Context,
        input: wavedot_plugin_api::MixInput<'_>,
    ) -> Result<Vec<MediaId>> {
        let mut order = vec![MediaId {
            source: "invalid".into(),
            key: "not-a-candidate".into(),
        }];
        if let Some(t) = input
            .candidates
            .iter()
            .find(|t| !input.recent.iter().any(|r| r.id == t.id))
        {
            order.extend([t.id.clone(), t.id.clone()]);
        }
        Ok(order)
    }
}

#[tokio::test]
async fn mixes_retain_origin_and_rotate_between_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let start = || router(dir.path().into(), vec![Box::new(Ranker)], "session");
    let app = start().await.unwrap();
    for file in ["First.mp3", "Second.mp3"] {
        std::fs::write(dir.path().join("music").join(file), b"audio").unwrap();
    }
    let request = json!({"source":"ranker"});
    let first = api(&app, "station/next", request.clone()).await;
    assert_eq!(first["tracks"].as_array().unwrap().len(), 1);
    assert_eq!(first["tracks"][0]["source"], "device");
    assert_eq!(first["tracks"][0]["title"], "First");
    drop(app);
    let restored = start().await.unwrap();
    let second = api(&restored, "station/next", request.clone()).await;
    assert_eq!(second["tracks"][0]["title"], "Second");
    api(&restored, "change", json!({"op":"clear_history"})).await;
    api(
        &restored,
        "change",
        json!({"op":"options","options":{"no_history":true}}),
    )
    .await;
    let private = api(&restored, "station/next", request).await;
    assert_eq!(private["tracks"][0]["title"], "First");
    assert!(Snapshot::read(dir.path()).await.unwrap().waves.is_empty());
}

struct Discovery;

#[async_trait]
impl Plugin for Discovery {
    fn manifest(&self) -> Manifest {
        Manifest {
            station: Some("Mix"),
            ..Manifest::new("discover", "Discovery", "1")
        }
    }
    fn mix_scope(&self, _: &Context) -> Option<wavedot_plugin_api::MixScope> {
        Some(wavedot_plugin_api::MixScope::Discovery)
    }
    async fn recommend(
        &self,
        _: &Context,
        input: wavedot_plugin_api::MixInput<'_>,
    ) -> Result<Vec<MediaId>> {
        Ok(input.candidates[input.library_count..]
            .iter()
            .filter(|t| !input.recent.iter().any(|r| r.id == t.id))
            .map(|t| t.id.clone())
            .collect())
    }
}

struct Catalog;
#[async_trait]
impl Plugin for Catalog {
    fn manifest(&self) -> Manifest {
        Manifest {
            discovery: true,
            section: Some("Tracks"),
            ..Manifest::new("catalog", "Catalog", "1")
        }
    }
    async fn list(&self, _: &Context, _: Browse<'_>, cursor: Option<&str>) -> Result<Page> {
        let key = cursor.unwrap_or("saved");
        let mut page = Page::new([Track::new(key, key, "Artist")]);
        if key == "saved" {
            page.next = Some("fresh".into());
        }
        Ok(page)
    }
}

#[tokio::test]
async fn discovery_skips_saved_pages_and_stops_when_exhausted() {
    let dir = tempfile::tempdir().unwrap();
    let start = || {
        router(
            dir.path().into(),
            vec![Box::new(Catalog), Box::new(Discovery)],
            "session",
        )
    };
    let app = start().await.unwrap();
    let request = json!({"source":"discover"});
    api(&app,"change",json!({"op":"favorite","track":{"source":"catalog","key":"saved","artist":"Artist","title":"saved"}})).await;
    let first = api(&app, "station/next", request.clone()).await;
    assert_eq!(first["tracks"][0]["key"], "fresh");
    drop(app);
    let restored = start().await.unwrap();
    for message in [
        "No new tracks in this catalog batch.",
        "Discovery catalog unavailable.",
    ] {
        let (status, body) = call(
            &restored,
            Method::POST,
            "/session/station/next",
            request.to_string().into(),
            None,
        )
        .await;
        assert_eq!(status, 400);
        assert_eq!(body, message.as_bytes());
        api(
            &restored,
            "settings",
            json!({"source":"catalog","enabled":false}),
        )
        .await;
    }
}

fn wav(seconds: u32) -> Vec<u8> {
    let samples = 8000 * seconds;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + samples).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(8000u32.to_le_bytes());
    bytes.extend(8000u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(8u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(samples.to_le_bytes());
    bytes.extend(std::iter::repeat_n(128u8, samples as usize));
    bytes
}

fn png(seed: u8) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
    bytes.extend([seed; 32]);
    bytes
}

fn tagged_wav(dir: &std::path::Path) -> Vec<u8> {
    use lofty::{
        config::WriteOptions,
        picture::{MimeType, Picture, PictureType},
        tag::{Accessor, Tag, TagExt, TagType},
    };
    let path = dir.join("source.wav");
    std::fs::write(&path, wav(2)).unwrap();
    let mut tag = Tag::new(TagType::Id3v2);
    tag.set_title("  Tagged   Title ".into());
    tag.set_artist("Singer".into());
    tag.set_album("Record".into());
    tag.push_picture(
        Picture::unchecked(png(7))
            .pic_type(PictureType::CoverFront)
            .mime_type(MimeType::Png)
            .build(),
    );
    tag.save_to_path(&path, WriteOptions::default()).unwrap();
    std::fs::read(path).unwrap()
}

#[tokio::test]
async fn device_tracks_use_tags_duration_and_embedded_covers() {
    let root = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let app = router(root.path().into(), vec![], "session").await.unwrap();
    for (name, bytes) in [
        ("Ignored%20-%20Name.wav", tagged_wav(scratch.path())),
        ("Band%20-%20Plain.wav", wav(1)),
    ] {
        let (status, _) = call(
            &app,
            Method::POST,
            &format!("/session/files?name={name}"),
            Body::from(bytes),
            None,
        )
        .await;
        assert_eq!(status, 200);
    }
    let device = api(&app, "state", Value::Null).await["device"].clone();
    let plain = &device[0];
    assert_eq!(
        (&plain["title"], &plain["artist"], &plain["duration"]),
        (&json!("Plain"), &json!("Band"), &json!(1))
    );
    assert!(plain["cover"].is_null());
    let tagged = &device[1];
    assert_eq!(tagged["key"], "Ignored - Name.wav");
    assert_eq!(tagged["title"], "Tagged Title");
    assert_eq!(tagged["artist"], "Singer");
    assert_eq!(tagged["album"], "Record");
    assert_eq!(tagged["duration"], 2);
    let cover = tagged["cover"].as_str().unwrap();
    assert!(wavedot_model::local_cover(cover));
    let (status, served) = call(
        &app,
        Method::GET,
        &format!("/session/{cover}"),
        Body::empty(),
        None,
    )
    .await;
    assert_eq!((status, served), (StatusCode::OK, png(7)));
    let favorite = api(&app, "change", json!({"op":"favorite","track":tagged})).await;
    assert_eq!(favorite["library"]["favorites"][0]["cover"], cover);
    assert_eq!(api(&app, "state", Value::Null).await["device"], device);
}

#[tokio::test]
async fn plugin_proxy_survives_restart_and_serves_media_ranges() {
    use wavedot_plugin_api::NetworkRoute;

    struct RoutedSource;

    #[async_trait]
    impl Plugin for RoutedSource {
        fn manifest(&self) -> Manifest {
            Manifest {
                fields: vec![
                    Field::new("endpoint", "Endpoint").when("route", "custom"),
                    Field::new("route", "Route").choices(&["system", "custom"]),
                ],
                ..Manifest::new("routed", "Routed", "1")
            }
        }

        fn artwork_hosts(&self) -> &'static [&'static str] {
            &["images.invalid"]
        }

        fn network_route(&self, settings: &BTreeMap<String, String>) -> Result<NetworkRoute> {
            if settings.get("route").is_some_and(|s| s == "custom") {
                let url = settings
                    .get("endpoint")
                    .ok_or_else(|| anyhow::anyhow!("No proxy"))?;
                Ok(NetworkRoute::Proxy(reqwest::Proxy::all(url)?))
            } else {
                Ok(NetworkRoute::System)
            }
        }

        async fn load(&self, ctx: &Context) -> Result<()> {
            if ctx.setting("route").ok() == Some("custom") {
                ctx.http
                    .get("http://catalog.invalid/check")
                    .send()
                    .await?
                    .error_for_status()?;
            }
            Ok(())
        }

        async fn resolve(&self, _: &Context, _: &str) -> Result<Stream> {
            Stream::remote("http://audio.invalid/track")
        }
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let proxy = Router::new().fallback(
        |uri: axum::http::Uri, headers: axum::http::HeaderMap| async move {
            use axum::response::IntoResponse;
            match uri.to_string().as_str() {
                "http://catalog.invalid/check" => StatusCode::OK.into_response(),
                "http://audio.invalid/track" if headers["range"] == "bytes=2-4" => (
                    StatusCode::PARTIAL_CONTENT,
                    [("content-range", "bytes 2-4/5")],
                    "cde",
                )
                    .into_response(),
                _ => StatusCode::BAD_REQUEST.into_response(),
            }
        },
    );
    let server = tokio::spawn(async move { axum::serve(listener, proxy).await.unwrap() });
    let root = tempfile::tempdir().unwrap();
    let start = || router(root.path().into(), vec![Box::new(RoutedSource)], "session");
    let app = start().await.unwrap();
    let setup =
        json!({"source":"routed","enabled":true,"values":{"route":"custom","endpoint":endpoint}});
    let info = api(&app, "settings", setup).await;
    assert_eq!(info["status"], "Ready");
    assert_eq!(info["routed_artwork"], true);
    let app = start().await.unwrap();
    let track = json!({"source":"routed","key":"1"});
    let ticket = api(&app, "resolve", track).await;
    let path = format!("/session/{}", ticket["stream"].as_str().unwrap());
    let (status, data) = call(&app, Method::GET, &path, Body::empty(), Some("bytes=2-4")).await;
    assert_eq!(status, 206);
    assert_eq!(data, b"cde");
    for url in [
        "https://other.invalid/img",
        "https://images.invalid:8443/img",
        "http://images.invalid/img",
    ] {
        let path = format!("/session/artwork?source=routed&url={url}");
        assert_eq!(
            call(&app, Method::GET, &path, Body::empty(), None).await.0,
            400
        );
    }
    let reset = json!({"source":"routed","enabled":true,"values":{"route":"system"}});
    assert_eq!(api(&app, "settings", reset).await["routed_artwork"], false);
    assert_eq!(
        call(&app, Method::GET, &path, Body::empty(), None).await.0,
        404
    );
    server.abort();
}

async fn upload_artwork(app: &Router, bytes: Vec<u8>) -> (StatusCode, Value) {
    let (status, body) = call(
        app,
        Method::POST,
        "/session/artwork",
        Body::from(bytes),
        None,
    )
    .await;
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn artwork_is_stored_served_and_released() {
    let root = tempfile::tempdir().unwrap();
    let app = router(root.path().into(), vec![], "session").await.unwrap();
    assert_eq!(upload_artwork(&app, b"<svg/>".to_vec()).await.0, 400);
    assert_eq!(
        upload_artwork(&app, vec![0xFF; artwork::MAX_BYTES + 1])
            .await
            .0,
        400
    );
    let (_, first) = upload_artwork(&app, png(1)).await;
    let (_, second) = upload_artwork(&app, png(2)).await;
    let (_, orphan) = upload_artwork(&app, png(3)).await;
    let file = |cover: &Value| {
        root.path().join(
            cover["cover"]
                .as_str()
                .unwrap()
                .replace('/', std::path::MAIN_SEPARATOR_STR),
        )
    };
    let (status, served) = call(
        &app,
        Method::GET,
        &format!("/session/{}", first["cover"].as_str().unwrap()),
        Body::empty(),
        None,
    )
    .await;
    assert_eq!((status, served), (StatusCode::OK, png(1)));
    for path in [
        "/session/artwork/..%2Flibrary.json",
        "/session/artwork/x.png",
    ] {
        assert_eq!(
            call(&app, Method::GET, path, Body::empty(), None).await.0,
            404
        );
    }
    let track = json!({"source":"device","key":"a.mp3","title":"A","artist":"","duration":null,"cover":null});
    let edit = |cover: Value| json!({"op":"edit","track":track,"title":"Better","artist":"","cover":cover});
    api(&app, "change", edit(json!({"use":first["cover"]}))).await;
    assert!(file(&first).exists());
    let result = api(&app, "change", edit(json!({"use":second["cover"]}))).await;
    assert_eq!(result["library"]["edits"][0]["cover"], second["cover"]);
    assert_eq!(result["library"]["edits"][0]["title"], "Better");
    assert!(!file(&first).exists());
    let rejected = call(
        &app,
        Method::POST,
        "/session/change",
        Body::from(edit(json!({"use":"artwork/../../library.json"})).to_string()),
        None,
    )
    .await;
    assert_eq!(rejected.0, 400);
    assert!(file(&orphan).exists());
    let _ = router(root.path().into(), vec![], "session").await.unwrap();
    assert!(!file(&orphan).exists());
    assert!(file(&second).exists());
    api(&app, "change", json!({"op":"restore","id":track})).await;
    assert!(!file(&second).exists());
}

#[tokio::test]
async fn named_playlists_from_older_versions_are_migrated() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join("library.json"),
        r#"{"preferences":{},"library":{"playlists":{"Mix":[{"source":"device","key":"a.mp3","title":"A","artist":"","duration":null,"cover":null}],"Calm":[]}}}"#,
    )
    .unwrap();
    let app = router(root.path().into(), vec![], "session").await.unwrap();
    let library = &api(&app, "state", Value::Null).await["library"];
    assert_eq!(library["playlists"][0]["title"], "Calm");
    assert_eq!(library["playlists"][1]["title"], "Mix");
    let mix = library["playlists"][1]["id"].clone();
    let moved = api(
        &app,
        "change",
        json!({"op":"move_playlist","playlist":mix,"to":0}),
    )
    .await;
    assert_eq!(moved["library"]["playlists"][0]["title"], "Mix");
    let restored = Snapshot::read(root.path()).await.unwrap();
    assert_eq!(restored.library.playlists[0].id, mix.as_str().unwrap());
}
