//! Select menus: a field that shows the chosen option and opens a menu of the
//! options.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use weft::taffy::prelude::LengthPercentageAuto;
use weft::{Canvas, Color, Cursor, El, Key, NodeId, Overlay, Slot, Ui, canvas, div, point, text};

use crate::Theme;
use crate::place::place;

/// The field's width.
const FIELD_WIDTH: f32 = 180.;
/// The field's height.
const FIELD_HEIGHT: f32 = 36.;
/// The height of one option.
const ROW: f32 = 32.;
/// The gap between the field and its menu.
const GAP: f32 = 4.;
/// The space the menu keeps from the window's top and bottom.
const MARGIN: f32 = 8.;

/// What a select calls when the choice changes.
type OnChange = Box<dyn FnMut(&mut Ui, usize)>;

/// The state a select's field and menu share.
struct Select {
    theme: Theme,
    options: Vec<String>,
    chosen: Cell<usize>,
    label: Slot,
    open: Cell<Option<NodeId>>,
    on_change: RefCell<OnChange>,
}

impl Select {
    /// Opens the menu under `field`, placed against the window, unless one is
    /// open already or there are no options.
    fn open_menu(self: &Rc<Self>, ui: &mut Ui, field: NodeId) {
        if self.options.is_empty() || self.open.get().is_some_and(|m| ui.is_live(m)) {
            return;
        }
        let Some(anchor) = ui.bounds(field) else { return };
        let window = ui.viewport();
        let menu = ui.open_overlay(self.menu(anchor.w, window.h - 2. * MARGIN), Overlay { modal: true, on_dismiss: Some(Box::new(|ui: &mut Ui, id: NodeId| ui.close_overlay(id))), owner: Some(field), anchor: None });
        self.open.set(Some(menu));
        ui.layout();
        let Some(size) = ui.layout_size(menu) else { return };
        let at = place(anchor, size, window, anchor.x, GAP);
        ui.set_style(menu, |s| {
            s.inset.left = LengthPercentageAuto::length(at.x);
            s.inset.top = LengthPercentageAuto::length(at.y);
        });
        if let Some(&chosen) = ui.children(menu).get(self.chosen.get()) {
            ui.focus(chosen);
        }
    }

    /// Closes `menu`, then shows option `index` and calls `on_change` if it is
    /// a different one.
    fn choose(&self, ui: &mut Ui, index: usize, menu: NodeId) {
        ui.close_overlay(menu);
        self.open.set(None);
        if index == self.chosen.get() {
            return;
        }
        self.chosen.set(index);
        if let Some(label) = self.label.get() {
            ui.set_text(label, &self.options[index]);
        }
        (self.on_change.borrow_mut())(ui, index);
    }

    /// The menu: a scrolling column of options, at least `min_w` wide and at most `max_h` tall.
    fn menu(self: &Rc<Self>, min_w: f32, max_h: f32) -> El {
        let rows: Vec<El> = self.options.iter().enumerate().map(|(i, o)| self.option(i, o)).collect();
        div()
            .absolute()
            .min_w(min_w)
            .max_h(max_h)
            .overflow_y_scroll()
            .flex_col()
            .p(4.)
            .bg(self.theme.surface)
            .border(1.)
            .border_color(self.theme.border)
            .rounded(self.theme.radius)
            .shadow(Color::BLACK.opacity(0.2), point(0., 4.), 16., 0.)
            .on_key(step)
            .children(rows)
    }

    /// One option of the menu. A press or Enter chooses it.
    fn option(self: &Rc<Self>, index: usize, label: &str) -> El {
        let shared = self.clone();
        let fill = if index == self.chosen.get() { self.theme.hover } else { Color::TRANSPARENT };
        div()
            .focusable()
            .cursor(Cursor::Pointer)
            .w_full()
            .h(ROW)
            .px(10.)
            .items_center()
            .rounded(self.theme.radius)
            .bg(fill)
            .hover_bg(self.theme.hover)
            .active_bg(self.theme.pressed)
            .focus_shadow(self.theme.focus, point(0., 0.), 0., 2.)
            .child(text(label).text_size(self.theme.text_size).text_color(self.theme.text))
            .on_click(move |ui, id| {
                if let Some(menu) = ui.parent(id) {
                    shared.choose(ui, index, menu);
                }
            })
    }
}

/// Moves the focus to the next or the previous option of `menu` on Down or
/// Up, and stops at the ends. Returns whether the key was used.
fn step(ui: &mut Ui, menu: NodeId, key: &Key) -> bool {
    let down = match key.name.as_str() {
        "down" => true,
        "up" => false,
        _ => return false,
    };
    let rows = ui.children(menu);
    let Some(at) = ui.focused().and_then(|f| rows.iter().position(|&r| r == f)) else { return false };
    if down && at + 1 < rows.len() {
        ui.focus_next();
    } else if !down && at > 0 {
        ui.focus_previous();
    }
    true
}

/// A chevron that points down, drawn in the canvas it fills.
fn chevron(c: &mut Canvas, color: Color) {
    let (w, h) = (c.size.w, c.size.h);
    c.polyline(&[point(0., h * 0.2), point(w * 0.5, h * 0.8), point(w, h * 0.2)], 1.5, color);
}

impl Theme {
    /// A menu of `options` with the option `chosen` shown. A press, Enter,
    /// Space or Down opens the menu. Choosing an option closes it, shows the
    /// option and calls `on_change` with its index when it is a different one.
    /// Escape or a press outside closes it with no change. A `chosen` past the
    /// end shows an empty label, and with no options nothing opens.
    pub fn select(&self, options: &[&str], chosen: usize, on_change: impl FnMut(&mut Ui, usize) + 'static) -> El {
        let shown = options.get(chosen).copied().unwrap_or("");
        let state = Rc::new(Select {
            theme: self.clone(),
            options: options.iter().map(|o| o.to_string()).collect(),
            chosen: Cell::new(chosen),
            label: Slot::default(),
            open: Cell::new(None),
            on_change: RefCell::new(Box::new(on_change)),
        });
        let label = text(shown).text_size(self.text_size).text_color(self.text).slot(&state.label);
        let ink = self.muted;
        let (click, key) = (state.clone(), state);
        div()
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_row()
            .items_center()
            .justify_between()
            .w(FIELD_WIDTH)
            .h(FIELD_HEIGHT)
            .px(10.)
            .rounded(self.radius)
            .bg(self.surface)
            .border(1.)
            .border_color(self.border)
            .focus_border_color(self.focus)
            .child(label)
            .child(canvas(move |c: &mut Canvas| chevron(c, ink)).w(10.).h(6.))
            .on_click(move |ui, id| click.open_menu(ui, id))
            .on_key(move |ui, id, k| {
                if k.name == "down" {
                    key.open_menu(ui, id);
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

    use weft::{Ui, point};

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

    fn open_menu(ui: &Ui) -> Option<weft::NodeId> {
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
        ui.set_style(widget(&ui), |s| s.position = weft::taffy::style::Position::Absolute);
        ui.set_style(widget(&ui), |s| s.inset.top = weft::taffy::prelude::LengthPercentageAuto::length(280.));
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
    fn after_the_menu_closes_the_select_has_the_focus_again() {
        let mut ui = ui_with(Theme::light().select(&OPTIONS, 0, |_, _| {}));
        let t = widget(&ui);
        click_on(&mut ui, t);
        let menu = open_menu(&ui).expect("open");
        let t = child(&ui, menu, 1);
        click_on(&mut ui, t);
        assert_eq!(ui.focused(), Some(widget(&ui)));
    }
}
