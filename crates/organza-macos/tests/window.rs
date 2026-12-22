//! The test of a real window runs on its own main thread (`harness = false`), and
//! only on macOS; elsewhere it is an empty program.

#[cfg(target_os = "macos")]
#[path = "window/mac.rs"]
mod mac;

fn main() {
    #[cfg(target_os = "macos")]
    mac::main();
}
