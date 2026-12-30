//! One window that is all the system has. A program of its own, because the queue is one for the whole process.

use std::time::Instant;

use organza::text::FakeText;
use organza::{FileDialog, Notification, Ui, WindowOptions, div, size};
use organza_shell::{Shell, Turn, queue};

#[test]
fn nothing_that_a_page_asks_for_waits_for_ever() {
    let ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div());
    let mut shell = Shell::new(ui, Box::new(()), Vec::new());
    let window = shell.page().window_id();
    queue::open(window);
    let (said, hears) = std::sync::mpsc::channel();
    let files = said.clone();
    shell.ui().choose_files(FileDialog::open(), move |_, chosen| files.send(chosen.len()).unwrap());
    shell.ui().open_window(WindowOptions::default(), |_| panic!("it does not open"));
    shell.ui().notify(Notification::new("Done"));
    queue::push_to(window, Box::new(move |_| said.send(7).unwrap()));

    let shown = shell.serve_alone();
    assert_eq!(shown.iter().map(|(_, shown)| shown.title.as_str()).collect::<Vec<_>>(), ["Done"]);
    assert_eq!(hears.try_iter().collect::<Vec<_>>(), [7, 0]);

    shell.ui().close_window();
    shell.serve_alone();
    assert_eq!(shell.turn(Instant::now()), Turn::Wait);
}
