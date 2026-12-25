use serde::Deserialize;
use std::collections::BTreeMap;
use wavedot_model::{Library, Track};

type Texts = BTreeMap<String, String>;

#[derive(Clone, Default, Deserialize)]
pub struct State {
    pub library: Library,
    pub plugins: Vec<Plugin>,
    pub device: Vec<Track>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Plugin {
    pub manifest: Manifest,
    pub mix: bool,
    pub locales: BTreeMap<String, Texts>,
    pub installed: Option<Module>,
    pub account: Option<String>,
    pub enabled: bool,
    pub status: String,
    pub values: Texts,
    pub routed_artwork: bool,
    pub provided: Vec<String>,
    #[serde(skip)]
    pub base_name: String,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub device_login: Option<Login>,
    pub fields: Vec<Field>,
    pub panels: Vec<Panel>,
    pub discovery: bool,
    pub search: bool,
    pub live: bool,
    pub likes: bool,
    pub lyrics: bool,
    pub station: Option<String>,
    pub screen: Option<String>,
    pub section: Option<String>,
    pub action: Option<String>,
    pub accent: Option<String>,
    pub theme: Option<Theme>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub light: Texts,
    pub dark: Texts,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Login {
    pub field: String,
    pub verification_url: String,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub secret: bool,
    pub tuning: bool,
    pub before_login: bool,
    pub visible_when: Option<(String, String)>,
    pub choices: Vec<String>,
    #[serde(skip)]
    pub hint: String,
    #[serde(skip)]
    pub hints: Texts,
    #[serde(skip)]
    pub labels: Texts,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Panel {
    pub id: String,
    pub label: String,
    pub slot: String,
    pub description: String,
    pub blocks: Vec<String>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Module {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub hosts: Vec<String>,
    pub search: bool,
}

#[derive(Clone, Deserialize)]
pub struct Inspection {
    pub id: String,
    pub plugin: Module,
    pub previous: Option<Module>,
    pub sha256: String,
}

impl Plugin {
    pub fn active(&self) -> bool {
        self.status == "Ready"
    }

    pub fn icon(&self) -> &'static str {
        if self.manifest.live {
            "air"
        } else if self.manifest.lyrics {
            "lyrics"
        } else {
            "plugin"
        }
    }

    pub fn localize(&mut self, locale: &str) {
        let mut texts = self.locales.get("en").cloned().unwrap_or_default();
        texts.extend(self.locales.get(locale).cloned().unwrap_or_default());
        let manifest = &mut self.manifest;
        self.base_name = manifest.name.clone();
        let find = |key: &str| texts.get(key).filter(|text| !text.is_empty()).cloned();
        for (key, target) in [
            ("name", &mut manifest.name),
            ("description", &mut manifest.description),
        ] {
            if let Some(text) = find(key) {
                *target = text;
            }
        }
        for (key, target) in [
            ("section", &mut manifest.section),
            ("screen", &mut manifest.screen),
            ("action", &mut manifest.action),
            ("station", &mut manifest.station),
        ] {
            if target.is_some() {
                if let Some(text) = find(key) {
                    *target = Some(text);
                }
            }
        }
        for panel in &mut manifest.panels {
            if let Some(text) = find(&format!("panel.{}.label", panel.id)) {
                panel.label = text;
            }
            if let Some(text) = find(&format!("panel.{}.description", panel.id)) {
                panel.description = text;
            }
        }
        for field in &mut manifest.fields {
            let key = field.key.clone();
            if let Some(text) = find(&format!("field.{key}")) {
                field.label = text;
            }
            field.hint = find(&format!("hint.{key}")).unwrap_or_default();
            for value in &field.choices {
                if let Some(text) = find(&format!("hint.{key}.{value}")) {
                    field.hints.insert(value.clone(), text);
                }
                if let Some(text) = find(&format!("choice.{key}.{value}")) {
                    field.labels.insert(value.clone(), text);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_texts_fall_back_to_english_and_the_manifest() {
        let mut plugin: Plugin = serde_json::from_value(serde_json::json!({
            "manifest": {"id": "x", "name": "Base", "description": "About", "section": "New",
                "fields": [{"key": "mood", "label": "Mood", "choices": ["all", "calm"]}],
                "panels": [{"id": "mix", "label": "Mix", "slot": "library"}]},
            "status": "Ready",
            "locales": {
                "en": {"name": "English", "field.mood": "Mood?"},
                "ru": {"name": "Русский", "choice.mood.calm": "Спокойное", "screen": "Нет"}
            }
        }))
        .unwrap();
        plugin.localize("ru");
        assert!(plugin.active());
        assert_eq!(plugin.base_name, "Base");
        assert_eq!(plugin.manifest.name, "Русский");
        assert_eq!(plugin.manifest.description, "About");
        assert_eq!(plugin.manifest.screen, None);
        assert_eq!(plugin.manifest.fields[0].label, "Mood?");
        assert_eq!(plugin.manifest.fields[0].labels["calm"], "Спокойное");
        assert_eq!(plugin.manifest.panels[0].label, "Mix");
    }
}
