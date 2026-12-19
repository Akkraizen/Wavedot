mod device;
mod login;
mod media;
mod mix;
mod modules;
mod registry;
mod routes;
mod station;
mod store;
#[cfg(test)]
mod tests;

use anyhow::Result;
use axum::{
    extract::{DefaultBodyLimit, Query, State},
    routing::{get, post},
    Json, Router,
};
use registry::{Entry, Registry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};
use store::{Preferences, Snapshot};
use tokio::sync::Mutex;
use wavedot_model::{Change, Library, MediaId, Track};
use wavedot_plugin_api::{reqwest, Plugin};

type Api = Result<Json<Value>, (axum::http::StatusCode, &'static str)>;
type Host = Arc<App>;
struct App {
    root: PathBuf,
    music: PathBuf,
    audio: reqwest::Client,
    state: Mutex<Snapshot>,
    registry: Mutex<Registry>,
    tickets: Mutex<VecDeque<(String, Arc<media::Ticket>)>>,
    stations: Mutex<VecDeque<station::Session>>,
    configuring: Mutex<()>,
    pending_module: Mutex<Option<modules::Pending>>,
    logins: Mutex<BTreeMap<String, login::Pending>>,
}
fn bad(reason: &'static str) -> (axum::http::StatusCode, &'static str) {
    (axum::http::StatusCode::BAD_REQUEST, reason)
}
fn nonce() -> String {
    hex::encode(rand::random::<[u8; 20]>())
}

impl App {
    async fn replace(&self, entry: Entry) {
        let id = entry.id().to_owned();
        self.logins.lock().await.remove(&id);
        let mut registry = self.registry.lock().await;
        registry.insert(id.clone(), entry);
        self.stations.lock().await.retain(|s| s.source != id);
        self.tickets.lock().await.retain(|(_, t)| t.source != id);
    }

    async fn entry(&self, id: &str) -> Result<Entry, (axum::http::StatusCode, &'static str)> {
        self.registry
            .lock()
            .await
            .get(id)
            .filter(|p| p.ready())
            .cloned()
            .ok_or(bad("Source is disabled or needs setup"))
    }
}

pub async fn start(root: PathBuf, plugins: Vec<Box<dyn Plugin>>) -> Result<String> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let token = nonce();
    let app = router(root, plugins, &token).await?;
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(format!("http://127.0.0.1:{port}/{token}/"))
}

async fn router(root: PathBuf, plugins: Vec<Box<dyn Plugin>>, token: &str) -> Result<Router> {
    let music = root.join("music");
    tokio::fs::create_dir_all(&music).await?;
    let data = Snapshot::read(&root).await?;
    let mut plugins = registry::register(plugins, &data.preferences, &root).await?;
    modules::restore(&root, &data, &mut plugins).await;
    let host = Arc::new(App {
        root,
        music,
        audio: reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .read_timeout(Duration::from_secs(20))
            .build()?,
        state: Mutex::new(data),
        registry: Mutex::new(plugins),
        tickets: Default::default(),
        stations: Default::default(),
        configuring: Default::default(),
        pending_module: Default::default(),
        logins: Default::default(),
    });
    let api = Router::new()
        .route("/state", get(routes::state))
        .route("/change", post(routes::change))
        .route("/login/start", post(login::start))
        .route("/login/poll", post(login::poll))
        .route("/login/cancel", post(login::cancel))
        .route("/settings", post(routes::configure))
        .route(
            "/plugins/inspect",
            post(modules::inspect).layer(DefaultBodyLimit::max(modules::MAX_FILE)),
        )
        .route("/plugins/install", post(modules::install))
        .route("/plugins/remove", post(modules::remove))
        .route("/list", post(routes::list))
        .route("/station/next", post(station::next))
        .route("/station/feedback", post(station::feedback))
        .route("/lyrics", post(routes::lyrics))
        .route("/mirror", post(routes::mirror))
        .route("/files", post(routes::files))
        .route("/resolve", post(media::resolve))
        .route("/media/{key}", get(media::serve))
        .route("/{file}", get(routes::asset))
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        .with_state(host);
    Ok(Router::new().nest(&format!("/{token}"), api))
}
