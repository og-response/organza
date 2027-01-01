//! Tiles with an icon that stand for a kind of thing, such as the categories of a budget, and the light of a page.

use organza::{Color, El, IconId, Shadow, div, icon, point, rgb};

use crate::Theme;
use crate::button::light;

/// The shares of a tile's side that are its corner radius and its icon.
const ROUND: f32 = 0.32;
const SIGN: f32 = 0.56;
/// How far the hue turns from the foot of a tile to its top, in degrees.
const TURN: f32 = 8.;
/// The contrast that a sign needs with what it is on.
const CLEAR: f32 = 3.;

/// How far the light of a page reaches down, and how strong it is at the top, by day and by night.
const REACH: f32 = 440.;
const POWER: [f32; 2] = [0.26, 0.34];

/// A colour by its hue in degrees, its saturation and its brightness.
#[derive(Clone, Copy)]
struct Hsb {
    h: f32,
    s: f32,
    b: f32,
}

impl Hsb {
    fn of(color: Color) -> Hsb {
        let Color { r, g, b, .. } = color;
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        let range = high - low;
        let sector = match () {
            _ if range <= 0. => 0.,
            _ if high == r => (g - b) / range,
            _ if high == g => (b - r) / range + 2.,
            _ => (r - g) / range + 4.,
        };
        Hsb { h: (sector * 60.).rem_euclid(360.), s: if high > 0. { range / high } else { 0. }, b: high }
    }

    fn color(self) -> Color {
        let part = |n: f32| {
            let k = (n + self.h / 60.) % 6.;
            self.b * (1. - self.s * k.min(4. - k).clamp(0., 1.))
        };
        Color { r: part(5.), g: part(3.), b: part(1.), a: 1. }
    }

    /// The hue turned towards the nearest one of `ends`, by `TURN` at most. A grey has none to turn.
    fn turned(self, ends: [f32; 3]) -> f32 {
        if self.s <= 0.15 {
            return self.h;
        }
        let ways = ends.map(|end| (end - self.h + 180.).rem_euclid(360.) - 180.);
        let way = ways.into_iter().min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.);
        (self.h + way.clamp(-TURN, TURN)).rem_euclid(360.)
    }
}

/// The colours at the top and at the foot of a tile in `color`: lighter and towards yellow, cyan or magenta above, deeper
/// and towards red, green or blue below.
fn gloss(color: Color) -> [Color; 2] {
    let base = Hsb::of(color);
    let top = Hsb { h: base.turned([60., 180., 300.]), s: base.s * 0.76, b: (base.b * 1.05 + 0.08).min(1.) };
    let foot = Hsb { h: base.turned([0., 120., 240.]), s: (base.s * 1.15).min(1.), b: base.b * 0.92 };
    [top.color(), foot.color()]
}

fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (light(a) + 0.05, light(b) + 0.05);
    a.max(b) / a.min(b)
}

/// `color` as the ink of a sign on `ground`, made lighter or darker until it is clear there.
fn sign_ink(color: Color, ground: Color) -> Color {
    let is_dark = light(ground) < 0.5;
    let mut ink = Hsb::of(gloss(color)[usize::from(!is_dark)]);
    for _ in 0..30 {
        if contrast(ink.color(), ground) >= CLEAR {
            break;
        }
        match () {
            _ if !is_dark => ink.b *= 0.95,
            _ if ink.b < 1. => ink.b = (ink.b + 0.05).min(1.),
            _ => ink.s *= 0.9,
        }
    }
    ink.color()
}

impl Theme {
    /// A glossy tile in `color` with `picture` on it, `side` px wide and high: for a category, an account or an app in a
    /// list, where the colour is what the eye finds it by. The gloss is made from the one colour: lighter at the top,
    /// deeper at the foot, and a line of light along the upper edge. Among tiles to choose from, give only the chosen one
    /// this look and the others that of [`Theme::quiet_tile`]. A screen reader does not mention it, as the name stands
    /// beside it: chain an `access_label` where it does not.
    pub fn gloss_tile(&self, picture: IconId, color: Color, side: f32) -> El {
        let [top, foot] = gloss(color);
        let ink = if light(color) > 0.7 { rgb(0x0b0b0f) } else { Color::WHITE };
        tile(picture, ink, side).bg_gradient(180., top, foot).shadows([
            Shadow::new(Color::WHITE.opacity(0.5), point(0., 1.), 1., 0.).inset(),
            Shadow::new(Color::BLACK.opacity(0.1), point(0., -1.), 3., 0.).inset(),
        ])
    }

    /// A tile as [`Theme::gloss_tile`] makes it, without the gloss: the icon in `color` on a neutral fill. The colour
    /// gets darker or lighter until the icon can be seen well. For those tiles of a choice that are not chosen.
    pub fn quiet_tile(&self, picture: IconId, color: Color, side: f32) -> El {
        tile(picture, sign_ink(color, self.pressed), side).bg(self.pressed)
    }

    /// A light in `color` that falls from the top of a page and is gone before its middle, in the colour of what the page
    /// is about: the accent of the theme, or that of the category which is open. Put it first in a page that is
    /// `relative`, so that all else lies over it. It does not move, takes no presses, and a screen reader does not
    /// mention it.
    ///
    /// ```
    /// use organza::{El, div};
    /// use organza_widgets::Theme;
    ///
    /// fn page(theme: &Theme) -> El {
    ///     let light = theme.ambient_light(theme.accent);
    ///     div().relative().size_full().bg(theme.background).child(light).child(div().relative().child("€1,747.12"))
    /// }
    /// ```
    pub fn ambient_light(&self, color: Color) -> El {
        let power = POWER[usize::from(light(self.background) < 0.5)];
        // The light is the shadow of a box above the page: it fades as evenly on a wide page as on a narrow one, which the
        // round glow of a canvas would not. The shadow of this blur is at half its strength at its edge.
        let (high, above, edge) = (600., 100., REACH * 0.4);
        let source = div().absolute().top(-high - above).left(-REACH / 2.).right(-REACH / 2.).h(high).shadow(
            color.opacity(power),
            point(0., above + edge),
            REACH / 2.,
            0.,
        );
        div()
            .access_hidden()
            .ignore_pointer()
            .absolute()
            .top(0.)
            .left(0.)
            .right(0.)
            .h(REACH)
            .overflow_hidden()
            .child(source)
    }

    /// A bar that floats over the foot of a page, with the few things that the page is used for: a row with round ends
    /// that blurs what is under it. Chain `child` for each, such as a [`Theme::icon_button`]. Place it yourself, such as
    /// with `absolute` and `bottom`.
    pub fn floating_bar(&self) -> El {
        let (fill, edge) = (self.surface.opacity(0.72), self.text.opacity(0.08));
        let shade = if light(self.background) < 0.5 { 0.5 } else { 0.14 };
        div()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(8.)
            .p(8.)
            .rounded_full()
            .bg(fill)
            .border(1.)
            .border_color(edge)
            .backdrop_blur(24.)
            .shadow(Color::BLACK.opacity(shade), point(0., 12.), 40., 0.)
    }
}

/// The box of a tile with its icon.
fn tile(picture: IconId, ink: Color, side: f32) -> El {
    div()
        .access_hidden()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(side)
        .rounded(side * ROUND)
        .child(icon(picture).size(side * SIGN).text_color(ink))
}

#[cfg(test)]
mod tests {
    use organza::{Color, Event, div, point, rgb};

    use super::{CLEAR, Hsb, contrast, gloss, sign_ink};
    use crate::button::light;
    use crate::test_support::*;
    use crate::{Rolyn, Theme};

    fn colors() -> impl Iterator<Item = Color> {
        (0..512_u32).map(|i| [i >> 6, i >> 3 & 7, i & 7].map(|part| (part * 36) as f32 / 255.)).map(|[r, g, b]| Color {
            r,
            g,
            b,
            a: 1.,
        })
    }

    #[test]
    fn a_colour_comes_back_from_its_hue() {
        for color in colors() {
            let back = Hsb::of(color).color();
            let off = (back.r - color.r).abs().max((back.g - color.g).abs()).max((back.b - color.b).abs());
            assert!(off < 1e-4, "{color:?} became {back:?}");
        }
    }

    #[test]
    fn a_tile_is_lighter_at_its_top_in_every_colour() {
        for color in colors() {
            let [top, foot] = gloss(color);
            assert!(light(top) > light(foot), "{color:?}: {top:?} {foot:?}");
        }
        let [top, foot] = gloss(rgb(0x808080));
        assert!(top.r == top.b && foot.r == foot.b, "a grey stays grey");
    }

    #[test]
    fn the_sign_of_a_quiet_tile_is_clear_in_every_colour_and_theme() {
        for theme in [Theme::light(), Theme::dark(), Rolyn::default().light(), Rolyn::default().dark()] {
            for color in colors() {
                let ink = sign_ink(color, theme.pressed);
                assert!(contrast(ink, theme.pressed) >= CLEAR, "{color:?} became {ink:?}");
            }
        }
    }

    #[test]
    fn the_light_of_a_page_takes_no_press_and_ends_before_the_page() {
        let theme = Theme::light();
        let button = theme.button("Save").w(100.);
        let page = div().relative().size_full().child(div().child(button)).child(theme.ambient_light(theme.accent));
        let mut ui = ui_with(page);
        let (button, light) = (child(&ui, child(&ui, widget(&ui), 0), 0), child(&ui, widget(&ui), 1));
        ui.dispatch(Event::MouseDown { pos: point(20., 20.) });
        ui.dispatch(Event::MouseUp { pos: point(20., 20.) });
        assert_eq!(ui.focused(), Some(button), "the press went through the light");
        assert_eq!(ui.bounds(light).map(|b| (b.x, b.y, b.w, b.h)), Some((0., 0., 400., 440.)));
        assert_eq!(ui.access_tree().len(), 1);
    }
}
