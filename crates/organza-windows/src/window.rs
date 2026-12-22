//! The window: its messages become calls on the shell, which says when to draw.

use std::process;

use organza::{App, Size, Ui, WindowOptions, div};
use organza_shell::{Shell, queue};

use crate::clipboard::SystemClipboard;
use crate::renderer::Renderer;
use crate::text::Text;

/// Whether the system shows dark windows.
pub fn dark_appearance() -> bool {
    false
}

/// Runs `f` on the window's thread with the window's Ui, and wakes the window
/// so the change is drawn. Callable from any thread. Calls from one thread run
/// in order. A call made before the window exists runs once it does, and a call
/// made after the window closed is dropped.
pub fn on_main(f: impl FnOnce(&mut Ui) + Send + 'static) {
    queue::push(Box::new(f));
}

/// Opens the window and runs the application until it closes. `build`
/// receives the empty root (full window size) and returns the application.
/// Without a usable GPU, or when the window cannot be made, it prints the
/// error to stderr and exits with status 1. `App::closing` runs once when the
/// window closes, and the process then exits with status 0.
pub fn run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    let mut renderer = match Renderer::for_window(std::ptr::null_mut()) {
        Ok(renderer) => renderer,
        Err(err) => fail(err),
    };
    renderer.set_clear(options.clear);
    let _ = (renderer.frame_ready(), renderer.resize(options.width as u32, options.height as u32));
    let text = Text::with_app_fonts(&renderer, options.fonts);
    let size = Size { w: options.width as f32, h: options.height as f32 };
    let mut ui = Ui::new(Box::new(text), size, 1., div().size_full());
    ui.set_clipboard(Box::new(SystemClipboard::default()));
    let app = build(&mut ui);
    let mut shell = Shell::new(ui, app, options.menus);
    let _ = renderer.present(shell.ui());
    fail("organza-windows has no window yet")
}

/// Prints `error` to stderr and exits with status 1.
fn fail(error: impl std::fmt::Display) -> ! {
    eprintln!("organza: {error}");
    process::exit(1)
}
