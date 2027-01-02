//! Draws the Ui's layers with Direct3D 11, into a window or a picture.
//!
//! Direct3D 11 was chosen over 12 by measurement: its driver takes less memory and starts
//! sooner, and a frame costs the CPU less. The state of a frame is one buffer per layer and one for
//! all calls, so there is little that the lower interface could save.
//!
//! What lies where:
//!
//! - `gpu`: the device, and the memory made on it.
//! - `arriving`: the thread that makes the device of a window.
//! - `pipeline`: the shaders, as bytecode of `shader.hlsl`, and the fixed states.
//! - `layers`: one buffer of instances per layer, which gets only what
//!   [`Ui::layer_changes`] says changed, and one texture per image.
//! - `calls`: the numbers of every draw call, in one buffer that is written when one of them changes.
//! - `painter`: a frame. It binds the target, clears it, and makes one draw call for each item of the plan.
//! - `blur`: what blurs the picture behind a box, in the middle of a frame.
//! - `screen`: the swap chain of a window.
//!
//! The vertex shader cuts each box to its clips, as their edges lie along the pixels: no
//! pixel is shaded to be thrown away, and a call needs no scissor of its own. Only a turned call has one.
//!
//! Loading the GPU's driver takes most of the time in which an app starts. A window's device is made on a
//! thread of its own while the window's thread goes on to its fonts and its page. The
//! atlases keep the letters until it is there, and the first frame waits for it.
//!
//! When the device is lost (the driver was replaced or reset, the GPU taken out) the renderer
//! makes all of it anew. Everything but the letters comes from the [`Ui`] again. The atlases say
//! that they are lost, and the next [`Ui::prepare`] draws the letters again.
//!
//! Three variables of the environment change how it draws. `ORGANZA_SOFTWARE=1` takes the
//! system's software rasterizer, with `ORGANZA_PARTIAL_REDRAW=0` each frame is drawn whole,
//! not only where it changed, and `ORGANZA_FRAMES_AHEAD=1` or `2` says how many frames of a
//! window may wait for the display.

mod arriving;
mod blur;
mod calls;
pub(crate) mod gpu;
mod layers;
mod painter;
mod pipeline;
mod screen;

use std::io;

use organza::{Color, Trim, Ui};
use organza_shell::damage::Px;
use organza_shell::partial::{Changes, Damage, How, Partial, Redraw};

use self::arriving::Arriving;
use self::gpu::{Format, Gpu, Texture};
use self::painter::{Painter, Target};
use self::screen::{Screen, Shown, Way, buffers};
use crate::atlas::{Atlas, Kind, SharedAtlas};
use crate::sys::com::Com;
use crate::sys::d3d::{BIND_RENDER_TARGET, ID3D11RenderTargetView, Rect};
use crate::sys::{Handle, Hwnd};

/// Draws a [`Ui`] on the GPU.
pub struct Renderer {
    painter: Arriving<Painter>,
    /// Whether the software rasterizer was asked for.
    software: bool,
    redraw: Redraw,
    clear: Color,
    mask: SharedAtlas,
    colour: SharedAtlas,
    window: Option<Window>,
    /// What [`Renderer::draw_offscreen`] draws into, kept between calls.
    offscreen: Option<Offscreen>,
}

/// The window that is drawn into.
struct Window {
    hwnd: Hwnd,
    /// The size of the window in device pixels.
    size: (u32, u32),
    /// The buffers, which the first frame makes.
    screen: Option<Screen>,
    partial: Option<Partial>,
    /// How the buffers get into the window, from the first frame on.
    way: Option<Way>,
    /// The pixels of the last frame.
    #[cfg(test)]
    last: Option<Vec<u8>>,
}

/// A kept picture.
struct Offscreen {
    texture: Texture,
    view: Com<ID3D11RenderTargetView>,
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

/// How many frames of a window may wait for the display. With one, what the user does is seen
/// soonest. A processor that draws the frames, and the desktop too, is often late with the next
/// one, and the display then shows the old one again. With two it has the next in time, and an
/// animation is seen a frame later. The first frame after a rest is not: nothing waits before it.
fn frames_ahead(software: bool) -> u32 {
    match std::env::var("ORGANZA_FRAMES_AHEAD").as_deref() {
        Ok("1") => 1,
        Ok("2") => 2,
        _ if software => 2,
        _ => 1,
    }
}

impl Renderer {
    /// A renderer with no window, that draws pictures. Each has a device of
    /// its own, so several threads may make theirs at once.
    pub fn new() -> io::Result<Renderer> {
        let (software, _) = settings();
        let gpu = Gpu::new(software)?;
        let renderer = Renderer::with(software, Arriving::here(Painter::new(gpu.clone())?));
        for atlas in [&renderer.mask, &renderer.colour] {
            atlas.borrow_mut().settle(&gpu);
        }
        Ok(renderer)
    }

    /// A renderer that draws into the window `hwnd`, which outlives it. It
    /// shows nothing before [`Renderer::resize`] says how large the window is.
    ///
    /// It does not wait for the GPU: the first [`Renderer::present`] does, and says so when there is none.
    pub(crate) fn for_window(hwnd: Hwnd) -> io::Result<Renderer> {
        let (software, _) = settings();
        // SAFETY: the device is made for one thread at a time, and has none that it is bound to. All that
        // the painter holds is of its own device, and nothing of it stays with the thread that makes it.
        let painter = unsafe { Arriving::by(move || Painter::new(Gpu::new(software)?)) }?;
        let mut renderer = Renderer::with(software, painter);
        renderer.window = Some(Window {
            hwnd,
            size: (0, 0),
            screen: None,
            partial: None,
            way: None,
            #[cfg(test)]
            last: None,
        });
        Ok(renderer)
    }

    fn with(software: bool, painter: Arriving<Painter>) -> Renderer {
        Renderer {
            painter,
            software,
            redraw: settings().1,
            clear: Color::WHITE,
            mask: Atlas::shared(Kind::Mask),
            colour: Atlas::shared(Kind::Colour),
            window: None,
            offscreen: None,
        }
    }

    /// Whether the software rasterizer draws: it was asked for, or the system gave it in place of a GPU. The
    /// latter is known once a frame waited for the device, so this does not wait for it.
    pub(crate) fn is_software(&mut self) -> bool {
        self.software || self.painter.now().is_some_and(|painter| painter.gpu.software)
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
        if let Some(window) = &mut self.window {
            window.forget();
        }
        if let Some(painter) = self.painter.now() {
            painter.trim(how == Trim::Hidden);
        }
    }

    /// The window has a new size, in device pixels. Zero when it is minimized.
    ///
    /// Call it once before the first frame, and then in the message that
    /// says the size, with a [`Renderer::present`] before that message returns:
    /// so the window is never shown with a frame of another size.
    pub(crate) fn resize(&mut self, width: u32, height: u32) -> io::Result<()> {
        let Some(window) = &mut self.window else { return Ok(()) };
        window.size = (width, height);
        // The first frame makes the buffers. After that they follow the size at once.
        match (&window.screen, self.painter.now()) {
            (Some(_), Some(painter)) if window.is_open() => {
                let answer = window.fit(&painter.gpu, self.redraw, window.way.unwrap_or(Way::Plain));
                // The next frame makes buffers of this size on another device.
                if answer.is_err() && painter.gpu.is_lost() { self.start_over() } else { answer }
            }
            _ => Ok(()),
        }
    }

    /// What the system signals when the window can take another frame: the
    /// window's loop waits for it before it runs one. `None`: do not wait. So it is before the first frame.
    ///
    /// The wait takes the signal, so wait once after each frame that
    /// [`Renderer::present`] showed. Ask for the handle every time: it is another one after the device was lost.
    pub(crate) fn frame_ready(&self) -> Option<Handle> {
        Some(self.window.as_ref()?.screen.as_ref()?.ready())
    }

    /// What the system signals once when the device is lost. The last frame may be lost with it, even
    /// one that the window took, so call [`Renderer::replace_lost`] then and draw the page again.
    /// Ask for the handle every time, as for [`Renderer::frame_ready`].
    pub(crate) fn lost(&self) -> Option<Handle> {
        self.window.as_ref()?.screen.as_ref()?.lost()
    }

    /// Makes all anew if the device is lost.
    pub(crate) fn replace_lost(&mut self) -> io::Result<()> {
        if self.painter.now().is_some_and(|painter| painter.gpu.is_lost()) { self.start_over() } else { Ok(()) }
    }

    /// Draws the page into the window and shows it. `false` when the window
    /// takes no frame now, so that the caller asks again later: nothing of it is seen, or the
    /// device was lost, and the page must be prepared again.
    pub(crate) fn present(&mut self, ui: &Ui) -> io::Result<bool> {
        let state = self.state();
        let Some(window) = self.window.as_mut().filter(|w| w.is_open()) else { return Ok(false) };
        let painter = self.painter.get()?;
        // The rasterizer stands in for a GPU: when the system has other adapters, one may be usable.
        if painter.gpu.software && window.screen.as_ref().is_some_and(|s| !s.is_current()) {
            self.start_over()?;
            return Ok(false);
        }
        let answer = window.show(painter, ui, [&self.mask, &self.colour], (self.clear, state), self.redraw);
        if answer.is_err() && painter.gpu.is_lost() {
            self.start_over()?;
            return Ok(false);
        }
        answer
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
        let gpu = Gpu::new(self.software)?;
        for atlas in [&self.mask, &self.colour] {
            atlas.borrow_mut().move_to(&gpu);
        }
        self.painter = Arriving::here(Painter::new(gpu)?);
        Ok(())
    }

    /// `answer`, and a renderer that works for the next call when the device was lost in this one.
    fn recover<T>(&mut self, answer: io::Result<T>) -> io::Result<T> {
        if answer.is_err() && self.painter.now().is_some_and(|painter| painter.gpu.is_lost()) {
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
        let painter = self.painter.get()?;
        painter.gpu.check_size(size)?;
        let texture = painter.gpu.texture(size.0, size.1, Format::Bgra, BIND_RENDER_TARGET)?;
        let view = painter.gpu.target(&texture)?;
        let target = Target { view: &view, texture: &texture, size, clear: self.clear, damage: None };
        painter.draw(ui, [&self.mask, &self.colour], &target)?;
        painter.gpu.read(&texture, [0, 0, size.0, size.1])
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
        let painter = self.painter.get()?;
        let kept = self.offscreen.take().filter(|o| (o.texture.width, o.texture.height) == size);
        let mut offscreen = match kept {
            Some(offscreen) => offscreen,
            None => {
                painter.gpu.check_size(size)?;
                let texture = painter.gpu.texture(size.0, size.1, Format::Bgra, BIND_RENDER_TARGET)?;
                let view = painter.gpu.target(&texture)?;
                Offscreen { texture, view, partial: self.redraw.follow(1, How::best(painter.gpu.software, false)) }
            }
        };
        let draw = offscreen.partial.as_mut().and_then(|partial| partial.next(ui, size, state, Some(1)).draw);
        let damage = damage(offscreen.partial.as_ref(), draw.as_deref());
        let (view, texture) = (&offscreen.view, &offscreen.texture);
        let target = Target { view, texture, size, clear: self.clear, damage };
        painter.draw(ui, [&self.mask, &self.colour], &target)?;
        self.offscreen = Some(offscreen);
        painter.gpu.finish()
    }
}

/// The `rects` to draw of the frame that `partial` was last asked about. `None`: all of it.
fn damage<'a>(partial: Option<&'a Partial>, rects: Option<&'a [Px]>) -> Option<Damage<'a>> {
    Some(partial?.damage(rects?))
}

impl Window {
    /// Whether the window has any pixels.
    fn is_open(&self) -> bool {
        self.size.0 > 0 && self.size.1 > 0
    }

    /// What the buffers hold is not known, or need not be: the next frame is drawn whole.
    fn forget(&mut self) {
        if let Some(partial) = &mut self.partial {
            partial.forget();
        }
    }

    /// How the buffers of the next frame of `ui` get into the window.
    ///
    /// The system keeps the last frame that a window got in the plain way for as long as the window lives, and shows it
    /// under whatever is composed later. So a window that began so stays so, and one whose page may have glass later
    /// begins with composed buffers.
    fn way(&self, ui: &Ui) -> Way {
        let has_glass = !ui.glass_panels().is_empty();
        let may_have_glass = ui.has_glass() && ui.dark_glass().is_some();
        match self.way {
            Some(Way::Plain) => Way::Plain,
            _ if has_glass => Way::Glass,
            None if !may_have_glass => Way::Plain,
            _ => Way::Composed,
        }
    }

    /// Gives the buffers the size of the window, which is open, or makes them.
    fn fit(&mut self, gpu: &Gpu, redraw: Redraw, way: Way) -> io::Result<()> {
        if self.way.replace(way) != Some(way) && self.screen.take().is_some() {
            // A window takes one swap chain at a time, and the last one goes once the GPU is done with it.
            gpu.finish()?;
        }
        if self.screen.as_ref().is_some_and(|screen| screen.size == self.size) {
            return Ok(());
        }
        let ahead = frames_ahead(gpu.software);
        self.partial = redraw.follow(buffers(ahead) as usize, How::best(gpu.software, true));
        match &mut self.screen {
            Some(screen) => screen.resize(self.size)?,
            None => {
                let made = |way| Screen::new(gpu, self.hwnd, self.size, self.partial.is_some(), ahead, way);
                self.screen = Some(match made(way) {
                    // A system that composes no buffers shows the page over its colour, as without glass.
                    Err(_) if way != Way::Plain => {
                        let plain = made(Way::Plain)?;
                        self.way = Some(Way::Plain);
                        plain
                    }
                    made => made?,
                });
            }
        }
        Ok(())
    }

    /// Draws the page and shows it, or answers `false` when nothing of the window is seen.
    /// `state` sums up the atlases and the colour `clear` below the page.
    fn show(
        &mut self,
        painter: &mut Painter,
        ui: &Ui,
        atlases: [&SharedAtlas; 2],
        (clear, state): (Color, [u64; 2]),
        redraw: Redraw,
    ) -> io::Result<bool> {
        self.fit(&painter.gpu, redraw, self.way(ui))?;
        let Some(screen) = &mut self.screen else { return Ok(false) };
        if !screen.is_seen()? {
            return Ok(false);
        }
        let clear = if screen.way == Way::Glass { Color::TRANSPARENT } else { clear };
        let view = screen.target(&painter.gpu)?;
        let size = (screen.size.0 as usize, screen.size.1 as usize);
        // The buffers take turns, so each holds the frame that was drawn as many frames ago as there are.
        let age = Some(screen.buffers as usize);
        let changes = self.partial.as_mut().map(|partial| partial.next(ui, size, state, age));
        let Changes { copy, draw, new } = changes.unwrap_or_default();
        screen.take_from_last(&painter.gpu, &copy)?;
        let damage = damage(self.partial.as_ref(), draw.as_deref());
        let texture = Texture::of_window(screen.buffer(0)?);
        let drawn = painter.draw(ui, atlases, &Target { view: &view, texture: &texture, size, clear, damage });
        #[cfg(test)]
        {
            // A device that is gone reads nothing. Showing the frame has to find that, as it does outside of tests.
            self.last = painter.gpu.read(&texture, [0, 0, size.0, size.1]).ok();
        }
        let new: Vec<Rect> = new.unwrap_or_default().into_iter().map(painter::to_rect).collect();
        let shown = drawn.and_then(|below| Ok(screen.show(&new, below)?));
        if !matches!(shown, Ok(Shown::Yes)) {
            self.forget();
        }
        Ok(shown? == Shown::Yes)
    }
}

#[cfg(test)]
pub(crate) mod tests;
