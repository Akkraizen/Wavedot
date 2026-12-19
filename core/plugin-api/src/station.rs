use crate::{async_trait, Context, Result, Track};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackEvent {
    Started,
    Skipped,
    Finished,
}

#[async_trait]
pub trait Station: Send {
    async fn next(&mut self, ctx: &Context) -> Result<Vec<Track>>;

    async fn feedback(
        &mut self,
        _ctx: &Context,
        _key: &str,
        _event: PlaybackEvent,
        _seconds: u64,
    ) -> Result<()> {
        Ok(())
    }
}
