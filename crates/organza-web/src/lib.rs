//! Organza in a browser: [`run`] opens the page of an app in a canvas, which WebGPU draws.
//!
//! The program is the one that runs on a desktop, built for `wasm32-wasip1`. `web/organza.js` in this crate starts it:
//! it gives the program the events of the page and does for it what only a script can. It has to be next to the program
//! on the server. The guide says how, in "In a browser".
//!
//! The parts:
//!
//! - `window`: the page, and the functions that the script calls.
//! - `renderer`: what a frame writes and draws.
//! - `text`: the fonts of the browser. `font_file` reads the names of those that an app ships.
//! - `sys`: what the script does for the program.
//!
//! What a browser has not: more windows than one, threads, and the files of the user. A window that a page opens does
//! not appear, and a file dialog is answered as if the user had closed it.
#![deny(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(not(target_os = "wasi"), allow(dead_code, reason = "the script calls the page, and only a browser has it"))]

mod font_file;
#[allow(unsafe_code)]
mod renderer;
#[allow(unsafe_code)]
mod sys;
mod text;
#[allow(unsafe_code)]
mod window;

pub use window::{dark_appearance, load_image_covering, on_main, on_window, run};
