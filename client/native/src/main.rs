#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod audio;
mod tracks;

use audio::Audio;
use slint::{
    ComponentHandle, Image, Model, ModelRc, SharedPixelBuffer, Timer, TimerMode, VecModel,
};
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::mpsc::{self, Receiver},
    time::Duration,
};
use tracks::LocalTrack;
use wavedot_model::Queue;

slint::include_modules!();

struct Session {
    window: slint::Weak<App>,
    folder: PathBuf,
    audio: Audio,
    queue: Queue,
    scanned: Receiver<Vec<LocalTrack>>,
}

impl Session {
    fn receive(&mut self, window: &App) {
        let Ok(tracks) = self.scanned.try_recv() else {
            return;
        };
        window.set_status(if tracks.is_empty() {
            "No audio files in this folder".into()
        } else {
            Default::default()
        });
        let rows: Vec<Row> = tracks.iter().map(row).collect();
        window.set_rows(ModelRc::new(VecModel::from(rows)));
        self.queue.tracks = tracks.into_iter().map(|t| t.track).collect();
    }

    fn play(&mut self) {
        let (Some(track), Some(window)) = (self.queue.current(), self.window.upgrade()) else {
            return;
        };
        self.audio.open(self.folder.join(&track.id.key));
        window.set_current(self.queue.index as i32);
        window.set_track(
            window
                .get_rows()
                .row_data(self.queue.index)
                .unwrap_or_default(),
        );
        window.set_status(Default::default());
        window.set_progress(0.0);
        window.set_elapsed(clock(0).into());
    }

    fn select(&mut self, index: usize) {
        if index == self.queue.index && self.audio.status().is_some_and(|s| s.error.is_none()) {
            self.audio.toggle();
        } else if self.queue.select(index) {
            self.play();
        }
    }

    fn skip(&mut self, previous: bool) {
        if self.queue.advance(previous, false) {
            self.play();
        }
    }

    fn seek(&self, progress: f32) {
        if let Some(length) = self.queue.current().and_then(|t| t.duration) {
            self.audio.seek(Duration::from_secs_f32(
                length as f32 * progress.clamp(0.0, 1.0),
            ));
        }
    }

    fn tick(&mut self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        self.receive(&window);
        let Some(status) = self.audio.status() else {
            return;
        };
        if status.ended && window.get_playing() && self.queue.advance(false, true) {
            return self.play();
        }
        let length = self.queue.current().and_then(|t| t.duration);
        window.set_playing(status.playing);
        window.set_elapsed(clock(status.position.as_secs()).into());
        window.set_progress(length.map_or(0.0, |length| {
            (status.position.as_secs_f32() / length as f32).min(1.0)
        }));
        window.set_status(status.error.unwrap_or_default().into());
    }
}

fn row(local: &LocalTrack) -> Row {
    let subtitle = [local.track.artist.as_str(), local.album.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    Row {
        title: local.track.title.as_str().into(),
        subtitle: subtitle.into(),
        duration: local.track.duration.map(clock).unwrap_or_default().into(),
        cover: local
            .cover
            .as_ref()
            .map(|cover| {
                Image::from_rgba8(SharedPixelBuffer::clone_from_slice(
                    cover,
                    cover.width(),
                    cover.height(),
                ))
            })
            .unwrap_or_default(),
    }
}

fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

fn folder() -> anyhow::Result<PathBuf> {
    if let Some(folder) = std::env::args_os().nth(1) {
        return Ok(folder.into());
    }
    Ok(dirs::data_local_dir()
        .ok_or_else(|| anyhow::anyhow!("No local data directory"))?
        .join("space.wavedot.riir")
        .join("music"))
}

fn main() -> anyhow::Result<()> {
    let folder = folder()?;
    let window = App::new()?;
    window.set_folder(folder.display().to_string().into());
    window.set_status("Reading your music…".into());
    let (sender, scanned) = mpsc::channel();
    let target = folder.clone();
    std::thread::spawn(move || sender.send(tracks::scan(&target)));
    let session = Rc::new(RefCell::new(Session {
        window: window.as_weak(),
        folder,
        audio: Audio::start(),
        queue: Queue::default(),
        scanned,
    }));

    let shared = session.clone();
    window.on_select(move |index| shared.borrow_mut().select(index as usize));
    let shared = session.clone();
    window.on_toggle(move || shared.borrow().audio.toggle());
    let shared = session.clone();
    window.on_next(move || shared.borrow_mut().skip(false));
    let shared = session.clone();
    window.on_previous(move || shared.borrow_mut().skip(true));
    let shared = session.clone();
    window.on_seek(move |progress| shared.borrow().seek(progress));
    let shared = session.clone();
    window.on_set_volume(move |volume| shared.borrow().audio.volume(volume));

    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(100), move || {
        session.borrow_mut().tick();
    });
    window.run()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn formats_durations() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(65), "1:05");
        assert_eq!(clock(3725), "1:02:05");
    }
}
