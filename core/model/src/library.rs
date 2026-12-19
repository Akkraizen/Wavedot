use crate::{MediaId, Queue, Repeat, Track};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub language: String,
    pub color_effect: ColorEffect,
    pub compact: bool,
    pub reduced_motion: bool,
    pub hide_snow: bool,
    pub black: bool,
    pub round_art: bool,
    pub no_resume: bool,
    pub single: bool,
    pub skip_back: bool,
    pub no_history: bool,
    pub hide_recent: bool,
    pub hide_feeds: bool,
    pub hide_art: bool,
    pub device_search: bool,
    pub start: Start,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorEffect {
    #[default]
    Static,
    Flow,
    Beat,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Start {
    #[default]
    Library,
    Search,
    Artists,
    History,
    Stats,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub favorites: Vec<Track>,
    pub playlists: BTreeMap<String, Vec<Track>>,
    pub queue: Queue,
    pub recent: Vec<Track>,
    pub listens: Vec<Track>,
    pub options: Options,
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
    Extend { tracks: Vec<Track> },
    Select { index: usize },
    Advance { previous: bool, ended: bool },
    Shuffle,
    Repeat,
    Clear,
    Progress { id: MediaId, position: u64 },
    Played { id: MediaId },
    Options { options: Options },
    ClearHistory,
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
            Change::Extend { tracks }
                if q.current().is_some() && tracks.iter().all(Track::valid) =>
            {
                if let Some(list) = &mut q.original {
                    list.extend_from_slice(&tracks);
                } else {
                    let trim = q.index.saturating_sub(100);
                    q.tracks.drain(..trim);
                    q.index -= trim;
                }
                q.tracks.extend(tracks);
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
                q.position = if self.options.no_resume { 0 } else { position }
            }
            Change::Played { id } if q.current().is_some_and(|t| t.id == id) => {
                if !self.options.no_history {
                    let track = q.current().unwrap();
                    insert(&mut self.recent, track.clone());
                    self.recent.truncate(50);
                    self.listens.insert(0, track.clone());
                    self.listens.truncate(200);
                }
            }
            Change::Options { options }
                if matches!(options.language.as_str(), "" | "system" | "en" | "ru") =>
            {
                if options.no_resume {
                    q.position = 0;
                }
                self.options = options;
            }
            Change::ClearHistory => {
                self.recent.clear();
                self.listens.clear();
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
    fn language_and_color_preferences_are_validated_together() {
        let mut library = Library::default();
        assert!(matches!(library.options.color_effect, ColorEffect::Static));
        for (language, valid) in [("ru", true), ("unknown", false)] {
            let change = Change::Options {
                options: Options {
                    language: language.into(),
                    color_effect: ColorEffect::Beat,
                    ..Default::default()
                },
            };
            assert_eq!(library.change(change, |_| 0).is_ok(), valid);
        }
        assert_eq!(library.options.language, "ru");
        assert!(matches!(library.options.color_effect, ColorEffect::Beat));
    }
    #[test]
    fn history_keeps_replays_and_respects_privacy() {
        let mut library = Library::default();
        let mut t = Track::new("one", "Song", "Artist");
        t.id.source = "device".into();
        library.queue.tracks.push(t.clone());
        library.queue.position = 19;
        for _ in 0..203 {
            library
                .change(Change::Played { id: t.id.clone() }, |_| 0)
                .unwrap();
        }
        assert_eq!(library.recent.len(), 1);
        assert_eq!(library.listens.len(), 200);
        library
            .change(
                Change::Options {
                    options: Options {
                        no_resume: true,
                        no_history: true,
                        ..Default::default()
                    },
                },
                |_| 0,
            )
            .unwrap();
        library
            .change(
                Change::Progress {
                    id: t.id.clone(),
                    position: 23,
                },
                |_| 0,
            )
            .unwrap();
        assert_eq!(library.queue.position, 0);
        library.change(Change::ClearHistory, |_| 0).unwrap();
        library.change(Change::Played { id: t.id }, |_| 0).unwrap();
        assert!(library.listens.is_empty() && library.recent.is_empty());
        assert_eq!(library.queue.tracks.len(), 1);
    }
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

#[cfg(test)]
mod station_tests {
    use super::*;
    #[test]
    fn refill_preserves_playback_and_bounds_previous_tracks() {
        let mut library = Library::default();
        let track = |n: usize| {
            let mut t = Track::new(n.to_string(), "Song", "Artist");
            t.id.source = "mix".into();
            t
        };
        library
            .change(
                Change::Play {
                    tracks: (0..125).map(track).collect(),
                    index: 122,
                },
                |_| 0,
            )
            .unwrap();
        library.queue.position = 19;
        assert!(!library
            .change(
                Change::Extend {
                    tracks: vec![track(125)]
                },
                |_| 0
            )
            .unwrap());
        assert_eq!(library.queue.index, 100);
        assert_eq!(library.queue.current().unwrap().id.key, "122");
        assert_eq!(library.queue.position, 19);
        assert_eq!(library.queue.tracks.last().unwrap().id.key, "125");
    }
}
