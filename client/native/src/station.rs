use crate::core::Core;
use serde_json::{json, Value};
use std::collections::VecDeque;

#[derive(Clone, Debug, PartialEq)]
pub struct Station {
    pub token: u64,
    pub source: String,
    pub session: String,
}

type Waiter = Box<dyn FnOnce(&mut Core, Result<(), String>)>;

#[derive(Default)]
pub struct Stations {
    pub starting: Option<Station>,
    pub active: Option<Station>,
    heard: Option<Value>,
    extending: Option<u64>,
    waiters: Vec<Waiter>,
    feedback: VecDeque<Value>,
    sending: bool,
}

impl Stations {
    pub fn owner(&self, play: bool) -> Option<u64> {
        let station = if play { &self.starting } else { &self.active };
        station.as_ref().map(|station| station.token)
    }

    pub fn begin(&mut self, owner: Option<u64>) {
        self.active = match owner {
            Some(token) => self.starting.take_if(|station| station.token == token),
            None => None,
        };
        self.extending = None;
        self.waiters.clear();
    }

    pub fn disconnect(&mut self, source: &str) {
        self.starting.take_if(|station| station.source == source);
        if self
            .active
            .take_if(|station| station.source == source)
            .is_some()
        {
            self.heard = None;
            self.extending = None;
            self.waiters.clear();
        }
    }

    pub fn plays(&self, source: &str) -> bool {
        self.active.as_ref().is_some_and(|s| s.source == source)
    }

    pub fn starts(&self, source: &str) -> bool {
        self.starting.as_ref().is_some_and(|s| s.source == source)
    }
}

impl Core {
    pub fn station_event(&mut self, event: &str, seconds: f64) {
        if event == "started" {
            let track = self.current().map(|track| track.id.clone());
            let (Some(station), Some(id), None) =
                (&self.stations.active, track, &self.stations.heard)
            else {
                return;
            };
            if station.source != id.source {
                return;
            }
            self.stations.heard = Some(json!({
                "source": station.source,
                "session": station.session,
                "key": id.key,
            }));
        }
        let Some(mut body) = self.stations.heard.clone() else {
            return;
        };
        body["event"] = event.into();
        body["seconds"] = (seconds.max(0.0) as u64).into();
        if event != "started" {
            self.stations.heard = None;
        }
        self.stations.feedback.push_back(body);
        self.send_feedback();
    }

    fn send_feedback(&mut self) {
        if self.stations.sending {
            return;
        }
        if let Some(body) = self.stations.feedback.pop_front() {
            self.stations.sending = true;
            self.request("station/feedback", Some(body), |core, _| {
                core.stations.sending = false;
                core.send_feedback();
            });
        }
    }

    pub fn press_station(&mut self, source: &str) {
        if self.stations.starts(source) {
            self.stations.starting = None;
        } else if self.stations.plays(source) {
            self.toggle();
        } else {
            self.start_station(source);
        }
    }

    pub fn start_station(&mut self, source: &str) {
        if !self.plugin(source).is_some_and(|p| p.active()) {
            return self.configure(source, false);
        }
        let token = self.token();
        self.stations.starting = Some(Station {
            token,
            source: source.into(),
            session: String::new(),
        });
        self.request(
            "station/next",
            Some(json!({ "source": source })),
            move |core, result| {
                if core.stations.owner(true) != Some(token) {
                    return;
                }
                match result {
                    Ok(mut batch) => {
                        if let Some(station) = &mut core.stations.starting {
                            station.session =
                                batch["session"].as_str().unwrap_or_default().to_owned();
                        }
                        let tracks = batch["tracks"].take();
                        let body = json!({"op": "play", "tracks": tracks, "index": 0});
                        core.change_owned(body, Some(token), None);
                    }
                    Err(error) => {
                        core.stations.starting = None;
                        core.toast(error);
                    }
                }
            },
        );
    }

    fn extend_station(&mut self, waiter: Waiter) {
        let Some(station) = self.stations.active.clone() else {
            return;
        };
        self.stations.waiters.push(waiter);
        if self.stations.extending == Some(station.token) {
            return;
        }
        self.stations.extending = Some(station.token);
        let body = json!({"source": station.source, "session": station.session});
        self.request("station/next", Some(body), move |core, result| {
            if core.stations.owner(false) != Some(station.token) {
                return;
            }
            match result {
                Ok(mut batch) => {
                    let tracks = batch["tracks"].take();
                    core.change_owned(
                        json!({"op": "extend", "tracks": tracks}),
                        Some(station.token),
                        Some(Box::new(|core| core.finish_extending(Ok(())))),
                    );
                }
                Err(error) => core.finish_extending(Err(error)),
            }
        });
    }

    fn finish_extending(&mut self, result: Result<(), String>) {
        self.stations.extending = None;
        for waiter in std::mem::take(&mut self.stations.waiters) {
            waiter(self, result.clone());
        }
    }

    pub fn prefetch_station(&mut self) {
        let queue = &self.library().queue;
        if self.stations.active.is_some() && queue.tracks.len() - queue.index <= 3 {
            self.extend_station(Box::new(|core, result| {
                if let Err(error) = result {
                    core.toast(error);
                }
            }));
        }
    }

    pub fn advance(&mut self, ended: bool) {
        let queue = &self.library().queue;
        let last = queue.index + 1 >= queue.tracks.len();
        let again = ended && queue.repeat == wavedot_model::Repeat::One;
        let owner = self.stations.owner(false);
        let body = json!({"op": "advance", "previous": false, "ended": ended});
        if owner.is_none() || !last || again {
            return self.change_owned(body, owner, None);
        }
        let ticket = self.play.ticket;
        self.extend_station(Box::new(move |core, result| {
            if core.play.ticket != ticket {
                return;
            }
            match result {
                Ok(()) => core.change_owned(body, owner, None),
                Err(error) => {
                    let source = core.stations.active.as_ref().map(|s| s.source.clone());
                    if let Some(source) = source.filter(|_| ended) {
                        if core.plugin(&source).is_some_and(|p| p.mix) {
                            core.stations.disconnect(&source);
                        }
                    }
                    core.toast(error);
                }
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_station_plays_only_for_its_own_start() {
        let station = |token| Station {
            token,
            source: "wave".into(),
            session: "s".into(),
        };
        let mut stations = Stations {
            starting: Some(station(7)),
            ..Default::default()
        };
        assert_eq!(
            (stations.owner(true), stations.owner(false)),
            (Some(7), None)
        );
        stations.begin(Some(7));
        assert!(stations.plays("wave") && !stations.starts("wave"));
        stations.starting = Some(station(9));
        stations.begin(None);
        assert!(!stations.plays("wave") && stations.starts("wave"));
        stations.disconnect("wave");
        assert_eq!(stations.owner(true), None);
    }
}
