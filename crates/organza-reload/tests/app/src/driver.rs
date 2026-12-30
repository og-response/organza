//! An app without a window: it says what its page shows, and clicks where it is told to.

use std::io::BufRead;
use std::time::Duration;

use organza::text::FakeText;
use organza::{Event, NodeId, Ui, div, size};
use organza_shell::queue;

fn texts(ui: &Ui, id: NodeId, out: &mut Vec<String>) {
    out.extend(ui.text(id).map(str::to_owned));
    ui.children(id).into_iter().for_each(|child| texts(ui, child, out));
}

/// Clicks the element that shows this text.
fn click(ui: &mut Ui, id: NodeId, label: &str) -> bool {
    if ui.text(id) != Some(label) {
        return ui.children(id).into_iter().any(|child| click(ui, child, label));
    }
    let pos = ui.bounds(id).expect("it is laid out").center();
    for event in [Event::MouseMove { pos }, Event::MouseDown { pos }, Event::MouseUp { pos }] {
        ui.dispatch(event);
    }
    true
}

pub fn run(open: fn(&mut Ui)) -> ! {
    println!("started with {:?}", std::env::args().skip(1).collect::<Vec<_>>());
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 400.), 1., div().size_full());
    open(&mut ui);
    queue::open(ui.window_id());
    std::thread::spawn(|| {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            queue::push(Box::new(move |ui: &mut Ui| assert!(click(ui, ui.root(), &line), "nothing says {line}")));
        }
        std::process::exit(0);
    });
    let mut shown = Vec::new();
    loop {
        queue::take(ui.window_id()).into_iter().for_each(|job| job(&mut ui));
        ui.prepare();
        let mut now = Vec::new();
        texts(&ui, ui.root(), &mut now);
        if now != shown {
            println!("page: {}", now.join(" | "));
            shown = now;
        }
        for window in ui.take_new_windows() {
            println!("window: {:?}", window.id);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
