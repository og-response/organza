//! The text system against DirectWrite itself, and what it draws into the atlases.

use super::*;

fn text_system() -> (Renderer, Text) {
    let renderer = Renderer::new().expect("a renderer");
    let text = Text::new(&renderer);
    (renderer, text)
}

fn named(family: &str) -> FontSpec {
    FontSpec { family: Some(family.into()), ..FontSpec::default() }
}

#[test]
fn an_icon_mask_is_in_the_atlas_and_one_whose_bytes_do_not_match_its_size_is_refused() {
    let (renderer, mut text) = text_system();
    assert_eq!(text.mask(2, 2, &[1, 2, 3]), None);
    assert_eq!(text.mask(0, 4, &[]), None);
    assert_eq!(text.mask(usize::MAX, 2, &[]), None, "the product overflows");
    let [x, y, w, h] = text.mask(2, 2, &[1, 2, 3, 4]).expect("room in an empty atlas").map(usize::from);
    assert_eq!((x, y), (0, 0), "nothing was allocated by the refused calls");
    assert_eq!(renderer.atlases().0.borrow().read(x, y, w, h), [1, 2, 3, 4]);
    text.release();
    assert!(renderer.atlases().0.borrow().read(x, y, w, h).is_empty());
}

#[test]
fn a_long_text_gives_its_memory_back() {
    let (_renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    text.shape(font, 14., &"word ".repeat(20_000));
    assert_eq!(text.shaper.kept(), 0);
    text.shape(font, 14., "a\nb");
    assert!(text.shaper.kept() > 0, "a short one keeps it");
    text.release();
    assert_eq!(text.shaper.kept(), 0);
}

/// The name of a table of a font, and its bytes.
pub(super) type Table = ([u8; 4], Vec<u8>);

/// A font file with `tables`.
pub(super) fn sfnt(mut tables: Vec<Table>) -> Vec<u8> {
    tables.sort();
    let count = tables.len() as u16;
    let (power, all) = (count.ilog2() as u16, 16 * count);
    let range = 16 << power;
    let mut file: Vec<u8> =
        [0, 1, 0, 0].into_iter().chain([count, range, power, all - range].map(u16::to_be_bytes).concat()).collect();
    let mut at = file.len() + 16 * tables.len();
    for (name, data) in &tables {
        file.extend(name);
        file.extend([0, at as u32, data.len() as u32].map(u32::to_be_bytes).concat());
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        file.extend(data);
        file.resize(file.len().next_multiple_of(4), 0);
    }
    file
}

#[test]
fn a_letter_is_drawn_where_its_outline_is() {
    let (renderer, mut text) = text_system();
    let font = text.font(&named("Arial"));
    let glyph = text.shape(font, 100., "H").glyphs[0].id;
    let mut picture = |scale: f32, subpixel| {
        let key = GlyphKey { font, glyph, size_bits: 100f32.to_bits(), scale_bits: scale.to_bits(), subpixel };
        let glyph = text.glyph(key).expect("a letter");
        let [x, y, w, h] = glyph.atlas.map(usize::from);
        (glyph, renderer.atlases().0.borrow().read(x, y, w, h))
    };
    // The letter is from 164 to 1311 of 2048 units, and 1466 high.
    let (one, coverage) = picture(1., 0);
    assert_eq!((one.left, one.top, one.atlas[2], one.atlas[3]), (8, 72, 57, 72));
    assert_eq!(coverage[one.atlas[2] as usize * 40 + 4], 255, "inside the stem");
    let part = |coverage: &[u8], w: u16| f32::from(coverage[usize::from(w) * 20]) / 255.;
    assert!((part(&coverage, one.atlas[2]) - (9. - 16400. / 2048.)).abs() < 0.01, "its left edge");
    let (moved, coverage) = picture(1., 1);
    assert_eq!(moved.left, 8);
    assert!((part(&coverage, moved.atlas[2]) - (9. - 16400. / 2048. - 0.25)).abs() < 0.01, "a quarter to the right");
    let (large, _) = picture(1.5, 0);
    assert_eq!((large.left, large.top, large.atlas[3]), (12, 108, 108));
}

#[test]
fn a_variable_font_is_as_bold_as_asked_up_to_the_end_of_its_axis() {
    let (renderer, mut text) = text_system();
    let mut ink = |weight| {
        let font = text.font(&FontSpec { weight, ..named("Bahnschrift") });
        let glyph = text.shape(font, 100., "H").glyphs[0].id;
        let (size_bits, scale_bits) = (100f32.to_bits(), 1f32.to_bits());
        let picture = text.glyph(GlyphKey { font, glyph, size_bits, scale_bits, subpixel: 0 }).expect("a letter");
        let [x, y, w, h] = picture.atlas.map(usize::from);
        renderer.atlases().0.borrow().read(x, y, w, h).iter().map(|&c| u32::from(c)).sum::<u32>()
    };
    let inks = [300, 400, 450, 500, 700].map(&mut ink);
    assert!(inks.windows(2).all(|w| w[0] < w[1]), "{inks:?}");
    assert_eq!((ink(1), ink(1000)), (inks[0], inks[4]));
}

#[test]
fn a_release_gives_back_all_that_can_be_made_again() {
    let (renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    for source in ["Hello", "a\u{1f600}", "\u{5e9}"] {
        for glyph in text.shape(font, 24., source).glyphs {
            text.glyph(GlyphKey {
                font: glyph.font,
                glyph: glyph.id,
                size_bits: 24f32.to_bits(),
                scale_bits: 1f32.to_bits(),
                subpixel: 0,
            });
        }
    }
    assert!(text.glyphs.len() > 5);
    text.release();
    assert_eq!((text.glyphs.capacity(), text.shaper.kept()), (0, 0));
    let (mask, colour) = renderer.atlases();
    assert!(mask.borrow().read(0, 0, 1, 1).is_empty() && colour.borrow().read(0, 0, 1, 1).is_empty());
}

#[test]
fn maps_use_the_hasher_of_the_workspace() {
    fn fast<K, V>(_: &FastMap<K, V>) {}
    let (_renderer, text) = text_system();
    fast(&text.by_spec);
    fast(&text.glyphs);
}
