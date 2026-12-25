use crate::{
    audio::Audio,
    data::{Plugin, State},
    page::{Row, Surface},
    player::{Playback, Sleep},
    sheets::{Picker, Sheet},
    station::Stations,
    theme::{self, Beat},
    tracks::{self, LocalTrack},
    ui,
    words::{self, tr},
};
use serde_json::{json, Value};
use slint::{ComponentHandle, Global, ModelRc, Timer, VecModel};
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
use wavedot_model::{ColorEffect, Library, MediaId, Options, Playlist, Start, Track, TrackEdit};

pub type Done = Box<dyn FnOnce(&mut Core, Result<Value, String>)>;
pub type Then = Box<dyn FnOnce(&mut Core)>;
pub type Tracks = Rc<Vec<Track>>;
pub const FOLDER: &str = "folder";

thread_local! {
    static CORE: RefCell<Option<Core>> = const { RefCell::new(None) };
}

pub fn install(core: Core) {
    CORE.set(Some(core));
}

pub fn remove() {
    CORE.take();
}

pub fn with_core(action: impl FnOnce(&mut Core)) {
    CORE.with_borrow_mut(|core| {
        if let Some(core) = core {
            action(core);
            core.draw();
        }
    });
}

pub fn with_quiet(action: impl FnOnce(&mut Core)) {
    CORE.with_borrow_mut(|core| core.as_mut().map(action));
}

pub fn later(delay: Duration, action: impl FnOnce(&mut Core) + 'static) {
    Timer::single_shot(delay, move || with_core(action));
}

#[derive(Clone, Debug, PartialEq)]
pub enum List {
    Likes,
    Device,
    Playlist(String),
}

#[derive(Clone, Debug)]
pub enum Route {
    Library,
    Search,
    Settings,
    Artists,
    History,
    Stats,
    Appearance,
    Playback,
    Privacy(Box<Route>),
    Collection(List),
    Artist {
        name: String,
        track: Option<Track>,
        from: Box<Route>,
    },
    Action {
        source: String,
        track: Track,
    },
    Plugin {
        id: String,
        from: Box<Route>,
    },
    Panel {
        source: String,
        id: String,
        from: Box<Route>,
    },
}

impl Route {
    pub fn starting(start: &Start) -> Self {
        match start {
            Start::Library => Self::Library,
            Start::Search => Self::Search,
            Start::Artists => Self::Artists,
            Start::History => Self::History,
            Start::Stats => Self::Stats,
        }
    }

    pub fn parent(&self) -> Option<Self> {
        Some(match self {
            Self::Library => return None,
            Self::Appearance | Self::Playback => Self::Settings,
            Self::Privacy(from)
            | Self::Artist { from, .. }
            | Self::Plugin { from, .. }
            | Self::Panel { from, .. } => (**from).clone(),
            _ => Self::Library,
        })
    }
}

#[derive(Default)]
pub struct Feed {
    pub source: String,
    query: Value,
    artist: Option<String>,
    pub tracks: Tracks,
    pub next: Option<String>,
    pub loading: bool,
    pub failed: bool,
    token: u64,
}

type Edit = Box<dyn FnOnce(&mut Options)>;
enum Body {
    Plain(Value),
    Options(Edit),
}

struct Change {
    body: Body,
    owner: Option<u64>,
    then: Option<Then>,
}

pub struct Surfaces {
    pub nav: Surface,
    pub pinned: Surface,
    pub screen: Surface,
    pub sheet_pinned: Surface,
    pub sheet: Surface,
    pub tools: Surface,
    pub picker: Surface,
}

pub struct Core {
    pub window: ui::App,
    pub tray: Option<ui::Tray>,
    #[cfg(target_os = "windows")]
    pub frame: crate::frame::Frame,
    pub client: reqwest::Client,
    pub runtime: tokio::runtime::Handle,
    pub base: String,
    pub music: PathBuf,
    pub audio: Audio,
    pub data: State,
    pub loaded: bool,
    pub folder: Tracks,
    pub local: HashMap<MediaId, LocalTrack>,
    pub device: Tracks,
    pub route: Route,
    pub page: i32,
    pub feeds: HashMap<String, Feed>,
    pub search: Search,
    pub filter: String,
    pub artist_likes: bool,
    pub stats_artists: bool,
    pub find: String,
    pub sheet: Option<Sheet>,
    pub under: Option<Sheet>,
    pub sheet_page: i32,
    pub picker: Option<Picker>,
    pub play: Playback,
    pub stations: Stations,
    pub sleep: Sleep,
    pub busy: HashSet<String>,
    pub covers: i32,
    favorites: HashSet<MediaId>,
    edits: HashMap<MediaId, TrackEdit>,
    pending: HashMap<u64, Done>,
    counter: u64,
    changes: VecDeque<Change>,
    changing: bool,
    toast: String,
    toast_until: Option<Instant>,
    surfaces: Surfaces,
    nav: Vec<ui::Item>,
    tools: Vec<ui::Item>,
    beat: Beat,
    effect: String,
    seed: String,
    effect_start: Instant,
    pub angle: i32,
}

#[derive(Default)]
pub struct Search {
    pub text: String,
    pub term: String,
    pub shown: usize,
    pub version: u64,
}

impl Core {
    pub fn new(
        window: ui::App,
        client: reqwest::Client,
        runtime: tokio::runtime::Handle,
        base: String,
        music: PathBuf,
    ) -> Self {
        let surfaces = Surfaces {
            nav: Surface::new(0),
            pinned: Surface::new(1),
            screen: Surface::new(2),
            sheet_pinned: Surface::new(3),
            sheet: Surface::new(4),
            tools: Surface::new(5),
            picker: Surface::new(6),
        };
        window.set_pinned(ModelRc::from(surfaces.pinned.model.clone()));
        window.set_screen(ModelRc::from(surfaces.screen.model.clone()));
        window.set_sheet_pinned(ModelRc::from(surfaces.sheet_pinned.model.clone()));
        window.set_sheet(ModelRc::from(surfaces.sheet.model.clone()));
        window.set_picker(ModelRc::from(surfaces.picker.model.clone()));
        Self {
            window,
            tray: None,
            #[cfg(target_os = "windows")]
            frame: Default::default(),
            client,
            runtime,
            base,
            music,
            audio: Audio::start(),
            data: State::default(),
            loaded: false,
            folder: Rc::default(),
            local: HashMap::new(),
            device: Rc::default(),
            route: Route::Library,
            page: 0,
            feeds: HashMap::new(),
            search: Search::default(),
            filter: String::new(),
            artist_likes: false,
            stats_artists: false,
            find: String::new(),
            sheet: None,
            under: None,
            sheet_page: 0,
            picker: None,
            play: Playback::default(),
            stations: Stations::default(),
            sleep: Sleep::Off,
            busy: HashSet::new(),
            covers: 0,
            favorites: HashSet::new(),
            edits: HashMap::new(),
            pending: HashMap::new(),
            counter: 0,
            changes: VecDeque::new(),
            changing: false,
            toast: String::new(),
            toast_until: None,
            surfaces,
            nav: vec![],
            tools: vec![],
            beat: Beat::default(),
            effect: String::new(),
            seed: String::new(),
            effect_start: Instant::now(),
            angle: -1,
        }
    }

    pub fn token(&mut self) -> u64 {
        self.counter += 1;
        self.counter
    }

    pub fn library(&self) -> &Library {
        &self.data.library
    }

    pub fn options(&self) -> &Options {
        &self.data.library.options
    }

    pub fn current(&self) -> Option<&Track> {
        self.data.library.queue.current()
    }

    pub fn plugin(&self, id: &str) -> Option<&Plugin> {
        self.data.plugins.iter().find(|p| p.manifest.id == id)
    }

    pub fn edited(&self, id: &MediaId) -> Option<&TrackEdit> {
        self.edits.get(id)
    }

    pub fn shown<'a>(&self, track: &'a Track) -> Cow<'a, Track> {
        self.edited(&track.id)
            .map_or(Cow::Borrowed(track), |edit| Cow::Owned(edit.apply(track)))
    }

    pub fn playlist(&self, id: &str) -> Option<&Playlist> {
        self.library().playlists.iter().find(|list| list.id == id)
    }

    pub fn liked(&self, id: &MediaId) -> bool {
        self.favorites.contains(id)
    }

    pub fn is_live(&self, track: &Track) -> bool {
        self.plugin(&track.id.source)
            .is_some_and(|p| p.manifest.live)
    }

    pub fn request(
        &mut self,
        path: &str,
        body: Option<Value>,
        done: impl FnOnce(&mut Self, Result<Value, String>) + 'static,
    ) {
        let url = format!("{}{path}", self.base);
        let request = match body {
            Some(body) => self.client.post(url).json(&body),
            None => self.client.get(url),
        };
        self.send(async move { answer(request).await }, done);
    }

    pub fn send(
        &mut self,
        task: impl std::future::Future<Output = Result<Value, String>> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<Value, String>) + 'static,
    ) {
        let token = self.token();
        self.pending.insert(token, Box::new(done));
        self.runtime.spawn(async move {
            let result = task.await;
            let _ = slint::invoke_from_event_loop(move || {
                with_core(|core| {
                    let result = result.map_err(|text| match text.as_str() {
                        "" => tr("common.request"),
                        text => words::host(text),
                    });
                    if let Some(done) = core.pending.remove(&token) {
                        done(core, result);
                    }
                });
            });
        });
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = text.into();
        self.toast_until = Some(Instant::now() + Duration::from_millis(3600));
    }

    pub fn change(&mut self, body: Value) {
        self.enqueue(Body::Plain(body), None, None);
    }

    pub fn change_then(&mut self, body: Value, then: impl FnOnce(&mut Self) + 'static) {
        self.enqueue(Body::Plain(body), None, Some(Box::new(then)));
    }

    pub fn change_owned(&mut self, body: Value, owner: Option<u64>, then: Option<Then>) {
        self.enqueue(Body::Plain(body), owner, then);
    }

    pub fn edit_options(&mut self, edit: impl FnOnce(&mut Options) + 'static) {
        self.enqueue(Body::Options(Box::new(edit)), None, None);
    }

    pub fn edit_options_then(
        &mut self,
        edit: impl FnOnce(&mut Options) + 'static,
        then: impl FnOnce(&mut Self) + 'static,
    ) {
        self.enqueue(Body::Options(Box::new(edit)), None, Some(Box::new(then)));
    }

    pub fn play_tracks(&mut self, tracks: &[Track], index: usize) {
        self.change(json!({"op": "play", "tracks": tracks, "index": index}));
    }

    fn enqueue(&mut self, body: Body, owner: Option<u64>, then: Option<Then>) {
        if owner.is_none() && matches!(&body, Body::Plain(v) if resets(v)) {
            self.stations.starting = None;
        }
        self.changes.push_back(Change { body, owner, then });
        self.next_change();
    }

    fn next_change(&mut self) {
        if self.changing {
            return;
        }
        while let Some(Change { body, owner, then }) = self.changes.pop_front() {
            let body = match body {
                Body::Plain(body) => body,
                Body::Options(edit) => {
                    let mut options = self.options().clone();
                    edit(&mut options);
                    json!({"op": "options", "options": options})
                }
            };
            let op = body["op"].as_str().unwrap_or_default().to_owned();
            if owner.is_some() && owner != self.stations.owner(op == "play") {
                continue;
            }
            self.changing = true;
            self.request("change", Some(body), move |core, result| {
                core.changing = false;
                match result {
                    Ok(answer) => core.changed(&op, answer, owner, then),
                    Err(error) => {
                        if owner.is_some() && op == "play" {
                            core.stations.starting = None;
                        }
                        core.toast(error);
                    }
                }
                core.next_change();
            });
            return;
        }
    }

    fn changed(&mut self, op: &str, answer: Value, owner: Option<u64>, then: Option<Then>) {
        let play = answer["play"].as_bool().unwrap_or_default();
        if play || op == "clear" {
            self.station_event("skipped", self.play.seconds);
            if matches!(self.sleep, Sleep::End) {
                self.sleep = Sleep::Off;
            }
        }
        if op == "play" || op == "clear" {
            self.stations.begin(owner);
        }
        let searched = self.options().device_search;
        if let Some(library) = answer
            .get("library")
            .and_then(|library| serde_json::from_value(library.clone()).ok())
        {
            self.set_library(library);
        }
        if op == "options" && self.options().device_search != searched {
            self.filter = if searched { "" } else { "device" }.into();
        }
        if play {
            self.start_track();
        }
        if let Some(then) = then {
            then(self);
        }
    }

    fn set_library(&mut self, library: Library) {
        self.edits = library
            .edits
            .iter()
            .map(|edit| (edit.id.clone(), edit.clone()))
            .collect();
        self.favorites = library.favorites.iter().map(|t| t.id.clone()).collect();
        self.data.library = library;
    }

    pub fn refresh(&mut self, then: impl FnOnce(&mut Self) + 'static) {
        self.request("state", None, move |core, result| {
            let state = result.and_then(|value| {
                serde_json::from_value::<State>(value).map_err(|error| error.to_string())
            });
            match state {
                Ok(state) => core.receive(state),
                Err(error) => core.toast(error),
            }
            then(core);
        });
    }

    fn receive(&mut self, state: State) {
        let initial = !self.loaded;
        self.loaded = true;
        words::choose(&state.library.options.language);
        self.data.plugins = state.plugins;
        for plugin in &mut self.data.plugins {
            plugin.localize(words::locale());
        }
        self.data.device = state.device;
        self.set_library(state.library);
        self.merge_device();
        self.scan(self.music.clone(), "device");
        if let Some(tray) = &self.tray {
            tray.set_labels(ModelRc::new(VecModel::from(
                [
                    "tray.show",
                    "player.previous",
                    "tray.playPause",
                    "player.next",
                    "tray.quit",
                ]
                .map(|key| tr(key).into())
                .to_vec(),
            )));
        }
        if initial {
            self.route = Route::starting(&self.options().start);
        }
        let words = ui::Words::get(&self.window);
        words.set_revision(words.get_revision() + 1);
        let under = self.under.take();
        let sheet = self.sheet.take();
        self.go(self.route.clone());
        self.under = under;
        self.sheet = sheet;
    }

    pub fn scan(&mut self, folder: PathBuf, source: &'static str) {
        self.runtime.spawn_blocking(move || {
            let found = tracks::scan(&folder);
            let _ = slint::invoke_from_event_loop(move || {
                with_core(|core| core.scanned(found, source));
            });
        });
    }

    fn scanned(&mut self, found: Vec<LocalTrack>, source: &str) {
        self.local.retain(|id, _| id.source != source);
        let mut listed = vec![];
        for mut local in found {
            local.track.id.source = source.into();
            if source == FOLDER {
                local.track.id.key = local.path.to_string_lossy().into_owned();
                if !local.track.valid() {
                    continue;
                }
                listed.push(local.track.clone());
            }
            self.local.insert(local.track.id.clone(), local);
        }
        if source == FOLDER {
            self.folder = Rc::new(listed);
        }
        self.merge_device();
    }

    fn merge_device(&mut self) {
        let mut tracks: Vec<Track> = self
            .data
            .device
            .iter()
            .map(|track| {
                self.local
                    .get(&track.id)
                    .map_or_else(|| track.clone(), |local| local.track.clone())
            })
            .collect();
        tracks.extend(self.folder.iter().cloned());
        let album = |track: &Track| {
            self.local
                .get(&track.id)
                .map(|local| local.album.to_lowercase())
        };
        tracks.sort_by_cached_key(|track| {
            (
                track.artist.to_lowercase(),
                album(track),
                track.title.to_lowercase(),
            )
        });
        self.device = Rc::new(tracks);
    }

    pub fn list(&self, list: &List) -> Vec<Track> {
        match list {
            List::Likes => self.library().favorites.clone(),
            List::Device => self.device.to_vec(),
            List::Playlist(id) => self
                .playlist(id)
                .map(|list| list.tracks.clone())
                .unwrap_or_default(),
        }
    }

    pub fn go(&mut self, route: Route) {
        self.sheet = None;
        self.under = None;
        self.picker = None;
        self.cancel_login();
        self.feeds.clear();
        self.page += 1;
        self.find.clear();
        self.surfaces.pinned.clear();
        self.surfaces.screen.clear();
        self.route = route;
        self.enter();
    }

    pub fn back(&mut self) {
        if let Some(parent) = self.route.parent() {
            self.go(parent);
        }
    }

    pub fn close_sheet(&mut self) {
        self.picker = None;
        self.cancel_login();
        self.sheet = self.under.take();
        self.sheet_page += 1;
        self.surfaces.sheet.clear();
        self.surfaces.sheet_pinned.clear();
    }

    pub fn open(&mut self, sheet: Sheet) {
        self.picker = None;
        self.cancel_login();
        let previous = self.sheet.replace(sheet);
        if let Some(sources @ Sheet::Sources { .. }) = previous {
            if !matches!(self.sheet, Some(Sheet::Sources { .. })) {
                self.under = Some(sources);
            }
        }
        self.sheet_page += 1;
        self.surfaces.sheet.clear();
        self.surfaces.sheet_pinned.clear();
    }

    pub fn feed(&mut self, key: &str, source: &str, mut query: Value, artist: Option<String>) {
        query["source"] = source.into();
        let token = self.token();
        self.feeds.insert(
            key.to_owned(),
            Feed {
                source: source.to_owned(),
                query,
                artist,
                token,
                ..Default::default()
            },
        );
        self.load_more(key);
    }

    pub fn load_more(&mut self, key: &str) {
        let Some(feed) = self.feeds.get_mut(key).filter(|feed| !feed.loading) else {
            return;
        };
        feed.loading = true;
        feed.failed = false;
        let mut body = feed.query.clone();
        body["cursor"] = json!(feed.next);
        let (key, token) = (key.to_owned(), feed.token);
        self.request("list", Some(body), move |core, result| {
            let Some(feed) = core.feeds.get_mut(&key).filter(|f| f.token == token) else {
                return;
            };
            feed.loading = false;
            let page = result.ok().and_then(|mut page| {
                let tracks: Vec<Track> = serde_json::from_value(page["tracks"].take()).ok()?;
                Some((tracks, page["next"].as_str().map(str::to_owned)))
            });
            let Some((found, next)) = page else {
                feed.failed = true;
                return;
            };
            feed.next = next.filter(|_| !found.is_empty());
            let mut tracks = feed.tracks.to_vec();
            if let Some(name) = feed.artist.clone() {
                let mut seen: HashSet<MediaId> = tracks.iter().map(|t| t.id.clone()).collect();
                let found: Vec<Track> = found
                    .into_iter()
                    .filter(|track| {
                        core.credits(track)
                            .iter()
                            .any(|credit| credit.to_lowercase() == name)
                            && seen.insert(track.id.clone())
                    })
                    .collect();
                tracks.extend(found);
            } else {
                tracks.extend(found);
            }
            if let Some(feed) = core.feeds.get_mut(&key) {
                feed.tracks = Rc::new(tracks);
            }
        });
    }

    pub fn retry(&mut self, key: &str) {
        if let Some(feed) = self.feeds.get_mut(key) {
            feed.next = None;
            feed.tracks = Rc::default();
        }
        self.load_more(key);
    }

    pub fn act(&mut self, id: i32, op: &str, value: &str) {
        let surfaces = &self.surfaces;
        let act = [
            &surfaces.nav,
            &surfaces.pinned,
            &surfaces.screen,
            &surfaces.sheet_pinned,
            &surfaces.sheet,
            &surfaces.tools,
            &surfaces.picker,
        ]
        .into_iter()
        .find_map(|surface| surface.find(id));
        if let Some(act) = act {
            act(self, op, value);
        }
    }

    pub fn width(&self) -> i32 {
        (self.window.get_columns_hint() - 56).clamp(300, 1200)
    }

    pub fn picture(&self, path: &str) -> String {
        if self.options().hide_art {
            return String::new();
        }
        format!("{}{path}", self.base)
    }

    pub fn cover_key(&self, track: &Track) -> String {
        match self.edited(&track.id).and_then(|edit| edit.cover.as_ref()) {
            Some(path) => self.picture(path),
            None => self.source_cover(track),
        }
    }

    pub fn source_cover(&self, track: &Track) -> String {
        if let Some(local) = self.local.get(&track.id).filter(|local| local.pictured) {
            return format!("file:{}", local.path.display());
        }
        let Some(url) = track.cover.as_ref().filter(|_| !self.options().hide_art) else {
            return String::new();
        };
        if wavedot_model::local_cover(url) {
            return format!("{}{url}", self.base);
        }
        if self
            .plugin(&track.id.source)
            .is_some_and(|p| p.routed_artwork)
        {
            let mut target = reqwest::Url::parse(&format!("{}artwork", self.base))
                .expect("The host address is a valid URL");
            target
                .query_pairs_mut()
                .append_pair("source", &track.id.source)
                .append_pair("url", url);
            return target.into();
        }
        url.clone()
    }

    fn slim(&self) -> bool {
        self.width() < 756
    }

    pub fn draw(&mut self) {
        if !self.loaded {
            return;
        }
        self.paint_theme();
        self.draw_nav();

        let mut pinned = self.surfaces.pinned.page();
        let mut screen = self.surfaces.screen.page();
        pinned.slim = self.slim();
        screen.slim = self.slim();
        self.draw_route(&mut pinned, &mut screen);
        self.surfaces.pinned.show(pinned);
        self.surfaces.screen.show(screen);
        self.window.set_page(self.page);

        self.draw_sheet();
        self.draw_picker();
        self.draw_player();
        self.window.set_toast(self.toast.as_str().into());
        ui::Covers::get(&self.window).set_revision(self.covers);
    }

    fn draw_nav(&mut self) {
        let mut page = self.surfaces.nav.page();
        let items = self.nav_items(&mut page);
        self.surfaces.nav.show(page);
        if items != self.nav {
            self.window
                .set_nav(ModelRc::new(VecModel::from(items.clone())));
            self.nav = items;
        }
    }

    fn draw_sheet(&mut self) {
        let Some(sheet) = self.sheet.clone() else {
            self.window.set_sheet_open(false);
            return;
        };
        let mut pinned = self.surfaces.sheet_pinned.page();
        let mut body = self.surfaces.sheet.page();
        let mut tools = self.surfaces.tools.page();
        let view = self.describe_sheet(&sheet, &mut pinned, &mut body, &mut tools);
        self.surfaces.sheet_pinned.show(pinned);
        self.surfaces.sheet.show(body);
        self.surfaces.tools.show(tools);
        if view.tools != self.tools {
            self.window
                .set_sheet_tools(ModelRc::new(VecModel::from(view.tools.clone())));
            self.tools = view.tools;
        }
        self.window.set_sheet_title(view.title.into());
        self.window.set_sheet_tall(view.tall);
        self.window.set_sheet_wide(view.wide);
        self.window.set_sheet_page(self.sheet_page);
        self.window.set_sheet_reveal(view.reveal);
        self.window.set_sheet_open(true);
    }

    fn draw_picker(&mut self) {
        let Some(picker) = self.picker.clone() else {
            self.window.set_picker_open(false);
            return;
        };
        let mut page = self.surfaces.picker.page();
        for option in &picker.options {
            let (id, choose) = (option.id.clone(), picker.choose.clone());
            let current = option.id == picker.current;
            let action = page.tap(move |core| {
                core.picker = None;
                if !current {
                    choose(core, &id);
                }
            });
            page.add(
                Row::new("option")
                    .title(&option.name)
                    .detail(&option.detail)
                    .icon(option.icon)
                    .on(current)
                    .act(action),
            );
        }
        self.surfaces.picker.show(page);
        self.window.set_picker_title(picker.title.as_str().into());
        self.window.set_picker_open(true);
    }

    pub fn dark(&self) -> bool {
        match self.library().mode.as_str() {
            "dark" => true,
            "light" => false,
            _ => self.window.get_system_dark(),
        }
    }

    fn palette(&self, dark: bool) -> theme::Palette {
        let theme = self
            .data
            .plugins
            .iter()
            .filter(|p| p.active())
            .find_map(|p| p.manifest.theme.as_ref());
        theme::Palette::new(theme.map(|t| if dark { &t.dark } else { &t.light }))
    }

    fn paint_theme(&mut self) {
        let dark = self.dark();
        let palette = self.palette(dark);
        let options = self.options();
        let black = dark && options.black;
        let global = ui::Theme::get(&self.window);
        let color = |value: &str| theme::hex(value).unwrap_or_default();
        let pick = |key: &str, light: &str, night: &str| {
            palette
                .get(key)
                .unwrap_or_else(|| color(if dark { night } else { light }))
        };
        global.set_dark(dark);
        global.set_text(pick("text", "#1d1b20", "#e6e0e9"));
        global.set_muted(pick("muted", "#615c6b", "#cac4d0"));
        global.set_mint(pick("mint", "#9ef2e3", "#005046"));
        global.set_pine(pick("on_mint", "#005046", "#97f6e8"));
        global.set_berry(pick("berry", "#ffd8e4", "#5a263f"));
        global.set_jam(pick("on_berry", "#77234c", "#ffd8e4"));
        if black {
            global.set_base(color("#000000"));
            global.set_panel(color("#151417"));
            global.set_high(color("#242328"));
        } else {
            global.set_base(pick("background", "#fdf7ff", "#141218"));
            global.set_panel(pick("surface", "#f2ecf6", "#211f26"));
            global.set_high(pick("raised", "#eae4ef", "#35313f"));
        }
        global.set_motion(!options.reduced_motion);
        global.set_slim(self.slim());
        global.set_round_art(options.round_art);
        global.set_snow(!options.hide_snow);

        let mode = self.effect_mode();
        let ticket = if mode == "beat" { self.play.ticket } else { 0 };
        let key = format!(
            "{mode}/{ticket}/{}/{dark}/{palette:?}",
            self.library().accent
        );
        if key != self.effect {
            self.effect = key;
            self.seed = palette.seed(&self.library().accent);
            self.effect_start = Instant::now();
            self.beat = Beat::default();
            self.angle = -1;
            self.set_accent(palette.accent(&self.library().accent, dark));
        }
    }

    fn set_accent(&self, accent: theme::Accent) {
        let global = ui::Theme::get(&self.window);
        global.set_accent(accent.accent);
        global.set_tone(accent.tone);
        global.set_on_accent(accent.on);
    }

    fn effect_mode(&self) -> &'static str {
        if self.options().reduced_motion || !self.window.window().is_visible() {
            return "static";
        }
        match self.options().color_effect {
            ColorEffect::Flow => "flow",
            ColorEffect::Beat if self.play.playing => "beat",
            _ => "static",
        }
    }

    pub fn animate(&mut self) {
        let mode = self.effect_mode();
        if mode == "static" || self.effect.is_empty() {
            return;
        }
        let elapsed = self.effect_start.elapsed().as_millis() as u64;
        let offset = if mode == "flow" {
            elapsed as f32 / 200.0
        } else {
            self.beat.sample(self.audio.bass(), elapsed + 1000)
        };
        let hue = theme::hue(&self.seed) + offset;
        let angle = hue.round() as i32 % 360;
        if angle != self.angle {
            self.angle = angle;
            self.set_accent(theme::tinted(angle as f32, self.dark()));
        }
    }

    pub fn tick(&mut self) {
        if !self.loaded {
            return;
        }
        if self.toast_until.is_some_and(|until| Instant::now() > until) {
            self.toast_until = None;
            self.toast.clear();
            self.window.set_toast(Default::default());
        }
        let redraw = self.follow_playback() | self.check_sleep();
        self.animate();
        if redraw {
            self.draw();
        } else {
            self.draw_progress();
        }
        #[cfg(target_os = "windows")]
        self.frame.paint(&self.window);
    }
}

fn resets(body: &Value) -> bool {
    matches!(body["op"].as_str(), Some("play" | "clear"))
}

async fn answer(request: reqwest::RequestBuilder) -> Result<Value, String> {
    let response = request.send().await.map_err(|_| String::new())?;
    if !response.status().is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(text.chars().take(160).collect());
    }
    response.json().await.map_err(|_| String::new())
}

pub fn upload(
    core: &Core,
    path: &str,
    file: &Path,
    limit: u64,
) -> impl std::future::Future<Output = Result<Value, String>> + Send + 'static {
    let mut url = reqwest::Url::parse(&format!("{}{path}", core.base))
        .expect("The host address is a valid URL");
    if path == "files" {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        url.query_pairs_mut().append_pair("name", &name);
    }
    let (client, file) = (core.client.clone(), file.to_owned());
    async move {
        let file = tokio::fs::File::open(file)
            .await
            .map_err(|error| error.to_string())?;
        let size = file.metadata().await.map_or(0, |info| info.len());
        if size > limit {
            return Err("large".into());
        }
        let request = client
            .post(url)
            .header("content-type", "application/octet-stream")
            .header("content-length", size)
            .body(reqwest::Body::wrap_stream(
                tokio_util::io::ReaderStream::new(file),
            ));
        let response = request.send().await.map_err(|_| String::new())?;
        if !response.status().is_success() {
            let text = response.text().await.unwrap_or_default();
            return Err(text.chars().take(160).collect());
        }
        Ok(response.json().await.unwrap_or(Value::Null))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_returns_to_the_screen_that_opened_a_page() {
        let artist = Route::Artist {
            name: "A".into(),
            track: None,
            from: Box::new(Route::Collection(List::Likes)),
        };
        assert!(matches!(
            artist.parent(),
            Some(Route::Collection(List::Likes))
        ));
        assert!(matches!(Route::Appearance.parent(), Some(Route::Settings)));
        assert!(matches!(Route::Settings.parent(), Some(Route::Library)));
        assert!(Route::Library.parent().is_none());
    }

    #[test]
    fn only_new_queues_end_a_station() {
        assert!(resets(&json!({"op": "play"})) && resets(&json!({"op": "clear"})));
        assert!(!resets(&json!({"op": "advance"})));
    }
}
