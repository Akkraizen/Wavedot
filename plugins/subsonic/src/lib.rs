use wavedot_plugin_api::*;

struct Subsonic;
pub fn plugin() -> Box<dyn Plugin> {
    Box::new(Subsonic)
}

fn endpoint(ctx: &Context, method: &str) -> Result<Url> {
    let mut url = Url::parse(ctx.setting("server")?)?;
    ensure!(
        url.scheme() == "https" && url.username().is_empty() && url.password().is_none(),
        "Expected an HTTPS server URL"
    );
    url.path_segments_mut()
        .map_err(|_| anyhow!("Invalid server"))?
        .pop_if_empty()
        .extend(["rest", &format!("{method}.view")]);
    let salt = rand::random::<[u8; 16]>()
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect::<String>();
    let token = format!(
        "{:x}",
        md5::compute(format!("{}{}", ctx.setting("password")?, salt))
    );
    url.set_query(None);
    url.query_pairs_mut().extend_pairs([
        ("u", ctx.setting("user")?),
        ("s", &salt),
        ("t", &token),
        ("v", "1.16.1"),
        ("c", "Wavedot"),
        ("f", "json"),
    ]);
    Ok(url)
}

async fn get(ctx: &Context, url: Url) -> Result<Value> {
    let v = request(ctx.http.get(url)).await?;
    ensure!(
        v["subsonic-response"]["status"] == "ok",
        "Server rejected the request"
    );
    Ok(v["subsonic-response"].clone())
}

#[async_trait]
impl Plugin for Subsonic {
    fn locales(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("en", include_str!("locales/en.json")),
            ("ru", include_str!("locales/ru.json")),
        ]
    }

    fn manifest(&self) -> Manifest {
        Manifest {
            description: "Connect to your Navidrome or Subsonic server",
            fields: vec![
                Field::new("server", "Server URL"),
                Field::new("user", "Username"),
                Field::new("password", "Password").secret(),
            ],
            search: true,
            likes: true,
            ..Manifest::new("subsonic", "Subsonic", env!("CARGO_PKG_VERSION"))
        }
    }

    async fn load(&self, ctx: &Context) -> Result<()> {
        get(ctx, endpoint(ctx, "ping")?).await?;
        Ok(())
    }

    async fn list(&self, ctx: &Context, q: Query<'_>, cursor: Option<&str>) -> Result<Page> {
        let offset: usize = cursor.unwrap_or("0").parse()?;
        let (url, field) = match q {
            Query::Likes => (endpoint(ctx, "getStarred2")?, "starred2"),
            Query::Search(term) => {
                let mut url = endpoint(ctx, "search3")?;
                url.query_pairs_mut().extend_pairs([
                    ("query", term),
                    ("songCount", "30"),
                    ("songOffset", &offset.to_string()),
                    ("albumCount", "0"),
                    ("artistCount", "0"),
                ]);
                (url, "searchResult3")
            }
            _ => bail!("Unknown request"),
        };
        let result = get(ctx, url).await?;
        let mut page = Page::new(rows(&result[field]["song"]).map(|v| {
            let mut t = Track::new(text(v, "id"), text(v, "title"), text(v, "artist"));
            t.duration = v["duration"].as_u64();
            t
        }));
        if field == "searchResult3" && page.tracks.len() == 30 {
            page.next = Some((offset + 30).to_string());
        }
        Ok(page)
    }

    async fn resolve(&self, ctx: &Context, key: &str) -> Result<Stream> {
        let mut url = endpoint(ctx, "stream")?;
        url.query_pairs_mut().append_pair("id", key);
        Stream::remote(url.as_str())
    }

    async fn like(&self, ctx: &Context, key: &str, liked: bool) -> Result<()> {
        let mut url = endpoint(ctx, if liked { "star" } else { "unstar" })?;
        url.query_pairs_mut().append_pair("id", key);
        get(ctx, url).await?;
        Ok(())
    }
}
