use crate::{page::Row, ui};
use slint::{ComponentHandle, Global, SharedString};
use std::{cell::RefCell, collections::HashMap};

type Kind = (SharedString, i32);

#[derive(Default)]
struct Shelf {
    kinds: Vec<Kind>,
    heights: Vec<f32>,
    tops: Vec<f32>,
}

#[derive(Default)]
struct Shelves {
    window: Option<slint::Weak<ui::App>>,
    shelves: HashMap<i32, Shelf>,
    learned: HashMap<Kind, f32>,
}

thread_local! {
    static SHELVES: RefCell<Shelves> = RefCell::default();
}

fn kind(row: &Row) -> Kind {
    let size = if row.block.kind == "tiles" {
        row.block.number as i32
    } else {
        0
    };
    (row.block.kind.clone(), size)
}

fn guess((kind, size): &Kind) -> f32 {
    match kind.as_str() {
        "header" => 72.0,
        "heading" => 56.0,
        "hint" | "text" | "strong" | "mono" => 27.0,
        "station" => 118.0,
        "tiles" => *size as f32 + 10.0,
        "cards" => 150.0,
        "pair" => 230.0,
        "rail" => 248.0,
        "track" => 61.0,
        "preference" => 81.0,
        "plugin" => 71.0,
        "choice" => 78.0,
        "artwork" => 132.0,
        "menu" => 48.0,
        "lyric" => 43.0,
        _ => 67.0,
    }
}

impl Shelf {
    fn stack(&mut self) {
        self.tops.clear();
        let mut top = 0.0;
        self.tops.push(top);
        for height in &self.heights {
            top += height;
            self.tops.push(top);
        }
    }

    fn arrange(&mut self, kinds: Vec<Kind>, learned: &HashMap<Kind, f32>) -> bool {
        if self.kinds == kinds {
            return false;
        }
        self.heights = kinds
            .iter()
            .enumerate()
            .map(|(index, kind)| {
                if self.kinds.get(index) == Some(kind) {
                    self.heights[index]
                } else {
                    learned.get(kind).copied().unwrap_or_else(|| guess(kind))
                }
            })
            .collect();
        self.kinds = kinds;
        self.stack();
        true
    }

    fn top(&self, index: i32) -> f32 {
        let index = (index.max(0) as usize).min(self.heights.len());
        self.tops.get(index).copied().unwrap_or_default().round()
    }

    fn height(&self, index: i32) -> f32 {
        self.heights
            .get(index.max(0) as usize)
            .copied()
            .unwrap_or_default()
    }

    fn at(&self, position: f32) -> i32 {
        let after = self.tops.partition_point(|top| *top <= position);
        after
            .saturating_sub(1)
            .min(self.heights.len().saturating_sub(1)) as i32
    }

    fn measure(&mut self, index: i32, height: f32, position: f32) -> Option<f32> {
        let slot = self.heights.get_mut(usize::try_from(index).ok()?)?;
        let change = height - *slot;
        let above = self.tops[index as usize] + *slot <= position;
        *slot = height;
        self.stack();
        Some(if above { change } else { 0.0 })
    }
}

fn read<T: Default>(id: i32, get: impl FnOnce(&Shelf) -> T) -> T {
    SHELVES.with_borrow(|all| all.shelves.get(&id).map(get).unwrap_or_default())
}

fn announce() {
    let window = SHELVES.with_borrow(|all| all.window.as_ref().and_then(|weak| weak.upgrade()));
    if let Some(window) = window {
        let global = ui::Shelf::get(&window);
        global.set_revision(global.get_revision().wrapping_add(1));
    }
}

pub fn arrange(id: i32, rows: &[Row]) {
    let changed = SHELVES.with_borrow_mut(|all| {
        let kinds = rows.iter().map(kind).collect();
        all.shelves
            .entry(id)
            .or_default()
            .arrange(kinds, &all.learned)
    });
    if changed {
        announce();
    }
}

fn measured(id: i32, index: i32, height: f32, position: f32) -> f32 {
    let shift = SHELVES.with_borrow_mut(|all| {
        let shelf = all.shelves.get_mut(&id)?;
        let shift = shelf.measure(index, height, position)?;
        all.learned
            .insert(shelf.kinds[index as usize].clone(), height);
        Some(shift)
    });
    if shift.is_some() {
        announce();
    }
    shift.unwrap_or_default()
}

pub fn connect(window: &ui::App) {
    SHELVES.with_borrow_mut(|all| all.window = Some(window.as_weak()));
    let global = ui::Shelf::get(window);
    global.on_top(|id, index, _| read(id, |shelf| shelf.top(index)));
    global.on_tall(|id, index, _| read(id, |shelf| shelf.height(index)));
    global.on_at(|id, position, _| read(id, |shelf| shelf.at(position)));
    global.on_measured(measured);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(names: &[&str]) -> Vec<Kind> {
        names.iter().map(|name| ((*name).into(), 0)).collect()
    }

    #[test]
    fn length_does_not_depend_on_the_visible_rows() {
        let mut shelf = Shelf::default();
        let learned = HashMap::from([(("track".into(), 0), 60.0)]);
        assert!(shelf.arrange(kinds(&["station", "track", "track"]), &learned));
        assert!(!shelf.arrange(kinds(&["station", "track", "track"]), &learned));
        assert_eq!(shelf.top(3), 238.0);
        assert_eq!(shelf.measure(0, 200.0, 0.0), Some(0.0));
        assert_eq!((shelf.top(1), shelf.top(3)), (200.0, 320.0));
        assert_eq!((shelf.at(199.0), shelf.at(200.0)), (0, 1));
        assert_eq!((shelf.at(-5.0), shelf.at(9000.0)), (0, 2));
    }

    #[test]
    fn rows_above_the_view_keep_the_visible_rows_in_place() {
        let mut shelf = Shelf::default();
        shelf.arrange(kinds(&["track", "track", "track"]), &HashMap::new());
        assert_eq!(shelf.measure(0, 81.0, 130.0), Some(20.0));
        assert_eq!(shelf.measure(2, 81.0, 130.0), Some(0.0));
        assert_eq!(shelf.measure(7, 81.0, 0.0), None);
    }

    #[test]
    fn new_rows_keep_known_heights() {
        let mut shelf = Shelf::default();
        shelf.arrange(kinds(&["hint", "track"]), &HashMap::new());
        shelf.measure(0, 90.0, 0.0);
        shelf.arrange(kinds(&["hint", "track", "track"]), &HashMap::new());
        assert_eq!(shelf.top(3), 90.0 + 61.0 * 2.0);
        shelf.arrange(vec![], &HashMap::new());
        assert_eq!((shelf.top(4), shelf.at(10.0)), (0.0, 0));
    }
}
