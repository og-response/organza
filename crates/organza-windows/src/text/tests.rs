//! The text system against DirectWrite itself, and what it draws into the atlases.

use std::ptr;

use organza::Image;
use organza::text::ShapedGlyph;

use organza_shell::text::MOST_MASK;
use organza_shell::text::simple::{self, Fast};
use organza_shell::text::testing::{Random, SHOWN};

use super::*;
use crate::encode_png;
use crate::renderer::gpu::Gpu;
use crate::sys::com::{Com, HResult, Object};
use crate::sys::d3d::{ID3D11Device, ID3D11DeviceVtable, ID3D11Texture2D, Initial, TextureDesc};
use crate::sys::wic;

fn text_system() -> (Renderer, Text) {
    let renderer = Renderer::new().expect("a renderer");
    let text = Text::new(&renderer);
    (renderer, text)
}

fn named(family: &str) -> FontSpec {
    FontSpec { family: Some(family.into()), ..FontSpec::default() }
}

/// What makes the first page quick.
#[test]
fn a_font_is_opened_when_a_text_needs_it_and_a_glyph_is_drawn_when_it_is_painted() {
    let (renderer, mut text) = text_system();
    assert_eq!(text.0.faces.count(), 0);
    let (plain, bold) = (text.font(&FontSpec::default()), text.font(&FontSpec { weight: 600, ..FontSpec::default() }));
    assert_eq!(text.0.faces.count(), 2);
    let runs = SHOWN.iter().flat_map(|source| [text.shape(plain, 14., source), text.shape(bold, 20., source)]);
    let glyphs: Vec<_> = runs.collect::<Vec<_>>().into_iter().flat_map(|run| run.glyphs).collect();
    assert!(!glyphs.is_empty() && text.0.drawn().0 == 0 && renderer.atlases().0.borrow().view().is_none());
    assert!(glyphs.iter().filter_map(|&glyph| text.glyph(key(glyph, 14.))).count() > 100);
    assert!((text.0.faces.count(), text.0.system.fonts.has_asked()) == (2, false), "both fonts have every character");
    text.shape(plain, 14., "\u{4e2d}");
    assert!((text.0.faces.count(), text.0.system.fonts.has_asked()) == (3, true));
}

/// The key of `glyph` at `size`, on whole pixels.
fn key(glyph: ShapedGlyph, size: f32) -> GlyphKey {
    let (size_bits, scale_bits) = (size.to_bits(), 1f32.to_bits());
    GlyphKey { font: glyph.font, glyph: glyph.id, size_bits, scale_bits, subpixel: 0 }
}

/// The bytes of `glyph` in its atlas.
fn pixels(renderer: &Renderer, glyph: AtlasGlyph) -> Vec<u8> {
    let [x, y, w, h] = glyph.atlas.map(usize::from);
    let (mask, colour) = renderer.atlases();
    if glyph.colored { colour.borrow().read(x, y, w, h) } else { mask.borrow().read(x, y, w, h) }
}

/// Compares the fast path with DirectWrite in every fourth installed face, from the one at `quarter` on.
fn the_fast_path_gives_what_directwrite_gives(quarter: usize) {
    let (_renderer, mut text) = text_system();
    let faces = text.0.system.fonts.every_face();
    let count = text.0.compare(faces, quarter);
    println!("{count:?}");
    assert!(count.faces > 0 && count.shaped > 100 * count.faces && count.disagreed == 0, "{count:?}");
}

#[test]
fn the_fast_path_gives_what_directwrite_gives_in_the_first_quarter_of_the_fonts() {
    the_fast_path_gives_what_directwrite_gives(0);
}

#[test]
fn the_fast_path_gives_what_directwrite_gives_in_the_second_quarter_of_the_fonts() {
    the_fast_path_gives_what_directwrite_gives(1);
}

#[test]
fn the_fast_path_gives_what_directwrite_gives_in_the_third_quarter_of_the_fonts() {
    the_fast_path_gives_what_directwrite_gives(2);
}

#[test]
fn the_fast_path_gives_what_directwrite_gives_in_the_last_quarter_of_the_fonts() {
    the_fast_path_gives_what_directwrite_gives(3);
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
fn what_an_app_shows_takes_the_fast_path_once_its_pairs_are_known() {
    let (_renderer, mut text) = text_system();
    for family in ["Segoe UI", "Segoe UI Variable Text", "Arial", "Times New Roman", "Verdana", "Tahoma"] {
        for tabular in [false, true] {
            let font = text.font(&FontSpec { tabular, ..named(family) });
            for &source in SHOWN {
                assert_ne!(text.0.check(font, 14., source), Fast::Refused, "{family}: {source:?}");
                assert_eq!(text.0.check(font, 14., source), Fast::Shaped, "{family}: {source:?}");
                assert_eq!(text.0.check(font, 31.5, source), Fast::Shaped, "{family} at any size: {source:?}");
            }
        }
    }
    assert_eq!(text.0.simple.disagreed(), 0);
}

#[test]
fn text_of_other_kinds_goes_the_ordinary_way() {
    let (_renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    for source in [
        "e\u{301}",
        "\u{5e9}\u{5dc}",
        "\u{645}",
        "\u{1f600}",
        "\u{4f60}",
        "a\nb",
        "a\tb",
        "a\u{200b}b",
        "a\u{ad}b",
        "\u{3e2}",
        "\u{378}",
        "1\u{660}",
        "a\u{fe0f}",
        "\u{7f}",
    ] {
        for _ in 0..2 {
            assert_eq!(text.0.check(font, 14., source), Fast::Refused, "{source:?}");
        }
    }
}

#[test]
fn a_face_keeps_a_bounded_number_of_advances_and_still_gives_the_same() {
    let (_renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    let letters: Vec<char> = ('!'..'~').chain('\u{c0}'..'\u{24f}').chain('\u{410}'..'\u{44f}').collect();
    let mut random = Random(7);
    let mut most = 0;
    for _ in 0..600 {
        let source: String = (0..60).map(|_| letters[random.next(letters.len())]).collect();
        text.0.check(font, 14., &source);
        most = most.max(text.0.simple.known(font));
    }
    assert!((simple::MAX_PAIRS / 2..=simple::MAX_PAIRS).contains(&most), "{most}");
}

#[test]
fn a_long_text_gives_its_memory_back() {
    let (_renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    text.shape(font, 14., &"word ".repeat(20_000));
    assert_eq!(text.0.shaper.kept(), [0; 3]);
    text.shape(font, 14., "a\nb");
    assert!(text.0.shaper.kept()[0] > 0, "a short one keeps it");
    text.release();
    assert_eq!(text.0.shaper.kept(), [0; 3]);
}

#[test]
fn what_is_kept_of_the_texts_before_changes_nothing_in_a_text() {
    let (renderer, mut text) = text_system();
    text.0.compare_with_fresh(&mut Text::new(&renderer).0, |font| font.units);
}

/// The name of a table of a font, and its bytes.
pub(super) type Table = ([u8; 4], Vec<u8>);

/// The tables of the Arial that Windows ships, and its glyph for `A`.
fn arial() -> (Vec<Table>, u16) {
    let (_renderer, mut text) = text_system();
    let font = text.font(&named("Arial"));
    let glyph = text.shape(font, 10., "A").glyphs[0].id;
    let face = text.0.faces.get(font).unwrap();
    let names = [*b"OS/2", *b"cmap", *b"glyf", *b"head", *b"hhea", *b"hmtx", *b"loca", *b"maxp", *b"name", *b"post"];
    (names.map(|name| (name, face.font.table(name).unwrap().as_ref().to_vec())).to_vec(), glyph)
}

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

fn words(all: &[u16]) -> Vec<u8> {
    all.iter().copied().flat_map(u16::to_be_bytes).collect()
}

/// A method is found by its place, so one that the crate does not call is called here, near the end of each table.
#[test]
fn the_stream_and_the_factory_of_pictures_have_their_methods_in_their_places() {
    let bytes = *b"0123456789";
    let (mut read, mut place, mut part, mut can) = (0, 0, [0u8; 4], 0);
    let (from, to) = (&wic::PIXELS_BGRA, &wic::PIXELS_PBGRA);
    // SAFETY: each call writes an owned object, a number or as many bytes as it is told, and takes live objects. The
    // bytes live through all of them.
    unsafe {
        let factory = wic::factory().unwrap();
        let stream = Com::made("CreateStream", |out| factory.CreateStream(out)).unwrap();
        stream.InitializeFromMemory(bytes.as_ptr(), bytes.len() as u32).ok("InitializeFromMemory").unwrap();
        stream.Seek(3, wic::SEEK_FROM_START, &mut place).ok("Seek").unwrap();
        stream.Read(part.as_mut_ptr().cast(), 4, &mut read).ok("Read").unwrap();
        assert_eq!((place, read, &part), (3, 4, b"3456"));
        let region = Com::made("CreateStream", |out| factory.CreateStream(out)).unwrap();
        region.InitializeFromIStreamRegion(&**stream, 5, 2).ok("InitializeFromIStreamRegion").unwrap();
        region.Read(part.as_mut_ptr().cast(), 4, &mut read).ok("Read").unwrap();
        assert_eq!((read, &part[..2]), (2, &b"56"[..]));
        let converter = Com::made("CreateFormatConverter", |out| factory.CreateFormatConverter(out)).unwrap();
        converter.CanConvert(from, to, &mut can).ok("CanConvert").unwrap();
        assert_ne!(can, 0);
        let mut writer = ptr::null_mut();
        let none = factory.CreateQueryWriterFromReader(ptr::null(), ptr::null(), &mut writer);
        assert!(none.ok("CreateQueryWriterFromReader").is_err(), "there is no reader to take from");
    }
}

/// Draws the glyph `A` of the font `file` at `size`. Returns where it is from its origin, y down, and its pixels.
fn draw_a(file: Vec<u8>, size: f32) -> ([i32; 4], Vec<[u8; 4]>) {
    let renderer = Renderer::new().unwrap();
    let mut text = Text::with_fonts(&renderer, vec![file]);
    let font = text.font(&FontSpec::default());
    let glyph = text.shape(font, size, "A").glyphs[0];
    let picture = text.glyph(key(glyph, size)).expect("a picture");
    assert!(picture.colored);
    let [_, _, w, h] = picture.atlas.map(i32::from);
    let pixels = pixels(&renderer, picture);
    ([picture.left.into(), -i32::from(picture.top), w, h], pixels.as_chunks::<4>().0.to_vec())
}

#[test]
fn a_picture_in_a_font_is_drawn_where_the_font_says_at_the_size_of_the_text() {
    let (mut tables, a) = arial();
    // One picture for 10 pixels to an em, 4 by 2, whose lower left corner is 2 right of the origin and 1 below it.
    let (red, clear) = ([255u8, 0, 0, 255], [0, 0, 128, 128]);
    let picture = Image::new(4, 2, [[red; 4], [clear; 4]].concat().concat()).unwrap();
    let picture = encode_png(&picture).unwrap();
    let glyphs = usize::from(u16::from_be_bytes(tables[7].1[4..6].try_into().unwrap()));
    let first = 4 + 4 * (glyphs + 1);
    let mut sbix = words(&[1, 1, 0, 1, 0, 12, 10, 72]);
    for glyph in 0..=glyphs {
        let place = if glyph <= usize::from(a) { first } else { first + 8 + picture.len() };
        sbix.extend((place as u32).to_be_bytes());
    }
    sbix.extend(words(&[2, 0xFFFF]).iter().chain(b"png ").chain(&picture));
    tables.push((*b"sbix", sbix));
    let file = sfnt(tables);
    let (place, pixels) = draw_a(file.clone(), 10.);
    assert_eq!(place, [2, -1, 4, 2]);
    assert_eq!((pixels[0], pixels[7]), ([255, 0, 0, 255], [0, 0, 128, 128]), "multiplied by the alpha");
    let (place, pixels) = draw_a(file, 20.);
    assert_eq!((place, pixels.len()), ([4, -2, 8, 4], 32), "twice the size is twice as large");
    assert_eq!(pixels[0], [255, 0, 0, 255]);
}

#[test]
fn layers_of_colours_lie_over_each_other_and_one_without_a_colour_is_black() {
    let (mut tables, a) = arial();
    // Below, the letter in blue, half clear. Above, the same letter in the colour of the text.
    let colr = |layers: &[(u16, u16)]| {
        let records: Vec<u16> = layers.iter().flat_map(|&(glyph, colour)| [glyph, colour]).collect();
        words(&[&[0, 1, 0, 14, 0, 20, layers.len() as u16, a, 0, layers.len() as u16], &records[..]].concat())
    };
    // Two colours, blue first in each.
    let cpal = [words(&[0, 2, 1, 2, 0, 14, 0]), vec![0, 0, 200, 255, 255, 0, 0, 128]].concat();
    tables.push((*b"CPAL", cpal));
    let darkest = |layers: &[(u16, u16)]| {
        let file = sfnt([&tables[..], &[(*b"COLR", colr(layers))]].concat());
        draw_a(file, 60.).1.into_iter().max_by_key(|pixel| pixel[3]).unwrap()
    };
    assert_eq!(darkest(&[(a, 0)]), [200, 0, 0, 255]);
    assert_eq!(darkest(&[(a, 1)]), [0, 0, 128, 128], "multiplied by the alpha");
    assert_eq!(darkest(&[(a, 0), (a, 1)]), [100, 0, 128, 255], "the second over the first");
    assert_eq!(darkest(&[(a, 0), (a, 0xFFFF)]), [0, 0, 0, 255]);
}

#[test]
fn an_emoji_has_several_colours_multiplied_by_their_alpha() {
    let (renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    let glyph = text.shape(font, 32., "\u{1F600}").glyphs[0];
    let bytes = pixels(&renderer, text.glyph(key(glyph, 32.)).expect("a picture"));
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

/// Moves both atlases to `gpu`, as the renderer does when their device is gone.
fn move_to(renderer: &Renderer, gpu: &Gpu) {
    let (mask, colour) = renderer.atlases();
    mask.borrow_mut().move_to(gpu);
    colour.borrow_mut().move_to(gpu);
}

#[test]
fn letters_and_emoji_are_drawn_again_after_the_device_is_lost() {
    let (renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    let glyphs = text.shape(font, 24., "a \u{1f600}").glyphs;
    let draw = |text: &mut Text| {
        glyphs.iter().filter_map(|&glyph| text.glyph(key(glyph, 24.))).map(|glyph| pixels(&renderer, glyph)).collect()
    };
    let before: Vec<Vec<u8>> = draw(&mut text);
    assert!(before.len() == 2 && before.iter().all(|pixels| pixels.iter().any(|&byte| byte > 0)));
    assert!(!text.out_of_room());
    move_to(&renderer, &Gpu::new(true).unwrap());
    assert!(text.out_of_room() && !text.out_of_room(), "it says so once for both atlases");
    text.start_over();
    assert_eq!(draw(&mut text), before);
}

/// `gpu` with a device that has no memory for a texture, and can be asked for nothing else.
fn without_memory(gpu: &Gpu) -> Gpu {
    unsafe extern "system" fn refuse(
        _device: *const ID3D11Device,
        _desc: *const TextureDesc,
        _initial: *const Initial,
        _texture: *mut *mut ID3D11Texture2D,
    ) -> HResult {
        HResult(0x8007_000E_u32 as i32)
    }
    // SAFETY: an interface starts with the pointer to its table, which is functions alone and so can be copied. The
    // copy has the first methods of the new object, and the one that is called takes nothing from it.
    let device = unsafe {
        let mut table = gpu.device.as_ptr().cast::<*const ID3D11DeviceVtable>().read().read();
        table.base = Object::<ID3D11Device, ()>::UNKNOWN;
        table.CreateTexture2D = refuse;
        Object::make(Box::leak(Box::new(table)), ())
    };
    Gpu { device, ..gpu.clone() }
}

#[test]
fn a_glyph_that_the_gpu_had_no_memory_for_is_drawn_when_it_has() {
    let (renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    let gpu = Gpu::new(true).unwrap();
    move_to(&renderer, &without_memory(&gpu));
    for glyph in text.shape(font, 24., "a\u{1f600}").glyphs {
        assert_eq!(text.glyph(key(glyph, 24.)), None);
        assert!(text.out_of_room());
    }
    assert_eq!(text.mask(1, 1, &[255]), None);
    assert!(text.out_of_room());
    move_to(&renderer, &gpu);
    assert!(text.out_of_room(), "what found no room is asked for again");
    for glyph in text.shape(font, 24., "a\u{1f600}").glyphs {
        assert!(text.glyph(key(glyph, 24.)).is_some());
    }
    assert!(text.mask(1, 1, &[255]).is_some() && !text.out_of_room());
    let wide = MOST_MASK + 1;
    assert_eq!(text.mask(wide, 1, &vec![255; wide]), None);
    assert!(!text.out_of_room(), "a mask that never fits is not asked for again");
}

#[test]
fn a_release_gives_back_all_that_can_be_made_again() {
    let (renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    for source in ["Hello", "a\u{1f600}", "\u{5e9}"] {
        for glyph in text.shape(font, 24., source).glyphs {
            text.glyph(key(glyph, 24.));
        }
    }
    assert!(text.0.drawn().0 > 5 && text.0.simple.known(font) > 0);
    text.release();
    assert_eq!((text.0.drawn().1, text.0.simple.known(font), text.0.shaper.kept()), (0, 0, [0; 3]));
    let (mask, colour) = renderer.atlases();
    assert!(mask.borrow().read(0, 0, 1, 1).is_empty() && colour.borrow().read(0, 0, 1, 1).is_empty());
}
