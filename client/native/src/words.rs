use std::{cell::RefCell, collections::BTreeMap};

thread_local! {
    static WORDS: RefCell<Words> = RefCell::new(Words::new());
}

pub fn choose(language: &str) {
    WORDS.with_borrow_mut(|words| words.choose(language));
}

pub fn locale() -> &'static str {
    WORDS.with_borrow(|words| words.locale)
}

pub fn tr(key: &str) -> String {
    WORDS.with_borrow(|words| words.get(key))
}

pub fn fill(key: &str, values: &[(&str, &str)]) -> String {
    WORDS.with_borrow(|words| words.fill(key, values))
}

pub fn plural(key: &str, n: usize) -> String {
    WORDS.with_borrow(|words| words.count(key, n))
}

pub fn host(text: &str) -> String {
    WORDS.with_borrow(|words| words.host(text))
}

pub struct Words {
    english: BTreeMap<String, String>,
    russian: BTreeMap<String, String>,
    pub locale: &'static str,
}

impl Words {
    pub fn new() -> Self {
        let read = |raw| serde_json::from_str(raw).expect("Bundled catalogs are valid JSON");
        Self {
            english: read(include_str!("../../ui/locales/en.json")),
            russian: read(include_str!("../../ui/locales/ru.json")),
            locale: "en",
        }
    }

    pub fn choose(&mut self, requested: &str) {
        let system = sys_locale::get_locale().unwrap_or_default();
        let code = match requested {
            "" | "system" => system.split(['-', '_']).next().unwrap_or_default(),
            code => code,
        };
        self.locale = if code.eq_ignore_ascii_case("ru") {
            "ru"
        } else {
            "en"
        };
    }

    pub fn get(&self, key: &str) -> String {
        self.active()
            .get(key)
            .or_else(|| self.english.get(key))
            .cloned()
            .unwrap_or_else(|| key.to_owned())
    }

    pub fn fill(&self, key: &str, values: &[(&str, &str)]) -> String {
        let template = self.get(key);
        let mut text = String::new();
        let mut rest = template.as_str();
        while let Some(start) = rest.find('{') {
            let (before, tail) = rest.split_at(start);
            text.push_str(before);
            let Some(end) = tail.find('}') else {
                rest = tail;
                break;
            };
            let name = &tail[1..end];
            match values.iter().find(|(key, _)| *key == name) {
                Some((_, value)) => text.push_str(value),
                None => text.push_str(&tail[..=end]),
            }
            rest = &tail[end + 1..];
        }
        text + rest
    }

    pub fn count(&self, key: &str, n: usize) -> String {
        let form = match (self.locale, n % 10, n % 100) {
            ("ru", 1, rest) if rest != 11 => "one",
            ("ru", 2..=4, rest) if !(12..=14).contains(&rest) => "few",
            ("ru", ..) => "many",
            _ if n == 1 => "one",
            _ => "other",
        };
        self.fill(&format!("{key}.{form}"), &[("n", &n.to_string())])
    }

    pub fn host(&self, text: &str) -> String {
        self.english
            .iter()
            .find(|(key, label)| {
                *label == text
                    && (key.starts_with("error.")
                        || key.starts_with("status.")
                        || *key == "login.expired")
            })
            .map_or_else(|| text.to_owned(), |(key, _)| self.get(key))
    }

    fn active(&self) -> &BTreeMap<String, String> {
        if self.locale == "ru" {
            &self.russian
        } else {
            &self.english
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_counts_and_host_messages_are_translated() {
        let mut words = Words::new();
        words.choose("ru");
        for (n, form) in [
            (1, "one"),
            (3, "few"),
            (5, "many"),
            (11, "many"),
            (12, "many"),
            (21, "one"),
            (22, "few"),
            (112, "many"),
        ] {
            let expected = words.fill(&format!("tracks.{form}"), &[("n", &n.to_string())]);
            assert_eq!(words.count("tracks", n), expected);
        }
        assert_eq!(words.host("Ready"), words.get("status.ready"));
        assert_ne!(words.host("Ready"), "Ready");
        assert_eq!(words.host("Something new"), "Something new");
        assert_eq!(words.get("missing.key"), "missing.key");
        words.choose("en");
        assert_eq!(words.count("tracks", 1), "1 track");
        assert_eq!(
            words.fill("library.files", &[("done", "2"), ("total", "{done}")]),
            "Added 2 of {done} files"
        );
    }
}
