//! Draws the Ui's layers with Vulkan, into a picture.
//!
//! What lies where:
//!
//! - `gpu`: the device, the memory made on it, and the commands given to it.
//! - `ranges`: which parts of a piece of memory are free.
//! - `pipeline`: the shaders, as SPIR-V of `shader.wgsl`, and the fixed states.
//! - `layers`: the instances of every layer, in one buffer that the CPU writes in place. It
//!   gets only what [`Ui::layer_changes`] says changed.
//! - `pictures`: the textures of the atlases and the images.
//! - `painter`: a frame. It copies what is new, begins a pass, and makes one draw call for each item of the plan.
//!
//! One frame is under way at a time: the next one waits until the GPU has drawn the last. So the
//! CPU may write where the GPU has read, there is no second copy of anything, and an input is
//! never more than one frame old when it is shown.
//!
//! A call has no constants of its own in memory: its numbers go into the commands. The
//! vertex shader cuts each box to its clips, as their edges lie along the pixels: no pixel is
//! shaded to be thrown away, and a call needs no scissor of its own. Only a turned call has one.
//!
//! When the device is lost (the driver was reset, the GPU taken out) the renderer makes all of it
//! anew. Everything but the letters comes from the [`Ui`] again. The atlases say that they
//! are lost, and the next [`Ui::prepare`] draws the letters again.
//!
//! Two variables of the environment change how it draws. `ORGANZA_SOFTWARE=1` takes the
//! system's software rasterizer, and `ORGANZA_PARTIAL_REDRAW` says whether only the pixels that
//! changed are drawn: 0 never, 1 always. By default they are when the CPU shades them.
//!
//! It is compiled on Windows too, where the tests compare it with the renderer of `organza-windows`.

mod gpu;
mod layers;
mod painter;
mod pictures;
mod pipeline;
mod ranges;

use std::io;

use organza::{Color, Trim, Ui};
use organza_shell::damage::MAX_SHARE;
use organza_shell::partial::Partial;

use self::gpu::Gpu;
use self::painter::{Damage, Painter, Sheet, Target};
use crate::atlas::{Atlas, Kind, SharedAtlas};

/// Draws a [`Ui`] on the GPU.
pub struct Renderer {
    /// What [`Renderer::draw_offscreen`] draws into, kept between calls.
    offscreen: Option<Offscreen>,
    painter: Painter,
    /// Whether the software rasterizer was asked for.
    software: bool,
    /// Whether only the pixels that changed are drawn. `None`: when the CPU shades them.
    partial: Option<bool>,
    clear: Color,
    mask: SharedAtlas,
    colour: SharedAtlas,
}

/// A kept picture.
struct Offscreen {
    sheet: Sheet,
    partial: Option<Partial>,
}

/// `name` set to 1 (true) or 0 (false). In tests, the test's own setting:
/// tests run alike on every machine, and turn these on themselves.
fn setting(name: &str) -> Option<bool> {
    #[cfg(test)]
    return Some(if name == "ORGANZA_SOFTWARE" { tests::SOFTWARE.get() } else { tests::PARTIAL.get() });
    #[cfg(not(test))]
    match std::env::var(name).as_deref() {
        Ok("1") => Some(true),
        Ok("0") => Some(false),
        _ => None,
    }
}

impl Renderer {
    /// A renderer with no window, that draws pictures. Each has a device of
    /// its own, so several threads may make theirs at once.
    pub fn new() -> io::Result<Renderer> {
        let software = setting("ORGANZA_SOFTWARE") == Some(true);
        Ok(Renderer {
            offscreen: None,
            painter: Painter::new(Gpu::new(software)?)?,
            software,
            partial: setting("ORGANZA_PARTIAL_REDRAW"),
            clear: Color::WHITE,
            mask: Atlas::shared(Kind::Mask),
            colour: Atlas::shared(Kind::Colour),
        })
    }

    /// The atlases of letters and of emoji, which the text system writes.
    #[cfg_attr(not(test), expect(dead_code, reason = "the text comes next"))]
    pub(crate) fn atlases(&self) -> (SharedAtlas, SharedAtlas) {
        (self.mask.clone(), self.colour.clone())
    }

    /// The colour a frame is cleared to before the page is drawn.
    pub fn set_clear(&mut self, colour: Color) {
        self.clear = colour;
    }

    /// Gives back what can be made again: the instances of the layers and the kept picture, and
    /// for [`Trim::Hidden`] the images too. The next frame copies what it draws from the [`Ui`] again.
    /// Call it right after [`Ui::trim_memory`], which empties the atlases.
    pub fn trim(&mut self, how: Trim) {
        self.offscreen = None;
        self.painter.trim(how == Trim::Hidden);
    }

    /// What the pixels come from besides the plan and its layers.
    fn state(&self) -> [u64; 2] {
        let (mask, colour) = (self.mask.borrow().generation(), self.colour.borrow().generation());
        let clear = [self.clear.r, self.clear.g, self.clear.b, self.clear.a];
        let clear = clear.iter().fold(0, |all: u64, c| all.rotate_left(16) ^ u64::from(c.to_bits()));
        [mask ^ colour.rotate_left(32), clear]
    }

    /// Makes the device and all that was on it anew. The letters are drawn
    /// again by the next [`Ui::prepare`], as the atlases say that they are lost.
    fn start_over(&mut self) -> io::Result<()> {
        self.offscreen = None;
        for atlas in [&self.mask, &self.colour] {
            atlas.borrow_mut().lose();
        }
        self.painter = Painter::new(Gpu::new(self.software)?)?;
        Ok(())
    }

    /// `answer`, and a renderer that works for the next call when the device was lost in this one.
    fn recover<T>(&mut self, answer: io::Result<T>) -> io::Result<T> {
        if answer.is_err() && self.painter.gpu.is_lost() {
            self.start_over()?;
        }
        answer
    }

    /// Draws the page and returns its pixels: BGRA, premultiplied, rows
    /// packed, top first. An empty size gives no bytes. A size above the
    /// largest texture is an `InvalidInput` error.
    pub fn capture(&mut self, ui: &Ui, width: usize, height: usize) -> io::Result<Vec<u8>> {
        if width == 0 || height == 0 {
            return Ok(Vec::new());
        }
        let answer = self.take_picture(ui, (width, height));
        self.recover(answer)
    }

    fn take_picture(&mut self, ui: &Ui, size: (usize, usize)) -> io::Result<Vec<u8>> {
        let sheet = self.painter.sheet(size)?;
        let target = Target { sheet: &sheet, clear: self.clear, damage: None };
        self.painter.draw(ui, [&self.mask, &self.colour], &target)?;
        Ok(self.painter.gpu.read(&sheet.texture, [0, 0, size.0, size.1])?)
    }

    /// Draws the page into a kept texture and waits for the GPU, reading nothing back.
    pub fn draw_offscreen(&mut self, ui: &Ui, width: usize, height: usize) -> io::Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        let answer = self.draw_kept(ui, (width, height));
        self.recover(answer)
    }

    fn draw_kept(&mut self, ui: &Ui, size: (usize, usize)) -> io::Result<()> {
        let state = self.state();
        let kept = self.offscreen.take().filter(|o| (o.sheet.texture.width, o.sheet.texture.height) == size);
        let mut offscreen = match kept {
            Some(offscreen) => offscreen,
            None => Offscreen { sheet: self.painter.sheet(size)?, partial: self.partial(1) },
        };
        let draw = offscreen.partial.as_mut().and_then(|partial| partial.next(ui, size, state).draw);
        let damage = match (&offscreen.partial, &draw) {
            (Some(partial), Some(rects)) => Some(Damage { rects, tracker: partial.tracker() }),
            _ => None,
        };
        let target = Target { sheet: &offscreen.sheet, clear: self.clear, damage };
        self.painter.draw(ui, [&self.mask, &self.colour], &target)?;
        self.painter.gpu.finish()?;
        self.offscreen = Some(offscreen);
        Ok(())
    }

    /// What follows the frames of `buffers`, if only the pixels that changed are to be drawn.
    fn partial(&self, buffers: u32) -> Option<Partial> {
        // The tests draw small pages, where most changes cover more than a small share: they check
        // the pixels of partial frames, so they let more frames be partial.
        let max_share = if cfg!(test) { 0.6 } else { MAX_SHARE };
        self.partial.unwrap_or(self.painter.gpu.is_software()).then(|| Partial::new(buffers, max_share))
    }
}

#[cfg(test)]
mod tests;
