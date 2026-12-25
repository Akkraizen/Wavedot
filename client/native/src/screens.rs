use crate::{
    core::{Core, Feed, List, Route, Tracks},
    data::Plugin,
    page::{Back, Page, Row},
    player::clock,
    sheets::{Choice, Choose, Picker, Sheet},
    theme, ui,
    words::{fill, host, plural, tr},
};
use serde_json::json;
use std::{
    collections::{BTreeMap, HashSet},
    rc::Rc,
    time::Duration,
};
use wavedot_model::{ColorEffect, Options, Start, Track};

pub fn tint(title: &str) -> i32 {
    (title.chars().map(|c| c as u32 as u64).sum::<u64>() % 3) as i32
}

fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let first = words.first().and_then(|word| word.chars().next());
    let last = words
        .get(1..)
        .and_then(|rest| rest.last())
        .and_then(|word| word.chars().next());
    first
        .into_iter()
        .chain(last)
        .flat_map(char::to_uppercase)
        .collect()
}

fn matches(track: &Track, term: &str) -> bool {
    let album = track.album.as_deref().unwrap_or_default();
    format!("{} {} {album}", track.title, track.artist)
        .to_lowercase()
        .contains(&term.trim().to_lowercase())
}

fn rank<K: Ord + Clone>(
    plays: &[Track],
    key: impl Fn(&Track) -> Option<K>,
) -> Vec<(K, &Track, usize)> {
    let mut order: Vec<(K, &Track, usize)> = vec![];
    let mut places: BTreeMap<K, usize> = BTreeMap::new();
    for track in plays {
        let Some(key) = key(track) else { continue };
        let place = *places.entry(key.clone()).or_insert_with(|| {
            order.push((key, track, 0));
            order.len() - 1
        });
        order[place].2 += 1;
    }
    order.sort_by_key(|(_, _, n)| std::cmp::Reverse(*n));
    order
}

type Setting = (
    &'static str,
    &'static str,
    bool,
    fn(&mut Options) -> &mut bool,
);

impl Core {
    pub fn credits(&self, track: &Track) -> Vec<String> {
        if self.is_live(track) {
            return vec![];
        }
        let track = self.shown(track);
        if !track.artists.is_empty() {
            let mut seen = HashSet::new();
            return track
                .artists
                .iter()
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty() && seen.insert(name.clone()))
                .collect();
        }
        let name = track.artist.trim();
        if name.is_empty() || (track.id.source == "device" && name == "On this device") {
            return vec![];
        }
        vec![name.to_owned()]
    }

    pub fn artist_label(&self, track: &Track) -> String {
        let local = matches!(track.id.source.as_str(), "device" | crate::core::FOLDER);
        if local && self.credits(track).is_empty() {
            tr("library.device")
        } else {
            self.shown(track).artist.clone()
        }
    }

    pub fn open_artist(&mut self, track: &Track) {
        let names = self.credits(track);
        match names.as_slice() {
            [] => {}
            [name] => self.go_artist(name.clone(), Some(track.clone())),
            _ => self.open(Sheet::Artists(track.clone())),
        }
    }

    pub fn go_artist(&mut self, name: String, track: Option<Track>) {
        let from = match &self.route {
            Route::Artist { from, .. } => from.clone(),
            route => Box::new(route.clone()),
        };
        self.artist_likes = false;
        self.go(Route::Artist { name, track, from });
    }

    fn source_name(&self, id: &str) -> String {
        match self.plugin(id) {
            Some(plugin) => plugin.manifest.name.clone(),
            None if id == "device" || id == crate::core::FOLDER => tr("search.device"),
            None => id.to_owned(),
        }
    }

    pub fn nav_items(&self, page: &mut Page) -> Vec<ui::Item> {
        let mut item = |label: String, icon: &str, on: bool, route: Option<Route>| ui::Item {
            label: label.into(),
            icon: icon.into(),
            on,
            action: page.tap(move |core| match &route {
                Some(route) => core.go_section(route.clone()),
                None => core.open_sources(None),
            }),
            ..Default::default()
        };
        let library = matches!(
            self.route,
            Route::Library
                | Route::Collection(_)
                | Route::Artist { .. }
                | Route::Artists
                | Route::History
                | Route::Stats
        );
        let settings = matches!(
            self.route,
            Route::Settings | Route::Appearance | Route::Playback | Route::Privacy(_)
        );
        let plugin = matches!(self.route, Route::Plugin { .. });
        let mut items = vec![
            item(tr("nav.library"), "library", library, Some(Route::Library)),
            item(
                tr("nav.search"),
                "search",
                matches!(self.route, Route::Search),
                Some(Route::Search),
            ),
        ];
        let screens: Vec<&Plugin> = self
            .data
            .plugins
            .iter()
            .filter(|p| p.active() && p.manifest.screen.is_some())
            .collect();
        if let ([only], true) = (screens.as_slice(), self.data.plugins.len() <= 6) {
            let icon = if only.manifest.live { "air" } else { "plugin" };
            let route = Route::Plugin {
                id: only.manifest.id.clone(),
                from: Box::new(Route::Library),
            };
            let name = only.manifest.screen.clone().unwrap_or_default();
            items.push(item(name, icon, plugin, Some(route)));
        } else if !self.data.plugins.is_empty() {
            items.push(item(tr("plugin.sources"), "plugin", plugin, None));
        }
        items.push(item(
            tr("nav.settings"),
            "settings",
            settings,
            Some(Route::Settings),
        ));
        items
    }

    fn go_section(&mut self, route: Route) {
        if matches!(route, Route::Search) && self.options().device_search {
            self.filter = "device".into();
        }
        self.go(route);
    }

    pub fn search_in(&mut self, source: &str) {
        self.filter = source.to_owned();
        self.go(Route::Search);
    }

    pub fn enter(&mut self) {
        match self.route.clone() {
            Route::Library if !self.options().hide_feeds => {
                let sections: Vec<String> = self
                    .data
                    .plugins
                    .iter()
                    .filter(|p| p.active() && p.manifest.section.is_some())
                    .take(3)
                    .map(|p| p.manifest.id.clone())
                    .collect();
                for id in sections {
                    self.feed(&id, &id, json!({"kind": "section"}), None);
                }
            }
            Route::Search => self.update_search(),
            Route::Action { source, track } => {
                self.feed(
                    "action",
                    &source,
                    json!({"kind": "action", "track": track}),
                    None,
                );
            }
            Route::Plugin { id, .. } => {
                let manifest = self
                    .plugin(&id)
                    .filter(|p| p.active())
                    .map(|p| p.manifest.clone());
                match manifest {
                    None => self.go(Route::Library),
                    Some(m) if m.screen.is_some() || m.section.is_some() => {
                        self.feed("section", &id, json!({"kind": "section"}), None);
                    }
                    Some(_) => {}
                }
            }
            Route::Panel { source, id, .. } => {
                let blocks = self
                    .plugin(&source)
                    .filter(|p| p.active())
                    .and_then(|p| p.manifest.panels.iter().find(|panel| panel.id == id))
                    .map(|panel| panel.blocks.clone());
                match blocks {
                    None => self.go(Route::Library),
                    Some(blocks) if blocks.is_empty() || blocks.iter().any(|b| b == "catalog") => {
                        self.feed("panel", &source, json!({"kind": "panel", "term": id}), None);
                    }
                    Some(_) => {}
                }
            }
            _ => {}
        }
    }

    pub fn draw_route(&self, pinned: &mut Page, page: &mut Page) {
        match &self.route {
            Route::Library => self.home(page),
            Route::Search => self.search_screen(pinned, page),
            Route::Settings => self.settings(page),
            Route::Artists => self.artists(page),
            Route::History => self.history(page),
            Route::Stats => self.stats(page),
            Route::Appearance => self.appearance(page),
            Route::Playback => self.playback(page),
            Route::Privacy(_) => self.privacy(page),
            Route::Collection(list) => self.collection(page, list),
            Route::Artist { name, track, .. } => self.artist(page, name, track.as_ref()),
            Route::Action { source, .. } => {
                let title = self
                    .plugin(source)
                    .and_then(|p| p.manifest.action.clone())
                    .unwrap_or_default();
                let layout = self.layout_button(page);
                page.header(&title, vec![layout], back());
                self.show_feed(page, "action", false);
            }
            Route::Plugin { id, .. } => self.plugin_screen(page, id),
            Route::Panel { source, id, .. } => self.panel_screen(page, source, id),
        }
    }

    fn layout_button(&self, page: &mut Page) -> ui::Item {
        let compact = self.options().compact;
        let (key, icon) = if compact {
            ("library.grid", "grid")
        } else {
            ("library.list", "list")
        };
        page.round(&tr(key), icon, "soft", |core| {
            core.edit_options(|options| options.compact = !options.compact);
        })
    }

    fn track_item(
        &self,
        page: &mut Page,
        tracks: &Tracks,
        index: usize,
        queue: bool,
    ) -> ui::TrackItem {
        let track = &tracks[index];
        let current = self.current().is_some_and(|c| c.id == track.id)
            && (!queue || index == self.library().queue.index);
        let live = self.is_live(track);
        let title = self.shown(track).title.clone();
        let list = tracks.clone();
        let action = page.on(move |core, op, _| {
            let track = &list[index];
            match op {
                "artist" => core.open_artist(track),
                "like" => core.change(json!({"op": "favorite", "track": track})),
                "more" => core.open(Sheet::Menu(track.clone())),
                _ if queue => {
                    core.close_sheet();
                    core.change(json!({"op": "select", "index": index}));
                }
                _ if core.current().is_some_and(|c| c.id == track.id) => core.toggle(),
                _ => core.play_tracks(&list, index),
            }
        });
        ui::TrackItem {
            title: title.as_str().into(),
            artist: self.artist_label(track).into(),
            origin: self.source_name(&track.id.source).into(),
            time: if live {
                tr("player.live")
            } else {
                track.duration.map(|n| clock(n as f64)).unwrap_or_default()
            }
            .into(),
            cover: self.cover_key(track).into(),
            tint: tint(&title),
            liked: self.liked(&track.id),
            current,
            linked: !self.credits(track).is_empty(),
            action,
        }
    }

    pub fn tracks(&self, page: &mut Page, tracks: &Tracks, queue: bool) {
        if queue || self.options().compact {
            for index in 0..tracks.len() {
                let mut row = Row::new("track");
                row.block.track = self.track_item(page, tracks, index, queue);
                page.add(row);
            }
            return;
        }
        let columns = if self.width() >= 760 { 2 } else { 1 };
        for start in (0..tracks.len()).step_by(columns) {
            let mut row = Row::new("pair");
            row.block.columns = columns as i32;
            row.tracks = (start..tracks.len().min(start + columns))
                .map(|index| self.track_item(page, tracks, index, false))
                .collect();
            page.add(row);
        }
    }

    fn rail(&self, page: &mut Page, tracks: &[Track]) {
        let tracks: Tracks = Rc::new(tracks.iter().take(20).cloned().collect());
        let mut row = Row::new("rail");
        row.tracks = (0..tracks.len())
            .map(|index| self.track_item(page, &tracks, index, false))
            .collect();
        page.add(row);
    }

    fn show_feed(&self, page: &mut Page, key: &str, rail: bool) {
        let Some(Feed {
            source,
            tracks,
            next,
            loading,
            failed,
            ..
        }) = self.feeds.get(key)
        else {
            return;
        };
        if !tracks.is_empty() {
            if rail {
                self.rail(page, tracks);
            } else {
                self.tracks(page, tracks, false);
            }
        }
        let owned = key.to_owned();
        if *failed {
            let name = self.source_name(source);
            page.hint(fill("plugin.unavailable", &[("name", &name)]));
            let retry = page.button(&tr("common.retry"), "", "soft", move |core| {
                core.retry(&owned)
            });
            page.buttons(vec![retry]);
        } else if *loading {
            page.hint(tr("common.loading"));
        } else if tracks.is_empty() {
            page.hint(tr("search.empty"));
        }
        if !loading && !failed && !rail && next.is_some() {
            let key = key.to_owned();
            let more = page.button(&tr("common.more"), "", "tonal", move |core| {
                core.load_more(&key)
            });
            page.buttons(vec![more]);
        }
    }

    fn station_card(&self, page: &mut Page, plugin: &Plugin) {
        let m = &plugin.manifest;
        let name = m.station.clone().unwrap_or_default();
        let selected = self.stations.plays(&m.id);
        let pending = self.stations.starts(&m.id) || (selected && self.play.loading);
        let running = selected && self.play.playing;
        let tuning = m.fields.iter().find(|field| field.tuning);
        let label = if pending {
            tr("player.cancel")
        } else if !plugin.active() {
            tr("station.connect")
        } else if running {
            tr("player.pause")
        } else {
            tr("player.play")
        };
        let detail = if pending {
            tr("common.loading")
        } else if !plugin.active() {
            fill("station.prompt", &[("name", &m.name)])
        } else {
            tuning
                .filter(|_| plugin.mix)
                .and_then(|field| {
                    let value = plugin
                        .values
                        .get(&field.key)
                        .filter(|value| !value.is_empty())
                        .or(field.choices.first())?;
                    field.labels.get(value).cloned()
                })
                .unwrap_or_else(|| m.name.clone())
        };
        let id = m.id.clone();
        let action = page.tap(move |core| core.press_station(&id));
        let id = m.id.clone();
        let second = if plugin.active() && tuning.is_some() {
            page.tap(move |core| core.configure(&id, true))
        } else {
            0
        };
        let control = fill("station.control", &[("action", &label), ("name", &name)]);
        let mut row = Row::new("station")
            .title(&name)
            .detail(detail)
            .value(control)
            .key(fill("station.adjust", &[("name", &name)]))
            .icon(if pending {
                "close"
            } else if running {
                "pause"
            } else {
                "play"
            })
            .on(running)
            .act(action);
        row.block.busy = pending;
        row.block.secret = plugin.mix;
        row.block.second = second;
        page.add(row);
    }

    fn tile(&self, page: &mut Page, title: &str, list: List) -> ui::Item {
        let playlist = match &list {
            List::Playlist(id) => self.playlist(id),
            _ => None,
        };
        let first = playlist.and_then(|list| list.tracks.first());
        let cover = match playlist.and_then(|list| list.cover.as_ref()) {
            Some(path) => self.picture(path),
            None => first.map(|track| self.cover_key(track)).unwrap_or_default(),
        };
        let (kind, count) = match &list {
            List::Likes => ("like", self.library().favorites.len()),
            List::Device => ("device", self.device.len()),
            List::Playlist(_) => ("custom", playlist.map_or(0, |list| list.tracks.len())),
        };
        ui::Item {
            kind: kind.into(),
            label: title.into(),
            detail: plural("tracks", count).into(),
            icon: "music".into(),
            cover: cover.into(),
            tint: first.map_or(0, |track| tint(&self.shown(track).title)),
            action: page.tap(move |core| core.go(Route::Collection(list.clone()))),
            ..Default::default()
        }
    }

    fn extensions(&self, page: &mut Page, slot: &str) {
        let items: Vec<ui::Item> = self
            .panels(slot)
            .into_iter()
            .map(|(label, source, id)| {
                page.button(&label, "plugin", "tonal", move |core| {
                    core.go_panel(&source, &id)
                })
            })
            .collect();
        if !items.is_empty() {
            page.buttons(items);
        }
    }

    pub fn panels(&self, slot: &str) -> Vec<(String, String, String)> {
        let active = self.data.plugins.iter().filter(|p| p.active());
        active
            .flat_map(|p| p.manifest.panels.iter().map(move |panel| (p, panel)))
            .filter(|(_, panel)| panel.slot == slot)
            .map(|(p, panel)| {
                (
                    format!("{} · {}", panel.label, p.manifest.name),
                    p.manifest.id.clone(),
                    panel.id.clone(),
                )
            })
            .collect()
    }

    pub fn go_panel(&mut self, source: &str, id: &str) {
        self.go(Route::Panel {
            source: source.into(),
            id: id.into(),
            from: Box::new(self.route.clone()),
        });
    }

    fn source_link(&self, page: &mut Page) {
        let total = self.data.plugins.len();
        let enabled = self.data.plugins.iter().filter(|p| p.enabled).count();
        let action = page.tap(|core| core.open_sources(None));
        page.add(
            Row::new("link")
                .icon("plugin")
                .title(tr("plugin.sources"))
                .detail(fill(
                    "sources.count",
                    &[("n", &enabled.to_string()), ("total", &total.to_string())],
                ))
                .act(action),
        );
    }

    fn home(&self, page: &mut Page) {
        let import = page.button(&tr("library.import"), "upload", "tonal", Core::import_files);
        let create = page.button(&tr("library.playlist"), "plus", "primary", |core| {
            core.open(Sheet::NewPlaylist {
                track: None,
                name: String::new(),
            })
        });
        page.header(&tr("nav.library"), vec![import, create], None);
        for plugin in self
            .data
            .plugins
            .iter()
            .filter(|p| p.enabled && p.manifest.station.is_some() && p.status != "Unsupported API")
            .take(3)
        {
            self.station_card(page, plugin);
        }
        let mut tiles = Row::new("tiles").items(vec![
            self.tile(page, &tr("library.favorites"), List::Likes),
            self.tile(page, &tr("library.device"), List::Device),
        ]);
        tiles.block.columns = 2;
        tiles.block.number = 210.0;
        page.add(tiles);
        let links = [
            ("artists.title", "artists", Route::Artists),
            ("history.title", "history", Route::History),
            ("stats.short", "stats", Route::Stats),
        ]
        .map(|(key, icon, route)| {
            page.button(&tr(key), icon, "", move |core| core.go(route.clone()))
        });
        page.add(Row::new("links").items(links.to_vec()));
        self.extensions(page, "library");
        if !self.data.plugins.is_empty() {
            self.source_link(page);
        }
        let playlists = &self.library().playlists;
        if !playlists.is_empty() {
            page.heading(&tr("library.playlists"), vec![]);
            let columns = (self.width() / 250).clamp(2, 4) as usize;
            for chunk in playlists.chunks(columns) {
                let items = chunk
                    .iter()
                    .map(|list| self.tile(page, &list.title, List::Playlist(list.id.clone())))
                    .collect();
                let mut row = Row::new("tiles").items(items);
                row.block.columns = columns as i32;
                row.block.number = 200.0;
                page.add(row);
            }
        }
        if !self.library().recent.is_empty() && !self.options().hide_recent {
            page.heading(&tr("library.recent"), vec![]);
            self.rail(page, &self.library().recent);
        }
        if !self.options().hide_feeds {
            for plugin in self.data.plugins.iter().filter(|p| p.active()) {
                let id = &plugin.manifest.id;
                if let Some(section) = &plugin.manifest.section {
                    if self.feeds.contains_key(id) {
                        page.heading(section, vec![]);
                        self.show_feed(page, id, true);
                    }
                }
            }
        }
        let offers: Vec<&Plugin> = self
            .data
            .plugins
            .iter()
            .filter(|p| {
                p.enabled && p.manifest.search && p.manifest.station.is_none() && !p.active()
            })
            .take(3)
            .collect();
        if !offers.is_empty() {
            page.heading(&tr("library.connect"), vec![]);
            for plugin in offers {
                let id = plugin.manifest.id.clone();
                let action = page.tap(move |core| core.configure(&id, false));
                page.add(
                    Row::new("row")
                        .title(&plugin.manifest.name)
                        .detail(&plugin.manifest.description)
                        .value(host(&plugin.status))
                        .icon(plugin.icon())
                        .act(action),
                );
            }
        }
    }

    fn collection(&self, page: &mut Page, list: &List) {
        let title = match list {
            List::Likes => tr("library.favorites"),
            List::Device => tr("library.device"),
            List::Playlist(id) => self
                .playlist(id)
                .map(|list| list.title.clone())
                .unwrap_or_default(),
        };
        let tracks: Tracks = Rc::new(self.list(list));
        let filled = !tracks.is_empty();
        let mut items = vec![];
        if filled {
            items.push(self.layout_button(page));
        }
        if filled && *list == List::Device {
            items.push(page.button(&tr("library.import"), "upload", "tonal", Core::import_files));
        }
        if let List::Playlist(id) = list {
            let id = id.clone();
            items.push(
                page.round(&tr("library.options"), "more", "tonal", move |core| {
                    core.open(Sheet::Playlist(id.clone()))
                }),
            );
        }
        if filled {
            items.push(self.play_all(page, &tracks));
        }
        page.header(&title, items, back());
        if filled {
            return self.tracks(page, &tracks, false);
        }
        let (icon, text) = match list {
            List::Likes => ("favorite", "library.emptyLikes"),
            List::Device => ("music", "library.emptyDevice"),
            List::Playlist(_) => ("music", "library.emptyList"),
        };
        let action = if *list == List::Device {
            page.button(&tr("library.import"), "upload", "tonal", Core::import_files)
        } else {
            page.button(&tr("library.search"), "search", "primary", |core| {
                core.go_section(Route::Search)
            })
        };
        page.empty(icon, &tr(text), vec![action]);
    }

    fn play_all(&self, page: &mut Page, tracks: &Tracks) -> ui::Item {
        let tracks = tracks.clone();
        page.button(&tr("library.play"), "play", "primary", move |core| {
            core.play_tracks(&tracks, 0)
        })
    }

    pub fn update_search(&mut self) {
        self.search.version += 1;
        self.search.term = self.search.text.trim().to_owned();
        self.search.shown = 0;
        self.feeds.clear();
        let known = self.filter.is_empty()
            || self.filter == "device"
            || self.searchable().contains(&self.filter);
        if !known {
            self.filter.clear();
        }
        self.search_more();
    }

    fn searchable(&self) -> Vec<String> {
        self.data
            .plugins
            .iter()
            .filter(|p| p.active() && p.manifest.search)
            .map(|p| p.manifest.id.clone())
            .collect()
    }

    fn searched(&self) -> Vec<String> {
        if self.search.term.is_empty() {
            return vec![];
        }
        let mut sources = self.searchable();
        sources.retain(|id| self.filter.is_empty() || *id == self.filter);
        sources
    }

    fn search_more(&mut self) {
        let sources = self.searched();
        let from = self.search.shown.min(sources.len());
        self.search.shown = sources.len().min(from + 4);
        for id in &sources[from..self.search.shown] {
            let query = json!({"kind": "search", "term": self.search.term});
            self.feed(id, id, query, None);
        }
    }

    fn search_screen(&self, pinned: &mut Page, page: &mut Page) {
        let layout = self.layout_button(pinned);
        pinned.header(&tr("nav.search"), vec![layout], None);
        let action = pinned.on(|core, op, value| {
            core.search.text = value.chars().take(300).collect();
            if op == "accept" {
                return core.update_search();
            }
            core.search.version += 1;
            let version = core.search.version;
            crate::core::later(Duration::from_millis(350), move |core| {
                if core.search.version == version && matches!(core.route, Route::Search) {
                    core.update_search();
                }
            });
        });
        pinned.add(
            Row::new("field")
                .key("search")
                .detail(tr("search.placeholder"))
                .icon("search")
                .value(&self.search.text)
                .on(true)
                .act(action),
        );
        let services = self.searchable();
        let mut filters = vec![
            (String::new(), tr("search.all")),
            ("device".into(), tr("search.device")),
        ];
        if services.len() <= 3 {
            filters.extend(services.iter().map(|id| (id.clone(), self.source_name(id))));
        }
        let mut items: Vec<ui::Item> = filters
            .into_iter()
            .map(|(id, name)| {
                let on = id == self.filter;
                let (icon, style) = if on {
                    ("check", "picked")
                } else {
                    ("", "soft")
                };
                pinned.button(&name, icon, style, move |core| {
                    core.filter = id.clone();
                    core.update_search();
                })
            })
            .collect();
        if services.len() > 3 {
            let selected = services.contains(&self.filter);
            let name = if selected {
                self.source_name(&self.filter)
            } else {
                tr("plugin.sources")
            };
            let style = if selected { "picked" } else { "soft" };
            items.push(pinned.button(&name, "plugin", style, |core| {
                core.open_sources(Some(Choose::Search))
            }));
        }
        pinned.buttons(items);

        let term = &self.search.term;
        let before = page.rows.len();
        if self.filter.is_empty() || self.filter == "device" {
            let local: Vec<Track> = self
                .device
                .iter()
                .filter(|track| matches(&self.shown(track), term))
                .cloned()
                .collect();
            if !local.is_empty() {
                page.heading(&tr("library.device"), vec![]);
                self.tracks(page, &Rc::new(local), false);
            }
        }
        let sources = self.searched();
        for id in sources.iter().take(self.search.shown) {
            page.heading(&self.source_name(id), vec![]);
            self.show_feed(page, id, false);
        }
        if sources.len() > self.search.shown {
            let more = page.button(&tr("sources.more"), "plus", "tonal", Core::search_more);
            page.buttons(vec![more]);
        }
        if page.rows.len() == before {
            page.hint(tr(if term.is_empty() {
                "search.prompt"
            } else {
                "search.none"
            }));
        }
    }

    fn find_field(&self, page: &mut Page, placeholder: &str) {
        let action = page.on(|core, _, value| core.find = value.to_owned());
        page.add(
            Row::new("field")
                .key(format!("find-{}", self.page))
                .detail(placeholder)
                .icon("search")
                .value(&self.find)
                .act(action),
        );
    }

    fn history(&self, page: &mut Page) {
        let tracks: Tracks = Rc::new(self.library().recent.clone());
        let mut items = vec![];
        if !tracks.is_empty() {
            items.push(self.layout_button(page));
            items.push(page.round(&tr("privacy.clear"), "trash", "tonal", |core| {
                core.open(Sheet::ClearHistory)
            }));
            items.push(self.play_all(page, &tracks));
        }
        page.header(&tr("history.title"), items, back());
        if self.options().no_history {
            page.hint(tr("history.paused"));
        }
        if tracks.is_empty() {
            let settings = page.button(&tr("history.settings"), "tune", "tonal", |core| {
                core.go(Route::Privacy(Box::new(Route::History)))
            });
            return page.empty("history", &tr("history.empty"), vec![settings]);
        }
        let count = plural("tracks", tracks.len());
        page.hint(fill("history.order", &[("tracks", &count)]));
        self.find_field(page, &tr("history.filter"));
        let found: Vec<Track> = tracks
            .iter()
            .filter(|track| matches(&self.shown(track), &self.find))
            .cloned()
            .collect();
        if found.is_empty() {
            page.hint(tr("search.none"));
        }
        self.tracks(page, &Rc::new(found), false);
    }

    fn artist_index(&self) -> BTreeMap<String, Vec<Track>> {
        let library = self.library();
        let mut seen = HashSet::new();
        let mut artists: BTreeMap<String, Vec<Track>> = BTreeMap::new();
        let lists = [&library.favorites, &*self.device]
            .into_iter()
            .chain(library.playlists.iter().map(|list| &list.tracks))
            .chain([&library.recent, &library.listens, &library.queue.tracks]);
        for track in lists.flatten() {
            if seen.insert(&track.id) {
                for name in self.credits(track) {
                    artists.entry(name).or_default().push(track.clone());
                }
            }
        }
        artists
    }

    fn portrait(&self, tracks: &[Track]) -> (String, i32) {
        let track = tracks
            .iter()
            .find(|track| !self.cover_key(track).is_empty())
            .or(tracks.first());
        track.map_or_else(Default::default, |track| {
            (self.cover_key(track), tint(&self.shown(track).title))
        })
    }

    fn artists(&self, page: &mut Page) {
        page.header(&tr("artists.title"), vec![], back());
        let mut artists: Vec<_> = self.artist_index().into_iter().collect();
        if artists.is_empty() {
            let find = page.button(&tr("artists.find"), "search", "primary", |core| {
                core.go_section(Route::Search)
            });
            return page.empty("artists", &tr("artists.empty"), vec![find]);
        }
        self.find_field(page, &tr("artists.filter"));
        let term = self.find.trim().to_lowercase();
        artists.retain(|(name, _)| name.to_lowercase().contains(&term));
        artists.sort_by_cached_key(|(name, _)| name.to_lowercase());
        if artists.is_empty() {
            page.hint(tr("search.none"));
        }
        let columns = (self.width() / 190).clamp(2, 6) as usize;
        for chunk in artists.chunks(columns) {
            let items = chunk
                .iter()
                .map(|(name, tracks)| {
                    let (cover, tint) = self.portrait(tracks);
                    let owned = name.clone();
                    ui::Item {
                        label: name.as_str().into(),
                        detail: plural("tracks", tracks.len()).into(),
                        icon: initials(name).into(),
                        cover: cover.into(),
                        tint,
                        action: page.tap(move |core| core.go_artist(owned.clone(), None)),
                        ..Default::default()
                    }
                })
                .collect();
            let mut row = Row::new("artists").items(items);
            row.block.columns = columns as i32;
            page.add(row);
        }
    }

    fn artist(&self, page: &mut Page, name: &str, track: Option<&Track>) {
        let mut tracks = self.artist_index().remove(name).unwrap_or_default();
        if let Some(track) = track {
            if !tracks.iter().any(|t| t.id == track.id) {
                tracks.insert(0, track.clone());
            }
        }
        let items = if tracks.is_empty() {
            vec![]
        } else {
            vec![self.layout_button(page)]
        };
        page.header(name, items, back());
        if tracks.is_empty() {
            return page.hint(tr("artists.none"));
        }
        let plays = self
            .library()
            .listens
            .iter()
            .filter(|track| self.credits(track).iter().any(|credit| credit == name))
            .count();
        let (cover, tint) = self.portrait(&tracks);
        let tracks: Tracks = Rc::new(tracks);
        let all = tracks.clone();
        let action = page.tap(move |core| core.play_tracks(&all, 0));
        let mut hero = Row::new("artist-hero")
            .title(plural("tracks", tracks.len()))
            .detail(plural("recent", plays))
            .value(tr("library.play"))
            .icon(&initials(name))
            .act(action);
        hero.block.cover = cover.into();
        hero.block.tint = tint;
        page.add(hero);
        self.extensions(page, "artist");
        if self.data.plugins.iter().any(|p| Choose::Artist.accepts(p)) {
            let feed = self.feeds.get("artist");
            let key = if feed.is_some() {
                "artists.change"
            } else {
                "artists.more"
            };
            let find = page.button(&tr(key), "search", "tonal", |core| {
                core.open_sources(Some(Choose::Artist))
            });
            page.buttons(vec![find]);
            if let Some(feed) = feed {
                page.heading(&self.source_name(&feed.source), vec![]);
                self.show_feed(page, "artist", false);
            }
        }
        let liked: Vec<Track> = tracks
            .iter()
            .filter(|track| self.liked(&track.id))
            .cloned()
            .collect();
        let likes = self.artist_likes && !liked.is_empty();
        let tabs = if liked.is_empty() {
            vec![]
        } else {
            [("stats.tracks", false), ("library.favorites", true)]
                .map(|(key, value)| {
                    let style = if value == likes { "picked" } else { "soft" };
                    page.button(&tr(key), "", style, move |core| core.artist_likes = value)
                })
                .to_vec()
        };
        page.heading(&tr("nav.library"), tabs);
        self.tracks(page, &if likes { Rc::new(liked) } else { tracks }, false);
    }

    pub fn find_artist(&mut self, source: &str) {
        if let Route::Artist { name, .. } = &self.route {
            let (query, name) = (json!({"kind": "search", "term": name}), name.to_lowercase());
            self.feed("artist", source, query, Some(name));
        }
    }

    fn stats(&self, page: &mut Page) {
        let plays = &self.library().listens;
        let settings = page.round(&tr("history.settings"), "tune", "tonal", |core| {
            core.go(Route::Privacy(Box::new(Route::Stats)))
        });
        page.header(&tr("stats.title"), vec![settings], back());
        let artists = rank(plays, |track| self.credits(track).into_iter().next());
        let tracks = rank(plays, |track| {
            Some((track.id.source.clone(), track.id.key.clone()))
        });
        let sources = rank(plays, |track| Some(track.id.source.clone()));
        page.add(
            Row::new("stats-hero")
                .title(plays.len().to_string())
                .value(plural("starts", plays.len()))
                .detail(format!(
                    "{} · {}",
                    plural("tracks", tracks.len()),
                    plural("artists", artists.len())
                )),
        );
        page.hint(tr(if self.options().no_history {
            "stats.paused"
        } else {
            "stats.detail"
        }));
        if plays.is_empty() {
            let library = page.button(&tr("stats.library"), "library", "tonal", |core| {
                core.go(Route::Library)
            });
            return page.empty("stats", &tr("stats.empty"), vec![library]);
        }
        let by_artist = self.stats_artists;
        let tabs = [("stats.tracks", false), ("artists.title", true)].map(|(key, value)| {
            let style = if value == by_artist { "picked" } else { "soft" };
            page.button(&tr(key), "", style, move |core| core.stats_artists = value)
        });
        page.heading(&tr("stats.top"), tabs.to_vec());
        if by_artist {
            let index = self.artist_index();
            if artists.is_empty() {
                page.hint(tr("stats.unknown"));
            }
            for (place, (name, track, n)) in artists.iter().take(10).enumerate() {
                let owned = name.clone();
                let action = page.tap(move |core| core.go_artist(owned.clone(), None));
                let count = index.get(name).map_or(0, Vec::len);
                let row = Row::new("rank")
                    .title(name)
                    .detail(plural("tracks", count))
                    .act(action);
                page.add(self.ranked(row, place, track, *n));
            }
        } else {
            let list: Tracks = Rc::new(
                tracks
                    .iter()
                    .take(10)
                    .map(|(_, track, _)| (*track).clone())
                    .collect(),
            );
            for (place, (_, track, n)) in tracks.iter().take(10).enumerate() {
                let list = list.clone();
                let action = page.tap(move |core| core.play_tracks(&list, place));
                let row = Row::new("rank")
                    .title(&self.shown(track).title)
                    .detail(self.artist_label(track))
                    .on(true)
                    .act(action);
                page.add(self.ranked(row, place, track, *n));
            }
        }
        page.heading(&tr("plugin.sources"), vec![]);
        for (place, (id, _, n)) in sources.iter().enumerate() {
            let mut row = Row::new("share")
                .title(self.source_name(id))
                .value(n.to_string());
            row.block.number = *n as f32 / plays.len() as f32;
            row.block.tint = place as i32 % 3;
            page.add(row);
        }
    }

    fn ranked(&self, mut row: Row, place: usize, track: &Track, n: usize) -> Row {
        row = row.value((place + 1).to_string()).icon("music");
        row.block.cover = self.cover_key(track).into();
        row.block.tint = tint(&self.shown(track).title);
        row.block.number = n as f32;
        row
    }

    fn settings(&self, page: &mut Page) {
        page.header(&tr("nav.settings"), vec![], None);
        let cards = [
            ("settings.appearance", "palette", Route::Appearance),
            ("settings.playback", "play", Route::Playback),
            (
                "settings.privacy",
                "privacy",
                Route::Privacy(Box::new(Route::Settings)),
            ),
        ];
        let items = cards
            .into_iter()
            .enumerate()
            .map(|(index, (key, icon, route))| ui::Item {
                label: tr(key).into(),
                detail: tr(&format!("{key}Hint")).into(),
                icon: icon.into(),
                tint: index as i32,
                action: page.tap(move |core| core.go(route.clone())),
                ..Default::default()
            })
            .collect();
        page.add(Row::new("cards").items(items));
        let language = match self.options().language.as_str() {
            "" => "system",
            language => language,
        };
        self.choice(
            page,
            &tr("language.title"),
            "globe",
            language,
            vec![
                Choice::new("system", tr("language.system"), "settings"),
                Choice::new("ru", "Русский", "globe"),
                Choice::new("en", "English", "globe"),
            ],
            |core, language| {
                let language = language.to_owned();
                core.edit_options_then(
                    move |options| options.language = language,
                    |core| core.refresh(|_| {}),
                );
            },
        );
        let add = page.button(&tr("plugin.add"), "plus", "primary", Core::pick_module);
        page.heading(&tr("plugin.title"), vec![add]);
        self.source_link(page);
        self.extensions(page, "settings");
        if self.data.plugins.is_empty() {
            page.hint(tr("plugin.empty"));
        }
    }

    pub fn choice(
        &self,
        page: &mut Page,
        title: &str,
        icon: &str,
        current: &str,
        options: Vec<Choice>,
        choose: impl Fn(&mut Core, &str) + 'static,
    ) {
        let open = self.picker.as_ref().is_some_and(|p| p.title == title);
        let selected = options
            .iter()
            .find(|option| option.id == current)
            .or(options.first());
        let value = selected.map(|o| o.name.clone()).unwrap_or_default();
        let picker = Picker {
            title: title.to_owned(),
            current: selected.map(|o| o.id.clone()).unwrap_or_default(),
            options,
            choose: Rc::new(choose),
        };
        let action = page.tap(move |core| core.picker = Some(picker.clone()));
        page.add(
            Row::new("choice")
                .title(title)
                .value(value)
                .icon(icon)
                .on(open)
                .act(action),
        );
    }

    fn preferences(&self, page: &mut Page, settings: &[Setting]) {
        for (key, hint, invert, field) in settings {
            let field = *field;
            let on = *field(&mut self.options().clone()) != *invert;
            let action = page.tap(move |core| {
                core.edit_options(move |options| {
                    let value = field(options);
                    *value = !*value;
                });
            });
            page.add(
                Row::new("preference")
                    .title(tr(key))
                    .detail(tr(hint))
                    .on(on)
                    .act(action),
            );
        }
    }

    fn appearance(&self, page: &mut Page) {
        page.header(&tr("settings.appearance"), vec![], back());
        page.add(Row::new("preview").title(tr("theme.preview")));
        page.heading(&tr("theme.title"), vec![]);
        let mode = match self.library().mode.as_str() {
            "" => "system",
            mode => mode,
        };
        let modes = ["system", "light", "dark"].map(|name| {
            let style = if name == mode { "picked" } else { "soft" };
            page.button(&tr(&format!("theme.{name}")), "", style, move |core| {
                let accent = core.library().accent.clone();
                core.change(json!({"op": "appearance", "mode": name, "accent": accent}));
            })
        });
        page.buttons(modes.to_vec());
        page.heading(&tr("theme.accent"), vec![]);
        let mut colors = vec![
            ("Wavedot".to_owned(), String::new()),
            (tr("theme.ocean"), "#2f6fed".into()),
            (tr("theme.teal"), "#008572".into()),
            (tr("theme.rose"), "#ce3964".into()),
            (tr("theme.amber"), "#ba5400".into()),
            (tr("theme.iris"), "#8845ac".into()),
        ];
        for plugin in self.data.plugins.iter().filter(|p| p.active()) {
            if let Some(accent) = &plugin.manifest.accent {
                colors.push((plugin.manifest.name.clone(), accent.clone()));
            }
        }
        colors.retain(|(_, color)| color.is_empty() || theme::hex(color).is_some());
        let swatches = colors
            .into_iter()
            .map(|(name, accent)| ui::Item {
                label: name.into(),
                on: accent == self.library().accent,
                color: theme::hex(&accent)
                    .or(theme::hex("#6247d6"))
                    .unwrap_or_default(),
                action: page.tap(move |core| {
                    let mode = match core.library().mode.as_str() {
                        "" => "system".to_owned(),
                        mode => mode.to_owned(),
                    };
                    core.change(json!({"op": "appearance", "mode": mode, "accent": accent}));
                }),
                ..Default::default()
            })
            .collect();
        page.add(Row::new("swatches").items(swatches));
        let effect = match self.options().color_effect {
            ColorEffect::Static => "static",
            ColorEffect::Flow => "flow",
            ColorEffect::Beat => "beat",
        };
        self.choice(
            page,
            &tr("theme.effect"),
            "wave",
            effect,
            vec![
                Choice::new("static", tr("theme.static"), "palette"),
                Choice::new("flow", tr("theme.flow"), "wave"),
                Choice::new("beat", tr("theme.beat"), "stats"),
            ],
            |core, effect| {
                let effect = match effect {
                    "flow" => ColorEffect::Flow,
                    "beat" => ColorEffect::Beat,
                    _ => ColorEffect::Static,
                };
                core.edit_options(move |options| options.color_effect = effect);
            },
        );
        page.hint(if self.options().reduced_motion {
            tr("theme.suspended")
        } else {
            tr(&format!("theme.{effect}Hint"))
        });
        page.heading(&tr("theme.display"), vec![]);
        self.preferences(
            page,
            &[
                ("theme.black", "theme.blackHint", false, |o| &mut o.black),
                ("theme.round", "theme.roundHint", false, |o| {
                    &mut o.round_art
                }),
                ("theme.compact", "theme.compactHint", false, |o| {
                    &mut o.compact
                }),
                ("theme.snow", "theme.snowHint", true, |o| &mut o.hide_snow),
                ("theme.motion", "theme.motionHint", false, |o| {
                    &mut o.reduced_motion
                }),
            ],
        );
    }

    fn playback(&self, page: &mut Page) {
        page.header(&tr("settings.playback"), vec![], back());
        let action = page.tap(|core| core.open(Sheet::Sleep));
        page.add(
            Row::new("timer")
                .title(tr("timer.title"))
                .detail(self.sleep_text())
                .icon("moon")
                .act(action),
        );
        page.heading(&tr("player.queue"), vec![]);
        self.preferences(
            page,
            &[
                ("playback.auto", "playback.autoHint", true, |o| {
                    &mut o.single
                }),
                ("playback.previous", "playback.previousHint", true, |o| {
                    &mut o.skip_back
                }),
                ("playback.resume", "playback.resumeHint", true, |o| {
                    &mut o.no_resume
                }),
            ],
        );
    }

    fn privacy(&self, page: &mut Page) {
        page.header(&tr("settings.privacy"), vec![], back());
        let start = match self.options().start {
            Start::Library => "library",
            Start::Search => "search",
            Start::Artists => "artists",
            Start::History => "history",
            Start::Stats => "stats",
        };
        self.choice(
            page,
            &tr("privacy.start"),
            "library",
            start,
            vec![
                Choice::new("library", tr("nav.library"), "library"),
                Choice::new("search", tr("nav.search"), "search"),
                Choice::new("artists", tr("artists.title"), "artists"),
                Choice::new("history", tr("history.title"), "history"),
                Choice::new("stats", tr("stats.title"), "stats"),
            ],
            |core, start| {
                let start = match start {
                    "search" => Start::Search,
                    "artists" => Start::Artists,
                    "history" => Start::History,
                    "stats" => Start::Stats,
                    _ => Start::Library,
                };
                core.edit_options(move |options| options.start = start);
            },
        );
        page.heading(&tr("nav.library"), vec![]);
        self.preferences(
            page,
            &[
                ("library.recent", "privacy.recentHint", true, |o| {
                    &mut o.hide_recent
                }),
                ("privacy.feeds", "privacy.feedsHint", true, |o| {
                    &mut o.hide_feeds
                }),
                ("privacy.art", "privacy.artHint", true, |o| &mut o.hide_art),
                ("privacy.local", "privacy.localHint", false, |o| {
                    &mut o.device_search
                }),
            ],
        );
        page.heading(&tr("history.title"), vec![]);
        self.preferences(
            page,
            &[("privacy.history", "privacy.historyHint", true, |o| {
                &mut o.no_history
            })],
        );
        page.hint(tr("privacy.notice"));
        let clear = page.button(&tr("privacy.clear"), "trash", "tonal", |core| {
            core.open(Sheet::ClearHistory)
        });
        page.buttons(vec![clear]);
    }

    fn plugin_screen(&self, page: &mut Page, id: &str) {
        let Some(plugin) = self.plugin(id) else {
            return;
        };
        let m = &plugin.manifest;
        let listed = m.screen.is_some() || m.section.is_some();
        let mut items = vec![];
        if m.search {
            let source = m.id.clone();
            items.push(
                page.round(&tr("nav.search"), "search", "tonal", move |core| {
                    core.search_in(&source)
                }),
            );
        }
        if listed {
            items.push(self.layout_button(page));
        }
        let source = m.id.clone();
        items.push(
            page.round(&tr("nav.settings"), "settings", "tonal", move |core| {
                core.configure(&source, false)
            }),
        );
        page.header(m.screen.as_ref().unwrap_or(&m.name), items, back());
        if m.station.is_some() {
            self.station_card(page, plugin);
        }
        if listed {
            self.show_feed(page, "section", false);
        }
    }

    fn panel_screen(&self, page: &mut Page, source: &str, id: &str) {
        let Some(plugin) = self.plugin(source) else {
            return;
        };
        let Some(panel) = plugin.manifest.panels.iter().find(|panel| panel.id == id) else {
            return;
        };
        page.header(&panel.label, vec![], back());
        page.hint(&plugin.manifest.name);
        if !panel.description.is_empty() {
            page.text(&panel.description);
        }
        let fallback = ["catalog".to_owned()];
        let blocks: &[String] = if panel.blocks.is_empty() {
            &fallback
        } else {
            &panel.blocks
        };
        for block in blocks {
            match block.as_str() {
                "catalog" => self.show_feed(page, "panel", false),
                "player" => page.add(Row::new("player")),
                "favorites" | "recent" => {
                    let (key, tracks) = if block == "favorites" {
                        ("library.favorites", &self.library().favorites)
                    } else {
                        ("library.recent", &self.library().recent)
                    };
                    let hidden = block == "recent" && self.options().hide_recent;
                    if !tracks.is_empty() && !hidden {
                        page.heading(&tr(key), vec![]);
                        self.rail(page, tracks);
                    }
                }
                "queue" => {
                    let queue = page.button(&tr("player.queue"), "queue", "tonal", |core| {
                        core.open(Sheet::Queue)
                    });
                    page.buttons(vec![queue]);
                }
                "timer" => {
                    let timer = page.button(&tr("timer.title"), "moon", "tonal", |core| {
                        core.open(Sheet::Sleep)
                    });
                    page.buttons(vec![timer]);
                }
                "artists" => {
                    let artists = page.button(&tr("artists.title"), "artists", "tonal", |core| {
                        core.go(Route::Artists)
                    });
                    page.buttons(vec![artists]);
                }
                "search" => {
                    let search = page.button(&tr("nav.search"), "search", "tonal", |core| {
                        core.go_section(Route::Search)
                    });
                    page.buttons(vec![search]);
                }
                _ => {}
            }
        }
    }
}

fn back() -> Option<Back> {
    Some(Box::new(Core::back))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plays_are_ranked_and_ties_keep_the_latest_first() {
        let plays: Vec<Track> = ["b", "a", "c", "a", "c", ""]
            .map(|artist| Track::new(artist, artist, artist))
            .to_vec();
        let ranked = rank(&plays, |t| (!t.artist.is_empty()).then(|| t.artist.clone()));
        let order: Vec<_> = ranked.iter().map(|(k, _, n)| (k.as_str(), *n)).collect();
        assert_eq!(order, [("a", 2), ("c", 2), ("b", 1)]);
    }

    #[test]
    fn portraits_use_the_first_and_last_initial() {
        assert_eq!(initials("Кино"), "К");
        assert_eq!(initials("daft punk"), "DP");
        assert_eq!(initials("A b c"), "AC");
        assert_eq!(initials(""), "");
    }

    #[test]
    fn search_ignores_case_in_both_alphabets() {
        let track = Track::new("1", "Группа крови", "Кино");
        assert!(matches(&track, " КРОВИ ") && matches(&track, "кино"));
        assert!(!matches(&track, "spokoynaya"));
    }
}
