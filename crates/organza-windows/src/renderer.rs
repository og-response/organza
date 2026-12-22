//! Draws the Ui's layers with Direct3D, into a window or a picture.

use std::io;

use organza::{Color, Trim, Ui};

use crate::atlas::{Atlas, Kind, SharedAtlas};
use crate::sys::{Handle, Hwnd};

/// What a call answers until Direct3D draws.
fn not_yet() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "organza-windows does not draw yet")
}

/// Draws a [`Ui`] on the GPU.
pub struct Renderer {
    clear: Color,
    mask: SharedAtlas,
    colour: SharedAtlas,
}

impl Renderer {
    /// A renderer with no window, that draws pictures.
    pub fn new() -> io::Result<Renderer> {
        Ok(Renderer { clear: Color::WHITE, mask: Atlas::shared(Kind::Mask), colour: Atlas::shared(Kind::Colour) })
    }

    /// A renderer that draws into the window `hwnd`, which outlives it.
    pub(crate) fn for_window(_hwnd: Hwnd) -> io::Result<Renderer> {
        Renderer::new()
    }

    /// The atlases of letters and of emoji, which the text system writes.
    pub(crate) fn atlases(&self) -> (SharedAtlas, SharedAtlas) {
        (self.mask.clone(), self.colour.clone())
    }

    /// The colour a frame is cleared to before the page is drawn.
    pub fn set_clear(&mut self, colour: Color) {
        self.clear = colour;
    }

    /// Gives back what can be made again.
    pub fn trim(&mut self, _how: Trim) {}

    /// The window has a new size, in device pixels. Zero when it is minimized.
    pub(crate) fn resize(&mut self, _width: u32, _height: u32) -> io::Result<()> {
        Ok(())
    }

    /// What the system signals when the window can take another frame: the
    /// window's loop waits for it before it runs one. `None`: do not wait.
    pub(crate) fn frame_ready(&self) -> Option<Handle> {
        None
    }

    /// Draws the page into the window and shows it. `false` when the window
    /// takes no frame now, so that the caller asks again later.
    pub(crate) fn present(&mut self, _ui: &Ui) -> io::Result<bool> {
        Ok(true)
    }

    /// Draws the page and returns its pixels: BGRA, premultiplied, rows
    /// packed, top first.
    pub fn capture(&mut self, _ui: &Ui, _width: usize, _height: usize) -> io::Result<Vec<u8>> {
        Err(not_yet())
    }

    /// Draws the page into a kept texture and waits for the GPU, reading nothing back.
    pub fn draw_offscreen(&mut self, _ui: &Ui, _width: usize, _height: usize) -> io::Result<()> {
        Err(not_yet())
    }
}
