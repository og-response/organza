use organza::{El, Local, Ui, View, WindowOptions, div, text};
use organza_shell::queue;

const STEP: i32 = 1;
const CELLS: usize = 2;

pub struct State {
    count: i32,
    cells: [u8; CELLS],
}

struct Nothing;

impl organza::App for Nothing {}

pub fn open(ui: &mut Ui) {
    let page = organza_reload::view!(ui, State { count: 0, cells: [7; CELLS] }, draw);
    ui.append(ui.root(), page.el());
    // It is no part of the page, so its handler goes on with the code that the app started with.
    ui.append(ui.root(), text("old").on_click(move |ui, _| page.update(ui, |state| state.count += STEP)));
}

fn draw(state: &State, view: &View<State>) -> El {
    let is_open = Local::new(false);
    div()
        .flex_col()
        .local(&is_open)
        .child(text(format!("Count: {}", state.count)))
        .child(text(format!("cells {:?}", state.cells)))
        .child(text(format!("drawing {}", organza::draw_run().is_some())))
        .child(text("add").on_click(view.on(|state| state.count += STEP)))
        .child(text("toggle").on_click(move |ui, _| {
            is_open.set(!is_open.get());
            let says = format!("open: {}", is_open.get());
            std::thread::spawn(|| queue::push(Box::new(move |_: &mut Ui| println!("{says}")))).join().unwrap();
            ui.request_frame();
        }))
        .child(text("window").on_click(|ui, _| {
            ui.open_window(WindowOptions::default(), |_| Box::new(Nothing));
        }))
}
