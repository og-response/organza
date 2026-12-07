//! The inner keyboard focus outline of a menu option: a ring of 2 px in the
//! focus colour inside the option's own box, so that a menu never cuts it off.

use organza::{Color, El};

/// The width of the outline, in logical pixels.
const WIDTH: f32 = 2.;

/// Gives `el` the outline: a border of [`WIDTH`] that is clear until the
/// keyboard focuses `el`, then takes the colour `focus`. Children of `el` are
/// laid out inside the border, so they do not move when the outline shows.
pub(crate) fn outlined(el: El, focus: Color) -> El {
    el.border(WIDTH).border_color(Color::TRANSPARENT).focus_border_color(focus)
}
