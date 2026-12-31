//! Widgets for data that lives: a globe with places and the ways between them, the days of a year by how much there was on
//! each, and ribbons that show how much goes from where to where.

mod globe;
mod heatmap;
mod ribbons;
#[cfg(test)]
mod tests;

pub use globe::{Globe, GlobePlace};
pub use heatmap::DayHeatmap;
pub use ribbons::FlowRibbons;

use std::cell::Cell;
use std::rc::Rc;

use organza::style::Display;
use organza::{
    AccessValue, Color, El, FONT_SEMIBOLD, Key, Lasting, Local, Point, Role, Size, Slot, Ui, div, point, text,
};

use crate::Theme;

/// The size of small words as a share of the theme's text, and the height of a line of them.
const SMALL: f32 = 0.8;
const LINE: f32 = 16.;

/// The size of small words.
fn small(theme: &Theme) -> f32 {
    theme.text_size * SMALL
}

/// An element without a look, as large as what it lies in, that calls `f` when that has another size, and once at first.
fn on_size(f: impl Fn(&mut Ui, Size) + 'static) -> El {
    // Only what scrolls is told of its size, and there is nothing in it.
    div()
        .access_hidden()
        .ignore_pointer()
        .absolute()
        .left(0.)
        .top(0.)
        .size_full()
        .overflow_y_scroll()
        .on_scroll_metrics(move |ui, id, _| {
            if let Some(size) = ui.layout_size(id) {
                f(ui, size);
            }
        })
}

/// The words at a mark, in a small box that moves with it.
#[derive(Default)]
struct Tip {
    root: Slot,
    strong: Slot,
    soft: Slot,
    /// Whether it has words.
    says: Cell<bool>,
}

impl Tip {
    fn el(&self, theme: &Theme) -> El {
        let (ink, size) = (theme.background, small(theme) + 1.);
        let word = |slot: &Slot| text("").slot(slot).whitespace_nowrap().tabular_numbers().text_size(size);
        div()
            .slot(&self.root)
            .ignore_pointer()
            .access_hidden()
            .absolute()
            .left(0.)
            .top(0.)
            .flex_row()
            .gap(8.)
            .px(11.)
            .py(7.)
            .rounded(theme.radius.min(12.))
            .bg(theme.text)
            .shadow(Color::BLACK.opacity(0.2), point(0., 4.), 14., -2.)
            .opacity(0.)
            .child(word(&self.strong).font_weight(FONT_SEMIBOLD).text_color(ink))
            .child(word(&self.soft).text_color(ink.opacity(0.68)))
    }

    /// Says other words.
    fn say(&self, ui: &mut Ui, strong: &str, soft: &str) {
        for (slot, words) in [(&self.strong, strong), (&self.soft, soft)] {
            if let Some(id) = slot.get() {
                ui.set_text(id, words);
                let shows = if words.is_empty() { Display::None } else { Display::Block };
                ui.set_style(id, |s| s.display = shows);
            }
        }
        self.says.set(true);
        ui.layout();
    }

    /// Puts the box over `at`, `away` from it, or under it where there is no room. It stays within the width of `room`.
    /// `shown` is how much of it is seen, from 0 to 1.
    fn put(&self, ui: &mut Ui, at: Point, away: f32, room: Size, shown: f32) {
        if shown <= 0. {
            return self.hide(ui);
        }
        let Some(root) = self.root.get() else { return };
        let Some(own) = ui.layout_size(root) else { return };
        let left = (at.x - own.w / 2.).min(room.w - own.w).max(0.);
        let over = at.y - away - own.h;
        let top = if over < -own.h { at.y + away } else { over };
        ui.set_paint(root, |p| {
            p.opacity = shown;
            p.transform.translate = point(left, top + (1. - shown) * 5.);
        });
    }

    fn hide(&self, ui: &mut Ui) {
        if !self.says.take() {
            return;
        }
        if let Some(root) = self.root.get() {
            ui.set_paint(root, |p| (p.opacity, p.transform.translate) = (0., Point::default()));
        }
        for id in [&self.strong, &self.soft].into_iter().filter_map(Slot::get) {
            ui.set_text(id, "");
            ui.set_style(id, |s| s.display = Display::Block);
        }
    }
}

/// What the keyboard does with a widget.
#[derive(Default)]
struct Keyboard {
    /// Whether the focus shows that it is here.
    is_here: Cell<bool>,
    /// The part to mark once it does.
    wanted: Cell<Option<usize>>,
}

/// A widget of which the user marks one part at a time, with the pointer, a finger or the keys, to read what it says.
trait Marks: Lasting {
    fn marked(&self) -> Option<usize>;

    fn keyboard(&self) -> &Keyboard;

    /// Marks the part `at`, or none, and shows that.
    fn mark(self: &Rc<Self>, ui: &mut Ui, at: Option<usize>);

    /// The part at a point of the widget.
    fn at(&self, ui: &Ui, p: Point) -> Option<usize>;

    /// The part that the keyboard comes to first. None when there is no part.
    fn first(&self) -> Option<usize>;

    /// Where a key goes from the part `at`.
    fn walk(&self, key: &str, at: usize) -> Option<usize>;

    /// Notes where the pointer is, or that it is gone.
    fn pointer(self: &Rc<Self>, _: &mut Ui, _: Option<Point>) {}

    /// Brings a part that a key has marked to where it is seen.
    fn reveal(self: &Rc<Self>, _: &mut Ui, _: usize) {}
}

/// Where a key goes in a row of `count` parts.
fn along(key: &str, at: usize, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    match key {
        "right" | "down" => Some((at + 1).min(last)),
        "left" | "up" => Some(at.saturating_sub(1)),
        "home" => Some(0),
        "end" => Some(last),
        _ => None,
    }
}

/// `el` with the handlers that mark the parts of the widget `shared`, of which it is the root.
fn marks<S: Marks>(el: El, shared: &Local<Rc<S>>, theme: &Theme) -> El {
    let (moved, left, pressed, keys, focused) =
        (shared.clone(), shared.clone(), shared.clone(), shared.clone(), shared.clone());
    el.local(shared)
        .keep_children()
        .role(Role::Image)
        .focusable()
        .focus_ring(theme.focus, 2., 2.)
        .on_move(move |ui, _, p| {
            if !ui.pointer_is_finger() {
                let state = moved.get();
                state.pointer(ui, Some(p));
                let at = state.at(ui, p);
                if at != state.marked() {
                    state.mark(ui, at);
                }
            }
        })
        .on_hover(move |ui, _, on| {
            // A finger that is gone leaves what it asked for.
            if !on && !ui.pointer_is_finger() {
                left.get().pointer(ui, None);
                left.get().mark(ui, None);
            }
        })
        // A finger may only scroll the page from here. A tap marks a part, and a second one puts the mark away.
        .on_any_press(move |ui, id, _| {
            if !ui.pointer_is_finger() {
                return;
            }
            let (Some(p), Some(own)) = (ui.pointer(), ui.drawn_bounds(id)) else { return };
            let state = pressed.get();
            let at = state.at(ui, point(p.x - own.x, p.y - own.y));
            state.mark(ui, at.filter(|_| at != state.marked()));
        })
        .on_focus_visible(move |ui, _, on| {
            let state = focused.get();
            let keyboard = state.keyboard();
            keyboard.is_here.set(on);
            let wanted = keyboard.wanted.take().or(state.marked()).or(state.first());
            let at = wanted.filter(|_| on);
            state.mark(ui, at);
            if let Some(at) = at {
                state.reveal(ui, at);
            }
        })
        .on_key(move |ui, id, key: &Key| {
            let state = keys.get();
            if key.modifiers() != Default::default() {
                return false;
            }
            let to = match (key.name.as_str(), state.marked()) {
                ("escape", Some(_)) => None,
                (name, Some(at)) => match state.walk(name, at) {
                    Some(to) => Some(to),
                    None => return false,
                },
                (name, None) => match state.first() {
                    Some(first) if state.walk(name, first).is_some() => Some(first),
                    _ => return false,
                },
            };
            match to {
                // After a press it has the focus and does not show it. The mark goes when the focus that shows goes.
                Some(_) if !state.keyboard().is_here.get() => {
                    state.keyboard().wanted.set(to);
                    ui.focus_visible(id);
                }
                _ => state.mark(ui, to),
            }
            if let Some(to) = to {
                state.reveal(ui, to);
            }
            true
        })
}

/// Has a screen reader say what is marked.
fn tell(ui: &mut Ui, root: &Slot, strong: &str, soft: &str) {
    let words = [strong, soft].into_iter().filter(|words| !words.is_empty()).collect::<Vec<_>>().join(": ");
    if let Some(root) = root.get() {
        ui.set_access(root, |a| a.value = if words.is_empty() { AccessValue::None } else { AccessValue::Text(words) });
    }
}
