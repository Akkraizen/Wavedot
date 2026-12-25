use crate::{
    core::{later, upload, Core, List, Route},
    data::{Field, Inspection, Module, Plugin},
    page::{Page, Row},
    player::Sleep,
    screens::tint,
    ui,
    words::{fill, host, plural, tr},
};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};
use wavedot_model::{Track, MAX_PLAYLIST_TITLE, MAX_TITLE};

const MAX_AUDIO: u64 = 512 * 1024 * 1024;
const MAX_IMAGE: u64 = 20 * 1024 * 1024;
const MAX_MODULE: u64 = 1024 * 1024;

#[derive(Clone)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub icon: &'static str,
    pub detail: String,
}

impl Choice {
    pub fn new(id: &str, name: impl Into<String>, icon: &'static str) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            icon,
            detail: String::new(),
        }
    }
}

type Pick = Rc<dyn Fn(&mut Core, &str)>;

#[derive(Clone)]
pub struct Picker {
    pub title: String,
    pub current: String,
    pub options: Vec<Choice>,
    pub choose: Pick,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Choose {
    Search,
    Artist,
}

impl Choose {
    pub fn accepts(self, plugin: &Plugin) -> bool {
        plugin.active() && plugin.manifest.search && (self == Self::Search || !plugin.manifest.live)
    }
}

type Verse = (Option<f64>, String);

#[derive(Clone)]
pub enum Words {
    Loading,
    Failed,
    Ready(String, Rc<Vec<Verse>>),
}

#[derive(Clone)]
pub struct Code {
    id: String,
    text: String,
    url: String,
    deadline: Instant,
    remember: bool,
    polling: bool,
}

#[derive(Clone)]
pub enum Step {
    Requesting,
    Waiting(Code),
    Failed(String),
}

#[derive(Clone)]
pub enum Check {
    Running,
    Failed(String),
    Ready(Rc<Inspection>, bool),
}

#[derive(Clone)]
pub enum Subject {
    Track(Track),
    Playlist(String),
}

#[derive(Clone)]
pub struct Draft {
    token: u64,
    subject: Subject,
    title: String,
    artist: String,
    picture: Option<String>,
    choice: Value,
}

#[derive(Clone)]
pub enum Sheet {
    Configure {
        source: String,
        tuning: bool,
        edits: BTreeMap<String, String>,
        busy: bool,
    },
    Login {
        source: String,
        token: u64,
        step: Step,
    },
    Menu(Track),
    SaveTo(Track),
    NewPlaylist {
        track: Option<Track>,
        name: String,
    },
    Playlist(String),
    DeletePlaylist(String),
    Edit(Draft),
    ClearHistory,
    Artists(Track),
    Now,
    Queue,
    Lyrics {
        track: Track,
        token: u64,
        words: Words,
    },
    Sleep,
    Install {
        token: u64,
        check: Check,
    },
    Uninstall(Module),
    Sources {
        choose: Option<Choose>,
        term: String,
        mode: &'static str,
    },
}

#[derive(Default)]
pub struct View {
    pub title: String,
    pub tools: Vec<ui::Item>,
    pub tall: bool,
    pub wide: bool,
    pub reveal: i32,
}

fn visible(fields: &[&Field], values: &BTreeMap<String, String>, field: &Field) -> bool {
    let Some((parent, expected)) = &field.visible_when else {
        return true;
    };
    let chosen = values.get(parent).filter(|value| !value.is_empty());
    let fallback = fields
        .iter()
        .find(|field| field.key == *parent)
        .and_then(|field| field.choices.first());
    chosen.or(fallback) == Some(expected)
}

pub fn parse_lyrics(text: &str) -> Vec<(Option<f64>, String)> {
    text.lines()
        .map(|line| {
            let timed = line.strip_prefix('[').and_then(|rest| {
                let (stamp, words) = rest.split_once(']')?;
                let (minutes, seconds) = stamp.split_once(':')?;
                let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit() || b == b'.');
                if !digits(minutes) || !digits(seconds) {
                    return None;
                }
                let time =
                    minutes.parse::<u32>().ok()? as f64 * 60.0 + seconds.parse::<f64>().ok()?;
                Some((Some(time), words.trim().to_owned()))
            });
            timed.unwrap_or_else(|| (None, line.to_owned()))
        })
        .collect()
}

fn active_line(lines: &[(Option<f64>, String)], seconds: f64) -> Option<usize> {
    lines
        .iter()
        .rposition(|(time, _)| time.is_some_and(|time| time <= seconds + 0.15))
}

impl Core {
    pub fn open_sources(&mut self, choose: Option<Choose>) {
        self.open(Sheet::Sources {
            choose,
            term: String::new(),
            mode: "all",
        });
    }

    pub fn configure(&mut self, source: &str, tuning: bool) {
        self.open(Sheet::Configure {
            source: source.into(),
            tuning,
            edits: BTreeMap::new(),
            busy: false,
        });
    }

    pub fn describe_sheet(
        &self,
        sheet: &Sheet,
        pinned: &mut Page,
        page: &mut Page,
        tools: &mut Page,
    ) -> View {
        let mut view = View {
            reveal: -1,
            ..Default::default()
        };
        match sheet {
            Sheet::Configure {
                source,
                tuning,
                edits,
                busy,
            } => view.title = self.configure_sheet(page, source, *tuning, edits, *busy),
            Sheet::Login { source, step, .. } => {
                view.title = fill("login.title", &[("name", &self.name_of(source))]);
                self.login_sheet(page, source, step);
            }
            Sheet::Menu(track) => {
                view.title = self.shown(track).title.clone();
                self.track_menu(page, track);
            }
            Sheet::SaveTo(track) => {
                view.title = tr("track.save");
                let owned = track.clone();
                page.menu(&tr("library.playlist"), "plus", move |core| {
                    core.open(Sheet::NewPlaylist {
                        track: Some(owned.clone()),
                        name: String::new(),
                    })
                });
                for playlist in &self.library().playlists {
                    let (list, track) = (playlist.clone(), track.clone());
                    page.menu(&playlist.title, "library", move |core| {
                        let name = list.title.clone();
                        core.close_sheet();
                        core.change_then(
                            json!({"op": "add", "playlist": list.id, "track": track}),
                            move |core| core.toast(fill("library.added", &[("name", &name)])),
                        );
                    });
                }
            }
            Sheet::NewPlaylist { name, .. } => {
                view.title = tr("library.playlist");
                let action = page.on(|core, op, value| {
                    if let Some(Sheet::NewPlaylist { name, .. }) = &mut core.sheet {
                        *name = value.chars().take(MAX_PLAYLIST_TITLE).collect();
                    }
                    if op == "accept" {
                        core.create_playlist();
                    }
                });
                page.add(
                    Row::new("field")
                        .key(format!("playlist-{}", self.sheet_page))
                        .detail(tr("library.name"))
                        .value(name)
                        .on(true)
                        .act(action),
                );
                let create = page.button(
                    &tr("library.create"),
                    "plus",
                    "primary",
                    Core::create_playlist,
                );
                page.confirm(vec![create]);
            }
            Sheet::Playlist(id) => view.title = self.playlist_menu(page, id),
            Sheet::Edit(draft) => view.title = self.edit_sheet(page, draft),
            Sheet::DeletePlaylist(id) => {
                view.title = tr("library.confirm");
                if let Some(playlist) = self.playlist(id) {
                    page.hint(&playlist.title);
                }
                let id = id.clone();
                let delete = page.button(&tr("common.delete"), "trash", "primary", move |core| {
                    core.change_then(json!({"op": "delete", "playlist": id}), |core| {
                        core.go(Route::Library)
                    });
                });
                let cancel = cancel(page);
                page.confirm(vec![cancel, delete]);
            }
            Sheet::ClearHistory => {
                view.title = tr("history.confirm");
                page.hint(tr("history.warning"));
                let clear = page.button(&tr("common.clear"), "trash", "primary", |core| {
                    core.change_then(json!({"op": "clear_history"}), Core::close_sheet);
                });
                let cancel = cancel(page);
                page.confirm(vec![cancel, clear]);
            }
            Sheet::Artists(track) => {
                view.title = tr("artists.title");
                for name in self.credits(track) {
                    let (artist, track) = (name.clone(), track.clone());
                    page.menu(&name, "artists", move |core| {
                        core.go_artist(artist.clone(), Some(track.clone()))
                    });
                }
            }
            Sheet::Now => {
                view.title = tr("player.now");
                if self.current().is_some() {
                    page.add(Row::new("now"));
                    self.panel_menu(page, "player");
                } else {
                    page.hint(tr("player.idle"));
                }
            }
            Sheet::Queue => self.queue_sheet(page, &mut view),
            Sheet::Lyrics { track, words, .. } => self.lyrics_sheet(page, track, words, &mut view),
            Sheet::Sleep => self.sleep_sheet(page, &mut view),
            Sheet::Install { check, .. } => view.title = self.install_sheet(page, check),
            Sheet::Uninstall(module) => {
                view.title = tr("module.remove");
                page.text(fill("module.warning", &[("name", &module.name)]));
                let module = module.clone();
                let remove = page.button(&tr("common.remove"), "trash", "primary", move |core| {
                    core.change_module("remove", &module.id, &module)
                });
                let cancel = cancel(page);
                page.confirm(vec![cancel, remove]);
            }
            Sheet::Sources { choose, term, mode } => {
                view.title = tr("plugin.sources");
                view.tall = true;
                view.wide = true;
                if choose.is_none() {
                    view.tools =
                        vec![tools.round(&tr("plugin.add"), "plus", "tonal", Core::pick_module)];
                }
                self.sources_sheet(pinned, page, *choose, term, mode);
            }
        }
        view
    }

    fn name_of(&self, source: &str) -> String {
        self.plugin(source)
            .map(|p| p.manifest.name.clone())
            .unwrap_or_default()
    }

    fn create_playlist(&mut self) {
        let Some(Sheet::NewPlaylist { track, name }) = self.sheet.clone() else {
            return;
        };
        let name = name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        let tracks: Vec<Track> = track.into_iter().collect();
        let body = json!({"op": "create", "name": name, "tracks": tracks});
        self.change_then(body, move |core| {
            core.close_sheet();
            core.toast(fill("library.created", &[("name", &name)]));
        });
    }

    fn playlist_menu(&self, page: &mut Page, id: &str) -> String {
        let lists = &self.library().playlists;
        let Some(place) = lists.iter().position(|list| list.id == id) else {
            return String::new();
        };
        let owned = id.to_owned();
        page.menu(&tr("library.edit"), "edit", move |core| {
            core.edit_playlist(&owned)
        });
        for (key, icon, to) in moves(place, lists.len(), "library.earlier", "library.later") {
            let body = json!({"op": "move_playlist", "playlist": id, "to": to});
            page.menu(&tr(key), icon, move |core| {
                core.close_sheet();
                core.change(body.clone());
            });
        }
        let owned = id.to_owned();
        page.menu(&tr("library.delete"), "trash", move |core| {
            core.open(Sheet::DeletePlaylist(owned.clone()))
        });
        lists[place].title.clone()
    }

    fn edit_track(&mut self, track: &Track) {
        let shown = self.shown(track).into_owned();
        let picture = self.edited(&track.id).and_then(|edit| edit.cover.clone());
        let draft = Draft {
            token: self.token(),
            subject: Subject::Track(track.clone()),
            title: shown.title,
            artist: shown.artist,
            picture,
            choice: json!("keep"),
        };
        self.open(Sheet::Edit(draft));
    }

    fn edit_playlist(&mut self, id: &str) {
        let Some(playlist) = self.playlist(id).cloned() else {
            return;
        };
        let draft = Draft {
            token: self.token(),
            subject: Subject::Playlist(playlist.id),
            title: playlist.title,
            artist: String::new(),
            picture: playlist.cover,
            choice: json!("keep"),
        };
        self.open(Sheet::Edit(draft));
    }

    fn draft(&mut self, token: u64) -> Option<&mut Draft> {
        match &mut self.sheet {
            Some(Sheet::Edit(draft)) if draft.token == token => Some(draft),
            _ => None,
        }
    }

    fn edit_sheet(&self, page: &mut Page, draft: &Draft) -> String {
        let token = draft.token;
        let (heading, label, limit, first) = match &draft.subject {
            Subject::Track(track) => ("track.edit", "edit.title", MAX_TITLE, Some(track)),
            Subject::Playlist(id) => (
                "library.edit",
                "library.name",
                MAX_PLAYLIST_TITLE,
                self.playlist(id).and_then(|list| list.tracks.first()),
            ),
        };
        let action = page.on(move |core, op, value| {
            if let Some(draft) = core.draft(token) {
                draft.title = value.chars().take(limit).collect();
            }
            if op == "accept" {
                core.save_draft();
            }
        });
        page.add(
            Row::new("field")
                .key(format!("title-{token}"))
                .title(tr(label))
                .value(&draft.title)
                .on(true)
                .act(action),
        );
        if let Subject::Track(_) = &draft.subject {
            let action = page.on(move |core, op, value| {
                if let Some(draft) = core.draft(token) {
                    draft.artist = value.to_owned();
                }
                if op == "accept" {
                    core.save_draft();
                }
            });
            page.add(
                Row::new("field")
                    .key(format!("artist-{token}"))
                    .title(tr("edit.artists"))
                    .detail(tr("edit.commas"))
                    .value(&draft.artist)
                    .act(action),
            );
        }
        let mut items = vec![
            page.button(&tr("edit.image"), "image", "tonal", move |core| {
                core.pick_image(token)
            }),
        ];
        if draft.picture.is_some() {
            items.push(
                page.button(&tr("edit.removeImage"), "trash", "soft", move |core| {
                    if let Some(draft) = core.draft(token) {
                        draft.picture = None;
                        draft.choice = json!("reset");
                    }
                }),
            );
        }
        let mut row = Row::new("artwork").items(items);
        row.block.cover = match (&draft.picture, &draft.subject, first) {
            (Some(path), _, _) => format!("{}{path}", self.base),
            (None, Subject::Track(track), _) => self.source_cover(track),
            (None, _, Some(track)) => self.cover_key(track),
            _ => String::new(),
        }
        .into();
        row.block.tint = first.map_or(0, |track| tint(&self.shown(track).title));
        page.add(row);
        let mut actions = vec![cancel(page)];
        if let Subject::Track(track) = &draft.subject {
            if self.edited(&track.id).is_some() {
                let body = json!({"op": "restore", "id": track.id});
                actions.push(
                    page.button(&tr("edit.restore"), "undo", "soft", move |core| {
                        core.change_then(body.clone(), Core::close_sheet)
                    }),
                );
            }
        }
        actions.push(page.button(&tr("common.save"), "check", "primary", Core::save_draft));
        page.confirm(actions);
        tr(heading)
    }

    fn save_draft(&mut self) {
        let Some(Sheet::Edit(draft)) = self.sheet.clone() else {
            return;
        };
        let body = match draft.subject {
            Subject::Track(track) => json!({
                "op": "edit",
                "track": track,
                "title": draft.title,
                "artist": draft.artist,
                "cover": draft.choice,
            }),
            Subject::Playlist(id) => json!({
                "op": "update",
                "playlist": id,
                "name": draft.title,
                "cover": draft.choice,
            }),
        };
        self.change_then(body, Core::close_sheet);
    }

    fn pick_image(&mut self, token: u64) {
        let dialog = rfd::AsyncFileDialog::new()
            .add_filter(tr("edit.image"), &["png", "jpg", "jpeg", "webp", "gif"])
            .pick_file();
        self.send(
            async move {
                let file = dialog.await.map(|file| file.path().to_owned());
                Ok(json!(file))
            },
            move |core, result| {
                let file: Option<PathBuf> =
                    result.ok().and_then(|v| serde_json::from_value(v).ok());
                if let Some(file) = file {
                    core.use_image(token, file);
                }
            },
        );
    }

    fn use_image(&mut self, token: u64, file: PathBuf) {
        let task = upload(self, "artwork", &file, MAX_IMAGE);
        self.send(task, move |core, result| match result {
            Ok(answer) => {
                if let Some(draft) = core.draft(token) {
                    draft.picture = answer["cover"].as_str().map(str::to_owned);
                    draft.choice = json!({"use": answer["cover"]});
                }
            }
            Err(error) if error == "large" => core.toast(tr("error.image")),
            Err(error) => core.toast(error),
        });
    }

    fn track_menu(&self, page: &mut Page, track: &Track) {
        let owned = track.clone();
        page.menu(&tr("track.enqueue"), "queue", move |core| {
            core.close_sheet();
            core.change_then(json!({"op": "enqueue", "track": owned}), |core| {
                core.toast(tr("track.queued"))
            });
        });
        let owned = track.clone();
        page.menu(&tr("track.save"), "plus", move |core| {
            core.open(Sheet::SaveTo(owned.clone()))
        });
        let owned = track.clone();
        page.menu(&tr("track.edit"), "edit", move |core| {
            core.edit_track(&owned)
        });
        if !self.credits(track).is_empty() {
            let owned = track.clone();
            page.menu(&tr("track.artist"), "artists", move |core| {
                core.close_sheet();
                core.open_artist(&owned);
            });
        }
        let list = match &self.route {
            Route::Collection(List::Playlist(id)) => self.playlist(id),
            _ => None,
        };
        let place = list.and_then(|list| list.tracks.iter().position(|t| t.id == track.id));
        if let (Some(list), Some(place)) = (list, place) {
            for (key, icon, to) in moves(place, list.tracks.len(), "track.up", "track.down") {
                let body =
                    json!({"op": "move_track", "playlist": list.id, "id": track.id, "to": to});
                page.menu(&tr(key), icon, move |core| {
                    core.close_sheet();
                    core.change(body.clone());
                });
            }
            let body = json!({"op": "remove", "playlist": list.id, "id": track.id});
            page.menu(&tr("track.remove"), "trash", move |core| {
                core.close_sheet();
                core.change(body.clone());
            });
        }
        let mut active = self.data.plugins.iter().filter(|p| p.active());
        if active.any(|p| p.manifest.lyrics) && !self.is_live(track) {
            let owned = track.clone();
            page.menu(&tr("track.lyrics"), "lyrics", move |core| {
                core.open_lyrics(&owned)
            });
        }
        if let Some(owner) = self
            .plugin(&track.id.source)
            .filter(|p| p.active() && p.manifest.likes)
        {
            let liked = self.liked(&track.id);
            let key = if liked {
                "track.mirrorOn"
            } else {
                "track.mirrorOff"
            };
            let name = owner.manifest.name.clone();
            let body = json!({"id": track.id, "liked": liked});
            page.menu(&fill(key, &[("name", &name)]), "favorite", move |core| {
                core.close_sheet();
                let name = name.clone();
                core.request("mirror", Some(body.clone()), move |core, result| {
                    core.toast(match result {
                        Ok(_) => fill("track.synced", &[("name", &name)]),
                        Err(error) => error,
                    });
                });
            });
        }
        for plugin in self.data.plugins.iter().filter(|p| p.active()) {
            if let Some(action) = &plugin.manifest.action {
                let label = format!("{action} · {}", plugin.manifest.name);
                let (source, track) = (plugin.manifest.id.clone(), track.clone());
                page.menu(&label, "plugin", move |core| {
                    core.go(Route::Action {
                        source: source.clone(),
                        track: track.clone(),
                    })
                });
            }
        }
        self.panel_menu(page, "track");
    }

    fn panel_menu(&self, page: &mut Page, slot: &str) {
        for (label, source, id) in self.panels(slot) {
            page.menu(&label, "plugin", move |core| core.go_panel(&source, &id));
        }
    }

    fn queue_sheet(&self, page: &mut Page, view: &mut View) {
        view.title = self
            .stations
            .active
            .as_ref()
            .and_then(|station| self.plugin(&station.source)?.manifest.station.clone())
            .unwrap_or_else(|| tr("player.queue"));
        let queue = &self.library().queue;
        if queue.tracks.is_empty() {
            return page.hint(tr("player.empty"));
        }
        view.tall = true;
        view.wide = true;
        self.tracks(page, &Rc::new(queue.tracks.clone()), true);
        let clear = page.button(&tr("player.clear"), "trash", "tonal", |core| {
            core.sleep = Sleep::Off;
            let seconds = core.play.seconds;
            core.station_event("skipped", seconds);
            core.stop_playback();
            core.change_then(json!({"op": "clear"}), Core::close_sheet);
        });
        page.confirm(vec![clear]);
    }

    fn open_lyrics(&mut self, track: &Track) {
        let token = self.token();
        self.open(Sheet::Lyrics {
            track: track.clone(),
            token,
            words: Words::Loading,
        });
        self.request("lyrics", Some(json!(track)), move |core, result| {
            let provider = |name: &str| {
                let plugins = &core.data.plugins;
                plugins
                    .iter()
                    .find(|p| p.base_name == name)
                    .map_or_else(|| name.to_owned(), |p| p.manifest.name.clone())
            };
            let found = match result {
                Err(_) => Words::Failed,
                Ok(answer) => {
                    let text = answer["text"].as_str().unwrap_or_default();
                    let lines = if text.is_empty() {
                        vec![]
                    } else {
                        parse_lyrics(text)
                    };
                    let name = answer["provider"].as_str().unwrap_or_default();
                    Words::Ready(provider(name), Rc::new(lines))
                }
            };
            if let Some(Sheet::Lyrics {
                token: open, words, ..
            }) = &mut core.sheet
            {
                if *open == token {
                    *words = found;
                }
            }
        });
    }

    fn lyrics_sheet(&self, page: &mut Page, track: &Track, words: &Words, view: &mut View) {
        view.title = tr("track.lyrics");
        let (provider, lines) = match words {
            Words::Loading => return page.hint(tr("common.loading")),
            Words::Failed => return page.hint(tr("player.unavailable")),
            Words::Ready(_, lines) if lines.is_empty() => {
                return page.hint(tr("player.noLyrics"));
            }
            Words::Ready(provider, lines) => (provider, lines),
        };
        view.tall = true;
        page.hint(provider);
        let playing = self.current().is_some_and(|current| current.id == track.id);
        let active = active_line(lines, self.play.seconds).filter(|_| playing);
        for (index, (time, text)) in lines.iter().enumerate() {
            let time = time.filter(|_| playing);
            let action = page.tap(move |core| {
                if let Some(time) = time {
                    core.seek(time);
                }
            });
            let mut row = Row::new("lyric")
                .title(text)
                .on(active == Some(index))
                .act(action);
            row.block.secret = time.is_some();
            page.add(row);
        }
        view.reveal = active.map_or(-1, |index| (index + 4).min(lines.len()) as i32);
    }

    fn sleep_sheet(&self, page: &mut Page, view: &mut View) {
        view.title = tr("timer.title");
        page.hint(self.sleep_text());
        fn done(core: &mut Core) {
            core.close_sheet();
            if !matches!(core.route, Route::Playback) {
                let text = match core.sleep {
                    Sleep::Off => tr("timer.disabled"),
                    _ => core.sleep_text(),
                };
                core.toast(text);
            }
        }
        let times = [5, 15, 30, 45, 60, 90].map(|minutes: u64| {
            let label = fill("timer.minutes", &[("n", &minutes.to_string())]);
            page.button(&label, "", "tonal", move |core| {
                core.set_sleep(minutes);
                done(core);
            })
        });
        page.buttons(times.to_vec());
        let mut items = vec![];
        if !matches!(self.sleep, Sleep::Off) {
            items.push(page.button(&tr("timer.disable"), "", "", |core| {
                core.sleep = Sleep::Off;
                done(core);
            }));
        }
        let mut end = page.button(&tr("timer.end"), "moon", "soft", |core| {
            core.sleep = Sleep::End;
            done(core);
        });
        end.disabled = !self.current().is_some_and(|track| !self.is_live(track));
        items.push(end);
        page.confirm(items);
    }

    fn sources_sheet(
        &self,
        pinned: &mut Page,
        page: &mut Page,
        choose: Option<Choose>,
        term: &str,
        mode: &'static str,
    ) {
        let action = pinned.on(|core, _, value| {
            if let Some(Sheet::Sources { term, .. }) = &mut core.sheet {
                *term = value.to_owned();
            }
        });
        pinned.add(
            Row::new("field")
                .key(format!("sources-{}", self.sheet_page))
                .detail(tr("sources.find"))
                .icon("search")
                .value(term)
                .on(true)
                .act(action),
        );
        if choose.is_none() {
            let modes = [
                ("all", "search.all"),
                ("on", "sources.on"),
                ("off", "sources.off"),
                ("installed", "plugin.installed"),
            ];
            let tabs = modes.map(|(id, key)| {
                let style = if id == mode { "picked" } else { "soft" };
                pinned.button(&tr(key), "", style, move |core| {
                    if let Some(Sheet::Sources { mode, .. }) = &mut core.sheet {
                        *mode = id;
                    }
                })
            });
            pinned.buttons(tabs.to_vec());
        }
        let term = term.trim().to_lowercase();
        let mut found: Vec<&Plugin> = self
            .data
            .plugins
            .iter()
            .filter(|p| choose.is_none_or(|choose| choose.accepts(p)))
            .filter(|p| match mode {
                "on" => p.enabled,
                "off" => !p.enabled,
                "installed" => p.installed.is_some(),
                _ => true,
            })
            .filter(|p| {
                let m = &p.manifest;
                [&m.id, &m.name, &p.base_name, &m.description]
                    .into_iter()
                    .chain([&m.station, &m.section, &m.screen].into_iter().flatten())
                    .any(|text| text.to_lowercase().contains(&term))
            })
            .collect();
        found.sort_by_cached_key(|p| p.manifest.name.to_lowercase());
        if found.is_empty() {
            page.hint(tr("search.none"));
        }
        for plugin in found {
            let m = &plugin.manifest;
            let source = m.id.clone();
            if let Some(choose) = choose {
                let action = page.tap(move |core| {
                    core.close_sheet();
                    match choose {
                        Choose::Search => {
                            core.filter = source.clone();
                            core.update_search();
                        }
                        Choose::Artist => core.find_artist(&source),
                    }
                });
                page.add(
                    Row::new("row")
                        .title(&m.name)
                        .detail(&m.description)
                        .icon(plugin.icon())
                        .act(action),
                );
                continue;
            }
            let busy = self.busy.contains(&m.id);
            let status = match (busy, &plugin.account) {
                (true, _) if plugin.enabled => tr("plugin.disabling"),
                (true, _) => tr("plugin.enabling"),
                (false, Some(account)) if plugin.active() => account.clone(),
                _ => host(&plugin.status),
            };
            let id = source.clone();
            let action = page.on(move |core, op, _| match op {
                "toggle" => core.toggle_plugin(&id),
                _ => core.configure(&id, false),
            });
            let opens =
                m.screen.is_some() || m.station.is_some() || m.section.is_some() || m.search;
            let second = if plugin.active() && opens {
                page.tap(move |core| core.open_source(&source))
            } else {
                0
            };
            let mut row = Row::new("plugin")
                .title(&m.name)
                .detail(status)
                .value(fill("sources.open", &[("name", &m.name)]))
                .icon(plugin.icon())
                .on(plugin.enabled)
                .act(action);
            row.block.busy = busy;
            row.block.secret = plugin.active();
            row.block.second = second;
            page.add(row);
        }
    }

    fn open_source(&mut self, source: &str) {
        let Some(m) = self.plugin(source).map(|p| p.manifest.clone()) else {
            return;
        };
        if m.station.is_some() || m.screen.is_some() || m.section.is_some() {
            let from = Box::new(self.route.clone());
            self.go(Route::Plugin { id: m.id, from });
        } else {
            self.search_in(source);
        }
    }

    fn update_plugin(
        &mut self,
        body: Value,
        then: impl FnOnce(&mut Core, Result<Plugin, String>) + 'static,
    ) {
        let source = body["source"].as_str().unwrap_or_default().to_owned();
        self.request("settings", Some(body), move |core, result| {
            let plugin = result.and_then(|value| {
                serde_json::from_value::<Plugin>(value).map_err(|error| error.to_string())
            });
            if plugin.is_ok() {
                core.stations.disconnect(&source);
                if core.current().is_some_and(|t| t.id.source == source) {
                    core.stop_playback();
                }
            }
            then(core, plugin);
        });
    }

    fn toggle_plugin(&mut self, source: &str) {
        let Some(plugin) = self.plugin(source) else {
            return;
        };
        let enabled = !plugin.enabled;
        if !self.busy.insert(source.to_owned()) {
            return;
        }
        let id = source.to_owned();
        self.update_plugin(
            json!({"source": source, "enabled": enabled}),
            move |core, result| {
                core.busy.remove(&id);
                match result {
                    Ok(_) => core.refresh(|_| {}),
                    Err(error) => core.toast(error),
                }
            },
        );
    }

    fn fields<'a>(&self, plugin: &'a Plugin, tuning: bool) -> Vec<&'a Field> {
        let login = plugin.manifest.device_login.as_ref();
        plugin
            .manifest
            .fields
            .iter()
            .filter(|field| {
                login.is_none_or(|login| {
                    field.key != login.field && (plugin.account.is_some() || field.before_login)
                }) && (!tuning || field.tuning)
            })
            .collect()
    }

    fn form(&self) -> Option<(String, BTreeMap<String, String>)> {
        let Some(Sheet::Configure {
            source,
            tuning,
            edits,
            ..
        }) = &self.sheet
        else {
            return None;
        };
        let plugin = self.plugin(source)?;
        let fields = self.fields(plugin, *tuning);
        let mut values = plugin.values.clone();
        values.extend(edits.clone());
        let form = fields
            .iter()
            .filter(|field| visible(&fields, &values, field))
            .map(|field| {
                let value = values.get(&field.key).map(|value| value.trim().to_owned());
                let value = value
                    .filter(|value| !value.is_empty())
                    .or_else(|| field.choices.first().cloned())
                    .unwrap_or_default();
                (field.key.clone(), value)
            })
            .collect();
        Some((source.clone(), form))
    }

    fn edit(&mut self, key: &str, value: &str) {
        if let Some(Sheet::Configure { edits, .. }) = &mut self.sheet {
            edits.insert(key.to_owned(), value.to_owned());
        }
    }

    fn submit(&mut self, enabled: bool, forget: bool, save: bool) {
        let Some((source, values)) = self.form() else {
            return;
        };
        let Some(Sheet::Configure { tuning, busy, .. }) = &mut self.sheet else {
            return;
        };
        if std::mem::replace(busy, true) {
            return;
        }
        let tuning = *tuning;
        let values = if save { json!(values) } else { json!({}) };
        let body =
            json!({"source": source, "enabled": enabled, "forget": forget, "values": values});
        self.update_plugin(body, move |core, result| {
            let plugin = match result {
                Ok(plugin) => plugin,
                Err(error) => {
                    if let Some(Sheet::Configure { busy, .. }) = &mut core.sheet {
                        *busy = false;
                    }
                    return core.toast(error);
                }
            };
            core.close_sheet();
            let ready = plugin.active();
            let import = enabled
                && ready
                && save
                && !tuning
                && plugin.manifest.likes
                && plugin.manifest.device_login.is_none();
            core.refresh(move |core| {
                if enabled && !ready {
                    core.toast(host(&plugin.status));
                }
                if tuning && ready {
                    core.start_station(&source);
                } else if import {
                    core.import_likes(&source);
                }
            });
        });
    }

    fn import_likes(&mut self, source: &str) {
        self.toast(tr("plugin.importing"));
        let body = json!({"kind": "likes", "source": source});
        self.request("list", Some(body), |core, result| match result {
            Ok(mut page) => {
                let tracks = page["tracks"].take();
                let count = plural("tracks", tracks.as_array().map_or(0, Vec::len));
                core.change_then(json!({"op": "import", "tracks": tracks}), move |core| {
                    core.toast(fill("plugin.imported", &[("tracks", &count)]))
                });
            }
            Err(error) => core.toast(error),
        });
    }

    fn configure_sheet(
        &self,
        page: &mut Page,
        source: &str,
        tuning: bool,
        edits: &BTreeMap<String, String>,
        busy: bool,
    ) -> String {
        let Some(plugin) = self.plugin(source) else {
            page.hint(host("Plugin missing"));
            return tr("nav.settings");
        };
        let m = &plugin.manifest;
        let login = m.device_login.is_some();
        if tuning {
            if plugin.mix {
                page.hint(&m.description);
                let catalogs: Vec<&str> = self
                    .data
                    .plugins
                    .iter()
                    .filter(|p| p.active() && p.manifest.discovery)
                    .map(|p| p.manifest.name.as_str())
                    .collect();
                page.hint(if catalogs.is_empty() {
                    tr("mix.none")
                } else {
                    fill("mix.catalog", &[("names", &catalogs.join(", "))])
                });
            }
        } else {
            page.hint(format!("{} · {}", m.description, m.version));
            page.text(host(&plugin.status));
        }
        if let Some(module) = &plugin.installed {
            permissions(page, module);
        }
        if let Some(account) = plugin.account.as_ref().filter(|_| login && !tuning) {
            page.add(Row::new("strong").title(fill("login.account", &[("name", account)])));
            let (source, enabled) = (source.to_owned(), plugin.enabled);
            let out = page.button(&tr("login.out"), "", "soft", move |core| {
                let body = json!({"source": source, "enabled": enabled, "sign_out": true});
                core.update_plugin(body, |core, result| match result {
                    Ok(_) => {
                        core.close_sheet();
                        core.refresh(|core| core.toast(tr("login.signedOut")));
                    }
                    Err(error) => core.toast(error),
                });
            });
            page.buttons(vec![out]);
        }
        let fields = self.fields(plugin, tuning);
        let mut values = plugin.values.clone();
        values.extend(edits.clone());
        for field in fields.iter().filter(|f| visible(&fields, &values, f)) {
            let value = values.get(&field.key).cloned().unwrap_or_default();
            let key = field.key.clone();
            let mut hint = field.hint.clone();
            if field.choices.is_empty() {
                let action = page.on(move |core, op, value| {
                    core.edit(&key, value);
                    if op == "accept" {
                        core.submit(true, false, true);
                    }
                });
                let placeholder = match (field.secret, plugin.provided.contains(&field.key)) {
                    (true, true) => tr("plugin.sessionSet"),
                    (true, false) => tr("plugin.session"),
                    _ => String::new(),
                };
                let mut row = Row::new("field")
                    .key(format!("{source}/{}/{}", field.key, self.sheet_page))
                    .title(&field.label)
                    .detail(placeholder)
                    .value(value)
                    .act(action);
                row.block.secret = field.secret;
                page.add(row);
            } else {
                let selected = Some(&value)
                    .filter(|value| field.choices.contains(value))
                    .or(field.choices.first())
                    .cloned()
                    .unwrap_or_default();
                if let Some(text) = field.hints.get(&selected) {
                    hint = text.clone();
                }
                let options = field
                    .choices
                    .iter()
                    .map(|id| Choice::new(id, field.labels.get(id).unwrap_or(id), ""))
                    .collect();
                self.choice(
                    page,
                    &field.label,
                    "",
                    &selected,
                    options,
                    move |core, value| core.edit(&key, value),
                );
            }
            if !hint.is_empty() {
                page.hint(hint);
            }
        }
        if tuning {
            let cancel = cancel(page);
            let mut play = page.button(&tr("player.play"), "play", "primary", |core| {
                core.submit(true, false, true)
            });
            play.disabled = busy;
            page.confirm(vec![cancel, play]);
            return m.station.clone().unwrap_or_default();
        }
        if login && plugin.account.is_none() && plugin.enabled {
            let id = source.to_owned();
            let sign_in = page.button(&tr("login.in"), "", "primary", move |core| {
                let changed = core.form().map(|(_, values)| values).filter(|values| {
                    let saved = core.plugin(&id).map(|p| &p.values);
                    values
                        .iter()
                        .any(|(key, value)| saved.and_then(|saved| saved.get(key)) != Some(value))
                });
                let Some(values) = changed else {
                    return core.sign_in(&id);
                };
                let source = id.clone();
                let body = json!({"source": id, "enabled": true, "values": values});
                core.update_plugin(body, move |core, result| match result {
                    Ok(mut plugin) => {
                        plugin.localize(crate::words::locale());
                        if let Some(old) = core
                            .data
                            .plugins
                            .iter_mut()
                            .find(|p| p.manifest.id == source)
                        {
                            *old = plugin;
                        }
                        core.sign_in(&source);
                    }
                    Err(error) => core.toast(error),
                });
            });
            page.buttons(vec![sign_in]);
        }
        if fields.iter().any(|field| field.secret) {
            page.hint(tr("plugin.secret"));
        }
        if m.likes && plugin.active() {
            let id = source.to_owned();
            let import = page.button(&tr("plugin.import"), "favorite", "tonal", move |core| {
                core.close_sheet();
                core.import_likes(&id);
            });
            page.buttons(vec![import]);
        }
        let mut items = vec![];
        if let Some(module) = plugin.installed.clone() {
            items.push(page.button(&tr("common.remove"), "trash", "", move |core| {
                core.open(Sheet::Uninstall(module.clone()))
            }));
        }
        if !plugin.provided.is_empty() && !login {
            items.push(page.button(&tr("plugin.forget"), "", "", |core| {
                core.submit(false, true, false)
            }));
        }
        let enabled = plugin.enabled;
        let key = if enabled { "plugin.off" } else { "plugin.on" };
        items.push(page.button(&tr(key), "", "soft", move |core| {
            core.submit(!enabled, false, false)
        }));
        if !fields.is_empty() {
            let key = if login && enabled {
                "common.save"
            } else {
                "plugin.save"
            };
            items.push(page.button(&tr(key), "check", "primary", |core| {
                core.submit(true, false, true)
            }));
        }
        items.iter_mut().for_each(|item| item.disabled = busy);
        page.confirm(items);
        m.name.clone()
    }

    fn sign_in(&mut self, source: &str) {
        let token = self.token();
        self.open(Sheet::Login {
            source: source.into(),
            token,
            step: Step::Requesting,
        });
        let url = self
            .plugin(source)
            .and_then(|p| p.manifest.device_login.as_ref())
            .map(|login| login.verification_url.clone())
            .unwrap_or_default();
        let source = source.to_owned();
        let body = json!({ "source": source });
        self.request("login/start", Some(body), move |core, result| {
            let answer = match result {
                Ok(answer) => answer,
                Err(error) => return core.login_failed(token, error),
            };
            let id = answer["id"].as_str().unwrap_or_default().to_owned();
            let Some(step) = core.login_step(token) else {
                let body = json!({"source": source, "id": id});
                return core.request("login/cancel", Some(body), |_, _| {});
            };
            let lifetime = answer["expires_in"].as_u64().unwrap_or_default();
            *step = Step::Waiting(Code {
                id,
                text: answer["user_code"].as_str().unwrap_or_default().to_owned(),
                url,
                deadline: Instant::now() + Duration::from_secs(lifetime),
                remember: true,
                polling: false,
            });
            core.poll_login(token, answer["retry_ms"].as_u64().unwrap_or(5000));
        });
    }

    fn login_step(&mut self, token: u64) -> Option<&mut Step> {
        match &mut self.sheet {
            Some(Sheet::Login {
                token: open, step, ..
            }) if *open == token => Some(step),
            _ => None,
        }
    }

    fn login_failed(&mut self, token: u64, error: String) {
        if self.login_step(token).is_some() {
            self.cancel_login();
            if let Some(step) = self.login_step(token) {
                *step = Step::Failed(error);
            }
        }
    }

    pub fn cancel_login(&mut self) {
        if let Some(Sheet::Login {
            source,
            step: Step::Waiting(code),
            ..
        }) = &self.sheet
        {
            let body = json!({"source": source, "id": code.id});
            self.request("login/cancel", Some(body), |_, _| {});
        }
    }

    fn poll_login(&mut self, token: u64, wait: u64) {
        later(Duration::from_millis(wait.max(1)), move |core| {
            let Some(Sheet::Login {
                source,
                token: open,
                step: Step::Waiting(code),
            }) = &mut core.sheet
            else {
                return;
            };
            if *open != token {
                return;
            }
            if Instant::now() >= code.deadline {
                return core.login_failed(token, tr("login.expired"));
            }
            code.polling = true;
            let body = json!({"source": source, "id": code.id, "remember": code.remember});
            core.request("login/poll", Some(body), move |core, result| {
                let mut answer = match result {
                    Ok(answer) => answer,
                    Err(error) => return core.login_failed(token, error),
                };
                let plugin = serde_json::from_value::<Plugin>(answer["plugin"].take()).ok();
                let Some(Step::Waiting(code)) = core.login_step(token) else {
                    if plugin.is_some() {
                        core.refresh(|_| {});
                    }
                    return;
                };
                code.polling = false;
                let Some(plugin) = plugin else {
                    return core.poll_login(token, answer["retry_ms"].as_u64().unwrap_or(5000));
                };
                if let Some(step) = core.login_step(token) {
                    *step = Step::Requesting;
                }
                core.close_sheet();
                core.refresh(move |core| {
                    let name = plugin.account.clone().unwrap_or_default();
                    core.toast(fill("login.account", &[("name", &name)]));
                    if plugin.manifest.likes {
                        core.import_likes(&plugin.manifest.id);
                    }
                });
            });
        });
    }

    fn login_sheet(&self, page: &mut Page, source: &str, step: &Step) {
        let id = source.to_owned();
        let settings = move |core: &mut Core| core.configure(&id, false);
        match step {
            Step::Requesting => page.hint(tr("login.request")),
            Step::Failed(error) => {
                page.hint(error);
                let back = page.button(&tr("common.back"), "", "soft", settings);
                let id = source.to_owned();
                let again = page.button(&tr("common.again"), "", "primary", move |core| {
                    core.sign_in(&id)
                });
                page.confirm(vec![back, again]);
            }
            Step::Waiting(code) => {
                page.hint(tr("login.instructions"));
                let copied = page.tap(|core| core.toast(tr("login.copied")));
                let url = code.url.clone();
                let open = page.tap(move |_| {
                    if url.starts_with("https://") {
                        let _ = webbrowser::open(&url);
                    }
                });
                let mut link = Row::new("code")
                    .title(&code.url)
                    .detail(tr("login.copyLink"))
                    .value(fill("sources.open", &[("name", &self.name_of(source))]))
                    .act(copied);
                link.block.second = open;
                page.add(link);
                page.add(
                    Row::new("code")
                        .title(&code.text)
                        .detail(tr("login.copyCode"))
                        .on(true)
                        .act(copied),
                );
                let remember = page.tap(|core| {
                    if let Some(Sheet::Login {
                        step: Step::Waiting(code),
                        ..
                    }) = &mut core.sheet
                    {
                        if !code.polling {
                            code.remember = !code.remember;
                        }
                    }
                });
                page.add(
                    Row::new("check")
                        .title(tr("login.remember"))
                        .on(code.remember)
                        .act(remember),
                );
                page.add(Row::new("hint").title(tr("login.wait")).on(true));
                let cancel = page.button(&tr("common.cancel"), "", "soft", settings);
                page.confirm(vec![cancel]);
            }
        }
    }

    pub fn pick_module(&mut self) {
        let dialog = rfd::AsyncFileDialog::new()
            .add_filter("Wavedot", &["wasm"])
            .pick_file();
        self.send(
            async move {
                let file = dialog.await.map(|file| file.path().to_owned());
                Ok(json!(file))
            },
            |core, result| {
                if let Some(file) = result.ok().and_then(|v| serde_json::from_value(v).ok()) {
                    core.inspect_module(file);
                }
            },
        );
    }

    fn inspect_module(&mut self, file: PathBuf) {
        let token = self.token();
        self.open(Sheet::Install {
            token,
            check: Check::Running,
        });
        let task = upload(self, "plugins/inspect", &file, MAX_MODULE);
        self.send(task, move |core, result| {
            let Some(Sheet::Install { token: open, check }) = &mut core.sheet else {
                return;
            };
            if *open != token {
                return;
            }
            *check = match result.map(serde_json::from_value::<Inspection>) {
                Ok(Ok(inspection)) => Check::Ready(Rc::new(inspection), false),
                Err(error) if error == "large" => Check::Failed(tr("module.size")),
                Err(error) => Check::Failed(error),
                Ok(Err(_)) => Check::Failed(tr("module.failed")),
            };
        });
    }

    fn install_sheet(&self, page: &mut Page, check: &Check) -> String {
        let (inspection, busy) = match check {
            Check::Running => {
                page.hint(tr("module.verify"));
                return tr("plugin.add");
            }
            Check::Failed(error) => {
                page.hint(error);
                let again =
                    page.button(&tr("module.another"), "upload", "tonal", Core::pick_module);
                page.confirm(vec![again]);
                return tr("plugin.add");
            }
            Check::Ready(inspection, busy) => (inspection.clone(), *busy),
        };
        let plugin = &inspection.plugin;
        page.add(Row::new("strong").title(&plugin.name));
        page.hint(format!("{} · {}", plugin.id, plugin.version));
        page.text(&plugin.description);
        if let Some(previous) = &inspection.previous {
            page.text(fill(
                "module.previous",
                &[("name", &previous.name), ("version", &previous.version)],
            ));
        }
        permissions(page, plugin);
        page.add(Row::new("mono").title(format!("SHA-256 {}", inspection.sha256)));
        page.hint(tr("module.trust"));
        let replacing = inspection.previous.is_some();
        let key = if replacing {
            "module.replace"
        } else {
            "module.install"
        };
        let owned = inspection.clone();
        let mut install = page.button(&tr(key), "check", "primary", move |core| {
            if let Some(Sheet::Install {
                check: Check::Ready(_, busy),
                ..
            }) = &mut core.sheet
            {
                *busy = true;
            }
            core.change_module("install", &owned.id, &owned.plugin);
        });
        install.disabled = busy;
        let cancel = cancel(page);
        page.confirm(vec![cancel, install]);
        tr(if replacing {
            "module.replaceTitle"
        } else {
            "module.installTitle"
        })
    }

    fn change_module(&mut self, op: &'static str, id: &str, module: &Module) {
        let (source, name) = (module.id.clone(), module.name.clone());
        self.request(
            &format!("plugins/{op}"),
            Some(json!({ "id": id })),
            move |core, result| {
                if let Err(error) = result {
                    if let Some(Sheet::Install {
                        check: Check::Ready(_, busy),
                        ..
                    }) = &mut core.sheet
                    {
                        *busy = false;
                    }
                    return core.toast(error);
                }
                core.stations.disconnect(&source);
                if core.current().is_some_and(|t| t.id.source == source) {
                    core.stop_playback();
                }
                core.close_sheet();
                core.refresh(move |core| {
                    let key = if op == "remove" {
                        "module.removed"
                    } else {
                        "module.installed"
                    };
                    core.toast(fill(key, &[("name", &name)]));
                });
            },
        );
    }

    pub fn import_files(&mut self) {
        let dialog = rfd::AsyncFileDialog::new()
            .add_filter(
                tr("library.import"),
                &["mp3", "flac", "m4a", "mp4", "wav", "ogg", "opus", "webm"],
            )
            .pick_files();
        self.send(
            async move {
                let files = dialog.await.unwrap_or_default();
                let files: Vec<PathBuf> = files.iter().map(|f| f.path().to_owned()).collect();
                Ok(json!(files))
            },
            |core, result| {
                let files: Vec<PathBuf> = result
                    .ok()
                    .and_then(|v| serde_json::from_value(v).ok())
                    .unwrap_or_default();
                if !files.is_empty() {
                    core.import_next(Rc::new(files), 0, 0);
                }
            },
        );
    }

    fn import_next(&mut self, files: Rc<Vec<PathBuf>>, index: usize, added: usize) {
        let Some(file) = files.get(index).cloned() else {
            return self.refresh(move |core| {
                core.go(Route::Collection(List::Device));
                core.toast(fill(
                    "library.files",
                    &[
                        ("done", &added.to_string()),
                        ("total", &files.len().to_string()),
                    ],
                ));
            });
        };
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        self.toast(fill("library.adding", &[("name", &name)]));
        let task = upload(self, "files", &file, MAX_AUDIO);
        self.send(task, move |core, result| {
            core.import_next(files, index + 1, added + result.is_ok() as usize);
        });
    }
}

fn moves(
    place: usize,
    total: usize,
    before: &'static str,
    after: &'static str,
) -> Vec<(&'static str, &'static str, usize)> {
    let mut moves = vec![];
    if place > 0 {
        moves.push((before, "up", place - 1));
    }
    if place + 1 < total {
        moves.push((after, "lower", place + 1));
    }
    moves
}

fn cancel(page: &mut Page) -> ui::Item {
    page.button(&tr("common.cancel"), "", "soft", Core::close_sheet)
}

fn permissions(page: &mut Page, module: &Module) {
    if module.hosts.is_empty() {
        return page.hint(tr("module.offline"));
    }
    page.add(Row::new("strong").title(tr("module.access")));
    page.add(Row::new("mono").title(module.hosts.join("\n")));
    page.text(tr(if module.search {
        "module.search"
    } else {
        "module.browse"
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_possible_moves_are_offered() {
        let targets = |place, total| -> Vec<_> {
            moves(place, total, "before", "after")
                .into_iter()
                .map(|(key, _, to)| (key, to))
                .collect()
        };
        assert!(targets(0, 1).is_empty());
        assert_eq!(targets(0, 3), [("after", 1)]);
        assert_eq!(targets(1, 3), [("before", 0), ("after", 2)]);
        assert_eq!(targets(2, 3), [("before", 1)]);
    }

    #[test]
    fn synced_lyrics_follow_the_position() {
        let lines = parse_lyrics("[00:01.50] One\nplain\n[1:02] Two\n[ar: X]\n[xx:1] y");
        assert_eq!(lines[0], (Some(1.5), "One".into()));
        assert_eq!(lines[1], (None, "plain".into()));
        assert_eq!(lines[2], (Some(62.0), "Two".into()));
        assert_eq!(lines[3], (None, "[ar: X]".into()));
        assert_eq!(lines[4].0, None);
        assert_eq!(active_line(&lines, 0.5), None);
        assert_eq!(active_line(&lines, 30.0), Some(0));
        assert_eq!(active_line(&lines, 61.9), Some(2));
    }

    #[test]
    fn dependent_fields_follow_the_chosen_or_default_value() {
        let route = Field {
            key: "route".into(),
            choices: vec!["system".into(), "proxy".into()],
            ..Default::default()
        };
        let address = Field {
            key: "address".into(),
            visible_when: Some(("route".into(), "proxy".into())),
            ..Default::default()
        };
        let fields = [&route, &address];
        let mut values = BTreeMap::new();
        assert!(visible(&fields, &values, &route));
        assert!(!visible(&fields, &values, &address));
        values.insert("route".into(), "proxy".into());
        assert!(visible(&fields, &values, &address));
    }
}
