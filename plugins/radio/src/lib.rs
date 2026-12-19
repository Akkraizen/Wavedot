use wavedot_plugin_api::*;

const BASE: &str = "https://all.api.radio-browser.info/json";
struct Radio;

pub fn plugin() -> Box<dyn Plugin> {
    Box::new(Radio)
}

#[async_trait]
impl Plugin for Radio {
    fn locales(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("en", include_str!("locales/en.json")),
            ("ru", include_str!("locales/ru.json")),
        ]
    }

    fn manifest(&self) -> Manifest {
        Manifest {
            description: "Live stations from Radio Browser",
            search: true,
            live: true,
            screen: Some("Radio"),
            accent: Some("#00897b"),
            fields: vec![Field::new("country", "Country")
                .choices(&["World", "DE", "FR", "GB", "JP", "RU", "US"])],
            ..Manifest::new("radio", "Internet radio", env!("CARGO_PKG_VERSION"))
        }
    }
    async fn list(&self, ctx: &Context, query: Query<'_>, cursor: Option<&str>) -> Result<Page> {
        let offset: usize = cursor.unwrap_or("0").parse()?;
        let mut req = ctx.http.get(format!("{BASE}/stations/search")).query(&[
            ("order", "clickcount"),
            ("reverse", "true"),
            ("hidebroken", "true"),
            ("limit", "25"),
            ("offset", &offset.to_string()),
        ]);
        if let Query::Search(term) = query {
            req = req.query(&[("name", term)]);
        }
        if let Ok(code) = ctx.setting("country") {
            if code != "World" {
                req = req.query(&[("countrycode", code)]);
            }
        }
        let v = request(req).await?;
        let mut page = Page::new(rows(&v).map(|s| {
            let mut t = Track::new(
                text(s, "stationuuid"),
                text(s, "name").trim(),
                format!("{} · {}", text(s, "country"), text(s, "codec")),
            );
            t.cover = s["favicon"].as_str().map(String::from);
            t
        }));
        if page.tracks.len() == 25 {
            page.next = Some((offset + 25).to_string());
        }
        Ok(page)
    }
    async fn resolve(&self, ctx: &Context, key: &str) -> Result<Stream> {
        ensure!(
            key.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-'),
            "Invalid station"
        );
        let v = request(ctx.http.get(format!("{BASE}/url/{key}"))).await?;
        Stream::remote(text(&v, "url"))
    }
}
