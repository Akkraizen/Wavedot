use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MediaId {
    pub source: String,
    pub key: String,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Track {
    #[serde(flatten)]
    pub id: MediaId,
    pub title: String,
    pub artist: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artists: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    pub duration: Option<u64>,
    pub cover: Option<String>,
}

impl Track {
    pub fn new(
        key: impl Into<String>,
        title: impl Into<String>,
        artist: impl Into<String>,
    ) -> Self {
        Self {
            id: MediaId {
                source: String::new(),
                key: key.into(),
            },
            title: title.into(),
            artist: artist.into(),
            ..Self::default()
        }
    }

    pub fn valid(&self) -> bool {
        !self.id.key.is_empty()
            && self.id.key.len() <= 512
            && !self.title.trim().is_empty()
            && !self.id.source.is_empty()
            && self.id.source.len() <= 64
            && self
                .id
                .source
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    }
}
