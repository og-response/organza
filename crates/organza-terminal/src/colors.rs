//! The colours of a terminal.

use organza::{Color, rgb};
use organza_widgets::Theme;

use crate::line::{Ink, Look};

/// The colours of a [`Terminal`](crate::Terminal). Without your own ones it has those of [`TerminalColors::of`], which
/// follow the theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerminalColors {
    /// Text without a colour of its own.
    pub text: Color,
    /// What is behind it.
    pub background: Color,
    /// The caret.
    pub caret: Color,
    /// What is behind selected text. The text shows through it.
    pub selection: Color,
    /// The sixteen that programs ask for by number: black, red, green, yellow, blue, magenta, cyan and white, and then
    /// the brighter ones of the same names.
    pub named: [Color; 16],
}

const fn colors(hex: [u32; 16]) -> [Color; 16] {
    let mut all = [Color::TRANSPARENT; 16];
    let mut i = 0;
    while i < 16 {
        all[i] = rgb(hex[i]);
        i += 1;
    }
    all
}

/// For a light page: each one but the whites can be read on it.
const LIGHT: [Color; 16] = colors([
    0x24292f, 0xb42318, 0x1a7040, 0x855400, 0x1d56c9, 0x8a35b0, 0x0b6e78, 0x9aa1ab, //
    0x5b6470, 0xd12a1c, 0x147a3d, 0x946000, 0x2f6be4, 0xa044c8, 0x0a7a85, 0xc4c9d0,
]);
/// For a dark one: each but the blacks.
const DARK: [Color; 16] = colors([
    0x3d434c, 0xf47067, 0x57bb6c, 0xd6a531, 0x6ba6ff, 0xc792ea, 0x4ec3cf, 0xc3c9d1, //
    0x7a828e, 0xff9a90, 0x7ddb90, 0xf0c75e, 0x98c1ff, 0xdab4f7, 0x7fdce6, 0xffffff,
]);

impl TerminalColors {
    /// The colours for a terminal on a page with `theme`: dark when its surface is dark.
    pub fn of(theme: &Theme) -> TerminalColors {
        let Color { r, g, b, .. } = theme.surface;
        TerminalColors {
            text: theme.text,
            background: theme.surface,
            caret: theme.text,
            selection: theme.focus.opacity(0.3),
            named: if r + g + b < 1.5 { DARK } else { LIGHT },
        }
    }

    /// One of the 256: the sixteen, a cube with six steps of each part, and 24 greys.
    fn number(&self, n: u8) -> Color {
        let part = |step: u8| if step == 0 { 0 } else { 55 + 40 * u32::from(step) };
        match n {
            0..16 => self.named[usize::from(n)],
            16..232 => {
                let n = n - 16;
                rgb(part(n / 36) << 16 | part(n / 6 % 6) << 8 | part(n % 6))
            }
            232.. => rgb((8 + 10 * u32::from(n - 232)) * 0x01_0101),
        }
    }

    fn ink(&self, ink: Ink) -> Option<Color> {
        match ink {
            Ink::Plain => None,
            Ink::Of(n) => Some(self.number(n)),
            Ink::Rgb(r, g, b) => Some(rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))),
        }
    }

    /// The colours of a letter and of what is behind it, if that is not the page.
    pub(crate) fn of_look(&self, look: Look) -> (Color, Option<Color>) {
        let (ink, paper) = (self.ink(look.ink).unwrap_or(self.text), self.ink(look.paper));
        let (ink, paper) =
            if look.has(Look::SWAPPED) { (paper.unwrap_or(self.background), Some(ink)) } else { (ink, paper) };
        let seen = if look.has(Look::HIDDEN) {
            0.
        } else if look.has(Look::DIM) {
            0.6
        } else {
            1.
        };
        (ink.opacity(seen), paper)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How much two colours differ in light, as WCAG counts it.
    fn contrast(a: Color, b: Color) -> f32 {
        let part = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        let light = |c: Color| 0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b);
        let (a, b) = (light(a) + 0.05, light(b) + 0.05);
        if a > b { a / b } else { b / a }
    }

    #[test]
    fn named_colours_can_be_read_on_the_page() {
        for (theme, skip) in [(Theme::light(), [7, 15]), (Theme::dark(), [0, 8])] {
            let colors = TerminalColors::of(&theme);
            for (i, &c) in colors.named.iter().enumerate().filter(|(i, _)| !skip.contains(i)) {
                let is = contrast(c, colors.background);
                assert!(is >= 4.5, "{i} has {is}");
            }
        }
    }

    #[test]
    fn the_256_are_the_sixteen_a_cube_and_greys() {
        let colors = TerminalColors::of(&Theme::dark());
        assert_eq!(colors.number(9), colors.named[9]);
        assert_eq!((colors.number(16), colors.number(231)), (rgb(0), rgb(0xffffff)));
        assert_eq!((colors.number(196), colors.number(110)), (rgb(0xff0000), rgb(0x87afd7)));
        assert_eq!((colors.number(232), colors.number(255)), (rgb(0x080808), rgb(0xeeeeee)));
    }

    #[test]
    fn swapped_letters_have_the_colour_of_the_page() {
        let colors = TerminalColors::of(&Theme::dark());
        let mut look = Look { ink: Ink::Of(1), ..Look::default() };
        assert_eq!(colors.of_look(look), (colors.named[1], None));
        look.set(Look::SWAPPED, true);
        assert_eq!(colors.of_look(look), (colors.background, Some(colors.named[1])));
        look.set(Look::HIDDEN, true);
        assert_eq!(colors.of_look(look).0.a, 0.);
    }
}
