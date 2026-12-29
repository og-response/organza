//! The text system as an app sees it: the runs it shapes, the fonts they come from, and the glyphs in the atlases.
#![cfg(windows)]

use std::path::PathBuf;

use organza::text::{FontId, FontSpec, GlyphKey, SUBPIXEL_VARIANTS, ShapedGlyph, ShapedRun, TextBackend};
use organza_windows::{Renderer, Text};

/// The bytes of one of the fonts that Windows ships.
fn font_file(name: &str) -> Vec<u8> {
    let windows = std::env::var_os("WINDIR").map_or_else(|| "C:/Windows".into(), PathBuf::from);
    std::fs::read(windows.join("Fonts").join(name)).expect(name)
}

fn text_system() -> (Renderer, Text) {
    let renderer = Renderer::new().expect("a renderer");
    let text = Text::new(&renderer);
    (renderer, text)
}

/// A spec for the UI font at `weight`, upright and proportional.
fn spec(weight: u16) -> FontSpec {
    FontSpec { weight, ..FontSpec::default() }
}

fn named(family: &str) -> FontSpec {
    FontSpec { family: Some(family.into()), ..FontSpec::default() }
}

fn shape_with(text: &mut Text, font: FontSpec, size: f32, s: &str) -> ShapedRun {
    let id = text.font(&font);
    text.shape(id, size, s)
}

fn key(glyph: ShapedGlyph, size: f32) -> GlyphKey {
    GlyphKey { font: glyph.font, glyph: glyph.id, size_bits: size.to_bits(), scale_bits: 1f32.to_bits(), subpixel: 0 }
}

fn ids(run: &ShapedRun) -> Vec<u16> {
    run.glyphs.iter().map(|g| g.id).collect()
}

fn clusters(run: &ShapedRun) -> Vec<u32> {
    run.glyphs.iter().map(|g| g.cluster).collect()
}

const SHALOM: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";
const FAMILY: &str = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";

#[test]
fn glyphs_are_in_visual_order_from_left_to_right() {
    let (_renderer, mut text) = text_system();
    for s in [
        "Hello, world",
        SHALOM,
        "\u{200d}\u{627}\u{378}.\u{1f1f7}\u{5dc}.\u{202e}\u{627}\u{631}\u{645}\u{202e}",
        "abc \u{5e9}\u{5dc}\u{5d5}\u{5dd} 123 \u{645}\u{631}\u{62d}\u{628}\u{627} def",
    ] {
        let run = shape_with(&mut text, spec(400), 96., s);
        assert!(run.glyphs.len() > 3);
        assert!(run.glyphs.windows(2).all(|w| w[0].x <= w[1].x), "x never falls in {s:?}");
    }
}

#[test]
fn width_is_the_sum_of_the_advances_and_doubles_with_the_size() {
    let (_renderer, mut text) = text_system();
    let small = shape_with(&mut text, spec(400), 10., "Hello");
    let large = shape_with(&mut text, spec(400), 20., "Hello");
    assert!(small.width > 0.);
    assert!((large.width - 2. * small.width).abs() <= 0.001, "{} is twice {}", large.width, small.width);
    assert!(small.width > small.glyphs.last().unwrap().x, "the run ends after its last glyph starts");
}

#[test]
fn a_right_to_left_word_has_its_first_character_at_the_right() {
    let (_renderer, mut text) = text_system();
    let run = shape_with(&mut text, spec(400), 24., SHALOM);
    assert_eq!(clusters(&run), [6, 4, 2, 0]);
    let one = shape_with(&mut text, spec(400), 24., "\u{5dd}");
    assert_eq!(run.glyphs[0].x, 0.);
    assert_eq!(run.glyphs[1].x, one.width, "each letter starts where the one to its left ends");
}

#[test]
fn a_word_to_the_left_in_a_line_to_the_right_keeps_its_place() {
    let (_renderer, mut text) = text_system();
    let run = shape_with(&mut text, spec(400), 24., &format!("ab {SHALOM} cd"));
    assert_eq!(clusters(&run), [0, 1, 2, 9, 7, 5, 3, 11, 12, 13]);
    let run = shape_with(&mut text, spec(400), 24., &format!("{SHALOM} ab {SHALOM}"));
    assert_eq!(
        clusters(&run),
        [18, 16, 14, 12, 11, 9, 10, 8, 6, 4, 2, 0],
        "a line that starts with it runs to the left"
    );
}

#[test]
fn arabic_letters_join_and_a_mark_belongs_to_its_letter() {
    let (_renderer, mut text) = text_system();
    let apart: Vec<u16> = ["\u{628}", "\u{628}\u{640}"]
        .iter()
        .map(|s| *ids(&shape_with(&mut text, spec(400), 24., s)).last().unwrap())
        .collect();
    assert_ne!(apart[0], apart[1], "a letter that joins the next has another shape");
    for s in ["e\u{301}x", "\u{915}\u{94d}\u{937}\u{93f} ", "\u{628}\u{64e}\u{628}"] {
        let run = shape_with(&mut text, spec(400), 24., s);
        assert!(run.glyphs.iter().all(|g| g.id != 0), "{s:?} is drawn");
        assert!(run.glyphs.iter().all(|g| s.is_char_boundary(g.cluster as usize)), "{s:?}");
    }
    // The mark is part of the letter, so a line never breaks before it.
    let run = shape_with(&mut text, spec(400), 24., "q\u{301}x");
    assert!(run.glyphs.iter().all(|g| g.cluster == 0 || g.cluster == 3), "{:?}", clusters(&run));
}

#[test]
fn an_emoji_of_several_parts_is_one_cluster() {
    let (_renderer, mut text) = text_system();
    for s in
        [FAMILY, "\u{1f44b}\u{1f3fd}", "\u{1f1e9}\u{1f1ea}", "1\u{fe0f}\u{20e3}", "\u{2764}\u{fe0f}\u{200d}\u{1f525}"]
    {
        let run = shape_with(&mut text, spec(400), 24., s);
        assert!(!run.glyphs.is_empty() && run.glyphs.iter().all(|g| g.cluster == 0 && g.id != 0), "{s:?}: {run:?}");
        // Windows has no flags, but the letters of the country.
        let glyph = text.glyph(key(*run.glyphs.last().unwrap(), 24.));
        assert!(glyph.is_none_or(|glyph| glyph.colored) || s.starts_with('\u{1f1e9}'), "{s:?} has its own colours");
    }
    let run = shape_with(&mut text, spec(400), 24., "\u{1f1e9}\u{1f1ea}\u{1f1e9}\u{1f1ea}");
    assert_eq!(*clusters(&run).iter().max().unwrap(), 8, "two flags are two clusters");
}

#[test]
fn the_metrics_are_positive_and_the_same_for_empty_and_fallback_text() {
    let (_renderer, mut text) = text_system();
    let empty = shape_with(&mut text, spec(400), 16., "").metrics;
    assert!(empty.ascent > 0. && empty.descent > 0.);
    assert_eq!(empty, shape_with(&mut text, spec(400), 16., "Hi").metrics);
    assert_eq!(empty, shape_with(&mut text, spec(400), 16., "\u{4e2d}\u{6587}").metrics);
}

#[test]
fn no_string_panics_and_every_run_has_a_width() {
    let (_renderer, mut text) = text_system();
    let long = "a".repeat(10_000);
    let longer = format!("{} {SHALOM}", "word ".repeat(4_000));
    let marks = format!("a{}", "\u{301}".repeat(9_000));
    for s in [
        "a\nb",
        "a\r\nb",
        "x\u{2029}y",
        "\u{5e9}\u{5dc}\nabc",
        "abc\u{5e9}\u{5dc}\u{2029}def",
        "\t\u{7}\u{1b}\u{0}",
        "\u{301}",
        "\u{200d}",
        "\u{fe0f}",
        "\u{20e3}",
        "\u{e0000}\u{10ffff}",
        "\u{1f600}\u{1f468}\u{200d}\u{1f469}\u{1f3fd}",
        "\u{2066}\u{5d0}\u{2069}\u{2069}a",
        &long,
        &longer,
        &marks,
    ] {
        let run = shape_with(&mut text, spec(400), 14., s);
        assert!(run.width.is_finite() && run.width >= 0., "{:?} has a width", &s[..s.len().min(40)]);
        assert!(run.glyphs.iter().all(|g| s.is_char_boundary(g.cluster as usize) && (g.cluster as usize) < s.len()));
        assert!(run.glyphs.iter().all(|g| g.x.is_finite() && g.y.is_finite()));
    }
}

#[test]
fn a_long_text_has_the_width_of_its_parts() {
    let (_renderer, mut text) = text_system();
    let part = shape_with(&mut text, spec(400), 16., "word ");
    let long = shape_with(&mut text, spec(400), 16., &"word ".repeat(4_000));
    assert_eq!(long.glyphs.len(), 20_000);
    assert!((long.width / (4_000. * part.width) - 1.).abs() < 1e-4, "{} is 4000 times {}", long.width, part.width);
}

#[test]
fn a_line_feed_is_a_glyph_without_width_and_a_control_character_shows_nothing() {
    let (_renderer, mut text) = text_system();
    let letters = shape_with(&mut text, spec(400), 16., "a").width + shape_with(&mut text, spec(400), 16., "b").width;
    for (s, bytes) in [
        ("a\nb", vec![0, 1, 2]),
        ("a\r\nb", vec![0, 2, 3]),
        ("a\u{2029}b", vec![0, 1, 4]),
        ("a\u{7}b", vec![0, 1, 2]),
        ("a\u{200b}b", vec![0, 1, 4]),
        ("a\u{ad}b", vec![0, 1, 3]),
    ] {
        let run = shape_with(&mut text, spec(400), 16., s);
        assert_eq!(clusters(&run), bytes, "{s:?}");
        assert!((run.width - letters).abs() < 0.001, "{s:?}: {} is not {letters}", run.width);
        assert_eq!(text.glyph(key(run.glyphs[1], 16.)), None, "{s:?} shows nothing between the letters");
    }
}

#[test]
fn a_tab_goes_to_the_next_of_the_stops_that_are_four_spaces_apart() {
    let (_renderer, mut text) = text_system();
    let space = shape_with(&mut text, spec(400), 16., " ").width;
    let place = |text: &mut Text, s: &str| shape_with(text, spec(400), 16., s).glyphs.last().unwrap().x / (4. * space);
    assert!((place(&mut text, "\tx") - 1.).abs() < 1e-4);
    assert!((place(&mut text, "i\tx") - 1.).abs() < 1e-4);
    assert!((place(&mut text, "i\t\tx") - 2.).abs() < 1e-4);
    assert!((place(&mut text, "a long word\tx").fract()) < 1e-3);
}

#[test]
fn a_size_that_gives_no_text_is_an_empty_run_of_width_zero() {
    let (_renderer, mut text) = text_system();
    for size in [0., -3., f32::NAN, f32::INFINITY] {
        for s in ["Hello", SHALOM] {
            let run = shape_with(&mut text, spec(400), size, s);
            assert_eq!((run.glyphs.len(), run.width), (0, 0.), "size {size}");
        }
    }
}

#[test]
fn the_same_spec_gives_the_same_font() {
    let (_renderer, mut text) = text_system();
    assert_eq!(text.font(&spec(400)), text.font(&spec(400)));
    assert_ne!(text.font(&spec(400)), text.font(&spec(700)));
    assert_eq!(text.font(&spec(400)), text.font(&named("segoe ui")), "the font of the system under its name");
}

#[test]
fn a_family_that_is_not_installed_gives_the_platform_font() {
    let (_renderer, mut text) = text_system();
    assert_eq!(text.font(&named("No Such Family Anywhere")), text.font(&FontSpec::default()));
}

#[test]
fn a_family_is_found_by_every_name_its_fonts_have() {
    let (_renderer, mut text) = text_system();
    let platform = text.font(&FontSpec::default());
    let black = text.font(&named("Arial Black"));
    assert_ne!(black, platform, "a family of four styles");
    assert_ne!(black, text.font(&named("Arial")));
    let semibold = text.font(&named("Segoe UI Semibold"));
    assert_eq!(semibold, text.font(&spec(600)), "a family whose name has a weight");
    assert_eq!(text.font(&named("Arial Bold")), text.font(&FontSpec { weight: 700, ..named("Arial") }), "a full name");
}

#[test]
fn a_weight_and_a_style_choose_the_nearest_font() {
    let (_renderer, mut text) = text_system();
    let mut arial = |weight, italic| text.font(&FontSpec { weight, italic, ..named("Arial") });
    let (regular, bold) = (arial(400, false), arial(700, false));
    assert_ne!(regular, bold);
    assert_eq!((arial(100, false), arial(500, false)), (regular, regular));
    assert_eq!((arial(600, false), arial(750, false)), (bold, bold));
    let italic = arial(400, true);
    assert!(italic != regular && italic != arial(700, true));
    let (regular, bold) =
        (shape_with(&mut text, spec(400), 18., "Hello"), shape_with(&mut text, spec(700), 18., "Hello"));
    assert_ne!(regular.width, bold.width);
}

#[test]
fn a_variable_font_has_every_weight_up_to_the_end_of_its_axis() {
    let (_renderer, mut text) = text_system();
    let mut font = |weight| text.font(&FontSpec { weight, ..named("Bahnschrift") });
    let fonts = [300, 400, 450, 500, 700].map(&mut font);
    assert!((0..5).all(|i| (0..i).all(|j| fonts[i] != fonts[j])), "{fonts:?}");
    assert_eq!((font(1), font(1000)), (fonts[0], fonts[4]));
}

/// The system names no font for these, though its font of emoji has some of them.
#[test]
fn an_emoji_that_the_system_does_not_know_is_drawn_if_its_font_has_it() {
    let (_renderer, mut text) = text_system();
    let run = shape_with(&mut text, spec(400), 24., "\u{1f600}\u{1fae9}\u{1f600}");
    let [first, middle, last] = run.glyphs[..] else { panic!("{run:?}") };
    assert_eq!((first.id, first.font), (last.id, last.font));
    // An older Windows has no picture for it, and shows the sign for what it lacks.
    assert!(middle.id == 0 || middle.font == first.font, "{run:?}");
}

#[test]
fn tabular_figures_have_one_advance() {
    let (_renderer, mut text) = text_system();
    let tabular = |family: &str| FontSpec { tabular: true, ..named(family) };
    for family in ["Segoe UI", "Segoe UI Variable Text", "Calibri", "Candara"] {
        let widths = ["1", "7", "0"].map(|s| shape_with(&mut text, tabular(family), 20., s).width);
        assert_eq!((widths[0], widths[1]), (widths[1], widths[2]), "{family}");
        // The kerning stays.
        let kerned = |text: &mut Text, spec| shape_with(text, spec, 20., "AVATAR To").width;
        assert_eq!(kerned(&mut text, tabular(family)), kerned(&mut text, named(family)), "{family}");
    }
}

#[test]
fn ligatures_are_on_unless_the_spec_turns_them_off() {
    let (_renderer, mut text) = text_system();
    let on = shape_with(&mut text, named("Calibri"), 20., "ffi ti");
    let off = shape_with(&mut text, FontSpec { ligatures: false, ..named("Calibri") }, 20., "ffi ti");
    assert!(on.glyphs.len() < 6, "{on:?}");
    assert_eq!(clusters(&off), [0, 1, 2, 3, 4, 5]);
}

#[test]
fn a_font_that_kerns_by_its_old_table_alone_is_kerned() {
    let (_renderer, mut text) = text_system();
    for family in ["Arial", "Times New Roman", "Tahoma"] {
        let mut width = |s: &str| shape_with(&mut text, named(family), 100., s).width;
        let pairs = ["AV", "To", "Yo", "P,", "T.", "Va", "LT", "r."];
        let kerned = pairs.map(|pair| width(pair) < width(&pair[..1]) + width(&pair[1..]));
        assert!(kerned.iter().filter(|&&kerned| kerned).count() > 2, "{family}: {kerned:?}");
    }
}

/// Kerning takes the letters nearer to each other, not the first one out of the text.
#[test]
fn a_kerned_pair_to_the_left_keeps_its_right_edge() {
    let (_renderer, mut text) = text_system();
    let [pair, lamed, bet] =
        ["\u{5dc}\u{5d1}", "\u{5dc}", "\u{5d1}"].map(|s| shape_with(&mut text, named("Segoe UI"), 100., s));
    assert!(pair.width < lamed.width + bet.width, "{pair:?}");
    let [left, right] = pair.glyphs[..] else { panic!("{pair:?}") };
    assert_eq!((left.id, right.id), (bet.glyphs[0].id, lamed.glyphs[0].id));
    assert!(left.x.abs() < 0.01 && (right.x + lamed.width - pair.width).abs() < 0.01, "{pair:?}");
}

#[test]
fn a_character_the_font_lacks_comes_from_another_font() {
    let (_renderer, mut text) = text_system();
    let id = text.font(&FontSpec::default());
    for s in ["a\u{4e2d}", "a\u{915}", "a\u{e01}", "a\u{1f600}", "a\u{ac00}", "a\u{2211}\u{1d538}"] {
        let run = text.shape(id, 18., s);
        assert!(run.glyphs[0].font == id && run.glyphs.last().unwrap().font != id, "{s:?} is from a fallback font");
        assert!(run.glyphs.iter().all(|g| g.id != 0), "{s:?} is drawn");
    }
    let run = text.shape(id, 18., "a\u{10ffff}b");
    assert_eq!((run.glyphs.len(), run.glyphs[1].id), (3, 0), "a character no font has shows the sign for that");
}

#[test]
fn a_bold_text_gets_a_bold_fallback_font() {
    let (_renderer, mut text) = text_system();
    let regular = shape_with(&mut text, spec(400), 18., "\u{4e2d}").glyphs[0].font;
    let bold = shape_with(&mut text, spec(700), 18., "\u{4e2d}").glyphs[0].font;
    assert_ne!(regular, bold);
}

#[test]
fn text_from_given_fonts_never_falls_back_to_a_system_font() {
    let renderer = Renderer::new().unwrap();
    let mut text = Text::with_fonts(&renderer, vec![font_file("arial.ttf")]);
    let id = text.font(&FontSpec::default());
    let run = text.shape(id, 18., "a\u{4e2d}\u{1f600}");
    assert_eq!(run.glyphs.len(), 3);
    assert!(run.glyphs.iter().all(|g| g.font == id), "only the given font is used");
}

/// The bytes of Arial under the name `Qrial`, which no installed font has.
fn app_font() -> Vec<u8> {
    let utf16 = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    let (from, to) = (utf16("Arial"), utf16("Qrial"));
    let mut bytes = font_file("arial.ttf");
    let places: Vec<usize> = (0..bytes.len() - from.len()).filter(|&at| bytes[at..].starts_with(&from)).collect();
    assert!(!places.is_empty());
    places.into_iter().for_each(|at| bytes[at..at + to.len()].copy_from_slice(&to));
    bytes
}

#[test]
fn a_font_of_the_app_is_found_by_name_and_the_system_fills_in_what_it_lacks() {
    let renderer = Renderer::new().unwrap();
    let mut text = Text::with_app_fonts(&renderer, vec![app_font().into(), b"not a font".into()]);
    let id = text.font(&named("Qrial"));
    assert_ne!(id, text.font(&FontSpec::default()));
    let run = text.shape(id, 18., "Hamburg");
    let expected = shape_with(&mut text, named("Arial"), 18., "Hamburg");
    assert!(run.glyphs.iter().all(|g| g.font == id), "the app's font draws its own letters");
    assert_eq!((ids(&run), run.width), (ids(&expected), expected.width));
    assert_eq!(text.font(&FontSpec { weight: 700, ..named("Qrial") }), id, "a weight the app lacks is its nearest one");
    for lacks in ["\u{4e2d}\u{6587}", "\u{1f600}"] {
        let run = text.shape(id, 18., lacks);
        assert!(!run.glyphs.is_empty() && run.glyphs.iter().all(|g| g.id != 0), "{lacks} is drawn");
    }
    let letter = text.shape(id, 18., "H").glyphs[0];
    assert!(text.glyph(key(letter, 18.)).is_some(), "its glyphs are drawn");
}

#[test]
fn a_family_of_the_app_hides_the_installed_one_of_the_same_name() {
    let renderer = Renderer::new().unwrap();
    let bold = |text: &mut Text| shape_with(text, FontSpec { weight: 700, ..named("Arial") }, 18., "Hamburg").width;
    let alone = bold(&mut Text::with_fonts(&renderer, vec![font_file("arial.ttf")]));
    let hidden = bold(&mut Text::with_app_fonts(&renderer, vec![font_file("arial.ttf").into()]));
    assert_eq!(hidden, alone, "the installed bold face is not mixed in");
    assert_ne!(hidden, bold(&mut Text::new(&renderer)));
}

#[test]
fn two_text_systems_with_fonts_of_their_own_live_side_by_side() {
    let renderer = Renderer::new().unwrap();
    let mut first = Text::with_fonts(&renderer, vec![font_file("arial.ttf")]);
    let mut second = Text::with_fonts(&renderer, vec![font_file("times.ttf")]);
    let width = |text: &mut Text| shape_with(text, FontSpec::default(), 18., "Hamburg").width;
    let (a, b) = (width(&mut first), width(&mut second));
    assert_ne!(a, b);
    drop(first);
    assert_eq!(width(&mut second), b);
    let letter = shape_with(&mut second, FontSpec::default(), 18., "H").glyphs[0];
    assert!(second.glyph(key(letter, 18.)).is_some());
}

#[test]
fn with_no_font_every_run_is_empty() {
    let renderer = Renderer::new().unwrap();
    for fonts in [Vec::new(), vec![b"not a font".to_vec()]] {
        let mut text = Text::with_fonts(&renderer, fonts);
        let id = text.font(&FontSpec::default());
        for s in ["Hello", SHALOM, "\n"] {
            let run = text.shape(id, 18., s);
            assert_eq!((run.glyphs.len(), run.width), (0, 0.));
        }
        let glyph = ShapedGlyph { id: 1, x: 0., y: 0., cluster: 0, font: id };
        assert_eq!(text.glyph(key(glyph, 18.)), None);
        text.release();
    }
}

#[test]
fn a_font_that_was_never_asked_for_gives_nothing() {
    let (_renderer, mut text) = text_system();
    let font = FontId(4000);
    assert!(text.shape(font, 18., "Hello").glyphs.is_empty());
    assert_eq!(text.glyph(key(ShapedGlyph { id: 1, x: 0., y: 0., cluster: 0, font }, 18.)), None);
}

#[test]
fn a_glyph_with_no_ink_gives_none() {
    let (_renderer, mut text) = text_system();
    let run = shape_with(&mut text, spec(400), 18., " ");
    assert_eq!(text.glyph(key(run.glyphs[0], 18.)), None);
    assert!(!text.out_of_room());
}

#[test]
fn a_letter_has_a_picture_for_each_phase_and_an_emoji_one_for_all() {
    let (_renderer, mut text) = text_system();
    let mut pictures = |s: &str| {
        let glyph = shape_with(&mut text, spec(400), 24., s).glyphs[0];
        [0, 1, 2, 3].map(|subpixel| text.glyph(GlyphKey { subpixel, ..key(glyph, 24.) }).expect("a picture"))
    };
    assert_eq!(SUBPIXEL_VARIANTS, 4.);
    let letters = pictures("l");
    assert!(letters.iter().all(|p| !p.colored));
    assert!((0..4).all(|i| (0..i).all(|j| letters[i].atlas != letters[j].atlas)));
    let emoji = pictures("\u{1f600}");
    assert!(emoji.iter().all(|p| p.colored && *p == emoji[0]));
}

#[test]
fn a_colour_picture_has_about_the_size_of_the_text() {
    let (_renderer, mut text) = text_system();
    let id = text.font(&FontSpec::default());
    for (size, scale) in [(16f32, 1f32), (24., 1.5), (32., 2.)] {
        let glyph = text.shape(id, size, "\u{1f600}").glyphs[0];
        let picture = text.glyph(GlyphKey { scale_bits: scale.to_bits(), ..key(glyph, size) }).expect("a picture");
        let ratio = f32::from(picture.atlas[3]) / (size * scale);
        assert!((0.9..1.25).contains(&ratio), "{ratio} times the size at {size} px, scale {scale}");
    }
}

#[test]
fn a_glyph_larger_than_the_atlas_gives_none_and_is_not_out_of_room() {
    let (_renderer, mut text) = text_system();
    for (s, size) in [("H", 9000.), ("H", 1e9), ("\u{1f600}", 5000.)] {
        let glyph = shape_with(&mut text, spec(400), size, s).glyphs[0];
        assert_eq!(text.glyph(key(glyph, size)), None);
        assert!(!text.out_of_room());
    }
}

#[test]
fn a_full_mask_atlas_reports_out_of_room_once_and_starts_over_empty() {
    let (_renderer, mut text) = text_system();
    let pixels = vec![1; 4000 * 4000];
    assert!(text.mask(4000, 4000, &pixels).is_some());
    assert!(text.mask(4000, 4000, &pixels).is_none());
    assert!(text.out_of_room());
    assert!(!text.out_of_room(), "reported once");
    text.start_over();
    assert!(text.mask(4000, 4000, &pixels).is_some());
}

#[test]
fn a_full_colour_atlas_starts_over_and_keeps_the_mask_glyphs() {
    let (_renderer, mut text) = text_system();
    let id = text.font(&FontSpec::default());
    let letter = key(text.shape(id, 24., "H").glyphs[0], 24.);
    let before = text.glyph(letter);
    assert!(before.is_some());
    let mut full = false;
    for size in 1000..1010 {
        let emoji = text.shape(id, size as f32, "\u{1f600}").glyphs[0];
        text.glyph(key(emoji, size as f32));
        full |= text.out_of_room();
    }
    assert!(full, "the colour atlas holds only a few emoji this large");
    text.start_over();
    assert_eq!(text.glyph(letter), before, "the mask glyph keeps its place");
    let emoji = text.shape(id, 1000., "\u{1f600}").glyphs[0];
    let first = text.glyph(key(emoji, 1000.)).expect("the emoji after the start over");
    assert_eq!(first.atlas[..2], [0, 0], "the colour atlas starts again at its corner");
}

#[test]
fn after_a_release_every_text_and_glyph_is_as_before() {
    let (_renderer, mut text) = text_system();
    let samples = ["Hello, world 1,234.56", SHALOM, "a\u{4e2d}\u{1f600}", "\u{41f}\u{440}\u{438}\u{432}\u{435}\u{442}"];
    let all = |text: &mut Text| {
        samples.map(|s| {
            let run = shape_with(text, spec(400), 18., s);
            let glyphs: Vec<_> = run.glyphs.iter().map(|&g| text.glyph(key(g, 18.))).collect();
            (run, glyphs)
        })
    };
    let before = all(&mut text);
    text.release();
    assert_eq!(all(&mut text), before);
}
