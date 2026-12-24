use crate::stream::{Control, Remote, Stream};
use rodio::{
    mixer::Mixer, source::SeekError, ChannelCount, Decoder, DeviceSinkBuilder, Player, SampleRate,
    Source,
};
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    time::Duration,
};

pub enum Media {
    File(PathBuf),
    Remote(Remote),
}

enum Command {
    Open(u64, Media, Duration),
    Ready(u64, Result<Opened, ()>),
    Stop,
    Play,
    Pause,
    Seek(Duration),
    Volume(f32),
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Status {
    pub ticket: u64,
    pub position: Duration,
    pub duration: Option<Duration>,
    pub loaded: bool,
    pub playing: bool,
    pub ended: bool,
    pub failed: bool,
}

pub struct Audio {
    commands: Sender<Command>,
    status: Arc<Mutex<Status>>,
    bass: Arc<AtomicU32>,
}

impl Audio {
    pub fn start() -> Self {
        let (commands, inbox) = mpsc::channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let bass = Arc::new(AtomicU32::default());
        let (shared, level, replies) = (status.clone(), bass.clone(), commands.clone());
        std::thread::spawn(move || {
            let mut output = None;
            loop {
                match inbox.recv_timeout(Duration::from_millis(100)) {
                    Ok(command) => {
                        if output.is_none() && matches!(command, Command::Open(..)) {
                            output = DeviceSinkBuilder::open_default_sink().ok().map(|device| {
                                let mixer = device.mixer().clone();
                                (Engine::new(mixer, replies.clone(), level.clone()), device)
                            });
                        }
                        match (&mut output, command) {
                            (Some((engine, _)), command) => engine.handle(command),
                            (None, Command::Open(ticket, ..)) => {
                                *shared.lock().unwrap() = Status {
                                    ticket,
                                    failed: true,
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
            bass,
        }
    }

    pub fn open(&self, ticket: u64, media: Media, start: Duration) {
        self.send(Command::Open(ticket, media, start));
    }

    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    pub fn play(&self) {
        self.send(Command::Play);
    }

    pub fn pause(&self) {
        self.send(Command::Pause);
    }

    pub fn seek(&self, position: Duration) {
        self.send(Command::Seek(position));
    }

    pub fn volume(&self, volume: f32) {
        self.send(Command::Volume(volume));
    }

    pub fn bass(&self) -> f32 {
        f32::from_bits(self.bass.load(Ordering::Relaxed))
    }

    pub fn status(&self, ticket: u64) -> Option<Status> {
        let status = self.status.lock().unwrap();
        (status.ticket == ticket).then(|| status.clone())
    }

    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }
}

struct Engine {
    mixer: Mixer,
    replies: Sender<Command>,
    bass: Arc<AtomicU32>,
    player: Option<Player>,
    control: Option<Control>,
    volume: f32,
    ticket: u64,
    start: Duration,
    duration: Option<Duration>,
    paused: bool,
    failed: bool,
}

impl Engine {
    fn new(mixer: Mixer, replies: Sender<Command>, bass: Arc<AtomicU32>) -> Self {
        Self {
            mixer,
            replies,
            bass,
            player: None,
            control: None,
            volume: 1.0,
            ticket: 0,
            start: Duration::ZERO,
            duration: None,
            paused: false,
            failed: false,
        }
    }

    fn reset(&mut self) {
        if let Some(control) = self.control.take() {
            control.cancel();
        }
        self.player = None;
        self.duration = None;
        self.paused = false;
        self.failed = false;
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Open(ticket, media, start) => {
                self.reset();
                self.ticket = ticket;
                self.start = start;
                let source = match media {
                    Media::File(path) => Err(path),
                    Media::Remote(remote) => {
                        let (stream, control) = Stream::new(remote);
                        self.control = Some(control);
                        Ok(stream)
                    }
                };
                let replies = self.replies.clone();
                std::thread::spawn(move || {
                    let opened = match source {
                        Ok(stream) => open_stream(stream),
                        Err(path) => open_file(&path),
                    };
                    let _ = replies.send(Command::Ready(ticket, opened));
                });
            }
            Command::Ready(ticket, opened) if ticket == self.ticket => match opened {
                Ok(source) => {
                    self.duration = source.total_duration();
                    let player = Player::connect_new(&self.mixer);
                    player.set_volume(gain(self.volume));
                    if self.paused {
                        player.pause();
                    }
                    let resume = !self.start.is_zero()
                        && self.duration.is_none_or(|length| self.start < length);
                    let source = Analyzed::new(source, self.bass.clone());
                    if resume {
                        let mut source = source;
                        let _ = source.try_seek(self.start);
                        player.append(source);
                    } else {
                        self.start = Duration::ZERO;
                        player.append(source);
                    }
                    self.player = Some(player);
                }
                Err(()) => self.failed = true,
            },
            Command::Ready(..) => {}
            Command::Stop => {
                self.reset();
                self.ticket = 0;
            }
            Command::Play => {
                self.paused = false;
                if let Some(player) = &self.player {
                    player.play();
                }
            }
            Command::Pause => {
                self.paused = true;
                if let Some(player) = &self.player {
                    player.pause();
                }
            }
            Command::Seek(position) => {
                if let Some(player) = &self.player {
                    if player.try_seek(position).is_ok() {
                        self.start = Duration::ZERO;
                    }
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

    fn status(&self) -> Status {
        let empty = self.player.as_ref().is_some_and(Player::empty);
        let broken = empty && self.control.as_ref().is_some_and(Control::failed);
        Status {
            ticket: self.ticket,
            position: self
                .player
                .as_ref()
                .map(|player| self.start + player.get_pos())
                .unwrap_or_default(),
            duration: self.duration,
            loaded: self.player.is_some(),
            playing: !empty && self.player.as_ref().is_some_and(|p| !p.is_paused()),
            ended: empty && !broken,
            failed: self.failed || broken,
        }
    }
}

fn gain(volume: f32) -> f32 {
    volume * volume
}

enum Input {
    File(BufReader<File>),
    Stream(BufReader<Stream>),
}

impl Read for Input {
    fn read(&mut self, target: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::File(file) => file.read(target),
            Self::Stream(stream) => stream.read(target),
        }
    }
}

impl Seek for Input {
    fn seek(&mut self, target: SeekFrom) -> std::io::Result<u64> {
        match self {
            Self::File(file) => file.seek(target),
            Self::Stream(stream) => stream.seek(target),
        }
    }
}

type Opened = Decoder<Input>;

fn open_file(path: &Path) -> Result<Opened, ()> {
    let file = File::open(path).map_err(drop)?;
    let size = file.metadata().map_err(drop)?.len();
    let hint = path.extension().and_then(|name| name.to_str());
    decode(Input::File(BufReader::new(file)), Some(size), hint, None)
}

fn open_stream(stream: Stream) -> Result<Opened, ()> {
    let (size, mime) = stream.describe().map_err(drop)?;
    let mime = mime.split(';').next().unwrap_or_default().to_owned();
    let input = Input::Stream(BufReader::with_capacity(32 * 1024, stream));
    decode(input, size, None, Some(&mime))
}

fn decode(
    input: Input,
    size: Option<u64>,
    hint: Option<&str>,
    mime: Option<&str>,
) -> Result<Opened, ()> {
    let mut builder = Decoder::builder().with_data(input);
    if let Some(size) = size {
        builder = builder.with_byte_len(size).with_seekable(true);
    }
    if let Some(hint) = hint {
        builder = builder.with_hint(hint);
    }
    if let Some(mime) = mime.filter(|mime| mime.starts_with("audio/")) {
        builder = builder.with_mime_type(mime);
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| builder.build()))
        .map_err(drop)?
        .map_err(drop)
}

struct Analyzed<S> {
    source: S,
    level: Arc<AtomicU32>,
    low: [f32; 2],
    power: f32,
    count: u32,
}

impl<S: Source> Analyzed<S> {
    fn new(source: S, level: Arc<AtomicU32>) -> Self {
        Self {
            source,
            level,
            low: [0.0; 2],
            power: 0.0,
            count: 0,
        }
    }
}

impl<S: Source> Iterator for Analyzed<S> {
    type Item = S::Item;

    fn next(&mut self) -> Option<S::Item> {
        let sample = self.source.next()?;
        let rate = self.source.sample_rate().get() as f32 * self.source.channels().get() as f32;
        let mix = 1.0 - (-std::f32::consts::TAU * 210.0 / rate).exp();
        self.low[0] += mix * (sample - self.low[0]);
        self.low[1] += mix * (self.low[0] - self.low[1]);
        self.power += self.low[1] * self.low[1];
        self.count += 1;
        if self.count as f32 >= rate / 20.0 {
            let level = (self.power / self.count as f32).sqrt();
            self.level.store(level.to_bits(), Ordering::Relaxed);
            self.power = 0.0;
            self.count = 0;
        }
        Some(sample)
    }
}

impl<S: Source> Source for Analyzed<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.source.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.source.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }

    fn try_seek(&mut self, position: Duration) -> Result<(), SeekError> {
        self.source.try_seek(position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        stream::tests::{remote, serve},
        tracks::tests::wav,
    };
    use std::{num::NonZero, sync::mpsc::Receiver};

    struct Bench<I> {
        engine: Engine,
        replies: Receiver<Command>,
        output: I,
    }

    impl<I: Iterator<Item = f32>> Bench<I> {
        fn open(&mut self, ticket: u64, media: Media, start: u64) {
            let start = Duration::from_secs(start);
            self.engine.handle(Command::Open(ticket, media, start));
            let ready = self.replies.recv_timeout(Duration::from_secs(20)).unwrap();
            self.engine.handle(ready);
        }

        fn peak(&mut self, samples: usize) -> f32 {
            let output = self.output.by_ref().take(samples);
            output.fold(0f32, |a, b| a.max(b.abs()))
        }
    }

    fn bench() -> Bench<impl Iterator<Item = f32>> {
        let (mixer, output) =
            rodio::mixer::mixer(NonZero::new(1).unwrap(), NonZero::new(8000).unwrap());
        let (sender, replies) = mpsc::channel();
        Bench {
            engine: Engine::new(mixer, sender, Default::default()),
            replies,
            output,
        }
    }

    #[test]
    fn plays_pauses_and_reports_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        std::fs::write(&path, wav(1)).unwrap();
        let mut bench = bench();
        bench.open(3, Media::File(path), 0);
        assert!(bench.peak(4000) > 0.1);
        let status = bench.engine.status();
        assert_eq!(
            (status.ticket, status.playing, status.loaded),
            (3, true, true)
        );
        assert_eq!(status.duration, Some(Duration::from_secs(1)));
        assert!(status.position >= Duration::from_millis(450));

        bench.engine.handle(Command::Pause);
        bench.peak(400);
        let paused = bench.engine.status();
        assert!(!paused.playing && !paused.ended);
        assert_eq!(bench.peak(4000), 0.0);
        assert_eq!(bench.engine.status().position, paused.position);

        bench.engine.handle(Command::Play);
        bench.peak(9000);
        let status = bench.engine.status();
        assert!(status.ended && !status.playing && !status.failed);
    }

    #[test]
    fn resumes_a_stream_and_keeps_an_early_pause() {
        let (_runtime, remote) = remote(serve(wav(5), true));
        let mut bench = bench();
        bench.open(1, Media::Remote(remote.clone()), 3);
        bench.peak(400);
        let position = bench.engine.status().position;
        assert!(position >= Duration::from_secs(3) && position < Duration::from_secs(4));
        bench.engine.handle(Command::Volume(0.0));
        bench.peak(400);
        assert_eq!(bench.peak(400), 0.0);

        bench
            .engine
            .handle(Command::Open(2, Media::Remote(remote), Duration::ZERO));
        bench.engine.handle(Command::Pause);
        let ready = bench.replies.recv_timeout(Duration::from_secs(20)).unwrap();
        bench.engine.handle(ready);
        let status = bench.engine.status();
        assert!(status.loaded && !status.playing);
    }

    #[test]
    fn unreadable_files_fail_and_late_answers_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.mp3");
        std::fs::write(&path, b"not audio").unwrap();
        let mut bench = bench();
        bench.open(1, Media::File(path), 0);
        assert!(bench.engine.status().failed);
        bench.open(2, Media::File(dir.path().join("missing.mp3")), 0);
        let status = bench.engine.status();
        assert!(status.failed && !status.loaded && !status.playing && !status.ended);
        bench.engine.handle(Command::Open(
            3,
            Media::File(dir.path().join("missing.mp3")),
            Duration::ZERO,
        ));
        bench.engine.handle(Command::Stop);
        let late = bench.replies.recv_timeout(Duration::from_secs(20)).unwrap();
        bench.engine.handle(late);
        assert_eq!(bench.engine.status(), Status::default());
    }

    #[test]
    fn low_notes_register_as_bass() {
        let level = Arc::new(AtomicU32::default());
        let measure = |frequency: f32| {
            let tone =
                rodio::source::SineWave::new(frequency).take_duration(Duration::from_millis(500));
            Analyzed::new(tone, level.clone()).for_each(drop);
            f32::from_bits(level.load(Ordering::Relaxed))
        };
        assert!(measure(60.0) > 0.3);
        assert!(measure(5000.0) < 0.02);
    }
}
