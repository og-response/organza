//! What a window of Organza needs on every system and no system gives: the
//! [`Shell`], which turns a platform's events into calls on the Ui and says when
//! to draw, the closures other threads queue for the window ([`queue`]), what a
//! screen reader is told of a page that changed ([`access`], and [`access_bytes`]
//! where another language tells it), and what a renderer
//! needs on every system, where its [`calls`] land and the [`partial`] redraw of a
//! frame, what a [`floor`] hides, and for a software adapter its [`damage`] and its [`batch`]es. The setting of
//! [`text`] is here too, but for what each system does for it, and how a picture is
//! decoded for a box by [`covering`] and written to a file by [`png`].
//! No window, no GPU, no `unsafe` and no other crate, so all of it is tested headless.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod access;
pub mod access_bytes;
mod alone;
mod around;
pub mod atlas;
pub mod batch;
pub mod blur;
pub mod calls;
pub mod covering;
pub mod damage;
pub mod floor;
mod keys;
pub mod layers;
pub mod partial;
pub mod parts;
pub mod png;
pub mod queue;
pub mod ranges;
pub mod scroll;
mod shell;
pub mod text;
mod touch;

pub use keys::{edit_by_key, organza_key, shortcut_character};
pub use shell::{Edge, KeyName, KeyPress, Modifiers, Shell, Turn, Wheel};
pub use touch::Touch;
