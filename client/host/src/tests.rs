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
        "app.js",
        "player.js",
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
    api(&app, "change", json!({"op":"create","name":"Mix"})).await;
    api(
        &app,
        "change",
        json!({"op":"add","name":"Mix","track":track}),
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
    assert_eq!(restored.library.playlists["Mix"].len(), 1);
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
