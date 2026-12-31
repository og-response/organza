//! A text that grows, as the answer of a language model does: each new word comes in softly.

use std::cell::RefCell;

use organza::{El, Letter};

use super::play::{Play, playing};
use super::{ease_out, part, word_at, words};
use crate::{Theme, Value};

/// How long a word takes to come in, in seconds.
const EACH: f32 = 0.45;
/// How long after one word the next one comes, when there is time, and within what time all that is there has come.
const WAIT: (f32, f32) = (0.045, 0.5);

#[derive(Default)]
struct Streamed(RefCell<Words>);

#[derive(Default)]
struct Words {
    begin: Vec<usize>,
    /// When each word starts to come in, in seconds after the last change. Before that for the older ones.
    start: Vec<f32>,
}

impl Play for Streamed {
    fn change(&self, old: &str, new: &str, secs: f32) {
        let mut held = self.0.borrow_mut();
        let same = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
        let begin = words(new);
        // A word that only got longer goes on as it is.
        let kept = begin.iter().take_while(|&&at| at < same).count().min(held.start.len());
        held.start.truncate(kept);
        held.start.iter_mut().for_each(|start| *start -= secs);
        // Those that wait their turn share the time with the new ones.
        held.start.retain(|&start| start <= 0.);
        let more = begin.len() - held.start.len();
        let wait = WAIT.0.min(WAIT.1 / more.max(1) as f32);
        let first = held.start.last().map_or(0., |last| (last + wait).max(0.));
        held.start.extend((0..more).map(|k| first + k as f32 * wait));
        held.begin = begin;
    }

    fn length(&self) -> f32 {
        self.0.borrow().start.last().map_or(0., |last| (last + EACH).max(0.))
    }

    fn draw(&self, letter: &mut Letter, secs: f32) {
        let held = self.0.borrow();
        let Some(&start) = held.start.get(word_at(&held.begin, letter.at)) else { return };
        let t = part(secs, start, start + EACH);
        if t < 1. {
            let left = 1. - ease_out(t);
            letter.opacity = part(t, 0., 0.8);
            letter.blur = left * letter.cell.h * 0.12;
            letter.translate.y = left * letter.cell.h * 0.14;
        }
    }

    fn take(&self, _: &Self) {}
}

impl Theme {
    /// A text that grows while it is written, as the answer of a language model does. Set the [`Value`] to the whole text
    /// so far each time that more has come: what was there stays, and each new word comes into focus. Words that come in a
    /// lump are spread out, but never fall behind by more than half a second. A text that begins differently comes in
    /// anew. With reduced motion the words are there at once.
    ///
    /// ```
    /// use organza::Ui;
    /// use organza_widgets::Value;
    ///
    /// // The value of `theme.stream_text(&answer)`.
    /// fn more(ui: &mut Ui, answer: &Value<String>, words: &str) {
    ///     answer.set(ui, answer.get() + words);
    /// }
    /// ```
    pub fn stream_text(&self, value: impl Into<Value<String>>) -> El {
        playing(value.into(), Streamed::default())
    }
}
