//! The test of a window in a program that is not Organza's runs on its own main
//! thread (`harness = false`), and only on macOS; elsewhere it is an empty program.

#[cfg(target_os = "macos")]
#[path = "guest_window/mac.rs"]
mod mac;

fn main() {
    #[cfg(target_os = "macos")]
    mac::main();
}
