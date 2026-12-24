use super::*;

pub(super) fn route(settings: &BTreeMap<String, String>) -> Result<NetworkRoute> {
    let address = settings.get("proxy").map(String::as_str).unwrap_or("");
    let proxy = if address.is_empty() {
        None
    } else {
        let url = Url::parse(address)?;
        ensure!(
            matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h")
                && url.host().is_some()
                && url.port_or_known_default().is_some_and(|port| port > 0)
                && url.username().is_empty()
                && url.password().is_none()
                && matches!(url.path(), "" | "/")
                && url.query().is_none()
                && url.fragment().is_none()
                && !address.contains(['@', '?', '#', '\\'])
                && !address.chars().any(char::is_whitespace),
            "Invalid proxy address"
        );
        Some(reqwest::Proxy::all(url)?)
    };
    Ok(match settings.get("route").map(String::as_str) {
        None | Some("system") => NetworkRoute::System,
        Some("ru") => NetworkRoute::Proxy(reqwest::Proxy::all("socks5h://127.0.0.1:2081")?),
        Some("direct") => NetworkRoute::Direct,
        Some("proxy") => NetworkRoute::Proxy(proxy.context("Missing proxy address")?),
        _ => bail!("Unknown route"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_is_explicit_and_never_falls_back_to_system() {
        let mut settings = BTreeMap::new();
        assert!(matches!(route(&settings), Ok(NetworkRoute::System)));
        settings.insert("route".into(), "proxy".into());
        assert!(route(&settings).is_err());
        for address in [
            "http://127.0.0.1:8080",
            "https://proxy.example",
            "socks5://[::1]:1080",
            "socks5h://localhost:1080",
        ] {
            settings.insert("proxy".into(), address.into());
            assert!(matches!(route(&settings), Ok(NetworkRoute::Proxy(_))));
        }
        settings.insert("route".into(), "direct".into());
        assert!(matches!(route(&settings), Ok(NetworkRoute::Direct)));
        settings.insert("route".into(), "system".into());
        assert!(matches!(route(&settings), Ok(NetworkRoute::System)));
    }

    #[test]
    fn local_ru_route_needs_no_custom_proxy() {
        let settings = BTreeMap::from([("route".into(), "ru".into())]);
        assert!(matches!(route(&settings), Ok(NetworkRoute::Proxy(_))));
        assert!(Music.manifest().fields.iter().any(|field| {
            field.key == "route" && field.before_login && field.choices.contains(&"ru")
        }));
    }

    #[test]
    fn reject_credentials_and_invalid_addresses_even_in_inactive_fields() {
        for address in [
            "http://user:pass@proxy.test",
            "http://host/?secret",
            "http://host/path",
            "ftp://host",
            "socks5://host:0",
            "localhost:8080",
        ] {
            let settings = BTreeMap::from([("proxy".into(), address.into())]);
            assert!(route(&settings).is_err());
        }
    }
}
