use crate::{core::Core, shelf, ui, words::tr};
use slint::{Model, ModelRc, VecModel};
use std::rc::Rc;

pub type Back = Box<dyn Fn(&mut Core)>;
type Act = Rc<dyn Fn(&mut Core, &str, &str)>;
const SPAN: i32 = 1_000_000;

#[derive(Clone, Default, PartialEq)]
pub struct Row {
    pub block: ui::Block,
    pub items: Vec<ui::Item>,
    pub tracks: Vec<ui::TrackItem>,
}

impl Row {
    pub fn new(kind: &str) -> Self {
        Self {
            block: ui::Block {
                kind: kind.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    pub fn title(mut self, title: impl AsRef<str>) -> Self {
        self.block.title = title.as_ref().into();
        self
    }

    pub fn detail(mut self, detail: impl AsRef<str>) -> Self {
        self.block.detail = detail.as_ref().into();
        self
    }

    pub fn value(mut self, value: impl AsRef<str>) -> Self {
        self.block.value = value.as_ref().into();
        self
    }

    pub fn key(mut self, key: impl AsRef<str>) -> Self {
        self.block.key = key.as_ref().into();
        self
    }

    pub fn icon(mut self, icon: &str) -> Self {
        self.block.icon = icon.into();
        self
    }

    pub fn on(mut self, on: bool) -> Self {
        self.block.on = on;
        self
    }

    pub fn act(mut self, action: i32) -> Self {
        self.block.action = action;
        self
    }

    pub fn items(mut self, items: Vec<ui::Item>) -> Self {
        self.items = items;
        self
    }

    fn block(&self) -> ui::Block {
        let mut block = self.block.clone();
        if !self.items.is_empty() {
            block.items = ModelRc::new(VecModel::from(self.items.clone()));
        }
        if !self.tracks.is_empty() {
            block.tracks = ModelRc::new(VecModel::from(self.tracks.clone()));
        }
        block
    }
}

#[derive(Default)]
pub struct Page {
    offset: i32,
    pub rows: Vec<Row>,
    acts: Vec<Act>,
    pub slim: bool,
}

impl Page {
    pub fn on(&mut self, act: impl Fn(&mut Core, &str, &str) + 'static) -> i32 {
        self.acts.push(Rc::new(act));
        self.offset + self.acts.len() as i32
    }

    pub fn tap(&mut self, act: impl Fn(&mut Core) + 'static) -> i32 {
        self.on(move |core, _, _| act(core))
    }

    pub fn add(&mut self, row: Row) {
        self.rows.push(row);
    }

    pub fn button(
        &mut self,
        label: &str,
        icon: &str,
        style: &str,
        act: impl Fn(&mut Core) + 'static,
    ) -> ui::Item {
        ui::Item {
            label: label.into(),
            icon: icon.into(),
            detail: style.into(),
            action: self.tap(act),
            ..Default::default()
        }
    }

    pub fn round(
        &mut self,
        label: &str,
        icon: &str,
        style: &str,
        act: impl Fn(&mut Core) + 'static,
    ) -> ui::Item {
        ui::Item {
            kind: "round".into(),
            ..self.button(label, icon, style, act)
        }
    }

    pub fn header(&mut self, title: &str, mut items: Vec<ui::Item>, back: Option<Back>) {
        let on = back.is_some();
        for item in items
            .iter_mut()
            .filter(|item| self.slim && !item.icon.is_empty())
        {
            item.kind = "round".into();
        }
        let action = back.map_or(0, |back| self.tap(move |core| back(core)));
        self.add(
            Row::new("header")
                .title(title)
                .detail(tr("common.back"))
                .on(on)
                .act(action)
                .items(items),
        );
    }

    pub fn heading(&mut self, title: &str, items: Vec<ui::Item>) {
        self.add(Row::new("heading").title(title).items(items));
    }

    pub fn hint(&mut self, text: impl AsRef<str>) {
        self.add(Row::new("hint").title(text));
    }

    pub fn text(&mut self, text: impl AsRef<str>) {
        self.add(Row::new("text").title(text));
    }

    pub fn buttons(&mut self, items: Vec<ui::Item>) {
        self.add(Row::new("buttons").items(items));
    }

    pub fn confirm(&mut self, items: Vec<ui::Item>) {
        self.add(Row::new("buttons").on(true).items(items));
    }

    pub fn menu(&mut self, label: &str, icon: &str, act: impl Fn(&mut Core) + 'static) {
        let action = self.tap(act);
        self.add(Row::new("menu").title(label).icon(icon).act(action));
    }

    pub fn empty(&mut self, icon: &str, text: &str, items: Vec<ui::Item>) {
        self.add(Row::new("empty").icon(icon).title(text).items(items));
    }
}

pub struct Surface {
    offset: i32,
    pub model: Rc<VecModel<ui::Block>>,
    rows: Vec<Row>,
    acts: Vec<Act>,
}

impl Surface {
    pub fn new(index: i32) -> Self {
        Self {
            offset: index * SPAN,
            model: Default::default(),
            rows: vec![],
            acts: vec![],
        }
    }

    pub fn page(&self) -> Page {
        Page {
            offset: self.offset,
            ..Default::default()
        }
    }

    pub fn show(&mut self, page: Page) {
        let Page { rows, acts, .. } = page;
        self.acts = acts;
        shelf::arrange(self.offset / SPAN, &rows);
        while self.rows.len() > rows.len() {
            self.rows.pop();
            self.model.remove(self.rows.len());
        }
        for (index, row) in rows.iter().enumerate() {
            if index >= self.rows.len() {
                self.model.push(row.block());
            } else if self.rows[index] != *row {
                self.model.set_row_data(index, row.block());
            }
        }
        self.rows = rows;
    }

    pub fn clear(&mut self) {
        self.rows.clear();
        self.acts.clear();
        self.model.set_vec(vec![]);
        shelf::arrange(self.offset / SPAN, &[]);
    }

    pub fn find(&self, id: i32) -> Option<Act> {
        let index = id.checked_sub(self.offset + 1)?;
        (0..SPAN).contains(&index).then_some(())?;
        self.acts.get(index as usize).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surfaces_update_only_changed_rows() {
        let mut surface = Surface::new(2);
        let page = |surface: &Surface, texts: &[&str]| {
            let mut page = surface.page();
            for text in texts {
                let item = page.button(text, "", "", |_| {});
                page.buttons(vec![item]);
            }
            page
        };
        let first = page(&surface, &["a", "b", "c"]);
        surface.show(first);
        let kept = surface.model.row_data(0).unwrap().items;
        let next = page(&surface, &["a", "x"]);
        surface.show(next);
        assert_eq!(surface.model.row_count(), 2);
        assert!(surface.model.row_data(0).unwrap().items == kept);
        let changed = surface.model.row_data(1).unwrap().items;
        assert_eq!(changed.row_data(0).unwrap().label, "x");
        let id = changed.row_data(0).unwrap().action;
        assert!(surface.find(id).is_some());
        assert!(surface.find(id + 1).is_none());
        assert!(Surface::new(3).find(id).is_none());
    }
}
