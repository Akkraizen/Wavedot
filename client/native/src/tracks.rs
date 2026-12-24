use lofty::{
    file::{AudioFile, TaggedFileExt},
    picture::PictureType,
    tag::{ItemKey, Tag},
};
use std::path::{Path, PathBuf};
use wavedot_model::Track;

pub struct LocalTrack {
    pub track: Track,
    pub album: String,
    pub path: PathBuf,
    pub pictured: bool,
}

pub fn scan(folder: &Path) -> Vec<LocalTrack> {
    let mut tracks = vec![];
    let mut folders = vec![folder.to_owned()];
    while let Some(current) = folders.pop() {
        for entry in std::fs::read_dir(current).into_iter().flatten().flatten() {
            let (path, Ok(kind)) = (entry.path(), entry.file_type()) else {
                continue;
            };
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() && supported(&path) {
                tracks.extend(describe(folder, &path));
            }
        }
    }
    tracks.sort_by_cached_key(|t| {
        (
            t.track.artist.to_lowercase(),
            t.album.to_lowercase(),
            t.track.title.to_lowercase(),
            t.track.id.key.clone(),
        )
    });
    tracks
}

fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "mp3" | "flac" | "m4a" | "mp4" | "wav" | "ogg" | "opus" | "webm"
            )
        })
}

fn describe(folder: &Path, path: &Path) -> Option<LocalTrack> {
    let key = path.strip_prefix(folder).ok()?.to_str()?;
    let stem = path.file_stem()?.to_str()?;
    let (artist, title) = stem.split_once(" - ").unwrap_or(("", stem));
    let mut local = LocalTrack {
        track: Track::new(key, title, artist),
        album: String::new(),
        path: path.to_owned(),
        pictured: false,
    };
    local.track.id.source = "device".into();
    if let Ok(Ok(file)) = std::panic::catch_unwind(|| lofty::read_from_path(path)) {
        let millis = file.properties().duration().as_millis() as u64;
        local.track.duration = (millis >= 500).then_some((millis + 500) / 1000);
        let tags: Vec<&Tag> = file.primary_tag().into_iter().chain(file.tags()).collect();
        if let Some(title) = values(&tags, ItemKey::TrackTitle) {
            local.track.title = title;
        }
        if let Some(artist) = values(&tags, ItemKey::TrackArtist) {
            local.track.artist = artist;
        }
        local.album = values(&tags, ItemKey::AlbumTitle).unwrap_or_default();
        local.pictured = tags.iter().any(|tag| !tag.pictures().is_empty());
    }
    Some(local)
}

pub fn picture(path: &Path) -> Option<Vec<u8>> {
    let file = std::panic::catch_unwind(|| lofty::read_from_path(path))
        .ok()?
        .ok()?;
    file.tags()
        .iter()
        .flat_map(|tag| tag.pictures())
        .max_by_key(|picture| picture.pic_type() == PictureType::CoverFront)
        .map(|picture| picture.data().to_vec())
}

fn values(tags: &[&Tag], key: ItemKey) -> Option<String> {
    tags.iter().find_map(|tag| {
        let found: Vec<_> = tag
            .get_strings(key)
            .map(|value| value.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|value| !value.is_empty())
            .collect();
        (!found.is_empty()).then(|| found.join(", "))
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use lofty::{
        config::WriteOptions,
        picture::{MimeType, Picture},
        tag::{Accessor, TagExt, TagType},
    };

    pub fn wav(seconds: u32) -> Vec<u8> {
        let size = seconds * 8000;
        let mut data = b"RIFF".to_vec();
        data.extend((36 + size).to_le_bytes());
        data.extend(b"WAVEfmt ");
        data.extend(16u32.to_le_bytes());
        data.extend(1u16.to_le_bytes());
        data.extend(1u16.to_le_bytes());
        data.extend(8000u32.to_le_bytes());
        data.extend(8000u32.to_le_bytes());
        data.extend(1u16.to_le_bytes());
        data.extend(8u16.to_le_bytes());
        data.extend(b"data");
        data.extend(size.to_le_bytes());
        data.extend((0..size).map(|i| if i / 10 % 2 == 0 { 200 } else { 56 }));
        data
    }

    fn cover() -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(vec![]);
        image::RgbImage::from_pixel(300, 200, image::Rgb([200, 40, 90]))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn reads_tags_and_falls_back_to_file_names() {
        let dir = tempfile::tempdir().unwrap();
        let album = dir.path().join("Album");
        std::fs::create_dir(&album).unwrap();
        std::fs::write(dir.path().join("Band - Plain.wav"), wav(1)).unwrap();
        std::fs::write(dir.path().join("notes.txt"), "text").unwrap();
        std::fs::write(dir.path().join(".hidden.wav"), wav(1)).unwrap();
        std::fs::write(dir.path().join("broken.mp3"), "text").unwrap();
        let tagged = album.join("x.wav");
        std::fs::write(&tagged, wav(2)).unwrap();
        let mut tag = Tag::new(TagType::Id3v2);
        tag.set_title("  Tagged   Title ".into());
        tag.set_artist("Singer".into());
        tag.set_album("Record".into());
        tag.push_picture(
            Picture::unchecked(cover())
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::Png)
                .build(),
        );
        tag.save_to_path(&tagged, WriteOptions::default()).unwrap();

        let tracks = scan(dir.path());
        let shown: Vec<_> = tracks
            .iter()
            .map(|t| {
                (
                    t.track.title.as_str(),
                    t.track.artist.as_str(),
                    t.album.as_str(),
                    t.track.duration,
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("broken", "", "", None),
                ("Plain", "Band", "", Some(1)),
                ("Tagged Title", "Singer", "Record", Some(2)),
            ]
        );
        assert!(tracks.iter().all(|t| t.track.valid()));
        assert_eq!(dir.path().join(&tracks[2].track.id.key), tagged);
        assert!(tracks[2].pictured && !tracks[1].pictured);
        assert_eq!(picture(&tracks[2].path), Some(cover()));
        assert_eq!(picture(&tracks[1].path), None);
    }
}
