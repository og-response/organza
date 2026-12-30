//! The pages of a long list: their numbers side by side, with an arrow at each end.

use std::rc::Rc;

use organza::style::Display;
use organza::{AccessValue, Canvas, Color, Cursor, El, Key, Lasting, Local, NodeId, Role, Slot, Ui, canvas, div, text};

use crate::callback::Callback;
use crate::outline::move_focus;
use crate::select::chevron;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// How many places there are for a number or a gap.
const PLACES: usize = 7;
/// The least width and the height of a place.
const CELL: f32 = 32.;
/// The opacity of an arrow that has no more to go.
const SPENT: f32 = 0.35;

/// What stands in a place.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Page(usize),
    /// The pages that are left out.
    Gap,
    Nothing,
}

/// The places for the page `now` of `count`. The first and the last page are always there, and those beside `now`,
/// and the number of the places stays the same from page to page.
fn places(now: usize, count: usize) -> [Place; PLACES] {
    std::array::from_fn(|at| {
        if count <= PLACES {
            return if at < count { Place::Page(at) } else { Place::Nothing };
        }
        let (last, end) = (count - 1, PLACES - 1);
        match at {
            0 => Place::Page(0),
            _ if at == end => Place::Page(last),
            _ if now < 4 => {
                if at == end - 1 {
                    Place::Gap
                } else {
                    Place::Page(at)
                }
            }
            _ if now + 4 > last => {
                if at == 1 {
                    Place::Gap
                } else {
                    Place::Page(last - (end - at))
                }
            }
            1 => Place::Gap,
            _ if at == end - 1 => Place::Gap,
            _ => Place::Page(now + at - 3),
        }
    })
}

struct Pages {
    theme: Given<Theme>,
    count: Given<usize>,
    page: Value<usize>,
    cells: [Slot; PLACES],
    /// The marks of the arrows to the page before and the one after.
    arrows: [Slot; 2],
    on_change: Callback<usize>,
}

/// The fill and the ink of a page.
fn look(theme: &Theme, is_now: bool) -> (Color, Color) {
    if is_now { (theme.accent, theme.on_accent) } else { (Color::TRANSPARENT, theme.text) }
}

/// What stands in a place, as words.
fn words(place: Place) -> String {
    match place {
        Place::Page(page) => (page + 1).to_string(),
        Place::Gap => "…".to_string(),
        Place::Nothing => String::new(),
    }
}

impl Pages {
    /// The last page.
    fn last(&self) -> usize {
        self.count.get().saturating_sub(1)
    }

    /// The page that shows, which is one of those there are.
    fn now(&self) -> usize {
        self.page.get().min(self.last())
    }

    fn places(&self) -> [Place; PLACES] {
        places(self.now(), *self.count.get())
    }

    /// The node that shows the page now.
    fn cell(&self) -> Option<NodeId> {
        let at = self.places().iter().position(|&place| place == Place::Page(self.now()))?;
        self.cells[at].get()
    }

    /// Whether one of the pages has the focus.
    fn has_focus(&self, ui: &Ui) -> bool {
        ui.focused().is_some_and(|focused| self.cells.iter().any(|cell| cell.get() == Some(focused)))
    }

    fn draw(&self, ui: &mut Ui) {
        let (now, theme) = (self.now(), self.theme.get());
        let had_focus = self.has_focus(ui);
        for (cell, place) in self.cells.iter().zip(self.places()) {
            let Some(cell) = cell.get() else { continue };
            let is_now = place == Place::Page(now);
            let (fill, ink) = look(&theme, is_now);
            if let Some(&label) = ui.children(cell).first() {
                ui.set_text(label, &words(place));
                ui.set_text_color(label, ink);
            }
            ui.set_bg(cell, fill);
            ui.set_hover(cell, |r| r.bg = Some(if is_now { theme.accent } else { theme.hover }));
            ui.set_style(cell, |s| s.display = if place == Place::Nothing { Display::None } else { Display::Flex });
            ui.set_disabled(cell, place == Place::Gap);
            ui.set_tab_index(cell, if is_now { 0 } else { -1 });
            ui.set_access(cell, |a| (a.value, a.hidden) = (AccessValue::Toggled(is_now), place == Place::Gap));
        }
        show_spent(ui, &self.arrows, [now == 0, now == self.last()]);
        // The page that had it may stand in another place now.
        if let Some(cell) = self.cell().filter(|_| had_focus) {
            move_focus(ui, cell);
        }
    }

    /// Goes to `page` for the user, who gets the focus there.
    fn go(&self, ui: &mut Ui, page: usize) {
        let other = self.page.put(page);
        self.draw(ui);
        if let Some(cell) = self.cell() {
            move_focus(ui, cell);
        }
        if other {
            self.page.tell(ui, &self.on_change, page);
        }
    }

    fn press(&self, ui: &mut Ui, at: usize) {
        if let Place::Page(page) = self.places()[at] {
            self.go(ui, page);
        }
    }

    /// Goes to the page before or to the one after, if there is one.
    fn turn(&self, ui: &mut Ui, forward: bool) {
        let now = self.now();
        self.go(ui, if forward { (now + 1).min(self.last()) } else { now.saturating_sub(1) });
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        if key.modifiers() != Default::default() || !self.has_focus(ui) {
            return false;
        }
        match key.name.as_str() {
            "left" => self.turn(ui, false),
            "right" => self.turn(ui, true),
            "home" => self.go(ui, 0),
            "end" => self.go(ui, self.last()),
            _ => return false,
        }
        true
    }
}

/// Draws the arrows of [`Theme::turn_arrow`] back and forward as `spent`, or as ones that go somewhere.
pub(crate) fn show_spent(ui: &mut Ui, arrows: &[Slot; 2], spent: [bool; 2]) {
    for (arrow, spent) in arrows.iter().zip(spent) {
        if let Some(arrow) = arrow.get() {
            ui.set_opacity(arrow, if spent { SPENT } else { 1. });
        }
    }
}

impl Lasting for Pages {
    fn fits(&self, next: &Self) -> bool {
        self.page.fits(&next.page)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.theme.take(&next.theme);
        self.count.take(&next.count);
        self.page.go_on(ui, self, &next.page, false);
        // The user may have gone to another page than the one that is described.
        self.draw(ui);
    }
}

impl Show<usize> for Pages {
    fn show(&self, ui: &mut Ui, _: usize) {
        self.draw(ui);
    }
}

impl Theme {
    /// The numbers of `count` pages side by side, with the one that shows
    /// marked and an arrow at each end. `page` counts from 0. A press on a
    /// number or an arrow goes there and calls `on_change` with the page. Of
    /// more than seven pages it shows the first, the last and those beside the
    /// one that shows, and it keeps its places while the user goes from page to
    /// page. Tab stops at the page that shows, and Left, Right, Home and End go
    /// to another. A `page` past the end counts as the last one. Give it an
    /// `access_label`, such as "Pages", and a [`Value`] to read and set the page from outside.
    pub fn pagination(
        &self,
        page: impl Into<Value<usize>>,
        count: usize,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let pages = Rc::new(Pages {
            theme: Given::new(self.clone()),
            count: Given::new(count),
            page: page.into(),
            cells: Default::default(),
            arrows: Default::default(),
            on_change: Callback::new(on_change),
        });
        pages.page.shown_by(&pages);
        let (now, last) = (pages.now(), pages.last());
        let pages = Local::of(&pages);
        let held = pages.get();
        let cells = held.places().into_iter().enumerate().map(|(at, place)| {
            let (press, is_now) = (pages.clone(), place == Place::Page(now));
            let (fill, ink) = look(self, is_now);
            let label = text(words(place)).tabular_numbers().text_size(self.text_size).text_color(ink);
            self.page_box()
                .slot(&held.cells[at])
                .role(Role::RadioButton)
                .access_value(AccessValue::Toggled(is_now))
                .focusable()
                .tab_index(if is_now { 0 } else { -1 })
                .bg(fill)
                .hover_bg(if is_now { self.accent } else { self.hover })
                .focus_ring(self.focus, 2., 0.)
                .when(place == Place::Gap, |cell| cell.disabled(true).access_hidden())
                .when(place == Place::Nothing, El::hidden)
                .child(label)
                .on_click(move |ui, _| press.get().press(ui, at))
        });
        let arrow = |forward: bool, spent: bool| {
            let turn = pages.clone();
            let arrow = self.turn_arrow(&held.arrows[usize::from(forward)], forward, spent);
            arrow.on_click(move |ui, _| turn.get().turn(ui, forward))
        };
        let keys = pages.clone();
        div()
            .local(&pages)
            .role(Role::RadioGroup)
            .flex_row()
            .flex_shrink_0()
            .gap(4.)
            .disabled_opacity(DISABLED)
            .child(arrow(false, now == 0))
            .children(cells)
            .child(arrow(true, now == last))
            .on_key(move |ui, _, key| keys.get().key(ui, key))
    }

    /// An arrow to the page before, or `forward`, with its mark in `slot`. One that is `spent` has no more to go. A
    /// screen reader goes to the pages themselves.
    pub(crate) fn turn_arrow(&self, slot: &Slot, forward: bool, spent: bool) -> El {
        let ink = self.text;
        let mark = canvas(move |c: &mut Canvas| chevron(c, ink))
            .slot(slot)
            .w(10.)
            .h(6.)
            .rotate(if forward { -90. } else { 90. })
            .opacity(if spent { SPENT } else { 1. });
        self.page_box().access_hidden().hover_bg(self.hover).child(mark)
    }

    /// The box of a number or an arrow.
    fn page_box(&self) -> El {
        div()
            .cursor(Cursor::Pointer)
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .min_w(CELL)
            .h(CELL)
            .px(4.)
            .rounded(self.radius)
    }
}

#[cfg(test)]
mod tests {
    use organza::{NodeId, Role, Ui, View, div};

    use super::*;
    use crate::test_support::*;

    fn shown(now: usize, count: usize) -> String {
        places(now, count).map(words).join(" ").trim_end().to_string()
    }

    #[test]
    fn the_first_the_last_and_the_neighbours_of_the_page_are_always_there() {
        assert_eq!(shown(0, 0), "");
        assert_eq!(shown(0, 1), "1");
        assert_eq!(shown(3, 7), "1 2 3 4 5 6 7");
        assert_eq!(shown(0, 20), "1 2 3 4 5 … 20");
        assert_eq!(shown(3, 20), "1 2 3 4 5 … 20");
        assert_eq!(shown(4, 20), "1 … 4 5 6 … 20");
        assert_eq!(shown(15, 20), "1 … 15 16 17 … 20");
        assert_eq!(shown(16, 20), "1 … 16 17 18 19 20");
        assert_eq!(shown(19, 20), "1 … 16 17 18 19 20");
        for count in 8..30 {
            for now in 0..count {
                let places = places(now, count);
                for page in [0, now.saturating_sub(1), now, (now + 1).min(count - 1), count - 1] {
                    assert!(places.contains(&Place::Page(page)), "{page} of {count} at {now}: {places:?}");
                }
                let pages: Vec<_> =
                    places.iter().filter_map(|p| if let Place::Page(p) = p { Some(p) } else { None }).collect();
                assert!(pages.is_sorted_by(|a, b| a < b), "{places:?}");
                assert!(!places.contains(&Place::Nothing));
            }
        }
    }

    /// The place `at` of a pager that is `root`: the arrow back is the first child.
    fn place(ui: &Ui, root: NodeId, at: usize) -> NodeId {
        child(ui, root, at + 1)
    }

    fn row(ui: &Ui, root: NodeId) -> String {
        let label = |at| ui.text(child(ui, place(ui, root, at), 0)).unwrap_or_default().to_string();
        (0..PLACES).map(label).collect::<Vec<_>>().join(" ").trim_end().to_string()
    }

    #[test]
    fn a_press_on_a_number_or_an_arrow_goes_there_and_a_gap_does_nothing() {
        let (theme, log) = (Theme::light(), Log::default());
        let mut ui = ui_with(theme.pagination(0, 20, logging(&log)));
        let root = widget(&ui);
        for at in [4, 5, 1] {
            let node = place(&ui, root, at);
            click_on(&mut ui, node);
        }
        // The fifth page, then two gaps.
        assert_eq!((log.borrow().clone(), row(&ui, root).as_str()), (vec![4], "1 … 4 5 6 … 20"));
        assert!(filled_with(&ui, place(&ui, root, 3), theme.accent));
        let (back, on) = (child(&ui, root, 0), child(&ui, root, PLACES + 1));
        click_on(&mut ui, on);
        click_on(&mut ui, back);
        click_on(&mut ui, back);
        assert_eq!(*log.borrow(), [4, 5, 4, 3]);
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn the_arrows_stop_at_the_ends() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().pagination(0, 2, logging(&log)));
        let (back, on) = (child(&ui, widget(&ui), 0), child(&ui, widget(&ui), PLACES + 1));
        let opacity = |ui: &Ui| [back, on].map(|arrow| ui.paint(child(ui, arrow, 0)).unwrap().opacity);
        assert_eq!(opacity(&ui), [SPENT, 1.]);
        click_on(&mut ui, back);
        click_on(&mut ui, on);
        click_on(&mut ui, on);
        assert_eq!((log.borrow().clone(), opacity(&ui)), (vec![1], [1., SPENT]));
    }

    #[test]
    fn the_focus_follows_the_page_to_its_place() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().pagination(2, 20, logging(&log)));
        let root = widget(&ui);
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(place(&ui, root, 2)));
        for (name, at) in [("right", 3), ("right", 3), ("right", 3), ("end", 6), ("left", 5), ("home", 0)] {
            assert!(key(&mut ui, name));
            assert_eq!(ui.focused(), Some(place(&ui, root, at)), "{name}");
            assert!(focus_drawn(&ui, Theme::light().focus));
        }
        assert_eq!(*log.borrow(), [3, 4, 5, 19, 18, 0]);
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(place(&ui, root, 0)), "it is one stop");
    }

    #[test]
    fn a_screen_reader_hears_the_pages_and_not_the_gaps_and_arrows() {
        let ui = ui_with(Theme::light().pagination(9, 20, |_, _| {}));
        let heard: Vec<_> = ui.access_tree().into_iter().skip(1).map(|n| (n.role, n.label, n.value)).collect();
        let wanted = ["1", "9", "10", "11", "20"]
            .map(|page| (Role::RadioButton, page.to_string(), AccessValue::Toggled(page == "10")));
        assert_eq!(heard, wanted);
    }

    #[test]
    fn a_value_past_the_end_shows_the_last_page_and_a_view_may_have_fewer_pages() {
        let page = Value::new(30);
        let mut ui = ui_with(Theme::light().pagination(&page, 20, |_, _| {}));
        let root = widget(&ui);
        assert_eq!(row(&ui, root), "1 … 16 17 18 19 20");
        page.set(&mut ui, 1);
        assert_eq!(row(&ui, root), "1 2 3 4 5 … 20");

        let view = View::new(20, |count: &usize, _: &View<usize>| {
            div().child(Theme::light().pagination(0, *count, |_, _| {}))
        });
        let mut ui = ui_with(view.el());
        let root = child(&ui, widget(&ui), 0);
        ui.focus(place(&ui, root, 0));
        key(&mut ui, "end");
        view.update(&mut ui, |count| *count = 3);
        ui.prepare();
        assert_eq!(row(&ui, root), "1 2 3");
        assert!(filled_with(&ui, place(&ui, root, 2), Theme::light().accent));
    }
}
