//! Boards that people work on: cards in columns, nodes with links between them, and a plan by days. All that is on them
//! is carried by the pointer or by the keys.

mod board;
mod graph;
mod plan;
#[cfg(test)]
mod tests;

pub use board::{BoardCard, BoardColumn, BoardMove};
pub use graph::{GraphLayout, GraphLink, GraphNode, GraphOptions};
pub use plan::{PlanSpan, PlanTask};

use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto, Style};
use organza::{Canvas, Color, El, NodeId, Point, Rect, Shadow, Size, Ui, div, point};

use crate::Theme;
use crate::effects::follow::Spring;

/// How far the pointer goes before a press carries something, and how far a finger does before it scrolls.
const SLACK: f32 = 5.;
const FINGER_SLACK: f32 = 8.;
/// How long a finger rests on something before it carries that.
const REST: Duration = Duration::from_millis(280);
/// How near to an edge of the view something that is carried makes it scroll, and how fast at most, a second.
const EDGE: f32 = 44.;
const FASTEST: f32 = 900.;

/// What became of a press on something that can be carried.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Grasp {
    /// It may still be a click.
    Pressed,
    Carried,
    /// A finger that scrolls.
    Scrolls,
}

impl Grasp {
    /// What a press is after the pointer went to `at` from where it came `down`.
    fn after(self, ui: &Ui, down: Point, at: Point) -> Grasp {
        let far = (at.x - down.x).hypot(at.y - down.y);
        match self {
            Grasp::Pressed if ui.pointer_is_finger() && far >= FINGER_SLACK => Grasp::Scrolls,
            Grasp::Pressed if !ui.pointer_is_finger() && far >= SLACK => Grasp::Carried,
            _ => self,
        }
    }
}

/// A place that glides to another one.
#[derive(Clone, Copy, Debug, Default)]
struct Spot {
    x: Spring,
    y: Spring,
}

impl Spot {
    fn aim(&mut self, to: Point) {
        (self.x.aim, self.y.aim) = (to.x, to.y);
    }

    /// Puts it somewhere, from where it goes on to its aim.
    fn put(&mut self, at: Point) {
        let aim = self.end();
        (self.x, self.y) = (Spring::at(at.x), Spring::at(at.y));
        self.aim(aim);
    }

    fn now(&self) -> Point {
        point(self.x.now, self.y.now)
    }

    fn end(&self) -> Point {
        point(self.x.aim, self.y.aim)
    }

    /// How far it is from its aim.
    fn off(&self) -> Point {
        point(self.x.now - self.x.aim, self.y.now - self.y.aim)
    }

    /// Moves on by `secs`, or to its aim at once without them. Returns whether it goes on.
    fn step(&mut self, secs: Option<f32>, quick: f32, calm: f32) -> bool {
        step(&mut self.x, secs, quick, calm, 0.1) | step(&mut self.y, secs, quick, calm, 0.1)
    }
}

/// Moves `spring` on by `secs`, or to its aim at once without them. Returns whether it goes on.
fn step(spring: &mut Spring, secs: Option<f32>, quick: f32, calm: f32, near: f32) -> bool {
    match secs {
        Some(secs) => spring.step(secs, quick, calm),
        None => spring.jump(),
    }
    !spring.rests(near)
}

/// Changes the style of a node only when that makes a difference, as each change lays its parent out again.
fn restyle(ui: &mut Ui, node: NodeId, f: impl FnOnce(&mut Style)) {
    let Some(before) = ui.style(node) else { return };
    let mut next = before.clone();
    f(&mut next);
    if next != *before {
        ui.set_style(node, |s| *s = next);
    }
}

/// Puts an absolute node at `at`, and gives it a width and a height where there is one.
fn lay(ui: &mut Ui, node: NodeId, at: Point, wide: Option<f32>, high: Option<f32>) {
    restyle(ui, node, |s| {
        s.inset.left = LengthPercentageAuto::Length(at.x);
        s.inset.top = LengthPercentageAuto::Length(at.y);
        s.size.width = wide.map_or(s.size.width, Dimension::Length);
        s.size.height = high.map_or(s.size.height, Dimension::Length);
    });
}

/// Changes the words of a text only when they are other ones.
fn rewrite(ui: &mut Ui, node: Option<NodeId>, words: &str) {
    if let Some(node) = node.filter(|&node| ui.text(node) != Some(words)) {
        ui.set_text(node, words);
    }
}

/// An element without a look that calls `f` with the size of what it lies in when that changes, and once at first.
fn on_size(f: impl Fn(&mut Ui, Size) + 'static) -> El {
    // Only what scrolls is told of its size, and nothing in it is larger than it is.
    let sized = move |ui: &mut Ui, id: NodeId, _| {
        if let Some(size) = ui.layout_size(id) {
            f(ui, size);
        }
    };
    let el = div().access_hidden().ignore_pointer().absolute().left(0.).right(0.).top(0.).bottom(0.);
    el.overflow_y_scroll().on_scroll_metrics(sized)
}

/// Scrolls `view` when `at`, where something is carried, is near to one of its edges: the nearer, the faster. `secs` is
/// the time since the last frame. Returns whether it scrolled.
fn scroll_near_edge(ui: &mut Ui, view: NodeId, at: Point, secs: f32) -> bool {
    let (Some(r), Some(x), Some(y)) = (ui.bounds(view), ui.scroll_x(view), ui.scroll_y(view)) else { return false };
    let pull = |from: f32, to: f32, at: f32| {
        let edge = EDGE.min((to - from) / 4.).max(1.);
        let by = (at - to + edge).max(0.) - (from + edge - at).max(0.);
        (by / edge).clamp(-1., 1.) * FASTEST * secs
    };
    let (dx, dy) = (pull(r.x, r.right(), at.x), pull(r.y, r.bottom(), at.y));
    if dx != 0. {
        ui.scroll_to_x(view, x + dx);
    }
    if dy != 0. {
        ui.scroll_to(view, y + dy);
    }
    (ui.scroll_x(view), ui.scroll_y(view)) != (Some(x), Some(y))
}

/// Scrolls `view` as a finger that moved by `by` does.
fn scroll_by_finger(ui: &mut Ui, view: NodeId, by: Point) {
    if let (Some(x), Some(y)) = (ui.scroll_x(view), ui.scroll_y(view)) {
        ui.scroll_to_x(view, x - by.x);
        ui.scroll_to(view, y - by.y);
    }
}

/// How light a colour looks, from 0 to 1, near enough to tell a dark theme from a light one.
fn light(color: Color) -> f32 {
    0.3 * color.r + 0.59 * color.g + 0.11 * color.b
}

impl Theme {
    fn is_dark(&self) -> bool {
        light(self.surface) < 0.5
    }

    /// The fill of what cards lie on: a little darker than they are, in both kinds of themes.
    fn plate(&self) -> Color {
        if self.is_dark() { self.background.lerp(self.surface, 0.42) } else { self.hover }
    }
}

/// The shadows of something that lies on a board, `lifted` from 0 to 1. In a dark theme the first one is a light edge, as a
/// shadow does not show there.
fn shadows(theme: &Theme, lifted: f32) -> [Shadow; 3] {
    let edge = Shadow::new(theme.text.opacity(0.1), Point::default(), 0., 1.);
    let shadow = |share: f32, y: f32, blur: f32, spread: f32| {
        Shadow::new(Color::BLACK.opacity(share), point(0., y), blur, spread)
    };
    let to = |from: f32, to: f32| from + (to - from) * lifted.clamp(0., 1.);
    [
        if theme.is_dark() { edge } else { shadow(to(0.05, 0.04), 0., 0., 1.) },
        shadow(to(0.07, 0.08), to(1., 4.), to(3., 8.), 0.),
        shadow(to(0.05, 0.22), to(4., 20.), to(12., 38.), to(-4., -8.)),
    ]
}

/// A dashed line inside the edge of the box, with round corners: where something that is carried will lie.
fn dashed_box(c: &mut Canvas, radius: f32, color: Color) {
    let r = Rect::new(1., 1., c.size.w - 2., c.size.h - 2.);
    let (radius, width) = (radius.min(r.w / 2.).min(r.h / 2.).max(0.), 1.5);
    let quarter = std::f32::consts::FRAC_PI_2;
    c.rounded_rect(r, organza::Corners::all(radius), color.opacity(0.07));
    for (a, b) in [
        (point(r.x + radius, r.y), point(r.right() - radius, r.y)),
        (point(r.right(), r.y + radius), point(r.right(), r.bottom() - radius)),
        (point(r.right() - radius, r.bottom()), point(r.x + radius, r.bottom())),
        (point(r.x, r.bottom() - radius), point(r.x, r.y + radius)),
    ] {
        // As many dashes as fit, so that each side begins and ends with a gap of the same length.
        let long = (b.x - a.x).hypot(b.y - a.y);
        let count = (long / 10.).round().max(1.);
        let (dash, gap) = (0.55 * long / count, 0.45 * long / count);
        let off = gap / 2. / long.max(1.);
        let from = point(a.x + (b.x - a.x) * off, a.y + (b.y - a.y) * off);
        c.dashed_line(from, b, width, dash, gap, color);
    }
    for (corner, x, y) in [
        (0., r.right() - radius, r.y + radius),
        (1., r.right() - radius, r.bottom() - radius),
        (2., r.x + radius, r.bottom() - radius),
        (3., r.x + radius, r.y + radius),
    ] {
        c.arc(point(x, y), radius, (corner + 0.2) * quarter, 0.6 * quarter, width, color);
    }
}
