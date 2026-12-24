use super::*;
use reqwest::header::{CONTENT_RANGE, RANGE};

fn download_request(ctx: &Context, key: &str) -> Result<reqwest::RequestBuilder> {
    ensure!(
        !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit()),
        "Invalid track ID"
    );
    Ok(ctx
        .http
        .get(format!("{BASE}/tracks/{key}/download-info"))
        .header("Authorization", format!("OAuth {}", ctx.setting("token")?))
        .query(&[
            ("from", "web-main"),
            ("external-domain", "music.yandex.ru"),
            ("overloading", "false"),
        ]))
}

fn media_host(host: &str) -> bool {
    host.ends_with(".yandex.net") || host.ends_with(".yandex.ru")
}

fn download_url(variants: &Value) -> Result<Url> {
    let variant = rows(variants)
        .filter(|v| v["codec"] == "mp3" && v["preview"] == false)
        .max_by_key(|v| v["bitrateInKbps"].as_u64())
        .context("No complete MP3")?;
    let url = Stream::remote(text(variant, "downloadInfoUrl"))?.url;
    ensure!(
        url.scheme() == "https" && url.host_str().is_some_and(media_host),
        "Invalid download URL"
    );
    Ok(url)
}

fn mp3_stream(info: &Value) -> Result<Stream> {
    let host = text(info, "host");
    let path = text(info, "path");
    let ts = text(info, "ts");
    let salt = text(info, "s");
    ensure!(
        path.starts_with('/') && !ts.is_empty() && !salt.is_empty(),
        "Invalid MP3 metadata"
    );
    let sign = md5::compute(format!("XGRlBW9FXlekgbPrRHuSiA{}{salt}", &path[1..]));
    let mut stream = Stream::remote(&format!("https://{host}/get-mp3/{sign:x}/{ts}{path}"))?;
    ensure!(
        stream.url.host_str() == Some(host) && media_host(host),
        "Invalid MP3 host"
    );
    stream.mime = Some("audio/mpeg");
    Ok(stream)
}

fn duration_matches(header: &[u8], size: u64, expected_ms: u64) -> bool {
    let [0xff, 0xfa | 0xfb, rate, _, ..] = header else {
        return false;
    };
    let kbps = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
    ][(rate >> 4) as usize];
    kbps != 0
        && rate & 0x0c != 0x0c
        && size >= 4
        && expected_ms > 0
        && (size.saturating_mul(8) / kbps).abs_diff(expected_ms) <= 2000
}

async fn verify(ctx: &Context, stream: &Stream, expected_ms: u64) -> Result<()> {
    let mut response = ctx
        .http
        .get(stream.url.clone())
        .header(RANGE, "bytes=0-3")
        .send()
        .await?
        .error_for_status()?;
    let size = match response.status() {
        reqwest::StatusCode::PARTIAL_CONTENT => response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok()?.strip_prefix("bytes 0-3/")?.parse().ok()),
        reqwest::StatusCode::OK => response.content_length(),
        _ => None,
    }
    .context("Unknown MP3 length")?;
    let mut header = Vec::new();
    while header.len() < 4 {
        let chunk = response.chunk().await?.context("Missing MP3 header")?;
        header.extend(chunk.iter().take(4 - header.len()));
    }
    ensure!(
        duration_matches(&header, size, expected_ms),
        "Unexpected MP3 duration"
    );
    Ok(())
}

pub(super) async fn resolve(ctx: &Context, key: &str, info: &Value) -> Result<Stream> {
    let variants = download_request(ctx, key)?;
    let tracks = data(api(ctx, &format!("tracks/{key}"), false)?).await?;
    let track = rows(&tracks)
        .find(|v| id(&v["id"]) == key)
        .context("Unknown track")?;
    ensure!(track["available"] != false, "Track unavailable");
    if matches_track(info, &id(&track["realId"])) {
        return stream(info);
    }
    let duration = track["durationMs"].as_u64().context("Unknown duration")?;
    let url = download_url(&data(variants).await?)?;
    let metadata = request(ctx.http.get(url).query(&[("format", "json")])).await?;
    let stream = mp3_stream(&metadata)?;
    verify(ctx, &stream, duration).await?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_download_keeps_authorization_without_the_android_header() {
        let ctx = Context {
            http: reqwest::Client::new(),
            settings: BTreeMap::from([("token".into(), "test".into())]),
        };
        let request = download_request(&ctx, "123").unwrap().build().unwrap();
        assert_eq!(request.url().path(), "/tracks/123/download-info");
        assert_eq!(request.headers()["authorization"], "OAuth test");
        assert!(!request.headers().contains_key("X-Yandex-Music-Client"));
        assert_eq!(
            request.url().query(),
            Some("from=web-main&external-domain=music.yandex.ru&overloading=false")
        );
        assert!(download_request(&ctx, "../bad").is_err());
    }

    #[test]
    fn only_full_mp3_variants_on_provider_hosts_are_eligible() {
        let variants = json!([
            {"codec":"mp3","bitrateInKbps":320,"preview":true,"downloadInfoUrl":"https://storage.yandex.net/preview"},
            {"codec":"mp3","bitrateInKbps":128,"preview":false,"downloadInfoUrl":"https://storage.yandex.net/low"},
            {"codec":"mp3","bitrateInKbps":192,"preview":false,"downloadInfoUrl":"https://storage.yandex.net/full"}
        ]);
        assert_eq!(download_url(&variants).unwrap().path(), "/full");
        assert!(download_url(&json!([variants[0]])).is_err());
        assert!(download_url(&json!([{"codec":"mp3","preview":false,"downloadInfoUrl":"https://fake.yandex.net.example.org/full"}])).is_err());
    }

    #[test]
    fn mp3_metadata_resolves_to_an_untransformed_stream() {
        let mut v =
            json!({"host":"storage.yandex.net","path":"/albums/test.mp3","ts":"abc","s":"salt"});
        let audio = mp3_stream(&v).unwrap();
        assert_eq!(audio.url.as_str(),"https://storage.yandex.net/get-mp3/8f77b41b5ba6b626236053ca81c35804/abc/albums/test.mp3");
        assert_eq!(audio.mime, Some("audio/mpeg"));
        assert!(audio.transform.is_none());
        v["host"] = json!("invalid.example");
        assert!(mp3_stream(&v).is_err());
    }

    #[test]
    fn mp3_frame_bitrate_and_total_size_must_fit_the_selected_recording() {
        let mp3 = [0xff, 0xfb, 0xb0, 0x64];
        assert!(!duration_matches(&mp3, 759222, 185750));
        assert!(duration_matches(&mp3, 759222, 31590));
        assert!(duration_matches(&[0xff, 0xfb, 0x90, 0x64], 2972525, 185750));
        assert!(!duration_matches(&mp3, 2972525, 185750));
        assert!(!duration_matches(&[0xff, 0xfb, 0, 0], 759222, 31590));
        assert!(!duration_matches(b"fail", 759222, 31590));
    }
}
