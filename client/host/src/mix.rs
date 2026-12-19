use super::*;
use std::collections::{HashMap, HashSet};
use wavedot_plugin_api::{MixInput, MixScope, Query as Browse};

pub(super) fn recent(state: &Snapshot, id: &str, mixed: bool) -> Vec<Track> {
    if state.library.options.no_history {
        return vec![];
    }
    let mut ids = HashSet::new();
    let played = state
        .library
        .recent
        .iter()
        .filter(|t| mixed || t.id.source == id);
    let prior = state
        .waves
        .get(id)
        .into_iter()
        .flat_map(|w| w.recent.iter());
    played
        .chain(prior)
        .filter(|t| ids.insert(&t.id))
        .take(250)
        .cloned()
        .collect()
}

pub(super) async fn remember(
    host: &App,
    id: &str,
    tracks: &[Track],
    cursor: Option<(String, Option<String>)>,
) -> Result<(), (axum::http::StatusCode, &'static str)> {
    let mut state = host.state.lock().await;
    if state.library.options.no_history {
        return Ok(());
    }
    let mut updated = state.clone();
    let history = updated.waves.entry(id.into()).or_default();
    if let Some((source, next)) = cursor {
        if let Some(value) = next.filter(|v| v.len() <= 1024) {
            history.cursors.insert(source, value);
        } else {
            history.cursors.remove(&source);
        }
    }
    history.round = history.round.wrapping_add(1);
    let mut seen = HashSet::new();
    history.recent = tracks
        .iter()
        .chain(&history.recent)
        .filter(|t| seen.insert(&t.id))
        .take(200)
        .cloned()
        .map(|mut t| {
            t.cover = None;
            t
        })
        .collect();
    updated.save(&host.root).await?;
    *state = updated;
    Ok(())
}

pub(super) struct Batch {
    pub tracks: Vec<Track>,
    pub cursor: Option<(String, Option<String>)>,
    pub revisions: HashMap<String, u64>,
}

pub(super) async fn recommend(host: &App, entry: &Entry, scope: MixScope) -> Result<Batch> {
    let registry = host.registry.lock().await;
    let sources: Vec<_> = registry
        .values()
        .filter(|p| p.ready() && !p.manifest.live)
        .cloned()
        .collect();
    drop(registry);
    let ready: HashMap<_, _> = sources.iter().map(|p| (p.id(), p.revision)).collect();
    let device = super::device::list(&host.music).await?;
    let state = host.state.lock().await;
    let library = &state.library;
    let mut recent = recent(&state, entry.id(), true);
    if !library.options.no_history {
        recent.extend(library.listens.iter().cloned());
    }
    recent.extend(
        library
            .queue
            .tracks
            .iter()
            .skip(library.queue.index)
            .cloned(),
    );
    if library.options.no_history {
        recent.extend(
            library
                .queue
                .tracks
                .iter()
                .take(library.queue.index)
                .rev()
                .take(100)
                .cloned(),
        );
    }
    let favorites = library.favorites.clone();
    let history = state
        .waves
        .get(entry.id())
        .filter(|_| !library.options.no_history);
    let round = history.map_or(0, |h| h.round);
    let mut pool = device;
    pool.extend(
        library
            .favorites
            .iter()
            .chain(library.playlists.values().flatten())
            .chain(
                library
                    .recent
                    .iter()
                    .filter(|_| !library.options.no_history),
            )
            .filter(|t| ready.contains_key(t.id.source.as_str()))
            .cloned(),
    );
    let catalogs: Vec<_> = sources
        .iter()
        .filter(|p| p.manifest.discovery && p.manifest.section.is_some())
        .collect();
    let catalog = catalogs
        .get(round as usize % catalogs.len().max(1))
        .copied();
    let mut cursor = catalog.and_then(|p| history?.cursors.get(p.id()).cloned());
    drop(state);
    let mut ids = HashSet::new();
    pool.retain(|t| t.valid() && ids.insert(t.id.clone()));
    let library_count = pool.len();
    let mut advance = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    let mut visited = HashSet::new();
    let mut order = Vec::new();
    for _ in 0..4 {
        if let (MixScope::Discovery, Some(source)) = (scope, catalog) {
            if !visited.insert(cursor.clone()) {
                break;
            }
            let page =
                tokio::time::timeout_at(deadline, source.list(Browse::Section, cursor.as_deref()))
                    .await;
            if let Ok(Ok(page)) = page {
                cursor = page.next.filter(|v| !v.is_empty() && v.len() <= 1024);
                advance = Some((source.id().to_owned(), cursor.clone()));
                pool.extend(
                    page.tracks
                        .into_iter()
                        .take(200)
                        .filter(|t| ids.insert(t.id.clone())),
                );
            } else {
                cursor = None;
            }
        }
        order = entry
            .plugin
            .recommend(
                &entry.ctx,
                MixInput {
                    candidates: &pool,
                    library_count,
                    favorites: &favorites,
                    recent: &recent,
                    round,
                    seed: rand::random(),
                },
            )
            .await?;
        if !order.is_empty() || advance.is_none() || visited.contains(&cursor) {
            break;
        }
    }
    let mut allowed: HashMap<_, _> = pool.into_iter().map(|t| (t.id.clone(), t)).collect();
    let tracks: Vec<_> = order
        .iter()
        .filter_map(|id| allowed.remove(id))
        .take(30)
        .collect();
    let revisions = tracks
        .iter()
        .filter_map(|t| Some((t.id.source.clone(), *ready.get(t.id.source.as_str())?)))
        .collect();
    Ok(Batch {
        tracks,
        cursor: advance,
        revisions,
    })
}
