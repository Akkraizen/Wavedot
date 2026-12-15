use crate::Track;
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, Eq, PartialEq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Queue {
    pub tracks: Vec<Track>,
    pub index: usize,
    pub repeat: Repeat,
    pub position: u64,
    pub original: Option<Vec<Track>>,
}

impl Queue {
    pub fn current(&self) -> Option<&Track> {
        self.tracks.get(self.index)
    }

    pub fn select(&mut self, index: usize) -> bool {
        if index >= self.tracks.len() {
            return false;
        }
        self.index = index;
        self.position = 0;
        true
    }

    pub fn advance(&mut self, previous: bool, ended: bool) -> bool {
        let n = self.tracks.len();
        if n == 0 {
            return false;
        }
        let index = if previous {
            (self.index + n - 1) % n
        } else if ended && self.repeat == Repeat::One {
            self.index
        } else if ended && self.index + 1 == n && self.repeat == Repeat::Off {
            self.position = 0;
            return false;
        } else {
            (self.index + 1) % n
        };
        self.select(index)
    }

    pub fn shuffle(&mut self, mut pick: impl FnMut(usize) -> usize) {
        if let Some(list) = self.original.take() {
            self.index = self
                .current()
                .and_then(|current| list.iter().position(|t| t.id == current.id))
                .unwrap_or_default();
            self.tracks = list;
        } else if self.current().is_some() {
            self.original = Some(self.tracks.clone());
            self.tracks.swap(0, self.index);
            self.index = 0;
            for i in (2..self.tracks.len()).rev() {
                self.tracks.swap(i, 1 + pick(i) % i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reorder_and_end() {
        let mut q = Queue::default();
        assert!(!q.advance(false, true));
        q.tracks = (0..5)
            .map(|i| Track::new(i.to_string(), "Music", ""))
            .collect();
        q.select(4);
        assert!(!q.advance(false, true));
        q.repeat = Repeat::All;
        assert!(q.advance(false, true));
        assert_eq!(q.index, 0);
        q.select(3);
        q.shuffle(|_| 0);
        assert_eq!(q.current().unwrap().id.key, "3");
        q.shuffle(|_| 0);
        assert_eq!(q.index, 3);
        q.repeat = Repeat::One;
        q.advance(false, true);
        assert_eq!(q.index, 3);
        q.advance(false, false);
        assert_eq!(q.index, 4);
    }
}
