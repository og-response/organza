//! An empty window that draws every frame: the memory and CPU floor that
//! AppKit, Core Animation and Metal set before any UI.

#[cfg(target_os = "macos")]
fn main() {
    use organza::Ui;
    use organza_macos::{App, FrameInfo, WindowOptions};

    struct Empty;
    impl App for Empty {
        fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
            ui.request_frame();
        }
    }
    organza_macos::run(WindowOptions { max_fps: Some(60.), ..Default::default() }, |_| Box::new(Empty));
}

#[cfg(not(target_os = "macos"))]
fn main() {}
