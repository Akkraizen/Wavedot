mod login;
mod manifest;
mod station;
mod stream;

pub use anyhow::{anyhow, bail, ensure, Context as ErrorContext, Result};
pub use async_trait::async_trait;
pub use login::{DeviceCode, DeviceLogin, LoginResult};
pub use manifest::{Block, Field, Manifest, Palette, Panel, Slot, Theme, Tint, API_VERSION};
pub use reqwest::{self, Url};
pub use serde_json::{json, Value};
pub use station::{PlaybackEvent, Station};
pub use std::collections::BTreeMap;
pub use stream::Stream;
#[cfg(feature = "time")]
pub fn utc_timestamp() -> Result<String> {
    let format = time::macros::format_description!(
        "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z"
    );
    Ok(time::OffsetDateTime::now_utc().format(format)?)
}
pub use wavedot_model::{MediaId, Track};
#[cfg(feature = "crypto")]
pub use {aes, base64, ctr, hex, hmac, sha2};
#[cfg(feature = "salted-md5")]
pub use {md5, rand};

#[derive(Clone)]
pub struct Context {
    pub http: reqwest::Client,
    pub settings: BTreeMap<String, String>,
}

impl Context {
    pub fn setting(&self, key: &str) -> Result<&str> {
        self.settings
            .get(key)
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| anyhow!("Setting required: {key}"))
    }
}

#[derive(Default)]
pub struct Page {
    pub tracks: Vec<Track>,
    pub next: Option<String>,
}

impl Page {
    pub fn new(tracks: impl IntoIterator<Item = Track>) -> Self {
        Self {
            tracks: tracks.into_iter().collect(),
            next: None,
        }
    }
}

#[derive(Clone, Copy)]
pub enum MixScope {
    Library,
    Discovery,
}

pub struct MixInput<'a> {
    pub candidates: &'a [Track],
    pub library_count: usize,
    pub favorites: &'a [Track],
    pub recent: &'a [Track],
    pub round: u64,
    pub seed: u64,
}

pub enum Query<'a> {
    Search(&'a str),
    Section,
    Likes,
    Action(&'a Track),
}

pub enum NetworkRoute {
    System,
    Direct,
    Proxy(reqwest::Proxy),
}

#[async_trait]
pub trait Plugin: Send + Sync {
    fn manifest(&self) -> Manifest;

    fn network_route(&self, _settings: &BTreeMap<String, String>) -> Result<NetworkRoute> {
        Ok(NetworkRoute::System)
    }

    fn artwork_hosts(&self) -> &'static [&'static str] {
        &[]
    }

    fn locales(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    async fn load(&self, _ctx: &Context) -> Result<()> {
        Ok(())
    }

    async fn start_login(&self, _ctx: &Context, _device_id: &str) -> Result<DeviceCode> {
        bail!("Device login unavailable")
    }

    async fn poll_login(&self, _ctx: &Context, _code: &str) -> Result<LoginResult> {
        bail!("Device login unavailable")
    }

    async fn list(&self, _ctx: &Context, _query: Query<'_>, _cursor: Option<&str>) -> Result<Page> {
        bail!("Listing unavailable")
    }

    async fn panel(&self, _ctx: &Context, _id: &str, _cursor: Option<&str>) -> Result<Page> {
        bail!("Panel unavailable")
    }

    fn mix_scope(&self, _ctx: &Context) -> Option<MixScope> {
        None
    }

    async fn recommend(&self, _ctx: &Context, _input: MixInput<'_>) -> Result<Vec<MediaId>> {
        bail!("Recommendations unavailable")
    }

    fn station(&self, _recent: &[Track]) -> Result<Box<dyn Station>> {
        bail!("Station unavailable")
    }

    async fn resolve(&self, _ctx: &Context, _key: &str) -> Result<Stream> {
        bail!("Playback unavailable")
    }

    async fn lyrics(&self, _ctx: &Context, _track: &Track) -> Result<Option<String>> {
        Ok(None)
    }

    async fn like(&self, _ctx: &Context, _key: &str, _liked: bool) -> Result<()> {
        bail!("Mirroring unavailable")
    }
}

pub fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

pub fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

pub async fn request(builder: reqwest::RequestBuilder) -> Result<Value> {
    Ok(builder.send().await?.error_for_status()?.json().await?)
}
