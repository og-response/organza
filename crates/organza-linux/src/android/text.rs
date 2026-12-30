//! Text on Android, which draws it into a bitmap that nobody sees. The rest is in [`organza_shell::text::drawn`].

use organza_shell::text::drawn::Drawer;
use organza_shell::text::faces::Style;

use crate::sys::java;

/// The fonts of Android, as its `Paint` has them.
pub struct Paint;

impl Drawer for Paint {
    fn font(family: Option<&str>, style: Style, size: f32) -> u32 {
        java::font(family.unwrap_or(""), style.weight.into(), style.italic, size) as u32
    }

    fn reach(font: u32) -> [f32; 2] {
        [java::reach(font as i32, false), java::reach(font as i32, true)]
    }

    fn width(font: u32, text: &str) -> f32 {
        java::width(font as i32, text)
    }

    fn picture(font: u32, text: &str, scale: f32, shift: f32, most: usize) -> Option<[i32; 4]> {
        java::bounds(java::picture(font as i32, text, scale, shift, most as i32))
    }

    fn pixels(colours: bool, to: &mut [u8]) {
        java::write_pixels(colours, to);
    }
}
