use serde_json::Value;
use std::{sync::Arc, time::Duration};
use tokio::time::timeout;
use wavedot_plugin_api::*;

#[derive(Clone)]
pub(crate) struct Entry {
    pub plugin: Arc<dyn Plugin>,
    pub manifest: Manifest,
    pub ctx: Context,
    pub enabled: bool,
    pub revision: u64,
    pub status: &'static str,
}

pub(crate) type Registry = BTreeMap<String, Entry>;

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

pub(crate) async fn register(
    plugins: Vec<Box<dyn Plugin>>,
    prefs: &super::Preferences,
) -> Result<Registry> {
    let http = reqwest::Client::builder()
        .user_agent("Wavedot/0.1")
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
        .build()?;
    let mut registry = Registry::new();
    for plugin in plugins {
        let manifest = plugin.manifest();
        let id = manifest.id;
        let mut fields = std::collections::HashSet::new();
        if !valid_id(id)
            || id == "device"
            || registry.contains_key(id)
            || manifest
                .fields
                .iter()
                .any(|f| !valid_id(f.key) || !fields.insert(f.key))
        {
            eprintln!("Rejected duplicate or invalid manifest: {id}");
            continue;
        }
        let mut entry = Entry {
            plugin: Arc::from(plugin),
            manifest,
            ctx: Context {
                http: http.clone(),
                settings: Default::default(),
            },
            enabled: true,
            revision: 0,
            status: "Starting",
        };
        if let Some(p) = prefs.get(id) {
            entry.enabled = p.enabled;
            for field in &entry.manifest.fields {
                if !field.secret {
                    if let Some(value) = p.values.get(field.key) {
                        entry.ctx.settings.insert(field.key.into(), value.clone());
                    }
                }
            }
        }
        registry.insert(id.into(), entry);
    }
    futures_util::future::join_all(registry.values_mut().map(Entry::reload)).await;
    Ok(registry)
}

impl Entry {
    pub fn ready(&self) -> bool {
        self.status == "Ready"
    }
    pub fn public_settings(&self) -> BTreeMap<String, String> {
        self.ctx
            .settings
            .iter()
            .filter(|(k, _)| {
                self.manifest
                    .fields
                    .iter()
                    .any(|f| !f.secret && &f.key == *k)
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
    pub fn view(&self) -> Value {
        json!({"manifest":self.manifest,"enabled":self.enabled,"status":self.status,"values":self.public_settings(),
            "provided":self.ctx.settings.keys().collect::<Vec<_>>()})
    }
    pub async fn reload(&mut self) {
        self.status = if self.manifest.api != API_VERSION {
            "Unsupported API"
        } else if !self.enabled {
            "Disabled"
        } else if self
            .manifest
            .fields
            .iter()
            .any(|f| f.required && self.ctx.setting(f.key).is_err())
        {
            "Setup required"
        } else {
            let plugin = self.plugin.clone();
            let ctx = self.ctx.clone();
            let result =
                tokio::spawn(
                    async move { timeout(Duration::from_secs(12), plugin.load(&ctx)).await },
                )
                .await;
            if matches!(result, Ok(Ok(Ok(())))) {
                "Ready"
            } else {
                "Connection failed"
            }
        };
    }

    pub async fn list(&self, query: Query<'_>, cursor: Option<&str>) -> Result<Page> {
        ensure!(self.ready(), "Plugin unavailable");
        let supported = match &query {
            Query::Search(_) => self.manifest.search,
            Query::Section => self.manifest.section.is_some() || self.manifest.screen.is_some(),
            Query::Action(_) => self.manifest.action.is_some(),
            Query::Likes => self.manifest.likes,
        };
        ensure!(supported, "Unsupported list");
        let mut page = timeout(
            Duration::from_secs(45),
            self.plugin.list(&self.ctx, query, cursor),
        )
        .await??;
        for t in &mut page.tracks {
            t.id.source = self.manifest.id.into();
            if t.cover.as_deref().is_some_and(|url| !public_art(url)) {
                t.cover = None;
            }
        }
        page.tracks.retain(Track::valid);
        Ok(page)
    }
}

pub(crate) fn public_art(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none()
    })
}
