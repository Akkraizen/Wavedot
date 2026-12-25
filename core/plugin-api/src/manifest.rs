use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Library,
    Player,
    Artist,
    Track,
    Settings,
}

#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Block {
    Catalog,
    Player,
    Queue,
    Favorites,
    Recent,
    Timer,
    Search,
    Artists,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    pub id: String,
    pub label: String,
    pub slot: Slot,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub blocks: Vec<Block>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tint {
    Background,
    Surface,
    Raised,
    Text,
    Muted,
    Accent,
    OnAccent,
    Tone,
    Mint,
    OnMint,
    Berry,
    OnBerry,
}

pub type Palette = BTreeMap<Tint, String>;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    #[serde(default)]
    pub light: Palette,
    #[serde(default)]
    pub dark: Palette,
}

impl Theme {
    pub fn valid(&self) -> bool {
        let mut colors = self.light.values().chain(self.dark.values()).peekable();
        colors.peek().is_some()
            && colors.all(|color| {
                color.len() == 7
                    && color.starts_with('#')
                    && color.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
            })
    }
}

pub const API_VERSION: u32 = 1;

#[derive(Clone, Serialize)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub secret: bool,
    pub required: bool,
    pub tuning: bool,
    pub before_login: bool,
    pub visible_when: Option<(&'static str, &'static str)>,
    pub choices: &'static [&'static str],
}

impl Field {
    pub fn new(key: &'static str, label: &'static str) -> Self {
        Self {
            key,
            label,
            secret: false,
            required: true,
            tuning: false,
            before_login: false,
            visible_when: None,
            choices: &[],
        }
    }
    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }
    pub fn before_login(mut self) -> Self {
        self.before_login = true;
        self
    }
    pub fn when(mut self, key: &'static str, value: &'static str) -> Self {
        self.visible_when = Some((key, value));
        self.required = false;
        self
    }
    pub fn tuning(mut self) -> Self {
        self.tuning = true;
        self
    }
    pub fn choices(mut self, items: &'static [&'static str]) -> Self {
        self.choices = items;
        self.required = false;
        self
    }
}

#[derive(Clone, Serialize)]
pub struct Manifest {
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub api: u32,
    pub description: &'static str,
    pub device_login: Option<crate::DeviceLogin>,
    pub fields: Vec<Field>,
    pub panels: Vec<Panel>,
    pub discovery: bool,
    pub search: bool,
    pub live: bool,
    pub likes: bool,
    pub lyrics: bool,
    pub station: Option<&'static str>,
    pub screen: Option<&'static str>,
    pub section: Option<&'static str>,
    pub action: Option<&'static str>,
    pub accent: Option<&'static str>,
    pub theme: Option<Theme>,
}

impl Manifest {
    pub fn new(id: &'static str, name: &'static str, version: &'static str) -> Self {
        Self {
            id,
            name,
            version,
            api: API_VERSION,
            description: "",
            device_login: None,
            fields: vec![],
            panels: vec![],
            discovery: false,
            search: false,
            live: false,
            likes: false,
            lyrics: false,
            station: None,
            screen: None,
            section: None,
            action: None,
            accent: None,
            theme: None,
        }
    }
}
