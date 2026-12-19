use super::*;
use std::collections::VecDeque;
use std::time::Duration;

struct Recommendation {
    key: String,
    title: String,
    queue_id: String,
    session: String,
    batch: Value,
}

pub(super) struct Wave {
    session: String,
    queue: VecDeque<String>,
    recent: VecDeque<Recommendation>,
}

fn normalized(t: &Track) -> String {
    format!("{} {}", t.artist, t.title)
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn seeds(settings: &BTreeMap<String, String>) -> Vec<&'static str> {
    let mut seeds = vec!["user:onyourwave"];
    for (field, value, seed) in [
        ("mood", "Happy", "settingMoodEnergy:fun"),
        ("mood", "Energetic", "settingMoodEnergy:active"),
        ("mood", "Calm", "settingMoodEnergy:calm"),
        ("mood", "Sad", "settingMoodEnergy:sad"),
        ("diversity", "Favorites", "settingDiversity:favorite"),
        ("diversity", "Popular", "settingDiversity:popular"),
        ("diversity", "Discover", "settingDiversity:discover"),
        ("language", "Russian", "settingLanguage:russian"),
        ("language", "Non-Russian", "settingLanguage:not-russian"),
        ("language", "Instrumental", "settingLanguage:without-words"),
    ] {
        if settings.get(field).is_some_and(|s| s == value) {
            seeds.push(seed);
        }
    }
    seeds
}

fn feedback_event(r: &Recommendation, event: PlaybackEvent, seconds: u64) -> Value {
    let kind = match event {
        PlaybackEvent::Started => "trackStarted",
        PlaybackEvent::Skipped => "skip",
        PlaybackEvent::Finished => "trackFinished",
    };
    let mut body = json!({"type":kind,"trackId":r.queue_id});
    if event != PlaybackEvent::Started {
        body["totalPlayedSeconds"] = json!(seconds);
    }
    body
}

async fn send(ctx: &Context, session: &str, batch: &Value, mut event: Value) -> Result<()> {
    event["timestamp"] = json!(utc_timestamp()?);
    api(ctx, &format!("rotor/session/{session}/feedback"), true)?
        .timeout(Duration::from_secs(3))
        .json(&json!({"event":event,"batchId":batch}))
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

impl Wave {
    pub fn new(recent: &[Track]) -> Self {
        let mut wave = Self {
            session: String::new(),
            queue: VecDeque::new(),
            recent: VecDeque::new(),
        };
        for t in recent.iter().take(100).rev() {
            if t.id.key.parse::<u64>().is_err() {
                continue;
            }
            wave.queue.push_back(t.id.key.clone());
            wave.recent.push_back(Recommendation {
                key: t.id.key.clone(),
                title: normalized(t),
                queue_id: t.id.key.clone(),
                session: String::new(),
                batch: Value::Null,
            });
        }
        wave
    }

    fn request(&self, ctx: &Context) -> Result<reqwest::RequestBuilder> {
        let (path, body) = if self.session.is_empty() {
            (
                "rotor/session/new".into(),
                json!({
                    "seeds": seeds(&ctx.settings), "queue":self.queue, "includeTracksInResponse":true
                }),
            )
        } else {
            (
                format!("rotor/session/{}/tracks", self.session),
                json!({"queue":self.queue}),
            )
        };
        Ok(api(ctx, &path, true)?
            .header("Accept-Language", "ru")
            .json(&body))
    }

    fn accept(&mut self, response: &Value) -> Result<Vec<Track>> {
        ensure!(
            response["terminated"] != true && response["unknownSession"] != true,
            "Session expired"
        );
        if self.session.is_empty() {
            let session = text(response, "radioSessionId");
            ensure!(
                !matches!(session, "" | "." | "..")
                    && session.len() <= 1024
                    && session
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_:.~+=".contains(&c)),
                "Invalid station session"
            );
            self.session = session.into();
        }
        let mut tracks = Vec::new();
        for row in rows(&response["sequence"]) {
            let raw = row.get("track").unwrap_or(row);
            let t = track(raw);
            let key = &t.id.key;
            if key.parse::<u64>().is_err() {
                continue;
            }
            let album = id(&raw["albums"][0]["id"]);
            let queue_id = if album.is_empty() {
                key.clone()
            } else {
                format!("{key}:{album}")
            };
            self.queue.push_back(queue_id.clone());
            if self.queue.len() > 100 {
                self.queue.pop_front();
            }
            let title = normalized(&t);
            if raw["available"] == false
                || t.title.trim().is_empty()
                || self
                    .recent
                    .iter()
                    .any(|r| r.key == *key || (!title.is_empty() && r.title == title))
            {
                continue;
            }
            self.recent.push_back(Recommendation {
                key: key.clone(),
                title,
                queue_id,
                session: self.session.clone(),
                batch: response["batchId"].clone(),
            });
            if self.recent.len() > 200 {
                self.recent.pop_front();
            }
            tracks.push(t);
        }
        Ok(tracks)
    }
}

#[async_trait]
impl Station for Wave {
    async fn next(&mut self, ctx: &Context) -> Result<Vec<Track>> {
        for _ in 0..3 {
            let new = self.session.is_empty();
            let response = match data(self.request(ctx)?).await {
                Ok(v) => v,
                Err(_) if !new => {
                    self.session.clear();
                    continue;
                }
                Err(error) => return Err(error),
            };
            let tracks = match self.accept(&response) {
                Ok(tracks) => tracks,
                Err(_) if !new => {
                    self.session.clear();
                    continue;
                }
                Err(error) => return Err(error),
            };
            if new {
                let _ = send(
                    ctx,
                    &self.session,
                    &response["batchId"],
                    json!({"type":"radioStarted"}),
                )
                .await;
            }
            if !tracks.is_empty() {
                return Ok(tracks);
            }
        }
        Ok(vec![])
    }

    async fn feedback(
        &mut self,
        ctx: &Context,
        key: &str,
        event: PlaybackEvent,
        seconds: u64,
    ) -> Result<()> {
        if let Some(r) = self
            .recent
            .iter()
            .rev()
            .find(|r| r.key == key && !r.session.is_empty())
        {
            send(ctx, &r.session, &r.batch, feedback_event(r, event, seconds)).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seeds_and_continuation_use_the_station_queue() {
        let mut ctx = Context {
            http: reqwest::Client::new(),
            settings: BTreeMap::from([("token".into(), "test".into())]),
        };
        assert_eq!(seeds(&ctx.settings), vec!["user:onyourwave"]);
        ctx.settings.insert("mood".into(), "Calm".into());
        ctx.settings.insert("diversity".into(), "Discover".into());
        ctx.settings
            .insert("language".into(), "Instrumental".into());
        let mut wave = Wave::new(&[Track::new("10", "Old", "")]);
        let request = wave.request(&ctx).unwrap().build().unwrap();
        assert_eq!(request.url().path(), "/rotor/session/new");
        let body: Value = serde_value(&request);
        assert_eq!(
            body["seeds"],
            json!([
                "user:onyourwave",
                "settingMoodEnergy:calm",
                "settingDiversity:discover",
                "settingLanguage:without-words"
            ])
        );
        assert_eq!(body["queue"], json!(["10"]));
        let tracks=wave.accept(&json!({"radioSessionId":"station-1","batchId":"b","sequence":[
            {"track":{"id":10,"title":"Recently played"}},
            {"track":{"id":11,"title":"Unavailable","available":false}},
            {"track":{"id":12,"title":"Hello","artists":[{"name":"Sam"}],"albums":[{"id":34}]}},
            {"track":{"id":"13","title":"HELLO!","artists":[{"name":"Sam"}]}},
            {"track":{"id":"12","title":"Duplicate"}}
        ]})).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id.key, "12");
        let request = wave.request(&ctx).unwrap().build().unwrap();
        assert_eq!(request.url().path(), "/rotor/session/station-1/tracks");
        assert!(serde_value(&request)["queue"]
            .as_array()
            .unwrap()
            .contains(&json!("12:34")));
        assert!(wave.accept(&json!({"unknownSession":true})).is_err());
        let r = wave.recent.back().unwrap();
        assert_eq!(r.batch, "b");
        assert_eq!(
            feedback_event(r, PlaybackEvent::Started, 0),
            json!({"type":"trackStarted","trackId":"12:34"})
        );
        assert_eq!(
            feedback_event(r, PlaybackEvent::Skipped, 6),
            json!({"type":"skip","trackId":"12:34","totalPlayedSeconds":6})
        );
        assert_eq!(
            feedback_event(r, PlaybackEvent::Finished, 99)["type"],
            "trackFinished"
        );
    }

    fn serde_value(req: &reqwest::Request) -> Value {
        std::str::from_utf8(req.body().unwrap().as_bytes().unwrap())
            .unwrap()
            .parse()
            .unwrap()
    }
}
