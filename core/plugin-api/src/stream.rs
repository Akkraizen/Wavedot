use crate::{ensure, Result, Url};

type Transform = dyn Fn(u64, &mut [u8]) -> Result<()> + Send + Sync;

pub struct Stream {
    pub url: Url,
    pub headers: reqwest::header::HeaderMap,
    pub transform: Option<Box<Transform>>,
    pub mime: Option<&'static str>,
}

impl Stream {
    pub fn remote(url: &str) -> Result<Self> {
        let url = Url::parse(url)?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.host().is_some()
                && url.username().is_empty()
                && url.password().is_none(),
            "Invalid stream URL"
        );
        Ok(Self {
            url,
            headers: Default::default(),
            transform: None,
            mime: None,
        })
    }
}
