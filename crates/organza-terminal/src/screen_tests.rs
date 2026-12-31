use super::*;

fn model(rows: usize, columns: usize, text: &str) -> Model {
    let mut terminal = Model::new(rows, columns, 1000);
    terminal.write(text.as_bytes());
    terminal
}

/// The rows of the screen as texts.
fn shown(terminal: &Model) -> Vec<String> {
    let screen = &terminal.screen;
    let end = screen.numbers().end;
    (end - screen.rows as u64..end).map(|n| screen.line(n).text.to_string()).collect()
}

/// All rows, with those that scrolled away.
fn all(terminal: &Model) -> Vec<String> {
    terminal.screen.numbers().map(|n| terminal.screen.line(n).text.to_string()).collect()
}

fn caret(terminal: &Model) -> (usize, usize) {
    let At { row, column } = terminal.screen.at();
    (row, column)
}

/// The look of the letter `letter`, which is on the screen once.
fn look(terminal: &Model, letter: char) -> Look {
    let page = terminal.screen.over.as_ref().unwrap_or(&terminal.screen.main);
    page.rows.iter().flat_map(|r| &r.cells).find(|c| c.letter == letter as u32).expect("it is shown").look
}

fn answers(text: &str) -> String {
    String::from_utf8(model(5, 20, text).screen.answers).unwrap()
}

#[test]
fn text_goes_on_in_the_next_row_and_scrolls_away_at_the_end() {
    let t = model(3, 5, "abcdefg\r\nhi\r\nj");
    assert_eq!((shown(&t), caret(&t)), (vec!["fg".into(), "hi".into(), "j".into()], (2, 1)));
    assert_eq!(all(&t), ["abcde", "fg", "hi", "j"]);
    assert!(t.screen.line(0).goes_on && !t.screen.line(1).goes_on);
    let t = model(3, 5, "abcde\r\nf");
    assert_eq!(shown(&t), ["abcde", "f", ""], "a full row alone does not go on");
    let t = model(2, 5, "\x1b[?7labcdefg\u{4f60}");
    assert_eq!(shown(&t), ["abcdg", ""], "without wrapping it stays in its row");
}

#[test]
fn wide_letters_take_two_places_and_are_never_halved() {
    let t = model(3, 5, "ab\u{4f60}\u{597d}x");
    assert_eq!(shown(&t), ["ab\u{4f60}", "\u{597d}x", ""]);
    assert_eq!(caret(&t), (1, 3));
    let t = model(1, 6, "\u{4f60}\u{597d}\x1b[2Gx\x1b[3Gy");
    assert_eq!(shown(&t), [" xy"], "a letter over a half takes the other half away");
    let t = model(1, 6, "\u{4f60}\u{597d}\x1b[1Gab");
    assert_eq!(shown(&t), ["ab\u{597d}"]);
    let t = model(1, 6, "e\u{301}\u{4f60}\u{fe0f}\u{1f600}\x1b[1Gx");
    assert_eq!(shown(&t), ["x\u{4f60}\u{fe0f}\u{1f600}"]);
    let t = model(1, 3, "abc\u{301}");
    assert_eq!(shown(&t), ["abc\u{301}"], "a mark on the last letter of a full row");
}

#[test]
fn the_caret_goes_where_it_is_sent() {
    for (moves, at) in [
        ("\x1b[3;4H", (2, 3)),
        ("\x1b[H", (0, 0)),
        ("\x1b[99;99H", (4, 9)),
        ("\x1b[3;4H\x1b[A\x1b[2D", (1, 1)),
        ("\x1b[3;4H\x1b[9A\x1b[99D", (0, 0)),
        ("\x1b[2B\x1b[3C", (2, 3)),
        ("\x1b[3;4H\x1b[E", (3, 0)),
        ("\x1b[3;4H\x1b[F", (1, 0)),
        ("\x1b[3;4H\x1b[7G\x1b[2d", (1, 6)),
        ("ab\tc", (0, 9)),
        ("a\t\x1b[Z", (0, 0)),
        ("\x1b[4G\x1bH\r\t", (0, 3)),
        ("\x1b[3g\t", (0, 9)),
        ("abc\x08\x08", (0, 1)),
        ("\x1b[2;3H\x1b7\x1b[H\x1b8", (1, 2)),
        ("\x1b[2;4r\x1b[?6h\x1b[2;2H", (2, 1)),
        ("\x1b[2;4r\x1b[4;1H\x1b[9B", (3, 0)),
    ] {
        assert_eq!(caret(&model(5, 10, moves)), at, "{moves:?}");
    }
}

#[test]
fn parts_of_a_row_and_of_the_page_are_erased() {
    let page = "abcde\r\nfghij\r\nklmno\x1b[2;3H";
    for (what, left) in [
        ("\x1b[K", ["abcde", "fg", "klmno"]),
        ("\x1b[1K", ["abcde", "   ij", "klmno"]),
        ("\x1b[2K", ["abcde", "", "klmno"]),
        ("\x1b[J", ["abcde", "fg", ""]),
        ("\x1b[1J", ["", "   ij", "klmno"]),
        ("\x1b[2X", ["abcde", "fg  j", "klmno"]),
        ("\x1b[2P", ["abcde", "fgj", "klmno"]),
        ("\x1b[2@", ["abcde", "fg  h", "klmno"]),
        ("\x1b[L", ["abcde", "", "fghij"]),
        ("\x1b[M", ["abcde", "klmno", ""]),
        ("\x1bM\x1bM\x1bM", ["", "", "abcde"]),
        ("\x1b[4hxy\x1b[4l", ["abcde", "fgxyh", "klmno"]),
        ("\x1b[H\x1b[3bx", ["oooxe", "fghij", "klmno"]),
    ] {
        assert_eq!(shown(&model(3, 5, &format!("{page}{what}"))), left, "{what:?}");
    }
}

#[test]
fn a_part_of_the_page_scrolls_alone() {
    let rows = "a\r\nb\r\nc\r\nd\r\ne";
    let t = model(5, 5, &format!("{rows}\x1b[2;4r\x1b[4;1H\nx"));
    assert_eq!(shown(&t), ["a", "c", "d", "x", "e"]);
    assert_eq!(t.screen.past.len(), 0, "what leaves the middle of a page is not kept");
    let t = model(5, 5, &format!("{rows}\x1b[2;4r\x1b[2;1H\x1bMx"));
    assert_eq!(shown(&t), ["a", "x", "b", "c", "e"]);
    let t = model(5, 5, &format!("{rows}\x1b[1;4r\x1b[4;1H\nx"));
    assert_eq!(all(&t), ["a", "b", "c", "d", "x", "e"]);
    let t = model(5, 5, &format!("{rows}\x1b[2S\x1b[T"));
    assert_eq!(shown(&t), ["", "c", "d", "e", ""]);
}

#[test]
fn looks_are_read_in_every_way_they_are_written() {
    let t = model(
        3,
        40,
        "\x1b[1;3;4;31;42ma\x1b[22;23;24;39;49mb\x1b[38;5;200;48;2;1;2;3mc\x1b[0;38:2::4:5:6;48:5:7md\x1b[;91;107me\
         \x1b[m\x1b[4:0mf\x1b[7;2;9;8mg\x1b[58;5;1;1mh\x1b[38:2:7:8:9mi",
    );
    let bold = Look::BOLD;
    let plain = Look::default();
    for (letter, expected) in [
        ('a', Look { ink: Ink::Of(1), paper: Ink::Of(2), marks: bold | Look::ITALIC | Look::UNDERLINE }),
        ('b', plain),
        ('c', Look { ink: Ink::Of(200), paper: Ink::Rgb(1, 2, 3), marks: 0 }),
        ('d', Look { ink: Ink::Rgb(4, 5, 6), paper: Ink::Of(7), marks: 0 }),
        ('e', Look { ink: Ink::Of(9), paper: Ink::Of(15), marks: 0 }),
        ('f', plain),
        ('g', Look { marks: Look::SWAPPED | Look::DIM | Look::STRUCK | Look::HIDDEN, ..plain }),
    ] {
        assert_eq!(look(&t, letter), expected, "{letter}");
    }
    assert!(look(&t, 'h').has(bold), "the colour of a line under the text is passed over");
    assert_eq!(look(&t, 'i').ink, Ink::Rgb(7, 8, 9));
    let t = model(1, 5, "\x1b[41m\x1b[Kx");
    assert_eq!(t.screen.line(0).parts().map(|(text, _)| text.len()).sum::<usize>(), 5, "erased places keep the paper");
}

#[test]
fn an_editor_has_a_page_of_its_own_and_leaves_that_of_the_shell_as_it_was() {
    let mut t = model(3, 10, "a\r\nb\r\nc\r\nd\x1b[31m\x1b[?1049h");
    assert_eq!((shown(&t), t.screen.is_over()), (vec![String::new(); 3], true));
    t.write(b"\x1b[Hx\r\n\n\n\n\ny");
    assert_eq!(all(&t), ["", "", "y"], "nothing of it is kept");
    t.write(b"\x1b[?1049l");
    assert_eq!((all(&t), caret(&t)), (vec!["a".into(), "b".into(), "c".into(), "d".into()], (2, 1)));
    t.write(b"\x1b[2J\x1b[Hz");
    assert_eq!(all(&t), ["a", "b", "c", "d", "z", "", ""], "what a clear takes away can be scrolled back to");
    t.write(b"\x1b[3J");
    assert_eq!(all(&t), ["z", "", ""]);
    t.write(b"\x1bc");
    assert_eq!((all(&t), look_of_next(&mut t)), (vec![String::new(); 3], Look::default()));
}

fn look_of_next(t: &mut Model) -> Look {
    t.write(b"q");
    look(t, 'q')
}

#[test]
fn programs_get_answers() {
    assert_eq!(answers("ab\x1b[6n"), "\x1b[1;3R");
    assert_eq!(answers("\x1b[2;4r\x1b[?6h\x1b[2;1H\x1b[6n"), "\x1b[2;1R");
    assert_eq!(answers("\x1b[5n\x1b[c\x1b[>c"), "\x1b[0n\x1b[?62;22c\x1b[>1;0;0c");
    assert_eq!(
        answers("\x1b[?2004h\x1b[?2004$p\x1b[?25l\x1b[?25$p\x1b[?77$p"),
        "\x1b[?2004;1$y\x1b[?25;2$y\x1b[?77;0$y"
    );
    assert_eq!(answers("\x1b]11;?\x07"), "\x1b]11;rgb:ffff/ffff/ffff\x1b\\");
    assert_eq!(answers("\x1b[18t\x1b[21t"), "\x1b[8;5;20t", "the title is not said: a file could set one to be typed");
    let mut t = model(2, 10, "\x1b]0;a \u{e9}\x07\x07");
    assert_eq!((t.screen.title.as_str(), t.screen.news), ("a \u{e9}", News { title: true, bell: true }));
    t.screen.news = News::default();
    t.write("\x1b]2;a \u{e9}\x07".as_bytes());
    assert_eq!(t.screen.news, News::default(), "the same title is no news");
}

#[test]
fn lines_are_drawn_with_the_old_letters() {
    let t = model(1, 10, "\x1b(0lqk\x1b(Bq\x1b)0\x0ex\x0fx");
    assert_eq!(shown(&t), ["\u{250c}\u{2500}\u{2510}q\u{2502}x"]);
}

#[test]
fn another_width_cuts_the_lines_anew_and_back() {
    let text = "one two three four\r\n\r\nfive \u{4f60}\u{597d}\u{4f60} six\r\n$ ";
    let mut t = model(6, 40, text);
    let before = (shown(&t), caret(&t));
    t.screen.resize(6, 10);
    assert_eq!(all(&t), ["one two th", "ree four", "", "five \u{4f60}\u{597d}", "\u{4f60} six", "$"]);
    assert_eq!(caret(&t), (5, 2));
    t.screen.resize(3, 7);
    assert_eq!(all(&t), ["one two", " three ", "four", "", "five \u{4f60}", "\u{597d}\u{4f60} si", "x", "$"]);
    assert_eq!((shown(&t).len(), caret(&t)), (3, (2, 2)));
    t.screen.resize(6, 40);
    assert_eq!((shown(&t), caret(&t)), before);
}

#[test]
fn another_height_keeps_the_caret_in_view_and_brings_rows_back() {
    let mut t = model(4, 10, "a\r\nb\r\nc\r\nd\r\ne\r\nf");
    t.screen.resize(2, 10);
    assert_eq!((shown(&t), caret(&t)), (vec!["e".into(), "f".into()], (1, 1)));
    t.screen.resize(5, 10);
    assert_eq!((shown(&t), caret(&t)), (["b", "c", "d", "e", "f"].map(String::from).to_vec(), (4, 1)));
    let mut t = model(3, 10, "a\r\nb\r\nc\r\nd\x1b[2J\x1b[H$");
    t.screen.resize(5, 10);
    assert_eq!(shown(&t), ["$", "", "", "", ""], "after a clear the page stays clear");
    let mut t = model(5, 10, "$");
    t.screen.resize(2, 10);
    assert_eq!(all(&t), ["$", ""], "empty rows below are not kept");
}

#[test]
fn only_so_many_rows_are_kept() {
    let mut t = Model::new(3, 10, 100);
    (0..1000).for_each(|i| t.write(format!("{i}\r\n").as_bytes()));
    let numbers = t.screen.numbers();
    let kept = numbers.end - numbers.start;
    assert!((103..=128).contains(&kept), "{kept}");
    assert_eq!((numbers.end, &*t.screen.line(700).text, &*t.screen.line(950).text), (1001, "", "950"));
    let mut none = Model::new(2, 10, 0);
    none.write(b"a\r\nb\r\nc");
    assert_eq!(all(&none), ["b", "c"]);
}

#[test]
fn whatever_comes_the_rows_stay_whole() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let pieces = [
        "a",
        "bcd ",
        "\u{4f60}",
        "\u{1f600}\u{301}",
        "\u{301}",
        "\r",
        "\n",
        "\x08",
        "\t",
        "\x1b[",
        "\x1bM",
        "\x1bD",
        "\x1b7",
        "\x1b8",
        "\x1bc",
        "\x1b(0",
        "\x1b(B",
        "\x1b[?1049h",
        "\x1b[?1049l",
        "\x1b[?6h",
        "\x1b[?6l",
        "\x1b[?7l",
        "\x1b[?7h",
        "\x1b[4h",
        "\x1b[4l",
        "\x1bH",
        "\x1b[41m",
        "\x1b[m",
        "\x1b[3J",
        "\x1b#8",
    ];
    for round in 0..300 {
        let mut t = Model::new(1 + below(6), 1 + below(9), below(30));
        for step in 0..200 {
            match below(10) {
                0..5 => t.write(pieces[below(pieces.len())].as_bytes()),
                5..9 => {
                    let last = b"@ABCDEFGHIJKLMPSTXZbdfghlmrsu`ae"[below(32)] as char;
                    t.write(format!("\x1b[{};{}{last}", below(12), below(12)).as_bytes());
                }
                _ => t.screen.resize(1 + below(6), 1 + below(9)),
            }
            let s = &t.screen;
            for page in [Some(&s.main), s.over.as_ref()].into_iter().flatten() {
                assert_eq!(page.rows.len(), s.rows, "round {round}, step {step}");
                assert!(page.at.row < s.rows && page.at.column < s.columns);
                for row in &page.rows {
                    assert_eq!(row.cells.len(), s.columns);
                    for (i, cell) in row.cells.iter().enumerate() {
                        let wide = |c: &Cell| {
                            let first = if c.letter < Cell::MARKED { char::from_u32(c.letter) } else { None };
                            first.is_some_and(|c| columns(c) == 2)
                        };
                        let tail = row.cells.get(i + 1).is_some_and(|c| c.letter == Cell::TAIL);
                        assert!(!wide(cell) || tail, "round {round}, step {step}: a half letter at {i}");
                        assert!(cell.letter != Cell::TAIL || i > 0 && row.cells[i - 1].letter >= 0x1100);
                    }
                }
            }
            let _ = all(&t);
        }
    }
}

#[test]
fn a_shell_can_tell_of_its_prompt() {
    let mut t = Model::new(3, 20, 10);
    let own = |mark: &str| format!("\x1b]133;{mark};organza\x07");
    assert_eq!(t.screen.prompt, None);
    for (mark, prompt) in [("D", None), ("A", Some(true)), ("C", Some(false)), ("D", Some(false)), ("B", Some(true))] {
        t.write(own(mark).as_bytes());
        assert_eq!(t.screen.prompt, prompt, "{mark}");
    }
    t.write(b"\x1bc");
    assert_eq!(t.screen.prompt, Some(true), "a cleared screen changes nothing of that");
    t.write(b"\x1b]133;C\x07");
    let hears = if cfg!(windows) { Some(true) } else { Some(false) };
    assert_eq!(t.screen.prompt, hears, "on Windows it may come from another computer");
}

#[test]
fn what_is_before_the_caret_can_fill_the_row_above() {
    for (text, before) in [
        ("$ ls\x1b[2D", "$ "),
        ("abc\r\n", ""),
        ("", ""),
        ("12345\r\n", "12345"),
        ("\u{4e00}$ ls", "s"),
        ("abc$ \r\n", "abc$"),
        ("\u{4e00}$ ", "\u{4e00}$"),
    ] {
        let mut t = Model::new(3, 5, 10);
        t.write(text.as_bytes());
        assert_eq!(t.screen.before_caret(), before, "{text:?}");
    }
}
