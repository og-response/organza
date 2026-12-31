//! A text that is found out: each letter runs through others until it is the right one.

use std::cell::{Cell, RefCell};

use organza::{Color, El, Letter};

use super::chance;
use super::play::{Play, playing};
use crate::{Theme, Value};

/// How long a letter shows before the next one, in seconds.
const STEP: f32 = 0.045;
/// How long after one letter the next one is found, and how long after the first one the last is at most.
const WAIT: (f32, f32) = (0.035, 0.9);
/// How long the first letter runs, and how much longer one may take than its turn.
const FIRST: f32 = 0.25;
const LATE: f32 = 0.3;

/// What a letter runs through: letters about as wide as itself, so that they fit in its place.
const NARROW: &str = "ijlt1!|:;/";
const SMALL: &str = "aceknorsuvxz37<>+=";
const LARGE: &str = "ABDEHKNRSUXZ#%&80";

struct Decoded {
    color: Cell<Color>,
    letters: Cell<usize>,
    /// Whether there was no text before.
    fresh: Cell<bool>,
    /// Which letters are other ones than in the last text, by their number.
    changed: RefCell<Vec<bool>>,
}

impl Decoded {
    /// When the letter with this number is found.
    fn found(&self, index: usize) -> f32 {
        let wait = WAIT.0.min(WAIT.1 / self.letters.get().max(1) as f32);
        FIRST + index as f32 * wait + LATE * chance(index + 3)
    }
}

impl Play for Decoded {
    fn change(&self, old: &str, new: &str, _: f32) {
        self.fresh.set(old.is_empty());
        let mut old = old.chars();
        self.changed.replace(new.chars().map(|c| old.next() != Some(c)).collect());
        self.letters.set(new.chars().count());
    }

    fn length(&self) -> f32 {
        let last = self.letters.get().saturating_sub(1) as f32;
        FIRST + last * WAIT.0.min(WAIT.1 / self.letters.get().max(1) as f32) + LATE
    }

    fn draw(&self, letter: &mut Letter, secs: f32) {
        let same = self.changed.borrow().get(letter.index) == Some(&false);
        if same || secs >= self.found(letter.index) {
            return;
        }
        let wide = letter.cell.w / letter.cell.h.max(1.);
        let from = match wide {
            ..0.22 => NARROW,
            ..0.4 => SMALL,
            _ => LARGE,
        };
        let step = (secs / STEP) as usize;
        let pick = chance(letter.index * 131 + step * 17) * from.len() as f32;
        // They are all of one byte.
        letter.instead = from.as_bytes().get(pick as usize).map(|&c| char::from(c));
        letter.color = self.color.get();
        if self.fresh.get() {
            // They come up from the left.
            letter.opacity = (secs * 6. - letter.index as f32 * 0.12).clamp(0., 1.);
        }
    }

    fn take(&self, next: &Self) {
        self.color.set(next.color.get());
    }
}

impl Theme {
    /// A text that is found out: its letters run through others, and one after the other stops at the right one. Give it a
    /// [`Value`] and set that for the next text: only the letters that differ run. It suits a short text that says how
    /// something stands, such as a code, a key or a state. Letters that run have the muted colour. The text has its place
    /// from the start, and a screen reader hears only the right one. With reduced motion it is there at once.
    ///
    /// ```
    /// use organza::El;
    /// use organza_widgets::{Theme, Value};
    ///
    /// fn state(theme: &Theme, state: &Value<String>) -> El {
    ///     theme.decode_text(state).text_size(20.)
    /// }
    /// ```
    pub fn decode_text(&self, value: impl Into<Value<String>>) -> El {
        let decoded = Decoded {
            color: Cell::new(self.muted),
            letters: Cell::default(),
            fresh: Cell::default(),
            changed: RefCell::default(),
        };
        playing(value.into(), decoded)
    }
}
