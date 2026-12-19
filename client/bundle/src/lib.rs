use wavedot_plugin_api::Plugin;

pub fn plugins() -> Vec<Box<dyn Plugin>> {
    include!(concat!(env!("OUT_DIR"), "/plugins.rs"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn all_manifests_are_compatible_and_unique() {
        let mut ids = BTreeSet::new();
        for plugin in plugins() {
            let m = plugin.manifest();
            assert_eq!(m.api, wavedot_plugin_api::API_VERSION);
            assert!(!m.name.is_empty() && !m.version.is_empty());
            assert!(!m.id.is_empty() && m.id != "device");
            assert!(m
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
            assert!(ids.insert(m.id));
            let mut keys = BTreeSet::new();
            for f in &m.fields {
                assert!(keys.insert(f.key));
                assert!(!f.secret || f.choices.is_empty());
            }
        }
        let manifest = include_str!("../Cargo.toml")
            .parse::<toml::Table>()
            .unwrap();
        let declared = manifest["dependencies"]
            .as_table()
            .unwrap()
            .keys()
            .filter(|key| key.starts_with("plugin-"))
            .count();
        assert_eq!(
            ids.len(),
            declared,
            "Plugin registry differs from Cargo.toml"
        );
        if let Ok(expected) = std::env::var("WAVEDOT_EXPECT_PLUGINS") {
            assert_eq!(ids.into_iter().collect::<Vec<_>>().join(","), expected);
        }
    }
}
