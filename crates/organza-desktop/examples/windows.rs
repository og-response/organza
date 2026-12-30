//! Several windows: `cargo run -p organza-desktop --example windows`. The first one has a list, and a press on a line
//! opens its notes in a window of their own. What is typed there is seen in the list at once.

use std::cell::RefCell;
use std::rc::Rc;

use organza::{El, Slot, Ui, WindowId, div, text};
use organza_desktop::{WindowOptions, dark_appearance, run};
use organza_widgets::Theme;

/// A line of the list: its name, the notes on it, and the node that shows them in the first window.
struct Line {
    name: &'static str,
    notes: RefCell<String>,
    shown: Slot,
}

fn main() {
    let theme = if dark_appearance() { Theme::dark() } else { Theme::light() };
    run(options("Trips", 420., 260., &theme), move |ui| {
        let list = ui.window_id();
        let lines = ["Lisbon", "Oslo", "Kyoto"].map(|name| line(&theme, list, name));
        ui.append(ui.root(), page(&theme).children(lines));
        Box::new(())
    })
}

fn options(title: &str, width: f64, height: f64, theme: &Theme) -> WindowOptions {
    WindowOptions { title: title.into(), width, height, clear: theme.background, ..Default::default() }
}

fn page(theme: &Theme) -> El {
    div().size_full().bg(theme.background).p(24.).flex_col().gap(12.)
}

/// The line `name` of the list in the window `list`.
fn line(theme: &Theme, list: WindowId, name: &'static str) -> El {
    let line = Rc::new(Line { name, notes: RefCell::default(), shown: Slot::default() });
    let notes = text("No notes yet").text_size(theme.text_size).text_color(theme.text).slot(&line.shown);
    let of_notes = theme.clone();
    let open = theme.button(name).on_click(move |ui, _| open_notes(ui, of_notes.clone(), list, line.clone()));
    div().flex_row().items_center().gap(12.).child(open).child(notes)
}

/// Opens the notes on `line` in a window of their own.
fn open_notes(ui: &mut Ui, theme: Theme, list: WindowId, line: Rc<Line>) {
    ui.open_window(options(line.name, 320., 180., &theme), move |ui| {
        let notes = line.notes.borrow().clone();
        let area = theme.text_area(&notes).placeholder("What to see there").on_change(move |ui, area| {
            line.notes.replace(ui.input_text(area).unwrap_or_default().to_string());
            let line = line.clone();
            ui.in_window(list, move |ui| show_notes(ui, &line));
        });
        ui.append(ui.root(), page(&theme).child(area.w_full()));
        Box::new(())
    });
}

/// Shows the notes on `line` in the list.
fn show_notes(ui: &mut Ui, line: &Line) {
    if let Some(shown) = line.shown.get() {
        ui.set_text(shown, line.notes.borrow().as_str());
    }
}
