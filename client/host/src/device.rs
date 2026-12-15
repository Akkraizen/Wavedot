use axum::body::Body;
use futures_util::StreamExt;
use std::path::Path;
use tokio::{fs, io::AsyncWriteExt};
use wavedot_plugin_api::*;

pub(crate) fn mime(name: &str) -> Option<&'static str> {
    if name.starts_with('.')
        || name
            .chars()
            .any(|c| c.is_control() || r#"/\:*?"<>|"#.contains(c))
        || name.len() > 240
        || name.ends_with([' ', '.'])
    {
        return None;
    }
    let stem = name.split('.').next()?.trim().to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "NUL" | "AUX")
        || (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4
    {
        return None;
    }
    Some(
        match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
            "mp3" => "audio/mpeg",
            "flac" => "audio/flac",
            "m4a" | "mp4" => "audio/mp4",
            "wav" => "audio/wav",
            "ogg" | "opus" => "audio/ogg",
            "webm" => "audio/webm",
            _ => return None,
        },
    )
}

pub(crate) async fn list(dir: &Path) -> Result<Vec<Track>> {
    let mut entries = fs::read_dir(dir).await?;
    let mut tracks = vec![];
    while let Some(file) = entries.next_entry().await? {
        let Some(name) = file.file_name().to_str().map(String::from) else {
            continue;
        };
        if !file.file_type().await?.is_file() || mime(&name).is_none() {
            continue;
        }
        let stem = name.rsplit_once('.').unwrap().0;
        let (artist, title) = stem.split_once(" - ").unwrap_or(("On this device", stem));
        let mut track = Track::new(&name, title, artist);
        track.id.source = "device".into();
        tracks.push(track);
    }
    tracks.sort_by(|a, b| a.title.cmp(&b.title));
    Ok(tracks)
}

struct Partial(std::path::PathBuf);
impl Drop for Partial {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(crate) async fn upload(dir: &Path, name: &str, body: Body) -> Result<()> {
    ensure!(mime(name).is_some(), "Invalid file");
    let path = dir.join(format!(".{}", super::nonce()));
    let mut output = fs::File::create_new(&path).await?;
    let guard = Partial(path);
    let mut size = 0;
    let mut stream = body.into_data_stream();
    while let Some(bytes) = stream.next().await {
        let bytes = bytes?;
        size += bytes.len();
        ensure!(size <= 512 * 1024 * 1024, "File too large");
        output.write_all(&bytes).await?;
    }
    ensure!(size > 0, "Empty file");
    output.flush().await?;
    drop(output);
    fs::hard_link(&guard.0, dir.join(name)).await?;
    Ok(())
}
