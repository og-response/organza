//! What a cell of the screen holds, and a row of them as a text, in which the rows that scrolled away are kept.

use std::collections::HashMap;
use std::fmt;

/// A colour that a program asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Ink {
    /// The one of the terminal.
    #[default]
    Plain,
    /// One of the 256: the sixteen of the theme, a cube and greys.
    Of(u8),
    Rgb(u8, u8, u8),
}

/// How a cell looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Look {
    pub ink: Ink,
    pub paper: Ink,
    pub marks: u8,
}

impl Look {
    pub const BOLD: u8 = 1;
    pub const DIM: u8 = 2;
    pub const ITALIC: u8 = 4;
    pub const UNDERLINE: u8 = 8;
    /// The letter in the colour of the paper, and the paper in that of the letter.
    pub const SWAPPED: u8 = 16;
    pub const HIDDEN: u8 = 32;
    pub const STRUCK: u8 = 64;

    pub fn has(&self, mark: u8) -> bool {
        self.marks & mark != 0
    }

    pub fn set(&mut self, mark: u8, on: bool) {
        self.marks = if on { self.marks | mark } else { self.marks & !mark };
    }

    /// Whether a space in this look is not seen.
    fn blank(&self) -> bool {
        self.paper == Ink::Plain && !self.has(Look::SWAPPED | Look::UNDERLINE | Look::STRUCK)
    }
}

/// A place on the screen for a letter. A wide one has two, of which the second holds [`Cell::TAIL`]. The last place of a
/// row holds [`Cell::NONE`] when a wide letter had no room there and went to the next row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    /// A character, or from 0x110000 on the number of a letter with marks on it.
    pub letter: u32,
    pub look: Look,
}

impl Cell {
    pub const TAIL: u32 = 0;
    pub const NONE: u32 = 1;
    /// The first number of a letter with marks.
    pub const MARKED: u32 = 0x11_0000;

    pub fn blank(look: Look) -> Cell {
        // An erased cell has the paper of the time, and nothing else.
        Cell { letter: u32::from(b' '), look: Look { paper: look.paper, ..Look::default() } }
    }

    fn is_blank(&self) -> bool {
        self.letter == u32::from(b' ') && self.look.blank()
    }
}

/// The letters with marks on them that were on the screen, such as `e` with an accent of its own.
#[derive(Debug, Default)]
pub(crate) struct Marked {
    all: Vec<Box<str>>,
    at: HashMap<Box<str>, u32>,
}

impl Marked {
    /// The most of them. After that marks are left out.
    const MOST: usize = 10_000;
    /// The most bytes of one, which is more than a letter of a language has.
    const LONGEST: usize = 32;

    /// The letter `letter` with `mark` on it.
    pub fn with(&mut self, letter: u32, mark: char) -> u32 {
        let mut text = String::new();
        self.write(letter, &mut text);
        text.push(mark);
        if let Some(at) = self.at.get(&*text) {
            return Cell::MARKED + at;
        }
        if text.len() > Marked::LONGEST || self.all.len() == Marked::MOST {
            return letter;
        }
        let at = self.all.len() as u32;
        self.all.push(text.as_str().into());
        self.at.insert(text.into(), at);
        Cell::MARKED + at
    }

    pub fn write(&self, letter: u32, out: &mut String) {
        match letter.checked_sub(Cell::MARKED) {
            Some(at) => out.push_str(self.all.get(at as usize).map_or(" ", |text| text)),
            None => out.push(char::from_u32(letter).unwrap_or(' ')),
        }
    }
}

/// A row as a text, without the spaces at its end that nobody sees.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Line {
    pub text: Box<str>,
    /// The looks, each with the byte of the text at which it ends.
    pub looks: Box<[(u32, Look)]>,
    /// Whether the next row goes on with this one: it had no more room.
    pub goes_on: bool,
}

impl fmt::Debug for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}{}", self.text, if self.goes_on { "+" } else { "" })
    }
}

impl Line {
    pub fn new(cells: &[Cell], goes_on: bool, marked: &Marked) -> Line {
        let end = if goes_on { cells.len() } else { cells.iter().rposition(|c| !c.is_blank()).map_or(0, |i| i + 1) };
        let (mut text, mut looks) = (String::with_capacity(end), Vec::<(u32, Look)>::new());
        for cell in cells[..end].iter().filter(|cell| cell.letter > Cell::NONE) {
            marked.write(cell.letter, &mut text);
            match looks.last_mut() {
                Some((to, look)) if *look == cell.look => *to = text.len() as u32,
                _ => looks.push((text.len() as u32, cell.look)),
            }
        }
        if let [(_, look)] = looks[..]
            && look == Look::default()
        {
            // Most lines are plain, and need no list for it.
            looks.clear();
        }
        Line { text: text.into(), looks: looks.into(), goes_on }
    }

    /// The parts of the text in one look.
    pub fn parts(&self) -> impl Iterator<Item = (&str, Look)> {
        let plain = self.looks.is_empty().then_some((self.text.len() as u32, Look::default()));
        let mut from = 0;
        self.looks.iter().copied().chain(plain).filter_map(move |(to, look)| {
            let part = &self.text[from..to as usize];
            from = to as usize;
            (!part.is_empty()).then_some((part, look))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(text: &str, look: Look) -> Vec<Cell> {
        text.chars().map(|c| Cell { letter: c as u32, look }).collect()
    }

    #[test]
    fn a_line_has_the_looks_of_its_cells_and_no_spaces_at_its_end() {
        let red = Look { ink: Ink::Of(1), ..Look::default() };
        let row = [cells("ab ", Look::default()), cells("cd", red), cells("   ", red)].concat();
        let line = Line::new(&row, false, &Marked::default());
        assert_eq!(line.parts().collect::<Vec<_>>(), [("ab ", Look::default()), ("cd", red)]);
        let paper = Look { paper: Ink::Of(1), ..Look::default() };
        let line = Line::new(&cells("a  ", paper), false, &Marked::default());
        assert_eq!(&*line.text, "a  ", "spaces on a colour are seen");
        let line = Line::new(&cells("a  ", Look::default()), true, &Marked::default());
        assert_eq!((&*line.text, line.looks.len()), ("a  ", 0));
        assert_eq!(Line::new(&[], false, &Marked::default()).parts().count(), 0);
    }

    #[test]
    fn marks_stand_on_their_letter() {
        let mut marked = Marked::default();
        let once = marked.with('e' as u32, '\u{301}');
        assert_eq!(marked.with('e' as u32, '\u{301}'), once);
        let twice = marked.with(once, '\u{323}');
        let row = [once, twice].map(|letter| Cell { letter, look: Look::default() });
        assert_eq!(&*Line::new(&row, false, &marked).text, "e\u{301}e\u{301}\u{323}");
        let mut long = 'a' as u32;
        (0..100).for_each(|_| long = marked.with(long, '\u{301}'));
        let mut text = String::new();
        marked.write(long, &mut text);
        assert!(text.len() < 40);
    }
}
