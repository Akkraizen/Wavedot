use anyhow::{ensure, Context, Result};
use axum::body::Body;
use futures_util::StreamExt;
use std::{collections::BTreeSet, path::Path};
use tokio::fs;
use wavedot_model::local_artwork;

pub(crate) const MAX_BYTES: usize = 20 * 1024 * 1024;

pub(crate) fn format(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some(("png", "image/png"))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("jpg", "image/jpeg"))
    } else if bytes.starts_with(b"GIF8") {
        Some(("gif", "image/gif"))
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(("webp", "image/webp"))
    } else {
        None
    }
}

pub(crate) async fn import(dir: &Path, body: Body) -> Result<String> {
    let mut bytes = Vec::new();
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        bytes.extend_from_slice(&chunk?);
        ensure!(bytes.len() <= MAX_BYTES, "Image too large");
    }
    let (extension, _) = format(&bytes).context("Unsupported image")?;
    fs::create_dir_all(dir).await?;
    let name = format!("{}.{extension}", super::nonce());
    fs::write(dir.join(&name), bytes).await?;
    Ok(format!("artwork/{name}"))
}

pub(crate) async fn read(
    dir: &Path,
    name: &str,
    allowed: fn(&str) -> bool,
) -> Option<(Vec<u8>, &'static str)> {
    let folder = dir.file_name()?.to_str()?;
    if !allowed(&format!("{folder}/{name}")) {
        return None;
    }
    let bytes = fs::read(dir.join(name)).await.ok()?;
    let (_, mime) = format(&bytes)?;
    Some((bytes, mime))
}

pub(crate) async fn discard(dir: &Path, paths: impl IntoIterator<Item = &String>) {
    for path in paths {
        if let Some(name) = path
            .strip_prefix("artwork/")
            .filter(|_| local_artwork(path))
        {
            let _ = fs::remove_file(dir.join(name)).await;
        }
    }
}

pub(crate) async fn sweep(dir: &Path, keep: &BTreeSet<String>) -> Result<()> {
    let mut entries = match fs::read_dir(dir).await {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let mut stale = vec![];
    while let Some(entry) = entries.next_entry().await? {
        if let Some(name) = entry.file_name().to_str() {
            let path = format!("artwork/{name}");
            if local_artwork(&path) && !keep.contains(&path) {
                stale.push(path);
            }
        }
    }
    discard(dir, &stale).await;
    Ok(())
}
