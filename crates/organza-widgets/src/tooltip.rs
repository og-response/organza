//! Tooltips: a small box of text that shows while the pointer is over an
//! element, or while the element has the focus from the keyboard.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::{Anchor, AnchorAlign, Color, El, Lasting, Local, NodeId, Overlay, Ui, div, text};

use crate::Theme;
use crate::value::Given;

/// The gap between an element and its tooltip.
const GAP: f32 = 6.;
/// The widest a tooltip box gets. Longer text wraps.
const MAX_WIDTH: f32 = 280.;

/// How long the pointer rests on an element until its box opens: on the way to something else it opens none.
const REST: Duration = Duration::from_millis(400);
/// For how long after a box has closed the next one opens at once, as the user is reading them.
const READS: Duration = Duration::from_millis(400);
/// How long a box takes to come after a rest.
const COME: Duration = Duration::from_millis(120);
/// The size of the words, as a share of the theme's.
const SMALL: f32 = 0.87;

thread_local! {
    /// When a box was last closed, of any element. All windows run on one thread.
    static CLOSED: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// A tooltip: when it shows, its text and how it looks.
struct Tooltip {
    /// The open box.
    open: Cell<Option<NodeId>>,
    /// A node without a look that waits for the box to open, as the one timer of the element is the app's.
    waits: Cell<Option<NodeId>>,
    /// Whether the pointer is over the element.
    hovered: Cell<bool>,
    /// Whether the element has the focus from the keyboard.
    focused: Cell<bool>,
    look: Given<Look>,
}

/// What a tooltip says, and how.
struct Look {
    label: String,
    fill: Color,
    ink: Color,
    radius: f32,
    size: f32,
}

impl Tooltip {
    /// Opens the box for `owner`, anchored to it, unless one is open or the
    /// text is empty. It comes softly when it `is_soft`.
    fn show(&self, ui: &mut Ui, owner: NodeId, is_soft: bool) {
        self.waits.take().into_iter().for_each(|waits| ui.close_overlay(waits));
        if self.look.get().label.is_empty() || self.open.get().is_some_and(|t| ui.is_live(t)) {
            return;
        }
        let anchor = Anchor { node: owner, gap: GAP, align: AnchorAlign::Center, match_width: false };
        let tip = ui.open_overlay(
            self.look.get().el().when(is_soft, |tip| tip.transition(COME).enter_from(|p| p.opacity = 0.)),
            Overlay { owner: Some(owner), anchor: Some(anchor), ..Default::default() },
        );
        self.open.set(Some(tip));
        ui.layout();
    }

    /// Opens the box for a pointer that came: once it has rested, or at once after the box of another element.
    fn rest(self: &Rc<Self>, ui: &mut Ui, owner: NodeId) {
        let now = ui.frame_time();
        if CLOSED.get().is_some_and(|closed| now.saturating_duration_since(closed) < READS) {
            return self.show(ui, owner, false);
        }
        let is_there = |id: &Cell<Option<NodeId>>| id.get().is_some_and(|id| ui.is_live(id));
        if self.look.get().label.is_empty() || is_there(&self.open) || is_there(&self.waits) {
            return;
        }
        let waits = div().absolute().hidden().access_hidden();
        let waits = ui.open_overlay(waits, Overlay { owner: Some(owner), ..Default::default() });
        self.waits.set(Some(waits));
        let tip = self.clone();
        ui.after(waits, REST, move |ui, _| tip.show(ui, owner, true));
    }

    /// Closes the box, if it is open, or gives up waiting for it.
    fn hide(&self, ui: &mut Ui) {
        self.waits.take().into_iter().for_each(|waits| ui.close_overlay(waits));
        if let Some(tip) = self.open.take() {
            CLOSED.set(Some(ui.frame_time()));
            ui.close_overlay(tip);
        }
    }

    /// Opens the box when the pointer or the focus came, `on`, and closes it when neither is left.
    fn turn(self: &Rc<Self>, ui: &mut Ui, owner: NodeId, on: bool, by_pointer: bool) {
        if on && by_pointer {
            self.rest(ui, owner);
        } else if on {
            self.show(ui, owner, false);
        } else if !self.hovered.get() && !self.focused.get() {
            self.hide(ui);
        }
    }
}

impl Lasting for Tooltip {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.look.take(&next.look);
        let words = self.open.get().and_then(|tip| ui.children(tip).first().copied());
        if let Some(words) = words {
            ui.set_text(words, &self.look.get().label);
        }
    }

    fn leave(&self, ui: &mut Ui) {
        self.hide(ui);
    }
}

impl Look {
    /// The box. It ignores the pointer, so a box under the pointer does not
    /// hide its element.
    fn el(&self) -> El {
        div()
            .ignore_pointer()
            .access_hidden()
            .max_w(MAX_WIDTH)
            .px(8.)
            .py(4.)
            .rounded(self.radius)
            .bg(self.fill)
            .text_size(self.size)
            .text_color(self.ink)
            .child(text(self.label.clone()))
    }
}

impl Theme {
    /// Shows `text` in a small box when the pointer rests on `el`, or while `el`
    /// or a widget in it has the focus from the keyboard. On the way along a row
    /// of buttons the boxes of the next ones open at once. The box is centred
    /// 6 px below `el`, or above it when there is no room below, inside the window.
    /// It is at most 280 px wide, and longer text wraps. Empty text shows
    /// nothing. Pressing `el` or removing it closes the box, and so does Escape,
    /// which takes the focus away. A finger does not open it. Its `on_hover`,
    /// `on_focus_visible` and `on_any_press` are added to those `el` already has, so
    /// both run.
    pub fn tooltip(&self, el: El, text: &str) -> El {
        let el = if text.is_empty() { el } else { el.access_help(text) };
        let tip = Rc::new(Tooltip {
            open: Cell::new(None),
            waits: Cell::new(None),
            hovered: Cell::new(false),
            focused: Cell::new(false),
            look: Given::new(Look {
                label: text.to_string(),
                fill: self.text,
                ink: self.background,
                radius: self.radius,
                size: self.text_size * SMALL,
            }),
        });
        let tip = Local::of(&tip);
        let (focus, press) = (tip.clone(), tip.clone());
        el.local(&tip)
            .on_hover(move |ui, id, entered| {
                let (tip, entered) = (tip.get(), entered && !ui.pointer_is_finger());
                tip.hovered.set(entered);
                tip.turn(ui, id, entered, true);
            })
            .on_focus_visible(move |ui, id, on| {
                // A text input shows its focus after a press too, which has just closed the box.
                let on = on && ui.used_keyboard();
                let focus = focus.get();
                focus.focused.set(on);
                focus.turn(ui, id, on, false);
            })
            // Not `on_drag`, with which a finger on `el` could not scroll.
            .on_any_press(move |ui, _, _| press.get().hide(ui))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use organza::{Role, Ui, div, point, text};

    use crate::Theme;
    use crate::test_support::*;

    fn element(theme: &Theme) -> organza::El {
        theme.tooltip(div().w(100.).h(30.), "Copy")
    }

    fn tip(ui: &Ui) -> organza::NodeId {
        ui.overlays()[0]
    }

    #[test]
    fn hovering_shows_the_text_6_px_below_and_leaving_hides_it() {
        let mut ui = ui_with(element(&Theme::light()));
        rest_at(&mut ui, point(50., 15.));
        assert_eq!(ui.overlays().len(), 1);
        assert_eq!(ui.bounds(tip(&ui)).map(|b| b.y), Some(36.));
        move_to(&mut ui, point(50., 200.));
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn the_box_is_centred_across_the_element() {
        let mut ui = ui_with(element(&Theme::light()));
        rest_at(&mut ui, point(50., 15.));
        let (b, e) = (ui.bounds(tip(&ui)).unwrap(), ui.bounds(widget(&ui)).unwrap());
        assert!((b.x + b.w / 2. - (e.x + e.w / 2.)).abs() < 0.01, "centred: {b:?} over {e:?}");
    }

    #[test]
    fn a_long_text_is_at_most_280_px_wide_and_wraps() {
        let long = "A tooltip text that is long enough to need more than one line of its own space";
        let mut ui = ui_with(Theme::light().tooltip(div().w(100.).h(30.), long));
        rest_at(&mut ui, point(50., 15.));
        let b = ui.bounds(tip(&ui)).unwrap();
        assert!(b.w <= 280. + 0.01, "at most 280 wide: {b:?}");
        let short = ui_with(Theme::light().tooltip(div().w(100.).h(30.), "A"));
        let mut short = short;
        rest_at(&mut short, point(50., 15.));
        let one = short.bounds(tip(&short)).unwrap().h;
        assert!(b.h > one * 1.5, "more than one line: {b:?} against {one}");
    }

    #[test]
    fn an_empty_text_shows_no_tooltip() {
        let mut ui = ui_with(Theme::light().tooltip(div().w(100.).h(30.), ""));
        rest_at(&mut ui, point(50., 15.));
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn a_tooltip_on_an_element_with_a_hover_handler_keeps_both() {
        let entered = Rc::new(Cell::new(0));
        let e = entered.clone();
        let el = div().w(100.).h(30.).on_hover(move |_, _, on| e.set(e.get() + usize::from(on)));
        let mut ui = ui_with(Theme::light().tooltip(el, "Copy"));
        rest_at(&mut ui, point(50., 15.));
        assert_eq!(entered.get(), 1, "the element's own hover handler runs");
        assert_eq!(ui.overlays().len(), 1, "and the tooltip opens");
    }

    #[test]
    fn the_box_is_above_the_element_when_there_is_no_room_below() {
        let mut ui = ui_with(
            organza::div()
                .size_full()
                .child(organza::div().h(270.))
                .child(Theme::light().tooltip(organza::div().w(100.).h(30.), "Copy")),
        );
        rest_at(&mut ui, point(50., 285.));
        let b = ui.bounds(tip(&ui)).unwrap();
        assert!(b.bottom() <= 270. + 30., "above: {b:?}");
        assert!(b.y + b.h <= 300.);
    }

    #[test]
    fn the_box_stays_inside_the_window() {
        let root = organza::div()
            .size_full()
            .child(organza::div().h(10.))
            .child(organza::div().w(4.).h(30.).child(organza::div()));
        let el =
            Theme::light().tooltip(organza::div().w(4.).h(30.).absolute().left(396.).top(0.), "A long tooltip text");
        let mut ui = ui_with(root.child(el));
        rest_at(&mut ui, point(397., 5.));
        let b = ui.bounds(tip(&ui)).unwrap();
        assert!(b.x >= 0. && b.right() <= 400., "{b:?}");
    }

    #[test]
    fn a_press_on_the_element_hides_the_box() {
        let mut ui = ui_with(element(&Theme::light()));
        rest_at(&mut ui, point(50., 15.));
        press(&mut ui, point(50., 15.));
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn removing_the_element_closes_the_box_and_the_box_is_not_modal() {
        let mut ui = ui_with(element(&Theme::light()));
        rest_at(&mut ui, point(50., 15.));
        assert!(ui.hit_test(point(300., 200.)).is_some(), "the page under a tooltip still gets presses");
        ui.remove(widget(&ui));
        assert!(ui.overlays().is_empty());
    }

    /// Moves the box so that it covers the point (50, 15) of the element.
    fn put_box_over_the_element(ui: &mut Ui) {
        let b = tip(ui);
        ui.set_style(b, |s| {
            s.inset.left = organza::style::LengthPercentageAuto::Length(20.);
            s.inset.top = organza::style::LengthPercentageAuto::Length(5.);
        });
        ui.prepare();
        let at = ui.bounds(b).unwrap();
        assert!(
            at.x <= 50. && 50. <= at.right() && at.y <= 15. && 15. <= at.bottom(),
            "the box covers the point: {at:?}"
        );
    }

    #[test]
    fn a_box_under_the_pointer_stays_open_and_the_element_stays_hovered() {
        let mut ui = ui_with(element(&Theme::light()));
        rest_at(&mut ui, point(50., 15.));
        put_box_over_the_element(&mut ui);
        move_to(&mut ui, point(51., 16.));
        move_to(&mut ui, point(52., 17.));
        assert_eq!(ui.overlays().len(), 1, "the box under the pointer does not close");
        move_to(&mut ui, point(200., 200.));
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn a_press_under_the_box_reaches_the_element() {
        let clicks = Rc::new(Cell::new(0));
        let c = clicks.clone();
        let el = Theme::light().tooltip(div().w(100.).h(30.).on_click(move |_, _| c.set(c.get() + 1)), "Copy");
        let mut ui = ui_with(el);
        rest_at(&mut ui, point(50., 15.));
        put_box_over_the_element(&mut ui);
        click(&mut ui, point(51., 16.));
        assert_eq!(clicks.get(), 1);
    }

    #[test]
    fn the_keyboard_focus_shows_the_text_and_leaving_or_escape_hides_it() {
        let theme = Theme::light();
        let page = div()
            .flex_col()
            .child(theme.tooltip(theme.button("Copy"), "Copies the link"))
            .child(theme.tooltip(div().child(theme.button("Paste")), "Pastes it"));
        let mut ui = ui_with(page);
        let open =
            |ui: &Ui| ui.overlays().iter().map(|&o| ui.text(child(ui, o, 0)).unwrap().to_string()).collect::<Vec<_>>();
        key(&mut ui, "tab");
        assert_eq!(open(&ui), ["Copies the link"]);
        key(&mut ui, "tab");
        assert_eq!(open(&ui), ["Pastes it"], "for a widget in the element too");
        key(&mut ui, "escape");
        assert!(open(&ui).is_empty() && ui.focused().is_none());
    }

    #[test]
    fn the_box_stays_until_both_the_pointer_and_the_focus_are_gone() {
        let theme = Theme::light();
        let page = div().flex_col().child(theme.tooltip(theme.button("Copy"), "Copy")).child(theme.button("Next"));
        let mut ui = ui_with(page);
        let (over, away) = (centre(&ui, child(&ui, widget(&ui), 0)), point(300., 250.));
        key(&mut ui, "tab");
        let first = tip(&ui);
        move_to(&mut ui, over);
        assert_eq!(ui.overlays(), [first], "one box for both");
        move_to(&mut ui, away);
        assert_eq!(ui.overlays(), [first], "the focus keeps it");
        move_to(&mut ui, over);
        key(&mut ui, "tab");
        assert_eq!(ui.overlays(), [first], "the pointer keeps it");
        move_to(&mut ui, away);
        assert!(ui.overlays().is_empty());
        move_to(&mut ui, over);
        press(&mut ui, over);
        assert!(ui.overlays().is_empty(), "a press closes it, and its focus does not open it");
    }

    #[test]
    fn a_finger_scrolls_from_the_element_and_does_not_open_the_box() {
        let mut ui = ui_with(element(&Theme::light()));
        assert!(!ui.drags_at(point(50., 15.)));
        ui.set_pointer_is_finger(true);
        rest_at(&mut ui, point(50., 15.));
        assert!(ui.overlays().is_empty());
        ui.set_pointer_is_finger(false);
        move_to(&mut ui, point(50., 200.));
        rest_at(&mut ui, point(50., 15.));
        assert_eq!(ui.overlays().len(), 1);
    }

    #[test]
    fn a_press_that_the_element_uses_closes_the_box_too() {
        let used = div().w(100.).h(30.).on_press(|_, _, _| true);
        let mut ui = ui_with(Theme::light().tooltip(used, "Copies the link"));
        rest_at(&mut ui, point(50., 15.));
        assert_eq!(ui.overlays().len(), 1);
        press(&mut ui, point(50., 15.));
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn a_row_of_a_list_is_nothing_to_press_because_of_its_box() {
        let row = || div().role(Role::ListItem).child(text("Ada"));
        let theme = Theme::light();
        let rows = [theme.tooltip(row(), "Ada Lovelace"), theme.hover_card(row(), || text("Ada Lovelace"))];
        let ui = ui_with(div().role(Role::List).children(rows));
        let heard: Vec<_> = ui.access_tree().iter().map(|n| (n.role, n.can_press)).collect();
        assert_eq!(heard, [(Role::List, false), (Role::ListItem, false), (Role::ListItem, false)]);
    }

    #[test]
    fn a_press_on_a_text_field_does_not_open_its_box_again() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.tooltip(theme.text_field(""), "Your name"));
        let at = centre(&ui, widget(&ui));
        move_to(&mut ui, at);
        assert_eq!(ui.overlays().len(), 1);
        click(&mut ui, at);
        assert!(ui.focused_input().is_some() && ui.overlays().is_empty());
        move_to(&mut ui, point(300., 250.));
        key(&mut ui, "escape");
        key(&mut ui, "tab");
        assert_eq!(ui.overlays().len(), 1, "the keyboard does");
    }

    #[test]
    fn a_pointer_that_goes_by_opens_nothing_and_after_one_box_the_next_ones_open_at_once() {
        let theme = Theme::light();
        let item = |name| theme.tooltip(div().w(100.).h(30.), name);
        let mut ui = ui_with(div().flex_row().child(item("Copy")).child(item("Paste")).child(item("Cut")));
        let shows = |ui: &Ui| {
            let tips = ui.overlays().into_iter().filter_map(|tip| ui.children(tip).first().copied());
            tips.filter_map(|words| ui.text(words)).map(String::from).collect::<Vec<_>>()
        };
        for x in [50., 150., 250.] {
            move_to(&mut ui, point(x, 15.));
            assert!(shows(&ui).is_empty(), "the pointer is on its way");
        }
        settle(&mut ui);
        settle(&mut ui);
        assert_eq!(shows(&ui), ["Cut"]);
        for (x, words) in [(150., "Paste"), (50., "Copy")] {
            move_to(&mut ui, point(x, 15.));
            assert_eq!(shows(&ui), [words]);
        }
        move_to(&mut ui, point(50., 200.));
        assert!(ui.overlays().is_empty());
    }
}
