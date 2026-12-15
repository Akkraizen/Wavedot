mod manifest;
mod stream;

pub use anyhow::{anyhow, bail, ensure, Context as ErrorContext, Result};
pub use async_trait::async_trait;
pub use manifest::{Field, Manifest, API_VERSION};
pub use reqwest::{self, Url};
pub use serde_json::{json, Value};
pub use std::collections::BTreeMap;
pub use stream::Stream;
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

pub enum Query<'a> {
    Search(&'a str),
    Section,
    Likes,
    Action(&'a Track),
}

#[async_trait]
pub trait Plugin: Send + Sync {
    fn manifest(&self) -> Manifest;

    async fn load(&self, _ctx: &Context) -> Result<()> {
        Ok(())
    }

    async fn list(&self, _ctx: &Context, _query: Query<'_>, _cursor: Option<&str>) -> Result<Page> {
        bail!("Listing unavailable")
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
