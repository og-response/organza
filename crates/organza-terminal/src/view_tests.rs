use std::time::Instant;

use organza::text::FakeText;
use organza::{Event, View, point, size};

use super::*;

/// What a handler heard, one after the other.
type Heard<T> = Rc<RefCell<Vec<T>>>;

/// The page of `terminal`: 40 columns of 7 px, as 6.5 is no whole pixel, and 10 rows of 16.
fn page(terminal: &Terminal) -> Ui {
    let el = terminal.el().w(40. * 7. + 2. * PAD + 2. + 12.).h(162. + 2. * EDGE);
    let root = div().size_full().flex_col().child(el);
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., root);
    ui.prepare();
    ui.prepare();
    ui
}

/// A terminal with the keyboard, and what is typed into it.
fn typing() -> (Ui, Terminal, Heard<String>) {
    let heard: Heard<String> = Rc::default();
    let h = heard.clone();
    let push = move |_: &mut Ui, bytes: Vec<u8>| h.borrow_mut().push(String::from_utf8(bytes).unwrap());
    let terminal = Terminal::new(&Theme::light()).on_input(push);
    let mut ui = page(&terminal);
    terminal.focus(&mut ui);
    ui.prepare();
    (ui, terminal, heard)
}

fn feed(ui: &mut Ui, terminal: &Terminal, text: &str) {
    terminal.feed(ui, text);
    ui.prepare();
}

/// The texts of the rows in view, from the first one.
fn shown(terminal: &Terminal, ui: &Ui) -> Vec<String> {
    let rows = terminal.0.rows.borrow();
    let grid = &rows.as_ref().unwrap().grid;
    let view = ui.bounds(terminal.0.view.get().unwrap()).unwrap();
    let mut rows: Vec<_> = grid
        .range()
        .map(|index| {
            let row = grid.cell(index).unwrap();
            let words = row.state.words.get().unwrap();
            (ui.bounds(row.node).unwrap(), ui.text(words).unwrap_or_default().trim_end().to_string())
        })
        .filter(|(b, _)| b.y >= view.y - 1. && b.bottom() <= view.bottom() + 1.)
        .collect();
    rows.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    rows.into_iter().map(|(_, text)| text).collect()
}

/// The point of the window in the middle of the cell at `row` and `column` of what is in view.
fn at(terminal: &Terminal, ui: &Ui, row: usize, column: usize) -> Point {
    let view = ui.bounds(terminal.0.view.get().unwrap()).unwrap();
    point(view.x + PAD + (column as f32 + 0.5) * 7., view.y + (row as f32 + 0.5) * 16.)
}

/// A press at the left half of a letter, which is where the letter starts.
fn before(p: Point) -> Point {
    point(p.x - 2., p.y)
}

fn press_key(ui: &mut Ui, name: &str, change: impl FnOnce(&mut Key)) -> bool {
    let mut key = Key { name: name.into(), ..Key::default() };
    change(&mut key);
    let used = ui.key_first(&key) || ui.key(&key);
    ui.prepare();
    used
}

/// Holds the key that programs know as Control.
fn control(key: &mut Key) {
    if cfg!(target_vendor = "apple") { key.control = true } else { key.command = true }
}

fn drag(ui: &mut Ui, from: Point, to: Point) {
    ui.dispatch(Event::MouseDown { pos: from });
    ui.dispatch(Event::MouseMove { pos: to });
    ui.prepare();
    ui.dispatch(Event::MouseUp { pos: to });
    ui.prepare();
}

#[test]
fn it_has_as_many_columns_and_rows_as_there_is_room_and_nodes_for_no_more() {
    let heard: Heard<(usize, usize)> = Rc::default();
    let h = heard.clone();
    let terminal = Terminal::new(&Theme::dark()).on_resize(move |_, size| h.borrow_mut().push(size));
    assert_eq!(terminal.size(), (80, 24));
    let mut ui = page(&terminal);
    assert_eq!((terminal.size(), heard.borrow().as_slice()), ((40, 10), [(40, 10)].as_slice()));
    let nodes = ui.node_count();
    feed(&mut ui, &terminal, &(0..500).map(|i| format!("{i}\r\n")).collect::<String>());
    assert!(ui.node_count() < nodes + 12, "{} after {nodes}", ui.node_count());
    assert_eq!(shown(&terminal, &ui).first().map(String::as_str), Some("491"), "it follows what is written");
    assert_eq!(terminal.text().lines().count(), 500);
}

#[test]
fn what_is_typed_goes_to_the_app_as_a_program_would_get_it() {
    let (mut ui, terminal, heard) = typing();
    ui.edit(EditCommand::Insert("l\u{e9}".into()));
    assert!(press_key(&mut ui, "enter", |_| ()) && press_key(&mut ui, "up", |_| ()));
    assert!(
        press_key(&mut ui, "c", control) && press_key(&mut ui, "tab", |_| ()) && press_key(&mut ui, "escape", |_| ())
    );
    assert_eq!(heard.take(), ["l\u{e9}", "\r", "\x1b[A", "\x03", "\t", "\x1b"]);
    assert_eq!(terminal.text(), "", "the terminal shows only what it is told to");
    feed(&mut ui, &terminal, "\x1b[?1h\x1b[?2004h");
    press_key(&mut ui, "up", |_| ());
    terminal.paste(&mut ui, "a\nb");
    ui.copy_text("c");
    ui.edit(EditCommand::Paste);
    assert_eq!(heard.take(), ["\x1bOA", "\x1b[200~a\rb\x1b[201~", "\x1b[200~c\x1b[201~"]);
    feed(&mut ui, &terminal, "\x1b[6n");
    assert_eq!(heard.take(), ["\x1b[1;1R"], "and so do the answers of the terminal");
}

#[test]
fn control_tab_leaves_it_and_tab_does_not() {
    let terminal = Terminal::new(&Theme::light());
    let after = Slot::default();
    let button = Theme::light().button("After").slot(&after);
    let root = div().size_full().flex_col().child(terminal.el().h(100.)).child(button);
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., root);
    ui.prepare();
    terminal.focus(&mut ui);
    press_key(&mut ui, "tab", |_| ());
    assert_eq!(ui.focused(), terminal.0.input.get());
    assert!(press_key(&mut ui, "tab", control));
    assert_eq!(ui.focused(), after.get());
}

#[test]
fn insert_goes_to_the_program_whatever_is_held() {
    let (mut ui, _, heard) = typing();
    ui.copy_text("copied");
    press_key(&mut ui, "insert", |_| ());
    press_key(&mut ui, "insert", |key| key.shift = true);
    press_key(&mut ui, "insert", control);
    assert_eq!(heard.take(), ["\x1b[2~", "\x1b[2;2~", "\x1b[2;5~"]);
}

#[test]
fn the_app_can_keep_a_key_for_itself() {
    let heard: Heard<String> = Rc::default();
    let (h, keys) = (heard.clone(), Heard::<String>::default());
    let k = keys.clone();
    let terminal = Terminal::new(&Theme::light())
        .on_input(move |_, bytes| h.borrow_mut().push(String::from_utf8(bytes).unwrap()))
        .on_key(move |_, terminal, key| {
            k.borrow_mut().push(key.name.clone());
            key.name == "f9" && !terminal.runs_program()
        });
    let mut ui = page(&terminal);
    terminal.focus(&mut ui);
    assert!(press_key(&mut ui, "f9", |_| ()) && press_key(&mut ui, "f8", |_| ()));
    assert_eq!((keys.take(), heard.take()), (vec!["f9".into(), "f8".into()], vec!["\x1b[19~".into()]));
}

#[test]
fn it_goes_on_when_it_is_taken_from_the_page_and_put_there_again() {
    let (mut ui, terminal, heard) = typing();
    feed(&mut ui, &terminal, "before\r\n");
    ui.clear_children(ui.root());
    feed(&mut ui, &terminal, "while it is away\r\n");
    ui.append(ui.root(), terminal.el().w(300.).h(100.));
    ui.prepare();
    ui.prepare();
    assert_eq!(shown(&terminal, &ui)[..2], ["before", "while it is away"]);
    terminal.focus(&mut ui);
    ui.edit(EditCommand::Insert("a".into()));
    assert_eq!(heard.take(), ["a"]);
    feed(&mut ui, &terminal, "after");
    assert_eq!(shown(&terminal, &ui)[2], "after");
}

#[test]
fn a_row_that_is_read_stays_where_it_is_while_more_comes() {
    let options = TerminalOptions { scrollback: 100, ..TerminalOptions::default() };
    let (mut ui, terminal, _) = typing();
    let terminal = terminal.options(options);
    let lines = |range: Range<usize>| range.map(|i| format!("{i}\r\n")).collect::<String>();
    feed(&mut ui, &terminal, &lines(0..100));
    let pos = at(&terminal, &ui, 2, 2);
    ui.dispatch(Event::Scroll { pos, delta: point(0., -160.) });
    ui.prepare();
    let read = shown(&terminal, &ui);
    assert_eq!(read[0], "81");
    // Some of the first rows are dropped meanwhile.
    for from in [100, 110, 120, 130] {
        feed(&mut ui, &terminal, &lines(from..from + 10));
        assert_eq!(shown(&terminal, &ui), read, "after {from}");
    }
    assert!(terminal.0.first.get() > 0, "rows were dropped");
    ui.edit(EditCommand::Insert("x".into()));
    ui.prepare();
    assert_eq!(shown(&terminal, &ui)[0], "131", "typing goes to the caret");
    press_key(&mut ui, "pageup", |key| key.shift = true);
    assert_eq!(shown(&terminal, &ui)[0], "121");
    press_key(&mut ui, "pagedown", |key| key.shift = true);
    feed(&mut ui, &terminal, "a\r\n");
    assert_eq!(shown(&terminal, &ui)[0], "132", "at the end it follows again");
    terminal.clear(&mut ui);
    ui.prepare();
    assert_eq!(terminal.text().lines().next(), Some("132"));
}

#[test]
fn letters_words_and_lines_are_selected_and_copied() {
    let (mut ui, terminal, heard) = typing();
    let long = "x".repeat(30);
    feed(&mut ui, &terminal, &format!("one two/three  \r\nfour\r\nfive {long} {long} six\r\n"));
    let cell = |ui: &Ui, row, column| before(at(&terminal, ui, row, column));
    let (from, to) = (cell(&ui, 0, 4), cell(&ui, 1, 2));
    drag(&mut ui, from, to);
    assert_eq!(terminal.selected_text(), "two/three\nfo", "the spaces at the end of a line are not taken");
    ui.edit(EditCommand::Copy);
    assert_eq!(ui.copied_text().as_deref(), Some("two/three\nfo"));
    drag(&mut ui, to, from);
    assert_eq!(terminal.selected_text(), "two/three\nfo", "the same backwards");
    let word = at(&terminal, &ui, 0, 6);
    for (presses, expected) in [(1, ""), (2, "two/three"), (3, "one two/three")] {
        ui.dispatch(Event::MouseDown { pos: word });
        ui.dispatch(Event::MouseUp { pos: word });
        assert_eq!(terminal.selected_text(), expected, "{presses} presses");
    }
    ui.prepare();
    let wrapped = at(&terminal, &ui, 3, 1);
    (0..3).for_each(|_| {
        ui.dispatch(Event::MouseDown { pos: wrapped });
        ui.dispatch(Event::MouseUp { pos: wrapped });
    });
    assert_eq!(terminal.selected_text(), format!("five {long} {long} six"), "a line with all its rows");
    ui.edit(EditCommand::SelectAll);
    assert_eq!(terminal.selected_text().lines().count(), 3);
    assert!(heard.borrow().is_empty());
    ui.edit(EditCommand::Insert("a".into()));
    assert_eq!((terminal.selected_text().as_str(), heard.take()), ("", vec!["a".to_string()]));
}

#[test]
fn wide_letters_stand_at_their_columns_and_are_copied_whole() {
    let (mut ui, terminal, _) = typing();
    feed(&mut ui, &terminal, "a\u{4f60}\u{597d}b");
    let rows = terminal.0.rows.borrow();
    let row = &rows.as_ref().unwrap().grid.cell(0).unwrap();
    assert_eq!(ui.text(row.state.words.get().unwrap()), Some("a    b "), "places are left for them");
    let left = |id: NodeId| ui.bounds(id).unwrap().x - ui.bounds(row.node).unwrap().x;
    let nodes: Vec<_> = row.state.apart.iter().map(|&id| (ui.text(id).unwrap(), left(id))).collect();
    // A letter of the test's font is 6.5 px wide, and stands in the middle of its 14.
    assert_eq!(nodes, [("\u{4f60}", PAD + 7. + 3.75), ("\u{597d}", PAD + 21. + 3.75)]);
    drop(rows);
    let (from, to) = (before(at(&terminal, &ui, 0, 1)), at(&terminal, &ui, 0, 3));
    drag(&mut ui, from, to);
    assert_eq!(terminal.selected_text(), "\u{4f60}\u{597d}");
}

#[test]
fn a_program_hears_of_the_mouse_and_shift_keeps_it_for_the_selection() {
    let (mut ui, terminal, heard) = typing();
    feed(&mut ui, &terminal, "hello\x1b[?1002h\x1b[?1006h");
    let (from, to) = (at(&terminal, &ui, 0, 1), at(&terminal, &ui, 2, 3));
    drag(&mut ui, from, to);
    ui.dispatch(Event::Scroll { pos: to, delta: point(0., 32.) });
    assert_eq!(heard.take(), ["\x1b[<0;2;1M", "\x1b[<32;4;3M", "\x1b[<0;4;3m", "\x1b[<65;4;3M", "\x1b[<65;4;3M"]);
    ui.set_modifiers(KeyModifiers { shift: true, ..KeyModifiers::default() });
    let from = before(at(&terminal, &ui, 0, 3));
    drag(&mut ui, from, to);
    assert_eq!((terminal.selected_text().as_str(), heard.take().len()), ("lo\n\n", 0));
    ui.set_modifiers(KeyModifiers::default());
    feed(&mut ui, &terminal, "\x1b[?1002l\x1b[?1049h");
    ui.dispatch(Event::Scroll { pos: to, delta: point(0., -20.) });
    ui.dispatch(Event::Scroll { pos: to, delta: point(0., -12.) });
    assert_eq!(heard.take(), ["\x1b[A", "\x1b[A"], "an editor without the mouse gets arrows");
}

#[test]
fn the_caret_is_a_block_with_the_keyboard_and_a_frame_without() {
    let (mut ui, terminal, _) = typing();
    let node = |ui: &Ui| {
        let caret = terminal.0.caret.get().unwrap();
        let paint = ui.paint(caret).unwrap();
        (paint.bg.a > 0., paint.border_color.a > 0., ui.bounds(caret).unwrap().w)
    };
    let row = |terminal: &Terminal| {
        let rows = terminal.0.rows.borrow();
        rows.as_ref().unwrap().grid.cell(0).unwrap().state.shown.as_ref().unwrap().caret
    };
    feed(&mut ui, &terminal, "ab");
    assert_eq!((row(&terminal), node(&ui)), (Some(2), (false, false, 7.)));
    feed(&mut ui, &terminal, "\x1b[6 q");
    assert_eq!((row(&terminal), node(&ui)), (None, (true, false, 2.)), "a bar, as the program asks");
    ui.blur();
    ui.prepare();
    assert_eq!((row(&terminal), node(&ui)), (None, (false, true, 7.)));
    feed(&mut ui, &terminal, "\x1b[?25l");
    assert_eq!(node(&ui), (false, false, 7.), "hidden");
}

#[test]
fn composed_letters_show_at_the_caret_and_are_typed_when_they_are_done() {
    let (mut ui, terminal, heard) = typing();
    feed(&mut ui, &terminal, "ab|cd|\x1b[1;3H");
    let words = |ui: &Ui| {
        let rows = terminal.0.rows.borrow();
        ui.text(rows.as_ref().unwrap().grid.cell(0).unwrap().state.words.get().unwrap()).unwrap().to_string()
    };
    let mark = |text: &str| EditCommand::Mark { text: text.into(), selected: text.len()..text.len() };
    ui.edit(mark("n"));
    ui.prepare();
    ui.edit(mark("ni"));
    ui.prepare();
    assert_eq!((words(&ui).as_str(), heard.borrow().len()), ("abnid|", 0));
    ui.edit(EditCommand::Insert("\u{4f60}".into()));
    ui.prepare();
    assert_eq!((words(&ui).as_str(), heard.take()), ("ab|cd|", vec!["\u{4f60}".to_string()]));
    let input = terminal.0.input.get().unwrap();
    assert_eq!(ui.input_text(input), Some(""));
    ui.edit(mark("x"));
    ui.blur();
    ui.prepare();
    assert_eq!((words(&ui).as_str(), heard.take()), ("ab|cd|", vec!["x".to_string()]));
}

#[test]
fn a_picture_that_is_held_back_shows_at_once_or_after_a_while() {
    let (mut ui, terminal, _) = typing();
    let now = Instant::now();
    ui.advance_to(now);
    feed(&mut ui, &terminal, "a");
    feed(&mut ui, &terminal, "\x1b[?2026h\rb");
    assert_eq!(shown(&terminal, &ui)[0], "a", "nothing of it");
    feed(&mut ui, &terminal, "c\x1b[?2026l");
    assert_eq!(shown(&terminal, &ui)[0], "bc");
    feed(&mut ui, &terminal, "\x1b[?2026hd");
    ui.advance_to(now + HOLD / 2);
    ui.prepare();
    assert_eq!(shown(&terminal, &ui)[0], "bc");
    ui.advance_to(now + HOLD * 2);
    ui.prepare();
    assert_eq!(shown(&terminal, &ui)[0], "bcd", "a program that forgets it");
}

#[test]
fn on_another_screen_the_letters_get_the_width_of_its_pixels() {
    let (mut ui, terminal, _) = typing();
    let letter = || terminal.0.rows.borrow().as_ref().unwrap().letter;
    assert_eq!((letter(), terminal.size()), (7., (40, 10)));
    ui.set_viewport(size(400., 300.), 2.);
    ui.prepare();
    feed(&mut ui, &terminal, "a");
    ui.advance_to(Instant::now());
    ui.prepare();
    assert_eq!((letter(), terminal.size()), (6.5, (43, 10)));
    assert_eq!(shown(&terminal, &ui)[0], "a");
    assert!(ui.focused().is_some() && ui.focused() == terminal.0.input.get(), "it keeps the keyboard");
}

#[test]
fn the_app_hears_of_the_title_and_the_bell() {
    let heard: Heard<String> = Rc::default();
    let (title, bell) = (heard.clone(), heard.clone());
    let terminal = Terminal::new(&Theme::light())
        .on_title(move |_, text| title.borrow_mut().push(text))
        .on_bell(move |_, ()| bell.borrow_mut().push("bell".into()));
    let mut ui = page(&terminal);
    feed(&mut ui, &terminal, "\x1b]0;~/src\x07\x07\x1b]0;~/src\x07");
    assert_eq!((heard.take(), terminal.title().as_str()), (vec!["~/src".to_string(), "bell".into()], "~/src"));
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod programs {
    use super::*;

    /// A command for the shell that every system has.
    fn shell(script: &str) -> Command {
        let (program, flag) = if cfg!(windows) { ("cmd.exe", "/c") } else { ("/bin/sh", "-c") };
        let mut command = Command::new(program);
        command.args([flag, script]);
        command
    }

    /// Runs what the threads have for the page, as a window does, until `done` says so.
    fn until(ui: &mut Ui, what: &str, mut done: impl FnMut(&Ui) -> bool) {
        let start = Instant::now();
        while !done(ui) {
            assert!(start.elapsed() < Duration::from_secs(20), "{what}");
            queue::take(ui.window_id()).into_iter().for_each(|job| job(ui));
            ui.advance_to(Instant::now());
            ui.prepare();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_program_runs_in_it_and_its_end_is_told() {
        let heard: Heard<Option<i32>> = Rc::default();
        let h = heard.clone();
        let terminal = Terminal::run(&Theme::light(), shell("echo hello&& exit 3"))
            .on_exit(move |_, end| h.borrow_mut().push(end.unwrap().code()));
        assert!(terminal.is_running());
        let mut ui = page(&terminal);
        until(&mut ui, "no end", |_| !heard.borrow().is_empty());
        assert_eq!((heard.take(), terminal.text().as_str(), terminal.is_running()), (vec![Some(3)], "hello", false));
        assert_eq!(shown(&terminal, &ui)[0], "hello");
    }

    #[test]
    fn one_that_does_not_start_or_ends_says_so_on_the_terminal() {
        let terminal = Terminal::run(&Theme::light(), Command::new("organza-has-no-such-program"));
        let mut ui = page(&terminal);
        until(&mut ui, "no message", |_| terminal.text().contains("The program did not run"));
        let terminal = Terminal::run(&Theme::light(), shell("exit 0"));
        let mut ui = page(&terminal);
        until(&mut ui, "no message", |_| terminal.text().contains("The program has ended"));
    }

    #[test]
    fn a_page_drawn_again_goes_on_with_the_same_program() {
        let script = if cfg!(windows) { "echo ready& set /p a=" } else { "echo ready; read a" };
        let made: Heard<Terminal> = Rc::default();
        let m = made.clone();
        let view = View::new(false, move |dark: &bool, _: &View<bool>| {
            let theme = if *dark { Theme::dark() } else { Theme::light() };
            let terminal = Terminal::run(&theme, shell(script));
            m.borrow_mut().push(terminal.clone());
            div().size_full().child(terminal.el().h(100.))
        });
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., view.el());
        ui.prepare();
        let first = made.borrow()[0].clone();
        until(&mut ui, "no output", |_| first.text().contains("ready"));
        view.update(&mut ui, |dark| *dark = true);
        ui.prepare();
        assert_eq!(made.borrow().len(), 2);
        assert!(first.is_running() && first.text().contains("ready"));
        assert!(made.borrow()[1].0.process.borrow().is_none(), "the second one never started");
        let background = ui.paint(first.0.root.get().unwrap()).unwrap().bg;
        assert_eq!(background, Theme::dark().surface);
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_talks_with_the_user() {
        let mut command = Command::new("/bin/sh");
        command.env("PS1", "> ").env_remove("ENV");
        let terminal = Terminal::run(&Theme::light(), command);
        let mut ui = page(&terminal);
        until(&mut ui, "no prompt", |_| terminal.text().starts_with('>'));
        terminal.focus(&mut ui);
        ui.edit(EditCommand::Insert("echo $((6*7)) $TERM".into()));
        press_key(&mut ui, "enter", |_| ());
        until(&mut ui, "no answer", |_| terminal.text().contains("\n42 xterm-256color\n"));
        // Before its first words Control-C could come to the shell, which does not mind it.
        ui.edit(EditCommand::Insert("sh -c 'echo now; exec sleep 100'".into()));
        press_key(&mut ui, "enter", |_| ());
        until(&mut ui, "no program", |_| terminal.text().contains("\nnow"));
        press_key(&mut ui, "c", control);
        ui.edit(EditCommand::Insert("exit".into()));
        press_key(&mut ui, "enter", |_| ());
        until(&mut ui, "no end", |_| !terminal.is_running());
    }

    /// A shell without the settings of the user, and a folder for it to go to.
    #[cfg(unix)]
    fn letters_shell(program: &str) -> Command {
        let mut command = Command::new(program);
        let args: &[&str] = match program {
            "bash" => &["--norc", "--noprofile", "-i"],
            "zsh" => &["-f", "-i"],
            _ => &["--no-config", "-i"],
        };
        command.args(args).current_dir("/").env("PS1", "$ ").env_remove("PROMPT_COMMAND");
        command
    }

    #[cfg(unix)]
    fn type_line(ui: &mut Ui, line: &str) {
        ui.edit(EditCommand::Insert(line.into()));
        press_key(ui, "enter", |_| ());
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_goes_to_a_folder_only_while_it_waits_for_a_command() {
        let folder = std::env::temp_dir().join(format!("organza it's a\\b {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for program in ["bash", "zsh", "fish"] {
            if Command::new(program).arg("--version").output().is_err() {
                continue;
            }
            let terminal = Terminal::run(&Theme::light(), letters_shell(program));
            assert!(!terminal.waits_for_command(), "it has not started");
            let mut ui = page(&terminal);
            let ready = |ui: &mut Ui| until(ui, program, |_| terminal.waits_for_command());
            ready(&mut ui);
            terminal.focus(&mut ui);
            assert!(!terminal.runs_program());
            assert!(!terminal.go_to_folder(&mut ui, std::path::Path::new("/a\rb")));

            ui.edit(EditCommand::Insert("echo be".into()));
            assert!(!terminal.go_to_folder(&mut ui, &folder), "{program}: a command is begun");
            type_line(&mut ui, "gun");
            until(&mut ui, "no answer", |_| terminal.text().contains("\nbegun"));
            ready(&mut ui);

            type_line(&mut ui, "sh -c 'echo no$((1+1))w; read a'");
            until(&mut ui, "no program", |_| terminal.text().contains("no2w"));
            assert!(terminal.runs_program() && !terminal.waits_for_command(), "{program}");
            assert!(!terminal.go_to_folder(&mut ui, &folder));
            type_line(&mut ui, "to the program");
            ready(&mut ui);

            type_line(&mut ui, "echo 'two");
            let after = std::time::Instant::now();
            until(&mut ui, "no time", |_| after.elapsed() > Duration::from_millis(300));
            assert!(!terminal.waits_for_command(), "{program}: {:?}", terminal.text());
            type_line(&mut ui, "lines'");
            ready(&mut ui);

            assert!(terminal.go_to_folder(&mut ui, &folder));
            ready(&mut ui);
            type_line(&mut ui, "touch here && echo ma''de");
            until(&mut ui, "not made", |_| terminal.text().contains("made"));
            let file = folder.join("here");
            assert!(file.exists(), "{program}: {}", terminal.text());
            std::fs::remove_file(file).unwrap();
            type_line(&mut ui, "exit");
            until(&mut ui, "no end", |_| !terminal.is_running());
            assert!(!terminal.waits_for_command() && !terminal.runs_program());
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn powershell_goes_to_a_folder_only_while_it_waits_for_a_command() {
        let folder = std::env::temp_dir().join(format!("organza it's a {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let terminal = Terminal::run(&Theme::light(), crate::shell());
        let mut ui = page(&terminal);
        let ready = |ui: &mut Ui| until(ui, "it does not wait", |_| terminal.waits_for_command());
        ready(&mut ui);
        terminal.focus(&mut ui);
        let type_line = |ui: &mut Ui, line: &str| {
            ui.edit(EditCommand::Insert(line.into()));
            press_key(ui, "enter", |_| ());
        };
        ui.edit(EditCommand::Insert("echo be".into()));
        assert!(!terminal.go_to_folder(&mut ui, &folder), "a command is begun");
        type_line(&mut ui, "gun");
        ready(&mut ui);
        type_line(&mut ui, "cmd /c 'echo now& set /p a='");
        until(&mut ui, "no program", |_| terminal.text().contains("\nnow"));
        assert!(terminal.runs_program() && !terminal.go_to_folder(&mut ui, &folder));
        type_line(&mut ui, "to the program");
        ready(&mut ui);
        assert!(!terminal.runs_program());
        assert!(terminal.go_to_folder(&mut ui, &folder));
        ready(&mut ui);
        type_line(&mut ui, "New-Item here.txt; echo ('ma' + 'de')");
        until(&mut ui, "not made", |_| terminal.text().contains("\nmade"));
        assert!(folder.join("here.txt").exists(), "{}", terminal.text());
        type_line(&mut ui, "exit");
        until(&mut ui, "no end", |_| !terminal.is_running());
        let _ = std::fs::remove_dir_all(folder);
    }
}
