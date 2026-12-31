//! Texts whose letters are drawn one by one, each as the app says: moved, scaled, faded, blurred, in other
//! colours, or as another letter. The text stays one node, shaped, wrapped and read as any other.

use std::f32::consts::FRAC_PI_2;
use std::ops::Range;
use std::rc::Rc;

use super::{Instance, KIND_COLOR_GLYPH, KIND_GLYPH, KIND_GRADIENT_GLYPH, LineAt, TextDraw, ink};
use crate::color::Color;
use crate::geom::{Point, Rect};
use crate::rich::StyledSpan;
use crate::text::{GlyphKey, LineSpan, SUBPIXEL_VARIANTS, ShapedGlyph, ShapedRun};
use crate::tree::Ui;

/// How the letters of a text are drawn. See [`crate::El::letter_effect`].
pub(crate) type LetterPaint = Rc<dyn Fn(&mut Letter)>;

/// One letter of a text, as [`crate::El::letter_effect`] gets it. What it is comes first, and what the effect may
/// change after that. Letters that are drawn as one, such as a letter and its accent, are one.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Letter {
    /// Its number in the text, from 0, in the order of reading. Spaces count.
    pub index: usize,
    /// How many letters the text has.
    pub count: usize,
    /// The offset of its first byte in the text. The "…" of a text that is cut has the length of the text.
    pub at: usize,
    /// The number of its line, from 0.
    pub line: usize,
    /// Its place in the box of the text, from the top left corner: as wide as the letter and as high as the line.
    pub cell: Rect,
    /// How far it is moved, in logical pixels.
    pub translate: Point,
    /// Its scale about the middle of its cell.
    pub scale: f32,
    /// Its opacity, from 0 to 1, on top of that of the text.
    pub opacity: f32,
    /// How far it is blurred, in logical pixels, as `blur()` in CSS. It is meant for letters on the move: a blurred
    /// letter costs as much as twenty.
    pub blur: f32,
    /// Its colour.
    pub color: Color,
    /// Its colour at the right side of its cell, when it is not one colour: that at the left is `color`.
    pub color_end: Option<Color>,
    /// A letter that is drawn in its place, in the middle of its cell.
    pub instead: Option<char>,
}

impl Letter {
    /// Whether it is drawn at all.
    fn shows(&self) -> bool {
        let finite = self.translate.x.is_finite() && self.translate.y.is_finite() && self.scale.is_finite();
        finite && self.scale > 0. && self.opacity > 0.
    }
}

/// The letters of one text draw.
#[derive(Clone, Copy)]
pub(super) struct Letters<'a> {
    pub paint: &'a LetterPaint,
    /// Where the letters begin in the text, sorted.
    pub starts: &'a [u32],
    /// The top left corner of the text's box.
    pub origin: Point,
    /// Set for the "…": it follows on all letters, and has this offset.
    pub after: Option<usize>,
}

/// Where the letters of `run` begin in its text, sorted.
pub(super) fn starts(run: &ShapedRun) -> Vec<u32> {
    let mut starts: Vec<u32> = run.glyphs.iter().map(|g| g.cluster).collect();
    if !starts.is_sorted() {
        starts.sort_unstable();
    }
    starts.dedup();
    starts
}

/// How many copies of a letter make a blurred one.
const COPIES: usize = 20;
/// What the opacities of the copies add up to. Copies that lie on each other cover less than their sum.
const COVER: f32 = 1.5;

/// Where copy `k` lies, for a blur of 1: the copies are spread as the weights of a Gaussian are.
fn spread(k: usize) -> Point {
    let far = (-2. * (1. - (k as f32 + 0.5) / COPIES as f32).ln()).sqrt();
    // The golden angle puts no two copies in one direction.
    let (sin, cos) = (k as f32 * 2.399_963).sin_cos();
    Point { x: far * cos, y: far * sin }
}

/// The scale a letter is rasterised at, so that a letter larger than its size is sharp. There are few, as each takes room
/// in the atlas.
fn raster_scale(scale: f32) -> f32 {
    if scale <= 1.01 { 1. } else { ((scale * 4.).ceil() / 4.).min(4.) }
}

impl Ui {
    /// [`Ui::push_part_glyphs`] for a text with an effect: the glyphs `range` of `run` on `line`, which are all in `span`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_letters(
        &mut self,
        letters: Letters,
        run: &ShapedRun,
        line: (usize, &LineSpan),
        range: Range<usize>,
        span: Option<&StyledSpan>,
        draw: &TextDraw,
        at: LineAt,
        out: &mut Vec<Instance>,
    ) {
        let color = span.and_then(|s| s.color).unwrap_or(draw.style.color);
        let ink = draw.ink.filter(|_| span.is_none_or(|s| s.color.is_none()));
        let left = |x: f32| at.line_x + x - at.x0;
        let mut from = range.start;
        while from < range.end {
            let cluster = run.glyphs[from].cluster;
            let len = run.glyphs[from..range.end].iter().take_while(|g| g.cluster == cluster).count();
            let to = from + len;
            let end = if to < line.1.end as usize { run.glyphs[to].x } else { line.1.x0 + line.1.width };
            let (x0, x1) = (left(run.glyphs[from].x), left(end));
            let cell = Rect::new(x0, at.top, (x1 - x0).max(0.), draw.line_height);
            let index = letters.starts.binary_search(&cluster).unwrap_or(0);
            let mut letter = Letter {
                index: if letters.after.is_some() { letters.starts.len() } else { index },
                count: letters.starts.len(),
                at: letters.after.unwrap_or(cluster as usize),
                line: line.0,
                cell: Rect { x: cell.x - letters.origin.x, y: cell.y - letters.origin.y, ..cell },
                translate: Point::default(),
                scale: 1.,
                opacity: 1.,
                blur: 0.,
                color,
                color_end: None,
                instead: None,
            };
            (letters.paint)(&mut letter);
            if letter.shows() {
                let gradient = ink.filter(|_| letter.color == color && letter.color_end.is_none());
                let first = out.len();
                match letter.instead {
                    None => self.push_letter(&run.glyphs[from..to], left(0.), cell, &letter, draw, at, out),
                    Some(other) => {
                        let (font, size) = (run.glyphs[from].font, draw.style.size);
                        let text = other.encode_utf8(&mut [0; 4]).to_string();
                        let run = self.shapes.shape(&mut *self.text, font, size, &text, self.frame);
                        let x = cell.x + (cell.w - run.width) / 2.;
                        self.push_letter(&run.glyphs, x, cell, &letter, draw, at, out);
                    }
                }
                if let Some(ink) = gradient {
                    out[first..].iter_mut().filter(|i| i.kind == KIND_GLYPH).for_each(|glyph| ink.fill(glyph));
                }
            }
            from = to;
        }
    }

    /// Draws `glyphs`, whose x counts from `x`, as `letter` says.
    #[allow(clippy::too_many_arguments)]
    fn push_letter(
        &mut self,
        glyphs: &[ShapedGlyph],
        x: f32,
        cell: Rect,
        letter: &Letter,
        draw: &TextDraw,
        at: LineAt,
        out: &mut Vec<Instance>,
    ) {
        let s = draw.scale;
        let centre = cell.center();
        let still = letter.scale == 1. && letter.translate == Point::default();
        let raster = raster_scale(letter.scale);
        let alpha = draw.alpha * letter.opacity.min(1.);
        for g in glyphs {
            let x_dev = (x + g.x) * s;
            // A letter at its own size has the phase that it has at rest, so it comes to rest without a step.
            let whole = x_dev.floor();
            let phase = (((x_dev - whole) * SUBPIXEL_VARIANTS) as u8).min(SUBPIXEL_VARIANTS as u8 - 1);
            let (subpixel, mut x_dev) = if raster == 1. { (phase, whole) } else { (0, x_dev) };
            let key = GlyphKey {
                font: g.font,
                glyph: g.id,
                size_bits: if raster == 1. {
                    draw.size_bits
                } else {
                    (f32::from_bits(draw.size_bits) * raster).to_bits()
                },
                scale_bits: draw.scale_bits,
                subpixel,
            };
            let Some(a) = self.text.glyph(key) else { continue };
            if a.colored && raster == 1. {
                x_dev = ((x + g.x) * s).round();
            }
            let y_dev = at.baseline_dev - (g.y * s).round();
            let (mut left, mut top) = (x_dev / s, y_dev / s);
            if !still {
                left = centre.x + (left - centre.x) * letter.scale + letter.translate.x;
                top = centre.y + (top - centre.y) * letter.scale + letter.translate.y;
            }
            let size = letter.scale / raster / s;
            let [u, v, w, h] = a.atlas.map(f32::from);
            let mut glyph = Instance {
                rect: [left + f32::from(a.left) * size, top - f32::from(a.top) * size, w * size, h * size],
                data: [u, v, w, h],
                clip: draw.clip,
                kind: if a.colored { KIND_COLOR_GLYPH } else { KIND_GLYPH },
                ..Default::default()
            };
            let mut push = |glyph: &mut Instance, alpha: f32| {
                paint(glyph, letter, centre.x + letter.translate.x, cell.w * letter.scale, alpha);
                out.push(*glyph);
            };
            let blur = if letter.blur.is_finite() { letter.blur.max(0.) } else { 0. };
            // Under a pixel of blur the sharp letter comes through, and is all there is without any.
            let sharp = (1. - blur * s).max(0.);
            if sharp < 1. {
                let [x, y, ..] = glyph.rect;
                for k in 0..COPIES {
                    let by = spread(k);
                    (glyph.rect[0], glyph.rect[1]) = (x + by.x * blur, y + by.y * blur);
                    push(&mut glyph, alpha * (1. - sharp) * COVER / COPIES as f32);
                }
                (glyph.rect[0], glyph.rect[1]) = (x, y);
            }
            if sharp > 0. {
                push(&mut glyph, alpha * sharp);
            }
        }
    }
}

/// Gives `glyph` the colours of `letter`, whose cell is drawn about `centre`, `width` wide.
fn paint(glyph: &mut Instance, letter: &Letter, centre: f32, width: f32, alpha: f32) {
    let (color, emoji) = ink(letter.color, alpha);
    if glyph.kind == KIND_COLOR_GLYPH {
        glyph.color = emoji;
        return;
    }
    glyph.color = color;
    if let Some(end) = letter.color_end {
        let [x, _, w, _] = glyph.rect;
        let share = |x: f32| ((x - centre) / width.max(1e-4) + 0.5).clamp(0., 1.);
        let color = |x: f32| ink(letter.color.lerp(end, share(x)), alpha).0;
        (glyph.color, glyph.border_color) = (color(x), color(x + w));
        glyph.border = FRAC_PI_2;
        glyph.kind = KIND_GRADIENT_GLYPH;
    }
}
