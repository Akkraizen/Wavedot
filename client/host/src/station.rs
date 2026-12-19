use super::*;
use tokio::time::timeout;
use wavedot_plugin_api::{MixScope, PlaybackEvent, Station};

enum Feed {
    Provider(Box<dyn Station>),
    Mix(MixScope),
}

#[derive(Clone)]
pub(super) struct Session {
    pub source: String,
    id: String,
    station: Arc<Mutex<Feed>>,
}

#[derive(Deserialize)]
pub(super) struct Batch {
    source: String,
    session: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Feedback {
    source: String,
    session: String,
    key: String,
    event: PlaybackEvent,
    seconds: u64,
}

async fn lookup(host: &App, source: &str, id: &str) -> Option<Session> {
    host.stations
        .lock()
        .await
        .iter()
        .find(|s| s.source == source && s.id == id)
        .cloned()
}

pub(super) async fn next(State(host): State<Host>, Json(p): Json<Batch>) -> Api {
    let entry = host.entry(&p.source).await?;
    if entry.manifest.station.is_none() {
        return Err(bad("Station unavailable"));
    }
    let session = if let Some(id) = &p.session {
        lookup(&host, &p.source, id)
            .await
            .ok_or(bad("Station expired. Start again."))?
    } else {
        let station = if let Some(scope) = entry.plugin.mix_scope(&entry.ctx) {
            Feed::Mix(scope)
        } else {
            let state = host.state.lock().await;
            let recent = mix::recent(&state, &p.source, false);
            drop(state);
            Feed::Provider(
                entry
                    .plugin
                    .station(&recent)
                    .map_err(|_| bad("Could not start station"))?,
            )
        };
        Session {
            source: p.source.clone(),
            id: nonce(),
            station: Arc::new(Mutex::new(station)),
        }
    };
    let mut feed = session.station.lock().await;
    let batch = timeout(Duration::from_secs(20), async {
        match &mut *feed {
            Feed::Provider(station) => {
                let mut tracks = station.next(&entry.ctx).await?;
                entry.normalize(&mut tracks);
                Ok(mix::Batch {
                    tracks,
                    cursor: None,
                    revisions: Default::default(),
                })
            }
            Feed::Mix(scope) => mix::recommend(&host, &entry, *scope).await,
        }
    })
    .await
    .map_err(|_| bad("Station timed out. Try again."))?
    .map_err(|_| bad("Could not load recommendations. Try again."))?;
    let tracks = batch.tracks;
    let registry = host.registry.lock().await;
    if registry.get(&p.source).map(|p| p.revision) != Some(entry.revision)
        || batch.revisions.iter().any(|(id, revision)| {
            !registry
                .get(id)
                .is_some_and(|p| p.ready() && p.revision == *revision)
        })
    {
        return Err(bad("Source settings changed"));
    }
    if tracks.is_empty() {
        match *feed {
            Feed::Mix(MixScope::Library) => return Err(bad("No unheard tracks in your library.")),
            Feed::Mix(MixScope::Discovery) if batch.cursor.is_none() => {
                return Err(bad("Discovery catalog unavailable."))
            }
            Feed::Mix(MixScope::Discovery) => {
                mix::remember(&host, &p.source, &tracks, batch.cursor).await?;
                return Err(bad("No new tracks in this catalog batch."));
            }
            Feed::Provider(_) => return Err(bad("No new tracks. Try different settings.")),
        }
    }
    mix::remember(&host, &p.source, &tracks, batch.cursor).await?;
    if p.session.is_none() {
        let mut sessions = host.stations.lock().await;
        if sessions.len() >= 4 {
            sessions.pop_front();
        }
        sessions.push_back(session.clone());
    }
    Ok(Json(json!({"session":session.id,"tracks":tracks})))
}

pub(super) async fn feedback(State(host): State<Host>, Json(p): Json<Feedback>) -> Api {
    let entry = host.entry(&p.source).await?;
    let session = lookup(&host, &p.source, &p.session)
        .await
        .ok_or(bad("Unknown station"))?;
    let mut feed = session.station.lock().await;
    let Feed::Provider(station) = &mut *feed else {
        return Ok(Json(json!({})));
    };
    timeout(
        Duration::from_secs(5),
        station.feedback(&entry.ctx, &p.key, p.event, p.seconds),
    )
    .await
    .map_err(|_| bad("Feedback timed out"))?
    .map_err(|_| bad("Could not send feedback"))?;
    Ok(Json(json!({})))
}
