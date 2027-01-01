//! Checkboxes, switches and buttons that stay pressed: two-state controls that share their click handling.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use organza::style::Display;
use organza::{
    AccessValue, Canvas, Color, Cursor, El, IconId, Lasting, Local, Role, Slot, Ui, canvas, div, icon, point, text,
};

use crate::button::ICON;
use crate::callback::Callback;
use crate::theme::{DISABLED, EDGE, ON};
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The check mark's stroke width, in logical pixels.
pub(crate) const STROKE: f32 = 2.;
/// The side of a switch's knob.
const KNOB: f32 = 18.;
/// The gap between a switch's knob and the edge of its pill, on every side.
const INSET: f32 = 3.;
/// How far the knob moves from left to right: the pill's width less the knob
/// and an inset at each end.
const TRAVEL: f32 = 20.;
/// How long a switch's knob and track take to change.
const EASE: Duration = Duration::from_millis(120);

impl Theme {
    /// A checkbox with `label`, checked when `on`. A press on the box or the
    /// label, Enter or Space flips it, shows the new state and calls `on_change`
    /// once with it. Its keyboard focus is a 2 px ring 2 px outside the row.
    /// Its box keeps its size when the row is narrow. Give it a [`Value`] to
    /// read and set it from outside.
    pub fn checkbox(
        &self,
        label: &str,
        on: impl Into<Value<bool>>,
        on_change: impl FnMut(&mut Ui, bool) + 'static,
    ) -> El {
        let value = on.into();
        let on = value.get();
        let (boxed, mark) = (Slot::default(), Slot::default());
        let (surface, edge, accent, ink) = (self.resting()[0], self.edge(), self.accent, self.on_accent);
        let show = {
            let (boxed, mark) = (boxed.clone(), mark.clone());
            move |ui: &mut Ui, on: bool, _: bool| {
                if let Some(b) = boxed.get() {
                    ui.set_paint(b, |p| {
                        p.bg = if on { accent } else { surface };
                        p.border_color = if on { accent } else { edge };
                    });
                }
                if let Some(m) = mark.get() {
                    ui.set_style(m, |s| s.display = if on { Display::Block } else { Display::None });
                }
            }
        };
        let check = canvas(move |c: &mut Canvas| check_mark(c, ink)).size_full().slot(&mark).when(!on, |c| c.hidden());
        let box_el = div()
            .slot(&boxed)
            .flex_shrink_0()
            .w(18.)
            .h(18.)
            .rounded(4.)
            .border(1.)
            .border_color(if on { accent } else { edge })
            .invalid_border_color(self.danger)
            .bg(if on { accent } else { surface })
            .child(check);
        let toggle = Toggle::new(self, value, show, on_change);
        let row = div()
            .local(&toggle)
            .slot(&toggle.get().root)
            .role(Role::CheckBox)
            .access_value(AccessValue::Toggled(on))
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_row()
            .items_center()
            .gap(8.)
            .rounded(self.radius)
            .child(box_el)
            .child(text(label).text_size(self.text_size).text_color(self.text))
            .on_click(move |ui, _| toggle.get().flip(ui));
        row.focus_ring(self.focus, 2., 2.).disabled_opacity(DISABLED)
    }

    /// A switch: a pill with a knob, at the left when `on` is false and at the
    /// right when true. A press, Enter or Space flips it as a checkbox does.
    /// Its keyboard focus is a 2 px ring around the pill. Give it a [`Value`]
    /// to read and set it from outside.
    pub fn switch(&self, on: impl Into<Value<bool>>, on_change: impl FnMut(&mut Ui, bool) + 'static) -> El {
        let value = on.into();
        let on = value.get();
        let (track, knob) = (Slot::default(), Slot::default());
        let (on_fill, off_fill, puck) = (self.accent, self.border, self.knob());
        let show = {
            let (track, knob) = (track.clone(), knob.clone());
            move |ui: &mut Ui, on: bool, moves: bool| {
                if let (Some(t), Some(k)) = (track.get(), knob.get()) {
                    let (to, other) = if on { (on_fill, off_fill) } else { (off_fill, on_fill) };
                    // A view that draws the switch again has painted the pill already.
                    let from = ui.paint(t).map(|p| p.bg).filter(|&bg| bg != to).unwrap_or(other);
                    ui.set_paint(k, |p| p.transform.translate = point(if on { TRAVEL } else { 0. }, 0.));
                    if !moves {
                        ui.stop_animation(k);
                        return ui.set_bg(t, to);
                    }
                    // Not a transition of the pill, which would ease the ring of its focus too. The
                    // animation is on the knob, so that the pill's own is left to the app.
                    ui.animate(k, EASE, move |ui, _, at| ui.set_bg(t, from.lerp(to, at)));
                }
            }
        };
        let puck_el = div()
            .slot(&knob)
            .size(KNOB)
            .rounded_full()
            .bg(puck)
            .translate(if on { TRAVEL } else { 0. }, 0.)
            .transition(EASE);
        let toggle = Toggle::new(self, value, show, on_change);
        div()
            .local(&toggle)
            .slot(&toggle.get().root)
            .slot(&track)
            .role(Role::Switch)
            .access_value(AccessValue::Toggled(on))
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .w(44.)
            .h(24.)
            .px(INSET)
            .py(INSET)
            .rounded_full()
            .bg(if on { on_fill } else { off_fill })
            .focus_ring(self.focus, 2., 0.)
            .disabled_opacity(DISABLED)
            .child(puck_el)
            .on_click(move |ui, _| toggle.get().flip(ui))
    }

    /// A button with `label` that stays pressed: tinted with the accent colour while
    /// it is `on`, and as [`Theme::button`] while it is not. A press, Enter or
    /// Space flips it, shows the new state and calls `on_change` once with it.
    /// For something that is on or off and acts at once, such as Bold or a
    /// filter. A screen reader says it as a checkbox. For several side by side
    /// use [`Theme::toggle_group`], and for one of several [`Theme::segmented`].
    /// Give it a [`Value`] to read and set it from outside.
    pub fn toggle_button(
        &self,
        label: &str,
        on: impl Into<Value<bool>>,
        on_change: impl FnMut(&mut Ui, bool) + 'static,
    ) -> El {
        let ([fill, hover, pressed], edge) = (self.resting(), self.edge());
        let face = self.wordy(self.pressable(fill, hover, pressed, edge));
        let off = [fill, hover, pressed, edge];
        self.stays_pressed(face, self.button_words(label), off, on.into(), on_change)
    }

    /// A square button with an icon that stays pressed, as [`Theme::toggle_button`]
    /// does. While it is off it has no fill and no border, as [`Theme::icon_button`].
    /// `name` is what a screen reader says, such as "Bold".
    pub fn icon_toggle(
        &self,
        picture: IconId,
        name: &str,
        on: impl Into<Value<bool>>,
        on_change: impl FnMut(&mut Ui, bool) + 'static,
    ) -> El {
        let clear = Color::TRANSPARENT;
        let face = self.pressable(clear, self.hover, self.pressed, clear);
        let face = face.access_label(name).flex_shrink_0().size(self.control_height());
        self.stays_pressed(
            face,
            icon(picture).size(ICON),
            [clear, self.hover, self.pressed, clear],
            on.into(),
            on_change,
        )
    }

    /// Makes `face` a button that stays pressed, with `mark` on it. `off` are its fill, its fill under the pointer, its
    /// fill while it is held down and its edge, all for while it is off.
    fn stays_pressed(
        &self,
        face: El,
        mark: El,
        off: [Color; 4],
        value: Value<bool>,
        on_change: impl FnMut(&mut Ui, bool) + 'static,
    ) -> El {
        let on = value.get();
        let button = Slot::default();
        // The tint lies on the fill that it has while it is off, or the page would shine through that.
        let looks = [off, [ON, ON + 0.06, ON + 0.12, EDGE].map(|tint| off[0].lerp(self.accent, tint))];
        let show = {
            let button = button.clone();
            move |ui: &mut Ui, on: bool, _: bool| {
                let [fill, hover, held, edge] = looks[usize::from(on)];
                if let Some(button) = button.get() {
                    ui.set_paint(button, |p| (p.bg, p.border_color) = (fill, edge));
                    ui.set_hover(button, |r| r.bg = Some(hover));
                    ui.set_active(button, |r| r.bg = Some(held));
                }
            }
        };
        let toggle = Toggle::new(self, value, show, on_change);
        let [fill, hover, held, edge] = looks[usize::from(on)];
        face.local(&toggle)
            .slot(&toggle.get().root)
            .slot(&button)
            .role(Role::CheckBox)
            .access_value(AccessValue::Toggled(on))
            .bg(fill)
            .hover_bg(hover)
            .active_bg(held)
            .border_color(edge)
            .child(mark.text_color(self.text))
            .on_click(move |ui, _| toggle.get().flip(ui))
    }
}

/// The state of a checkbox, a switch, a button that stays pressed or a card with two sides.
pub(crate) struct Toggle<S> {
    value: Value<bool>,
    pub(crate) root: Slot,
    theme: Given<Theme>,
    /// Whether it is drawn on.
    drawn: Cell<bool>,
    /// Draws the widget on or off, and says whether it was the other way.
    draw: RefCell<S>,
    on_change: Callback<bool>,
}

impl<S: Fn(&mut Ui, bool, bool) + 'static> Toggle<S> {
    pub(crate) fn new(
        theme: &Theme,
        value: Value<bool>,
        draw: S,
        on_change: impl FnMut(&mut Ui, bool) + 'static,
    ) -> Local<Rc<Toggle<S>>> {
        let toggle = Rc::new(Toggle {
            theme: Given::new(theme.clone()),
            drawn: Cell::new(value.get()),
            value,
            root: Slot::default(),
            draw: RefCell::new(draw),
            on_change: Callback::new(on_change),
        });
        toggle.value.shown_by(&toggle);
        Local::of(&toggle)
    }

    /// Flips the value for the user, shows it and calls `on_change` with it.
    pub(crate) fn flip(&self, ui: &mut Ui) {
        let on = !self.value.get();
        self.value.put(on);
        self.show(ui, on);
        self.value.tell(ui, &self.on_change, on);
    }
}

impl<S: Fn(&mut Ui, bool, bool) + 'static> Lasting for Toggle<S> {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.draw.swap(&next.draw);
        let anew = self.theme.go_on(&next.theme);
        self.value.go_on(ui, self, &next.value, anew);
        if anew && self.drawn.get() == self.value.get() {
            // What moves just now goes on in the old colours.
            self.show(ui, self.value.get());
        }
    }
}

impl<S: Fn(&mut Ui, bool, bool)> Show<bool> for Toggle<S> {
    fn show(&self, ui: &mut Ui, on: bool) {
        if let Some(root) = self.root.get() {
            ui.set_access(root, |a| a.value = AccessValue::Toggled(on));
        }
        (self.draw.borrow())(ui, on, self.drawn.replace(on) != on);
    }
}

/// A check mark that fills the canvas it is drawn in.
pub(crate) fn check_mark(c: &mut Canvas, color: Color) {
    let (w, h) = (c.size.w, c.size.h);
    c.polyline(&[point(w * 0.2, h * 0.5), point(w * 0.42, h * 0.72), point(w * 0.8, h * 0.28)], STROKE, color);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::Theme;
    use crate::test_support::*;
    use crate::theme::ON;

    type Log = Rc<RefCell<Vec<bool>>>;

    fn logging(log: &Log) -> impl FnMut(&mut organza::Ui, bool) + 'static {
        let log = log.clone();
        move |_, on| log.borrow_mut().push(on)
    }

    #[test]
    fn a_press_on_the_box_or_the_label_flips_the_checkbox_and_calls_on_change_once() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().checkbox("Notify", false, logging(&log)));
        let (boxed, label) = (child(&ui, widget(&ui), 0), child(&ui, widget(&ui), 1));
        click_on(&mut ui, label);
        assert_eq!(*log.borrow(), vec![true]);
        click_on(&mut ui, boxed);
        assert_eq!(*log.borrow(), vec![true, false]);
    }

    #[test]
    fn enter_and_space_flip_a_focused_checkbox() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().checkbox("Notify", false, logging(&log)));
        tab(&mut ui);
        key(&mut ui, "enter");
        key(&mut ui, "space");
        assert_eq!(*log.borrow(), vec![true, false]);
    }

    #[test]
    fn the_check_mark_is_drawn_only_when_the_checkbox_is_on_and_the_box_follows_the_state() {
        let theme = Theme::light();
        let log = Log::default();
        let mut ui = ui_with(theme.checkbox("Notify", false, logging(&log)));
        let boxed = child(&ui, widget(&ui), 0);
        assert!(!mark_shown(&ui, boxed), "no mark when off");
        assert_eq!(ui.paint(boxed).map(|p| p.bg), Some(theme.surface));
        click_on(&mut ui, boxed);
        assert!(mark_shown(&ui, boxed), "the mark when on");
        assert_eq!(ui.paint(boxed).map(|p| p.bg), Some(theme.accent));
    }

    #[test]
    fn a_checkbox_that_starts_on_shows_the_mark_at_once() {
        let ui = ui_with(Theme::light().checkbox("Notify", true, |_, _| {}));
        assert!(mark_shown(&ui, child(&ui, widget(&ui), 0)));
    }

    /// Whether the check mark in the box `boxed` is shown.
    fn mark_shown(ui: &organza::Ui, boxed: organza::NodeId) -> bool {
        ui.style(child(ui, boxed, 0)).is_some_and(|s| s.display != organza::style::Display::None)
    }

    #[test]
    fn the_switch_knob_is_at_the_left_when_off_and_at_the_right_when_on() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().switch(false, logging(&log)));
        let knob = child(&ui, widget(&ui), 0);
        assert_eq!(ui.paint(knob).map(|p| p.transform.translate.x), Some(0.));
        let t = widget(&ui);
        click_on(&mut ui, t);
        assert_eq!(*log.borrow(), vec![true]);
        assert_eq!(ui.paint(knob).map(|p| p.transform.translate.x), Some(20.));
        let ui = ui_with(Theme::light().switch(true, |_, _| {}));
        assert_eq!(ui.paint(child(&ui, widget(&ui), 0)).map(|p| p.transform.translate.x), Some(20.));
    }

    /// The x of every drawn knob: a white square of 18 px.
    fn drawn_knob_xs(ui: &organza::Ui) -> Vec<f32> {
        let white = organza::Color::WHITE.pack_premul();
        (0..ui.layer_slots() as u32)
            .filter(|&l| ui.layer_live(l))
            .flat_map(|l| {
                ui.layer_instances(l)
                    .0
                    .iter()
                    .filter(|i| i.rect[2] == 18. && i.rect[3] == 18. && i.color == white)
                    .map(|i| i.rect[0])
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    #[test]
    fn the_switch_knob_and_its_pill_ease_over_120_ms() {
        let theme = Theme::light();
        let (off, on) = (theme.border, theme.accent);
        let mut ui = ui_with(theme.switch(false, |_, _| {}));
        let start = std::time::Instant::now();
        ui.advance_to(start);
        ui.prepare();
        let from = drawn_knob_xs(&ui);
        let track = widget(&ui);
        click_on(&mut ui, track);
        ui.advance_to(start);
        ui.prepare();
        let at = |ms: u64, ui: &mut organza::Ui| {
            ui.advance_to(start + std::time::Duration::from_millis(ms));
            ui.prepare();
            drawn_knob_xs(ui)[0]
        };
        assert_eq!(from, vec![3.]);
        assert_eq!(ui.paint(track).map(|p| p.bg), Some(off), "the pill has its colour of before at the start");
        let mid = at(60, &mut ui);
        assert!(ui.paint(track).is_some_and(|p| p.bg != off && p.bg != on), "and is part way too");
        assert!(mid > 3. + 1. && mid < 3. + 20. - 1., "the knob is part way at 60 ms: {mid}");
        assert!((at(120, &mut ui) - 23.).abs() < 0.01, "the knob is at the right at 120 ms");
        assert_eq!(ui.paint(track).map(|p| p.bg), Some(on), "and the pill has the colour of on");
        assert!(!ui.wants_frame(), "nothing moves any more");
    }

    #[test]
    fn a_focused_switch_shows_the_focus_ring_and_flips_with_enter() {
        let theme = Theme::light();
        let log = Log::default();
        let mut ui = ui_with(theme.switch(false, logging(&log)));
        tab(&mut ui);
        assert!(ring_is(&ui, widget(&ui), theme.focus));
        key(&mut ui, "enter");
        assert_eq!(*log.borrow(), vec![true]);
    }

    #[test]
    fn a_caller_slot_on_a_checkbox_keeps_its_box_colour_in_step_and_an_added_on_click_runs_too() {
        let theme = Theme::light();
        let slot = organza::Slot::default();
        let extra = Rc::new(std::cell::Cell::new(0));
        let e = extra.clone();
        let log = Log::default();
        let mut ui = ui_with(
            theme.checkbox("Notify", false, logging(&log)).slot(&slot).on_click(move |_, _| e.set(e.get() + 1)),
        );
        let row = widget(&ui);
        assert_eq!(slot.get(), Some(row), "the caller's slot gets the checkbox");
        click_on(&mut ui, row);
        assert_eq!(*log.borrow(), vec![true]);
        assert_eq!(extra.get(), 1, "the added on_click runs");
        assert_eq!(ui.paint(child(&ui, row, 0)).map(|p| p.bg), Some(theme.accent), "the box still follows the state");
    }

    #[test]
    fn a_caller_on_click_on_a_switch_runs_with_its_toggle() {
        let extra = Rc::new(std::cell::Cell::new(0));
        let e = extra.clone();
        let log = Log::default();
        let mut ui = ui_with(Theme::light().switch(false, logging(&log)).on_click(move |_, _| e.set(e.get() + 1)));
        let pill = widget(&ui);
        click_on(&mut ui, pill);
        assert_eq!((log.borrow().clone(), extra.get()), (vec![true], 1));
    }

    #[test]
    fn the_box_lines_up_with_the_left_edge_of_its_column() {
        let ui = ui_with(organza::div().w(120.).flex_col().child(Theme::light().checkbox("Notify", false, |_, _| {})));
        let column = widget(&ui);
        let row = child(&ui, column, 0);
        assert_eq!(ui.bounds(child(&ui, row, 0)).map(|b| b.x), ui.bounds(column).map(|b| b.x));
    }

    #[test]
    fn the_focus_ring_sits_2_px_outside_the_row_and_nothing_moves() {
        let theme = Theme::light();
        let mut ui = ui_with(organza::div().w(120.).flex_col().child(theme.checkbox("Notify", false, |_, _| {})));
        let row = child(&ui, widget(&ui), 0);
        let (boxed, label) = (child(&ui, row, 0), child(&ui, row, 1));
        let before = (ui.bounds(row), ui.bounds(boxed), ui.bounds(label));
        tab(&mut ui);
        assert_eq!((ui.bounds(row), ui.bounds(boxed), ui.bounds(label)), before, "nothing moves when the ring shows");
        assert_eq!(ring_around(&ui, row, theme.focus, 4.), Some(theme.radius + 4.), "2 px gap and 2 px wide");
    }

    #[test]
    fn a_checkbox_is_centred_across_a_flex_row_like_its_neighbours() {
        let ui = ui_with(
            organza::div()
                .flex_row()
                .items_center()
                .h(60.)
                .child(Theme::light().checkbox("Notify", false, |_, _| {}))
                .child(organza::div().w(10.).h(20.)),
        );
        let (row, neighbour) = (child(&ui, widget(&ui), 0), child(&ui, widget(&ui), 1));
        let (r, n) = (ui.bounds(row).expect("laid out"), ui.bounds(neighbour).expect("laid out"));
        assert!((r.y + r.h / 2. - (n.y + n.h / 2.)).abs() < 0.01, "{r:?} {n:?}");
    }

    #[test]
    fn a_press_anywhere_in_the_row_toggles_it() {
        let log = Log::default();
        let mut ui =
            ui_with(organza::div().w(120.).flex_col().child(Theme::light().checkbox("Notify", false, logging(&log))));
        let row = child(&ui, widget(&ui), 0);
        let b = ui.bounds(row).expect("laid out");
        click(&mut ui, organza::point(b.x + b.w - 3., b.y + b.h / 2.));
        assert_eq!(*log.borrow(), vec![true]);
    }

    #[test]
    fn a_focused_checkbox_shows_a_2_px_ring_and_no_fill() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.checkbox("Notify", false, |_, _| {}));
        let row = widget(&ui);
        let size = ui.layout_size(row);
        tab(&mut ui);
        assert!(ring_around(&ui, row, theme.focus, 4.).is_some());
        assert!(!filled_with(&ui, row, theme.focus), "no fill in the focus colour");
        assert_eq!(ui.layout_size(row), size, "the size does not change");
        assert_eq!(ui.paint(child(&ui, row, 0)).map(|p| p.bg), Some(theme.surface), "the box keeps its colour");
    }

    #[test]
    fn in_a_narrow_row_a_checkbox_keeps_its_box_and_its_label_wraps() {
        let theme = Theme::light();
        let ui = ui_with(organza::div().w(60.).flex_row().child(theme.checkbox(
            "A long label that must wrap",
            false,
            |_, _| {},
        )));
        let row = child(&ui, widget(&ui), 0);
        assert_eq!(ui.layout_size(child(&ui, row, 0)).map(|s| (s.w, s.h)), Some((18., 18.)));
        let label = child(&ui, row, 1);
        assert!(
            ui.bounds(label).is_some_and(|b| b.h > theme.text_size * 1.5),
            "the label is on more than one line: {:?}",
            ui.bounds(label)
        );
    }

    #[test]
    fn in_a_narrow_row_a_switch_keeps_its_size() {
        let ui = ui_with(organza::div().w(20.).flex_row().child(Theme::light().switch(false, |_, _| {})));
        let pill = child(&ui, widget(&ui), 0);
        assert_eq!(ui.layout_size(pill).map(|s| (s.w, s.h)), Some((44., 24.)));
    }

    #[test]
    fn a_caller_slot_and_the_switch_slot_both_get_the_switch_and_its_colour_follows_the_state() {
        let theme = Theme::light();
        let slot = organza::Slot::default();
        let log = Log::default();
        let mut ui = ui_with(theme.switch(false, logging(&log)).slot(&slot));
        let pill = widget(&ui);
        assert_eq!(slot.get(), Some(pill), "the caller's slot gets the switch");
        click_on(&mut ui, pill);
        ui.advance_to(std::time::Instant::now() + super::EASE * 2);
        ui.prepare();
        assert_eq!(ui.paint(pill).map(|p| p.bg), Some(theme.accent), "the pill is drawn in the on colour");
        assert_eq!(ui.paint(child(&ui, pill, 0)).map(|p| p.transform.translate.x), Some(20.));
    }

    #[test]
    fn a_focused_switch_keeps_its_44_by_24_size_and_its_pill_is_not_filled_with_the_focus() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.switch(false, |_, _| {}));
        let track = widget(&ui);
        let size = ui.layout_size(track);
        tab(&mut ui);
        assert!(ring_is(&ui, track, theme.focus));
        assert!(!filled_with(&ui, track, theme.focus));
        assert_eq!(ui.layout_size(track), size);
    }

    #[test]
    fn a_toggle_button_keeps_a_tint_of_the_accent_colour_until_the_next_press() {
        let theme = Theme::light();
        let log = Log::default();
        let mut ui = ui_with(theme.toggle_button("Bold", false, logging(&log)));
        let button = widget(&ui);
        assert!(filled_with(&ui, button, theme.surface));
        click_on(&mut ui, button);
        move_to(&mut ui, organza::point(390., 290.));
        assert!(filled_with(&ui, button, theme.surface.lerp(theme.accent, ON)));
        assert!(!filled_with(&ui, button, theme.accent), "the full accent is for the main button of a view");
        ui.focus(button);
        key(&mut ui, "space");
        assert!(filled_with(&ui, button, theme.surface));
        assert_eq!(*log.borrow(), [true, false]);
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn a_toggle_button_that_is_held_down_has_a_fill_that_its_words_stand_out_from() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.toggle_button("Bold", false, |_, _| {}));
        let (button, at) = (widget(&ui), centre(&ui, widget(&ui)));
        for fill in [theme.pressed, theme.surface.lerp(theme.accent, ON + 0.12), theme.pressed] {
            press(&mut ui, at);
            assert!(filled_with(&ui, button, fill));
            release(&mut ui, at);
        }
        let mut ui = ui_with(theme.icon_toggle(an_icon(), "Bold", true, |_, _| {}));
        press(&mut ui, organza::point(10., 10.));
        assert!(filled_with(&ui, widget(&ui), theme.accent.opacity(ON + 0.12)), "also one that is on from the start");
    }

    #[test]
    fn an_icon_toggle_is_as_large_as_an_icon_button_and_has_a_name_and_a_state() {
        let (theme, on) = (Theme::light(), crate::Value::new(true));
        let row = organza::div().flex_row().items_start();
        let row = row.child(theme.icon_toggle(an_icon(), "Bold", &on, |_, _| {}));
        let mut ui = ui_with(row.child(theme.icon_button(an_icon(), "Close")));
        let [toggle, button] = [0, 1].map(|index| child(&ui, widget(&ui), index));
        assert_eq!(ui.layout_size(toggle), ui.layout_size(button));
        assert!(filled_with(&ui, toggle, theme.on_fill()));
        let heard = |ui: &organza::Ui| {
            let node = ui.access_tree().remove(0);
            (node.role, node.label, node.value)
        };
        assert_eq!(heard(&ui), (organza::Role::CheckBox, "Bold".into(), organza::AccessValue::Toggled(true)));
        on.set(&mut ui, false);
        ui.prepare();
        assert_eq!(heard(&ui).2, organza::AccessValue::Toggled(false));
        assert!(!filled_with(&ui, toggle, theme.accent));
    }
}
