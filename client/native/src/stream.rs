use futures_util::StreamExt;
use std::{
    collections::VecDeque,
    io::{Error, ErrorKind, Read, Result, Seek, SeekFrom},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, MutexGuard,
    },
    time::Duration,
};

const WINDOW: u64 = 8 * 1024 * 1024;
const NEAR: u64 = 256 * 1024;
const STALL: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Buffer {
    bytes: VecDeque<u8>,
    start: u64,
    read: u64,
    epoch: u64,
    size: Option<u64>,
    ranged: bool,
    mime: String,
    ready: bool,
    done: bool,
    failed: bool,
}

impl Buffer {
    fn end(&self) -> u64 {
        self.start + self.bytes.len() as u64
    }
}

#[derive(Default)]
struct Shared {
    buffer: Mutex<Buffer>,
    changed: Condvar,
    cancelled: AtomicBool,
}

impl Shared {
    fn wait(&self, ready: impl Fn(&Buffer) -> bool) -> Result<MutexGuard<'_, Buffer>> {
        let mut buffer = self.buffer.lock().unwrap();
        loop {
            if self.cancelled.load(Ordering::Relaxed) {
                return Err(Error::other("Playback was cancelled"));
            }
            if ready(&buffer) {
                return Ok(buffer);
            }
            if buffer.failed {
                return Err(Error::other("Stream interrupted"));
            }
            let (next, waited) = self.changed.wait_timeout(buffer, STALL).unwrap();
            buffer = next;
            if waited.timed_out() && !ready(&buffer) {
                buffer.failed = true;
                return Err(ErrorKind::TimedOut.into());
            }
        }
    }

    fn stale(&self, epoch: u64) -> bool {
        self.cancelled.load(Ordering::Relaxed) || self.buffer.lock().unwrap().epoch != epoch
    }
}

#[derive(Clone)]
pub struct Control(Arc<Shared>);

impl Control {
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::Relaxed);
        self.0.changed.notify_all();
    }

    pub fn failed(&self) -> bool {
        self.0.buffer.lock().unwrap().failed
    }
}

#[derive(Clone)]
pub struct Remote {
    pub client: reqwest::Client,
    pub runtime: tokio::runtime::Handle,
    pub url: String,
}

pub struct Stream {
    remote: Remote,
    shared: Arc<Shared>,
    position: u64,
}

impl Stream {
    pub fn new(remote: Remote) -> (Self, Control) {
        let shared = Arc::new(Shared::default());
        let stream = Self {
            remote,
            shared: shared.clone(),
            position: 0,
        };
        stream.fetch(0, 0);
        (stream, Control(shared))
    }

    pub fn describe(&self) -> Result<(Option<u64>, String)> {
        let buffer = self.shared.wait(|buffer| buffer.ready)?;
        Ok((buffer.size.filter(|_| buffer.ranged), buffer.mime.clone()))
    }

    fn fetch(&self, epoch: u64, mut offset: u64) {
        let (remote, shared) = (self.remote.clone(), self.shared.clone());
        self.remote.runtime.spawn(async move {
            for attempt in 0..4 {
                tokio::time::sleep(Duration::from_millis(400 * attempt)).await;
                if download(&remote, &shared, epoch, offset).await.is_ok() || shared.stale(epoch) {
                    return;
                }
                let buffer = shared.buffer.lock().unwrap();
                if !buffer.ranged {
                    break;
                }
                offset = buffer.end();
            }
            let mut buffer = shared.buffer.lock().unwrap();
            if buffer.epoch == epoch {
                buffer.failed = true;
                shared.changed.notify_all();
            }
        });
    }
}

async fn download(
    remote: &Remote,
    shared: &Shared,
    epoch: u64,
    offset: u64,
) -> std::result::Result<(), ()> {
    let response = remote
        .client
        .get(&remote.url)
        .header("range", format!("bytes={offset}-"))
        .send()
        .await
        .map_err(|_| ())?;
    let partial = response.status().as_u16() == 206;
    if !response.status().is_success() || (offset > 0 && !partial) {
        return Err(());
    }
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    };
    let size = if partial {
        header("content-range")
            .rsplit_once('/')
            .and_then(|(_, size)| size.parse().ok())
    } else {
        header("content-length").parse().ok()
    };
    {
        let mut buffer = shared.buffer.lock().unwrap();
        if buffer.epoch != epoch {
            return Ok(());
        }
        buffer.size = size;
        buffer.ranged = partial;
        buffer.mime = header("content-type");
        buffer.ready = true;
        shared.changed.notify_all();
    }
    let mut body = response.bytes_stream();
    while let Some(chunk) = body.next().await {
        let chunk = chunk.map_err(|_| ())?;
        loop {
            if shared.stale(epoch) {
                return Ok(());
            }
            let ahead = {
                let buffer = shared.buffer.lock().unwrap();
                buffer.end().saturating_sub(buffer.read)
            };
            if ahead < WINDOW {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let mut buffer = shared.buffer.lock().unwrap();
        if buffer.epoch != epoch {
            return Ok(());
        }
        buffer.bytes.extend(chunk);
        let behind = buffer.read.saturating_sub(buffer.start);
        if behind > WINDOW {
            let excess = behind - WINDOW;
            buffer.bytes.drain(..excess as usize);
            buffer.start += excess;
        }
        shared.changed.notify_all();
    }
    let mut buffer = shared.buffer.lock().unwrap();
    if buffer.epoch == epoch {
        if buffer.size.is_some_and(|size| buffer.end() < size) {
            return Err(());
        }
        buffer.done = true;
        shared.changed.notify_all();
    }
    Ok(())
}

impl Read for Stream {
    fn read(&mut self, target: &mut [u8]) -> Result<usize> {
        if target.is_empty() {
            return Ok(0);
        }
        let position = self.position;
        let restart = {
            let mut buffer = self.shared.wait(|buffer| buffer.ready)?;
            if buffer.size.is_some_and(|size| position >= size) {
                return Ok(0);
            }
            let outside = position < buffer.start || position > buffer.end() + NEAR;
            if outside && !buffer.ranged {
                return Err(ErrorKind::Unsupported.into());
            }
            if outside {
                buffer.epoch += 1;
                buffer.bytes.clear();
                buffer.start = position;
                buffer.done = false;
                buffer.failed = false;
            }
            buffer.read = position;
            outside.then_some(buffer.epoch)
        };
        if let Some(epoch) = restart {
            self.fetch(epoch, position);
        }
        let buffer = self
            .shared
            .wait(|buffer| buffer.end() > position || buffer.done)?;
        let offset = (position - buffer.start) as usize;
        let count = target
            .len()
            .min(buffer.bytes.len().saturating_sub(offset))
            .min(64 * 1024);
        for (slot, byte) in target
            .iter_mut()
            .zip(buffer.bytes.range(offset.min(buffer.bytes.len())..))
        {
            *slot = *byte;
        }
        self.position += count as u64;
        drop(buffer);
        self.shared.buffer.lock().unwrap().read = self.position;
        Ok(count)
    }
}

impl Seek for Stream {
    fn seek(&mut self, target: SeekFrom) -> Result<u64> {
        let position = match target {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::Current(delta) => self.position.checked_add_signed(delta),
            SeekFrom::End(delta) => {
                let size = self.describe()?.0.ok_or(ErrorKind::Unsupported)?;
                size.checked_add_signed(delta)
            }
        };
        self.position = position.ok_or(ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::{io::Write, net::TcpListener};

    pub fn serve(data: Vec<u8>, ranges: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for connection in listener.incoming() {
                let (mut connection, data) = (connection.unwrap(), data.clone());
                std::thread::spawn(move || {
                    let mut request = vec![0; 4096];
                    let count = connection.read(&mut request).unwrap_or_default();
                    let request = String::from_utf8_lossy(&request[..count]).to_lowercase();
                    let offset = request
                        .split("bytes=")
                        .nth(1)
                        .and_then(|rest| rest.split('-').next()?.parse::<usize>().ok())
                        .filter(|_| ranges)
                        .unwrap_or_default();
                    let head = if ranges {
                        format!(
                            "206 Partial Content\r\ncontent-range: bytes {offset}-{}/{}",
                            data.len() - 1,
                            data.len()
                        )
                    } else {
                        "200 OK".into()
                    };
                    let _ = write!(
                        connection,
                        "HTTP/1.1 {head}\r\ncontent-type: audio/wav\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        data.len() - offset
                    );
                    let _ = connection.write_all(&data[offset..]);
                });
            }
        });
        url
    }

    pub fn remote(url: String) -> (tokio::runtime::Runtime, Remote) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let remote = Remote {
            client: reqwest::Client::builder().no_proxy().build().unwrap(),
            runtime: runtime.handle().clone(),
            url,
        };
        (runtime, remote)
    }

    #[test]
    fn reads_everything_and_reopens_far_seeks() {
        let data: Vec<u8> = (0..20_000_000u32).map(|i| (i / 251) as u8).collect();
        let (_runtime, remote) = remote(serve(data.clone(), true));
        let (mut stream, control) = Stream::new(remote);
        assert_eq!(
            stream.describe().unwrap(),
            (Some(20_000_000), "audio/wav".into())
        );
        let mut part = [0; 5000];
        for position in [0usize, 19_990_000, 12_000_000, 3] {
            stream.seek(SeekFrom::Start(position as u64)).unwrap();
            stream.read_exact(&mut part).unwrap();
            assert_eq!(part, data[position..position + 5000]);
        }
        stream.seek(SeekFrom::Start(0)).unwrap();
        let mut all = vec![];
        stream.read_to_end(&mut all).unwrap();
        assert!(all == data);
        assert!(!control.failed());
        control.cancel();
        stream.seek(SeekFrom::Start(0)).unwrap();
        assert!(stream.read(&mut part).is_err());
    }

    #[test]
    fn streams_without_ranges_and_reports_failures() {
        let (_runtime, remote) = remote(serve(vec![7; 9000], false));
        let (mut stream, _) = Stream::new(remote.clone());
        assert_eq!(stream.describe().unwrap().0, None);
        let mut all = vec![];
        stream.read_to_end(&mut all).unwrap();
        assert_eq!(all, vec![7; 9000]);

        let (stream, control) = Stream::new(Remote {
            url: "http://127.0.0.1:1/".into(),
            ..remote
        });
        assert!(stream.describe().is_err());
        assert!(control.failed());
    }
}
