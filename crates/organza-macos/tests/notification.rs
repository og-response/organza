//! A notification that macOS shows goes through its own main thread (`harness = false`), and only on macOS; elsewhere
//! it is an empty program.

#[cfg(target_os = "macos")]
#[path = "notification/mac.rs"]
mod mac;

fn main() {
    #[cfg(target_os = "macos")]
    mac::main();
}
