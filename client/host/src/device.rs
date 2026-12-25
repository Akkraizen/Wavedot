use crate::artwork;
use axum::body::Body;
use futures_util::StreamExt;
use lofty::{
    file::{AudioFile, TaggedFile, TaggedFileExt},
    picture::PictureType,
    tag::{ItemKey, Tag},
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::SystemTime,
};
use tokio::{fs, io::AsyncWriteExt, sync::Mutex};
use wavedot_model::{artists, normalize, MAX_TITLE};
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

pub(crate) struct Library {
    pub music: PathBuf,
    covers: PathBuf,
    index: Mutex<HashMap<String, Indexed>>,
}

struct Indexed {
    len: u64,
    modified: Option<SystemTime>,
    track: Track,
}

impl Library {
    pub fn new(music: PathBuf, covers: PathBuf) -> Self {
        Self {
            music,
            covers,
            index: Mutex::default(),
        }
    }

    pub async fn list(&self) -> Result<Vec<Track>> {
        let mut index = self.index.lock().await;
        let known = std::mem::take(&mut *index);
        let (music, covers) = (self.music.clone(), self.covers.clone());
        let (tracks, scanned) =
            tokio::task::spawn_blocking(move || scan(&music, &covers, known)).await??;
        *index = scanned;
        Ok(tracks)
    }
}

fn scan(
    music: &Path,
    covers: &Path,
    mut known: HashMap<String, Indexed>,
) -> Result<(Vec<Track>, HashMap<String, Indexed>)> {
    let mut scanned = HashMap::new();
    for entry in std::fs::read_dir(music)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(String::from) else {
            continue;
        };
        if !entry.file_type()?.is_file() || mime(&name).is_none() {
            continue;
        }
        let metadata = entry.metadata()?;
        let (len, modified) = (metadata.len(), metadata.modified().ok());
        let indexed = match known.remove(&name) {
            Some(cached) if cached.len == len && cached.modified == modified => cached,
            _ => Indexed {
                len,
                modified,
                track: describe(&music.join(&name), &name, covers),
            },
        };
        scanned.insert(name, indexed);
    }
    let mut tracks: Vec<_> = scanned.values().map(|i| i.track.clone()).collect();
    tracks.sort_by_cached_key(|t| {
        (
            t.artist.to_lowercase(),
            t.album.as_deref().unwrap_or_default().to_lowercase(),
            t.title.to_lowercase(),
            t.id.key.clone(),
        )
    });
    Ok((tracks, scanned))
}

fn describe(path: &Path, name: &str, covers: &Path) -> Track {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let (artist, title) = stem.split_once(" - ").unwrap_or(("", stem));
    let mut track = Track::new(name, title, artist);
    track.id.source = "device".into();
    let tagged = std::panic::catch_unwind(|| lofty::read_from_path(path));
    if let Ok(Ok(file)) = tagged {
        apply_tags(&mut track, &file, covers);
    }
    track
}

fn apply_tags(track: &mut Track, file: &TaggedFile, covers: &Path) {
    let millis = file.properties().duration().as_millis();
    if millis >= 500 {
        track.duration = Some(((millis + 500) / 1000) as u64);
    }
    let tags: Vec<&Tag> = file.primary_tag().into_iter().chain(file.tags()).collect();
    let values = |key: ItemKey| first_values(&tags, key);
    if let Some(title) = values(ItemKey::TrackTitle)
        .first()
        .and_then(|t| normalize(t, MAX_TITLE))
    {
        track.title = title;
    }
    if let Some(artist) = artists(&values(ItemKey::TrackArtist).join(",")) {
        track.artist = artist;
    }
    track.album = values(ItemKey::AlbumTitle)
        .first()
        .and_then(|album| normalize(album, MAX_TITLE));
    track.cover = tags
        .iter()
        .flat_map(|tag| tag.pictures())
        .max_by_key(|picture| picture.pic_type() == PictureType::CoverFront)
        .and_then(|picture| store_cover(covers, picture.data()));
}

fn first_values(tags: &[&Tag], key: ItemKey) -> Vec<String> {
    tags.iter()
        .map(|tag| {
            tag.get_strings(key)
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .find(|found| !found.is_empty())
        .unwrap_or_default()
}

fn store_cover(dir: &Path, data: &[u8]) -> Option<String> {
    if data.len() > artwork::MAX_BYTES {
        return None;
    }
    let (extension, _) = artwork::format(data)?;
    let digest = hex::encode(Sha256::digest(data));
    let name = format!("{}.{extension}", &digest[..40]);
    let target = dir.join(&name);
    if !target.is_file() {
        std::fs::create_dir_all(dir).ok()?;
        let partial = Partial(dir.join(format!(".{}", super::nonce())));
        std::fs::write(&partial.0, data).ok()?;
        std::fs::rename(&partial.0, &target).ok()?;
    }
    Some(format!("covers/{name}"))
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
