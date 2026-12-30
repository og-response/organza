use super::*;

fn habits(lang: &str) -> Habits {
    Habits { syntax: Syntax::of(lang), tab: 4, tabs: false }
}

/// Rust code in which `|` is the caret, or both ends of the selection.
fn code(text: &str) -> Buffer {
    in_language("rust", text)
}

fn in_language(lang: &str, text: &str) -> Buffer {
    let mut buffer = Buffer::new(&text.replace('|', ""), habits(lang));
    let place = |at: usize| end_of(CodePlace::default(), &text[..at].replace('|', ""));
    let mut ends = text.match_indices('|').map(|(i, _)| place(i));
    let anchor = ends.next().unwrap_or_default();
    buffer.selection = Selection { anchor, head: ends.next().unwrap_or(anchor) };
    buffer
}

/// The code with `|` at the caret and at the other end of the selection.
fn shown(buffer: &Buffer) -> String {
    let Range { start, end } = buffer.selection.range();
    let mut lines: Vec<String> = (0..buffer.len()).map(|i| buffer.line(i).to_string()).collect();
    lines[end.line].insert(end.column, '|');
    if start != end {
        lines[start.line].insert(start.column, '|');
    }
    lines.join("\n")
}

/// Where the next stop lies when every character is one.
fn beside(buffer: &Buffer, motion: Motion) -> usize {
    let CodePlace { line, column } = buffer.selection.head;
    let text = buffer.line(line);
    match motion {
        Motion::Left => text[..column].char_indices().next_back().map_or(0, |(i, _)| i),
        _ => column + text[column..].chars().next().map_or(0, char::len_utf8),
    }
}

fn go(buffer: &mut Buffer, motion: Motion) {
    let at = beside(buffer, motion);
    buffer.go_by(motion, false, || at);
}

fn typed(text: &str, keys: &str) -> String {
    let mut buffer = code(text);
    keys.chars().for_each(|c| buffer.type_text(&c.to_string()));
    shown(&buffer)
}

#[test]
fn a_bracket_gets_its_other_half_and_typing_that_steps_over_it() {
    assert_eq!(typed("f|", "("), "f(|)");
    assert_eq!(typed("f|", "()"), "f()|");
    assert_eq!(typed("|", "[(a)]"), "[(a)]|");
    assert_eq!(typed("|word", "("), "(|word", "before a word it stays alone");
    assert_eq!(typed("f(a|", ")"), "f(a)|");
    assert_eq!(typed("f((a|)", ")"), "f((a)|)", "one that is missing is typed");
}

#[test]
fn a_quote_gets_its_other_half_but_an_apostrophe_and_a_lifetime_do_not() {
    assert_eq!(typed("let a = |;", "\"b\""), "let a = \"b\"|;");
    assert_eq!(typed("// don|", "'t"), "// don't|");
    assert_eq!(typed("&|", "'a"), "&'a|", "in Rust it starts a lifetime");
    assert_eq!(typed("\"\"|", "\""), "\"\"\"|");
    let mut js = in_language("js", "a = |");
    js.type_text("'");
    assert_eq!(shown(&js), "a = '|'");
}

#[test]
fn no_half_is_added_in_a_comment_or_a_string() {
    assert_eq!(typed("// a |", "("), "// a (|");
    assert_eq!(typed("\"a | b\"", "("), "\"a (| b\"");
}

#[test]
fn a_bracket_or_a_quote_goes_around_the_selection() {
    assert_eq!(typed("let |a b|;", "("), "let (|a b|);");
    assert_eq!(typed("|a\nb|", "{"), "{|a\nb|}");
}

#[test]
fn enter_keeps_the_indent_and_goes_deeper_after_a_bracket() {
    let enter = |text: &str| {
        let mut buffer = code(text);
        buffer.new_line();
        shown(&buffer)
    };
    assert_eq!(enter("    a;|"), "    a;\n    |");
    assert_eq!(enter("fn f() {|}"), "fn f() {\n    |\n}");
    assert_eq!(enter("  if a {|\n  }"), "  if a {\n      |\n  }");
    assert_eq!(enter("  |  a"), "  \n  |  a", "only what is before the caret counts");
    let mut python = in_language("python", "def f():|");
    python.new_line();
    assert_eq!(shown(&python), "def f():\n    |");
}

#[test]
fn a_closing_bracket_alone_in_its_line_goes_under_its_pair() {
    assert_eq!(typed("fn f() {\n    a;\n    |", "}"), "fn f() {\n    a;\n}|");
    let mut buffer = code("  f {\n        |");
    buffer.type_text("}");
    buffer.undo();
    assert_eq!(shown(&buffer), "  f {\n        |", "it is one step");
}

#[test]
fn backspace_takes_both_halves_of_an_empty_pair() {
    for (text, left) in [("f(|)", "f|"), ("\"|\"", "|"), ("f(|a)", "f|a)")] {
        let mut buffer = code(text);
        let to = CodePlace { line: 0, column: beside(&buffer, Motion::Left) };
        buffer.delete_to(to);
        assert_eq!(shown(&buffer), left);
    }
}

#[test]
fn backspace_in_the_indent_goes_a_whole_step_back() {
    assert_eq!(code("      |a").step_back(), Some(CodePlace::new(0, 4)));
    assert_eq!(code("    |a").step_back(), Some(CodePlace::new(0, 0)));
    assert_eq!(code("|a").step_back(), None);
    assert_eq!(code("  a |").step_back(), None);
}

#[test]
fn tab_types_a_step_and_moves_selected_lines() {
    let mut buffer = code("ab|");
    buffer.indent();
    assert_eq!(shown(&buffer), "ab  |", "up to the next stop");
    let mut buffer = code("a|a\n\n  b|b\nc");
    buffer.indent();
    assert_eq!(shown(&buffer), "    a|a\n\n      b|b\nc", "an empty line stays empty");
    buffer.outdent();
    buffer.outdent();
    assert_eq!(shown(&buffer), "a|a\n\nb|b\nc");
    let mut buffer = code("|a\n|b");
    buffer.indent();
    assert_eq!(buffer.text(), "    a\nb", "a line that the selection only reaches does not move");
}

#[test]
fn comments_come_and_go_for_the_selected_lines() {
    let mut buffer = code("  |a\n\n    b|\nc");
    buffer.comment();
    assert_eq!(buffer.text(), "  // a\n\n  //   b\nc");
    buffer.comment();
    assert_eq!(shown(&buffer), "  |a\n\n    b|\nc");
    let mut plain = in_language("none", "a|");
    plain.comment();
    assert_eq!(shown(&plain), "a|");
}

#[test]
fn lines_move_and_go_with_their_selection() {
    let mut buffer = code("a\nb|b\nc");
    buffer.move_lines(false);
    assert_eq!(shown(&buffer), "b|b\na\nc");
    buffer.move_lines(false);
    assert_eq!(shown(&buffer), "b|b\na\nc", "it is the first one already");
    buffer.move_lines(true);
    buffer.move_lines(true);
    assert_eq!(shown(&buffer), "a\nc\nb|b");
    buffer.delete_lines();
    assert_eq!(shown(&buffer), "a\nc|");
    let mut buffer = code("a|\nb");
    buffer.delete_lines();
    assert_eq!(shown(&buffer), "b|");
}

#[test]
fn the_caret_goes_by_words_and_signs() {
    let mut buffer = code("|let foo_1 = bar.baz();");
    let mut stops = Vec::new();
    for _ in 0..8 {
        go(&mut buffer, Motion::WordRight);
        stops.push(buffer.selection.head.column);
    }
    assert_eq!(stops, [3, 9, 11, 15, 16, 19, 22, 22]);
    go(&mut buffer, Motion::WordLeft);
    go(&mut buffer, Motion::WordLeft);
    assert_eq!(buffer.selection.head.column, 16);
}

#[test]
fn up_and_down_keep_the_column_over_shorter_lines_and_wide_letters() {
    let mut buffer = code("abcdef|\nab\n\u{4f60}\u{597d}\u{4f60}x\n\tz");
    let mut stops = Vec::new();
    for _ in 0..3 {
        go(&mut buffer, Motion::Down);
        stops.push(buffer.selection.head.column);
    }
    assert_eq!(stops, [2, 9, 2], "three wide letters are six columns, and a tab and a letter are five");
    go(&mut buffer, Motion::Down);
    assert_eq!(shown(&buffer), "abcdef\nab\n\u{4f60}\u{597d}\u{4f60}x\n\tz|");
}

#[test]
fn home_goes_to_the_code_first_and_then_to_the_start_of_the_line() {
    let mut buffer = code("    ab|");
    go(&mut buffer, Motion::LineStart);
    assert_eq!(shown(&buffer), "    |ab");
    go(&mut buffer, Motion::LineStart);
    assert_eq!(shown(&buffer), "|    ab");
    go(&mut buffer, Motion::LineStart);
    assert_eq!(shown(&buffer), "    |ab");
}

#[test]
fn the_caret_goes_over_the_end_of_a_line() {
    let mut buffer = code("a|\nb");
    go(&mut buffer, Motion::Right);
    assert_eq!(shown(&buffer), "a\n|b");
    go(&mut buffer, Motion::Left);
    assert_eq!(shown(&buffer), "a|\nb");
}

#[test]
fn a_double_press_takes_the_word_it_touches() {
    let buffer = code("foo.bar()");
    let word = |column| {
        let range = buffer.word_at(CodePlace { line: 0, column });
        range.start.column..range.end.column
    };
    assert_eq!([word(0), word(1), word(3), word(5), word(9)], [0..3, 0..3, 0..3, 4..7, 7..9]);
}

#[test]
fn typed_letters_are_one_step_and_a_move_ends_it() {
    let mut buffer = code("|");
    "ab cd".chars().for_each(|c| buffer.type_text(&c.to_string()));
    buffer.undo();
    assert_eq!(shown(&buffer), "ab|");
    buffer.undo();
    assert_eq!(shown(&buffer), "|");
    assert!(!buffer.undo());
    buffer.redo();
    buffer.redo();
    assert_eq!(shown(&buffer), "ab cd|");
    go(&mut buffer, Motion::Left);
    buffer.type_text("x");
    assert!(!buffer.can_redo());
    buffer.undo();
    assert_eq!(shown(&buffer), "ab c|d");
}

#[test]
fn composing_text_is_one_step_and_can_be_given_up() {
    let mut buffer = code("a |b| c");
    buffer.compose("n", 1..1);
    buffer.compose("ni", 2..2);
    assert_eq!(shown(&buffer), "a ni| c");
    assert_eq!(buffer.composing, Some(CodePlace::new(0, 2)..CodePlace::new(0, 4)));
    buffer.compose("", 0..0);
    assert_eq!(shown(&buffer), "a |b| c");
    buffer.compose("ni", 2..2);
    buffer.compose("", 0..0);
    buffer.insert("\u{4f60}", Kind::Other);
    assert_eq!(shown(&buffer), "a \u{4f60}| c");
    buffer.undo();
    assert_eq!(shown(&buffer), "a |b| c");
    assert!(!buffer.can_undo());
}

#[test]
fn the_other_half_of_a_bracket_is_found_past_strings_and_comments() {
    let mut buffer = code("fn f() |{\n    g(\"}\"); // }\n    { }\n}");
    assert_eq!(buffer.pair(), Some([CodePlace::new(0, 7), CodePlace::new(3, 0)]));
    buffer.go(CodePlace::new(3, 1), false);
    assert_eq!(buffer.pair(), Some([CodePlace::new(3, 0), CodePlace::new(0, 7)]));
    buffer.go(CodePlace::new(1, 7), false);
    assert_eq!(buffer.pair(), None, "one in a string has none");
    assert_eq!(code("(|a").pair(), None);
}

#[test]
fn lines_may_end_as_on_windows() {
    let mut buffer = Buffer::new("a\r\nb\n", habits("rust"));
    assert_eq!(buffer.text(), "a\nb\n");
    assert!(buffer.is("a\r\nb\n") && buffer.is("a\nb\n") && !buffer.is("a\nb") && !buffer.is("a\nb\n\n"));
    buffer.insert("x\r\ny", Kind::Other);
    assert_eq!(buffer.text(), "x\nya\nb\n");
}

/// A plain model of the text, for the test below.
fn offset(buffer: &Buffer, place: CodePlace) -> usize {
    (0..place.line).map(|i| buffer.line(i).len() + 1).sum::<usize>() + place.column
}

#[test]
fn any_edits_keep_the_text_the_colours_and_the_steps_right() {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let pieces = ["a", "/*", "*/", "\"", "\n", "// x\n", "{\n", "}", "\t", "\u{4f60}", "`", "let b = 1;\n\n", ""];
    for round in 0..60 {
        let lang = ["rust", "js", "python"][round % 3];
        let first = (0..random(30)).map(|_| pieces[random(pieces.len())]).collect::<String>();
        let mut buffer = Buffer::new(&first, habits(lang));
        let mut plain = first.clone();
        for _ in 0..80 {
            let mut place = |buffer: &Buffer| {
                let line = random(buffer.len());
                buffer.clamp(CodePlace { line, column: random(12) })
            };
            let (a, b) = (place(&buffer), place(&buffer));
            buffer.selection = Selection { anchor: a, head: if random(3) == 0 { b } else { a } };
            buffer.open(random(buffer.len()));
            let Range { start, end } = buffer.selection.range();
            let text = pieces[random(pieces.len())];
            plain.replace_range(offset(&buffer, start)..offset(&buffer, end), text);
            buffer.insert(text, Kind::Other);
            assert_eq!(buffer.text(), plain);
            let fresh = Buffer::new(&plain, habits(lang));
            assert_eq!(buffer.widths, fresh.widths);
            let (known, mut open, mut parts) = (buffer.known, Open::Nothing, Vec::new());
            for line in 0..known {
                assert_eq!(buffer.open[line], open, "line {line} of {plain:?}");
                open = buffer.habits.syntax.line(buffer.line(line), open, &mut parts);
            }
        }
        while buffer.undo() {}
        assert_eq!(buffer.text(), first);
        while buffer.redo() {}
        assert_eq!(buffer.text(), plain);
    }
}
