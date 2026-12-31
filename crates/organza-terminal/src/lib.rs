//! A terminal for Organza: a program that runs in it, such as the shell of the user, or a text with the colours and
//! commands of one that the app gives it.
//!
//! It knows what `xterm-256color` promises: 16, 256 and all colours, the page of its own that an editor fills, parts that
//! scroll, the mouse, pasted text with marks, and letters of two columns. It has no pictures, and it does not let a
//! program read the clipboard or write to it.
#![warn(missing_docs)]
#![deny(unsafe_op_in_unsafe_fn)]

mod colors;
mod keys;
mod line;
mod parser;
mod process;
mod row;
mod screen;
mod shells;
mod view;

pub use colors::TerminalColors;
pub use process::shell;
pub use view::{Terminal, TerminalOptions};
