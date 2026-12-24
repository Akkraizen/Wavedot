use serde_json::Value;
use std::{sync::Arc, time::Duration};
use tokio::time::timeout;
use wavedot_plugin_api::*;

#[derive(Clone)]
pub(crate) struct Entry {
    pub plugin: Arc<dyn Plugin>,
    pub manifest: Manifest,
    pub installed: Option<Arc<super::modules::Info>>,
    pub ctx: Context,
    pub(super) routed: Option<super::network::Routed>,
    pub enabled: bool,
    pub revision: u64,
    pub account: Option<String>,
    pub status: &'static str,
}

pub(crate) type Registry = BTreeMap<String, Entry>;

pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

pub(crate) async fn register(
    plugins: Vec<Box<dyn Plugin>>,
    prefs: &super::Preferences,
    root: &std::path::Path,
) -> Result<Registry> {
    let http = super::network::api().build()?;
    let mut registry = Registry::new();
    for plugin in plugins {
        let manifest = plugin.manifest();
        let id = manifest.id;
        let mut fields = std::collections::HashSet::new();
        if !valid_id(id)
            || id == "device"
            || registry.contains_key(id)
            || manifest.device_login.is_some_and(|login| {
                !manifest
                    .fields
                    .iter()
                    .any(|f| f.key == login.field && f.secret && f.required)
                    || !public_art(login.verification_url)
            })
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
            installed: None,
            routed: None,
            ctx: Context {
                http: http.clone(),
                settings: Default::default(),
            },
            enabled: true,
            revision: 0,
            account: None,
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
        super::login::restore(root, &mut entry).await;
        registry.insert(id.into(), entry);
    }
    futures_util::future::join_all(registry.values_mut().map(|entry| async move {
        if entry.configure_network().is_err() {
            entry.status = "Invalid connection settings";
        } else {
            entry.reload().await;
        }
    }))
    .await;
    Ok(registry)
}

impl Entry {
    pub fn id(&self) -> &str {
        self.installed
            .as_ref()
            .map_or(self.manifest.id, |info| &info.id)
    }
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
        let mut manifest = json!(self.manifest);
        if let Some(info) = &self.installed {
            manifest["id"] = json!(info.id);
            manifest["name"] = json!(info.name);
            if self.manifest.section.is_some() {
                manifest["section"] = json!(info.name);
            }
            manifest["description"] = json!(info.description);
            manifest["version"] = json!(info.version);
        }
        let locales: BTreeMap<_, _> = self
            .plugin
            .locales()
            .iter()
            .filter_map(|(lang, raw)| {
                serde_json::from_str::<BTreeMap<String, String>>(raw)
                    .ok()
                    .map(|strings| (*lang, strings))
            })
            .collect();
        json!({"manifest":manifest,"mix":self.plugin.mix_scope(&self.ctx).is_some(),"locales":locales,"installed":self.installed.as_deref(),"account":self.account,"enabled":self.enabled,"status":self.status,"values":self.public_settings(),
            "routed_artwork":!self.plugin.artwork_hosts().is_empty() && (self.routed.is_some() || self.status == "Invalid connection settings"),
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
        self.normalize(&mut page.tracks);
        Ok(page)
    }

    pub fn normalize(&self, tracks: &mut Vec<Track>) {
        for t in &mut *tracks {
            t.id.source = self.id().into();
            if t.cover.as_deref().is_some_and(|url| !public_art(url)) {
                t.cover = None;
            }
        }
        tracks.retain(Track::valid);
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
