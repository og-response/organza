//! Expenses: type "Coffee 4.50" and press Enter.
//!
//! `cargo run` opens the window. Leave it open while you change the code.
//! `cargo run -- --shot OUT.png [--dark]` draws the page into a picture and opens no window.
//! `cargo test` tests the model and the page.

mod model;

use std::path::Path;

use model::{Expenses, Item};
use organza::{El, FONT_SEMIBOLD, Slot, View, div, text};
use organza_desktop::{Headless, WindowOptions, dark_appearance};
use organza_widgets::Theme;

/// All that the page shows. Handlers change it, and `draw` says how it looks.
struct State {
    data: Expenses,
    /// What is typed and not yet added.
    line: String,
    theme: Theme,
    /// The text field, which has the focus at the start.
    field: Slot,
}

impl State {
    fn new(theme: Theme, data: Expenses) -> State {
        let (line, field) = (String::new(), Slot::default());
        State {
            data,
            line,
            theme,
            field,
        }
    }

    fn add(&mut self) {
        if self.data.add(&self.line) {
            self.line.clear();
        }
    }
}

/// The page for a state. It runs again after each change, and only what differs is changed on the screen.
fn draw(state: &State, view: &View<State>) -> El {
    let t = &state.theme;
    let empty = text("Nothing spent yet.")
        .text_size(t.text_size)
        .text_color(t.muted);
    let items = state.data.items();
    let list = div()
        .flex_col()
        .children(items.is_empty().then_some(empty))
        .children(items.iter().map(|item| row(t, item, view)));
    div()
        .size_full()
        .bg(t.background)
        .p(24.)
        .flex_col()
        .gap(16.)
        .child(header(t, state.data.total()))
        .child(entry(state, view))
        // A scroll area needs a height: here what the column has left.
        .child(t.scroll_area(list).flex_1().min_h_0())
}

fn header(t: &Theme, total: u64) -> El {
    let large = |words: &str| text(words).text_size(22.).text_color(t.text);
    div()
        .flex_row()
        .items_baseline()
        .justify_between()
        .child(large("Expenses").font_weight(FONT_SEMIBOLD))
        .child(large(&money(total)).tabular_numbers())
}

fn entry(state: &State, view: &View<State>) -> El {
    let t = &state.theme;
    let field = t
        .text_field(&state.line)
        .placeholder("Coffee 4.50")
        .flex_1()
        .slot(&state.field)
        .on_change(view.on_text(|s: &mut State, line| s.line = line.into()))
        .on_submit(view.on_text(|s: &mut State, _| s.add()));
    let add = t.primary_button("Add").on_click(view.on(State::add));
    div().flex_row().gap(8.).child(field).child(add)
}

fn row(t: &Theme, item: &Item, view: &View<State>) -> El {
    let id = item.id;
    let words = |words: &str| text(words).text_size(t.text_size).text_color(t.text);
    let delete = t
        .button("Delete")
        .on_click(view.on(move |s: &mut State| s.data.remove(id)));
    div()
        // The same item keeps its node, and with it the focus, when others come or go.
        .key(id)
        .flex_row()
        .items_center()
        .gap(12.)
        .py(8.)
        .border_b(1.)
        .border_color(t.border)
        // `flex_1` with `min_w_0` lets a long name end in "…" instead of pushing the rest out.
        .child(words(&item.name).flex_1().min_w_0().truncate())
        .child(words(&money(item.cents)).tabular_numbers())
        .child(delete)
}

fn money(cents: u64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

fn options(theme: &Theme) -> WindowOptions {
    WindowOptions {
        title: "Expenses".into(),
        width: 440.,
        height: 560.,
        min_size: Some((320., 320.)),
        clear: theme.background,
        ..Default::default()
    }
}

/// Draws the page into a PNG with two pixels for each point, without a window.
fn shot(path: &Path, theme: Theme) -> std::io::Result<()> {
    let mut app = Headless::new(&options(&theme), 2., |ui| {
        let mut data = Expenses::default();
        for line in ["Coffee 4.50", "Train to Utrecht 18.20", "Notebook 7"] {
            data.add(line);
        }
        let page = View::new(State::new(theme.clone(), data), draw);
        ui.append(ui.root(), page.el());
        Box::new(())
    })?;
    app.frame();
    app.save(path)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |name: &str| args.iter().position(|arg| arg == name);
    let shot_to = has("--shot").map(|at| args.get(at + 1).expect("usage: --shot OUT.png [--dark]"));
    let dark = if shot_to.is_some() {
        has("--dark").is_some()
    } else {
        dark_appearance()
    };
    let theme = if dark { Theme::dark() } else { Theme::light() };
    if let Some(path) = shot_to {
        shot(Path::new(path), theme).expect("draw the picture");
        return;
    }
    organza_desktop::run(options(&theme), move |ui| {
        // As `View::new`, and a change of the code is on the page a moment after you save it.
        let page = organza_reload::view!(ui, State::new(theme, Expenses::default()), draw);
        ui.append(ui.root(), page.el());
        if let Some(field) = page.read(|state| state.field.get()) {
            ui.focus(field);
        }
        Box::new(())
    });
}

/// The page without a window or a GPU: a made-up font, and real events.
#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{EditCommand, Event, NodeId, Ui, size};

    use super::*;

    fn open() -> (Ui, View<State>) {
        let page = View::new(State::new(Theme::light(), Expenses::default()), draw);
        let mut ui = Ui::new(
            Box::new(FakeText::default()),
            size(440., 560.),
            1.,
            page.el(),
        );
        ui.prepare();
        (ui, page)
    }

    /// The first node that shows `words`.
    fn with_words(ui: &Ui, id: NodeId, words: &str) -> Option<NodeId> {
        if ui.text(id) == Some(words) {
            return Some(id);
        }
        let mut children = ui.children(id).into_iter();
        children.find_map(|id| with_words(ui, id, words))
    }

    fn click(ui: &mut Ui, words: &str) {
        let id = with_words(ui, ui.root(), words).expect("it is on the page");
        let pos = ui.bounds(id).expect("laid out").center();
        ui.dispatch(Event::MouseDown { pos });
        ui.dispatch(Event::MouseUp { pos });
        ui.prepare();
    }

    #[test]
    fn enter_adds_a_line_and_delete_takes_it_away() {
        let (mut ui, page) = open();
        let field = page.read(|state| state.field.get()).unwrap();
        ui.focus(field);
        ui.edit(EditCommand::Insert("Coffee 4.50".into()));
        ui.edit(EditCommand::Enter);
        ui.prepare();
        assert!(with_words(&ui, ui.root(), "Coffee").is_some());
        assert_eq!(ui.input_text(field), Some(""));

        click(&mut ui, "Delete");
        assert!(with_words(&ui, ui.root(), "Nothing spent yet.").is_some());
    }
}
