//! The text system against HarfBuzz and FreeType themselves, and what it draws into the atlases. The fonts are those
//! that the system has.

use organza::text::ShapedGlyph;
use organza_shell::text::Font as _;
use organza_shell::text::faces::{Features, Style};
use organza_shell::text::outline::Bounds;
use organza_shell::text::raster::{Placed, Raster};
use organza_shell::text::testing::SHOWN;

use super::file::Axis;
use super::font::Font;
use super::*;
use crate::sys::harfbuzz::tag;

const PLAIN: Style = Style { weight: 400, italic: false };

fn text_system() -> (Renderer, Text) {
    let renderer = Renderer::new().expect("a renderer");
    let text = Text::new(&renderer);
    (renderer, text)
}

/// The key of `glyph` at `size`, on whole pixels.
fn key(glyph: ShapedGlyph, size: f32) -> GlyphKey {
    let (size_bits, scale_bits) = (size.to_bits(), 1f32.to_bits());
    GlyphKey { font: glyph.font, glyph: glyph.id, size_bits, scale_bits, subpixel: 0 }
}

/// The bytes of `glyph` in its atlas, as they were written last.
fn pixels(renderer: &Renderer, glyph: AtlasGlyph) -> Vec<u8> {
    let (mask, colour) = renderer.atlases();
    let atlas = if glyph.colored { colour } else { mask };
    let atlas = atlas.borrow();
    let write = atlas.writes().list.iter().rfind(|write| write.rect == glyph.atlas.map(usize::from)).expect("a write");
    let size = write.rect[2] * write.rect[3] * atlas.kind().bytes();
    atlas.writes().bytes[write.at..][..size].to_vec()
}

#[test]
fn a_font_is_opened_when_a_text_needs_it_and_a_glyph_is_drawn_when_it_is_painted() {
    let (renderer, mut text) = text_system();
    assert_eq!(text.0.faces.count(), 0);
    let (plain, bold) = (text.font(&FontSpec::default()), text.font(&FontSpec { weight: 700, ..FontSpec::default() }));
    assert!(text.0.faces.count() <= 2);
    let runs = SHOWN.iter().flat_map(|source| [text.shape(plain, 14., source), text.shape(bold, 20., source)]);
    let glyphs: Vec<_> = runs.collect::<Vec<_>>().into_iter().flat_map(|run| run.glyphs).collect();
    assert!(!glyphs.is_empty() && text.0.drawn().0 == 0 && !renderer.atlases().0.borrow().is_used());
    assert!(glyphs.iter().filter_map(|&glyph| text.glyph(key(glyph, 14.))).count() > 100);
}

/// Compares the fast path with HarfBuzz in every fourth installed font, from the one at `quarter` on.
fn the_fast_path_gives_what_harfbuzz_gives(quarter: usize) {
    let (_renderer, mut text) = text_system();
    let fonts = text.0.system.fonts.every_font();
    let count = text.0.compare(fonts, quarter);
    println!("{count:?}");
    assert!(count.faces > 0 && count.shaped > 100 * count.faces && count.disagreed == 0, "{count:?}");
}

#[test]
fn the_fast_path_gives_what_harfbuzz_gives_in_the_first_quarter_of_the_fonts() {
    the_fast_path_gives_what_harfbuzz_gives(0);
}

#[test]
fn the_fast_path_gives_what_harfbuzz_gives_in_the_second_quarter_of_the_fonts() {
    the_fast_path_gives_what_harfbuzz_gives(1);
}

#[test]
fn the_fast_path_gives_what_harfbuzz_gives_in_the_third_quarter_of_the_fonts() {
    the_fast_path_gives_what_harfbuzz_gives(2);
}

#[test]
fn the_fast_path_gives_what_harfbuzz_gives_in_the_last_quarter_of_the_fonts() {
    the_fast_path_gives_what_harfbuzz_gives(3);
}

#[test]
fn what_is_kept_of_the_texts_before_changes_nothing_in_a_text() {
    let (renderer, mut text) = text_system();
    text.0.compare_with_fresh(&mut Text::new(&renderer).0, |font| font.file.names());
}

/// The pixels of an outline at 40 pixels to an em.
fn drawn(raster: &mut Raster, font: &Font, outline: impl Fn(&mut Raster)) -> Option<(Bounds, Vec<u8>)> {
    raster.steps.clear();
    outline(raster);
    let bounds = raster.measure(Placed { scale: 40. / f32::from(font.measures().units_per_em), shift: 0.25 })?;
    raster.draw(bounds);
    Some((bounds, raster.coverage.clone()))
}

/// The ink of a drawn glyph at a pixel, which is none around it.
fn ink((bounds, coverage): &(Bounds, Vec<u8>), (x, y): (i32, i32)) -> u32 {
    let Bounds { left, top, right, bottom } = *bounds;
    if !(left..right).contains(&x) || !(top..bottom).contains(&y) {
        return 0;
    }
    coverage[((y - top) * (right - left) + x - left) as usize].into()
}

/// Every glyph that the tables of a font have is the one that FreeType draws. It rounds a point in the middle of two
/// others to whole units, so an edge may be half a unit away.
#[test]
fn the_tables_have_the_outlines_that_freetype_has() {
    const GLYPHS: usize = 90;
    let (_renderer, mut text) = text_system();
    let mut raster = Raster::default();
    let (mut compared, mut left) = (0, 0);
    for font in text.0.system.fonts.every_font() {
        let (Some(tables), Some(other)) = (font.tables(), font.other()) else { continue };
        let count = font.file.face.glyphs().min(0xFFFF) as u16;
        for glyph in (0..count).step_by(usize::from(count).div_ceil(GLYPHS).max(1)) {
            let mut own = Vec::new();
            if tables.outline(glyph, &mut own).is_none() {
                left += 1;
                continue;
            }
            let own = drawn(&mut raster, &font, |raster| raster.steps.clone_from(&own));
            let theirs = drawn(&mut raster, &font, |raster| other.outline(glyph, &mut raster.steps));
            let names = font.file.names();
            let (Some(own), Some(theirs)) = (&own, &theirs) else {
                assert_eq!(own, theirs, "glyph {glyph} of {names:?}");
                continue;
            };
            compared += 1;
            let unit = 40 * 255 / u32::from(font.measures().units_per_em);
            let (a, b) = (own.0, theirs.0);
            let rows = a.top.min(b.top)..a.bottom.max(b.bottom);
            let columns = a.left.min(b.left)..a.right.max(b.right);
            let places = rows.flat_map(|y| columns.clone().map(move |x| (x, y)));
            let most = places.map(|at| ink(own, at).abs_diff(ink(theirs, at))).max();
            assert!(most <= Some(2 + unit), "glyph {glyph} of {names:?} differs by {most:?} of 255");
        }
    }
    println!("{compared} glyphs alike, {left} left to FreeType");
    assert!(compared > 100 && left * 50 < compared, "{compared} compared, {left} not read");
}

/// Whether some font of the system has the character `c`.
fn has(text: &mut Text, c: char) -> bool {
    text.0.system.fonts.every_font().iter().any(|font| font.file.has(&[c.into()]))
}

#[test]
fn a_character_that_the_font_lacks_is_drawn_by_one_that_has_it() {
    let (_renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    for c in ['\u{5d0}', '\u{4e2d}', '\u{ac00}', '\u{905}', '\u{e01}', '\u{1f600}'] {
        if !has(&mut text, c) {
            println!("no font has {c:?}");
            continue;
        }
        let glyphs = text.shape(font, 14., &format!("a{c}b")).glyphs;
        assert_eq!(glyphs.len(), 3, "{c:?}");
        assert!(glyphs.iter().all(|glyph| glyph.id != 0), "{c:?}: {glyphs:?}");
        assert!((glyphs[0].font, glyphs[2].font) == (font, font));
    }
}

#[test]
fn an_emoji_has_its_colours_and_one_in_a_text_with_its_mark_has_none() {
    let (renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    let glyph = text.shape(font, 32., "\u{1F600}").glyphs[0];
    let Some(face) = text.0.faces.get(glyph.font).filter(|face| face.font.is_coloured(glyph.id)) else {
        assert!(
            !text.0.system.fonts.every_font().iter().any(|font| font.file.names().contains(&"Noto Color Emoji".into()))
        );
        println!("no font of emoji is installed");
        return;
    };
    println!("{:?}", face.font.file.names());
    let picture = text.glyph(key(glyph, 32.)).expect("a picture");
    assert!(picture.colored && picture.atlas[2].abs_diff(36) < 9 && picture.atlas[3].abs_diff(36) < 9, "{picture:?}");
    let bytes = pixels(&renderer, picture);
    let pixels = bytes.as_chunks::<4>().0;
    assert!(pixels.iter().all(|p| p[..3].iter().all(|&c| c <= p[3])), "colours are multiplied by the alpha");
    let mut opaque: Vec<_> = pixels.iter().filter(|p| p[3] == 255).collect();
    opaque.sort();
    opaque.dedup();
    assert!(opaque.len() > 3 && pixels.iter().any(|p| p[3] == 0));
}

#[test]
fn a_letter_is_drawn_where_its_outline_is() {
    let (renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    let glyph = text.shape(font, 100., "H").glyphs[0];
    let mut steps = Vec::new();
    let face = text.0.faces.get(font).unwrap();
    face.font.outline(glyph.id, &mut steps);
    let mut raster = Raster::default();
    raster.steps = steps;
    let bounds = raster.measure(Placed { scale: face.scale(100.), shift: 0. }).unwrap();
    raster.draw(bounds);
    let picture = text.glyph(key(glyph, 100.)).expect("a letter");
    assert_eq!((i32::from(picture.left), i32::from(picture.top)), (bounds.left, -bounds.top));
    assert_eq!(pixels(&renderer, picture), raster.coverage);
    let ink = raster.coverage.iter().filter(|&&part| part == 255).count();
    assert!(ink > 500, "two stems and what is between them, {ink} pixels");
}

#[test]
fn figures_of_one_width_have_it_and_letters_set_apart_do_not_join() {
    let (_renderer, mut text) = text_system();
    let (mut tabular, mut odd, mut joined, mut stuck) = (0, 0, 0, 0);
    for own in text.0.system.fonts.every_font() {
        let plain = text.0.faces.number(own, Features::default());
        let with = |tabular, apart| FontId(plain.0 | Features { tabular, apart }.index() as u32);
        let mut figures = |font: FontId| -> Vec<ShapedGlyph> {
            let glyph = |c: char| text.shape(font, 20., &c.to_string()).glyphs[0];
            ('0'..='9').map(glyph).collect()
        };
        // Some fonts have such figures only for another form than the one that they show.
        if figures(plain).iter().zip(figures(with(true, false))).any(|(a, b)| a.id != b.id) {
            let mut width = |c: char| text.shape(with(true, false), 20., &c.to_string()).width;
            let first = width('0');
            let same = ('1'..='9').all(|c| width(c) == first);
            (tabular, odd) = if same { (tabular + 1, odd) } else { (tabular, odd + 1) };
        }
        if text.shape(plain, 20., "ffi").glyphs.len() == 1 {
            let is_apart = text.shape(with(false, true), 20., "ffi").glyphs.len() == 3;
            (joined, stuck) = if is_apart { (joined + 1, stuck) } else { (joined, stuck + 1) };
        }
    }
    println!("{tabular} fonts with figures of one width, {odd} with one that differs, {joined} with a sign for ffi");
    // One of the fonts of Windows has such a 7, and one of Noto joins letters by a rule for all texts.
    assert!(odd * 20 <= tabular && stuck * 20 <= joined, "{odd} of {tabular}, {stuck} of {joined}");
}

#[test]
fn a_family_is_found_by_its_name_in_any_case_and_an_unknown_one_is_that_of_the_system() {
    let (_renderer, mut text) = text_system();
    let fonts = &mut text.0.system.fonts;
    let unknown = fonts.font(Some("No Such Family"), PLAIN).expect("a font");
    let usual = fonts.font(None, PLAIN).expect("a font");
    assert!(unknown == usual);
    for name in usual.file.names().iter().take(1) {
        assert!(fonts.font(Some(&name.to_uppercase()), PLAIN).unwrap() == usual, "{name}");
    }
    assert!(fonts.fallback(&[0x10FFFD], PLAIN, false).is_none(), "no font has a private character of the last plane");
}

#[test]
fn a_font_of_the_app_is_used_by_its_name_and_alone_when_it_is_the_only_one() {
    let (renderer, mut text) = text_system();
    let usual = text.0.system.fonts.font(None, PLAIN).expect("a font");
    let bytes = (*usual.file.bytes).as_ref().to_vec();
    let mut alone = Text::with_fonts(&renderer, vec![b"no font".to_vec(), bytes.clone()]);
    let font = alone.font(&FontSpec::default());
    let run = alone.shape(font, 20., "Hello");
    assert!(run.glyphs.len() == 5 && run.glyphs.iter().all(|glyph| glyph.id != 0));
    let lacking = alone.shape(font, 20., "\u{10fffd}").glyphs;
    assert_eq!((lacking.len(), lacking[0].id), (1, 0), "the sign for a character that no font has");
    let mut both = Text::with_app_fonts(&renderer, vec![Cow::Owned(bytes)]);
    let name = usual.file.names()[0].clone();
    let font = both.font(&FontSpec { family: Some(name.into()), ..FontSpec::default() });
    let own = both.0.system.fonts.app_font_with(&['H'.into()], PLAIN).expect("the font of the app");
    assert!(both.0.faces.get(font).unwrap().font == own);
    let mut none = Text::with_fonts(&renderer, Vec::new());
    let font = none.font(&FontSpec::default());
    assert_eq!(none.shape(font, 20., "Hello"), ShapedRun::default());
}

#[test]
fn a_variable_font_is_as_bold_as_asked() {
    let (_renderer, mut text) = text_system();
    let mut seen = 0;
    for font in text.0.system.fonts.every_font() {
        let varies = |axis: &&Axis| axis.name == tag(*b"wght") && axis.least < axis.most;
        let Some(axis) = font.file.axes.iter().find(varies) else { continue };
        let Some(glyph) = font.font.glyph('H'.into()) else { continue };
        let ink = |weight: f32| {
            let style = Style { weight: weight as u16, italic: false };
            let font = Font::new(font.file.clone(), style, &Default::default());
            assert_eq!(font.style().weight, (weight as u16).clamp(axis.least as u16, axis.most as u16));
            let (_, coverage) = drawn(&mut Raster::default(), &font, |raster| font.outline(glyph, &mut raster.steps))?;
            Some(coverage.iter().map(|&part| u32::from(part)).sum::<u32>())
        };
        let inks = [axis.least, (axis.least + axis.most) / 2., axis.most, 1000.].map(ink);
        assert!(inks[0] < inks[1] && inks[1] < inks[2] && inks[2] == inks[3], "{inks:?} {:?}", font.file.names());
        seen += 1;
    }
    println!("{seen} variable fonts");
}

#[test]
fn a_release_gives_back_all_that_can_be_made_again() {
    let (renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    let draw = |text: &mut Text| {
        let sources = ["Hello", "a\u{1f600}", "\u{5e9}"];
        let glyphs: Vec<_> = sources.iter().flat_map(|source| text.shape(font, 24., source).glyphs).collect();
        let glyphs = glyphs.into_iter().filter_map(|glyph| text.glyph(key(glyph, 24.)));
        glyphs.map(|glyph| pixels(&renderer, glyph)).collect::<Vec<_>>()
    };
    let before = draw(&mut text);
    assert!(text.0.drawn().0 > 5);
    text.release();
    assert_eq!((text.0.drawn().1, text.0.simple.known(font), text.0.shaper.kept()), (0, 0, [0; 3]));
    assert!(!text.0.system.fonts.has_asked());
    assert_eq!(draw(&mut text), before);
}
