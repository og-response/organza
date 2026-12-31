//! An app with the tools on: `cargo run -p organza-devtools --example tools`. Press F12 to look into it. To let an
//! agent use it, give the agent the MCP server `cargo run -p organza-devtools --bin organza-mcp` and have it start the
//! package `organza-devtools` with the example `tools`.

use std::cell::RefCell;
use std::rc::Rc;

use organza::{El, Slot, Ui, WindowOptions, div, text};
use organza_desktop::dark_appearance;
use organza_widgets::Theme;

/// The tasks, and the parts of the page that show them.
struct Tasks {
    theme: Theme,
    names: RefCell<Vec<String>>,
    list: Slot,
    count: Slot,
    field: Slot,
}

fn main() {
    let theme = if dark_appearance() { Theme::dark() } else { Theme::light() };
    let options = WindowOptions {
        title: "Tasks".into(),
        width: 420.,
        height: 480.,
        clear: theme.background,
        ..Default::default()
    };
    organza_devtools::run(options, move |ui| {
        let tasks = Tasks {
            theme,
            names: RefCell::default(),
            list: Slot::default(),
            count: Slot::default(),
            field: Slot::default(),
        };
        let tasks = Rc::new(tasks);
        ui.append(ui.root(), page(&tasks));
        for name in ["Water the plants", "Call Ada"] {
            add(&tasks, ui, name);
        }
        Box::new(())
    })
}

fn page(tasks: &Rc<Tasks>) -> El {
    let theme = &tasks.theme;
    let (enter, press) = (tasks.clone(), tasks.clone());
    let field = theme.text_field("").placeholder("New task").slot(&tasks.field).flex_1();
    let field = field.on_submit(move |ui, _| add_typed(&enter, ui));
    let button = theme.primary_button("Add").on_click(move |ui, _| add_typed(&press, ui));
    let list = div().flex_col().gap(8.).p(4.).slot(&tasks.list);
    div()
        .size_full()
        .p(20.)
        .flex_col()
        .gap(14.)
        .bg(theme.background)
        .text_size(theme.text_size)
        .text_color(theme.text)
        .child(div().flex_row().gap(8.).items_center().child(field).child(button))
        .child(theme.scroll_area(list).flex_1().min_h_0())
        .child(text("").text_color(theme.muted).slot(&tasks.count))
}

/// Adds what is in the field, and empties it.
fn add_typed(tasks: &Rc<Tasks>, ui: &mut Ui) {
    let Some(field) = tasks.field.get() else { return };
    let name = ui.input_text(field).unwrap_or_default().trim().to_string();
    if !name.is_empty() {
        ui.set_input_text(field, "");
        add(tasks, ui, &name);
    }
}

fn add(tasks: &Rc<Tasks>, ui: &mut Ui, name: &str) {
    tasks.names.borrow_mut().push(name.into());
    let done = tasks.clone();
    let row = Slot::default();
    let (of, own) = (row.clone(), name.to_string());
    let checkbox = tasks.theme.checkbox(name, false, move |ui, _| {
        done.names.borrow_mut().retain(|name| *name != own);
        if let Some(row) = of.get() {
            ui.remove(row);
        }
        count(&done, ui);
    });
    if let Some(list) = tasks.list.get() {
        ui.append(list, div().slot(&row).child(checkbox));
    }
    count(tasks, ui);
}

fn count(tasks: &Tasks, ui: &mut Ui) {
    let left = tasks.names.borrow().len();
    if let Some(count) = tasks.count.get() {
        ui.set_text(count, &if left == 1 { "1 task left".into() } else { format!("{left} tasks left") });
    }
}
