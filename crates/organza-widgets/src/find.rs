//! Finding names by a few letters, and the list of those found: what the
//! combobox and the command palette share.

use std::cell::RefCell;
use std::rc::Rc;

use organza::{
    Anchor, AnchorAlign, Canvas, Color, El, Key, NodeId, Overlay, PressEvent, Role, Slot, Ui, canvas, div, point, text,
};

use crate::Theme;
use crate::rows::{self, Listed, Listing, Rows};
use crate::toggle::check_mark;

/// The height of a row.
pub(crate) const ROW: f32 = 32.;
/// The space around the rows.
pub(crate) const INSET: f32 = 4.;
/// The side of the check mark.
const MARK: f32 = 14.;
/// The most rows in view of a list under a field.
const MOST: f32 = 8.;

/// A name to find, with what stands at its right.
pub(crate) struct Name {
    pub text: String,
    /// The name in small letters.
    small: String,
    pub key: String,
    pub danger: bool,
}

impl Name {
    pub fn new(text: &str) -> Name {
        Name { text: text.to_string(), small: text.to_lowercase(), key: String::new(), danger: false }
    }

    /// How well the name fits `words`, which are in small letters: 0 for the best.
    /// None when one of them is not in it.
    fn rank(&self, words: &[&str]) -> Option<u8> {
        let mut worst = 0;
        for word in words {
            let at = self.small.find(word)?;
            let starts = |at: usize| !self.small[..at].ends_with(char::is_alphanumeric);
            worst = worst.max(match at {
                0 => 0,
                at if starts(at) => 1,
                // A later place may start a word.
                _ if self.small.match_indices(word).any(|(at, _)| starts(at)) => 1,
                _ => 2,
            });
        }
        Some(worst)
    }
}

/// The names that `query` finds, the best first and else in their order. An empty one finds all.
fn search(names: &[Name], query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut found: Vec<(u8, usize)> =
        names.iter().enumerate().filter_map(|(i, name)| Some((name.rank(&words)?, i))).collect();
    found.sort_unstable();
    found.into_iter().map(|(_, i)| i).collect()
}

/// The parts of a row.
pub(crate) struct Parts {
    title: Slot,
    key: Slot,
    mark: Slot,
}

/// What runs with the place of the name that is taken.
type Take = Box<dyn Fn(&mut Ui, usize)>;

/// A list of the names found, of which the one that Enter takes is filled.
pub(crate) struct Found {
    theme: Theme,
    names: Rc<[Name]>,
    hits: RefCell<Vec<usize>>,
    rows: Rows<Parts>,
    /// The names with a check mark. None for a list that has no room for marks.
    marked: Option<RefCell<Vec<usize>>>,
    /// What a screen reader says as the filled row changes: the focus stays in the field.
    said: Slot,
    take: Take,
}

impl Listed for Found {
    type Parts = Parts;

    fn rows(&self) -> &Rows<Parts> {
        &self.rows
    }

    fn make(&self) -> (El, Parts) {
        let parts = Parts { title: Slot::default(), key: Slot::default(), mark: Slot::default() };
        let ink = self.theme.text;
        let row = div()
            .flex_row()
            .items_center()
            .gap(12.)
            .px(8.)
            .child(rows::label(&self.theme, &parts.title).flex_1())
            .when(self.marked.is_some(), |row| {
                let mark = canvas(move |c: &mut Canvas| check_mark(c, ink)).slot(&parts.mark);
                row.child(mark.flex_shrink_0().size(MARK))
            })
            .when(self.names.iter().any(|name| !name.key.is_empty()), |row| {
                row.child(rows::label(&self.theme, &parts.key).flex_shrink_0().text_color(self.theme.muted))
            });
        (row, parts)
    }

    fn fill(&self, ui: &mut Ui, parts: &Parts, index: usize) {
        let Some(&hit) = self.hits.borrow().get(index) else { return };
        let name = &self.names[hit];
        if let Some(title) = parts.title.get() {
            ui.set_text(title, &name.text);
            ui.set_text_color(title, if name.danger { self.theme.danger } else { self.theme.text });
        }
        if let Some(key) = parts.key.get() {
            ui.set_text(key, &name.key);
        }
        if let Some(mark) = parts.mark.get() {
            let marked = self.marked.as_ref().is_some_and(|marked| marked.borrow().contains(&hit));
            ui.set_opacity(mark, if marked { 1. } else { 0. });
        }
    }

    fn press(self: &Rc<Self>, ui: &mut Ui, index: usize, _: PressEvent) {
        self.take_row(ui, index);
    }
}

impl Found {
    /// All of `names`, with the row of `marked` filled, or the first one. `take` runs with the
    /// one that is taken. The list keeps `take`, so it must not keep the list.
    pub fn new(
        theme: &Theme,
        names: Rc<[Name]>,
        marked: Option<usize>,
        take: impl Fn(&mut Ui, usize) + 'static,
    ) -> Rc<Found> {
        let marked = marked.filter(|&marked| marked < names.len());
        Found::with_marks(theme, names, marked.map(|marked| vec![marked]), take)
    }

    /// The same with a check mark at each of `marked`, and the row of the first one filled.
    pub fn with_marks(
        theme: &Theme,
        names: Rc<[Name]>,
        marked: Option<Vec<usize>>,
        take: impl Fn(&mut Ui, usize) + 'static,
    ) -> Rc<Found> {
        let at = marked.as_ref().and_then(|marked| marked.first()).map_or(0, |&at| at);
        let hits: Vec<usize> = (0..names.len()).collect();
        let rows =
            Rows::new(theme, theme.row_height(ROW), INSET, Listing::new(hits.len(), (!hits.is_empty()).then_some(at)));
        Rc::new(Found {
            theme: theme.clone(),
            hits: RefCell::new(hits),
            names,
            rows,
            marked: marked.map(RefCell::new),
            said: Slot::default(),
            take: Box::new(take),
        })
    }

    /// The rows, with a thumb, and the words for a screen reader.
    pub fn el(self: &Rc<Self>) -> El {
        let said = text("").slot(&self.said).role(Role::Status).access_label("").absolute().size(1.).opacity(0.);
        let list = self.clone();
        let view = rows::view(&**self, move || list.clone());
        self.theme.thumbed(&self.rows.view, view).relative().child(said)
    }

    /// How high the list is with all that it has found.
    pub fn height(&self) -> f32 {
        self.hits.borrow().len() as f32 * self.theme.row_height(ROW) + 2. * INSET
    }

    /// The height of the panel around the list under a field, with its border.
    fn panel_height(&self) -> f32 {
        self.height().min(MOST * self.theme.row_height(ROW)) + 2.
    }

    /// Opens the list under the box `root` of a field, as wide as that. The field keeps the focus: `back`
    /// gives it that again after a press on the list. Returns the panel around it.
    pub fn drop_under(self: &Rc<Self>, ui: &mut Ui, root: NodeId, back: impl Fn(&mut Ui) + 'static) -> NodeId {
        let panel = div()
            .flex_col()
            .h(self.panel_height())
            .bg(self.theme.surface)
            .border(1.)
            .border_color(self.theme.border)
            .rounded(self.theme.radius)
            .shadow(Color::BLACK.opacity(0.2), point(0., 4.), 16., 0.)
            .on_press(move |ui, _, _| {
                back(ui);
                true
            })
            .child(self.el().flex_1().min_h_0());
        let anchor = Anchor { node: root, gap: 4., align: AnchorAlign::Start, match_width: true };
        ui.open_overlay(panel, Overlay { modal: false, on_dismiss: None, owner: Some(root), anchor: Some(anchor) })
    }

    /// Finds what fits `query`, in a list that [`Found::drop_under`] has opened in `panel`.
    pub fn find_in(self: &Rc<Self>, ui: &mut Ui, panel: NodeId, query: &str) {
        self.find(ui, query);
        let height = self.panel_height();
        ui.set_style(panel, |s| s.size.height = organza::style::Dimension::Length(height));
    }

    /// Has a check mark at each of `marked`, and fills the row of the name `at` when there is one.
    pub fn mark(self: &Rc<Self>, ui: &mut Ui, marked: Vec<usize>, at: Option<usize>) {
        if let Some(marks) = &self.marked {
            marks.replace(marked);
        }
        let (count, row) = {
            let hits = self.hits.borrow();
            (hits.len(), at.and_then(|at| hits.iter().position(|&hit| hit == at)))
        };
        rows::reset(self, ui, count, row.or(self.rows.at()));
        if row.is_some() {
            rows::choose(self, ui, row);
            self.say(ui);
        }
    }

    /// Finds the names that fit `query` and fills the best one.
    pub fn find(self: &Rc<Self>, ui: &mut Ui, query: &str) {
        let hits = search(&self.names, query);
        let count = hits.len();
        *self.hits.borrow_mut() = hits;
        rows::reset(self, ui, count, Some(0));
        if count > 0 {
            rows::choose(self, ui, Some(0));
        }
        self.say(ui);
    }

    /// Scrolls the filled row into view, when the list has just opened.
    pub fn reveal(self: &Rc<Self>, ui: &mut Ui) {
        rows::update(self, ui);
        rows::choose(self, ui, self.rows.at());
        self.say(ui);
    }

    /// Down, Up, Page Down and Page Up fill another row, past an end the other one, and Enter takes the filled one.
    /// The other keys belong to the field.
    pub fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        let count = self.hits.borrow().len();
        let at = self.rows.at();
        match key.name.as_str() {
            "enter" => match at {
                Some(at) => self.take_row(ui, at),
                None => return false,
            },
            "down" | "up" | "pagedown" | "pageup" => {
                let round = match (key.name.as_str(), at) {
                    ("down", Some(at)) if at + 1 == count => Some(0),
                    ("up", Some(0)) => Some(count - 1),
                    _ => self.rows.step(key),
                };
                if let Some(to) = round {
                    rows::choose(self, ui, Some(to));
                    self.say(ui);
                }
            }
            _ => return false,
        }
        true
    }

    fn take_row(&self, ui: &mut Ui, row: usize) {
        let hit = self.hits.borrow().get(row).copied();
        if let Some(hit) = hit {
            (self.take)(ui, hit);
        }
    }

    fn say(&self, ui: &mut Ui) {
        let hits = self.hits.borrow();
        let words =
            self.rows.at().and_then(|at| hits.get(at)).map_or(String::new(), |&hit| self.names[hit].text.clone());
        if let Some(said) = self.said.get() {
            ui.set_access(said, |a| a.label = Some(words));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(names: &[&str], query: &str) -> Vec<String> {
        let names: Vec<Name> = names.iter().map(|name| Name::new(name)).collect();
        search(&names, query).into_iter().map(|i| names[i].text.clone()).collect()
    }

    #[test]
    fn a_name_that_starts_with_the_letters_comes_before_one_that_only_holds_them() {
        let names = ["Reopen", "Never", "Open file", "File: open"];
        assert_eq!(found(&names, "open"), ["Open file", "File: open", "Reopen"]);
    }

    #[test]
    fn the_words_may_stand_in_any_order_and_all_must_be_there() {
        let names = ["Open file", "Open folder", "Close file"];
        assert_eq!(found(&names, "FILE op"), ["Open file"]);
        assert_eq!(found(&names, "  "), names, "nothing typed finds all in their order");
        assert!(found(&names, "print").is_empty());
    }

    #[test]
    fn letters_of_other_alphabets_are_found_whatever_their_case() {
        assert_eq!(found(&["Москва", "Омск", "Čačak"], "мос"), ["Москва"]);
        assert_eq!(found(&["Москва", "Омск", "Čačak"], "ČA"), ["Čačak"]);
    }
}
