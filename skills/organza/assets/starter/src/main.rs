//! Expenses: type "Coffee 4.50" and press Enter.
//!
//! `cargo run` opens the window.
//! `cargo run -- --shot OUT.png [--dark]` draws the page into a picture and opens no window.
//! `cargo test` tests the model and the page.

mod model;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use model::Expenses;
use organza::{El, FONT_SEMIBOLD, Slot, Ui, div, text};
use organza_desktop::{Headless, WindowOptions, dark_appearance};
use organza_widgets::Theme;

/// The page: the data, the theme, and a slot for each node that changes later.
/// A clone is cheap and means the same page, so each handler takes one.
#[derive(Clone)]
struct Page {
    data: Rc<RefCell<Expenses>>,
    theme: Theme,
    field: Slot,
    list: Slot,
    total: Slot,
}

impl Page {
    fn new(theme: Theme, data: Expenses) -> Page {
        Page {
            data: Rc::new(RefCell::new(data)),
            theme,
            field: Slot::default(),
            list: Slot::default(),
            total: Slot::default(),
        }
    }

    /// Builds the page once. Afterwards only `sync` touches it.
    fn mount(&self, ui: &mut Ui) {
        let t = &self.theme;
        let page = div()
            .size_full()
            .bg(t.background)
            .p(24.)
            .flex_col()
            .gap(16.)
            .child(self.header())
            .child(self.entry())
            // A scroll area needs a height: here what the column has left.
            .child(
                t.scroll_area(div().flex_col().slot(&self.list))
                    .flex_1()
                    .min_h_0(),
            );
        ui.append(ui.root(), page);
        self.sync(ui);
    }

    fn header(&self) -> El {
        let t = &self.theme;
        div()
            .flex_row()
            .items_baseline()
            .justify_between()
            .child(
                text("Expenses")
                    .text_size(22.)
                    .font_weight(FONT_SEMIBOLD)
                    .text_color(t.text),
            )
            .child(
                text("")
                    .text_size(22.)
                    .tabular_numbers()
                    .text_color(t.text)
                    .slot(&self.total),
            )
    }

    fn entry(&self) -> El {
        let (enter, press) = (self.clone(), self.clone());
        div()
            .flex_row()
            .gap(8.)
            .child(
                self.theme
                    .text_field("")
                    .placeholder("Coffee 4.50")
                    .flex_1()
                    .slot(&self.field)
                    .on_submit(move |ui, _| enter.add(ui)),
            )
            .child(
                self.theme
                    .primary_button("Add")
                    .on_click(move |ui, _| press.add(ui)),
            )
    }

    fn row(&self, index: usize, name: &str, cents: u64) -> El {
        let (t, page) = (&self.theme, self.clone());
        div()
            .flex_row()
            .items_center()
            .gap(12.)
            .py(8.)
            .border_b(1.)
            .border_color(t.border)
            // `flex_1` with `min_w_0` lets a long name end in "…" instead of pushing the rest out.
            .child(
                text(name)
                    .text_size(t.text_size)
                    .text_color(t.text)
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            )
            .child(
                text(money(cents))
                    .text_size(t.text_size)
                    .tabular_numbers()
                    .text_color(t.text),
            )
            .child(t.button("Delete").on_click(move |ui, _| {
                page.data.borrow_mut().remove(index);
                page.sync(ui);
            }))
    }

    /// Makes the page show the data. Every change of the data ends with it.
    fn sync(&self, ui: &mut Ui) {
        let data = self.data.borrow();
        if let Some(total) = self.total.get() {
            ui.set_text(total, &money(data.total()));
        }
        if let Some(list) = self.list.get() {
            ui.clear_children(list);
            if data.items().is_empty() {
                ui.append(
                    list,
                    text("Nothing spent yet.")
                        .text_size(self.theme.text_size)
                        .text_color(self.theme.muted),
                );
            }
            for (index, item) in data.items().iter().enumerate() {
                ui.append(list, self.row(index, &item.name, item.cents));
            }
        }
    }

    fn add(&self, ui: &mut Ui) {
        let Some(field) = self.field.get() else {
            return;
        };
        let line = ui.input_text(field).unwrap_or_default().to_string();
        // The borrow ends with this line, so `sync` can borrow again.
        let added = self.data.borrow_mut().add(&line);
        if added {
            ui.set_input_text(field, "");
            self.sync(ui);
        }
    }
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
        Page::new(theme.clone(), data).mount(ui);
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
        let page = Page::new(theme, Expenses::default());
        page.mount(ui);
        if let Some(field) = page.field.get() {
            ui.focus(field);
        }
        Box::new(())
    });
}

/// The page without a window or a GPU: a made-up font, and real events.
#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{EditCommand, Event, NodeId, size};

    use super::*;

    fn open() -> (Ui, Page) {
        let mut ui = Ui::new(
            Box::new(FakeText::default()),
            size(440., 560.),
            1.,
            div().size_full(),
        );
        let page = Page::new(Theme::light(), Expenses::default());
        page.mount(&mut ui);
        ui.prepare();
        (ui, page)
    }

    fn click(ui: &mut Ui, id: NodeId) {
        let pos = ui.bounds(id).expect("laid out").center();
        ui.dispatch(Event::MouseDown { pos });
        ui.dispatch(Event::MouseUp { pos });
        ui.prepare();
    }

    #[test]
    fn enter_adds_a_line_and_delete_takes_it_away() {
        let (mut ui, page) = open();
        ui.focus(page.field.get().unwrap());
        ui.edit(EditCommand::Insert("Coffee 4.50".into()));
        ui.edit(EditCommand::Enter);
        ui.prepare();
        assert_eq!(ui.text(page.total.get().unwrap()), Some("4.50"));
        assert_eq!(ui.input_text(page.field.get().unwrap()), Some(""));

        let row = ui.children(page.list.get().unwrap())[0];
        let delete = ui.children(row)[2];
        click(&mut ui, delete);
        assert_eq!(ui.text(page.total.get().unwrap()), Some("0.00"));
    }
}
