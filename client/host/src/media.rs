use super::*;
use axum::{
    body::Body,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use std::sync::Arc;
use tokio::io::AsyncSeekExt;
use tokio_util::io::ReaderStream;
use wavedot_plugin_api::Stream;

pub(crate) enum Audio {
    File(String),
    Remote(Box<Stream>),
}

pub(crate) struct Ticket {
    pub source: String,
    pub audio: Audio,
    client: reqwest::Client,
}

pub(crate) async fn resolve(State(host): State<Host>, Json(id): Json<MediaId>) -> Api {
    let source = id.source;
    let (audio, revision) = if source == "device" {
        device::mime(&id.key).ok_or(bad("Unsupported file"))?;
        (Audio::File(id.key), None)
    } else {
        let entry = host.entry(&source).await?;
        let remote = tokio::time::timeout(
            std::time::Duration::from_secs(18),
            entry.plugin.resolve(&entry.ctx, &id.key),
        )
        .await
        .map_err(|_| bad("Source timed out"))?
        .map_err(|_| bad("Could not open this track"))?;
        (Audio::Remote(Box::new(remote)), Some(entry.revision))
    };
    let registry = host.registry.lock().await;
    if let Some(revision) = revision {
        if !registry
            .get(&source)
            .is_some_and(|entry| entry.ready() && entry.revision == revision)
        {
            return Err(bad("Source settings changed"));
        }
    }
    let client = registry
        .get(&source)
        .and_then(|e| {
            if e.installed.is_some() {
                Some(e.ctx.http.clone())
            } else {
                e.routed.as_ref().map(|r| r.audio.clone())
            }
        })
        .unwrap_or_else(|| host.audio.clone());
    let ticket = nonce();
    let mut tickets = host.tickets.lock().await;
    if tickets.len() >= 8 {
        tickets.pop_front();
    }
    tickets.push_back((
        ticket.clone(),
        Arc::new(Ticket {
            source,
            audio,
            client,
        }),
    ));
    Ok(Json(json!({"stream":format!("media/{ticket}")})))
}

pub(crate) async fn serve(
    State(host): State<Host>,
    axum::extract::Path(key): axum::extract::Path<String>,
    headers: HeaderMap,
) -> Response {
    let ticket = host
        .tickets
        .lock()
        .await
        .iter()
        .find(|(k, _)| k == &key)
        .map(|(_, t)| t.clone());
    let Some(ticket) = ticket else {
        return StatusCode::NOT_FOUND.into_response();
    };
    read(&host, ticket, headers)
        .await
        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

fn range(s: &str, size: u64) -> Option<(u64, u64)> {
    let (a, b) = s.strip_prefix("bytes=")?.split_once('-')?;
    let (start, end) = if a.is_empty() {
        (size.saturating_sub(b.parse().ok()?), size)
    } else {
        (
            a.parse().ok()?,
            if b.is_empty() {
                size
            } else {
                b.parse::<u64>().ok()?.saturating_add(1).min(size)
            },
        )
    };
    (start < end).then_some((start, end))
}

async fn read(host: &Host, ticket: Arc<Ticket>, headers: HeaderMap) -> anyhow::Result<Response> {
    let range_header = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let mut builder = Response::builder()
        .header(header::CACHE_CONTROL, "private, no-store")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    match &ticket.audio {
        Audio::File(name) => {
            use tokio::io::AsyncReadExt;
            let file = host.device.music.join(name);
            anyhow::ensure!(tokio::fs::symlink_metadata(&file).await?.is_file());
            let mut file = tokio::fs::File::open(file).await?;
            let size = file.metadata().await?.len();
            let (start, end) = if let Some(spec) = range_header {
                let Some((a, b)) = range(spec, size) else {
                    return Ok((
                        StatusCode::RANGE_NOT_SATISFIABLE,
                        [(header::CONTENT_RANGE, format!("bytes */{size}"))],
                    )
                        .into_response());
                };
                builder = builder
                    .status(206)
                    .header(header::CONTENT_RANGE, format!("bytes {a}-{}/{size}", b - 1));
                (a, b)
            } else {
                (0, size)
            };
            file.seek(std::io::SeekFrom::Start(start)).await?;
            Ok(builder
                .header(header::CONTENT_TYPE, device::mime(name).unwrap())
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_LENGTH, end - start)
                .body(Body::from_stream(ReaderStream::new(file.take(end - start))))?)
        }
        Audio::Remote(stream) => {
            let mut req = ticket
                .client
                .get(stream.url.clone())
                .headers(stream.headers.clone());
            if let Some(spec) = range_header {
                req = req.header(header::RANGE, spec);
            }
            let response = req.send().await?;
            if !response.status().is_success() {
                return Ok(response.status().into_response());
            }
            builder = builder.status(response.status());
            for key in [
                header::CONTENT_LENGTH,
                header::ACCEPT_RANGES,
                header::CONTENT_RANGE,
            ] {
                if let Some(value) = response.headers().get(&key) {
                    builder = builder.header(key, value);
                }
            }
            let mime = stream
                .mime
                .or_else(|| {
                    response
                        .headers()
                        .get(header::CONTENT_TYPE)?
                        .to_str()
                        .ok()
                        .filter(|s| s.starts_with("audio/"))
                })
                .unwrap_or("application/octet-stream");
            builder = builder.header(header::CONTENT_TYPE, mime);
            let mut pos = if response.status() == StatusCode::PARTIAL_CONTENT {
                response
                    .headers()
                    .get(header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| {
                        s.strip_prefix("bytes ")?
                            .split_once('-')?
                            .0
                            .parse::<u64>()
                            .ok()
                    })
                    .ok_or_else(|| anyhow::anyhow!("Invalid range"))?
            } else {
                0
            };
            let chunks = response
                .bytes_stream()
                .map(move |part| -> std::io::Result<_> {
                    let mut bytes = part
                        .map_err(|_| std::io::Error::other("Stream interrupted"))?
                        .to_vec();
                    if let Audio::Remote(stream) = &ticket.audio {
                        if let Some(transform) = &stream.transform {
                            transform(pos, &mut bytes)
                                .map_err(|_| std::io::Error::other("Invalid audio"))?;
                        }
                    }
                    pos += bytes.len() as u64;
                    Ok(bytes)
                });
            Ok(builder.body(Body::from_stream(chunks))?)
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Artwork {
    source: String,
    url: String,
}

pub(super) async fn artwork(State(host): State<Host>, Query(p): Query<Artwork>) -> Response {
    let client = {
        let registry = host.registry.lock().await;
        let Some(entry) = registry.get(&p.source).filter(|e| e.enabled) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let Some(network) = &entry.routed else {
            return StatusCode::NOT_FOUND.into_response();
        };
        if !registry::public_art(&p.url)
            || !reqwest::Url::parse(&p.url).is_ok_and(|url| {
                url.port().is_none()
                    && url
                        .host_str()
                        .is_some_and(|h| entry.plugin.artwork_hosts().contains(&h))
            })
        {
            return StatusCode::BAD_REQUEST.into_response();
        }
        network.artwork.clone()
    };
    let Ok(response) = client.get(p.url).send().await else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    let mime = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !response.status().is_success()
        || !matches!(
            mime,
            "image/jpeg" | "image/png" | "image/webp" | "image/avif"
        )
    {
        return StatusCode::BAD_GATEWAY.into_response();
    }
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "private, no-store")
        .body(Body::from_stream(response.bytes_stream()))
        .unwrap()
}
