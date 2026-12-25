use super::*;
use anyhow::{anyhow, ensure};
use wasmi::{Config, EnforcedLimits, Engine, Linker, Module, Store, StoreLimitsBuilder};
use wavedot_plugin_api::{async_trait, Context, Manifest, Page, Query as Browse, Stream, Url};

const MAX_IO: usize = 512 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Info {
    api: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    hosts: Vec<String>,
    #[serde(default)]
    search: bool,
    #[serde(default)]
    live: bool,
    #[serde(default)]
    panels: Vec<wavedot_plugin_api::Panel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    theme: Option<wavedot_plugin_api::Theme>,
}

impl Info {
    fn validate(&self) -> Result<()> {
        ensure!(self.api == 1, "Unsupported module version");
        ensure!(
            self.id.starts_with("wasm-") && self.id.len() > 5 && registry::valid_id(&self.id),
            "Invalid ID"
        );
        for (text, max) in [
            (&self.name, 64),
            (&self.version, 32),
            (&self.description, 256),
        ] {
            ensure!(
                !text.trim().is_empty()
                    && text.len() <= max
                    && !text.chars().any(|c| c.is_control()
                        || matches!(c,'\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')),
                "Invalid text"
            );
        }
        let ui_only = self.hosts.is_empty();
        ensure!(
            self.hosts.len() <= 8
                && (!ui_only
                    || (!self.search
                        && !self.live
                        && (!self.panels.is_empty() || self.theme.is_some()))),
            "Invalid host list"
        );
        ensure!(
            self.theme.as_ref().is_none_or(|theme| theme.valid()),
            "Invalid theme"
        );
        let mut ids = std::collections::HashSet::new();
        ensure!(
            self.panels.len() <= 16
                && self.panels.iter().all(|p| registry::valid_id(&p.id)
                    && ids.insert(&p.id)
                    && p.blocks
                        .iter()
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                        == p.blocks.len()
                    && (!ui_only
                        || (!p.blocks.is_empty()
                            && !p.blocks.contains(&wavedot_plugin_api::Block::Catalog)))
                    && !p.label.trim().is_empty()
                    && p.label.len() <= 100
                    && p.description.len() <= 512
                    && !p
                        .label
                        .chars()
                        .chain(p.description.chars())
                        .any(char::is_control)),
            "Invalid panel"
        );
        for host in &self.hosts {
            ensure!(
                host.len() <= 253
                    && host.contains('.')
                    && host.split('.').all(|label| (1..=63).contains(&label.len())
                        && label
                            .bytes()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')),
                "Invalid host"
            );
            self.url(&format!("https://{host}/"))?;
        }
        Ok(())
    }

    fn url(&self, raw: &str) -> Result<Url> {
        ensure!(raw.len() <= 4096, "URL too long");
        let u = Url::parse(raw)?;
        ensure!(
            u.scheme() == "https"
                && u.port().is_none()
                && u.username().is_empty()
                && u.password().is_none()
                && u.fragment().is_none()
                && self
                    .hosts
                    .iter()
                    .any(|host| Some(host.as_str()) == u.domain()),
            "Host not allowed"
        );
        Ok(u)
    }
}

#[derive(Deserialize)]
struct Item {
    key: String,
    title: String,
    #[serde(default)]
    artist: String,
    duration: Option<u64>,
}

pub(super) struct Guest {
    module: Module,
    pub info: Arc<Info>,
}

fn invoke(module: &Module, operation: i32, input: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        input.len() <= 1024 && data.len() <= MAX_IO,
        "Input too large"
    );
    let engine = module.engine();
    let limits = StoreLimitsBuilder::new()
        .memories(1)
        .memory_size(8 << 20)
        .tables(1)
        .table_elements(4096)
        .build();
    let mut store = Store::new(engine, limits);
    store.limiter(|limits| limits);
    store.set_fuel(5_000_000)?;
    let instance = Linker::new(engine).instantiate_and_start(&mut store, module)?;
    let memory = instance
        .get_memory(&store, "memory")
        .ok_or_else(|| anyhow!("Missing memory"))?;
    let buffer = instance
        .get_typed_func::<(), i32>(&store, "buffer")?
        .call(&mut store, ())? as u32 as usize;
    let call = instance.get_typed_func::<(i32, i32, i32), i64>(&store, "wavedot")?;
    memory.write(&mut store, buffer, input)?;
    memory.write(&mut store, buffer + input.len(), data)?;
    let result = call.call(
        &mut store,
        (operation, input.len() as i32, data.len() as i32),
    )? as u64;
    let offset = (result >> 32) as usize;
    let size = result as u32 as usize;
    ensure!(size > 0 && size <= MAX_IO, "Invalid response size");
    let mut bytes = vec![0; size];
    memory.read(&store, offset, &mut bytes)?;
    Ok(bytes)
}

impl Guest {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= MAX_FILE, "Plugin too large");
        let mut config = Config::default();
        config
            .consume_fuel(true)
            .enforced_limits(EnforcedLimits::strict());
        let module = Module::new(&Engine::new(&config), bytes)?;
        ensure!(module.imports().next().is_none(), "Imports unavailable");
        let info: Info = serde_json::from_slice(&invoke(&module, 0, &[], &[])?)?;
        info.validate()?;
        Ok(Self {
            module,
            info: Arc::new(info),
        })
    }

    async fn run(&self, ctx: &Context, op: i32, input: &str) -> Result<Vec<u8>> {
        let call = |op, data: Vec<u8>| {
            let code = self.module.clone();
            let input = input.to_owned();
            tokio::task::spawn_blocking(move || invoke(&code, op, input.as_bytes(), &data))
        };
        let output = call(op, Vec::new()).await??;
        if let Some(raw) = output.strip_prefix(b"GET ") {
            let url = self.info.url(std::str::from_utf8(raw)?)?;
            let mut response = ctx.http.get(url).send().await?;
            ensure!(response.status().is_success(), "Catalog unavailable");
            let mut data = Vec::new();
            while let Some(chunk) = response.chunk().await? {
                ensure!(data.len() + chunk.len() <= MAX_IO, "Response too large");
                data.extend_from_slice(&chunk);
            }
            return call(op + 10, data).await?;
        }
        Ok(output)
    }
}

#[async_trait]
impl Plugin for Guest {
    fn manifest(&self) -> Manifest {
        Manifest {
            section: (!self.info.hosts.is_empty()).then_some("Catalog"),
            live: self.info.live,
            panels: self.info.panels.clone(),
            search: self.info.search,
            theme: self.info.theme.clone(),
            ..Manifest::new("wasm", "WebAssembly", "1")
        }
    }

    async fn list(&self, ctx: &Context, query: Browse<'_>, _: Option<&str>) -> Result<Page> {
        let (op, term) = match query {
            Browse::Section => (1, ""),
            Browse::Search(term) if self.info.search => (2, term),
            _ => anyhow::bail!("Unsupported list"),
        };
        self.tracks(ctx, op, term).await
    }

    async fn panel(&self, ctx: &Context, id: &str, _cursor: Option<&str>) -> Result<Page> {
        self.tracks(ctx, 4, id).await
    }

    async fn resolve(&self, ctx: &Context, key: &str) -> Result<Stream> {
        let bytes = self.run(ctx, 3, key).await?;
        Stream::remote(self.info.url(std::str::from_utf8(&bytes)?)?.as_str())
    }
}

impl Guest {
    async fn tracks(&self, ctx: &Context, op: i32, term: &str) -> Result<Page> {
        let items: Vec<Item> = serde_json::from_slice(&self.run(ctx, op, term).await?)?;
        ensure!(items.len() <= 200, "Too many tracks");
        Ok(Page::new(
            items
                .into_iter()
                .filter(|i| i.title.len() <= 512 && i.artist.len() <= 512)
                .map(|i| {
                    let mut track = Track::new(i.key, i.title, i.artist);
                    track.duration = i.duration;
                    track
                }),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interface_only_panels_do_not_require_hosts() {
        let mut info:Info=serde_json::from_value(json!({"api":1,"id":"wasm-desk","name":"Desk","version":"1","description":"Example","hosts":[],"panels":[{"slot":"settings","id":"mix","label":"Mix","blocks":["player","queue"]}]})).unwrap();
        info.validate().unwrap();
        assert!(info.url("https://example.org").is_err());
        info.panels[0]
            .blocks
            .push(wavedot_plugin_api::Block::Catalog);
        assert!(info.validate().is_err());
        info.panels[0].blocks.clear();
        assert!(info.validate().is_err());
    }
    #[test]
    fn theme_only_modules_declare_known_colors() {
        let check = |theme: Value| {
            serde_json::from_value::<Info>(json!({"api":1,"id":"wasm-look","name":"Look","version":"1","description":"Example","hosts":[],"theme":theme}))
                .is_ok_and(|info| info.validate().is_ok())
        };
        assert!(check(
            json!({"dark":{"background":"#101413","on_accent":"#00382E"}})
        ));
        assert!(check(json!({"light":{"accent":"#006b5a"},"dark":{}})));
        for theme in [
            Value::Null,
            json!({}),
            json!({"dark":{}}),
            json!({"dark":{"accent":"red"}}),
            json!({"dark":{"accent":"#fff"}}),
            json!({"dark":{"accent":"#12345g"}}),
            json!({"dark":{"accent":"#é1234"}}),
            json!({"dark":{"accent":"url(https://example.org)"}}),
            json!({"dark":{"shadow":"#000000"}}),
            json!({"sepia":{"accent":"#000000"}}),
        ] {
            assert!(!check(theme.clone()), "{theme}");
        }
    }
    #[test]
    fn exact_hosts_only() {
        let info: Info=serde_json::from_value(json!({"api":1,"id":"wasm-mix","name":"Mix","version":"1","description":"Example","hosts":["music.example.org"]})).unwrap();
        info.validate().unwrap();
        assert!(info.url("https://music.example.org/track?id=5").is_ok());
        for url in [
            "http://music.example.org",
            "https://music.example.org:8000/",
            "https://music.example.org.other.org/",
            "https://sub.music.example.org/",
            "https://user@music.example.org/",
            "https://127.0.0.1/",
            "file:///test",
        ] {
            assert!(info.url(url).is_err());
        }
    }
}
