use wavedot_plugin_api::*;

struct Lyrics;
pub fn plugin() -> Box<dyn Plugin> {
    Box::new(Lyrics)
}

#[async_trait]
impl Plugin for Lyrics {
    fn locales(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("en", include_str!("locales/en.json")),
            ("ru", include_str!("locales/ru.json")),
        ]
    }

    fn manifest(&self) -> Manifest {
        Manifest {
            description: "Look up synced or plain lyrics by title and artist",
            lyrics: true,
            ..Manifest::new("lrclib", "LRCLIB", env!("CARGO_PKG_VERSION"))
        }
    }
    async fn lyrics(&self, ctx: &Context, track: &Track) -> Result<Option<String>> {
        let result = request(
            ctx.http
                .get("https://lrclib.net/api/search")
                .query(&[("artist_name", &track.artist), ("track_name", &track.title)]),
        )
        .await?;
        let candidates: Vec<_> = rows(&result)
            .filter(|v| {
                track.duration.is_none_or(|d| {
                    v["duration"]
                        .as_f64()
                        .is_some_and(|s| (s - d as f64).abs() <= 3.0)
                })
            })
            .collect();
        for kind in ["syncedLyrics", "plainLyrics"] {
            if let Some(s) = candidates
                .iter()
                .map(|v| text(v, kind))
                .find(|v| !v.is_empty())
            {
                return Ok(Some(s.to_owned()));
            }
        }
        Ok(None)
    }
}
