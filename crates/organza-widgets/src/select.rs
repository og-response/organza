//! Select menus: a field that shows the chosen option and opens a menu of the
//! options.

use std::cell::Cell;
use std::rc::Rc;

use organza::style::Display;
use organza::{
    AccessValue, Anchor, AnchorAlign, Canvas, Color, Cursor, El, Key, Lasting, Local, NodeId, Overlay, Role, Slot, Ui,
    canvas, div, point, text,
};

use crate::callback::Callback;
use crate::outline::{move_focus, outlined};
use crate::theme::DISABLED;
use crate::toggle::check_mark;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The field's width. The menu is as wide.
const FIELD_WIDTH: f32 = 180.;
/// The height of one option, whatever the menu's height.
const ROW: f32 = 32.;
/// The side of the check mark at the right of the chosen option.
const MARK: f32 = 14.;
/// The least space between an option and the check mark.
const MARK_GAP: f32 = 8.;
/// The gap between the field and its menu.
const GAP: f32 = 4.;
/// The least space between the label and the arrow of a field.
const LABEL_ARROW_GAP: f32 = 8.;

/// The state a select's field and menu share.
struct Select {
    theme: Given<Theme>,
    options: Given<Vec<String>>,
    chosen: Value<usize>,
    label: Slot,
    /// The option that has the focus in an open menu.
    row: Cell<usize>,
    open: Cell<Option<NodeId>>,
    on_change: Callback<usize>,
}

impl Select {
    /// Opens the menu under `field`, anchored to it, unless one is open
    /// already or there are no options. The chosen option is focused and in
    /// view, or the first one when `chosen` is past the end.
    fn open_menu(self: &Rc<Self>, ui: &mut Ui, field: NodeId) {
        if self.options.get().is_empty() || self.open.get().is_some_and(|m| ui.is_live(m)) {
            return;
        }
        let anchor = Anchor { node: field, gap: GAP, align: AnchorAlign::Start, match_width: true };
        let overlay = Overlay {
            modal: true,
            on_dismiss: Some(Box::new(|ui: &mut Ui, id: NodeId| ui.close_overlay(id))),
            owner: Some(field),
            anchor: Some(anchor),
        };
        let menu = ui.open_overlay(self.menu(), overlay);
        self.open.set(Some(menu));
        ui.layout();
        let index = if self.chosen.get() < self.options.get().len() { self.chosen.get() } else { 0 };
        self.row.set(index);
        if let Some(&row) = ui.children(menu).get(index) {
            move_focus(ui, row);
            ui.reveal(row);
        }
    }

    /// Closes `menu`, then shows option `index` and calls `on_change` if it is
    /// a different one.
    fn choose(&self, ui: &mut Ui, index: usize, menu: NodeId) {
        ui.close_overlay(menu);
        self.open.set(None);
        if self.chosen.put(index) {
            self.show(ui, index);
            self.chosen.tell(ui, &self.on_change, index);
        }
    }

    /// Gives the focus back to the option that had it, after a press on the menu itself.
    fn refocus(&self, ui: &mut Ui, menu: NodeId) {
        if let Some(&row) = ui.children(menu).get(self.row.get()) {
            ui.focus_visible(row);
        }
    }

    /// The menu: a scrolling column of options. The overlay sets its place and
    /// its width, at least the field's and at most the window's less a margin.
    fn menu(self: &Rc<Self>) -> El {
        let rows: Vec<El> = self.options.get().iter().enumerate().map(|(i, o)| self.option(i, o)).collect();
        let (keys, press) = (self.clone(), self.clone());
        div()
            .role(Role::Menu)
            .overflow_y_scroll()
            .flex_col()
            .p(4.)
            .bg(self.theme.get().surface)
            .border(1.)
            .border_color(self.theme.get().border)
            .rounded(self.theme.get().radius)
            .shadow(Color::BLACK.opacity(0.2), point(0., 4.), 16., 0.)
            .on_key(move |ui, menu, key| keys.menu_key(ui, menu, key))
            .on_click(move |ui, menu| press.refocus(ui, menu))
            .children(rows)
    }

    /// One option of the menu: one line, cut before the room for the check mark,
    /// which the chosen one has. A press or Enter chooses it.
    fn option(self: &Rc<Self>, index: usize, label: &str) -> El {
        let shared = self.clone();
        let chosen = index == self.chosen.get();
        let ink = self.theme.get().text;
        let mark = canvas(move |c: &mut Canvas| check_mark(c, ink)).size_full().when(!chosen, |c| c.hidden());
        let row = div()
            .role(Role::MenuItem)
            .access_value(AccessValue::Toggled(chosen))
            .focusable()
            .cursor(Cursor::Pointer)
            .flex()
            .flex_shrink_0()
            .w_full()
            .h(self.theme.get().row_height(ROW))
            .px(10.)
            .gap(MARK_GAP)
            .items_center()
            .overflow_hidden()
            .rounded(self.theme.get().radius)
            .hover_bg(self.theme.get().hover)
            .active_bg(self.theme.get().pressed)
            .child(
                text(label)
                    .whitespace_nowrap()
                    .truncate()
                    .flex_1()
                    .min_w_0()
                    .text_size(self.theme.get().text_size)
                    .text_color(self.theme.get().text),
            )
            .child(div().flex_shrink_0().size(MARK).child(mark))
            .on_click(move |ui, id| {
                if let Some(menu) = ui.parent(id) {
                    shared.choose(ui, index, menu);
                }
            });
        outlined(row, self.theme.get().focus)
    }

    /// The keys of an open menu. Down, Up, Home and End move the focus to
    /// another option, and a letter or digit moves it to the next option that
    /// starts with it, wrapping round. Each of these is used, and the focus
    /// stays at an end. Other keys are not used.
    fn menu_key(&self, ui: &mut Ui, menu: NodeId, key: &Key) -> bool {
        let rows = ui.children(menu);
        let Some(at) = ui.focused().and_then(|f| rows.iter().position(|&r| r == f)) else { return false };
        let last = rows.len().saturating_sub(1);
        let to = match key.name.as_str() {
            "down" => (at + 1).min(last),
            "up" => at.saturating_sub(1),
            "home" => 0,
            "end" => last,
            name if is_letter_or_digit(name) => self.next_starting_with(name, at).unwrap_or(at),
            _ => return false,
        };
        self.row.set(to);
        ui.focus_visible(rows[to]);
        true
    }

    /// The index of the next option after `after` that starts with `key`, not
    /// counting case, wrapping round to `after` itself at most.
    fn next_starting_with(&self, key: &str, after: usize) -> Option<usize> {
        let n = self.options.get().len();
        let want = key.to_lowercase();
        (1..=n).map(|step| (after + step) % n).find(|&i| self.options.get()[i].to_lowercase().starts_with(&want))
    }
}

impl Lasting for Select {
    fn fits(&self, next: &Self) -> bool {
        self.chosen.fits(&next.chosen)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.theme.take(&next.theme);
        let anew = self.options.go_on(&next.options);
        if anew && let Some(menu) = self.open.take() {
            // Its rows are those of the old options.
            ui.close_overlay(menu);
        }
        self.chosen.go_on(ui, self, &next.chosen, anew);
    }
}

impl Show<usize> for Select {
    /// Shows option `index` in the field, and marks it in the menu when that is open.
    fn show(&self, ui: &mut Ui, index: usize) {
        if let Some(label) = self.label.get() {
            ui.set_text(label, self.options.get().get(index).map_or("", String::as_str));
        }
        let Some(menu) = self.open.get().filter(|&menu| ui.is_live(menu)) else { return };
        for (i, row) in ui.children(menu).into_iter().enumerate() {
            let mark = ui.children(row).last().and_then(|&room| ui.children(room).first().copied());
            if let Some(mark) = mark {
                ui.set_style(mark, |s| s.display = if i == index { Display::Block } else { Display::None });
            }
            ui.set_access(row, |a| a.value = AccessValue::Toggled(i == index));
        }
    }
}

/// Whether `name` is one letter or digit, the name of such a key.
fn is_letter_or_digit(name: &str) -> bool {
    let mut chars = name.chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if c.is_alphanumeric())
}

/// A chevron that points down, drawn in the canvas it fills.
pub(crate) fn chevron(c: &mut Canvas, color: Color) {
    let (w, h) = (c.size.w, c.size.h);
    c.polyline(&[point(0., h * 0.2), point(w * 0.5, h * 0.8), point(w, h * 0.2)], 1.5, color);
}

impl Theme {
    /// A menu of `options` with the option `chosen` shown. A press, Enter,
    /// Space or Down opens the menu with the chosen option focused, which has a
    /// check mark. A key that opens the menu shows the focus, and a press does not. In the
    /// menu, Down, Up, Home and End move the focus, and a letter or digit moves
    /// it to the next option that starts with it. Choosing an option closes
    /// the menu, shows the option and calls `on_change` with its index when it
    /// is a different one; a choice made inside `on_change` is shown but does
    /// not call it again. Escape or a press outside closes it with no change.
    /// A `chosen` past the end shows an empty label, and with no options
    /// nothing opens. Give it a [`Value`] to read and set the choice from outside.
    pub fn select(
        &self,
        options: &[&str],
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let held = chosen.into();
        let chosen = held.get();
        let shown = options.get(chosen).copied().unwrap_or("");
        let state = Rc::new(Select {
            theme: Given::new(self.clone()),
            options: Given::new(options.iter().map(|o| o.to_string()).collect()),
            chosen: held,
            label: Slot::default(),
            row: Cell::new(0),
            open: Cell::new(None),
            on_change: Callback::new(on_change),
        });
        state.chosen.shown_by(&state);
        let label = text(shown)
            .whitespace_nowrap()
            .truncate()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_size(self.text_size)
            .text_color(self.text)
            .slot(&state.label);
        let ink = self.muted;
        let state = Local::of(&state);
        let (click, key) = (state.clone(), state.clone());
        div()
            .local(&state)
            .role(Role::PopUpButton)
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_row()
            .items_center()
            .justify_between()
            .gap(LABEL_ARROW_GAP)
            .min_w_0()
            .w(FIELD_WIDTH)
            .h(self.control_height())
            .min_h(self.control_height())
            .px(self.field_room())
            .rounded(self.round())
            .bg(self.resting()[0])
            .border(1.)
            .border_color(self.edge())
            .hover_border_color(self.edge_over())
            .invalid_border_color(self.danger)
            .focus_ring(self.focus, 2., 0.)
            .disabled_opacity(DISABLED)
            .child(label)
            .child(canvas(move |c: &mut Canvas| chevron(c, ink)).flex_shrink_0().w(10.).h(6.))
            .on_click(move |ui, id| click.get().open_menu(ui, id))
            .on_key(move |ui, id, k| {
                if k.name == "down" {
                    key.get().open_menu(ui, id);
                    true
                } else {
                    false
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use organza::{Ui, point};

    use crate::Theme;
    use crate::test_support::*;

    const OPTIONS: [&str; 3] = ["Small", "Medium", "Large"];

    type Log = Rc<RefCell<Vec<usize>>>;

    fn logging(log: &Log) -> impl FnMut(&mut Ui, usize) + 'static {
        let log = log.clone();
        move |_, i| log.borrow_mut().push(i)
    }

    fn label_of(ui: &Ui) -> String {
        ui.text(child(ui, widget(ui), 0)).unwrap_or_default().to_string()
    }

    fn open_menu(ui: &Ui) -> Option<organza::NodeId> {
        ui.overlays().first().copied()
    }

    #[test]
    fn a_press_enter_space_or_down_opens_the_menu_once_and_escape_closes_it() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 0, logging(&log)));
        let t = widget(&ui);
        click_on(&mut ui, t);
        assert_eq!(ui.overlays().len(), 1);
        assert!(key(&mut ui, "escape"));
        assert!(ui.overlays().is_empty());
        for name in ["enter", "space", "down"] {
            ui.focus(widget(&ui));
            key(&mut ui, name);
            assert_eq!(ui.overlays().len(), 1, "{name} opens the menu");
            key(&mut ui, "escape");
            assert!(ui.overlays().is_empty());
        }
        assert!(log.borrow().is_empty(), "escape never changes the choice");
    }

    #[test]
    fn choosing_an_option_closes_the_menu_shows_it_and_calls_on_change_with_its_index() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 0, logging(&log)));
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        let t = child(&ui, menu, 2);
        click_on(&mut ui, t);
        assert_eq!(*log.borrow(), vec![2]);
        assert!(ui.overlays().is_empty());
        assert_eq!(label_of(&ui), "Large");
    }

    #[test]
    fn choosing_the_chosen_option_calls_nothing() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 1, logging(&log)));
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        let t = child(&ui, menu, 1);
        click_on(&mut ui, t);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn a_press_outside_closes_the_menu_with_no_change() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 0, logging(&log)));
        let t = widget(&ui);
        click_on(&mut ui, t);
        click(&mut ui, point(399., 299.));
        assert!(ui.overlays().is_empty());
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn up_and_down_move_between_the_options_and_stop_at_the_ends() {
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 0, |_, _| {}));
        ui.focus(widget(&ui));
        key(&mut ui, "enter");
        let menu = open_menu(&ui).expect("open");
        let options = ui.children(menu);
        assert_eq!(ui.focused(), Some(options[0]), "the chosen option has the focus");
        key(&mut ui, "up");
        assert_eq!(ui.focused(), Some(options[0]), "up stops at the first");
        key(&mut ui, "down");
        key(&mut ui, "down");
        key(&mut ui, "down");
        assert_eq!(ui.focused(), Some(options[2]), "down stops at the last");
    }

    /// Twelve options, which do not fit in a 400 by 300 window's menu.
    fn twelve() -> Vec<String> {
        (0..12).map(|i| format!("Option {i}")).collect()
    }

    /// Whether `row` lies inside `menu`'s box.
    fn in_menu(ui: &Ui, menu: organza::NodeId, row: organza::NodeId) -> bool {
        let (m, r) = (ui.bounds(menu).expect("laid out"), ui.bounds(row).expect("laid out"));
        r.y >= m.y && r.y + r.h <= m.y + m.h
    }

    #[test]
    fn every_option_is_32_px_tall_whatever_the_menu_height() {
        let many = twelve();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        let mut ui = ui_with(Theme::light().select(&refs, 0, |_, _| {}));
        ui.set_viewport(organza::size(400., 60.), 1.);
        ui.prepare();
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        for row in ui.children(menu) {
            assert_eq!(ui.layout_size(row).map(|s| s.h), Some(32.));
        }
    }

    #[test]
    fn an_option_is_one_line_and_is_cut_at_the_menu_edge() {
        let long = ["A very long option label that does not fit in the menu at all"];
        let mut ui = ui_with(Theme::light().select(&long, 0, |_, _| {}));
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        let row = ui.children(menu)[0];
        let short = ui_with(Theme::light().select(&["A"], 0, |_, _| {}));
        let one_line = short.bounds(child(&short, widget(&short), 0)).expect("laid out").h;
        let text = ui.bounds(child(&ui, row, 0)).expect("laid out");
        assert!(text.h <= one_line + 0.01, "one line: {text:?}");
        assert!(
            ui.bounds(row).expect("laid out").w <= ui.bounds(menu).expect("laid out").w,
            "the option is no wider than the menu"
        );
    }

    #[test]
    fn the_menu_opens_with_the_chosen_option_focused_and_scrolled_into_view() {
        let many = twelve();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        let mut ui = ui_with(Theme::light().select(&refs, 10, |_, _| {}));
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        let rows = ui.children(menu);
        assert_eq!(ui.focused(), Some(rows[10]));
        assert!(in_menu(&ui, menu, rows[10]), "the chosen option is in view");
    }

    #[test]
    fn down_up_home_and_end_move_the_focus_and_scroll_to_it_and_are_always_used_while_open() {
        let many = twelve();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        let mut ui = ui_with(Theme::light().select(&refs, 0, |_, _| {}));
        ui.focus(widget(&ui));
        key(&mut ui, "enter");
        let menu = open_menu(&ui).expect("open");
        let rows = ui.children(menu);
        assert!(key(&mut ui, "end"));
        assert_eq!(ui.focused(), Some(rows[11]));
        assert!(in_menu(&ui, menu, rows[11]), "end scrolls to the last option");
        assert!(key(&mut ui, "home"));
        assert_eq!(ui.focused(), Some(rows[0]));
        assert!(in_menu(&ui, menu, rows[0]), "home scrolls to the first option");
        assert!(key(&mut ui, "up"), "up on the first option is used");
        assert_eq!(ui.focused(), Some(rows[0]));
        assert!(key(&mut ui, "down"));
        assert_eq!(ui.focused(), Some(rows[1]));
        assert_eq!(ui.overlays(), vec![menu], "the keys keep the menu open");
    }

    #[test]
    fn a_letter_or_digit_moves_to_the_next_option_that_starts_with_it_and_wraps() {
        let options = ["Apple", "banana", "Blueberry", "Cherry", "1st", "10th"];
        let mut ui = ui_with(Theme::light().select(&options, 0, |_, _| {}));
        ui.focus(widget(&ui));
        key(&mut ui, "enter");
        let menu = open_menu(&ui).expect("open");
        let rows = ui.children(menu);
        for (name, want) in [("b", 1), ("B", 2), ("b", 1), ("c", 3), ("1", 4), ("1", 5), ("1", 4)] {
            assert!(key(&mut ui, name), "{name} is used");
            assert_eq!(ui.focused(), Some(rows[want]), "{name} moves to {}", options[want]);
        }
        assert!(key(&mut ui, "z"), "a key with no option is used too");
        assert_eq!(ui.focused(), Some(rows[4]), "and the focus stays");
    }

    #[test]
    fn a_chosen_past_the_end_opens_with_the_first_option_focused_and_the_keys_work() {
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 7, |_, _| {}));
        let t = widget(&ui);
        click_on(&mut ui, t);
        let rows = ui.children(open_menu(&ui).expect("open"));
        assert_eq!(ui.focused(), Some(rows[0]));
        key(&mut ui, "down");
        assert_eq!(ui.focused(), Some(rows[1]));
    }

    #[test]
    fn on_change_may_open_the_select_again_and_choose_by_keys_and_that_choice_is_shown_without_a_second_call() {
        let log = Log::default();
        let field = organza::Slot::default();
        let (inner, seen) = (field.clone(), log.clone());
        let mut ui = ui_with(
            Theme::light()
                .select(&OPTIONS, 0, move |ui, i| {
                    seen.borrow_mut().push(i);
                    if let (1, Some(id)) = (i, inner.get()) {
                        ui.focus(id);
                        key(ui, "enter");
                        key(ui, "down");
                        key(ui, "enter");
                    }
                })
                .slot(&field),
        );
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        let t = child(&ui, menu, 1);
        click_on(&mut ui, t);
        assert_eq!(*log.borrow(), vec![1], "the choice made inside on_change does not call it again");
        assert_eq!(label_of(&ui), "Large");
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn in_a_narrow_row_the_field_may_shrink_in_width_and_its_arrow_keeps_its_size() {
        let ui = ui_with(organza::div().w(60.).flex_row().child(Theme::light().select(&OPTIONS, 0, |_, _| {})));
        let field = child(&ui, widget(&ui), 0);
        assert!(ui.layout_size(field).is_some_and(|s| s.w <= 60.01 && s.h == 36.), "{:?}", ui.layout_size(field));
        assert_eq!(ui.layout_size(child(&ui, field, 1)).map(|s| (s.w, s.h)), Some((10., 6.)));
    }

    #[test]
    fn a_long_label_is_one_line_and_is_cut_before_the_arrow_and_the_field_keeps_its_size() {
        let long = ["A very long option label that does not fit in the field at all"];
        let ui = ui_with(Theme::light().select(&long, 0, |_, _| {}));
        let field = widget(&ui);
        assert_eq!(ui.layout_size(field).map(|s| (s.w, s.h)), Some((180., 36.)));
        let (label, arrow) = (child(&ui, field, 0), child(&ui, field, 1));
        let (l, a) = (ui.bounds(label).expect("laid out"), ui.bounds(arrow).expect("laid out"));
        let short = ui_with(Theme::light().select(&["A"], 0, |_, _| {}));
        let one_line = short.bounds(child(&short, widget(&short), 0)).expect("laid out").h;
        assert!(l.h <= one_line + 0.01, "one line of {one_line}: {l:?}");
        assert!(l.x + l.w <= a.x - 8. + 0.01, "at least 8 px between the label and the arrow: {l:?} {a:?}");
    }

    #[test]
    fn a_focused_option_shows_a_2_px_outline_and_no_fill() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.select(&OPTIONS, 0, |_, _| {}));
        ui.focus(widget(&ui));
        key(&mut ui, "enter");
        let options = ui.children(open_menu(&ui).expect("open"));
        let size = ui.layout_size(options[1]);
        key(&mut ui, "down");
        let menu = open_menu(&ui).expect("open");
        let m = ui.bounds(menu).expect("laid out");
        assert!(border_is_from(&ui, options[1], theme.focus, point(m.x, m.y)));
        assert_eq!(ui.layout_size(options[1]), size, "the size does not change");
    }

    #[test]
    fn in_a_column_too_short_for_it_the_field_keeps_its_36_px() {
        let ui = ui_with(organza::div().h(10.).flex_col().child(Theme::light().select(&OPTIONS, 0, |_, _| {})));
        assert_eq!(ui.layout_size(child(&ui, widget(&ui), 0)).map(|s| s.h), Some(36.));
    }

    #[test]
    fn a_hovered_field_shows_the_muted_border_and_a_focused_one_a_2_px_ring() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.select(&OPTIONS, 0, |_, _| {}));
        let field = widget(&ui);
        let at = centre(&ui, field);
        move_to(&mut ui, at);
        assert!(border_is(&ui, field, theme.muted));
        tab(&mut ui);
        assert!(ring_is(&ui, field, theme.focus));
        assert!(!border_is(&ui, field, theme.focus), "the border keeps its colour");
    }

    #[test]
    fn a_long_option_widens_the_menu_up_to_the_window_less_16_px() {
        let long = ["A very long option label that makes the menu wider than its field by far"];
        let mut ui = ui_with(Theme::light().select(&long, 0, |_, _| {}));
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        let m = ui.bounds(menu).expect("laid out");
        assert!(m.w > 180. && m.w <= 400. - 16. + 0.01, "wider than the field, inside the window: {m:?}");
    }

    #[test]
    fn the_menu_never_covers_the_field_and_follows_it_when_the_window_is_resized() {
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 0, |_, _| {}).absolute().left(30.).top(50.));
        let field = widget(&ui);
        click_on(&mut ui, field);
        let menu = open_menu(&ui).expect("open");
        let (f, m) = (ui.bounds(field).expect("laid out"), ui.bounds(menu).expect("laid out"));
        assert!(m.y >= f.bottom() && m.x == f.x, "below and aligned: {m:?} {f:?}");
        ui.set_viewport(organza::size(300., 200.), 1.);
        ui.prepare();
        let (f, m) = (ui.bounds(field).expect("laid out"), ui.bounds(menu).expect("laid out"));
        assert!(m.y >= f.bottom() && m.x == f.x, "still below and aligned after the resize: {m:?} {f:?}");
    }

    #[test]
    fn a_double_press_on_the_field_leaves_the_menu_closed_and_picks_nothing() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 0, logging(&log)));
        let t = widget(&ui);
        click_on(&mut ui, t);
        click_on(&mut ui, t);
        assert!(ui.overlays().is_empty(), "the second press closes the menu");
        assert!(log.borrow().is_empty(), "and picks nothing");
    }

    #[test]
    fn a_caller_slot_and_the_select_label_slot_both_work_and_an_added_on_click_runs() {
        let slot = organza::Slot::default();
        let extra = Rc::new(std::cell::Cell::new(0));
        let e = extra.clone();
        let log = Log::default();
        let mut ui = ui_with(
            Theme::light().select(&OPTIONS, 0, logging(&log)).slot(&slot).on_click(move |_, _| e.set(e.get() + 1)),
        );
        let field = widget(&ui);
        assert_eq!(slot.get(), Some(field), "the caller's slot gets the select");
        click_on(&mut ui, field);
        assert_eq!(extra.get(), 1, "the added on_click runs with the open");
        let menu = open_menu(&ui).expect("open");
        let third = child(&ui, menu, 2);
        click_on(&mut ui, third);
        assert_eq!(label_of(&ui), "Large", "the label slot still shows the choice");
        assert_eq!(*log.borrow(), vec![2]);
    }

    #[test]
    fn the_menu_is_modal_and_closes_when_its_select_is_removed() {
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 0, |_, _| {}));
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        assert_eq!(ui.hit_test(point(399., 299.)), None, "a modal menu blocks the page");
        ui.remove(widget(&ui));
        assert!(!ui.is_live(menu));
    }

    #[test]
    fn the_menu_is_at_least_as_wide_as_the_select_and_below_it() {
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 0, |_, _| {}));
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        let (field, m) = (ui.bounds(widget(&ui)).unwrap(), ui.bounds(menu).unwrap());
        assert!(m.w >= field.w);
        assert!(m.y >= field.bottom());
    }

    #[test]
    fn the_menu_opens_above_when_there_is_no_room_below() {
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 0, |_, _| {}));
        ui.set_style(widget(&ui), |s| s.position = organza::style::Position::Absolute);
        ui.set_style(widget(&ui), |s| s.inset.top = organza::style::LengthPercentageAuto::Length(280.));
        ui.prepare();
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        let (field, m) = (ui.bounds(widget(&ui)).unwrap(), ui.bounds(menu).unwrap());
        assert!(m.bottom() <= field.y, "the menu is above the field: {m:?} {field:?}");
    }

    #[test]
    fn a_menu_taller_than_the_window_stays_inside_it_and_scrolls() {
        let many: Vec<String> = (0..12).map(|i| format!("Option {i}")).collect();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        let mut ui = ui_with(Theme::light().select(&refs, 0, |_, _| {}));
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        let m = ui.bounds(menu).unwrap();
        assert!(m.y >= 0. && m.bottom() <= 300., "inside the window: {m:?}");
        assert!(ui.scroll_metrics(menu).is_some(), "the menu scrolls");
    }

    #[test]
    fn an_empty_select_opens_nothing_and_a_chosen_past_the_end_shows_an_empty_label() {
        let mut ui = ui_with(Theme::light().select(&[], 0, |_, _| {}));
        let t = widget(&ui);
        click_on(&mut ui, t);
        assert!(ui.overlays().is_empty());
        let ui = ui_with(Theme::light().select(&OPTIONS, 7, |_, _| {}));
        assert_eq!(label_of(&ui), "");
    }

    #[test]
    fn a_press_on_the_menus_own_padding_keeps_it_open_and_the_focus_on_its_row() {
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 0, |_, _| {}));
        ui.focus(widget(&ui));
        key(&mut ui, "enter");
        let menu = open_menu(&ui).expect("open");
        key(&mut ui, "down");
        let rows = ui.children(menu);
        let m = ui.bounds(menu).expect("laid out");
        click(&mut ui, point(m.x + m.w / 2., m.y + 2.));
        assert_eq!(ui.overlays(), vec![menu], "the menu stays open");
        assert_eq!(ui.focused(), Some(rows[1]), "the focus is back on the row that had it");
        key(&mut ui, "down");
        assert_eq!(ui.focused(), Some(rows[2]), "the arrow keys still work");
    }

    #[test]
    fn after_the_menu_closes_the_select_has_the_focus_again() {
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 0, |_, _| {}));
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        let t = child(&ui, menu, 1);
        click_on(&mut ui, t);
        assert_eq!(ui.focused(), Some(widget(&ui)));
    }

    /// The options of the open menu that show a check mark.
    fn marked(ui: &Ui) -> Vec<usize> {
        let rows = ui.children(open_menu(ui).expect("open"));
        let shown = |&(_, &row): &(usize, &organza::NodeId)| {
            let mark = child(ui, child(ui, row, 1), 0);
            ui.layout_size(mark).is_some_and(|s| s.w > 0.)
        };
        rows.iter().enumerate().filter(shown).map(|(i, _)| i).collect()
    }

    #[test]
    fn the_chosen_option_has_a_check_mark_and_only_the_one_under_the_pointer_is_filled() {
        let theme = Theme::light();
        let chosen = crate::Value::new(1);
        let mut ui = ui_with(theme.select(&OPTIONS, &chosen, |_, _| {}));
        let field = widget(&ui);
        click_on(&mut ui, field);
        assert_eq!(marked(&ui), [1]);
        let filled = |ui: &Ui| {
            let fill = theme.hover.pack_premul();
            (0..ui.layer_slots() as u32).flat_map(|l| ui.layer_instances(l).0).filter(|i| i.color == fill).count()
        };
        assert_eq!(filled(&ui), 0, "the chosen one does not look hovered");
        let menu = open_menu(&ui).expect("open");
        let at = centre(&ui, child(&ui, menu, 2));
        move_to(&mut ui, at);
        assert_eq!((filled(&ui), marked(&ui)), (1, vec![1]));
        chosen.set(&mut ui, 0);
        ui.prepare();
        assert_eq!(marked(&ui), [0], "the mark follows a choice from outside");
    }

    #[test]
    fn a_menu_that_a_key_opened_shows_the_focus_and_one_that_a_press_opened_does_not() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.select(&OPTIONS, 1, |_, _| {}));
        let field = widget(&ui);
        let shows = |ui: &Ui| {
            let menu = open_menu(ui).expect("open");
            let m = ui.bounds(menu).expect("laid out");
            border_is_from(ui, child(ui, menu, 1), theme.focus, point(m.x, m.y))
        };
        click_on(&mut ui, field);
        assert!(!shows(&ui));
        key(&mut ui, "escape");
        // The press left the focus on the field, without its ring.
        for name in ["enter", "space", "down"] {
            key(&mut ui, name);
            assert!(shows(&ui), "{name}");
            key(&mut ui, "escape");
        }
        click_on(&mut ui, field);
        assert!(!shows(&ui), "and after a press again");
    }
}
