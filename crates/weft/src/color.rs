/// A colour in sRGB space with straight alpha, each channel in 0..=1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    /// The red channel, from 0 to 1.
    pub r: f32,
    /// The green channel, from 0 to 1.
    pub g: f32,
    /// The blue channel, from 0 to 1.
    pub b: f32,
    /// The alpha: 0 is transparent, 1 is opaque.
    pub a: f32,
}

impl Color {
    /// Fully transparent black.
    pub const TRANSPARENT: Color = Color { r: 0., g: 0., b: 0., a: 0. };
    /// Opaque black.
    pub const BLACK: Color = Color { r: 0., g: 0., b: 0., a: 1. };
    /// Opaque white.
    pub const WHITE: Color = Color { r: 1., g: 1., b: 1., a: 1. };

    /// The colour with its alpha multiplied by `factor`.
    pub fn opacity(self, factor: f32) -> Color {
        Color { a: self.a * factor, ..self }
    }

    /// Whether the colour can be seen at all: its alpha is above 0.
    pub fn is_visible(&self) -> bool {
        self.a > 0.
    }

    /// The colour a fraction `t` of the way to `to`. The channels are mixed
    /// premultiplied, as CSS does, so a colour fading in from transparent
    /// keeps its hue.
    pub fn lerp(self, to: Color, t: f32) -> Color {
        let mix = |a: f32, b: f32| a * (1. - t) + b * t;
        let a = mix(self.a, to.a);
        if a <= 0. {
            return Color { r: 0., g: 0., b: 0., a: 0. };
        }
        let channel = |x: f32, y: f32| mix(x * self.a, y * to.a) / a;
        Color {
            r: channel(self.r, to.r),
            g: channel(self.g, to.g),
            b: channel(self.b, to.b),
            a,
        }
    }

    /// Packs to RGBA8 with premultiplied alpha, the layout the shader reads.
    pub fn pack_premul(self) -> u32 {
        let q = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u32;
        let a = self.a.clamp(0., 1.);
        q(self.r * a) | q(self.g * a) << 8 | q(self.b * a) << 16 | q(a) << 24
    }
}

/// An opaque colour from `0xRRGGBB`.
pub const fn rgb(hex: u32) -> Color {
    rgba((hex << 8) | 0xff)
}

/// A colour from `0xRRGGBBAA`, with straight alpha.
pub const fn rgba(hex: u32) -> Color {
    Color {
        r: ((hex >> 24) & 0xff) as f32 / 255.,
        g: ((hex >> 16) & 0xff) as f32 / 255.,
        b: ((hex >> 8) & 0xff) as f32 / 255.,
        a: (hex & 0xff) as f32 / 255.,
    }
}

/// HSL with hue, saturation and lightness in 0..=1, as GPUI's `hsla`.
pub fn hsla(h: f32, s: f32, l: f32, a: f32) -> Color {
    if s == 0. {
        return Color { r: l, g: l, b: l, a };
    }
    let q = if l < 0.5 { l * (1. + s) } else { l + s - l * s };
    let p = 2. * l - q;
    let channel = |mut t: f32| {
        t = t.rem_euclid(1.);
        if t < 1. / 6. {
            p + (q - p) * 6. * t
        } else if t < 0.5 {
            q
        } else if t < 2. / 3. {
            p + (q - p) * (2. / 3. - t) * 6.
        } else {
            p
        }
    };
    Color { r: channel(h + 1. / 3.), g: channel(h), b: channel(h - 1. / 3.), a }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_and_hsl_agree() {
        assert_eq!(rgb(0xff0000).pack_premul(), hsla(0., 1., 0.5, 1.).pack_premul());
        let gray = hsla(0.3, 0., 0.5, 1.);
        assert_eq!((gray.r, gray.g, gray.b), (0.5, 0.5, 0.5));
    }

    #[test]
    fn a_colour_fading_in_from_transparent_keeps_its_hue() {
        let end = rgb(0x6366f1);
        let mid = Color::TRANSPARENT.lerp(end, 0.5);
        assert!((mid.r - end.r).abs() < 1e-4 && (mid.g - end.g).abs() < 1e-4 && (mid.b - end.b).abs() < 1e-4);
        assert!((mid.a - 0.5).abs() < 1e-6);
    }

    #[test]
    fn packing_premultiplies() {
        let c = Color { r: 1., g: 0.5, b: 0., a: 0.5 }.pack_premul();
        assert_eq!(c & 0xff, 128);
        assert_eq!((c >> 8) & 0xff, 64);
        assert_eq!(c >> 24, 128);
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Packing never panics, for any four finite floats, whatever their size. NaN and infinities are
    /// left out: Kani reports a NaN made by `inf * 0` as a failed check, though Rust defines it and
    /// does not panic.
    #[kani::proof]
    fn pack_premul_accepts_every_float() {
        let c = Color { r: kani::any(), g: kani::any(), b: kani::any(), a: kani::any() };
        for v in [c.r, c.g, c.b, c.a] {
            kani::assume(v.is_finite());
        }
        c.pack_premul();
    }

    /// A colour with channels and alpha in 0..=1 packs to a premultiplied pixel: no colour byte
    /// is above the alpha byte.
    #[kani::proof]
    fn pack_premul_channels_never_exceed_alpha() {
        let c = Color { r: kani::any(), g: kani::any(), b: kani::any(), a: kani::any() };
        for v in [c.r, c.g, c.b, c.a] {
            kani::assume((0. ..=1.).contains(&v));
        }
        let p = c.pack_premul();
        let alpha = p >> 24;
        for shift in [0, 8, 16] {
            assert!((p >> shift) & 0xff <= alpha);
        }
    }

    /// Every `0xRRGGBB` colour packs back to its own bytes, in the shader's order (R in the low byte).
    #[kani::proof]
    fn rgb_packs_to_its_own_bytes() {
        let hex: u32 = kani::any();
        kani::assume(hex <= 0xff_ffff);
        let p = rgb(hex).pack_premul();
        let (r, g, b) = (hex >> 16, (hex >> 8) & 0xff, hex & 0xff);
        assert_eq!(p, r | g << 8 | b << 16 | 0xff << 24);
    }
}
