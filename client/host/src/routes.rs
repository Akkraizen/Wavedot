use super::*;
use axum::{
    body::Body,
    http::StatusCode,
    response::{IntoResponse, Response},
};

pub(super) async fn asset(axum::extract::Path(file): axum::extract::Path<String>) -> Response {
    let (mime, bytes): (&str, &[u8]) = match file.as_str() {
        "index.html" => (
            "text/html; charset=utf-8",
            include_bytes!("../../ui/index.html"),
        ),
        "style.css" => ("text/css", include_bytes!("../../ui/style.css")),
        "wave.svg" => ("image/svg+xml", include_bytes!("../../ui/wave.svg")),
        "i18n.js" => ("text/javascript", include_bytes!("../../ui/i18n.js")),
        "colors.js" => ("text/javascript", include_bytes!("../../ui/colors.js")),
        "picker.js" => ("text/javascript", include_bytes!("../../ui/picker.js")),
        "en.json" => (
            "application/json",
            include_bytes!("../../ui/locales/en.json"),
        ),
        "ru.json" => (
            "application/json",
            include_bytes!("../../ui/locales/ru.json"),
        ),
        "sources.js" => ("text/javascript", include_bytes!("../../ui/sources.js")),
        "screens.js" => ("text/javascript", include_bytes!("../../ui/screens.js")),
        "preferences.js" => ("text/javascript", include_bytes!("../../ui/preferences.js")),
        "modules.js" => ("text/javascript", include_bytes!("../../ui/modules.js")),
        "login.js" => ("text/javascript", include_bytes!("../../ui/login.js")),
        "app.js" => ("text/javascript", include_bytes!("../../ui/app.js")),
        "icons.js" => ("text/javascript", include_bytes!("../../ui/icons.js")),
        "station.js" => ("text/javascript", include_bytes!("../../ui/station.js")),
        "player.js" => ("text/javascript", include_bytes!("../../ui/player.js")),
        "mark.svg" => (
            "image/svg+xml",
            include_bytes!("../../../docs/assets/wavedot-icon.svg"),
        ),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([
        ("content-type",mime),
        ("cache-control","no-store"),
        ("referrer-policy","no-referrer"),
        ("content-security-policy","default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' https:; object-src 'none'; frame-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"),
    ],bytes).into_response()
}

pub(super) async fn state(State(host): State<Host>) -> Api {
    let plugins: Vec<_> = host
        .registry
        .lock()
        .await
        .values()
        .map(Entry::view)
        .collect();
    let device = host
        .device
        .list()
        .await
        .map_err(|_| bad("Cannot scan music folder"))?;
    Ok(Json(
        json!({"library":host.state.lock().await.library,"plugins":plugins,"device":device}),
    ))
}

pub(super) async fn change(State(host): State<Host>, Json(mut change): Json<Change>) -> Api {
    let clean = |track: &mut Track| {
        if track
            .cover
            .as_deref()
            .is_some_and(|url| !registry::public_art(url) && !wavedot_model::local_cover(url))
        {
            track.cover = None;
        }
    };
    match &mut change {
        Change::Play { tracks, .. }
        | Change::Import { tracks }
        | Change::Extend { tracks }
        | Change::Create { tracks, .. } => tracks.iter_mut().for_each(clean),
        Change::Add { track, .. }
        | Change::Favorite { track }
        | Change::Enqueue { track }
        | Change::Edit { track, .. } => clean(track),
        _ => {}
    }
    let mut state = host.state.lock().await;
    let mut updated = state.clone();
    if matches!(change, Change::ClearHistory) {
        updated.waves.clear();
    }
    let play = updated
        .library
        .change(change, |n| rand::random_range(0..n))
        .map_err(bad)?;
    updated.save(&host.root).await?;
    let kept = updated.library.artwork();
    let dropped: Vec<_> = state.library.artwork().difference(&kept).cloned().collect();
    *state = updated;
    artwork::discard(&host.artwork, &dropped).await;
    Ok(Json(json!({"library":state.library,"play":play})))
}

#[derive(Deserialize)]
pub(super) struct Settings {
    source: String,
    enabled: bool,
    #[serde(default)]
    values: BTreeMap<String, String>,
    #[serde(default)]
    forget: bool,
    #[serde(default)]
    sign_out: bool,
}

pub(super) async fn configure(State(host): State<Host>, Json(p): Json<Settings>) -> Api {
    let _guard = host.configuring.lock().await;
    let mut entry = host
        .registry
        .lock()
        .await
        .get(&p.source)
        .cloned()
        .ok_or(bad("Unknown plugin"))?;
    entry.enabled = p.enabled;
    entry.revision += 1;
    let login = entry.manifest.device_login;
    if p.sign_out {
        let field = login.ok_or(bad("No account"))?.field;
        entry.ctx.settings.remove(field);
    }
    if p.forget || p.sign_out {
        entry.account = None;
    }
    if p.forget {
        entry.ctx.settings.clear();
    }
    for (key, value) in p.values {
        let field = entry
            .manifest
            .fields
            .iter()
            .find(|f| f.key == key)
            .ok_or(bad("Unknown setting"))?;
        if login.is_some_and(|l| l.field == key) {
            return Err(bad("Use device sign-in"));
        }
        if !field.choices.is_empty() && !field.choices.contains(&value.as_str()) {
            return Err(bad("Invalid choice"));
        }
        if !value.is_empty() || !field.secret {
            entry.ctx.settings.insert(key, value);
        }
    }
    entry
        .configure_network()
        .map_err(|_| bad("Invalid connection settings"))?;
    entry.reload().await;
    let mut state = host.state.lock().await;
    let mut next = state.clone();
    next.preferences.insert(
        p.source.clone(),
        store::Preference {
            enabled: p.enabled,
            values: entry.public_settings(),
        },
    );
    next.save(&host.root).await?;
    *state = next;
    drop(state);
    let response = entry.view();
    if login.is_some() && (p.forget || p.sign_out) {
        login::save(&host.root, &p.source, None)
            .await
            .map_err(|_| bad("Could not remove session"))?;
    }
    host.replace(entry).await;
    Ok(Json(response))
}

#[derive(Deserialize)]
pub(super) struct List {
    source: String,
    kind: String,
    term: Option<String>,
    track: Option<Track>,
    cursor: Option<String>,
}

pub(super) async fn list(State(host): State<Host>, Json(p): Json<List>) -> Api {
    use wavedot_plugin_api::Query::*;
    let entry = host.entry(&p.source).await?;
    if p.kind == "panel" {
        let id = p.term.as_deref().ok_or(bad("Missing query"))?;
        if !entry.manifest.panels.iter().any(|panel| {
            panel.id == id
                && (panel.blocks.is_empty()
                    || panel.blocks.contains(&wavedot_plugin_api::Block::Catalog))
        }) {
            return Err(bad("Unknown list"));
        }
        let mut page = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            entry.plugin.panel(&entry.ctx, id, p.cursor.as_deref()),
        )
        .await
        .map_err(|_| bad("Source timed out"))?
        .map_err(|_| bad("Source could not load tracks"))?;
        entry.normalize(&mut page.tracks);
        return Ok(Json(json!({"tracks":page.tracks,"next":page.next})));
    }
    let query = match p.kind.as_str() {
        "search" => Search(p.term.as_deref().ok_or(bad("Missing query"))?),
        "section" => Section,
        "likes" => Likes,
        "action" => Action(p.track.as_ref().ok_or(bad("Missing track"))?),
        _ => return Err(bad("Unknown list")),
    };
    let page = entry
        .list(query, p.cursor.as_deref())
        .await
        .map_err(|_| bad("Source could not load tracks"))?;
    Ok(Json(json!({"tracks":page.tracks,"next":page.next})))
}

pub(super) async fn lyrics(State(host): State<Host>, Json(track): Json<Track>) -> Api {
    let mut providers: Vec<_> = host
        .registry
        .lock()
        .await
        .values()
        .filter(|e| e.ready() && e.manifest.lyrics)
        .cloned()
        .collect();
    providers.sort_by_key(|e| e.manifest.id != track.id.source);
    for e in providers {
        if let Ok(Some(text)) = e.plugin.lyrics(&e.ctx, &track).await {
            return Ok(Json(json!({"text":text,"provider":e.manifest.name})));
        }
    }
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
pub(super) struct Mirror {
    id: MediaId,
    liked: bool,
}

pub(super) async fn mirror(State(host): State<Host>, Json(p): Json<Mirror>) -> Api {
    let e = host.entry(&p.id.source).await?;
    if !e.manifest.likes {
        return Err(bad("Likes unavailable"));
    }
    e.plugin
        .like(&e.ctx, &p.id.key, p.liked)
        .await
        .map_err(|_| bad("Could not sync this favorite"))?;
    Ok(Json(json!({})))
}

pub(super) async fn files(
    State(host): State<Host>,
    Query(query): Query<BTreeMap<String, String>>,
    body: Body,
) -> Api {
    device::upload(
        &host.device.music,
        query.get("name").ok_or(bad("No name"))?,
        body,
    )
    .await
    .map_err(|_| bad("Unsupported, empty or duplicate file"))?;
    Ok(Json(json!({})))
}

pub(super) async fn upload_artwork(State(host): State<Host>, body: Body) -> Api {
    let cover = artwork::import(&host.artwork, body)
        .await
        .map_err(|_| bad("Choose a PNG, JPEG, WebP or GIF image up to 20 MB"))?;
    Ok(Json(json!({ "cover": cover })))
}

pub(super) async fn artwork(
    State(host): State<Host>,
    axum::extract::Path(file): axum::extract::Path<String>,
) -> Response {
    image(artwork::read(&host.artwork, &file, wavedot_model::local_artwork).await)
}

pub(super) async fn cover(
    State(host): State<Host>,
    axum::extract::Path(file): axum::extract::Path<String>,
) -> Response {
    image(artwork::read(&host.covers, &file, wavedot_model::local_cover).await)
}

fn image(found: Option<(Vec<u8>, &'static str)>) -> Response {
    match found {
        Some((bytes, mime)) => (
            [
                ("content-type", mime),
                ("cache-control", "private, max-age=31536000, immutable"),
                ("x-content-type-options", "nosniff"),
            ],
            bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
