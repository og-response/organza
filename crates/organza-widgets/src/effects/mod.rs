//! Widgets that are there for how they look and move, next to what they do.

mod flip;
mod gallery;
mod loading;
mod raised;
mod tilt;

use organza::El;

/// The corner radius of a card that stands in depth.
const CARD_RADIUS: f32 = 16.;

/// `el` as the content of a card: it fills the card and has its corners.
fn fill_card(el: El) -> El {
    el.size_full().rounded(CARD_RADIUS).overflow_hidden()
}
