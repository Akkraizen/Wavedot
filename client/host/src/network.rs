use super::*;
use wavedot_plugin_api::NetworkRoute;

#[derive(Clone)]
pub(super) struct Routed {
    pub audio: reqwest::Client,
    pub artwork: reqwest::Client,
}

pub(super) fn api() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent("Wavedot/0.1")
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
}

pub(super) fn audio() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(20))
}

#[cfg(target_os = "linux")]
fn uplink(routes: &str) -> Option<&str> {
    routes
        .lines()
        .filter_map(|line| {
            let mut cols = line.split_whitespace();
            let name = cols.next()?;
            let dest = cols.next()?;
            let gateway = cols.next()?;
            let flags = u32::from_str_radix(cols.next()?, 16).ok()?;
            let metric = cols.nth(2)?.parse::<u32>().ok()?;
            (dest == "00000000"
                && cols.next()? == "00000000"
                && gateway != "00000000"
                && flags & 3 == 3
                && !["tun", "tap", "wg"]
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
                && !name.ends_with("-tun"))
            .then_some((metric, name))
        })
        .min()
        .map(|(_, name)| name)
}

impl Entry {
    pub(super) fn configure_network(&mut self) -> Result<()> {
        if self.installed.is_some() {
            return Ok(());
        }
        let route = self.plugin.network_route(&self.ctx.settings)?;
        if matches!(route, NetworkRoute::System) {
            if self.routed.is_some() {
                self.ctx.http = api().build()?;
                self.routed = None;
            }
            return Ok(());
        }
        #[cfg(target_os = "linux")]
        let routes = if matches!(route, NetworkRoute::Direct) {
            std::fs::read_to_string("/proc/net/route").unwrap_or_default()
        } else {
            String::new()
        };
        let apply = |builder: reqwest::ClientBuilder| {
            let builder = builder.no_proxy();
            if let NetworkRoute::Proxy(proxy) = &route {
                return builder.proxy(proxy.clone());
            }
            #[cfg(target_os = "linux")]
            if let Some(name) = uplink(&routes) {
                return builder.interface(name);
            }
            builder
        };
        self.ctx.http = apply(api()).build()?;
        self.routed = Some(Routed {
            audio: apply(audio()).build()?,
            artwork: apply(api())
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
        });
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn prefer_lowest_metric_default_gateway() {
        let routes = "Iface Destination Gateway Flags RefCnt Use Metric Mask
tun0 00000000 0100000A 0003 0 0 1 00000000
eth0 00000000 0100000A 0003 0 0 200 00000000
wlan0 00000000 0100000A 0003 0 0 100 00000000
other 00000000 0100000A 0003 0 0 0 00000080";
        assert_eq!(uplink(routes), Some("wlan0"));
        assert_eq!(uplink(""), None);
    }
}
