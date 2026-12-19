use wavedot_plugin_api::*;

const BASE: &str = "https://api.audius.co/v1";
struct Audius;

pub fn plugin() -> Box<dyn Plugin> {
    Box::new(Audius)
}

#[async_trait]
impl Plugin for Audius {
    fn locales(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("en", include_str!("locales/en.json")),
            ("ru", include_str!("locales/ru.json")),
        ]
    }

    fn manifest(&self) -> Manifest {
        Manifest {
            description: "Independent music, no account required",
            discovery: true,
            search: true,
            section: Some("Trending on Audius"),
            action: Some("More from this artist"),
            accent: Some("#a24feb"),
            ..Manifest::new("audius", "Audius", env!("CARGO_PKG_VERSION"))
        }
    }

    async fn list(&self, ctx: &Context, query: Query<'_>, cursor: Option<&str>) -> Result<Page> {
        let term = match query {
            Query::Search(q) => Some(q),
            Query::Section => None,
            Query::Action(t) => Some(t.artist.as_str()),
            _ => bail!("Unknown list"),
        };
        let offset: usize = cursor.unwrap_or("0").parse()?;
        let path = if term.is_some() { "search" } else { "trending" };
        let mut req = ctx.http.get(format!("{BASE}/tracks/{path}")).query(&[
            ("app_name", "Wavedot"),
            ("limit", "20"),
            ("offset", &offset.to_string()),
        ]);
        if let Some(q) = term {
            req = req.query(&[("query", q)]);
        }
        let result = request(req).await?;
        let mut page = Page::new(
            rows(&result["data"])
                .filter(|v| v["is_streamable"] != false && v["is_stream_gated"] != true)
                .map(|v| {
                    let mut t =
                        Track::new(text(v, "id"), text(v, "title"), text(&v["user"], "name"));
                    t.cover = v["artwork"]["480x480"].as_str().map(String::from);
                    t.duration = v["duration"].as_u64();
                    t
                }),
        );
        if rows(&result["data"]).count() == 20 {
            page.next = Some((offset + 20).to_string());
        }
        Ok(page)
    }

    async fn resolve(&self, _: &Context, key: &str) -> Result<Stream> {
        let mut url = Url::parse(BASE)?;
        url.path_segments_mut()
            .unwrap()
            .extend(["tracks", key, "stream"]);
        url.query_pairs_mut().append_pair("app_name", "Wavedot");
        Stream::remote(url.as_str())
    }
}
