//! A text that comes on the page letter by letter or word by word.

use std::cell::{Cell, RefCell};

use organza::{El, Letter, point};

use super::play::{Play, playing};
use super::{chance, ease_back, ease_out, part, word_at, words};
use crate::{Theme, Value};

/// How a text comes on the page. See [`Theme::reveal_text`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reveal {
    /// The letters rise into their line, one after the other.
    #[default]
    Rise,
    /// The words come into focus: from a blur to sharp.
    Focus,
    /// The letters grow to their size, a little past it and back.
    Pop,
    /// The letters fly together from all sides.
    Gather,
}

impl Reveal {
    /// How long one letter or word takes, in seconds.
    fn each(self) -> f32 {
        match self {
            Reveal::Rise => 0.6,
            Reveal::Focus => 0.75,
            Reveal::Pop => 0.5,
            Reveal::Gather => 0.9,
        }
    }

    /// How long after one letter or word the next one starts, and how long after the first one the last does at most.
    fn wait(self) -> (f32, f32) {
        match self {
            Reveal::Rise => (0.028, 0.9),
            Reveal::Focus => (0.09, 1.2),
            Reveal::Pop => (0.035, 0.9),
            Reveal::Gather => (0.012, 0.4),
        }
    }

    /// Draws a letter that is `t` of its way in, from 0 to 1.
    fn draw(self, letter: &mut Letter, t: f32) {
        let line = letter.cell.h;
        letter.opacity = part(t, 0., 0.5);
        match self {
            Reveal::Rise => {
                letter.translate.y = (1. - ease_out(t)) * line * 0.6;
                letter.blur = (1. - part(t, 0., 0.6)) * line * 0.05;
            }
            Reveal::Focus => {
                let left = 1. - ease_out(t);
                letter.opacity = part(t, 0., 0.8);
                letter.blur = left * line * 0.12;
                letter.translate.y = left * line * 0.16;
            }
            Reveal::Pop => {
                letter.scale = ease_back(t).max(0.);
                letter.opacity = part(t, 0., 0.3);
            }
            Reveal::Gather => {
                let left = 1. - ease_out(t);
                let angle = chance(letter.index * 2) * std::f32::consts::TAU;
                let far = line * (1.2 + 2.2 * chance(letter.index * 2 + 1)) * left;
                letter.translate = point(angle.cos() * far, angle.sin() * far * 0.7);
                letter.scale = 1. + left * (chance(letter.index + 7) - 0.3);
                letter.blur = left * line * 0.12;
            }
        }
    }
}

/// A text that is revealed.
struct Revealed {
    how: Cell<Reveal>,
    /// Where the words begin, and how many letters there are.
    words: RefCell<Vec<usize>>,
    letters: Cell<usize>,
}

impl Revealed {
    /// How many letters or words come one after the other.
    fn steps(&self) -> usize {
        if self.how.get() == Reveal::Focus { self.words.borrow().len() } else { self.letters.get() }
    }

    /// How long after one step the next one starts.
    fn wait(&self) -> f32 {
        let (wait, most) = self.how.get().wait();
        wait.min(most / self.steps().max(1) as f32)
    }
}

impl Play for Revealed {
    fn change(&self, _: &str, new: &str, _: f32) {
        self.letters.set(new.chars().count());
        self.words.replace(words(new));
    }

    fn length(&self) -> f32 {
        self.how.get().each() + self.wait() * self.steps().saturating_sub(1) as f32
    }

    fn draw(&self, letter: &mut Letter, secs: f32) {
        let how = self.how.get();
        let step = match how {
            Reveal::Focus => word_at(&self.words.borrow(), letter.at),
            _ => letter.index,
        };
        let from = step as f32 * self.wait();
        let t = part(secs, from, from + how.each());
        if t < 1. {
            how.draw(letter, t);
        }
    }

    fn take(&self, next: &Self) {
        self.how.set(next.how.get());
    }
}

impl Theme {
    /// A text that comes on the page as `how` says: its letters rise, come into focus, pop up or fly together. Give it a
    /// [`Value`], and each text that you set comes in the same way. It is for a title or a line that greets, not for a
    /// text that somebody wants to read at once. The text has its place from the start, so nothing around it moves, and a
    /// screen reader hears it whole. With reduced motion it is there at once.
    ///
    /// ```
    /// use organza::El;
    /// use organza_widgets::{Reveal, Theme};
    ///
    /// fn title(theme: &Theme) -> El {
    ///     theme.reveal_text("Good morning, Ada", Reveal::Focus).text_size(40.).font_weight(700)
    /// }
    /// ```
    pub fn reveal_text(&self, value: impl Into<Value<String>>, how: Reveal) -> El {
        playing(value.into(), Revealed { how: Cell::new(how), words: RefCell::default(), letters: Cell::new(0) })
    }
}
