//! Files of a page that the system drags to another window and back, with the real pointer: it runs only where
//! `ORGANZA_SHOW_WINDOWS` says that nobody works at this Mac.

#[cfg(target_os = "macos")]
#[path = "drag_out/mac.rs"]
mod mac;

fn main() {
    #[cfg(target_os = "macos")]
    mac::main();
}
