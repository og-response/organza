//! Draws the Ui's layers with Vulkan, into a window or a picture.
//!
//! What lies where:
//!
//! - `gpu`: the device, the memory made on it, and the commands given to it.
//! - `ranges`: which parts of a piece of memory are free.
//! - `pipeline`: the shaders, as SPIR-V of `shader.wgsl`, and the fixed states.
//! - `layers`: the instances of every layer, in one buffer that the CPU writes in place. It
//!   gets only what [`Ui::layer_changes`] says changed.
//! - `pictures`: the textures of the atlases and the images.
//! - `blur`: what blurs the picture behind a box, between two passes of the frame.
//! - `screen`: the pictures that a window shows in turn.
//! - `painter`: a frame. It copies what is new, begins a pass, and makes one draw call for each item of the plan.
//!
//! One frame is under way at a time: the next one waits until the GPU has drawn the last. So the
//! CPU may write where the GPU has read, there is no second copy of anything, and an input is
//! never more than one frame old when it is shown. The window says when it can take the next
//! frame (`organza-linux` asks the system), so a present never waits for the display.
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
//! system's software rasterizer, and with `ORGANZA_PARTIAL_REDRAW=0` each frame is drawn whole,
//! not only where it changed.
//!
//! It is compiled on Windows too, where the tests compare it with the renderer of `organza-windows`.

mod blur;
mod gpu;
mod painter;
mod pictures;
mod pipeline;
mod screen;

use std::io;

use organza::{Color, Trim, Ui};
use organza_shell::atlas::{Atlas, Kind, SharedAtlas};
use organza_shell::partial::{How, Partial, Redraw};

use self::gpu::{Format, Gpu, Order};
use self::painter::{Painter, Picture, Sheet, Target};
use self::screen::Screen;
use crate::sys::vulkan::Window;

/// Draws a [`Ui`] on the GPU.
pub struct Renderer {
    /// What [`Renderer::draw_offscreen`] draws into, kept between calls.
    offscreen: Option<Offscreen>,
    /// The pictures of the window, from the first frame on.
    screen: Option<Screen>,
    window: Option<Shown>,
    painter: Painter,
    /// Whether the software rasterizer was asked for.
    software: bool,
    redraw: Redraw,
    clear: Color,
    mask: SharedAtlas,
    colour: SharedAtlas,
}

/// The window that the pages are shown in.
struct Shown {
    window: Window,
    size: (u32, u32),
    /// What follows the frames of its pictures.
    partial: Option<Partial>,
}

/// A kept picture.
struct Offscreen {
    sheet: Sheet,
    partial: Option<Partial>,
}

/// Whether the software rasterizer is asked for, and what is drawn of a frame. Tests run
/// alike on every machine: each says both itself.
fn settings() -> (bool, Redraw) {
    #[cfg(test)]
    return tests::SETTINGS.get();
    #[cfg(not(test))]
    {
        let is = |name: &str, value: &str| std::env::var(name).is_ok_and(|set| set == value);
        let redraw = if is("ORGANZA_PARTIAL_REDRAW", "0") { Redraw::Whole } else { Redraw::Changes(None) };
        (is("ORGANZA_SOFTWARE", "1"), redraw)
    }
}

impl Renderer {
    /// A renderer with no window, that draws pictures. Each has a device of
    /// its own, so several threads may make theirs at once.
    pub fn new() -> io::Result<Renderer> {
        Renderer::make(None, (Atlas::shared(Kind::Mask), Atlas::shared(Kind::Colour)))
    }

    /// A renderer that draws into `window`, which has no size before [`Renderer::resize`].
    ///
    /// # Safety
    ///
    /// The window outlives the renderer, and nothing else draws into it.
    #[cfg_attr(not(target_os = "linux"), cfg_attr(not(test), expect(dead_code, reason = "Linux has such windows")))]
    pub(crate) unsafe fn for_window(window: Window) -> io::Result<Renderer> {
        Renderer::make(Some(window), (Atlas::shared(Kind::Mask), Atlas::shared(Kind::Colour)))
    }

    /// As [`Renderer::for_window`], with atlases that another renderer had. They say that they are lost, and the next
    /// [`Ui::prepare`] draws the letters again.
    ///
    /// # Safety
    ///
    /// As for [`Renderer::for_window`].
    #[cfg(target_os = "android")]
    pub(crate) unsafe fn for_next_window(window: Window, atlases: (SharedAtlas, SharedAtlas)) -> io::Result<Renderer> {
        atlases.0.borrow_mut().lose();
        atlases.1.borrow_mut().lose();
        Renderer::make(Some(window), atlases)
    }

    fn make(window: Option<Window>, (mask, colour): (SharedAtlas, SharedAtlas)) -> io::Result<Renderer> {
        let (software, redraw) = settings();
        Ok(Renderer {
            offscreen: None,
            screen: None,
            painter: painter(software, window.as_ref())?,
            window: window.map(|window| Shown { window, size: (0, 0), partial: None }),
            software,
            redraw,
            clear: Color::WHITE,
            mask,
            colour,
        })
    }

    /// The atlases of letters and of emoji, which the text system writes.
    #[cfg(not(target_os = "android"))]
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
        // The next frame is drawn whole.
        if let Some(partial) = self.window.as_mut().and_then(|window| window.partial.as_mut()) {
            partial.forget();
        }
        self.painter.trim(how == Trim::Hidden);
    }

    /// What the pixels come from besides the plan and its layers.
    fn state(&self) -> [u64; 2] {
        let (mask, colour) = (self.mask.borrow().generation(), self.colour.borrow().generation());
        let clear = [self.clear.r, self.clear.g, self.clear.b, self.clear.a];
        let clear = clear.iter().fold(0, |all: u64, c| all.rotate_left(16) ^ u64::from(c.to_bits()));
        [mask ^ colour.rotate_left(32), clear]
    }

    /// Gives the pictures of the window another size, in device pixels. `false` when they have it already.
    #[cfg_attr(all(windows, not(test)), expect(dead_code, reason = "the windows are those of Linux"))]
    pub(crate) fn resize(&mut self, width: u32, height: u32) -> bool {
        let size = (width, height);
        self.window.as_mut().is_some_and(|window| std::mem::replace(&mut window.size, size) != size)
    }

    /// Draws the page into the window and shows it. `false` when the window
    /// takes no frame now, so that the caller asks again later: it has no size, its last frame is
    /// not shown yet, or the device was lost, and the page must be prepared again.
    #[cfg_attr(all(windows, not(test)), expect(dead_code, reason = "the windows are those of Linux"))]
    pub(crate) fn present(&mut self, ui: &Ui) -> io::Result<bool> {
        let answer = self.show(ui);
        if answer.is_err() && self.painter.gpu.is_lost() {
            self.start_over()?;
            return Ok(false);
        }
        answer
    }

    fn show(&mut self, ui: &Ui) -> io::Result<bool> {
        let state = self.state();
        let Some(size) = self.window.as_ref().map(|window| window.size) else { return Ok(false) };
        if size.0 == 0 || size.1 == 0 {
            return Ok(false);
        }
        // The last frame is drawn before the next picture is asked for: only then is its order free again.
        self.painter.gpu.finish()?;
        if self.screen.as_ref().is_none_or(|screen| !screen.fits(size)) {
            let old = self.screen.take();
            let screen = Screen::new(&self.painter.gpu, self.painter.format, size, old)?;
            let partial = self.redraw.follow(screen.pictures(), self.how());
            self.window.as_mut().expect("the window of the screen").partial = partial;
            self.screen = Some(screen);
        }
        let screen = self.screen.as_mut().expect("the screen made above");
        let Some(taken) = screen.take()? else { return Ok(false) };
        let partial = &mut self.window.as_mut().expect("the window of the screen").partial;
        let size = screen.size();
        let changes = partial.as_mut().map(|partial| partial.next(ui, size, state, taken.age));
        let damage = match (partial.as_ref(), changes.as_ref().and_then(|changes| changes.draw.as_ref())) {
            (Some(partial), Some(rects)) => Some(partial.damage(rects)),
            _ => None,
        };
        let order = Order { after: Some(taken.after), before: Some(taken.before) };
        let (framebuffer, image) = (taken.framebuffer, taken.image);
        let picture = Picture::Shown { framebuffer, image, passes: screen.passes(), size, order };
        let target = Target { picture, clear: self.clear, damage };
        self.painter.draw(ui, [&self.mask, &self.colour], &target)?;
        screen.show(taken.index)?;
        Ok(true)
    }

    /// Makes the device and all that was on it anew. The letters are drawn
    /// again by the next [`Ui::prepare`], as the atlases say that they are lost.
    fn start_over(&mut self) -> io::Result<()> {
        (self.offscreen, self.screen) = (None, None);
        for atlas in [&self.mask, &self.colour] {
            atlas.borrow_mut().lose();
        }
        self.painter = painter(self.software, self.window.as_ref().map(|shown| &shown.window))?;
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
        let target = Target { picture: Picture::Sheet(&sheet), clear: self.clear, damage: None };
        self.painter.draw(ui, [&self.mask, &self.colour], &target)?;
        let mut pixels = self.painter.gpu.read(&sheet.texture, [0, 0, size.0, size.1])?;
        if self.painter.format == Format::Rgba {
            pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
        }
        Ok(pixels)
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
        let age = kept.is_some().then_some(1);
        let mut offscreen = match kept {
            Some(offscreen) => offscreen,
            None => Offscreen { sheet: self.painter.sheet(size)?, partial: self.redraw.follow(1, self.how()) },
        };
        let draw = offscreen.partial.as_mut().and_then(|partial| partial.next(ui, size, state, age).draw);
        let damage = match (&offscreen.partial, &draw) {
            (Some(partial), Some(rects)) => Some(partial.damage(rects)),
            _ => None,
        };
        let target = Target { picture: Picture::Sheet(&offscreen.sheet), clear: self.clear, damage };
        self.painter.draw(ui, [&self.mask, &self.colour], &target)?;
        self.painter.gpu.finish()?;
        self.offscreen = Some(offscreen);
        Ok(())
    }

    /// How changes are drawn. A picture that was shown is the system's, and is not read.
    fn how(&self) -> How {
        How::best(self.painter.gpu.is_software(), false)
    }
}

/// What draws into `window`, in a format that it takes, or into pictures alone.
fn painter(software: bool, window: Option<&Window>) -> io::Result<Painter> {
    let Some(window) = window else { return Painter::new(Gpu::new(software)?, Format::Bgra) };
    // SAFETY: the caller of `for_window` vouches for the window, and what an old device showed in it is gone.
    let gpu = unsafe { Gpu::for_window(software, window) }?;
    let format = screen::format(&gpu)?;
    Painter::new(gpu, format)
}

#[cfg(test)]
mod tests;
