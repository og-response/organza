//! Effects: texts whose letters move, what follows the pointer, and widgets that stand in depth.

pub(crate) mod cursor;
mod decode;
mod flip;
pub(crate) mod follow;
mod gallery;
mod lens;
mod light;
mod loading;
mod morph;
mod play;
mod raised;
mod reveal;
mod shimmer;
mod stream;
#[cfg(test)]
mod tests;
mod tilt;

pub use reveal::Reveal;

use organza::style::Display;
use organza::{El, NodeId, Ui};

/// The corner radius of a card that stands in depth.
pub(crate) const CARD_RADIUS: f32 = 16.;

/// `el` as the content of a card: it fills the card and has its corners.
pub(crate) fn fill_card(el: El) -> El {
    el.size_full().rounded(CARD_RADIUS).overflow_hidden()
}

/// Whether the node and all that hold it are shown.
pub(crate) fn is_shown(ui: &Ui, id: NodeId) -> bool {
    let mut at = Some(id);
    while let Some(id) = at {
        if ui.style(id).is_none_or(|s| s.display == Display::None) {
            return false;
        }
        at = ui.parent(id);
    }
    true
}

/// A number from 0 to 1 that looks random, and is the same for the same `seed`.
pub(crate) fn chance(seed: usize) -> f32 {
    let mut x = (seed as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ (x >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

/// How far `t` has come from `from` on the way to `to`, from 0 to 1.
pub(crate) fn part(t: f32, from: f32, to: f32) -> f32 {
    ((t - from) / (to - from).max(1e-6)).clamp(0., 1.)
}

/// An ease that ends slowly.
pub(crate) fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

/// An ease that starts and ends slowly.
fn ease_in_out(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}

/// An ease that goes a little too far and comes back.
fn ease_back(t: f32) -> f32 {
    let back = 1.9;
    1. + (back + 1.) * (t - 1.).powi(3) + back * (t - 1.).powi(2)
}

/// Where the words of `s` begin.
fn words(s: &str) -> Vec<usize> {
    let mut before = ' ';
    let begins = |(at, c): (usize, char)| {
        let begins = before.is_whitespace() && !c.is_whitespace();
        before = c;
        begins.then_some(at)
    };
    s.char_indices().filter_map(begins).collect()
}

/// The number of the word that the byte `at` is in, for the `words` of a text.
fn word_at(words: &[usize], at: usize) -> usize {
    words.partition_point(|&word| word <= at).saturating_sub(1)
}
