use crate::Track;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

pub const DEFAULT_PLAYLIST: &str = "New playlist";
pub const MAX_PLAYLIST_TITLE: usize = 100;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    pub id: String,
    pub title: String,
    pub cover: Option<String>,
    pub tracks: Vec<Track>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Stored {
    Ordered(Vec<Playlist>),
    Named(BTreeMap<String, Vec<Track>>),
}

pub(crate) fn stored<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<Playlist>, D::Error> {
    Ok(match Stored::deserialize(input)? {
        Stored::Ordered(list) => list,
        Stored::Named(named) => named
            .into_iter()
            .enumerate()
            .map(|(index, (title, tracks))| Playlist {
                id: format!("named-{index}"),
                title,
                cover: None,
                tracks,
            })
            .collect(),
    })
}

pub(crate) fn reorder<T>(list: &mut Vec<T>, from: usize, to: usize) {
    let item = list.remove(from);
    list.insert(to.min(list.len()), item);
}
