//! Text in a browser, which draws it into a canvas that nobody sees. The rest is in [`organza_shell::text::drawn`].

use organza_shell::text::drawn::Drawer;
use organza_shell::text::faces::Style;

use crate::sys;

/// The fonts of the browser, as CSS names them.
pub struct Browser;

impl Drawer for Browser {
    fn font(family: Option<&str>, style: Style, size: f32) -> u32 {
        let slant = if style.italic { "italic " } else { "" };
        sys::font(&format!("{slant}{} {size}px {}", style.weight, families(family)))
    }

    fn reach(font: u32) -> [f32; 2] {
        sys::reach(font)
    }

    fn width(font: u32, text: &str) -> f32 {
        sys::width(font, text)
    }

    fn picture(font: u32, text: &str, scale: f32, shift: f32, most: usize) -> Option<[i32; 4]> {
        sys::picture(font, text, scale, shift, most)
    }

    fn pixels(colours: bool, to: &mut [u8]) {
        sys::pixels(colours, to);
    }
}

/// The families for a font asked for by `name`, in the words of CSS.
fn families(name: Option<&str>) -> String {
    let Some(name) = name else { return "system-ui, sans-serif".into() };
    let quoted: String = name.chars().filter(|c| !matches!(c, '"' | '\\') && !c.is_control()).collect();
    let lower = name.to_lowercase();
    let is_mono = ["mono", "menlo", "consolas", "courier", "code"].iter().any(|part| lower.contains(part));
    let others = if is_mono { "ui-monospace, monospace" } else { "system-ui, sans-serif" };
    format!("\"{quoted}\", {others}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_family_is_quoted_and_has_others_behind_it() {
        assert_eq!(families(None), "system-ui, sans-serif");
        assert_eq!(families(Some("Inter\"; x")), "\"Inter; x\", system-ui, sans-serif");
        assert_eq!(families(Some("SF Mono")), "\"SF Mono\", ui-monospace, monospace");
    }
}
