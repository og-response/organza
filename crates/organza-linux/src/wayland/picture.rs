//! What is shown from memory instead of by the GPU: the pointer, for a compositor that draws none by itself, and the
//! icon of the window.

use std::os::fd::AsFd;
use std::rc::Rc;

use organza::WindowIcon;

use super::protocol as p;
use super::{Arg, Globals, Proxy, Said};
use crate::cursors::{self, Theme};
use crate::sys::memory;
use crate::window::Shape;

/// The number of a shape in `wp_cursor_shape_device_v1`, whose shapes are those of CSS in another order.
pub(super) fn number_of(shape: Shape) -> u32 {
    match cursors::name(shape) {
        "context-menu" => 2,
        "help" => 3,
        "pointer" => 4,
        "progress" => 5,
        "wait" => 6,
        "crosshair" => 8,
        "text" => 9,
        "vertical-text" => 10,
        "alias" => 11,
        "copy" => 12,
        "move" => 13,
        "not-allowed" => 15,
        "grab" => 16,
        "grabbing" => 17,
        "e-resize" => 18,
        "n-resize" => 19,
        "ne-resize" => 20,
        "nw-resize" => 21,
        "s-resize" => 22,
        "se-resize" => 23,
        "sw-resize" => 24,
        "w-resize" => 25,
        "ew-resize" => 26,
        "ns-resize" => 27,
        "nesw-resize" => 28,
        "nwse-resize" => 29,
        "col-resize" => 30,
        "row-resize" => 31,
        "zoom-in" => 33,
        "zoom-out" => 34,
        _ => 1,
    }
}

pub(super) struct Pictures {
    shm: Option<Proxy>,
    /// The surface that the pointer is drawn on.
    pointer: Rc<Proxy>,
    theme: Option<Theme>,
    /// The pictures that the compositor may still read.
    shown: Vec<Proxy>,
}

impl Pictures {
    pub fn new(globals: &Globals, compositor: &Proxy) -> Pictures {
        let pointer = Rc::new(compositor.make(p::compositor::CREATE_SURFACE, &[Arg::New]));
        Pictures { shm: globals.one(&p::SHM), pointer, theme: None, shown: Vec::new() }
    }

    /// A picture that the compositor reads: BGRA whose colours are multiplied by their alpha.
    fn buffer(&self, (width, height): (u32, u32), pixels: &[u8]) -> Option<Proxy> {
        /// Of `wl_shm`: 32 bits a pixel, the alpha in the highest.
        const ARGB: u32 = 0;
        let (width, height) = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
        let length = i32::try_from(pixels.len()).ok().filter(|&length| length > 0)?;
        let file = memory::shared(pixels).ok()?;
        let pool = self.shm.as_ref()?.make(p::shm::CREATE_POOL, &[Arg::New, Arg::File(file.as_fd()), Arg::Int(length)]);
        let sides = [Arg::New, Arg::Int(0), Arg::Int(width), Arg::Int(height), Arg::Int(width * 4), Arg::Uint(ARGB)];
        let buffer = pool.make(p::shm_pool::CREATE_BUFFER, &sides);
        // The picture holds the memory.
        pool.end(p::shm_pool::DESTROY);
        Some(buffer)
    }

    /// Attaches a picture to `surface`, whose next commit shows it.
    pub fn show(&mut self, surface: &Proxy, size: (u32, u32), pixels: &[u8]) {
        let Some(buffer) = self.buffer(size, pixels) else { return };
        surface.send(p::surface::ATTACH, &[Arg::Object(&buffer), Arg::Int(0), Arg::Int(0)]);
        surface.send(p::surface::DAMAGE, &[Arg::Int(0), Arg::Int(0), Arg::Int(i32::MAX), Arg::Int(i32::MAX)]);
        self.shown.push(buffer);
    }

    /// Gives a picture back that the compositor has read.
    pub fn hear(&mut self, said: &Said) {
        if let Some(at) = self.shown.iter().position(|buffer| buffer.id() == said.from) {
            self.shown.swap_remove(at).end(p::buffer::DESTROY);
        }
    }

    /// Draws `shape` where the pointer is. `serial` is the number of the event that brought it to the window.
    pub fn show_shape(&mut self, pointer: &Proxy, serial: u32, shape: Shape, scale: f64) {
        // Its surface has a whole scale.
        let scale = if self.pointer.version() >= 3 { scale.ceil().max(1.) as u32 } else { 1 };
        let theme = self.theme.get_or_insert_with(Theme::of_the_user);
        let Some(picture) = theme.picture(shape, scale) else { return };
        // A side that the scale does not divide is refused.
        let picture = picture.with_sides_of(scale);
        self.show(&self.pointer.clone(), picture.size, &picture.pixels);
        let surface = &self.pointer;
        if surface.version() >= 3 {
            surface.send(p::surface::SET_BUFFER_SCALE, &[Arg::Int(scale as i32)]);
        }
        surface.send(p::surface::COMMIT, &[]);
        let [x, y] = [picture.point.0, picture.point.1].map(|side| Arg::Int((side / scale) as i32));
        pointer.send(p::pointer::SET_CURSOR, &[Arg::Uint(serial), Arg::Object(surface), x, y]);
    }

    /// Gives the window its icon, if the compositor shows icons that programs bring.
    pub fn show_icon(&mut self, globals: &Globals, window: &Proxy, icon: &WindowIcon) {
        let Some(manager) = globals.one(&p::TOPLEVEL_ICON_MANAGER) else { return };
        // It has to be a square.
        let (width, height) = icon.size();
        let side = width.max(height) as usize;
        let mut pixels = vec![0; side * side * 4];
        let (left, top) = ((side - width as usize) / 2, (side - height as usize) / 2);
        for (y, row) in icon.rgba().chunks_exact(width as usize * 4).enumerate() {
            let at = ((top + y) * side + left) * 4;
            cursors::premultiplied(row, &mut pixels[at..at + row.len()]);
        }
        let Some(buffer) = self.buffer((side as u32, side as u32), &pixels) else { return };
        let shown = manager.make(p::toplevel_icon_manager::CREATE_ICON, &[Arg::New]);
        shown.send(p::toplevel_icon::ADD_BUFFER, &[Arg::Object(&buffer), Arg::Int(1)]);
        manager.send(p::toplevel_icon_manager::SET_ICON, &[Arg::Object(window), Arg::Object(&shown)]);
        shown.end(p::toplevel_icon::DESTROY);
        // It may not go before the window does.
        self.shown.push(buffer);
    }
}
