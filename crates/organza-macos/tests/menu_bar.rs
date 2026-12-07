//! The menu bar test runs on its own main thread (`harness = false`), and only
//! on macOS; elsewhere it is an empty program.

#[cfg(target_os = "macos")]
#[path = "menu_bar/mac.rs"]
mod mac;

fn main() {
    #[cfg(target_os = "macos")]
    mac::main();
}
