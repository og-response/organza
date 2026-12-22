//! Draws the Ui's layers with Direct3D 11, into a window or a picture.
//!
//! Direct3D 11 was chosen over 12 by measurement: its driver takes half the memory and
//! starts sooner, and with one buffer per layer and no constants per call there is
//! nothing left for the lower interface to save.
//!
//! What lies where:
//!
//! - `gpu`: the device, and the memory made on it.
//! - `pipeline`: the shaders, as bytecode of `shader.hlsl`, and the fixed states.
//! - `layers`: one buffer of instances per layer, which gets only what
//!   [`Ui::layer_changes`] says changed, and one texture per image.
//! - `calls`: the numbers of every draw call, in one buffer that is written when one of them changes.
//! - `painter`: a frame. It binds the target, clears it, and makes one draw call for each item of the plan.
//! - `partial`: which pixels of a frame to draw, when the CPU shades them.
//! - `screen`: the swap chain of a window.
//!
//! The vertex shader cuts each box to its clips, as their edges lie along the pixels: no
//! pixel is shaded to be thrown away, and a call needs no scissor of its own. Only a turned call has one.
//!
//! When the device is lost (the driver was replaced or reset, the GPU taken out) the renderer
//! makes all of it anew. Everything but the letters comes from the [`Ui`] again. The atlases say
//! that they are lost, and the next [`Ui::prepare`] draws the letters again.
//!
//! Two variables of the environment change how it draws. `ORGANZA_SOFTWARE=1` takes the
//! system's software rasterizer, and `ORGANZA_PARTIAL_REDRAW` says whether only the pixels that
//! changed are drawn: 0 never, 1 always. By default they are when the CPU shades them.

mod calls;
pub(crate) mod gpu;
mod layers;
mod painter;
mod partial;
mod pipeline;
mod screen;

use std::io;

use organza::{Color, Trim, Ui};

use self::gpu::{Format, Gpu, Texture};
use self::painter::{Painter, Target};
use self::partial::{Changes, Partial};
use self::screen::{BUFFERS, Screen, Shown};
use crate::atlas::{Atlas, Kind, SharedAtlas};
use crate::sys::com::Com;
use crate::sys::d3d::{BIND_RENDER_TARGET, ID3D11RenderTargetView, Rect};
use crate::sys::{Handle, Hwnd};

/// Draws a [`Ui`] on the GPU.
pub struct Renderer {
    painter: Painter,
    clear: Color,
    mask: SharedAtlas,
    colour: SharedAtlas,
    /// Whether only the pixels that changed are drawn.
    partial: bool,
    window: Option<Window>,
    /// What [`Renderer::draw_offscreen`] draws into, kept between calls.
    offscreen: Option<Offscreen>,
    /// The pixels of the last frame of the window.
    #[cfg(test)]
    shown: Vec<u8>,
}

/// The window that is drawn into.
struct Window {
    hwnd: Hwnd,
    /// The size of the window in device pixels.
    size: (u32, u32),
    /// The buffers, made with the first size that is not zero.
    screen: Option<Screen>,
    partial: Option<Partial>,
}

/// A kept picture.
struct Offscreen {
    texture: Texture,
    view: Com<ID3D11RenderTargetView>,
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
        let gpu = Gpu::new(setting("ORGANZA_SOFTWARE") == Some(true))?;
        let (mask, colour) = (Atlas::shared(&gpu, Kind::Mask), Atlas::shared(&gpu, Kind::Colour));
        let partial = setting("ORGANZA_PARTIAL_REDRAW").unwrap_or(gpu.software);
        let painter = Painter::new(gpu)?;
        Ok(Renderer {
            painter,
            clear: Color::WHITE,
            mask,
            colour,
            partial,
            window: None,
            offscreen: None,
            #[cfg(test)]
            shown: Vec::new(),
        })
    }

    /// A renderer that draws into the window `hwnd`, which outlives it. It
    /// shows nothing before [`Renderer::resize`] says how large the window is.
    pub(crate) fn for_window(hwnd: Hwnd) -> io::Result<Renderer> {
        let mut renderer = Renderer::new()?;
        renderer.window = Some(Window { hwnd, size: (0, 0), screen: None, partial: None });
        Ok(renderer)
    }

    /// The atlases of letters and of emoji, which the text system writes.
    pub(crate) fn atlases(&self) -> (SharedAtlas, SharedAtlas) {
        (self.mask.clone(), self.colour.clone())
    }

    /// The colour a frame is cleared to before the page is drawn.
    pub fn set_clear(&mut self, colour: Color) {
        self.clear = colour;
    }

    /// Gives back what can be made again: the buffers of the layers and the kept picture, and
    /// for [`Trim::Hidden`] the images too. The next frame copies what it draws from the [`Ui`] again.
    /// Call it right after [`Ui::trim_memory`], which empties the atlases.
    pub fn trim(&mut self, how: Trim) {
        self.offscreen = None;
        self.painter.trim(how == Trim::Hidden);
    }

    /// The window has a new size, in device pixels. Zero when it is minimized.
    ///
    /// Call it once before the first frame, and then in the message that
    /// says the size, with a [`Renderer::present`] before that message returns:
    /// so the window is never shown with a frame of another size.
    pub(crate) fn resize(&mut self, width: u32, height: u32) -> io::Result<()> {
        let Some(window) = &mut self.window else { return Ok(()) };
        window.size = (width, height);
        if width == 0 || height == 0 {
            return Ok(());
        }
        match window.fit(&self.painter.gpu, self.partial) {
            Err(_) if self.painter.gpu.is_lost() => self.start_over(),
            answer => answer,
        }
    }

    /// What the system signals when the window can take another frame: the
    /// window's loop waits for it before it runs one. `None`: do not wait.
    ///
    /// The wait takes the signal, so wait once after each frame that
    /// [`Renderer::present`] showed. Ask for the handle every time: it is another one after the device was lost.
    pub(crate) fn frame_ready(&self) -> Option<Handle> {
        Some(self.window.as_ref()?.screen.as_ref()?.ready())
    }

    /// Draws the page into the window and shows it. `false` when the window
    /// takes no frame now, so that the caller asks again later: nothing of it is seen, or the
    /// device was lost, and the page must be prepared again.
    pub(crate) fn present(&mut self, ui: &Ui) -> io::Result<bool> {
        if self.window.as_ref().and_then(|w| w.screen.as_ref()).is_some_and(|s| self.wants_gpu(s)) {
            self.start_over()?;
            return Ok(false);
        }
        match self.show(ui) {
            Err(_) if self.painter.gpu.is_lost() => {
                self.start_over()?;
                Ok(false)
            }
            answer => answer,
        }
    }

    /// Whether the software rasterizer stands in for a GPU, and the adapters are not those it was chosen from.
    fn wants_gpu(&self, screen: &Screen) -> bool {
        self.painter.gpu.software && !screen.is_current()
    }

    fn show(&mut self, ui: &Ui) -> io::Result<bool> {
        let state = self.state();
        let Some(window) = self.window.as_mut().filter(|w| w.size.0 > 0 && w.size.1 > 0) else { return Ok(false) };
        let Some(screen) = &mut window.screen else { return Ok(false) };
        if !screen.is_seen()? {
            return Ok(false);
        }
        let view = screen.target(&self.painter.gpu)?;
        let size = (screen.size.0 as usize, screen.size.1 as usize);
        let changes = window.partial.as_mut().map(|partial| partial.next(ui, size, state));
        let Changes { draw, new } = changes.unwrap_or(Changes { draw: None, new: None });
        let damage = partial::damage(window.partial.as_ref(), draw.as_deref());
        let target = Target { view: &view, size, clear: self.clear, damage };
        if let Err(error) = self.painter.draw(ui, [&self.mask, &self.colour], &target) {
            // What the buffer holds is not known.
            window.partial = self.partial.then(|| Partial::new(BUFFERS));
            return Err(error);
        }
        #[cfg(test)]
        {
            let texture = Texture::of_window(screen.buffer()?);
            self.shown = self.painter.gpu.read(&texture, [0, 0, size.0, size.1])?;
        }
        let new: Vec<Rect> = new.unwrap_or_default().into_iter().map(painter::to_rect).collect();
        let shown = screen.show(&new)?;
        if shown == Shown::Covered {
            // Which buffer is next is not known, so the next frame is drawn whole.
            window.partial = self.partial.then(|| Partial::new(BUFFERS));
        }
        Ok(shown == Shown::Yes)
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
        if let Some(window) = &mut self.window {
            // A window takes one swap chain at a time.
            (window.screen, window.partial) = (None, None);
        }
        let gpu = Gpu::new(setting("ORGANZA_SOFTWARE") == Some(true))?;
        self.partial = setting("ORGANZA_PARTIAL_REDRAW").unwrap_or(gpu.software);
        self.mask.borrow_mut().move_to(&gpu);
        self.colour.borrow_mut().move_to(&gpu);
        self.painter = Painter::new(gpu)?;
        match &mut self.window {
            Some(window) if window.size.0 > 0 && window.size.1 > 0 => window.fit(&self.painter.gpu, self.partial),
            _ => Ok(()),
        }
    }

    /// Whether the largest texture holds `width` by `height` pixels.
    fn check_size(&self, width: usize, height: usize) -> io::Result<()> {
        let largest = self.painter.gpu.largest;
        if width <= largest && height <= largest {
            return Ok(());
        }
        let message = format!("{width} by {height} is larger than the largest texture, {largest} by {largest}");
        Err(io::Error::new(io::ErrorKind::InvalidInput, message))
    }

    /// Draws the page and returns its pixels: BGRA, premultiplied, rows
    /// packed, top first. An empty size gives no bytes. A size above the
    /// largest texture is an `InvalidInput` error.
    pub fn capture(&mut self, ui: &Ui, width: usize, height: usize) -> io::Result<Vec<u8>> {
        if width == 0 || height == 0 {
            return Ok(Vec::new());
        }
        self.check_size(width, height)?;
        let answer = self.take_picture(ui, (width, height));
        self.recover(answer)
    }

    fn take_picture(&mut self, ui: &Ui, size: (usize, usize)) -> io::Result<Vec<u8>> {
        let gpu = &self.painter.gpu;
        let texture = gpu.texture(size.0, size.1, Format::Bgra, BIND_RENDER_TARGET)?;
        let view = gpu.target(&texture)?;
        let target = Target { view: &view, size, clear: self.clear, damage: None };
        self.painter.draw(ui, [&self.mask, &self.colour], &target)?;
        self.painter.gpu.read(&texture, [0, 0, size.0, size.1])
    }

    /// Draws the page into a kept texture and waits for the GPU, reading nothing back.
    pub fn draw_offscreen(&mut self, ui: &Ui, width: usize, height: usize) -> io::Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        self.check_size(width, height)?;
        let answer = self.draw_kept(ui, (width, height));
        self.recover(answer)
    }

    fn draw_kept(&mut self, ui: &Ui, size: (usize, usize)) -> io::Result<()> {
        let state = self.state();
        let kept = self.offscreen.take().filter(|o| (o.texture.width, o.texture.height) == size);
        let mut offscreen = match kept {
            Some(offscreen) => offscreen,
            None => {
                let texture = self.painter.gpu.texture(size.0, size.1, Format::Bgra, BIND_RENDER_TARGET)?;
                let view = self.painter.gpu.target(&texture)?;
                Offscreen { texture, view, partial: self.partial.then(|| Partial::new(1)) }
            }
        };
        let draw = offscreen.partial.as_mut().and_then(|partial| partial.next(ui, size, state).draw);
        let damage = partial::damage(offscreen.partial.as_ref(), draw.as_deref());
        let target = Target { view: &offscreen.view, size, clear: self.clear, damage };
        self.painter.draw(ui, [&self.mask, &self.colour], &target)?;
        self.offscreen = Some(offscreen);
        self.painter.gpu.finish()
    }

    /// `answer`, and a renderer that works for the next call when the device was lost in this one.
    fn recover<T>(&mut self, answer: io::Result<T>) -> io::Result<T> {
        if answer.is_err() && self.painter.gpu.is_lost() {
            self.start_over()?;
        }
        answer
    }
}

impl Window {
    /// Gives the buffers the size of the window, which is not zero, or makes them.
    fn fit(&mut self, gpu: &Gpu, partial: bool) -> io::Result<()> {
        match &mut self.screen {
            Some(screen) if screen.size == self.size => return Ok(()),
            Some(screen) => screen.resize(gpu, self.size)?,
            None => self.screen = Some(Screen::new(gpu, self.hwnd, self.size, partial)?),
        }
        self.partial = partial.then(|| Partial::new(BUFFERS));
        Ok(())
    }
}

#[cfg(test)]
mod tests;
