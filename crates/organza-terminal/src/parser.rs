//! Tells the text that a program writes from the commands in it, as the terminals since the VT100 do. The bytes come in
//! pieces that end anywhere, also in the middle of a letter or a command.

/// The most numbers that a command has. More are left out.
const NUMBERS: usize = 32;
/// The most bytes that are kept of a command with a text in it, such as a title.
const TEXT: usize = 4096;

/// What the bytes ask for.
pub(crate) trait Act {
    /// Letters to show. There is no control character in `text`.
    fn print(&mut self, text: &str);
    /// A control character below 0x20.
    fn control(&mut self, byte: u8);
    /// ESC, the bytes `between`, and `last`.
    fn escape(&mut self, between: &[u8], last: u8);
    /// ESC [, a mark such as `?` or 0 for none, numbers, the bytes `between`, and `last`.
    fn command(&mut self, mark: u8, numbers: &Numbers, between: &[u8], last: u8);
    /// ESC ] and a text up to its end.
    fn tell(&mut self, text: &[u8]);
}

/// The numbers of a command, each with those that a colon joins to it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Numbers {
    all: [u16; NUMBERS],
    len: usize,
    /// The bit `i` says that a colon stands before the number `i`.
    joined: u32,
}

impl Numbers {
    /// The number `at`, or `or` when it is 0 or missing.
    pub fn get(&self, at: usize, or: u16) -> usize {
        usize::from(self.all[..self.len].get(at).copied().filter(|&n| n != 0).unwrap_or(or))
    }

    /// Each number with those that are joined to it. A command without a number has one, 0.
    pub fn groups(&self) -> impl Iterator<Item = &[u16]> {
        let len = self.len.max(1);
        let mut at = 0;
        std::iter::from_fn(move || {
            let start = at;
            if start >= len {
                return None;
            }
            at += 1;
            while at < len && self.joined & 1 << at != 0 {
                at += 1;
            }
            Some(&self.all[start..at])
        })
    }

    fn digit(&mut self, digit: u8) {
        self.len = self.len.max(1);
        if self.len <= NUMBERS {
            let n = &mut self.all[self.len - 1];
            *n = n.saturating_mul(10).saturating_add(u16::from(digit - b'0'));
        }
    }

    fn next(&mut self, joined: bool) {
        self.len = self.len.max(1) + 1;
        if self.len > NUMBERS {
            // The last one takes what is written after it, and is not read.
            self.len = NUMBERS;
            self.all[NUMBERS - 1] = 0;
            return;
        }
        self.joined |= u32::from(joined) << (self.len - 1);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Text,
    Escape,
    /// The numbers of a command. True once a byte came that has no place there, so that the command is left out.
    Command(bool),
    /// The text of a command.
    Tell,
    /// A text that the terminal does not know, up to its end.
    Skip,
}

/// Reads bytes, and remembers where it is between two pieces of them.
#[derive(Debug, Default)]
pub(crate) struct Parser {
    state: State,
    /// The start of a letter whose end has not come yet.
    letter: Vec<u8>,
    mark: u8,
    numbers: Numbers,
    between: Vec<u8>,
    text: Vec<u8>,
}

impl Parser {
    /// Whether the last piece ended in the middle of a command or a letter.
    #[cfg(test)]
    pub fn waits(&self) -> bool {
        self.state != State::Text || !self.letter.is_empty()
    }

    /// Reads the next piece.
    pub fn read(&mut self, mut bytes: &[u8], act: &mut impl Act) {
        while let Some(&byte) = bytes.first() {
            if self.state == State::Text && byte >= 0x20 && byte != 0x7f {
                let end = bytes.iter().position(|&b| b < 0x20 || b == 0x7f).unwrap_or(bytes.len());
                self.letters(&bytes[..end], end < bytes.len(), act);
                bytes = &bytes[end..];
                continue;
            }
            if !self.letter.is_empty() {
                self.letter.clear();
                act.print("\u{fffd}");
            }
            bytes = &bytes[1..];
            self.byte(byte, act);
        }
    }

    /// Letters without a control character. `ended` says that one follows, so that no letter goes on after them.
    fn letters(&mut self, mut bytes: &[u8], ended: bool, act: &mut impl Act) {
        while !self.letter.is_empty() {
            let Some((&byte, rest)) = bytes.split_first() else { break };
            self.letter.push(byte);
            match std::str::from_utf8(&self.letter) {
                Ok(letter) => self.show(letter, act),
                Err(e) if e.error_len().is_none() => {
                    bytes = rest;
                    continue;
                }
                Err(_) => {
                    // The byte does not go on with the letter: it starts another one.
                    self.letter.clear();
                    act.print("\u{fffd}");
                    break;
                }
            }
            self.letter.clear();
            bytes = rest;
        }
        while !bytes.is_empty() {
            match std::str::from_utf8(bytes) {
                Ok(text) => return self.show(text, act),
                Err(e) => {
                    let (good, bad) = bytes.split_at(e.valid_up_to());
                    self.show(std::str::from_utf8(good).unwrap_or_default(), act);
                    match e.error_len() {
                        Some(len) => {
                            act.print("\u{fffd}");
                            bytes = &bad[len..];
                        }
                        None if ended => return act.print("\u{fffd}"),
                        None => {
                            self.letter.extend_from_slice(bad);
                            return;
                        }
                    }
                }
            }
        }
    }

    /// Shows `text` without the control characters from 0x80 on, which no program sends in UTF-8.
    fn show(&self, text: &str, act: &mut impl Act) {
        let hidden = |c: char| ('\u{80}'..'\u{a0}').contains(&c);
        if text.is_ascii() {
            if !text.is_empty() {
                act.print(text);
            }
        } else {
            text.split(hidden).filter(|part| !part.is_empty()).for_each(|part| act.print(part));
        }
    }

    fn byte(&mut self, byte: u8, act: &mut impl Act) {
        match (self.state, byte) {
            (State::Tell, 0x1b | 0x07 | 0x18 | 0x1a) => {
                // It ends with BEL, or with ESC and a backslash, which then is a command that does nothing.
                let whole = byte == 0x1b || byte == 0x07;
                let text = std::mem::take(&mut self.text);
                self.state = if byte == 0x1b { State::Escape } else { State::Text };
                self.between.clear();
                if whole {
                    act.tell(&text);
                }
            }
            (_, 0x1b) => {
                self.state = State::Escape;
                self.between.clear();
            }
            (_, 0x18 | 0x1a) => self.state = State::Text,
            (State::Tell, _) => {
                if self.text.len() < TEXT && byte >= 0x20 {
                    self.text.push(byte);
                }
            }
            (State::Skip, _) => {}
            (_, 0..0x20) => act.control(byte),
            (_, 0x7f) => {}
            (State::Text, _) => {}
            (State::Escape, 0x20..0x30) => self.between.push(byte),
            (State::Escape, _) if self.between.is_empty() => self.start(byte, act),
            (State::Escape, _) => {
                self.state = State::Text;
                act.escape(&self.between, byte);
            }
            (State::Command(bad), _) => self.command(byte, bad, act),
        }
    }

    /// The byte after ESC.
    fn start(&mut self, byte: u8, act: &mut impl Act) {
        self.state = match byte {
            b'[' => {
                self.mark = 0;
                self.numbers = Numbers::default();
                State::Command(false)
            }
            b']' => {
                self.text.clear();
                State::Tell
            }
            b'P' | b'X' | b'^' | b'_' => State::Skip,
            _ => {
                self.state = State::Text;
                return act.escape(&[], byte);
            }
        };
    }

    fn command(&mut self, byte: u8, bad: bool, act: &mut impl Act) {
        match byte {
            0x40..0x7f => {
                self.state = State::Text;
                if !bad {
                    act.command(self.mark, &self.numbers, &self.between, byte);
                }
            }
            0x20..0x30 => self.between.push(byte),
            _ if !self.between.is_empty() => self.state = State::Command(true),
            b'0'..=b'9' => self.numbers.digit(byte),
            b';' | b':' => self.numbers.next(byte == b':'),
            b'<'..=b'?' if self.numbers.len == 0 && self.mark == 0 => self.mark = byte,
            _ => self.state = State::Command(true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Heard(Vec<String>);

    impl Act for Heard {
        fn print(&mut self, text: &str) {
            // Letters come in pieces of any length.
            match self.0.last_mut().filter(|last| last.starts_with('\'')) {
                Some(last) => last.push_str(text),
                None => self.0.push(format!("'{text}")),
            }
        }
        fn control(&mut self, byte: u8) {
            self.0.push(format!("^{byte:x}"));
        }
        fn escape(&mut self, between: &[u8], last: u8) {
            self.0.push(format!("esc {}{}", String::from_utf8_lossy(between), last as char));
        }
        fn command(&mut self, mark: u8, numbers: &Numbers, between: &[u8], last: u8) {
            let mark = if mark == 0 { String::new() } else { (mark as char).to_string() };
            let groups: Vec<_> = numbers.groups().map(|g| format!("{g:?}")).collect();
            self.0.push(format!("csi {mark}{}{}{}", groups.concat(), String::from_utf8_lossy(between), last as char));
        }
        fn tell(&mut self, text: &[u8]) {
            self.0.push(format!("osc {}", String::from_utf8_lossy(text)));
        }
    }

    /// What the bytes ask for, which is the same whole, byte by byte and in pieces of three.
    fn heard(bytes: &[u8]) -> Vec<String> {
        let read = |size: usize| {
            let (mut parser, mut heard) = (Parser::default(), Heard::default());
            bytes.chunks(size).for_each(|piece| parser.read(piece, &mut heard));
            heard.0
        };
        let whole = read(bytes.len().max(1));
        assert_eq!(read(1), whole, "byte by byte");
        assert_eq!(read(3), whole, "in threes");
        whole
    }

    #[test]
    fn text_and_commands_are_told_apart() {
        assert_eq!(
            heard(b"ab\r\n\x1b[1;31mc\x1b[m\x1b7\x1b(0\x1b[?25l\x1b[ q\x1b[2 q"),
            [
                "'ab",
                "^d",
                "^a",
                "csi [1][31]m",
                "'c",
                "csi [0]m",
                "esc 7",
                "esc (0",
                "csi ?[25]l",
                "csi [0] q",
                "csi [2] q"
            ]
        );
    }

    #[test]
    fn a_colon_joins_numbers_and_a_missing_one_is_nought() {
        assert_eq!(heard(b"\x1b[38:2::1:2:3;4:3;;5m"), ["csi [38, 2, 0, 1, 2, 3][4, 3][0][5]m"]);
        assert_eq!(heard(b"\x1b[;H"), ["csi [0][0]H"]);
        assert_eq!(heard(b"\x1b[99999999m"), ["csi [65535]m"]);
        let many = format!("\x1b[{}m", vec!["1"; 40].join(";"));
        assert_eq!(heard(many.as_bytes()).len(), 1);
    }

    #[test]
    fn a_title_ends_with_a_bell_or_a_backslash() {
        assert_eq!(
            heard("\x1b]0;a \u{e9}\x07b\x1b]2;c\x1b\\d".as_bytes()),
            ["osc 0;a \u{e9}", "'b", "osc 2;c", "esc \\", "'d"]
        );
        let long = [b"\x1b]0;".as_slice(), &[b'a'; 9000], b"\x07b"].concat();
        assert_eq!(heard(&long)[0].len(), TEXT + 4);
        assert_eq!(heard(b"\x1b]0;half\x18b"), ["'b"], "one that is taken back says nothing");
    }

    #[test]
    fn what_is_not_known_is_left_out() {
        assert_eq!(heard(b"\x1bPq#0;2~~\x1b\\a"), ["esc \\", "'a"]);
        assert_eq!(heard(b"\x1b[1?2ma\x1b[ 1mb"), ["'ab"]);
        assert_eq!(heard(b"\x1b[1\x18a\x1b\x1b[Kb"), ["'a", "csi [0]K", "'b"]);
        assert_eq!(heard(b"\x1b[1\r2A"), ["^d", "csi [12]A"], "a control character works inside a command");
    }

    #[test]
    fn letters_that_are_broken_show_a_sign_and_whole_ones_stay() {
        assert_eq!(heard("\u{4f60}\u{e9}\u{1f600}".as_bytes()), ["'\u{4f60}\u{e9}\u{1f600}"]);
        assert_eq!(heard(b"a\xffb\xe4\xbdc\xe4\nd"), ["'a\u{fffd}b\u{fffd}c\u{fffd}", "^a", "'d"]);
        assert_eq!(heard("a\u{85}b\u{9b}1m".as_bytes()), ["'ab1m"]);
        let mut parser = Parser::default();
        parser.read(b"\xe4\xbd", &mut Heard::default());
        assert!(parser.waits());
    }
}
