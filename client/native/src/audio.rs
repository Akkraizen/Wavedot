use rodio::{mixer::Mixer, Decoder, DeviceSinkBuilder, Player};
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    time::Duration,
};

enum Command {
    Open(u64, PathBuf),
    Toggle,
    Seek(Duration),
    Volume(f32),
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Status {
    pub ticket: u64,
    pub position: Duration,
    pub playing: bool,
    pub ended: bool,
    pub error: Option<String>,
}

pub struct Audio {
    commands: Sender<Command>,
    status: Arc<Mutex<Status>>,
    ticket: u64,
}

impl Audio {
    pub fn start() -> Self {
        let (commands, inbox) = mpsc::channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let shared = status.clone();
        std::thread::spawn(move || {
            let mut output = None;
            loop {
                match inbox.recv_timeout(Duration::from_millis(100)) {
                    Ok(command) => {
                        if output.is_none() && matches!(command, Command::Open(..)) {
                            output = DeviceSinkBuilder::open_default_sink().ok().map(|device| {
                                let engine = Engine::new(device.mixer().clone());
                                (engine, device)
                            });
                        }
                        match (&mut output, command) {
                            (Some((engine, _)), command) => engine.handle(command),
                            (None, Command::Open(ticket, _)) => {
                                *shared.lock().unwrap() = Status {
                                    ticket,
                                    error: Some("No audio output device".into()),
                                    ..Status::default()
                                };
                            }
                            _ => {}
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                if let Some((engine, _)) = &output {
                    *shared.lock().unwrap() = engine.status();
                }
            }
        });
        Self {
            commands,
            status,
            ticket: 0,
        }
    }

    pub fn open(&mut self, path: PathBuf) {
        self.ticket += 1;
        self.send(Command::Open(self.ticket, path));
    }

    pub fn toggle(&self) {
        self.send(Command::Toggle);
    }

    pub fn seek(&self, position: Duration) {
        self.send(Command::Seek(position));
    }

    pub fn volume(&self, volume: f32) {
        self.send(Command::Volume(volume));
    }

    pub fn status(&self) -> Option<Status> {
        let status = self.status.lock().unwrap();
        (self.ticket > 0 && status.ticket == self.ticket).then(|| status.clone())
    }

    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }
}

struct Engine {
    mixer: Mixer,
    player: Option<Player>,
    volume: f32,
    ticket: u64,
    path: PathBuf,
    error: Option<String>,
}

impl Engine {
    fn new(mixer: Mixer) -> Self {
        Self {
            mixer,
            player: None,
            volume: 1.0,
            ticket: 0,
            path: PathBuf::new(),
            error: None,
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Open(ticket, path) => {
                self.ticket = ticket;
                self.path = path;
                self.load();
            }
            Command::Toggle => match &self.player {
                Some(player) if player.empty() => self.load(),
                Some(player) if player.is_paused() => player.play(),
                Some(player) => player.pause(),
                None => {}
            },
            Command::Seek(position) => {
                if self.player.as_ref().is_some_and(Player::empty) {
                    self.load();
                }
                if let Some(player) = &self.player {
                    self.error = player
                        .try_seek(position)
                        .err()
                        .map(|_| "This file does not support seeking".into());
                }
            }
            Command::Volume(volume) => {
                self.volume = volume.clamp(0.0, 1.0);
                if let Some(player) = &self.player {
                    player.set_volume(gain(self.volume));
                }
            }
        }
    }

    fn load(&mut self) {
        self.player = None;
        self.error = None;
        match decode(&self.path) {
            Ok(source) => {
                let player = Player::connect_new(&self.mixer);
                player.set_volume(gain(self.volume));
                player.append(source);
                self.player = Some(player);
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn status(&self) -> Status {
        let ended = self.player.as_ref().is_some_and(Player::empty);
        Status {
            ticket: self.ticket,
            position: self
                .player
                .as_ref()
                .map(Player::get_pos)
                .unwrap_or_default(),
            playing: !ended && self.player.as_ref().is_some_and(|p| !p.is_paused()),
            ended,
            error: self.error.clone(),
        }
    }
}

fn gain(volume: f32) -> f32 {
    volume * volume
}

fn decode(path: &Path) -> Result<Decoder<std::io::BufReader<File>>, String> {
    let file = File::open(path).map_err(|_| "Could not open this file".to_string())?;
    Decoder::try_from(file).map_err(|_| "This format is not supported".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracks::tests::wav;
    use std::num::NonZero;

    fn engine() -> (Engine, impl Iterator<Item = f32>) {
        let (mixer, output) =
            rodio::mixer::mixer(NonZero::new(1).unwrap(), NonZero::new(8000).unwrap());
        (Engine::new(mixer), output)
    }

    #[test]
    fn plays_pauses_and_reports_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        std::fs::write(&path, wav(1)).unwrap();
        let (mut engine, mut output) = engine();
        engine.handle(Command::Open(3, path));
        let peak = output.by_ref().take(4000).fold(0f32, |a, b| a.max(b.abs()));
        assert!(peak > 0.1);
        let status = engine.status();
        assert_eq!((status.ticket, status.playing), (3, true));
        assert!(status.position >= Duration::from_millis(450));

        engine.handle(Command::Toggle);
        output.by_ref().take(400).for_each(drop);
        let paused = engine.status();
        assert!(!paused.playing);
        let quiet = output.by_ref().take(4000).fold(0f32, |a, b| a.max(b.abs()));
        assert_eq!(quiet, 0.0);
        assert_eq!(engine.status().position, paused.position);

        engine.handle(Command::Toggle);
        output.by_ref().take(9000).for_each(drop);
        let status = engine.status();
        assert!(status.ended && !status.playing);

        engine.handle(Command::Toggle);
        output.by_ref().take(400).for_each(drop);
        assert!(engine.status().playing);
    }

    #[test]
    fn seeks_and_mutes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        std::fs::write(&path, wav(5)).unwrap();
        let (mut engine, mut output) = engine();
        engine.handle(Command::Open(1, path));
        let running = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let flag = running.clone();
        let device = std::thread::spawn(move || {
            while flag.load(std::sync::atomic::Ordering::Relaxed) {
                output.by_ref().take(8).for_each(drop);
                std::thread::sleep(Duration::from_millis(1));
            }
            output
        });
        engine.handle(Command::Seek(Duration::from_secs(3)));
        running.store(false, std::sync::atomic::Ordering::Relaxed);
        let mut output = device.join().unwrap();
        assert_eq!(engine.status().error, None);
        assert!(engine.status().position >= Duration::from_secs(3));
        engine.handle(Command::Volume(0.0));
        output.by_ref().take(400).for_each(drop);
        assert!(output.by_ref().take(400).all(|sample| sample == 0.0));
    }

    #[test]
    fn unreadable_files_report_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.mp3");
        std::fs::write(&path, b"not audio").unwrap();
        let (mut engine, _output) = engine();
        engine.handle(Command::Open(1, path));
        assert_eq!(
            engine.status().error.as_deref(),
            Some("This format is not supported")
        );
        engine.handle(Command::Open(2, dir.path().join("missing.mp3")));
        let status = engine.status();
        assert_eq!(status.error.as_deref(), Some("Could not open this file"));
        assert!(!status.playing && !status.ended);
    }
}
