use crate::{MediaId, Queue, Repeat, Track};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub favorites: Vec<Track>,
    pub playlists: BTreeMap<String, Vec<Track>>,
    pub queue: Queue,
    pub recent: Vec<Track>,
    pub accent: String,
    pub mode: String,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Change {
    Favorite { track: Track },
    Import { tracks: Vec<Track> },
    Create { name: String },
    Delete { name: String },
    Add { name: String, track: Track },
    Remove { name: String, id: MediaId },
    Play { tracks: Vec<Track>, index: usize },
    Enqueue { track: Track },
    Select { index: usize },
    Advance { previous: bool, ended: bool },
    Shuffle,
    Repeat,
    Clear,
    Progress { id: MediaId, position: u64 },
    Played { id: MediaId },
    Appearance { mode: String, accent: String },
}

fn insert(list: &mut Vec<Track>, track: Track) {
    list.retain(|t| t.id != track.id);
    list.insert(0, track);
}

impl Library {
    pub fn change(
        &mut self,
        change: Change,
        pick: impl FnMut(usize) -> usize,
    ) -> Result<bool, &'static str> {
        let q = &mut self.queue;
        match change {
            Change::Favorite { track } if track.valid() => {
                if let Some(i) = self.favorites.iter().position(|t| t.id == track.id) {
                    self.favorites.remove(i);
                } else {
                    self.favorites.insert(0, track);
                }
            }
            Change::Import { tracks } => {
                let mut ids: std::collections::HashSet<_> =
                    self.favorites.iter().map(|t| t.id.clone()).collect();
                self.favorites.extend(
                    tracks
                        .into_iter()
                        .filter(|t| t.valid() && ids.insert(t.id.clone())),
                );
            }
            Change::Create { name } if !name.trim().is_empty() && name.len() <= 128 => {
                if self.playlists.contains_key(&name) {
                    return Err("Playlist already exists");
                }
                self.playlists.insert(name, vec![]);
            }
            Change::Delete { name } => {
                self.playlists.remove(&name);
            }
            Change::Add { name, track } if track.valid() => insert(
                self.playlists.get_mut(&name).ok_or("Unknown playlist")?,
                track,
            ),
            Change::Remove { name, id } => self
                .playlists
                .get_mut(&name)
                .ok_or("Unknown playlist")?
                .retain(|t| t.id != id),
            Change::Play { tracks, index }
                if index < tracks.len() && tracks.iter().all(Track::valid) =>
            {
                *q = Queue {
                    tracks,
                    index,
                    repeat: q.repeat,
                    ..Queue::default()
                };
                return Ok(true);
            }
            Change::Enqueue { track } if track.valid() => {
                if let Some(list) = &mut q.original {
                    list.push(track.clone());
                }
                q.tracks.push(track);
            }
            Change::Select { index } if q.select(index) => return Ok(true),
            Change::Advance { previous, ended } => return Ok(q.advance(previous, ended)),
            Change::Shuffle => q.shuffle(pick),
            Change::Repeat => {
                q.repeat = match q.repeat {
                    Repeat::Off => Repeat::All,
                    Repeat::All => Repeat::One,
                    Repeat::One => Repeat::Off,
                }
            }
            Change::Clear => *q = Queue::default(),
            Change::Progress { id, position } if q.current().is_some_and(|t| t.id == id) => {
                q.position = position
            }
            Change::Played { id } if q.current().is_some_and(|t| t.id == id) => {
                insert(&mut self.recent, q.current().unwrap().clone());
                self.recent.truncate(50);
            }
            Change::Appearance { mode, accent }
                if matches!(mode.as_str(), "light" | "dark" | "system") =>
            {
                self.mode = mode;
                self.accent = accent;
            }
            _ => return Err("Invalid library change"),
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_key_from_two_plugins_is_distinct() {
        let mut library = Library::default();
        let mut track = Track::new("1", "One", "Test");
        track.id.source = "source-a".into();
        let mut other = track.clone();
        other.id.source = "source-b".into();
        library
            .change(
                Change::Import {
                    tracks: vec![track.clone(), other, track.clone()],
                },
                |_| 0,
            )
            .unwrap();
        assert_eq!(library.favorites.len(), 2);
        library.change(Change::Favorite { track }, |_| 0).unwrap();
        assert_eq!(library.favorites[0].id.source, "source-b");
    }
}
