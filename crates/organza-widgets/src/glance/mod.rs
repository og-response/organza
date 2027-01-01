//! Widgets that say one thing at a glance, for the cards of a dashboard: small charts, dials, levels, a sound, a pulse,
//! days, a countdown and a way on a map. Each moves to what it is told, and rests.

mod bars;
mod countdown;
mod days;
mod dial;
mod dots;
mod eyes;
mod grip;
mod journey;
mod level;
mod map;
mod moving;
mod pace;
mod people;
mod play;
mod pulse;
mod ring;
mod spark;
#[cfg(test)]
mod tests;
mod wave;

use organza::{Canvas, Color, Corners, El, NodeId, Point, Rect, Shadow, Size, Ui, div, point};

use crate::Theme;

pub use eyes::Eyes;
pub use map::RoutePlan;
pub use pace::PaceOptions;
pub use pulse::PulseLine;

/// `value` between 0 and 1, and 0 for NaN.
fn unit(value: f32) -> f32 {
    if value.is_nan() { 0. } else { value.clamp(0., 1.) }
}

/// A dot of `radius` around `p`.
pub(crate) fn dot(c: &mut Canvas, p: Point, radius: f32, color: Color) {
    let square = Rect::new(p.x - radius, p.y - radius, 2. * radius, 2. * radius);
    c.rounded_rect(square, Corners::all(radius), color);
}

/// A dot with a ring of the colour behind it and a light around that, which marks where a line is now.
fn marker(c: &mut Canvas, p: Point, radius: f32, color: Color, behind: Color) {
    dot(c, p, radius * 2.4, color.opacity(0.18));
    dot(c, p, radius * 1.5, behind);
    dot(c, p, radius, color);
}

/// Calls `f` with the size of what this is in, now and as that changes.
pub(crate) fn on_size(f: impl Fn(&mut Ui, Size) + 'static) -> El {
    let sized = move |ui: &mut Ui, id: NodeId, _| {
        if let Some(size) = ui.parent(id).and_then(|parent| ui.layout_size(parent)) {
            f(ui, size);
        }
    };
    div()
        .access_hidden()
        .ignore_pointer()
        .absolute()
        .left(0.)
        .right(0.)
        .top(0.)
        .bottom(0.)
        .overflow_y_scroll()
        .on_scroll_metrics(sized)
}

/// An element without a look that calls `f` when the width of what it lies in changes, and once at first.
pub(crate) fn on_width(f: impl Fn(&mut Ui, f32) + 'static) -> El {
    // Only what scrolls is told of its size, and nothing in it is larger than it is.
    let sized = move |ui: &mut Ui, id: NodeId, _| {
        if let Some(size) = ui.layout_size(id) {
            f(ui, size.w);
        }
    };
    div()
        .access_hidden()
        .ignore_pointer()
        .absolute()
        .left(0.)
        .right(0.)
        .top(0.)
        .h(1.)
        .overflow_y_scroll()
        .on_scroll_metrics(sized)
}

impl Theme {
    /// A card without an edge, which soft shadows lift from the page: round corners and more room than
    /// [`Theme::card`] has. For the cards of a dashboard, on a page in the background colour. Chain what is in it with
    /// `child`: the children stand under each other, 12 px apart.
    pub fn soft_card(&self) -> El {
        if !self.has_borders {
            return self.card().p(20.);
        }
        let ink = |share: f32| Color::BLACK.opacity(share);
        let shadow = |share, y, blur, spread| Shadow::new(ink(share), point(0., y), blur, spread);
        self.card().p(20.).rounded(self.radius + 12.).border(0.).shadows([
            shadow(0.05, 0., 0., 1.),
            shadow(0.06, 2., 4., 0.),
            shadow(0.08, 14., 32., -10.),
        ])
    }
}
