use serde::Serialize;

pub const API_VERSION: u32 = 1;

#[derive(Clone, Serialize)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub secret: bool,
    pub required: bool,
    pub choices: &'static [&'static str],
}

impl Field {
    pub fn new(key: &'static str, label: &'static str) -> Self {
        Self {
            key,
            label,
            secret: false,
            required: true,
            choices: &[],
        }
    }
    pub fn secret(mut self) -> Self {
        self.secret = true;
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
    pub fields: Vec<Field>,
    pub search: bool,
    pub live: bool,
    pub likes: bool,
    pub lyrics: bool,
    pub screen: Option<&'static str>,
    pub section: Option<&'static str>,
    pub action: Option<&'static str>,
    pub accent: Option<&'static str>,
}

impl Manifest {
    pub fn new(id: &'static str, name: &'static str, version: &'static str) -> Self {
        Self {
            id,
            name,
            version,
            api: API_VERSION,
            description: "",
            fields: vec![],
            search: false,
            live: false,
            likes: false,
            lyrics: false,
            screen: None,
            section: None,
            action: None,
            accent: None,
        }
    }
}
