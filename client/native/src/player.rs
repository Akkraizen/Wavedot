use crate::{
    audio::Media,
    core::{Core, Route, FOLDER},
    sheets::Sheet,
    stream::Remote,
    ui,
    words::{fill, tr},
};
use serde_json::json;
use slint::Global;
use std::time::{Duration, Instant};
use wavedot_model::Repeat;

#[derive(Default)]
pub struct Playback {
    pub ticket: u64,
    pub playing: bool,
    pub loading: bool,
    pub loaded: bool,
    pub seconds: f64,
    pub duration: f64,
    saved: f64,
    recorded: u64,
    sought: Option<Instant>,
    volume: Option<f32>,
    muted: bool,
}

#[derive(Clone)]
pub enum Sleep {
    Off,
    End,
    Until(Instant, String),
}

pub fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Core {
    pub fn start_track(&mut self) {
        let Some(track) = self.current().cloned() else {
            return;
        };
        let start = if self.options().no_resume {
            0
        } else {
            self.library().queue.position
        };
        let ticket = self.token();
        self.play = Playback {
            ticket,
            loading: true,
            seconds: start as f64,
            saved: start as f64,
            duration: track.duration.unwrap_or_default() as f64,
            recorded: self.play.recorded,
            volume: self.play.volume,
            muted: self.play.muted,
            ..Default::default()
        };
        self.audio.stop();
        let start = Duration::from_secs(start);
        let path = match track.id.source.as_str() {
            "device" => Some(self.music.join(&track.id.key)),
            FOLDER => Some(track.id.key.clone().into()),
            _ => None,
        };
        if let Some(path) = path {
            return self.audio.open(ticket, Media::File(path), start);
        }
        self.request("resolve", Some(json!(track.id)), move |core, result| {
            if core.play.ticket != ticket {
                return;
            }
            let stream = result.map(|answer| {
                format!(
                    "{}{}",
                    core.base,
                    answer["stream"].as_str().unwrap_or_default()
                )
            });
            match stream {
                Ok(url) => {
                    let remote = Remote {
                        client: core.client.clone(),
                        runtime: core.runtime.clone(),
                        url,
                    };
                    core.audio.open(ticket, Media::Remote(remote), start);
                }
                Err(error) => {
                    core.stop_playback();
                    core.toast(error);
                }
            }
        });
    }

    pub fn stop_playback(&mut self) {
        self.audio.stop();
        self.play = Playback {
            ticket: self.token(),
            recorded: self.play.recorded,
            volume: self.play.volume,
            muted: self.play.muted,
            ..Default::default()
        };
    }

    pub fn toggle(&mut self) {
        if self.current().is_none() {
            self.go(Route::Library);
        } else if self.play.loading {
            self.stop_playback();
        } else if !self.play.loaded {
            self.start_track();
        } else if self.play.playing {
            self.pause();
        } else {
            self.audio.play();
        }
    }

    fn pause(&mut self) {
        self.audio.pause();
    }

    pub fn previous(&mut self) {
        let live = self.current().is_some_and(|track| self.is_live(track));
        if !self.options().skip_back && self.play.seconds > 4.0 && !live {
            return self.seek(0.0);
        }
        self.change(json!({"op": "advance", "previous": true, "ended": false}));
    }

    pub fn seek(&mut self, seconds: f64) {
        let live = self.current().is_some_and(|track| self.is_live(track));
        if !self.play.loaded || self.play.duration <= 0.0 || live {
            return;
        }
        let seconds = seconds.clamp(0.0, self.play.duration);
        self.audio.seek(Duration::from_secs_f64(seconds));
        self.play.seconds = seconds;
        self.play.sought = Some(Instant::now());
    }

    pub fn volume(&self) -> f32 {
        if self.play.muted {
            0.0
        } else {
            self.play.volume.unwrap_or(1.0)
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.play.muted = volume <= 0.0;
        if !self.play.muted {
            self.play.volume = Some(volume);
        }
        self.audio.volume(self.volume());
    }

    pub fn mute(&mut self) {
        self.play.muted = !self.play.muted;
        self.audio.volume(self.volume());
    }

    fn save_position(&mut self) {
        let Some(track) = self.current() else { return };
        if !self.play.loaded || self.is_live(track) || self.options().no_resume {
            return;
        }
        let body = json!({
            "op": "progress",
            "id": track.id,
            "position": self.play.seconds as u64,
        });
        self.play.saved = self.play.seconds;
        self.change(body);
    }

    pub fn follow_playback(&mut self) -> bool {
        if !self.play.loading && !self.play.loaded {
            return false;
        }
        let Some(status) = self.audio.status(self.play.ticket) else {
            return false;
        };
        if status.failed {
            self.stop_playback();
            self.toast(tr("player.failed"));
            return true;
        }
        if !status.loaded {
            return false;
        }
        let mut redraw = !self.play.loaded;
        self.play.loaded = true;
        self.play.loading = false;
        if let Some(length) = status.duration {
            self.play.duration = length.as_secs_f64();
        }
        if status.ended {
            self.finished();
            return true;
        }
        let settling = self
            .play
            .sought
            .is_some_and(|at| at.elapsed() < Duration::from_millis(400));
        if !settling {
            self.play.seconds = status.position.as_secs_f64();
        }
        if status.playing != self.play.playing {
            self.play.playing = status.playing;
            redraw = true;
            if !status.playing {
                self.save_position();
            }
        }
        if status.playing && self.play.recorded != self.play.ticket {
            self.play.recorded = self.play.ticket;
            self.station_event("started", 0.0);
            if !self.options().single && !matches!(self.sleep, Sleep::End) {
                self.prefetch_station();
            }
            if let Some(track) = self.current() {
                let body = json!({"op": "played", "id": track.id});
                self.change(body);
            }
        }
        if self.play.playing && (self.play.seconds - self.play.saved).abs() > 10.0 {
            self.play.saved = self.play.seconds;
            self.save_position();
        }
        redraw || matches!(self.sheet, Some(Sheet::Lyrics { .. }))
    }

    fn finished(&mut self) {
        self.station_event("finished", self.play.seconds.max(self.play.duration));
        self.play.playing = false;
        self.play.loaded = false;
        let due = match &self.sleep {
            Sleep::End => true,
            Sleep::Until(at, _) => Instant::now() >= *at,
            Sleep::Off => false,
        };
        if due {
            self.sleep = Sleep::Off;
        }
        self.play.seconds = 0.0;
        if self.options().single || due {
            if let Some(track) = self.current() {
                let body = json!({"op": "progress", "id": track.id, "position": 0});
                self.change(body);
            }
        } else {
            self.advance(true);
        }
    }

    pub fn set_sleep(&mut self, minutes: u64) {
        let length = Duration::from_secs(minutes * 60);
        let time = (chrono::Local::now() + length).format("%H:%M").to_string();
        self.sleep = Sleep::Until(Instant::now() + length, time);
    }

    pub fn check_sleep(&mut self) -> bool {
        match &self.sleep {
            Sleep::Until(at, _) if Instant::now() >= *at => {}
            _ => return false,
        }
        self.sleep = Sleep::Off;
        if self.play.loading {
            self.stop_playback();
        } else if self.play.playing {
            self.pause();
        }
        self.toast(tr("timer.done"));
        true
    }

    pub fn sleep_text(&self) -> String {
        match &self.sleep {
            Sleep::Off => tr("timer.off"),
            Sleep::End => tr("timer.end"),
            Sleep::Until(_, time) => fill("timer.at", &[("time", time)]),
        }
    }

    pub fn like_current(&mut self) {
        if let Some(track) = self.current().cloned() {
            self.change(json!({"op": "favorite", "track": track}));
        }
    }

    pub fn draw_player(&self) {
        let global = ui::Player::get(&self.window);
        let queue = &self.library().queue;
        let track = self.current();
        global.set_available(track.is_some());
        global.set_title(
            track
                .map_or_else(|| tr("player.idle"), |t| t.title.clone())
                .into(),
        );
        global.set_artist(
            match track {
                _ if self.play.loading => tr("common.loading"),
                Some(track) => self.artist_label(track),
                None => tr("player.choose"),
            }
            .into(),
        );
        global.set_cover(track.map(|t| self.cover_key(t)).unwrap_or_default().into());
        global.set_tint(track.map_or(0, |t| crate::screens::tint(&t.title)));
        global.set_linked(track.is_some_and(|t| !self.credits(t).is_empty()));
        global.set_liked(track.is_some_and(|t| self.liked(&t.id)));
        global.set_playing(self.play.playing);
        global.set_loading(self.play.loading);
        global.set_live(track.is_some_and(|t| self.is_live(t)));
        global.set_shuffled(queue.original.is_some());
        global.set_station(self.stations.active.is_some());
        global.set_repeat(match queue.repeat {
            Repeat::Off => 0,
            Repeat::All => 1,
            Repeat::One => 2,
        });
        global.set_volume(self.volume());
        global.set_sleeping(!matches!(self.sleep, Sleep::Off));
        self.draw_progress();
    }

    pub fn draw_progress(&self) {
        let global = ui::Player::get(&self.window);
        let live = global.get_live();
        let (seconds, duration) = (self.play.seconds, self.play.duration);
        global.set_seekable(self.play.loaded && duration > 0.0 && !live);
        global.set_progress(if duration > 0.0 {
            (seconds / duration).min(1.0) as f32
        } else {
            0.0
        });
        global.set_elapsed(clock(seconds).into());
        global.set_total(
            if live {
                tr("player.live")
            } else {
                clock(duration)
            }
            .into(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn formats_durations_like_the_web_client() {
        assert_eq!(clock(-1.0), "0:00");
        assert_eq!(clock(65.9), "1:05");
        assert_eq!(clock(3725.0), "62:05");
    }
}
