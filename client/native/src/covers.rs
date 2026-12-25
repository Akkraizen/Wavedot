use crate::{tracks, with_core};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::{cell::RefCell, collections::HashMap, path::PathBuf};

const SIZE: u32 = 320;
const LIMIT: usize = 240;
const MAX_BYTES: usize = 20 * 1024 * 1024;

struct Entry {
    image: Option<Image>,
    used: u64,
}

struct Cache {
    entries: HashMap<String, Entry>,
    clock: u64,
    base: String,
    local: reqwest::Client,
    remote: reqwest::Client,
    runtime: tokio::runtime::Handle,
}

thread_local! {
    static CACHE: RefCell<Option<Cache>> = const { RefCell::new(None) };
}

pub fn start(base: &str, local: reqwest::Client, runtime: tokio::runtime::Handle) {
    let remote = reqwest::Client::builder()
        .https_only(true)
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .unwrap_or_default();
    CACHE.set(Some(Cache {
        entries: HashMap::new(),
        clock: 0,
        base: base.to_owned(),
        local,
        remote,
        runtime,
    }));
}

pub fn get(key: &str) -> Image {
    CACHE.with_borrow_mut(|cache| {
        let Some(cache) = cache else {
            return Image::default();
        };
        cache.clock += 1;
        if let Some(entry) = cache.entries.get_mut(key) {
            entry.used = cache.clock;
            return entry.image.clone().unwrap_or_default();
        }
        if cache.entries.len() >= LIMIT {
            let mut ages: Vec<u64> = cache.entries.values().map(|entry| entry.used).collect();
            ages.sort_unstable();
            let oldest = ages[LIMIT / 3];
            cache.entries.retain(|_, entry| entry.used > oldest);
        }
        let used = cache.clock;
        cache
            .entries
            .insert(key.to_owned(), Entry { image: None, used });
        cache.load(key.to_owned());
        Image::default()
    })
}

impl Cache {
    fn load(&self, key: String) {
        if let Some(path) = key.strip_prefix("file:") {
            let path = PathBuf::from(path);
            self.runtime.spawn_blocking(move || {
                finish(key, tracks::picture(&path).and_then(|bytes| decode(&bytes)));
            });
            return;
        }
        let client = if key.starts_with(&self.base) {
            self.local.clone()
        } else {
            self.remote.clone()
        };
        self.runtime.spawn(async move {
            let bytes = fetch(client, &key).await;
            let image = match bytes {
                Some(bytes) => tokio::task::spawn_blocking(move || decode(&bytes))
                    .await
                    .ok()
                    .flatten(),
                None => None,
            };
            finish(key, image);
        });
    }
}

async fn fetch(client: reqwest::Client, url: &str) -> Option<Vec<u8>> {
    let mut response = client.get(url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut bytes = vec![];
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}

fn decode(bytes: &[u8]) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8000);
    limits.max_image_height = Some(8000);
    reader.limits(limits);
    let picture = reader.decode().ok()?;
    let side = SIZE.min(picture.width()).min(picture.height()).max(1);
    let picture = picture
        .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
        .into_rgba8();
    Some(SharedPixelBuffer::clone_from_slice(&picture, side, side))
}

fn finish(key: String, picture: Option<SharedPixelBuffer<Rgba8Pixel>>) {
    let Some(picture) = picture else { return };
    let _ = slint::invoke_from_event_loop(move || {
        CACHE.with_borrow_mut(|cache| {
            if let Some(entry) = cache.as_mut().and_then(|c| c.entries.get_mut(&key)) {
                entry.image = Some(Image::from_rgba8(picture));
            }
        });
        with_core(|core| core.covers += 1);
    });
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn covers_are_cropped_and_bad_data_is_ignored() {
        let mut bytes = std::io::Cursor::new(vec![]);
        image::RgbImage::from_pixel(900, 500, image::Rgb([9, 40, 90]))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let picture = decode(bytes.get_ref()).unwrap();
        assert_eq!((picture.width(), picture.height()), (320, 320));
        assert!(decode(b"<svg/>").is_none());
    }
}
