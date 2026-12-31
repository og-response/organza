//! A text that turns into another one: the letters that both have glide to their new places.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::{
    Curve, El, Lasting, Letter, Local, NodeId, Point, Role, Slot, Span, Timing, Ui, div, point, rich_text, span,
};

use super::{ease_in_out, part};
use crate::value::{Given, Show};
use crate::{CODE_FONT, Theme, Value, highlight};

/// How long a text takes to become the next one.
const TURN: f32 = 0.7;
/// The most steps of the search for what two texts have in common. A pair that needs more keeps its start and its end.
const MOST: usize = 4_000_000;
/// Texts up to this length are compared letter by letter, and longer ones word by word.
const SHORT: usize = 48;

/// Where letters are in the box of the text, by the offset of each.
type Places = BTreeMap<usize, Point>;

/// Makes the spans of a text.
type Spell = Box<dyn Fn(&str) -> Vec<Span>>;

struct Morph {
    value: Value<String>,
    spell: Given<Spell>,
    /// What it says.
    shown: RefCell<String>,
    root: Slot,
    /// The text, and over it what goes of the last one.
    comes: Slot,
    goes: Slot,
    /// How far it has turned, from 0 to 1.
    now: Cell<f32>,
    /// Where the letters of the last text were, and where in it each letter that stays came from.
    from: RefCell<Places>,
    kept: RefCell<BTreeMap<usize, usize>>,
    /// The letters of the last text that stay, by their offsets in it.
    stay: RefCell<Vec<usize>>,
    /// Where the letters are drawn now.
    places: RefCell<Places>,
    /// How far the box itself has moved since the change.
    moved: Cell<Point>,
    before: Cell<Point>,
    me: Weak<Morph>,
}

/// The pieces of `s` that are compared, each with its offset.
fn pieces(s: &str, letters: bool) -> Vec<(usize, &str)> {
    let mut out: Vec<(usize, &str)> = Vec::new();
    let mut word = false;
    for (at, c) in s.char_indices() {
        let in_word = !letters && (c.is_alphanumeric() || c == '_');
        match out.last_mut() {
            Some(last) if word && in_word => last.1 = &s[last.0..at + c.len_utf8()],
            _ => out.push((at, &s[at..at + c.len_utf8()])),
        }
        word = in_word;
    }
    out
}

/// The letters that `old` and `new` have in common, in the same order: the offsets of each in both.
fn common(old: &str, new: &str) -> Vec<(usize, usize)> {
    let letters = old.chars().count().max(new.chars().count()) <= SHORT;
    let (a, b) = (pieces(old, letters), pieces(new, letters));
    let start = a.iter().zip(&b).take_while(|(a, b)| a.1 == b.1).count();
    let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(a, b)| a.1 == b.1).count();
    let (mid_a, mid_b) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    let mut pairs: Vec<(usize, usize)> = (0..start).map(|k| (k, k)).collect();
    if mid_a.len() * mid_b.len() <= MOST {
        // How many pieces the rests of both have in common, from each pair of places on.
        let wide = mid_b.len() + 1;
        let mut most = vec![0u16; (mid_a.len() + 1) * wide];
        for i in (0..mid_a.len()).rev() {
            for j in (0..mid_b.len()).rev() {
                most[i * wide + j] = if mid_a[i].1 == mid_b[j].1 {
                    most[(i + 1) * wide + j + 1].saturating_add(1)
                } else {
                    most[(i + 1) * wide + j].max(most[i * wide + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < mid_a.len() && j < mid_b.len() {
            if mid_a[i].1 == mid_b[j].1 {
                pairs.push((start + i, start + j));
                (i, j) = (i + 1, j + 1);
            } else if most[(i + 1) * wide + j] >= most[i * wide + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    pairs.extend((0..end).rev().map(|k| (a.len() - 1 - k, b.len() - 1 - k)));
    let each = |(i, j): (usize, usize)| a[i].1.char_indices().map(move |(k, _)| (i, j, k));
    pairs.into_iter().flat_map(each).map(|(i, j, k)| (a[i].0 + k, b[j].0 + k)).collect()
}

impl Morph {
    /// Draws a letter of the text that comes.
    fn draw(&self, letter: &mut Letter) {
        let (t, cell) = (self.now.get(), letter.cell);
        let mut place = point(cell.x, cell.y);
        if t < 1. {
            let old = self.kept.borrow().get(&letter.at).and_then(|at| self.from.borrow().get(at).copied());
            match old {
                Some(old) => {
                    let (left, moved) = (1. - ease_in_out(part(t, 0.1, 0.9)), self.moved.get());
                    letter.translate = point((old.x - moved.x - cell.x) * left, (old.y - moved.y - cell.y) * left);
                    place = point(cell.x + letter.translate.x, cell.y + letter.translate.y);
                }
                None => {
                    let t = part(t, 0.45, 1.);
                    letter.opacity = ease_in_out(t);
                    letter.blur = (1. - t) * cell.h * 0.12;
                    letter.scale = 0.8 + 0.2 * ease_in_out(t);
                }
            }
        }
        self.places.borrow_mut().insert(letter.at, place);
    }

    /// Draws a letter of the text that goes.
    fn draw_gone(&self, letter: &mut Letter) {
        let t = part(self.now.get(), 0., 0.45);
        if t >= 1. || self.stay.borrow().binary_search(&letter.at).is_ok() {
            letter.opacity = 0.;
            return;
        }
        if let Some(old) = self.from.borrow().get(&letter.at) {
            let (cell, moved) = (letter.cell, self.moved.get());
            letter.translate = point(old.x - moved.x - cell.x, old.y - moved.y - cell.y);
        }
        letter.opacity = 1. - ease_in_out(t);
        letter.blur = t * letter.cell.h * 0.12;
        letter.scale = 1. - 0.2 * ease_in_out(t);
    }

    fn corner(&self, ui: &Ui) -> Point {
        self.comes.get().and_then(|id| ui.bounds(id)).map(|b| point(b.x, b.y)).unwrap_or_default()
    }

    fn spell(&self, ui: &mut Ui, slot: &Slot, text: &str) {
        slot.get().into_iter().for_each(|id| ui.set_rich_text(id, (self.spell.get())(text)));
    }

    fn go(&self, ui: &mut Ui, t: f32) {
        if t == 0. {
            // The letters start from where they were in the window, also when the box is elsewhere now.
            ui.layout();
            let (now, before) = (self.corner(ui), self.before.get());
            self.moved.set(point(now.x - before.x, now.y - before.y));
        }
        self.now.set(t);
        if t >= 1. {
            self.spell(ui, &self.goes, "");
        }
        [&self.comes, &self.goes].into_iter().filter_map(Slot::get).for_each(|id: NodeId| ui.repaint(id));
    }
}

impl Lasting for Morph {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.spell.take(&next.spell);
        self.value.go_on(ui, self, &next.value, false);
        // In the colours of the new description.
        self.spell(ui, &self.comes, &self.shown.borrow());
    }
}

impl Show<String> for Morph {
    fn show(&self, ui: &mut Ui, value: String) {
        let Some(root) = self.root.get() else { return };
        let old = self.shown.replace(value.clone());
        self.before.set(self.corner(ui));
        self.from.replace(self.places.take());
        let pairs = common(&old, &value);
        self.stay.replace(pairs.iter().map(|p| p.0).collect());
        self.kept.replace(pairs.into_iter().map(|(old, new)| (new, old)).collect());
        self.now.set(0.);
        self.spell(ui, &self.goes, &old);
        self.spell(ui, &self.comes, &value);
        ui.set_access(root, |a| a.label = Some(value));
        let me = self.me.clone();
        ui.animate_own(root, Timing::ease(Duration::from_secs_f32(TURN), Curve::Linear), move |ui, _, t| {
            me.upgrade().into_iter().for_each(|morph| morph.go(ui, t));
        });
    }
}

fn morph(value: Value<String>, spell: Spell) -> El {
    let shown = value.get();
    let morph = Rc::new_cyclic(|me| Morph {
        value,
        spell: Given::new(spell),
        shown: RefCell::new(shown.clone()),
        root: Slot::default(),
        comes: Slot::default(),
        goes: Slot::default(),
        now: Cell::new(1.),
        from: RefCell::default(),
        kept: RefCell::default(),
        stay: RefCell::default(),
        places: RefCell::default(),
        moved: Cell::default(),
        before: Cell::default(),
        me: me.clone(),
    });
    morph.value.shown_by(&morph);
    let state = Local::of(&morph);
    let part = |slot: &Slot, spans: Vec<Span>, draw: fn(&Morph, &mut Letter)| {
        let state = state.clone();
        rich_text(spans).slot(slot).access_hidden().letter_effect(move |letter| draw(&state.get(), letter))
    };
    let comes = part(&morph.comes, (morph.spell.get())(&shown), Morph::draw);
    let goes = part(&morph.goes, (morph.spell.get())(""), Morph::draw_gone);
    div()
        .local(&state)
        .keep_children()
        .slot(&morph.root)
        .role(Role::Text)
        .access_label(shown)
        .relative()
        .child(comes)
        .child(goes.absolute().top(0.).left(0.).w_full().ignore_pointer())
}

impl Theme {
    /// A text that turns into the next one: the letters that both have glide to their new places, the others go and come.
    /// Give it a [`Value`] and set that. A change in the middle of another one goes on from where the letters are. It has
    /// the size and the colour of the text around it, or those that the app sets on it. With reduced motion the new text
    /// is there at once. A screen reader hears the new text as a whole.
    ///
    /// ```
    /// use organza::El;
    /// use organza_widgets::{Theme, Value};
    ///
    /// fn title(theme: &Theme, title: &Value<String>) -> El {
    ///     theme.morph_text(title).text_size(28.).text_color(theme.text)
    /// }
    /// ```
    pub fn morph_text(&self, value: impl Into<Value<String>>) -> El {
        morph(value.into(), Box::new(|text| vec![span(text)]))
    }

    /// Code in the colours of its language that turns into the next version of it, for a tour or a lesson: the words that
    /// both have glide to their new lines. `lang` names the language as [`highlight`] takes it. Else it is as
    /// [`Theme::morph_text`]. Give it an unchanging width, so that the lines do not wrap otherwise on the way.
    pub fn morph_code(&self, lang: &str, code: impl Into<Value<String>>) -> El {
        let (lang, colors) = (lang.to_string(), self.code_colors());
        morph(code.into(), Box::new(move |code| highlight(&lang, code, &colors)))
            .font_family(CODE_FONT)
            .text_color(self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::common;

    /// What two texts have in common, as the text itself.
    fn kept(old: &str, new: &str) -> String {
        let pairs = common(old, new);
        assert!(pairs.is_sorted_by(|a, b| a.0 < b.0 && a.1 < b.1), "in the same order");
        let of = |at: usize, s: &str| s[at..].chars().next().unwrap();
        assert!(pairs.iter().all(|&(a, b)| of(a, old) == of(b, new)));
        pairs.iter().map(|&(at, _)| of(at, old)).collect()
    }

    #[test]
    fn short_texts_are_compared_by_letters_and_long_ones_by_words() {
        assert_eq!(kept("kitten", "sitting"), "ittn");
        assert_eq!(kept("", "a"), "");
        assert_eq!(kept("naïve é", "naïf é"), "naï é");
        let (old, new) = ("let mut first = start(); ".repeat(3), "let mut last = start(); ".repeat(3));
        assert_eq!(kept(&old, &new), "let mut  = start(); ".repeat(3), "no letters of `first` in `last`");
    }

    #[test]
    fn a_pair_too_long_to_compare_keeps_its_ends() {
        let (old, new) = ("a ".repeat(3000), "b ".repeat(3000));
        assert_eq!(kept(&format!("go {old}end"), &format!("go {new}end")), "go  end");
    }
}
