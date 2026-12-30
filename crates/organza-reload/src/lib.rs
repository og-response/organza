//! Shows a change of an app's code in the running app. The state of the page stays.
//!
//! Make the page with [`view!`] where [`View::new`] would stand, and start the app with `cargo run`. From then on a saved
//! change of the code is in the window a moment later: the count stays where it was, the open tab is still open, and
//! the text in a field is still there.
//!
//! ```no_run
//! use organza::{El, Ui, View, div, text};
//!
//! #[derive(Default)]
//! struct State {
//!     count: i32,
//! }
//!
//! fn draw(state: &State, _: &View<State>) -> El {
//!     div().child(text(format!("Count: {}", state.count)))
//! }
//!
//! fn page(ui: &mut Ui) {
//!     let page = organza_reload::view!(ui, State::default(), draw);
//!     ui.append(ui.root(), page.el());
//! }
//! ```
//!
//! # What happens
//!
//! Once a window is open, a thread looks at the source files ten times a second. When one changed, it has Cargo build the
//! app again, as a library and in a folder of its own, `target/organza-reload`. It loads the library into the running
//! program, which then describes the page with the new `draw`. Only the nodes that differ are changed. The folder is
//! filled when the app starts, which takes as long as a first build and about as much of the disk.
//!
//! - **An error in the code** is printed as by `cargo run`, and the page stays as it is until the next change builds.
//! - **A `draw` that panics** shows the message in its place. Repair it and save.
//! - **A change of a type** or of `main`, `Cargo.toml` or `Cargo.lock` starts the app again, by itself. The state in the
//!   memory has the shape of the old `struct`, so the new code could not read it.
//!
//! # What it does not do
//!
//! - Code that ran before is not run again: what `main` or [`App`](organza::App) did at the start stays as it was.
//! - A handler, a thread or a timer that started before goes on with the old code. The handlers of the page are new.
//! - A `static` of the app starts anew in the new code, and the old code keeps its own. What a widget of the app remembers
//!   in a `Local` of a type of its own starts anew with the first change.
//! - Each `draw` function is given to [`view!`] in one place of the app.
//!
//! In a release build, on a phone, in a browser and in a test [`view!`] is [`View::new`] and nothing else. The same holds
//! with `ORGANZA_RELOAD=0` in the environment. An app started with special arguments for Cargo, such as
//! `--features glass`, needs them in `ORGANZA_RELOAD_ARGS` too.
#![warn(missing_docs)]
#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod cargo;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod library;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod page;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod shape;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod watch;

#[doc(hidden)]
pub use organza::View;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
#[doc(hidden)]
pub use page::{Ask, answer, start};

/// Makes a [`View`] whose `draw` function is replaced in the running app when its code changes.
///
/// It takes the page's [`Ui`](organza::Ui), the state to begin with, and the function that draws the page from the state. The
/// function is given by its name, as `draw` or `settings::draw`. The [crate's page](crate) says what is replaced and when.
#[macro_export]
macro_rules! view {
    ($ui:expr, $state:expr, $draw:path $(,)?) => {{
        #[cfg(all(debug_assertions, any(target_os = "macos", target_os = "linux", windows)))]
        let view = {
            /// The program finds this function in the library of the new code by its name.
            #[unsafe(export_name = concat!(module_path!(), "::", stringify!($draw)))]
            extern "C" fn renew(ask: &$crate::Ask) -> bool {
                $crate::answer(ask, $draw)
            }
            let code = (env!("CARGO"), env!("CARGO_MANIFEST_DIR"), module_path!());
            // The function is named, so that a build of the app does not say that nothing uses it.
            let _: extern "C" fn(&$crate::Ask) -> bool = renew;
            $crate::start(&mut *$ui, $state, $draw, concat!(module_path!(), "::", stringify!($draw), "\0"), code)
        };
        #[cfg(not(all(debug_assertions, any(target_os = "macos", target_os = "linux", windows))))]
        let view = {
            let _ = &$ui;
            $crate::View::new($state, $draw)
        };
        view
    }};
}
