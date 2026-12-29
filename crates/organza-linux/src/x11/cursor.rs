//! The shape of the pointer: pictures of the user's theme, which the extension RENDER makes pointers of.

use std::io;

use organza::hash::FastMap;

use super::Wire;
use super::wire::{Extension, Request, u8_at, u16_at, u32_at};
use crate::cursors::{self, Picture, Theme};
use crate::window::Shape;

const CREATE_PIXMAP: u8 = 53;
const FREE_PIXMAP: u8 = 54;
const CREATE_GC: u8 = 55;
const FREE_GC: u8 = 60;
const PUT_IMAGE: u8 = 72;

/// The pointers that were made, by the names of their shapes.
pub struct Cursors {
    /// The extension, and its number for pixels with alpha.
    render: Option<(Extension, u32)>,
    theme: Theme,
    made: FastMap<&'static str, u32>,
}

/// The number of the format of 32 bits with alpha in the highest, in the answer about formats.
fn format_with_alpha(answer: &[u8]) -> Option<u32> {
    const DIRECT: u8 = 1;
    let formats = answer.get(32..)?.as_chunks::<28>().0.iter().take(u32_at(answer, 8) as usize);
    let masks = |format: &[u8]| [8, 10, 12, 14, 16, 18, 20, 22].map(|at| u16_at(format, at));
    let wanted = [16, 0xff, 8, 0xff, 0, 0xff, 24, 0xff];
    let fits = |format: &&[u8; 28]| {
        u8_at(*format, 4) == DIRECT && u8_at(*format, 5) == 32 && masks(format.as_slice()) == wanted
    };
    formats.into_iter().find(fits).map(|format| u32_at(format, 0))
}

impl Cursors {
    pub fn new(wire: &mut Wire) -> io::Result<Cursors> {
        const QUERY_VERSION: u8 = 0;
        const QUERY_FORMATS: u8 = 1;
        let mut render = None;
        if let Some(own) = wire.extension("RENDER")? {
            wire.ask(Request::new(own.major, QUERY_VERSION).u32(0).u32(11))?;
            let formats = wire.ask(Request::new(own.major, QUERY_FORMATS))?;
            render = formats.as_deref().and_then(format_with_alpha).map(|format| (own, format));
        }
        Ok(Cursors { render, theme: Theme::of_the_user(), made: FastMap::default() })
    }

    /// The pointer of `shape`, for a window whose points have `scale` pixels. Zero is that of the window around it.
    pub fn number(&mut self, wire: &mut Wire, shape: Shape, scale: f64) -> u32 {
        let name = cursors::name(shape);
        if let Some(&made) = self.made.get(name) {
            return made;
        }
        let picture = self.theme.picture(shape, scale.round().max(1.) as u32);
        let made = picture.and_then(|picture| self.make(wire, &picture)).unwrap_or(0);
        self.made.insert(name, made);
        made
    }

    /// Forgets the pointers: a window of another scale needs others. The server keeps those that are shown.
    pub fn forget(&mut self, wire: &mut Wire) {
        const FREE_CURSOR: u8 = 95;
        for (_, cursor) in self.made.drain().filter(|made| made.1 != 0) {
            wire.send(Request::new(FREE_CURSOR, 0).u32(cursor));
        }
    }

    fn make(&self, wire: &mut Wire, picture: &Picture) -> Option<u32> {
        const CREATE_PICTURE: u8 = 4;
        const FREE_PICTURE: u8 = 7;
        const CREATE_CURSOR: u8 = 27;
        const WHOLE_PIXELS: u8 = 2;
        const DEPTH: u8 = 32;
        let (render, format) = self.render?;
        let side = |side: u32| u16::try_from(side).ok();
        let (width, height) = (side(picture.size.0)?, side(picture.size.1)?);
        // The numbers of a pixel are in the order of this computer.
        let pixels: Vec<u8> =
            picture.pixels.as_chunks().0.iter().flat_map(|&pixel| u32::from_le_bytes(pixel).to_ne_bytes()).collect();
        if pixels.len() + 64 > wire.setup.longest {
            return None;
        }
        let [pixmap, gc, source, cursor] = [(); 4].map(|()| wire.new_id());
        wire.send(Request::new(CREATE_PIXMAP, DEPTH).u32(pixmap).u32(wire.setup.root).u16(width).u16(height));
        wire.send(Request::new(CREATE_GC, 0).u32(gc).u32(pixmap).u32(0));
        let put = Request::new(PUT_IMAGE, WHOLE_PIXELS).u32(pixmap).u32(gc).u16(width).u16(height);
        wire.send(put.i16(0).i16(0).u8(0).u8(DEPTH).u16(0).bytes(&pixels));
        wire.send(Request::new(render.major, CREATE_PICTURE).u32(source).u32(pixmap).u32(format).u32(0));
        let (x, y) = (side(picture.point.0)?, side(picture.point.1)?);
        wire.send(Request::new(render.major, CREATE_CURSOR).u32(cursor).u32(source).u16(x).u16(y));
        wire.send(Request::new(render.major, FREE_PICTURE).u32(source));
        wire.send(Request::new(FREE_GC, 0).u32(gc));
        wire.send(Request::new(FREE_PIXMAP, 0).u32(pixmap));
        Some(cursor)
    }
}
