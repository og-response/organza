//! Two pictures of one thing, with a handle between them.

use std::rc::Rc;
use std::time::Duration;

use organza::style::LengthPercentageAuto::{Length, Percent};
use organza::style::{Dimension, Display, Style};
use organza::{
    AccessValue, Canvas, Color, Cursor, DragEvent, DragPhase, El, Lasting, Local, Role, Slot, Ui, canvas, div, point,
    rgb,
};

use crate::callback::Callback;
use crate::theme::DISABLED;
use crate::value::Show;
use crate::{Theme, Value};

/// The side of the round handle, and the width of the line that it is on.
const KNOB: f32 = 36.;
const LINE: f32 = 2.;
/// The arrows on the handle. It is white in every theme, as it lies on a picture and not on the page.
const INK: u32 = 0x27272a;
/// How far an arrow key moves the line.
const STEP: f32 = 0.05;
/// Less than this of the first picture is nothing.
const LEAST: f32 = 0.001;
/// How much larger the handle is while it is held, and how long it takes to get so.
const HELD: f32 = 1.12;
const GROW: Duration = Duration::from_millis(120);

struct Shared {
    at: Value<f32>,
    root: Slot,
    /// What cuts the first picture, and the picture in it.
    cut: Slot,
    before: Slot,
    line: Slot,
    knob: Slot,
    on_change: Callback<f32>,
}

/// A value from 0 to 1, or 0 for NaN.
fn share(v: f32) -> f32 {
    if v.is_nan() { 0. } else { v.clamp(0., 1.) }
}

/// Lays out the cut for the line at `at`.
fn cut(s: &mut Style, at: f32) {
    s.size.width = Dimension::Percent(at);
    s.display = if at < LEAST { Display::None } else { Display::Block };
}

/// Has the picture in the cut stay as wide as the widget.
fn whole(s: &mut Style, at: f32) {
    s.size.width = Dimension::Percent(1. / at.max(LEAST));
}

impl Shared {
    /// Moves the line for the user.
    fn set(&self, ui: &mut Ui, at: f32) {
        let at = share(at);
        if self.at.put(at) {
            self.show(ui, at);
            self.at.tell(ui, &self.on_change, at);
        }
    }

    fn hold(&self, ui: &mut Ui, held: bool) {
        if let Some(knob) = self.knob.get() {
            ui.set_paint(knob, |p| p.transform.scale = if held { HELD } else { 1. });
        }
    }
}

impl Lasting for Shared {
    fn fits(&self, next: &Self) -> bool {
        self.at.fits(&next.at)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.at.go_on(ui, self, &next.at, false);
    }
}

impl Show<f32> for Shared {
    fn show(&self, ui: &mut Ui, at: f32) {
        if let Some(root) = self.root.get() {
            ui.set_access(root, |a| a.value = AccessValue::Number { now: at, min: 0., max: 1. });
        }
        if let (Some(outer), Some(before), Some(line)) = (self.cut.get(), self.before.get(), self.line.get()) {
            ui.set_style(outer, |s| cut(s, at));
            ui.set_style(before, |s| whole(s, at));
            ui.set_style(line, |s| s.inset.left = Percent(at));
        }
    }
}

/// The two arrow heads on the handle.
fn arrows(c: &mut Canvas) {
    let (x, y) = (c.size.w / 2., c.size.h / 2.);
    for side in [-1., 1.] {
        let head = [point(x + side * 5., y - 4.5), point(x + side * 9.5, y), point(x + side * 5., y + 4.5)];
        c.polyline(&head, 2., rgb(INK));
    }
}

impl Theme {
    /// Two pictures of one thing on each other with a line between them, `before` on its left and `after` on its right: a
    /// photo and what was made of it, or an old page and the new one. `at` is where the line is, from 0 for `after` alone to
    /// 1 for `before` alone. A press or a drag anywhere on them moves the line, and so do the arrow keys, Home and End. Then
    /// `on_change` is called with its place. Both pictures fill the widget and get its
    /// corners, so give it a size. Give it an `access_label`,
    /// and a [`Value`] to read and set the line from outside.
    ///
    /// ```
    /// use organza::{div, rgb};
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::light();
    /// let (raw, graded) = (div().bg(rgb(0x808080)), div().bg(rgb(0xf97316)));
    /// let photo = theme.before_after(raw, graded, 0.5, |_, at| println!("{at}")).w(480.).h(320.);
    /// # let _ = photo.access_label("Colours of the photo");
    /// ```
    pub fn before_after(
        &self,
        before: impl Into<El>,
        after: impl Into<El>,
        at: impl Into<Value<f32>>,
        on_change: impl FnMut(&mut Ui, f32) + 'static,
    ) -> El {
        let held = at.into().cleaned(share);
        let at = held.get();
        let shared = Rc::new(Shared {
            at: held,
            root: Slot::default(),
            cut: Slot::default(),
            before: Slot::default(),
            line: Slot::default(),
            knob: Slot::default(),
            on_change: Callback::new(on_change),
        });
        shared.at.shown_by(&shared);
        let radius = self.radius + 4.;
        let before = div()
            .slot(&shared.before)
            .absolute()
            .left(0.)
            .top(0.)
            .h_full()
            .style(|s| whole(s, at))
            .child(before.into().size_full().rounded(radius));
        let before = div()
            .slot(&shared.cut)
            .absolute()
            .left(0.)
            .top(0.)
            .bottom(0.)
            .overflow_hidden()
            .style(|s| cut(s, at))
            .child(before);
        let shade = Color::BLACK.opacity(0.35);
        let knob = canvas(arrows)
            .slot(&shared.knob)
            .flex_shrink_0()
            .size(KNOB)
            .rounded_full()
            .bg(Color::WHITE)
            .shadow(shade, point(0., 1.), 6., 0.)
            .transition(GROW);
        let stroke = div().absolute().left((KNOB - LINE) / 2.).top(0.).bottom(0.).w(LINE).bg(Color::WHITE);
        let stroke = stroke.shadow(shade, point(0., 0.), 5., 0.);
        let line = div()
            .slot(&shared.line)
            .absolute()
            .top(0.)
            .bottom(0.)
            .w(KNOB)
            .flex_col()
            .justify_center()
            .style(|s| (s.inset.left, s.margin.left) = (Percent(at), Length(-KNOB / 2.)))
            .child(stroke)
            .child(knob);
        let root = shared.root.clone();
        let shared = Local::of(&shared);
        let (drag, keys) = (shared.clone(), shared.clone());
        div()
            .local(&shared)
            .slot(&root)
            .role(Role::Slider)
            .access_value(AccessValue::Number { now: at, min: 0., max: 1. })
            .relative()
            .min_w_0()
            .overflow_hidden()
            .rounded(radius)
            .focusable()
            .cursor(Cursor::ResizeX)
            .focus_ring(self.focus, 2., 2.)
            .disabled_opacity(DISABLED)
            .child(after.into().size_full().rounded(radius))
            .child(before)
            .child(line)
            .on_drag(move |ui, id, event: DragEvent| {
                let shared = drag.get();
                shared.hold(ui, event.phase != DragPhase::End);
                let width = ui.layout_size(id).map_or(0., |s| s.w);
                if event.phase != DragPhase::End && width > 0. {
                    shared.set(ui, event.local.x / width);
                }
            })
            .on_key(move |ui, _, key| {
                let shared = keys.get();
                let at = shared.at.get();
                let to = match key.name.as_str() {
                    "left" | "down" => at - STEP,
                    "right" | "up" => at + STEP,
                    "home" => 0.,
                    "end" => 1.,
                    _ => return false,
                };
                shared.set(ui, to);
                true
            })
    }
}
