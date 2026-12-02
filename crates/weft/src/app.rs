//! The application shell that weft-macos and weft-desktop share: how a window
//! is made, the frame the app is run for, and the App trait.

use std::time::Instant;

use crate::{Color, Key, Menu, Ui};

/// How a window is made.
pub struct WindowOptions {
    /// The title of the window.
    pub title: String,
    /// The width of the window, in points.
    pub width: f64,
    /// The height of the window, in points.
    pub height: f64,
    /// The colour the frame is cleared to before it is drawn.
    pub clear: Color,
    /// Caps the frame rate below the display's, e.g. 60 on a 120 Hz display.
    pub max_fps: Option<f32>,
    /// Whether the window takes the keyboard and brings the app forward. False
    /// shows it without either, for a test window that must not steal typing.
    pub activate: bool,
    /// The app's own menus, shown between Edit and Window on macOS. Their
    /// shortcuts run them on every platform. Empty by default.
    pub menus: Vec<Menu>,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self { title: "Weft".into(), width: 1280., height: 820., clear: Color::WHITE, max_fps: None, activate: true, menus: Vec::new() }
    }
}

/// The frame that is being run.
#[derive(Clone, Copy, Debug)]
pub struct FrameInfo {
    /// The number of the frame, from 1.
    pub frame: u64,
    /// The time the frame is for.
    pub time: Instant,
}

/// The application: state and callbacks around the [`Ui`].
pub trait App: 'static {
    /// Runs at the start of every display refresh while frames are wanted.
    /// Call [`Ui::request_frame`] to keep ticking without a change, or
    /// [`Ui::wake_at`] to sleep until a timer is due.
    fn frame(&mut self, _ui: &mut Ui, _info: &FrameInfo) {}

    /// Runs for a key press that [`Ui::key`] did not use. `key.name` is the
    /// key's name, as [`Key`] gives it. While a text input has focus, the keys
    /// it takes as text or edits with do not come here. A Command shortcut
    /// that the input does not edit with does. Returns whether the app used
    /// the key.
    fn key(&mut self, _ui: &mut Ui, _key: &Key) -> bool {
        false
    }

    /// Runs once before the process ends: on Quit, or when the window closes.
    fn closing(&mut self, _ui: &mut Ui) {}
}

/// An app that only builds a page.
impl App for () {}
