mod guest;
mod network;

use super::*;
use axum::body::Bytes;
use guest::Guest;
pub(crate) use guest::Info;
use sha2::{Digest, Sha256};
use std::path::Path;
use tokio::fs;

pub(super) const MAX_FILE: usize = 1024 * 1024;
const MAX_MODULES: usize = 128;

pub(super) struct Pending {
    id: String,
    bytes: Bytes,
    entry: Entry,
}

#[derive(Deserialize)]
pub(super) struct Approval {
    id: String,
}

fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

async fn load(bytes: Bytes, enabled: bool) -> Result<Entry> {
    let guest = tokio::task::spawn_blocking(move || Guest::parse(&bytes)).await??;
    Ok(Entry {
        installed: Some(guest.info.clone()),
        routed: None,
        manifest: guest.manifest(),
        plugin: Arc::new(guest),
        enabled,
        revision: rand::random::<u32>() as u64,
        account: None,
        status: if enabled { "Ready" } else { "Disabled" },
        ctx: wavedot_plugin_api::Context {
            http: network::client()?,
            settings: Default::default(),
        },
    })
}

pub(super) async fn restore(root: &Path, state: &Snapshot, registry: &mut Registry) {
    for (id, digest) in state.modules.iter().take(MAX_MODULES) {
        if registry.contains_key(id)
            || digest.len() != 64
            || !digest.bytes().all(|c| c.is_ascii_hexdigit())
        {
            continue;
        }
        let path = root.join("modules").join(format!("{digest}.wasm"));
        if !fs::symlink_metadata(&path)
            .await
            .is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE as u64)
        {
            continue;
        }
        let Ok(bytes) = fs::read(&path).await else {
            continue;
        };
        if hash(&bytes) != *digest {
            continue;
        }
        let enabled = state.preferences.get(id).is_none_or(|p| p.enabled);
        if let Ok(entry) = load(bytes.into(), enabled).await {
            if entry.id() == id {
                registry.insert(id.clone(), entry);
            }
        }
    }
}

pub(super) async fn inspect(State(host): State<Host>, bytes: Bytes) -> Api {
    let mut pending = host.pending_module.lock().await;
    *pending = None;
    let entry = load(bytes.clone(), true)
        .await
        .map_err(|_| bad("Invalid Wavedot plugin. Choose a WebAssembly source for API 1."))?;
    let registry = host.registry.lock().await;
    let existing = registry.get(entry.id());
    if existing.is_some_and(|e| e.installed.is_none()) {
        return Err(bad("This ID belongs to a built-in plugin"));
    }
    let id = nonce();
    let result = json!({"id":id,"plugin":entry.installed.as_deref(),"previous":existing.and_then(|e|e.installed.as_deref()),"sha256":hash(&bytes)});
    *pending = Some(Pending { id, bytes, entry });
    Ok(Json(result))
}

async fn save(root: &Path, digest: &str, bytes: &[u8]) -> Result<()> {
    let dir = root.join("modules");
    fs::create_dir_all(&dir).await?;
    let temp = dir.join(format!("{}.tmp", nonce()));
    let dest = dir.join(format!("{digest}.wasm"));
    fs::write(&temp, bytes).await?;
    fs::rename(&temp, dest).await?;
    Ok(())
}

async fn discard(root: &Path, digest: &str) {
    if digest.len() == 64 && digest.bytes().all(|c| c.is_ascii_hexdigit()) {
        let _ = fs::remove_file(root.join("modules").join(format!("{digest}.wasm"))).await;
    }
}

pub(super) async fn install(State(host): State<Host>, Json(p): Json<Approval>) -> Api {
    let _guard = host.configuring.lock().await;
    let Pending {
        bytes, mut entry, ..
    } = host
        .pending_module
        .lock()
        .await
        .take_if(|pending| pending.id == p.id)
        .ok_or(bad("Choose the plugin file again"))?;
    let id = entry.id().to_owned();
    if let Some(old) = host.registry.lock().await.get(&id) {
        if old.installed.is_none() {
            return Err(bad("Built-in plugin"));
        }
        entry.enabled = old.enabled;
        entry.revision = old.revision + 1;
        entry.reload().await;
    }
    let digest = hash(&bytes);
    let mut state = host.state.lock().await;
    let mut next = state.clone();
    let old = next.modules.insert(id.clone(), digest.clone());
    if next.modules.len() > MAX_MODULES {
        return Err(bad("Remove a plugin first. Up to 128 can be installed."));
    }
    next.preferences.insert(
        id,
        store::Preference {
            enabled: entry.enabled,
            values: Default::default(),
        },
    );
    save(&host.root, &digest, &bytes)
        .await
        .map_err(|_| bad("Could not save plugin"))?;
    if let Err(e) = next.save(&host.root).await {
        if old.as_ref() != Some(&digest) {
            discard(&host.root, &digest).await;
        }
        return Err(e);
    }
    *state = next;
    drop(state);
    let result = entry.view();
    host.replace(entry).await;
    if let Some(old) = old.filter(|h| h != &digest) {
        discard(&host.root, &old).await;
    }
    Ok(Json(result))
}

pub(super) async fn remove(State(host): State<Host>, Json(p): Json<Approval>) -> Api {
    let _guard = host.configuring.lock().await;
    let mut registry = host.registry.lock().await;
    if !registry.get(&p.id).is_some_and(|e| e.installed.is_some()) {
        return Err(bad("Only installed plugins can be removed"));
    }
    let mut state = host.state.lock().await;
    let mut next = state.clone();
    let digest = next.modules.remove(&p.id).ok_or(bad("Plugin missing"))?;
    next.preferences.remove(&p.id);
    next.save(&host.root).await?;
    *state = next;
    drop(state);
    registry.remove(&p.id);
    host.tickets.lock().await.retain(|(_, t)| t.source != p.id);
    drop(registry);
    discard(&host.root, &digest).await;
    Ok(Json(json!({})))
}
