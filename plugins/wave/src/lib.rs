use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use wavedot_plugin_api::*;

struct Wave;

pub fn plugin() -> Box<dyn Plugin> {
    Box::new(Wave)
}

#[async_trait]
impl Plugin for Wave {
    fn manifest(&self) -> Manifest {
        Manifest {
            description: "Find new music and artists",
            station: Some("Wavedot Wave"),
            fields: vec![Field::new("pool", "Music selection")
                .choices(&["discover", "local"])
                .tuning()],
            ..Manifest::new("wave", "Wavedot Wave", env!("CARGO_PKG_VERSION"))
        }
    }

    fn locales(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("en", include_str!("locales/en.json")),
            ("ru", include_str!("locales/ru.json")),
        ]
    }

    fn mix_scope(&self, ctx: &Context) -> Option<MixScope> {
        Some(if ctx.setting("pool").ok() == Some("local") {
            MixScope::Library
        } else {
            MixScope::Discovery
        })
    }

    async fn recommend(&self, ctx: &Context, input: MixInput<'_>) -> Result<Vec<MediaId>> {
        Ok(rank(
            input,
            matches!(self.mix_scope(ctx), Some(MixScope::Discovery)),
        ))
    }
}

fn normalize(value: &str) -> String {
    let lower = value.trim().to_lowercase();
    let key: String = lower.chars().filter(|c| c.is_alphanumeric()).collect();
    if key.is_empty() {
        lower
    } else {
        key
    }
}

fn artist(t: &Track) -> String {
    normalize(t.artists.first().unwrap_or(&t.artist))
}

fn song(t: &Track) -> (String, String) {
    (artist(t), normalize(&t.title))
}

fn rank(input: MixInput<'_>, discovery: bool) -> Vec<MediaId> {
    let (library, catalog) = input.candidates.split_at(input.library_count);
    let mut ids = HashSet::new();
    let mut recordings = HashSet::new();
    let mut familiar = HashSet::new();
    let saved = if discovery { library } else { &[] };
    for t in input.favorites.iter().chain(input.recent).chain(saved) {
        ids.insert(&t.id);
        recordings.insert(song(t));
        familiar.insert(artist(t));
        familiar.extend(t.artists.iter().map(|name| normalize(name)));
    }
    let mut pool = Vec::new();
    for t in if discovery { catalog } else { library } {
        if !ids.insert(&t.id) || !recordings.insert(song(t)) {
            continue;
        }
        let name = artist(t);
        let mut hash = DefaultHasher::new();
        (input.seed, input.round, &t.id).hash(&mut hash);
        pool.push((
            name.is_empty() || familiar.contains(&name),
            hash.finish(),
            name,
            &t.id,
        ));
    }
    let mut used = HashSet::new();
    let mut previous = input.recent.first().map(artist).unwrap_or_default();
    let mut result = Vec::new();
    while result.len() < 8 && !pool.is_empty() {
        let index = pool
            .iter()
            .enumerate()
            .min_by_key(|(_, (known, tie, name, _))| {
                (
                    !name.is_empty() && *name == previous,
                    used.contains(name),
                    *known,
                    *tie,
                )
            })
            .unwrap()
            .0;
        let (_, _, name, id) = pool.swap_remove(index);
        used.insert(name.clone());
        previous = name;
        result.push(id.clone());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn track(key: usize, name: &str) -> Track {
        let mut t = Track::new(key.to_string(), format!("Song {key}"), name);
        t.id.source = "source".into();
        t
    }

    fn input<'a>(candidates: &'a [Track], library_count: usize) -> MixInput<'a> {
        MixInput {
            candidates,
            library_count,
            favorites: &[],
            recent: &[],
            round: 1,
            seed: 1,
        }
    }

    #[test]
    fn discovery_is_the_default_and_never_uses_saved_tracks_as_filler() {
        let mut ctx = Context {
            settings: Default::default(),
            http: reqwest::Client::new(),
        };
        assert!(matches!(Wave.mix_scope(&ctx), Some(MixScope::Discovery)));
        ctx.settings.insert("pool".into(), "local".into());
        assert!(matches!(Wave.mix_scope(&ctx), Some(MixScope::Library)));
        let mut candidates: Vec<_> = (0..1000).map(|i| track(i, "Artist")).collect();
        assert!(rank(input(&candidates, 1000), true).is_empty());
        candidates.push(track(1000, "New"));
        assert_eq!(
            rank(input(&candidates, 1000), true),
            [candidates[1000].id.clone()]
        );
    }

    #[test]
    fn rejects_known_ids_and_recordings_across_sources_and_prefers_new_artists() {
        let mut copy = track(1, " ARTIST ");
        copy.id.source = "other".into();
        copy.title = "Song-1!".into();
        let mut renamed = track(2, "Different");
        renamed.title = "Renamed".into();
        let library = vec![
            track(1, "Artist"),
            copy,
            renamed,
            track(3, "Familiar"),
            track(4, "Fresh"),
            track(5, "Saved"),
        ];
        let recent = [track(2, "Familiar")];
        let favorites = [track(5, "Saved")];
        let order = rank(
            MixInput {
                favorites: &favorites,
                recent: &recent,
                ..input(&library, 1)
            },
            true,
        );
        assert_eq!(order, [library[4].id.clone(), library[3].id.clone()]);
    }

    #[test]
    fn explicit_library_mode_filters_favorites_and_recent_tracks() {
        let tracks = [track(1, "A"), track(2, "A"), track(3, "B")];
        let order = rank(
            MixInput {
                favorites: &tracks[..1],
                recent: &tracks[1..2],
                ..input(&tracks, 3)
            },
            false,
        );
        assert_eq!(order, [tracks[2].id.clone()]);
    }

    #[test]
    fn one_track_per_artist_when_there_are_enough_artists() {
        let tracks: Vec<_> = (0..32)
            .map(|i| track(i, &format!("Artist {}", i % 8)))
            .collect();
        let batch = rank(input(&tracks, 0), true);
        let artists: HashSet<_> = batch
            .iter()
            .map(|id| id.key.parse::<usize>().unwrap() % 8)
            .collect();
        assert_eq!(artists.len(), 8);
    }
}
