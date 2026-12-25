use crate::{MediaId, Track};
use serde::{Deserialize, Serialize};

pub const MAX_TITLE: usize = 200;
pub const MAX_ARTIST: usize = 100;
pub const MAX_ARTISTS: usize = 10;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Artwork {
    #[default]
    Keep,
    Reset,
    Use(String),
}

impl Artwork {
    pub fn apply(self, current: Option<String>) -> Result<Option<String>, &'static str> {
        match self {
            Artwork::Keep => Ok(current),
            Artwork::Reset => Ok(None),
            Artwork::Use(path) if local_artwork(&path) => Ok(Some(path)),
            Artwork::Use(_) => Err("Invalid artwork"),
        }
    }
}

pub fn local_artwork(path: &str) -> bool {
    stored_image(path, "artwork")
}

pub fn local_cover(path: &str) -> bool {
    stored_image(path, "covers")
}

fn stored_image(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .and_then(|rest| rest.strip_prefix('/'))
        .and_then(|name| name.rsplit_once('.'))
        .is_some_and(|(stem, extension)| {
            stem.len() == 40
                && stem
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                && matches!(extension, "png" | "jpg" | "gif" | "webp")
        })
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackEdit {
    #[serde(flatten)]
    pub id: MediaId,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub cover: Option<String>,
}

impl TrackEdit {
    pub fn is_empty(&self) -> bool {
        self.title.is_none() && self.artist.is_none() && self.cover.is_none()
    }

    pub fn apply(&self, track: &Track) -> Track {
        Track {
            title: self.title.clone().unwrap_or_else(|| track.title.clone()),
            artist: self.artist.clone().unwrap_or_else(|| track.artist.clone()),
            artists: self.artist.as_ref().map_or_else(
                || track.artists.clone(),
                |artist| artist.split(", ").map(String::from).collect(),
            ),
            cover: self.cover.clone().or_else(|| track.cover.clone()),
            ..track.clone()
        }
    }
}

pub fn normalize(value: &str, max: usize) -> Option<String> {
    let joined = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = joined.chars().take(max).collect();
    let text = cut.trim_end();
    (!text.is_empty()).then(|| text.to_string())
}

pub fn artists(value: &str) -> Option<String> {
    let names: Vec<_> = value
        .split(',')
        .filter_map(|name| normalize(name, MAX_ARTIST))
        .take(MAX_ARTISTS)
        .collect();
    (!names.is_empty()).then(|| names.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_collapsed_and_limited() {
        assert_eq!(
            normalize("  Big \n  Song ", 200).as_deref(),
            Some("Big Song")
        );
        assert_eq!(normalize("   ", 200), None);
        assert_eq!(normalize("ab cd", 3).as_deref(), Some("ab"));
        assert_eq!(
            artists(" One ,, Two  Three ,").as_deref(),
            Some("One, Two Three")
        );
        let many = (0..20).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        assert_eq!(artists(&many).unwrap().split(", ").count(), MAX_ARTISTS);
    }

    #[test]
    fn only_local_artwork_names_are_accepted() {
        let name = format!("artwork/{}.png", "a1".repeat(20));
        assert!(local_artwork(&name));
        assert!(!local_artwork(&name.replace("png", "svg")));
        assert!(!local_artwork(&name.replace("a1", "A1")));
        assert!(!local_artwork("artwork/../library.json"));
        assert!(!local_artwork("https://example.test/a.png"));
        assert!(!local_artwork(&name.replace("artwork", "covers")));
        assert!(local_cover(&name.replace("artwork", "covers")));
        assert_eq!(
            Artwork::Use("artwork/x.png".into()).apply(None),
            Err("Invalid artwork")
        );
        assert_eq!(Artwork::Keep.apply(Some(name.clone())), Ok(Some(name)));
    }
}
