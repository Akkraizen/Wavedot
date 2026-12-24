mod fallback;
mod login;
mod network;
mod wave;
use base64::{engine::general_purpose::STANDARD, Engine};
use ctr::cipher::{KeyIvInit, StreamCipher, StreamCipherSeek};
use hmac::{Hmac, Mac};
use std::time::{SystemTime, UNIX_EPOCH};
use wavedot_plugin_api::*;

const BASE: &str = "https://api.music.yandex.net";
struct Music;
pub fn plugin() -> Box<dyn Plugin> {
    Box::new(Music)
}

fn api(ctx: &Context, path: &str, post: bool) -> Result<reqwest::RequestBuilder> {
    let url = format!("{BASE}/{path}");
    let request = if post {
        ctx.http.post(url)
    } else {
        ctx.http.get(url)
    };
    Ok(request
        .header("X-Yandex-Music-Client", "YandexMusicAndroid/24023621")
        .header("Authorization", format!("OAuth {}", ctx.setting("token")?)))
}

async fn data(req: reqwest::RequestBuilder) -> Result<Value> {
    let mut value = request(req).await?;
    ensure!(value["error"].is_null(), "Request rejected");
    Ok(value.get_mut("result").map(Value::take).unwrap_or(value))
}

fn id(v: &Value) -> String {
    v.as_u64()
        .map(|n| n.to_string())
        .unwrap_or_else(|| v.as_str().unwrap_or_default().into())
}

async fn user(ctx: &Context) -> Result<String> {
    let uid = id(&data(api(ctx, "account/status", false)?).await?["account"]["uid"]);
    ensure!(uid.parse::<u64>().is_ok(), "Invalid account");
    Ok(uid)
}

fn track(v: &Value) -> Track {
    let v = v.get("track").unwrap_or(v);
    let artist = rows(&v["artists"])
        .map(|a| text(a, "name"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut t = Track::new(id(&v["id"]), text(v, "title"), artist);
    t.artists = rows(&v["artists"])
        .map(|a| text(a, "name").trim())
        .filter(|name| !name.is_empty())
        .map(String::from)
        .collect();
    t.duration = v["durationMs"].as_u64().map(|n| n / 1000);
    t.cover = v["coverUri"]
        .as_str()
        .or_else(|| v["albums"][0]["coverUri"].as_str())
        .map(|s| {
            format!(
                "https://{}",
                s.trim_start_matches("https://").replace("%%", "400x400")
            )
        });
    t
}

fn decrypt(key: &[u8], offset: u64, bytes: &mut [u8]) -> Result<()> {
    let mut cipher = ctr::Ctr128BE::<aes::Aes128>::new_from_slices(key, &[0; 16])
        .map_err(|_| anyhow!("Invalid key"))?;
    cipher.seek(offset);
    cipher.apply_keystream(bytes);
    Ok(())
}

#[async_trait]
impl Plugin for Music {
    fn network_route(&self, settings: &BTreeMap<String, String>) -> Result<NetworkRoute> {
        network::route(settings)
    }

    fn artwork_hosts(&self) -> &'static [&'static str] {
        &[
            "music-avatars.music.yandex.net",
            "avatars.yandex.net",
            "avatars.mds.yandex.net",
        ]
    }

    fn locales(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("en", include_str!("locales/en.json")),
            ("ru", include_str!("locales/ru.json")),
        ]
    }

    fn manifest(&self) -> Manifest {
        Manifest {
            description: "Search your catalog and sync liked tracks",
            device_login: login::capability(),
            search: true,
            likes: true,
            station: Some("Моя волна"),
            fields: vec![
                Field::new("token", "OAuth token").secret(),
                Field::new("route", "Connection")
                    .choices(&["system", "ru", "direct", "proxy"])
                    .before_login(),
                Field::new("proxy", "Proxy URL")
                    .when("route", "proxy")
                    .before_login(),
                Field::new("quality", "Quality").choices(&["nq", "lq", "lossless"]),
                Field::new("mood", "Mood")
                    .choices(&["Any", "Happy", "Energetic", "Calm", "Sad"])
                    .tuning(),
                Field::new("diversity", "Selection")
                    .choices(&["All", "Favorites", "Popular", "Discover"])
                    .tuning(),
                Field::new("language", "Language")
                    .choices(&["Any", "Russian", "Non-Russian", "Instrumental"])
                    .tuning(),
            ],
            accent: Some("#e7a500"),
            ..Manifest::new("yandex-music", "Yandex Music", env!("CARGO_PKG_VERSION"))
        }
    }

    async fn start_login(&self, ctx: &Context, device_id: &str) -> Result<DeviceCode> {
        login::start(ctx, device_id).await
    }

    async fn poll_login(&self, ctx: &Context, code: &str) -> Result<LoginResult> {
        login::poll(ctx, code).await
    }

    async fn load(&self, ctx: &Context) -> Result<()> {
        user(ctx).await.map(|_| ())
    }

    async fn list(&self, ctx: &Context, query: Query<'_>, cursor: Option<&str>) -> Result<Page> {
        let n: usize = cursor.unwrap_or("0").parse()?;
        match query {
            Query::Search(q) => {
                let v = data(api(ctx, "search", false)?.query(&[
                    ("text", q),
                    ("type", "track"),
                    ("page", &n.to_string()),
                ]))
                .await?;
                let mut page = Page::new(rows(&v["tracks"]["results"]).map(track));
                if !page.tracks.is_empty() {
                    page.next = Some((n + 1).to_string());
                }
                Ok(page)
            }
            Query::Likes => {
                let uid = user(ctx).await?;
                let v = data(api(
                    ctx,
                    &format!("users/{uid}/likes/tracks?if-modified-since-revision=0"),
                    false,
                )?)
                .await?;
                let ids: Vec<_> = rows(&v["library"]["tracks"])
                    .map(|t| id(&t["id"]))
                    .collect();
                let mut page = Page::default();
                for chunk in ids.chunks(100) {
                    let tracks =
                        data(api(ctx, "tracks", true)?.form(&[("track-ids", chunk.join(","))]))
                            .await?;
                    page.tracks.extend(rows(&tracks).map(track));
                }
                Ok(page)
            }
            _ => bail!("Unknown request"),
        }
    }

    async fn like(&self, ctx: &Context, key: &str, liked: bool) -> Result<()> {
        let uid = user(ctx).await?;
        let action = if liked { "add-multiple" } else { "remove" };
        data(
            api(ctx, &format!("users/{uid}/likes/tracks/{action}"), true)?
                .form(&[("track-ids", key)]),
        )
        .await?;
        Ok(())
    }

    fn station(&self, recent: &[Track]) -> Result<Box<dyn Station>> {
        Ok(Box::new(wave::Wave::new(recent)))
    }

    async fn resolve(&self, ctx: &Context, key: &str) -> Result<Stream> {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_secs()
            .to_string();
        let quality = ctx.setting("quality").unwrap_or("nq");
        let codecs = "flac,flac-mp4,mp3,aac,he-aac,aac-mp4,he-aac-mp4";
        let mut mac = Hmac::<sha2::Sha256>::new_from_slice(b"p93jhgh689SBReK6ghtw62").unwrap();
        mac.update(format!("{ts}{key}{quality}{}encraw", codecs.replace(',', "")).as_bytes());
        let sign = STANDARD.encode(mac.finalize().into_bytes());
        let result = data(api(ctx, "get-file-info", false)?.query(&[
            ("ts", ts.as_str()),
            ("trackId", key),
            ("quality", quality),
            ("codecs", codecs),
            ("transports", "encraw"),
            ("sign", sign.trim_end_matches('=')),
        ]))
        .await?;
        let info = &result["downloadInfo"];
        if !matches_track(info, key) {
            return fallback::resolve(ctx, key, info).await;
        }
        stream(info)
    }
}

fn matches_track(info: &Value, key: &str) -> bool {
    let track = id(&info["trackId"]);
    let real = id(&info["realId"]);
    !key.is_empty() && (track == key || (track.is_empty() && real == key))
}

fn stream(info: &Value) -> Result<Stream> {
    let mut stream = Stream::remote(info["urls"][0].as_str().context("No stream")?)?;
    stream.mime = Some(match text(info, "codec") {
        "flac" => "audio/flac",
        "mp3" => "audio/mpeg",
        _ => "audio/mp4",
    });
    let key = hex::decode(text(info, "key"))?;
    if !key.is_empty() {
        ensure!(key.len() == 16, "Invalid key");
        stream.transform = Some(Box::new(move |offset, bytes| decrypt(&key, offset, bytes)));
    }
    Ok(stream)
}

#[cfg(test)]
mod tests;
