use crate::edit::{artists, normalize, Artwork, TrackEdit, MAX_TITLE};
use crate::playlist::{reorder, stored, Playlist, DEFAULT_PLAYLIST, MAX_PLAYLIST_TITLE};
use crate::{MediaId, Queue, Repeat, Track};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};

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
    #[serde(deserialize_with = "stored")]
    pub playlists: Vec<Playlist>,
    pub edits: Vec<TrackEdit>,
    pub serial: u64,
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
    Favorite {
        track: Track,
    },
    Import {
        tracks: Vec<Track>,
    },
    Create {
        name: String,
        #[serde(default)]
        tracks: Vec<Track>,
    },
    Update {
        playlist: String,
        name: String,
        #[serde(default)]
        cover: Artwork,
    },
    Delete {
        playlist: String,
    },
    MovePlaylist {
        playlist: String,
        to: usize,
    },
    Add {
        playlist: String,
        track: Track,
    },
    Remove {
        playlist: String,
        id: MediaId,
    },
    MoveTrack {
        playlist: String,
        id: MediaId,
        to: usize,
    },
    Edit {
        track: Track,
        title: String,
        artist: String,
        #[serde(default)]
        cover: Artwork,
    },
    Restore {
        id: MediaId,
    },
    Play {
        tracks: Vec<Track>,
        index: usize,
    },
    Enqueue {
        track: Track,
    },
    Extend {
        tracks: Vec<Track>,
    },
    Select {
        index: usize,
    },
    Advance {
        previous: bool,
        ended: bool,
    },
    Shuffle,
    Repeat,
    Clear,
    Progress {
        id: MediaId,
        position: u64,
    },
    Played {
        id: MediaId,
    },
    Options {
        options: Options,
    },
    ClearHistory,
    Appearance {
        mode: String,
        accent: String,
    },
}

fn insert(list: &mut Vec<Track>, track: Track) {
    list.retain(|t| t.id != track.id);
    list.insert(0, track);
}

fn find<'a>(playlists: &'a mut [Playlist], id: &str) -> Result<&'a mut Playlist, &'static str> {
    playlists
        .iter_mut()
        .find(|p| p.id == id)
        .ok_or("Unknown playlist")
}

fn unique(tracks: Vec<Track>) -> Vec<Track> {
    let mut seen = HashSet::new();
    tracks
        .into_iter()
        .filter(|t| t.valid() && seen.insert(t.id.clone()))
        .collect()
}

impl Library {
    pub fn edit(&self, id: &MediaId) -> Option<&TrackEdit> {
        self.edits.iter().find(|e| e.id == *id)
    }

    pub fn shown(&self, track: &Track) -> Track {
        self.edit(&track.id)
            .map_or_else(|| track.clone(), |e| e.apply(track))
    }

    pub fn artwork(&self) -> BTreeSet<String> {
        self.edits
            .iter()
            .filter_map(|e| e.cover.clone())
            .chain(self.playlists.iter().filter_map(|p| p.cover.clone()))
            .collect()
    }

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
                let mut ids: HashSet<_> = self.favorites.iter().map(|t| t.id.clone()).collect();
                self.favorites.extend(
                    tracks
                        .into_iter()
                        .filter(|t| t.valid() && ids.insert(t.id.clone())),
                );
            }
            Change::Create { name, tracks } => {
                self.serial += 1;
                self.playlists.insert(
                    0,
                    Playlist {
                        id: format!("p{}", self.serial),
                        title: normalize(&name, MAX_PLAYLIST_TITLE)
                            .unwrap_or_else(|| DEFAULT_PLAYLIST.into()),
                        cover: None,
                        tracks: unique(tracks),
                    },
                );
            }
            Change::Update {
                playlist,
                name,
                cover,
            } => {
                let target = find(&mut self.playlists, &playlist)?;
                target.cover = cover.apply(target.cover.take())?;
                if let Some(title) = normalize(&name, MAX_PLAYLIST_TITLE) {
                    target.title = title;
                }
            }
            Change::Delete { playlist } => self.playlists.retain(|p| p.id != playlist),
            Change::MovePlaylist { playlist, to } => {
                let from = self
                    .playlists
                    .iter()
                    .position(|p| p.id == playlist)
                    .ok_or("Unknown playlist")?;
                reorder(&mut self.playlists, from, to);
            }
            Change::Add { playlist, track } if track.valid() => {
                let target = find(&mut self.playlists, &playlist)?;
                if target.tracks.iter().any(|t| t.id == track.id) {
                    return Err("Already in this playlist");
                }
                target.tracks.push(track);
            }
            Change::Remove { playlist, id } => {
                find(&mut self.playlists, &playlist)?
                    .tracks
                    .retain(|t| t.id != id);
            }
            Change::MoveTrack { playlist, id, to } => {
                let tracks = &mut find(&mut self.playlists, &playlist)?.tracks;
                let from = tracks
                    .iter()
                    .position(|t| t.id == id)
                    .ok_or("Track is not in this playlist")?;
                reorder(tracks, from, to);
            }
            Change::Edit {
                track,
                title,
                artist,
                cover,
            } if track.valid() => {
                let current = self.edit(&track.id).cloned().unwrap_or_default();
                let edit = TrackEdit {
                    cover: cover.apply(current.cover)?,
                    title: normalize(&title, MAX_TITLE).filter(|t| *t != track.title),
                    artist: artists(&artist).filter(|a| *a != track.artist),
                    id: track.id,
                };
                self.edits.retain(|e| e.id != edit.id);
                if !edit.is_empty() {
                    self.edits.insert(0, edit);
                }
            }
            Change::Restore { id } => self.edits.retain(|e| e.id != id),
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
    fn song(source: &str, key: &str) -> Track {
        let mut track = Track::new(key, format!("Song {key}"), "Band");
        track.id.source = source.into();
        track
    }

    fn apply(library: &mut Library, change: Change) {
        library.change(change, |_| 0).unwrap();
    }

    fn create(library: &mut Library, name: &str, tracks: Vec<Track>) -> String {
        apply(
            library,
            Change::Create {
                name: name.into(),
                tracks,
            },
        );
        library.playlists[0].id.clone()
    }

    fn keys(playlist: &Playlist) -> Vec<&str> {
        playlist.tracks.iter().map(|t| t.id.key.as_str()).collect()
    }

    fn cover(n: u8) -> String {
        format!("artwork/{}.png", format!("{n:02x}").repeat(20))
    }

    #[test]
    fn playlists_keep_a_manual_order() {
        let mut library = Library::default();
        let a = song("device", "a");
        let first = create(&mut library, "  Road \n trip ", vec![a.clone(), a.clone()]);
        let second = create(&mut library, " ", vec![]);
        assert_ne!(first, second);
        assert_eq!(library.playlists[0].title, DEFAULT_PLAYLIST);
        assert_eq!(library.playlists[1].title, "Road trip");
        assert_eq!(keys(&library.playlists[1]), ["a"]);
        apply(
            &mut library,
            Change::MovePlaylist {
                playlist: second.clone(),
                to: 9,
            },
        );
        assert_eq!(library.playlists[1].id, second);
        for key in ["b", "c"] {
            apply(
                &mut library,
                Change::Add {
                    playlist: first.clone(),
                    track: song("device", key),
                },
            );
        }
        assert_eq!(
            library.change(
                Change::Add {
                    playlist: first.clone(),
                    track: a.clone(),
                },
                |_| 0
            ),
            Err("Already in this playlist")
        );
        apply(
            &mut library,
            Change::MoveTrack {
                playlist: first.clone(),
                id: song("device", "c").id,
                to: 0,
            },
        );
        assert_eq!(keys(&library.playlists[0]), ["c", "a", "b"]);
        apply(
            &mut library,
            Change::Update {
                playlist: first.clone(),
                name: "".into(),
                cover: Artwork::Use(cover(1)),
            },
        );
        assert_eq!(library.playlists[0].title, "Road trip");
        assert_eq!(library.artwork(), BTreeSet::from([cover(1)]));
        apply(
            &mut library,
            Change::Delete {
                playlist: first.clone(),
            },
        );
        assert!(library.artwork().is_empty());
        assert_eq!(
            library.change(
                Change::Remove {
                    playlist: first,
                    id: a.id
                },
                |_| 0
            ),
            Err("Unknown playlist")
        );
    }

    #[test]
    fn edits_overlay_the_source_metadata() {
        let mut library = Library::default();
        let mut track = song("device", "a");
        track.cover = Some("https://example.test/a.jpg".into());
        let edit = |title: &str, artist: &str, cover| Change::Edit {
            track: track.clone(),
            title: title.into(),
            artist: artist.into(),
            cover,
        };
        apply(&mut library, edit("Song a", " Band ", Artwork::Keep));
        assert!(library.edits.is_empty());
        apply(
            &mut library,
            edit(" Better ", "One,Two", Artwork::Use(cover(2))),
        );
        let shown = library.shown(&track);
        assert_eq!(shown.title, "Better");
        assert_eq!(shown.artist, "One, Two");
        assert_eq!(shown.artists, ["One", "Two"]);
        assert_eq!(shown.cover, Some(cover(2)));
        apply(&mut library, edit("Better", "Band", Artwork::Keep));
        let shown = library.shown(&track);
        assert_eq!(shown.artist, "Band");
        assert_eq!(shown.cover, Some(cover(2)));
        assert_eq!(library.edits.len(), 1);
        apply(&mut library, edit("Song a", "", Artwork::Reset));
        assert!(library.edits.is_empty());
        apply(&mut library, edit("Other", "", Artwork::Keep));
        apply(
            &mut library,
            Change::Restore {
                id: track.id.clone(),
            },
        );
        assert_eq!(library.shown(&track).title, "Song a");
        assert!(library
            .change(edit("x", "", Artwork::Use("../x.png".into())), |_| 0)
            .is_err());
    }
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
