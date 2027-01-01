//! The bytes that programs get for keys, the mouse and pasted text, as xterm sends them.

/// The keys that are held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Held {
    pub shift: bool,
    pub alt: bool,
    pub control: bool,
}

impl Held {
    fn number(self) -> u8 {
        u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.control)
    }
}

/// The bytes for the key `name`, as [`organza::Key`] names it. `app_arrows` says that the program asked for the other
/// codes of the arrows. None for a key that types its letter, and for one that no program knows.
pub(crate) fn key(name: &str, held: Held, app_arrows: bool) -> Option<Vec<u8>> {
    let number = held.number() + 1;
    let letter = |last: char, app: bool| match (number, app) {
        (1, true) => format!("\x1bO{last}"),
        (1, false) => format!("\x1b[{last}"),
        _ => format!("\x1b[1;{number}{last}"),
    };
    let tilde = |code: u8| if number == 1 { format!("\x1b[{code}~") } else { format!("\x1b[{code};{number}~") };
    let plain = |byte: u8| if held.alt { vec![0x1b, byte] } else { vec![byte] };
    let code = match name {
        "up" => letter('A', app_arrows),
        "down" => letter('B', app_arrows),
        "right" => letter('C', app_arrows),
        "left" => letter('D', app_arrows),
        "home" => letter('H', app_arrows),
        "end" => letter('F', app_arrows),
        "f1" => letter('P', true),
        "f2" => letter('Q', true),
        "f3" => letter('R', true),
        "f4" => letter('S', true),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        // With Control it leaves the terminal, which nothing else does.
        "tab" if held.control => return None,
        "tab" if held.shift => "\x1b[Z".into(),
        "tab" => return Some(plain(b'\t')),
        "enter" => return Some(plain(b'\r')),
        "escape" => return Some(plain(0x1b)),
        "backspace" => return Some(plain(if held.control { 8 } else { 0x7f })),
        "space" if held.control => return Some(plain(0)),
        "space" if held.alt => return Some(plain(b' ')),
        _ => return typed(name, held),
    };
    Some(code.into_bytes())
}

/// The bytes for a letter with Control or Alt.
fn typed(name: &str, held: Held) -> Option<Vec<u8>> {
    let mut chars = name.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return None };
    let mut out = if held.alt { vec![0x1b] } else { Vec::new() };
    if held.control {
        out.push(match c.to_ascii_lowercase() {
            c @ 'a'..='z' => c as u8 & 0x1f,
            '@' | '2' => 0,
            '[' | '3' => 0x1b,
            '\\' | '4' => 0x1c,
            ']' | '5' => 0x1d,
            '^' | '6' => 0x1e,
            '_' | '/' | '7' => 0x1f,
            '?' | '8' => 0x7f,
            _ => return None,
        });
    } else if held.alt {
        out.extend(name.as_bytes());
    } else {
        return None;
    }
    Some(out)
}

/// What the mouse does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Press,
    Release,
    /// It moves with a button held.
    Drag,
}

/// The buttons as programs count them.
pub(crate) const LEFT: u8 = 0;
pub(crate) const MIDDLE: u8 = 1;
pub(crate) const RIGHT: u8 = 2;
pub(crate) const WHEEL_UP: u8 = 64;
pub(crate) const WHEEL_DOWN: u8 = 65;

/// The bytes for the mouse at a column and a row, from 0. The older way, without `numbers`, has no words for places
/// past 222, and none are sent.
pub(crate) fn mouse(button: u8, act: Act, held: Held, (column, row): (usize, usize), numbers: bool) -> Vec<u8> {
    let held = 4 * u8::from(held.shift) + 8 * u8::from(held.alt) + 16 * u8::from(held.control);
    let code = button + held + if act == Act::Drag { 32 } else { 0 };
    if numbers {
        let last = if act == Act::Release { 'm' } else { 'M' };
        return format!("\x1b[<{code};{};{}{last}", column + 1, row + 1).into_bytes();
    }
    if column.max(row) > 222 {
        return Vec::new();
    }
    // It does not say which button was let go.
    let code = if act == Act::Release { 3 + held } else { code };
    vec![0x1b, b'[', b'M', 32 + code, 33 + column as u8, 33 + row as u8]
}

/// The bytes for a text that is pasted. With `marks` the program sees where it starts and ends, and does not run it.
/// Control characters are left out, so that a text can neither end that part by itself nor press keys.
pub(crate) fn pasted(text: &str, marks: bool) -> Vec<u8> {
    let text: String = text
        .replace("\r\n", "\r")
        .chars()
        .map(|c| if c == '\n' { '\r' } else { c })
        .filter(|c| !c.is_control() || matches!(c, '\r' | '\t'))
        .collect();
    if marks { format!("\x1b[200~{text}\x1b[201~").into_bytes() } else { text.into_bytes() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Held = Held { shift: false, alt: false, control: false };
    const SHIFT: Held = Held { shift: true, ..NONE };
    const ALT: Held = Held { alt: true, ..NONE };
    const CONTROL: Held = Held { control: true, ..NONE };

    #[test]
    fn keys_have_the_codes_that_programs_know() {
        for (name, held, app, code) in [
            ("up", NONE, false, "\x1b[A"),
            ("up", NONE, true, "\x1bOA"),
            ("left", CONTROL, true, "\x1b[1;5D"),
            ("right", Held { shift: true, ..ALT }, false, "\x1b[1;4C"),
            ("home", NONE, false, "\x1b[H"),
            ("end", SHIFT, false, "\x1b[1;2F"),
            ("insert", NONE, false, "\x1b[2~"),
            ("insert", SHIFT, false, "\x1b[2;2~"),
            ("insert", CONTROL, false, "\x1b[2;5~"),
            ("delete", NONE, false, "\x1b[3~"),
            ("pagedown", CONTROL, false, "\x1b[6;5~"),
            ("f1", NONE, false, "\x1bOP"),
            ("f1", SHIFT, false, "\x1b[1;2P"),
            ("f12", NONE, false, "\x1b[24~"),
            ("tab", NONE, false, "\t"),
            ("tab", SHIFT, false, "\x1b[Z"),
            ("enter", NONE, false, "\r"),
            ("enter", ALT, false, "\x1b\r"),
            ("escape", NONE, false, "\x1b"),
            ("backspace", NONE, false, "\x7f"),
            ("backspace", CONTROL, false, "\x08"),
            ("backspace", ALT, false, "\x1b\x7f"),
            ("space", CONTROL, false, "\0"),
            ("c", CONTROL, false, "\x03"),
            ("C", Held { shift: true, ..CONTROL }, false, "\x03"),
            ("[", CONTROL, false, "\x1b"),
            ("/", CONTROL, false, "\x1f"),
            ("b", ALT, false, "\x1bb"),
            ("b", Held { control: true, ..ALT }, false, "\x1b\x02"),
        ] {
            assert_eq!(key(name, held, app).as_deref(), Some(code.as_bytes()), "{name} {held:?}");
        }
        for (name, held) in [("a", NONE), ("A", SHIFT), ("space", NONE), ("tab", CONTROL), ("\u{e9}", CONTROL)] {
            assert_eq!(key(name, held, false), None, "{name} {held:?}");
        }
    }

    #[test]
    fn the_mouse_says_its_button_and_its_place() {
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
        assert_eq!(text(mouse(LEFT, Act::Press, NONE, (0, 0), true)), "\x1b[<0;1;1M");
        assert_eq!(text(mouse(RIGHT, Act::Release, CONTROL, (300, 4), true)), "\x1b[<18;301;5m");
        assert_eq!(text(mouse(LEFT, Act::Drag, SHIFT, (1, 2), true)), "\x1b[<36;2;3M");
        assert_eq!(mouse(LEFT, Act::Release, NONE, (0, 1), false), b"\x1b[M#!\"");
        assert_eq!(mouse(WHEEL_DOWN, Act::Press, NONE, (0, 0), false), b"\x1b[Ma!!");
        assert_eq!(mouse(LEFT, Act::Press, NONE, (223, 0), false), b"");
    }

    #[test]
    fn pasted_text_presses_no_keys() {
        assert_eq!(pasted("a\r\nb\nc\td\u{e9}", false), "a\rb\rc\td\u{e9}".as_bytes());
        assert_eq!(pasted("a\x1b[201~\x03rm\u{9b}\n", true), b"\x1b[200~a[201~rm\r\x1b[201~");
    }
}
