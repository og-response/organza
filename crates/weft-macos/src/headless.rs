//! An app with no window, for tests and pictures. It runs the same frames as
//! a window does, draws them on the GPU and writes PNG files. It takes no
//! key focus, sends no events and uses the in-memory clipboard.

use std::io;
use std::path::Path;
use std::time::Instant;

use weft::{El, Size, Ui, div};

use crate::coretext::CoreText;
use crate::png;
use crate::renderer::Renderer;
use crate::{App, FrameInfo, WindowOptions, frame_time};

/// Pixels across `points` at `scale`. Zero when the size gives none.
fn pixels(points: f64, scale: f64) -> usize {
    (points * scale).round() as usize
}

pub struct Headless {
    ui: Ui,
    app: Box<dyn App>,
    renderer: Renderer,
    start: Instant,
    frames: u64,
    width: usize,
    height: usize,
}

impl Headless {
    /// An app of the size in `options`, at `scale`, built as [`crate::run`]
    /// builds it. A size that gives no pixel is an `InvalidInput` error.
    pub fn new(options: &WindowOptions, scale: f64, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> io::Result<Headless> {
        let (width, height) = (pixels(options.width, scale), pixels(options.height, scale));
        if width == 0 || height == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "the size gives no pixels"));
        }
        let mut renderer = Renderer::new();
        let c = options.clear;
        renderer.clear = [c.r as f64, c.g as f64, c.b as f64, c.a as f64];
        let text = CoreText::new(&renderer);
        let root: El = div().size_full();
        let mut ui = Ui::new(Box::new(text), Size { w: options.width as f32, h: options.height as f32 }, scale as f32, root);
        let app = build(&mut ui);
        Ok(Headless { ui, app, renderer, start: Instant::now(), frames: 0, width, height })
    }

    pub fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }

    /// Runs one application frame, at the next step of 60 Hz.
    pub fn frame(&mut self) {
        self.frames += 1;
        let now = frame_time(self.start, self.frames);
        self.ui.advance_to(now);
        self.app.frame(&mut self.ui, &FrameInfo { frame: self.frames, time: now });
        self.ui.take_wake();
        self.ui.take_tick();
        self.ui.prepare();
    }

    /// Draws the current state, including changes made since the last frame,
    /// and writes it to `path` as a PNG.
    pub fn save(&mut self, path: &Path) -> io::Result<()> {
        self.ui.prepare();
        let mut pixels = self.renderer.capture(&self.ui, self.width, self.height);
        png::write(path, &mut pixels, self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Still;
    impl App for Still {}

    #[test]
    fn a_size_with_no_pixels_is_an_invalid_input_error() {
        let options = WindowOptions { width: 0., ..Default::default() };
        let err = Headless::new(&options, 2., |_| Box::new(Still)).err().expect("an error");
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        let options = WindowOptions { height: f64::NAN, ..Default::default() };
        assert!(Headless::new(&options, 2., |_| Box::new(Still)).is_err());
    }
}
