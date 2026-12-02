//! The keyboard focus outline: a ring of 2 px in the focus colour that sits
//! inside the widget's own box, so that it adds no size and is never cut off
//! by a scroll area next to it.

use weft::{Color, El};

/// The width of the outline, in logical pixels.
pub(crate) const WIDTH: f32 = 2.;

/// Gives `el` the outline: a border of [`WIDTH`] that is clear until the
/// keyboard focuses `el`, then takes the colour `focus`. Children of `el` are
/// laid out inside the border, so they do not move when the outline shows.
pub(crate) fn outlined(el: El, focus: Color) -> El {
    el.border(WIDTH).border_color(Color::TRANSPARENT).focus_border_color(focus)
}
