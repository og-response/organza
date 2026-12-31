//! What a terminal shows: the rows of the screen, those that scrolled away, and the caret. It does what the bytes of a
//! program ask for, and knows nothing of windows and processes.

use std::collections::VecDeque;

use organza::text::columns;

use crate::line::{Cell, Ink, Line, Look, Marked};
use crate::parser::{Act, Numbers, Parser};
use crate::row::Cells;
use crate::shells;

/// The look of the caret, which a program can choose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Caret {
    #[default]
    Block,
    Bar,
    Underline,
}

/// Which moves of the mouse a program wants to hear of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Mouse {
    #[default]
    None,
    /// The presses and releases.
    Presses,
    /// Those, and moves with a button held.
    Drags,
    /// All moves.
    Moves,
}

/// What programs turn on and off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Modes {
    /// New letters push the old ones to the right.
    pub insert: bool,
    /// A line feed goes to the start of the line too.
    pub newline: bool,
    /// Text goes on in the next row at the end of one.
    pub wrap: bool,
    /// Rows count from the top of the part that scrolls.
    pub origin: bool,
    /// The arrows have the codes for programs that fill the screen.
    pub app_arrows: bool,
    pub caret_shown: bool,
    /// Pasted text has marks around it.
    pub paste_marks: bool,
    /// The program hears of the focus.
    pub focus: bool,
    pub mouse: Mouse,
    /// The places of the mouse are written as numbers, and have no limit.
    pub mouse_numbers: bool,
    /// The wheel sends arrows while the other page shows.
    pub wheel_arrows: bool,
    /// The program is in the middle of a picture that should show at once.
    pub hold: bool,
}

impl Default for Modes {
    fn default() -> Modes {
        Modes {
            insert: false,
            newline: false,
            wrap: true,
            origin: false,
            app_arrows: false,
            caret_shown: true,
            paste_marks: false,
            focus: false,
            mouse: Mouse::None,
            mouse_numbers: false,
            wheel_arrows: true,
            hold: false,
        }
    }
}

/// A row of the screen.
#[derive(Clone, Debug)]
struct Row {
    cells: Vec<Cell>,
    /// Whether the text goes on in the next row.
    goes_on: bool,
}

impl Row {
    fn new(columns: usize, look: Look) -> Row {
        Row { cells: vec![Cell::blank(look); columns], goes_on: false }
    }

    fn clear(&mut self, columns: usize, look: Look) {
        self.cells.clear();
        self.cells.resize(columns, Cell::blank(look));
        self.goes_on = false;
    }

    /// Makes a row of `columns` cells from `line`, which fits.
    fn of(line: &Line, columns: usize, marked: &mut Marked) -> Row {
        let mut cells: Vec<Cell> = Vec::with_capacity(columns);
        for (text, look) in line.parts() {
            for c in text.chars() {
                match organza::text::columns(c) {
                    0 => {
                        let last = cells.iter_mut().rev().find(|cell| cell.letter > Cell::NONE);
                        if let Some(cell) = last {
                            cell.letter = marked.with(cell.letter, c);
                        }
                    }
                    wide => {
                        cells.push(Cell { letter: c as u32, look });
                        if wide == 2 {
                            cells.push(Cell { letter: Cell::TAIL, look });
                        }
                    }
                }
            }
        }
        let filler = if line.goes_on { Cell::NONE } else { u32::from(b' ') };
        cells.resize(columns, Cell { letter: filler, look: Look::default() });
        Row { cells, goes_on: line.goes_on }
    }

    /// Blanks the other half of a wide letter, when one of its halves is in `from..to` and is written over.
    fn halve(&mut self, from: usize, to: usize, look: Look) {
        if from > 0 && self.cells.get(from).is_some_and(|c| c.letter == Cell::TAIL) {
            self.cells[from - 1] = Cell::blank(look);
        }
        if self.cells.get(to).is_some_and(|c| c.letter == Cell::TAIL) {
            self.cells[to] = Cell::blank(look);
        }
    }

    fn erase(&mut self, from: usize, to: usize, look: Look) {
        let to = to.min(self.cells.len());
        if from < to {
            self.halve(from, to, look);
            self.cells[from..to].fill(Cell::blank(look));
        }
        if to == self.cells.len() {
            self.goes_on = false;
        }
    }
}

/// A row and a column of the screen, from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct At {
    pub row: usize,
    pub column: usize,
}

/// What a program puts aside with the caret.
#[derive(Clone, Copy, Debug, Default)]
struct Saved {
    at: At,
    look: Look,
    origin: bool,
    /// Whether the letters of each of the two sets are for drawing lines.
    drawing: [bool; 2],
    set: usize,
}

/// One of the two pages: that of the shell, or the one that an editor fills and leaves again.
#[derive(Clone, Debug)]
struct Page {
    rows: Vec<Row>,
    at: At,
    /// The caret stands behind the last column: the next letter goes to the next row.
    full: bool,
    saved: Saved,
}

impl Page {
    fn new(rows: usize, columns: usize) -> Page {
        let rows = vec![Row::new(columns, Look::default()); rows];
        Page { rows, at: At::default(), full: false, saved: Saved::default() }
    }
}

/// What happened that the view tells the app of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct News {
    pub title: bool,
    pub bell: bool,
}

/// The screen of a terminal, with the parser of its bytes.
#[derive(Debug)]
pub(crate) struct Model {
    parser: Parser,
    pub screen: Screen,
}

impl Model {
    pub fn new(rows: usize, columns: usize, kept: usize) -> Model {
        Model { parser: Parser::default(), screen: Screen::new(rows, columns, kept) }
    }

    /// Does what `bytes` ask for.
    pub fn write(&mut self, bytes: &[u8]) {
        self.parser.read(bytes, &mut self.screen);
    }
}

#[derive(Debug)]
pub(crate) struct Screen {
    columns: usize,
    rows: usize,
    main: Page,
    /// The page of a program that fills the screen, while it shows.
    over: Option<Page>,
    /// The rows that scrolled away, the oldest first.
    past: VecDeque<Line>,
    /// How many rows were dropped before those.
    dropped: u64,
    /// How many rows are kept.
    kept: usize,
    marked: Marked,
    look: Look,
    drawing: [bool; 2],
    set: usize,
    /// The first and the last row of the part that scrolls.
    top: usize,
    bottom: usize,
    tabs: Vec<bool>,
    last: Option<char>,
    pub modes: Modes,
    pub caret: Caret,
    pub title: String,
    /// Whether the shell has shown its prompt and nothing was sent off since, if it tells of that.
    pub prompt: Option<bool>,
    pub news: News,
    /// What the terminal says back to the program.
    pub answers: Vec<u8>,
    /// The colours of the letters and of the page, for programs that ask.
    pub colors: [[u8; 3]; 2],
    /// Goes up when the rows are numbered anew.
    pub epoch: u64,
}

/// The letters for drawing lines, from `_` on, which programs of long ago send as other ones.
const DRAWING: &str = "\u{a0}\u{25c6}\u{2592}\u{2409}\u{240c}\u{240d}\u{240a}\u{b0}\u{b1}\u{2424}\u{240b}\u{2518}\u{2510}\u{250c}\u{2514}\u{253c}\u{23ba}\u{23bb}\u{2500}\u{23bc}\u{23bd}\u{251c}\u{2524}\u{2534}\u{252c}\u{2502}\u{2264}\u{2265}\u{3c0}\u{2260}\u{a3}\u{b7}";

impl Screen {
    pub fn new(rows: usize, columns: usize, kept: usize) -> Screen {
        let (rows, columns) = (rows.max(1), columns.max(2));
        Screen {
            columns,
            rows,
            main: Page::new(rows, columns),
            over: None,
            past: VecDeque::new(),
            dropped: 0,
            kept,
            marked: Marked::default(),
            look: Look::default(),
            drawing: [false; 2],
            set: 0,
            top: 0,
            bottom: rows - 1,
            tabs: Vec::new(),
            last: None,
            modes: Modes::default(),
            caret: Caret::default(),
            title: String::new(),
            prompt: None,
            news: News::default(),
            answers: Vec::new(),
            colors: [[0; 3], [255; 3]],
            epoch: 0,
        }
    }

    /// Whether a program fills the screen with a page of its own. It has no rows that scrolled away.
    pub fn is_over(&self) -> bool {
        self.over.is_some()
    }

    /// The numbers of the rows that can be shown. A row keeps its number for as long as the epoch lasts.
    pub fn numbers(&self) -> std::ops::Range<u64> {
        let before = self.dropped + self.past.len() as u64;
        if self.is_over() { before..before + self.rows as u64 } else { self.dropped..before + self.rows as u64 }
    }

    /// The row with the number `number`.
    pub fn line(&self, number: u64) -> Line {
        let Some(at) = number.checked_sub(self.dropped) else { return Line::default() };
        let at = at as usize;
        match at.checked_sub(self.past.len()) {
            None => self.past[at].clone(),
            Some(row) => {
                let page = self.over.as_ref().unwrap_or(&self.main);
                page.rows.get(row).map_or_else(Line::default, |row| Line::new(&row.cells, row.goes_on, &self.marked))
            }
        }
    }

    /// The caret's row as a number, and its column.
    pub fn caret_at(&self) -> (u64, usize) {
        let page = self.over.as_ref().unwrap_or(&self.main);
        (self.dropped + self.past.len() as u64 + page.at.row as u64, page.at.column)
    }

    /// What stands before the caret in its row. At the start of a row it is the one above, if that is full to its end
    /// but for a space.
    pub fn before_caret(&self) -> String {
        let (row, column) = self.caret_at();
        let before = |row: u64, end: usize| {
            let line = self.line(row);
            let letters = Cells::of(&line).take_while(|cell| cell.column < end);
            letters.map(|cell| cell.letters).collect::<String>()
        };
        if column > 0 {
            return before(row, column);
        }
        let above = row.checked_sub(1).filter(|above| self.numbers().contains(above));
        let above =
            above.filter(|&above| Cells::of(&self.line(above)).map(|c| c.wide).sum::<usize>() + 1 >= self.columns);
        above.map_or_else(String::new, |above| before(above, self.columns))
    }

    /// Forgets the rows that scrolled away.
    pub fn forget(&mut self) {
        self.dropped += self.past.len() as u64;
        self.past.clear();
    }

    /// Changes how many rows are kept that scrolled away.
    pub fn keep(&mut self, kept: usize) {
        self.kept = kept;
        self.trim(0);
    }

    /// Everything as it was at the start, but for the rows that scrolled away.
    fn reset(&mut self) {
        let (title, colors) = (std::mem::take(&mut self.title), self.colors);
        let new = Screen::new(self.rows, self.columns, self.kept);
        let (past, dropped, epoch) = (std::mem::take(&mut self.past), self.dropped, self.epoch);
        let answers = std::mem::take(&mut self.answers);
        *self = Screen { title, prompt: self.prompt, colors, past, dropped, epoch, answers, news: self.news, ..new };
    }

    fn page(&mut self) -> &mut Page {
        self.over.as_mut().unwrap_or(&mut self.main)
    }

    fn at(&self) -> At {
        self.over.as_ref().unwrap_or(&self.main).at
    }

    /// Puts the caret at a place of the screen, or at the nearest one there is.
    fn go(&mut self, row: usize, column: usize) {
        let at = At { row: row.min(self.rows - 1), column: column.min(self.columns - 1) };
        let page = self.page();
        page.at = at;
        page.full = false;
    }

    /// The same for a row that a program counts, from the top of the part that scrolls when it asked for that.
    fn go_to(&mut self, row: usize, column: usize) {
        let row = if self.modes.origin { (self.top + row).min(self.bottom) } else { row };
        self.go(row, column);
    }

    /// Moves the rows of `top..=bottom` up by `by`. With `keep` the first ones are kept if they leave the screen.
    fn scroll_up(&mut self, top: usize, bottom: usize, by: usize, keep: bool) {
        let by = by.min(bottom + 1 - top);
        let (columns, look) = (self.columns, self.look);
        if keep && top == 0 && self.over.is_none() && self.kept > 0 {
            for row in &self.main.rows[..by] {
                self.past.push_back(Line::new(&row.cells, row.goes_on, &self.marked));
            }
            self.trim(1000.min(self.kept / 4));
        }
        let rows = &mut self.page().rows[top..=bottom];
        rows.rotate_left(by);
        let from = rows.len() - by;
        rows[from..].iter_mut().for_each(|row| row.clear(columns, look));
    }

    fn scroll_down(&mut self, top: usize, bottom: usize, by: usize) {
        let by = by.min(bottom + 1 - top);
        let (columns, look) = (self.columns, self.look);
        let rows = &mut self.page().rows[top..=bottom];
        rows.rotate_right(by);
        rows[..by].iter_mut().for_each(|row| row.clear(columns, look));
    }

    /// Drops the oldest rows once there are `spare` too many, so that the others are not numbered anew at each new row.
    fn trim(&mut self, spare: usize) {
        if self.past.len() > self.kept + spare {
            let by = self.past.len() - self.kept;
            self.past.drain(..by);
            self.dropped += by as u64;
        }
    }

    /// To the next row, which scrolls the page at the end of its part.
    fn feed(&mut self) {
        let at = self.at();
        if at.row == self.bottom {
            self.scroll_up(self.top, self.bottom, 1, true);
        } else if at.row + 1 < self.rows {
            self.page().at.row += 1;
        }
        self.page().full = false;
    }

    /// Goes to the next row in the middle of a text.
    fn wrap(&mut self) {
        let row = self.at().row;
        self.page().rows[row].goes_on = true;
        self.feed();
        self.page().at.column = 0;
    }

    fn put(&mut self, c: char) {
        let wide = columns(c);
        if wide == 0 {
            return self.mark(c);
        }
        self.last = Some(c);
        if self.page().full && self.modes.wrap {
            self.wrap();
        }
        let (width, look, insert, wraps) = (self.columns, self.look, self.modes.insert, self.modes.wrap);
        if self.at().column + wide > width {
            if !wraps {
                return;
            }
            let At { row, column } = self.at();
            let cells = &mut self.page().rows[row];
            cells.halve(column, width, look);
            cells.cells[column] = Cell { letter: Cell::NONE, look: Look::default() };
            self.wrap();
        }
        let page = self.page();
        let At { row, column } = page.at;
        let row = &mut page.rows[row];
        if insert {
            row.halve(column, column, look);
            row.cells[column..].rotate_right(wide);
            // A wide letter that lost its second half at the end.
            if let Some(last) =
                row.cells.last_mut().filter(|c| char::from_u32(c.letter).is_some_and(|c| columns(c) == 2))
            {
                *last = Cell::blank(look);
            }
        } else {
            row.halve(column, column + wide, look);
        }
        row.cells[column] = Cell { letter: c as u32, look };
        if wide == 2 {
            row.cells[column + 1] = Cell { letter: Cell::TAIL, look };
        }
        page.full = column + wide >= width;
        page.at.column = (column + wide).min(width - 1);
    }

    /// Puts a mark on the last letter.
    fn mark(&mut self, c: char) {
        let page = self.over.as_mut().unwrap_or(&mut self.main);
        let At { row, column } = page.at;
        let cells = &mut page.rows[row].cells;
        let mut before = if page.full { column } else { column.wrapping_sub(1) };
        if cells.get(before).is_some_and(|c| c.letter == Cell::TAIL) {
            before = before.wrapping_sub(1);
        }
        if let Some(cell) = cells.get_mut(before) {
            cell.letter = self.marked.with(cell.letter, c);
        }
    }

    /// Plain letters, of which most text is.
    fn put_ascii(&mut self, mut text: &[u8]) {
        while !text.is_empty() {
            if self.page().full && self.modes.wrap {
                self.wrap();
            }
            let (columns, look) = (self.columns, self.look);
            let page = self.page();
            let At { row, column } = page.at;
            let (now, rest) = text.split_at(text.len().min(columns - column));
            let row = &mut page.rows[row];
            row.halve(column, column + now.len(), look);
            for (cell, &letter) in row.cells[column..].iter_mut().zip(now) {
                *cell = Cell { letter: u32::from(letter), look };
            }
            page.full = column + now.len() == columns;
            page.at.column = (column + now.len()).min(columns - 1);
            self.last = now.last().map(|&b| char::from(b));
            text = rest;
            if !self.modes.wrap && !text.is_empty() {
                // Without wrapping the last letter stands in the last column.
                text = &text[text.len() - 1..];
                let cell = Cell { letter: u32::from(text[0]), look };
                let row = self.at().row;
                self.page().rows[row].cells[columns - 1] = cell;
                return;
            }
        }
    }

    fn erase_line(&mut self, what: usize) {
        let (At { row, column }, columns, look) = (self.at(), self.columns, self.look);
        let row = &mut self.page().rows[row];
        match what {
            0 => row.erase(column, columns, look),
            1 => row.erase(0, column + 1, look),
            2 => row.erase(0, columns, look),
            _ => {}
        }
        self.page().full = false;
    }

    fn erase_screen(&mut self, what: usize) {
        let (row, columns, look) = (self.at().row, self.columns, self.look);
        match what {
            0 => {
                self.erase_line(0);
                self.page().rows[row + 1..].iter_mut().for_each(|r| r.clear(columns, look));
            }
            1 => {
                self.page().rows[..row].iter_mut().for_each(|r| r.clear(columns, look));
                self.erase_line(1);
            }
            2 => {
                // The user can scroll back to what was there.
                let used = self.main.rows.iter().rposition(|r| r.cells.iter().any(|c| c.letter != u32::from(b' ')));
                if let Some(last) = used.filter(|_| self.over.is_none()) {
                    self.scroll_up(0, last, last + 1, true);
                }
                self.page().rows.iter_mut().for_each(|r| r.clear(columns, look));
            }
            3 => self.forget(),
            _ => {}
        }
    }

    fn save(&mut self) {
        let saved =
            Saved { at: self.at(), look: self.look, origin: self.modes.origin, drawing: self.drawing, set: self.set };
        self.page().saved = saved;
    }

    fn restore(&mut self) {
        let saved = self.page().saved;
        self.go(saved.at.row, saved.at.column);
        (self.look, self.modes.origin, self.drawing, self.set) = (saved.look, saved.origin, saved.drawing, saved.set);
    }

    /// Shows the other page, blank, or leaves it.
    fn turn(&mut self, over: bool) {
        if over == self.is_over() {
            return;
        }
        if over {
            let mut page = Page::new(self.rows, self.columns);
            page.at = self.main.at;
            self.over = Some(page);
        } else {
            self.over = None;
        }
        (self.top, self.bottom) = (0, self.rows - 1);
        self.epoch += 1;
    }

    fn mode(&mut self, number: u16, on: bool) {
        let modes = &mut self.modes;
        match number {
            1 => modes.app_arrows = on,
            6 => {
                modes.origin = on;
                self.go_to(0, 0);
            }
            7 => modes.wrap = on,
            25 => modes.caret_shown = on,
            9 | 1000 | 1002 | 1003 => {
                let mouse = match number {
                    9 | 1000 => Mouse::Presses,
                    1002 => Mouse::Drags,
                    _ => Mouse::Moves,
                };
                modes.mouse = if on { mouse } else { Mouse::None };
            }
            1004 => modes.focus = on,
            1006 => modes.mouse_numbers = on,
            1007 => modes.wheel_arrows = on,
            47 | 1047 => self.turn(on),
            1048 => {
                if on {
                    self.save();
                } else {
                    self.restore();
                }
            }
            1049 => {
                if on && !self.is_over() {
                    self.save();
                }
                let was = self.is_over();
                self.turn(on);
                if !on && was {
                    self.restore();
                }
            }
            2004 => modes.paste_marks = on,
            2026 => modes.hold = on,
            _ => {}
        }
    }

    /// Whether the mode is on, if the terminal knows it.
    fn has_mode(&self, number: u16) -> Option<bool> {
        let m = &self.modes;
        Some(match number {
            1 => m.app_arrows,
            6 => m.origin,
            7 => m.wrap,
            25 => m.caret_shown,
            1000 => m.mouse == Mouse::Presses,
            1002 => m.mouse == Mouse::Drags,
            1003 => m.mouse == Mouse::Moves,
            1004 => m.focus,
            1006 => m.mouse_numbers,
            1007 => m.wheel_arrows,
            47 | 1047 | 1049 => self.is_over(),
            2004 => m.paste_marks,
            2026 => m.hold,
            _ => return None,
        })
    }

    /// The looks of what is written from now on.
    fn looks(&mut self, numbers: &Numbers) {
        let mut groups = numbers.groups();
        while let Some(group) = groups.next() {
            let look = &mut self.look;
            match group[0] {
                0 => *look = Look::default(),
                1 => look.set(Look::BOLD, true),
                2 => look.set(Look::DIM, true),
                3 => look.set(Look::ITALIC, true),
                4 => look.set(Look::UNDERLINE, group.get(1) != Some(&0)),
                7 => look.set(Look::SWAPPED, true),
                8 => look.set(Look::HIDDEN, true),
                9 => look.set(Look::STRUCK, true),
                21 => look.set(Look::UNDERLINE, true),
                22 => look.set(Look::BOLD | Look::DIM, false),
                23 => look.set(Look::ITALIC, false),
                24 => look.set(Look::UNDERLINE, false),
                27 => look.set(Look::SWAPPED, false),
                28 => look.set(Look::HIDDEN, false),
                29 => look.set(Look::STRUCK, false),
                n @ 30..=37 => look.ink = Ink::Of(n as u8 - 30),
                39 => look.ink = Ink::Plain,
                n @ 40..=47 => look.paper = Ink::Of(n as u8 - 40),
                49 => look.paper = Ink::Plain,
                n @ 90..=97 => look.ink = Ink::Of(n as u8 - 90 + 8),
                n @ 100..=107 => look.paper = Ink::Of(n as u8 - 100 + 8),
                n @ (38 | 48 | 58) => {
                    let ink = if group.len() > 1 {
                        joined_ink(&group[1..])
                    } else {
                        // The older way, in which the numbers of the colour stand for themselves.
                        let mut next = || groups.next().map_or(0, |g| g[0]);
                        match next() {
                            5 => Some(Ink::Of(next().min(255) as u8)),
                            2 => {
                                let [r, g, b] = [next(), next(), next()].map(|n| n.min(255) as u8);
                                Some(Ink::Rgb(r, g, b))
                            }
                            _ => None,
                        }
                    };
                    match (n, ink) {
                        (38, Some(ink)) => self.look.ink = ink,
                        (48, Some(ink)) => self.look.paper = ink,
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    fn answer(&mut self, text: &str) {
        // A program that asks and never reads gets no more than this.
        if self.answers.len() < 64 * 1024 {
            self.answers.extend_from_slice(text.as_bytes());
        }
    }

    fn tab(&mut self, by: usize, back: bool) {
        let mut column = self.at().column;
        for _ in 0..by.min(self.columns) {
            let stop = |c: &usize| self.tabs.get(*c).copied().unwrap_or(c.is_multiple_of(8));
            column = if back {
                (0..column).rev().find(stop).unwrap_or(0)
            } else {
                (column + 1..self.columns).find(stop).unwrap_or(self.columns - 1)
            };
        }
        self.page().at.column = column;
    }

    /// Gives the screen another size. The rows of the shell's page that went on with one another are joined and cut
    /// again, so that no text is lost.
    pub fn resize(&mut self, rows: usize, columns: usize) {
        let (rows, columns) = (rows.max(1), columns.max(2));
        if (rows, columns) == (self.rows, self.columns) {
            return;
        }
        if let Some(page) = &mut self.over {
            // The program draws its page anew. Until then the part around the caret shows.
            let above = (page.at.row + 1).saturating_sub(rows);
            page.rows.drain(..above);
            page.rows.iter_mut().for_each(|row| {
                row.halve(columns, columns, Look::default());
                row.cells.resize(columns, Cell::blank(Look::default()));
            });
            page.rows.resize_with(rows, || Row::new(columns, Look::default()));
            page.at = At { row: page.at.row - above, column: page.at.column.min(columns - 1) };
            page.full = false;
        }
        self.reflow(rows, columns);
        self.tabs.clear();
        (self.rows, self.columns) = (rows, columns);
        (self.top, self.bottom) = (0, rows - 1);
        self.epoch += 1;
    }

    fn reflow(&mut self, rows: usize, columns: usize) {
        let page = &mut self.main;
        let before = self.past.len();
        let caret = before + page.at.row;
        let full = page.rows.last().is_some_and(|r| r.cells.iter().any(|c| c.letter != u32::from(b' ')))
            || page.at.row + 1 == page.rows.len();
        let shown = page.rows.iter().map(|row| Line::new(&row.cells, row.goes_on, &self.marked));
        let old: Vec<Line> = std::mem::take(&mut self.past).into_iter().chain(shown).collect();
        let mut wrapped = Wrapped { columns, lines: Vec::with_capacity(old.len()), places: Vec::new() };
        let marks = [(before, 0), (caret, page.at.column + usize::from(page.full))];
        wrapped.all(old, &marks);
        let [top, at] = [0, 1].map(|i| wrapped.places.get(i).copied().unwrap_or_default());
        let mut lines = wrapped.lines;
        let used = lines.iter().rposition(|l| !l.text.is_empty()).map_or(0, |i| i + 1).max(at.0 + 1);
        lines.truncate(used);
        let height = used - top.0.min(used);
        let top = if height > rows {
            (used - rows).min(at.0)
        } else if full {
            // What is above comes back into view when there is room for it.
            top.0 - (rows - height).min(top.0)
        } else {
            top.0
        };
        let mut shown: Vec<Row> =
            lines.drain(top..).take(rows).map(|line| Row::of(&line, columns, &mut self.marked)).collect();
        shown.resize_with(rows, || Row::new(columns, Look::default()));
        let full = at.1 >= columns;
        page.at = At { row: at.0 - top, column: at.1.min(columns - 1) };
        (page.rows, page.full) = (shown, full);
        page.saved.at = At { row: page.saved.at.row.min(rows - 1), column: page.saved.at.column.min(columns - 1) };
        self.past = lines.into();
        self.trim(0);
    }
}

/// The colour in the numbers after `38:`, which are `5:n`, `2:r:g:b` or `2:space:r:g:b`.
fn joined_ink(numbers: &[u16]) -> Option<Ink> {
    let byte = |n: u16| n.min(255) as u8;
    match *numbers {
        [5, n, ..] => Some(Ink::Of(byte(n))),
        [2, r, g, b] => Some(Ink::Rgb(byte(r), byte(g), byte(b))),
        [2, _, r, g, b, ..] => Some(Ink::Rgb(byte(r), byte(g), byte(b))),
        _ => None,
    }
}

/// Lines that are cut anew for another number of columns.
struct Wrapped {
    columns: usize,
    lines: Vec<Line>,
    /// Where the marked places are now, as a line and a column.
    places: Vec<(usize, usize)>,
}

impl Wrapped {
    /// Cuts `old`, and finds the places `marks` in it, which are in order.
    fn all(&mut self, old: Vec<Line>, marks: &[(usize, usize)]) {
        let mut marks = marks.iter().copied().peekable();
        let mut joined: Vec<Line> = Vec::new();
        // The places in the joined lines, as columns from their start.
        let mut here: Vec<usize> = Vec::new();
        let mut wide = 0;
        let last = old.len().saturating_sub(1);
        for (i, line) in old.into_iter().enumerate() {
            while let Some((_, column)) = marks.next_if(|(at, _)| *at == i) {
                here.push(wide + column);
            }
            let ends = !line.goes_on || i == last;
            if ends && joined.is_empty() && here.is_empty() && line.text.len() <= self.columns {
                // Most lines are short, and stay as they are.
                self.lines.push(Line { goes_on: false, ..line });
                continue;
            }
            wide += line.text.chars().map(columns).sum::<usize>();
            joined.push(line);
            if ends {
                self.cut(&joined, &here);
                joined.clear();
                here.clear();
                wide = 0;
            }
        }
    }

    /// Cuts the text of `joined`, which is one line for the program.
    fn cut(&mut self, joined: &[Line], here: &[usize]) {
        let first = self.lines.len();
        let mut line = Cut::default();
        // How many columns were in the lines before the one that is filled.
        let mut starts = vec![0];
        let mut before = 0;
        for (text, look) in joined.iter().flat_map(Line::parts) {
            for c in text.chars() {
                let wide = columns(c);
                if line.wide + wide > self.columns {
                    before += line.wide;
                    starts.push(before);
                    self.lines.push(std::mem::take(&mut line).done(true));
                }
                line.push(c, wide, look);
            }
        }
        self.lines.push(line.done(false));
        for &at in here {
            let row = starts.iter().rposition(|&start| start <= at).unwrap_or(0);
            // Behind the last letter the caret stays in its line.
            self.places.push((first + row, (at - starts[row]).min(self.columns)));
        }
    }
}

#[derive(Default)]
struct Cut {
    text: String,
    looks: Vec<(u32, Look)>,
    wide: usize,
}

impl Cut {
    fn push(&mut self, c: char, wide: usize, look: Look) {
        self.text.push(c);
        self.wide += wide;
        let end = self.text.len() as u32;
        match self.looks.last_mut() {
            Some((to, last)) if *last == look => *to = end,
            _ => self.looks.push((end, look)),
        }
    }

    fn done(mut self, goes_on: bool) -> Line {
        if matches!(self.looks[..], [(_, look)] if look == Look::default()) {
            self.looks.clear();
        }
        Line { text: self.text.into(), looks: self.looks.into(), goes_on }
    }
}

impl Act for Screen {
    fn print(&mut self, text: &str) {
        if self.drawing[self.set] {
            for c in text.chars() {
                let drawn = (c as u32).checked_sub(0x5f).and_then(|i| DRAWING.chars().nth(i as usize));
                self.put(drawn.filter(|_| c < '\u{7f}').unwrap_or(c));
            }
            return;
        }
        if self.modes.insert {
            return text.chars().for_each(|c| self.put(c));
        }
        let mut rest = text;
        while !rest.is_empty() {
            let plain = rest.bytes().position(|b| !b.is_ascii()).unwrap_or(rest.len());
            let (now, after) = rest.split_at(plain);
            self.put_ascii(now.as_bytes());
            let other = after.find(|c: char| c.is_ascii()).unwrap_or(after.len());
            after[..other].chars().for_each(|c| self.put(c));
            rest = &after[other..];
        }
    }

    fn control(&mut self, byte: u8) {
        match byte {
            7 => self.news.bell = true,
            8 => {
                let page = self.page();
                page.at.column = page.at.column.saturating_sub(1);
                page.full = false;
            }
            9 => self.tab(1, false),
            10..=12 => {
                self.feed();
                if self.modes.newline {
                    self.page().at.column = 0;
                }
            }
            13 => {
                let page = self.page();
                page.at.column = 0;
                page.full = false;
            }
            14 | 15 => self.set = usize::from(byte == 14),
            _ => {}
        }
    }

    fn escape(&mut self, between: &[u8], last: u8) {
        match (between, last) {
            ([], b'7') => self.save(),
            ([], b'8') => self.restore(),
            ([], b'D') => self.feed(),
            ([], b'E') => {
                self.feed();
                self.page().at.column = 0;
            }
            ([], b'H') => {
                let column = self.at().column;
                let from = self.tabs.len();
                self.tabs.extend((from..self.columns).map(|c| c.is_multiple_of(8)));
                self.tabs[column] = true;
            }
            ([], b'M') => {
                if self.at().row == self.top {
                    self.scroll_down(self.top, self.bottom, 1);
                } else {
                    let page = self.page();
                    page.at.row = page.at.row.saturating_sub(1);
                }
                self.page().full = false;
            }
            ([], b'c') => self.reset(),
            ([b'(' | b')'], _) => self.drawing[usize::from(between == b")")] = last == b'0',
            ([b'#'], b'8') => {
                let cell = Cell { letter: u32::from(b'E'), look: Look::default() };
                self.page().rows.iter_mut().for_each(|row| row.cells.fill(cell));
            }
            _ => {}
        }
    }

    fn command(&mut self, mark: u8, numbers: &Numbers, between: &[u8], last: u8) {
        let n = numbers.get(0, 1);
        let what = numbers.get(0, 0);
        let (At { row, column }, columns, look) = (self.at(), self.columns, self.look);
        let (top, bottom) = (self.top, self.bottom);
        let inside = (top..=bottom).contains(&row);
        match (mark, between, last) {
            (0, [], b'@') => {
                let line = &mut self.page().rows[row];
                let by = n.min(columns - column);
                line.halve(column, column, look);
                line.halve(columns - by, columns - by, look);
                line.cells[column..].rotate_right(by);
                line.cells[column..column + by].fill(Cell::blank(look));
                self.page().full = false;
            }
            (0, [], b'P') => {
                let line = &mut self.page().rows[row];
                let by = n.min(columns - column);
                line.halve(column, column + by, look);
                line.cells[column..].rotate_left(by);
                line.cells[columns - by..].fill(Cell::blank(look));
                self.page().full = false;
            }
            (0, [], b'X') => self.page().rows[row].erase(column, column + n, look),
            // Up and down stop at the edge of the part that scrolls, when the caret is in it.
            (0, [], b'A' | b'F') => {
                let to = row.saturating_sub(n).max(if row >= top { top } else { 0 });
                self.go(to, if last == b'F' { 0 } else { column });
            }
            (0, [], b'B' | b'E' | b'e') => {
                let to = (row + n).min(if row <= bottom { bottom } else { self.rows - 1 });
                self.go(to, if last == b'E' { 0 } else { column });
            }
            (0, [], b'C' | b'a') => self.go(row, column + n),
            (0, [], b'D') => self.go(row, column.saturating_sub(n)),
            (0, [], b'G' | b'`') => self.go(row, n - 1),
            (0, [], b'd') => self.go_to(n - 1, column),
            (0, [], b'H' | b'f') => self.go_to(n - 1, numbers.get(1, 1) - 1),
            (0, [], b'I') => self.tab(n, false),
            (0, [], b'Z') => self.tab(n, true),
            (0 | b'?', [], b'J') => self.erase_screen(what),
            (0 | b'?', [], b'K') => self.erase_line(what),
            (0, [], b'L') if inside => {
                self.scroll_down(row, bottom, n);
                self.go(row, 0);
            }
            (0, [], b'M') if inside => {
                self.scroll_up(row, bottom, n, false);
                self.go(row, 0);
            }
            (0, [], b'S') => self.scroll_up(top, bottom, n, true),
            (0, [], b'T') if numbers.groups().count() == 1 => self.scroll_down(top, bottom, n),
            (0, [], b'b') => {
                if let Some(c) = self.last {
                    (0..n.min(columns * self.rows)).for_each(|_| self.put(c));
                }
            }
            (0, [], b'g') => match what {
                0 => {
                    let from = self.tabs.len();
                    self.tabs.extend((from..columns).map(|c| c.is_multiple_of(8)));
                    self.tabs[column] = false;
                }
                3 => self.tabs = vec![false; columns],
                _ => {}
            },
            (0, [], b'm') => self.looks(numbers),
            (0, [], b'r') => {
                let (from, to) = (n - 1, numbers.get(1, self.rows as u16).min(self.rows) - 1);
                if from < to {
                    (self.top, self.bottom) = (from, to);
                    self.go_to(0, 0);
                }
            }
            (0, [], b's') => self.save(),
            (0, [], b'u') => self.restore(),
            (0, [], b'h' | b'l') => {
                for group in numbers.groups() {
                    match group[0] {
                        4 => self.modes.insert = last == b'h',
                        20 => self.modes.newline = last == b'h',
                        _ => {}
                    }
                }
            }
            (b'?', [], b'h' | b'l') => numbers.groups().for_each(|group| self.mode(group[0], last == b'h')),
            (b'?', [b'$'], b'p') => {
                let number = numbers.get(0, 0) as u16;
                let state = self.has_mode(number).map_or(0, |on| if on { 1 } else { 2 });
                self.answer(&format!("\x1b[?{number};{state}$y"));
            }
            (0, [b'!'], b'p') => {
                // The modes and the look as at the start. The text stays.
                self.modes = Modes { hold: self.modes.hold, ..Modes::default() };
                (self.look, self.drawing, self.set) = (Look::default(), [false; 2], 0);
                (self.top, self.bottom) = (0, self.rows - 1);
                self.caret = Caret::default();
                self.page().saved = Saved::default();
            }
            (0, [b' '], b'q') => {
                self.caret = match what {
                    3 | 4 => Caret::Underline,
                    5 | 6 => Caret::Bar,
                    _ => Caret::Block,
                };
            }
            // What the terminal is: a VT220 with colours.
            (0, [], b'c') if what == 0 => self.answer("\x1b[?62;22c"),
            (b'>', [], b'c') if what == 0 => self.answer("\x1b[>1;0;0c"),
            (0, [], b'n') if what == 5 => self.answer("\x1b[0n"),
            (0 | b'?', [], b'n') if what == 6 => {
                let row = if self.modes.origin { row.saturating_sub(top) } else { row };
                let mark = if mark == b'?' { "?" } else { "" };
                self.answer(&format!("\x1b[{mark}{};{}R", row + 1, column + 1));
            }
            (0, [], b't') if what == 18 => self.answer(&format!("\x1b[8;{};{}t", self.rows, columns)),
            _ => {}
        }
    }

    fn tell(&mut self, text: &[u8]) {
        let Some(split) = text.iter().position(|&b| b == b';') else { return };
        let (number, rest) = (&text[..split], &text[split + 1..]);
        match number {
            b"0" | b"2" => {
                let title: String = String::from_utf8_lossy(rest).chars().filter(|c| !c.is_control()).collect();
                if title != self.title {
                    self.title = title;
                    self.news.title = true;
                }
            }
            // The marks of FinalTerm: a prompt, the letters after it, and the output of a command.
            b"133" if !cfg!(windows) || rest.ends_with(shells::OWN_MARK) => match rest.first() {
                Some(b'A' | b'B') => self.prompt = Some(true),
                Some(b'C') => self.prompt = Some(false),
                _ => {}
            },
            // Programs ask for the colours to know whether the page is dark.
            b"10" | b"11" if rest == b"?" => {
                let [r, g, b] = self.colors[usize::from(number == b"11")];
                let number = String::from_utf8_lossy(number);
                self.answer(&format!("\x1b]{number};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}\x1b\\"));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "screen_tests.rs"]
mod tests;
