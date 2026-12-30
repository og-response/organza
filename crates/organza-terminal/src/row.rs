//! A row as it is drawn: spans of one look, and the letters that do not fit their places in a text.

use std::ops::Range;

use organza::text::columns;
use organza::{Color, Span, span};

use crate::colors::TerminalColors;
use crate::line::{Line, Look};

/// A letter with its marks, and its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cells<'a> {
    pub letters: &'a str,
    pub column: usize,
    pub wide: usize,
    pub look: Look,
}

impl<'a> Cells<'a> {
    /// The letters of `line`.
    pub fn of(line: &'a Line) -> impl Iterator<Item = Cells<'a>> {
        let mut column = 0;
        line.parts().flat_map(|(text, look)| Cells::split(text).map(move |(letters, wide)| (letters, wide, look))).map(
            move |(letters, wide, look)| {
                let at = column;
                column += wide;
                Cells { letters, column: at, wide, look }
            },
        )
    }

    /// The letters of `text`, each with how many columns it takes.
    fn split(text: &str) -> impl Iterator<Item = (&str, usize)> {
        let mut rest = text;
        std::iter::from_fn(move || {
            let first = rest.chars().next()?;
            let after = &rest[first.len_utf8()..];
            let next = after.find(|c| columns(c) > 0).unwrap_or(after.len());
            let (letters, left) = rest.split_at(first.len_utf8() + next);
            rest = left;
            Some((letters, columns(first)))
        })
    }

    /// The columns of the word at `column`: of letters, digits and what stands in the names of files, or else of the
    /// one letter that is there.
    pub fn word(line: &'a Line, column: usize) -> Range<usize> {
        let is_word = |c: &Cells| c.letters.starts_with(|c: char| c.is_alphanumeric() || "_-./~+".contains(c));
        let cells: Vec<_> = Cells::of(line).collect();
        let Some(at) = cells.iter().position(|c| (c.column..c.column + c.wide.max(1)).contains(&column)) else {
            return column..column;
        };
        let alone = !is_word(&cells[at]);
        let first = cells[..at].iter().rposition(|c| alone || !is_word(c)).map_or(0, |i| i + 1);
        let last = cells[at..].iter().skip(1).take_while(|c| !alone && is_word(c)).last().unwrap_or(&cells[at]);
        cells[first].column..last.column + last.wide
    }
}

impl Line {
    /// Whether a letter that takes two places starts at `column`.
    pub(crate) fn wide_at(&self, column: usize) -> bool {
        !self.text.is_ascii() && Cells::of(self).any(|c| c.column == column && c.wide == 2)
    }
}

/// What a row shows, so that a row that did not change is left alone.
#[derive(Clone, PartialEq)]
pub(crate) struct Shown {
    pub line: Line,
    /// The selected columns.
    pub selected: Range<usize>,
    /// The column of the caret, when it is a full block.
    pub caret: Option<usize>,
    /// What an input method composes, and where.
    pub composing: Option<(usize, String)>,
}

/// A letter that is drawn by itself, since it is not as wide as its places.
#[derive(Debug, PartialEq)]
pub(crate) struct Apart {
    pub letters: String,
    pub column: usize,
    pub wide: usize,
    pub width: f32,
    pub ink: Color,
    pub bold: bool,
}

pub(crate) struct Painted {
    pub spans: Vec<Span>,
    pub apart: Vec<Apart>,
}

/// The look of a piece of the text.
#[derive(Clone, Copy, PartialEq)]
struct Dress {
    ink: Color,
    paper: Option<Color>,
    marks: u8,
}

impl Shown {
    /// The spans and the letters of the row. `width` says how wide letters with some marks are when they do not fill
    /// the places that they take.
    pub fn paint(&self, colors: &TerminalColors, width: &mut dyn FnMut(&str, u8, usize) -> Option<f32>) -> Painted {
        let mut painted = Painted { spans: Vec::new(), apart: Vec::new() };
        let mut run = String::new();
        let mut now: Option<Dress> = None;
        let mut end = 0;
        let mut put = |cell: Cells, composed: bool| {
            end = cell.column + cell.wide;
            let (ink, paper) = colors.of_look(cell.look);
            let mut dress = Dress { ink, paper, marks: cell.look.marks };
            if composed {
                dress.marks |= Look::UNDERLINE;
            }
            if self.selected.contains(&cell.column) {
                dress.paper = Some(colors.selection);
            }
            if self.caret.is_some_and(|at| (cell.column..end).contains(&at)) {
                (dress.ink, dress.paper) = (colors.background, Some(colors.caret));
            }
            let marks = cell.look.marks & (Look::BOLD | Look::ITALIC);
            let own = width(cell.letters, marks, cell.wide);
            if let Some(width) = own {
                painted.apart.push(Apart {
                    letters: cell.letters.into(),
                    column: cell.column,
                    wide: cell.wide,
                    width,
                    ink: dress.ink,
                    bold: marks & Look::BOLD != 0,
                });
            }
            if now != Some(dress) {
                finish(&mut painted.spans, &mut run, now);
                now = Some(dress);
            }
            if own.is_some() {
                run.extend(std::iter::repeat_n(' ', cell.wide));
            } else {
                run.push_str(cell.letters);
            }
        };
        let composed = self.composing.as_ref().map(|(at, text)| (*at, text.as_str()));
        let hidden = composed.map_or(0..0, |(at, text)| at..at + text.chars().map(columns).sum::<usize>());
        let blank = |column: usize| Cells { letters: " ", column, wide: 1, look: Look::default() };
        let mut column = 0;
        for cell in Cells::of(&self.line).take_while(|c| c.column + c.wide <= hidden.start || hidden.is_empty()) {
            put(cell, false);
            column = cell.column + cell.wide;
        }
        if let Some((at, text)) = composed {
            (column..at).for_each(|column| put(blank(column), false));
            column = at;
            for (letters, wide) in Cells::split(text) {
                put(Cells { letters, column, wide, look: Look::default() }, true);
                column += wide;
            }
            for cell in Cells::of(&self.line).skip_while(|c| c.column < hidden.end) {
                // A wide letter that lost its first half leaves a place.
                (column..cell.column).for_each(|column| put(blank(column), false));
                put(cell, false);
                column = cell.column + cell.wide;
            }
        }
        // The caret behind the text, and the end of a selected line.
        let mark = usize::from(self.selected.end == usize::MAX && !self.line.goes_on);
        let to = (column + mark).max(self.caret.map_or(0, |at| at + 1));
        (column..to).for_each(|column| put(blank(column), false));
        finish(&mut painted.spans, &mut run, now);
        if painted.spans.is_empty() {
            painted.spans.push(span(""));
        }
        painted
    }
}

/// Puts what `run` has into a span in the look `dress`.
fn finish(spans: &mut Vec<Span>, run: &mut String, dress: Option<Dress>) {
    let Some(Dress { ink, paper, marks }) = dress.filter(|_| !run.is_empty()) else { return };
    let look = Look { marks, ..Look::default() };
    let mut piece = span(std::mem::take(run)).text_color(ink);
    if let Some(paper) = paper {
        piece = piece.bg(paper);
    }
    if look.has(Look::BOLD) {
        piece = piece.font_weight(700);
    }
    if look.has(Look::ITALIC) {
        piece = piece.italic();
    }
    if look.has(Look::UNDERLINE) {
        piece = piece.underline();
    }
    if look.has(Look::STRUCK) {
        piece = piece.line_through();
    }
    spans.push(piece);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Model;

    fn line(text: &str) -> Line {
        let mut model = Model::new(1, 40, 0);
        model.write(text.as_bytes());
        model.screen.line(0)
    }

    #[test]
    fn letters_know_their_columns() {
        let line = line("a\u{4f60}e\u{301}\x1b[1mb");
        let cells: Vec<_> = Cells::of(&line).map(|c| (c.letters, c.column, c.wide)).collect();
        assert_eq!(cells, [("a", 0, 1), ("\u{4f60}", 1, 2), ("e\u{301}", 3, 1), ("b", 4, 1)]);
        assert!(line.wide_at(1) && !line.wide_at(0) && !line.wide_at(2));
    }

    #[test]
    fn a_word_has_the_letters_of_a_path() {
        let line = line("ls ~/a_b-c.rs, (x)");
        assert_eq!(Cells::word(&line, 5), 3..13);
        assert_eq!(Cells::word(&line, 0), 0..2);
        assert_eq!(Cells::word(&line, 13), 13..14);
        assert_eq!(Cells::word(&line, 16), 16..17);
        assert_eq!(Cells::word(&line, 30), 30..30);
    }
}
