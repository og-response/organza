//! A font in a file: what its tables say of its names, its weight and its axes.

use std::cell::OnceCell;
use std::ffi::CStr;
use std::rc::Rc;

use organza_shell::text::faces::Style;

use crate::sys::harfbuzz::{self, Blob, Variation, tag};

/// An axis of a font that varies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    /// Its tag.
    pub name: u32,
    pub least: f32,
    /// The place that the outlines in the file are at.
    pub own: f32,
    pub most: f32,
}

/// One font of a file that is open.
pub struct File {
    /// The whole file, and which of the fonts in it this is.
    pub bytes: Rc<Blob>,
    pub index: u32,
    pub face: harfbuzz::Face,
    /// The font at its own place on its axes, once it was asked for a character.
    plain: OnceCell<harfbuzz::Font>,
    pub axes: Vec<Axis>,
    /// The weight and slant in the file.
    style: Style,
    /// From 1 to 9. A font of the common width has 5.
    width: u16,
}

/// A number of the table `data`, the high byte first. `None` past its end.
fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(*data.get(at..)?.first_chunk()?))
}

/// A number of 16 bits before the point and 16 after.
fn fixed_at(data: &[u8], at: usize) -> Option<f32> {
    Some(i32::from_be_bytes(*data.get(at..)?.first_chunk()?) as f32 / 65536.)
}

impl File {
    /// The font `index` of the file at `path`. `None` when that is no font which this can draw.
    pub fn open(library: &'static harfbuzz::Functions, path: &CStr, index: u32) -> Option<File> {
        File::new(Rc::new(Blob::open(library, path)), index)
    }

    /// The font `index` of the file whose bytes these are.
    pub fn new(bytes: Rc<Blob>, index: u32) -> Option<File> {
        let face = harfbuzz::Face::new(&bytes, index);
        if face.glyphs() == 0 || !(16..=16384).contains(&face.units_per_em()) {
            return None;
        }
        face.table(*b"cmap")?;
        let (os2, head) = (face.table(*b"OS/2"), face.table(*b"head"));
        let number = |table: &Option<Blob>, at| table.as_ref().and_then(|table| u16_at(table.as_ref(), at));
        let axes = face.table(*b"fvar").and_then(|table| axes(table.as_ref())).unwrap_or_default();
        // The file says that a font is slanted in one of two places, or by where its axis starts.
        let italic = number(&os2, 62).is_some_and(|flags| flags & 0x201 != 0)
            || number(&head, 44).is_some_and(|flags| flags & 2 != 0)
            || axes.iter().any(|axis| [tag(*b"slnt"), tag(*b"ital")].contains(&axis.name) && axis.own != 0.);
        let weight = number(&os2, 4).filter(|weight| (1..=1000).contains(weight)).unwrap_or(400);
        let width = number(&os2, 6).filter(|width| (1..=9).contains(width)).unwrap_or(5);
        Some(File { bytes, index, axes, style: Style { weight, italic }, width, face, plain: OnceCell::new() })
    }

    /// The places on the axes for `style`, one for each in their order. None when they are the font's own, or when it
    /// does not vary.
    pub fn places(&self, style: Style) -> Vec<Variation> {
        let place = |axis: &Axis| {
            let value = match &axis.name.to_be_bytes() {
                b"wght" => f32::from(style.weight).clamp(axis.least, axis.most),
                // An upright font whose slant is an axis.
                b"ital" if style.italic && !self.style.italic => axis.most,
                // The slant is an angle to the left, so the most of it is its least value.
                b"slnt" if style.italic && !self.style.italic => axis.least,
                _ => axis.own,
            };
            Variation { axis: axis.name, value }
        };
        let places: Vec<Variation> = self.axes.iter().map(place).collect();
        let moved = places.iter().zip(&self.axes).any(|(place, axis)| place.value != axis.own);
        if moved { places } else { Vec::new() }
    }

    /// The weight and slant that the font has when `style` is asked of it.
    pub fn style_for(&self, style: Style) -> Style {
        let axis = |name: [u8; 4]| self.axes.iter().find(|axis| axis.name == tag(name));
        let weight = axis(*b"wght")
            .map_or(f32::from(self.style.weight), |axis| f32::from(style.weight).clamp(axis.least, axis.most));
        let slants = style.italic && (axis(*b"ital").is_some() || axis(*b"slnt").is_some());
        Style { weight: weight.round() as u16, italic: self.style.italic || slants }
    }

    /// How far the font is from the style asked for, the least the nearest: first by its width, then by its slant, then
    /// by its weight. Between two weights at the same distance it is the lighter one up to 500, and the bolder one
    /// above.
    pub fn distance(&self, style: Style) -> (u16, bool, u16, i32) {
        let own = self.style_for(style);
        let tie = if style.weight <= 500 { i32::from(own.weight) } else { -i32::from(own.weight) };
        (self.width.abs_diff(5), own.italic != style.italic, own.weight.abs_diff(style.weight), tie)
    }

    /// The names that the font is known by: those of its family, and its full name.
    pub fn names(&self) -> Vec<String> {
        self.face.table(*b"name").map_or(Vec::new(), |table| names(table.as_ref()))
    }

    /// Whether it has every character of `codes`.
    pub fn has(&self, codes: &[u32]) -> bool {
        let font = self.plain.get_or_init(|| harfbuzz::Font::new(&self.face, &[]));
        codes.iter().all(|&code| font.glyph(code).is_some())
    }
}

/// The axes in the table `fvar`.
fn axes(table: &[u8]) -> Option<Vec<Axis>> {
    let (first, count, size) = (u16_at(table, 4)?, u16_at(table, 8)?, u16_at(table, 10)?);
    let axis = |i: u16| {
        let record = table.get(usize::from(first) + usize::from(i) * usize::from(size)..)?;
        let name = u32::from_be_bytes(*record.first_chunk()?);
        let [least, own, most] = [4, 8, 12].map(|at| fixed_at(record, at));
        // An axis whose ends are the wrong way round has one place.
        let (own, least, most) = (own?, least?.min(own?), most?.max(own?));
        Some(Axis { name, least, own, most })
    };
    (0..count).map(axis).collect()
}

/// The names in the table `name` that stand for a font: its typographic family, its family of four styles and its
/// full name, in every language.
fn names(table: &[u8]) -> Vec<String> {
    const TYPOGRAPHIC: u16 = 16;
    const FAMILY: u16 = 1;
    const FULL: u16 = 4;
    let (Some(count), Some(texts)) = (u16_at(table, 2), u16_at(table, 4)) else { return Vec::new() };
    let record = |i: usize| {
        let record = table.get(6 + 12 * i..)?;
        let [platform, encoding, id, length, offset] = [0, 2, 6, 8, 10].map(|at| u16_at(record, at));
        let start = usize::from(texts) + usize::from(offset?);
        let bytes = table.get(start..start + usize::from(length?))?;
        let text = match (platform?, encoding?) {
            (0, _) | (3, 0 | 1 | 10) => {
                let units = bytes.as_chunks::<2>().0.iter().map(|&unit| u16::from_be_bytes(unit));
                char::decode_utf16(units).collect::<Result<String, _>>().ok()?
            }
            (1, 0) if bytes.is_ascii() => String::from_utf8_lossy(bytes).into_owned(),
            _ => return None,
        };
        Some((id?, text))
    };
    let all: Vec<(u16, String)> = (0..usize::from(count)).filter_map(record).collect();
    let mut names: Vec<String> = Vec::new();
    for id in [TYPOGRAPHIC, FAMILY, FULL] {
        for (_, name) in all.iter().filter(|name| name.0 == id) {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
    }
    names
}
