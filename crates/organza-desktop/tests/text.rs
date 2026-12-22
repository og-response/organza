//! Text drawn without a window: the pixels of a page with text, the shaping
//! of runs, the fonts they come from, and the glyph atlases.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use organza::text::{FakeText, FontSpec, GlyphKey, SUBPIXEL_VARIANTS, ShapedRun, TextBackend};
use organza::{Icon, Ui, icon, rgb, text};
use organza_desktop::{Headless, Renderer, Text, WindowOptions};

const WIDTH: f64 = 240.;
const HEIGHT: f64 = 80.;

/// The files of fonts in `folder` and in those in it.
fn fonts_in(folder: &Path, to: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            fonts_in(&path, to);
        } else if path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("ttf")) {
            to.push(path);
        }
    }
}

/// The files of the system's fonts.
fn system_fonts() -> &'static [PathBuf] {
    static FILES: OnceLock<Vec<PathBuf>> = OnceLock::new();
    FILES.get_or_init(|| {
        let mut files = Vec::new();
        for folder in ["C:/Windows/Fonts", "/System/Library/Fonts", "/usr/share/fonts"] {
            fonts_in(Path::new(folder), &mut files);
        }
        files.sort();
        files
    })
}

/// The bytes of a font of the system: one like Helvetica when there is one, or else the first.
fn system_font() -> &'static [u8] {
    const LIKE_HELVETICA: [&str; 3] = ["arial.ttf", "liberationsans-regular.ttf", "dejavusans.ttf"];
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let name = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let named = |like: &str| system_fonts().iter().find(|path| name(path) == like);
        let like = LIKE_HELVETICA.into_iter().find_map(named);
        fs::read(like.or(system_fonts().first()).expect("the system has a font")).expect("the font bytes")
    })
}

fn u16_at(bytes: &[u8], at: usize) -> usize {
    bytes[at..at + 2].iter().fold(0, |number, &byte| number << 8 | usize::from(byte))
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    u16_at(bytes, at) << 16 | u16_at(bytes, at + 2)
}

/// A table of a file of one font.
fn table<'a>(font: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    let entry = |i: usize| &font[12 + 16 * i..28 + 16 * i];
    let entry = (0..u16_at(font, 4)).map(entry).find(|entry| entry.starts_with(tag))?;
    font.get(u32_at(entry, 8)..)?.get(..u32_at(entry, 12))
}

/// The name of the family of a font, in the English of Windows, which every file has.
fn family_of(font: &[u8]) -> Option<String> {
    const WINDOWS: usize = 3;
    const ENGLISH: usize = 0x409;
    const FAMILY: usize = 1;
    let names = table(font, b"name")?;
    let field = |i: usize, at: usize| u16_at(names, 6 + 12 * i + 2 * at);
    let is_family = |&i: &usize| (field(i, 0), field(i, 2), field(i, 3)) == (WINDOWS, ENGLISH, FAMILY);
    let i = (0..u16_at(names, 2)).find(is_family)?;
    let start = u16_at(names, 4) + field(i, 5);
    let units: Vec<u16> = (0..field(i, 4) / 2).map(|unit| u16_at(names, start + 2 * unit) as u16).collect();
    String::from_utf16(&units).ok()
}

/// The usual and the greatest weight of a font whose weight varies.
fn weights_of(font: &[u8]) -> Option<(u16, u16)> {
    let axes = table(font, b"fvar")?;
    let (first, count, size) = (u16_at(axes, 4), u16_at(axes, 8), u16_at(axes, 10));
    let axis = (0..count).map(|i| &axes[first + i * size..][..size]).find(|axis| axis.starts_with(b"wght"))?;
    Some((u16_at(axis, 8) as u16, u16_at(axis, 12) as u16))
}

fn options() -> WindowOptions {
    WindowOptions { width: WIDTH, height: HEIGHT, ..Default::default() }
}

/// An app whose root shows `el`, with text from the system's fonts.
fn page(scale: f64, el: impl Fn() -> organza::El + 'static) -> Headless {
    Headless::new(&options(), scale, move |ui: &mut Ui| {
        let root = ui.root();
        ui.append(root, el().absolute().left(10.).top(10.));
        Box::new(())
    })
    .expect("a headless app")
}

/// A headless app whose text comes from the fonts `Text::with_fonts` is given.
fn page_with_fonts(fonts: Vec<Vec<u8>>, el: impl Fn() -> organza::El + 'static) -> Headless {
    Headless::with_text(
        &options(),
        1.,
        move |r: &Renderer| Box::new(Text::with_fonts(r, fonts)),
        move |ui: &mut Ui| {
            let root = ui.root();
            ui.append(root, el().absolute().left(10.).top(10.));
            Box::new(())
        },
    )
    .expect("a headless app")
}

fn white() -> [u8; 4] {
    [255, 255, 255, 255]
}

/// A renderer and a text system with the system's fonts.
fn text_system() -> (Renderer, Text) {
    let renderer = Renderer::new().expect("a renderer");
    let text = Text::new(&renderer);
    (renderer, text)
}

/// A spec for the UI font at `weight`, upright and proportional.
fn spec(weight: u16) -> FontSpec {
    FontSpec { weight, ..Default::default() }
}

fn shape_with(text: &mut Text, font: FontSpec, size: f32, s: &str) -> ShapedRun {
    let id = text.font(&font);
    text.shape(id, size, s)
}

#[test]
fn a_text_node_draws_its_colour_where_the_letters_are_at_three_scales() {
    let ink = rgb(0x1040c0);
    for scale in [1., 1.5, 2.] {
        let mut app = page(scale, move || text("Hello").text_size(24.).text_color(ink));
        let bytes = app.pixels().unwrap();
        let mut best = 0.0f32;
        let mut inked = 0;
        for p in bytes.as_chunks::<4>().0.iter() {
            if *p == white() {
                continue;
            }
            inked += 1;
            // Premultiplied over white: each channel is cover * ink + (1 - cover) * 255.
            let cover = (255. - p[2] as f32) / (255. - 0x10 as f32);
            best = best.max(cover);
            let blue = 255. - cover * (255. - 0xc0 as f32);
            assert!((p[0] as f32 - blue).abs() <= 3., "scale {scale}: a pixel is not the ink colour mixed with white");
        }
        assert!(inked > 100, "scale {scale}: the letters are drawn");
        assert!(best > 0.95, "scale {scale}: some pixels are the full ink colour");
    }
}

#[test]
fn empty_text_and_text_of_spaces_draw_nothing() {
    let mut app = page(1., || text("").text_size(24.).text_color(rgb(0)));
    assert!(app.pixels().unwrap().as_chunks::<4>().0.iter().all(|p| *p == white()));
    let mut app = page(1., || text("   ").text_size(24.).text_color(rgb(0)));
    assert!(app.pixels().unwrap().as_chunks::<4>().0.iter().all(|p| *p == white()));
}

#[test]
fn an_emoji_keeps_its_colours_whatever_the_text_colour() {
    let red = page(1., || text("\u{1F600}").text_size(32.).text_color(rgb(0xff0000))).pixels().unwrap();
    let blue = page(1., || text("\u{1F600}").text_size(32.).text_color(rgb(0x0000ff))).pixels().unwrap();
    assert_eq!(red, blue, "the text colour does not tint an emoji");
    let coloured = red.as_chunks::<4>().0.iter().any(|p| p[0] != p[1] || p[1] != p[2]);
    assert!(coloured, "the emoji has colours of its own");
}

#[test]
fn a_glyph_at_a_quarter_pixel_phase_moves_its_ink() {
    let at = |left: f32| {
        Headless::new(&options(), 1., move |ui: &mut Ui| {
            let root = ui.root();
            ui.append(root, text("l").text_size(24.).text_color(rgb(0)).absolute().left(left).top(10.));
            Box::new(())
        })
        .unwrap()
        .pixels()
        .unwrap()
    };
    assert_ne!(at(10.), at(10.25), "a phase of a quarter pixel draws the letter somewhere else");
}

#[test]
fn an_icon_is_drawn_through_the_mask_atlas() {
    let mut app = Headless::new(&options(), 1., |ui: &mut Ui| {
        let root = ui.root();
        let check = ui.add_icon(Icon::from_svg(organza::icons::CHECK).expect("an icon"));
        ui.append(root, icon(check).w(24.).h(24.).absolute().left(10.).top(10.));
        Box::new(())
    })
    .unwrap();
    assert!(app.pixels().unwrap().as_chunks::<4>().0.iter().any(|p| *p != white()), "the icon shows");
}

#[test]
fn glyphs_are_in_visual_order_from_left_to_right() {
    let (_renderer, mut text) = text_system();
    let run = shape_with(&mut text, spec(400), 18., "Hello, world");
    assert!(run.glyphs.len() > 5);
    assert!(run.glyphs.windows(2).all(|w| w[0].x <= w[1].x), "x never falls");
}

#[test]
fn right_to_left_and_mixed_runs_are_in_visual_order() {
    let (_renderer, mut text) = text_system();
    for s in [
        "\u{5E9}\u{5DC}\u{5D5}\u{5DD}",
        "\u{200d}\u{627}\u{378}.\u{1F1F7}\u{5DC}.\u{202e}\u{627}\u{631}\u{645}\u{202e}",
    ] {
        let run = shape_with(&mut text, spec(400), 96., s);
        assert!(run.glyphs.windows(2).all(|w| w[0].x <= w[1].x), "x never falls in {s:?}");
    }
}

#[test]
fn width_is_the_sum_of_the_advances_and_doubles_with_the_size() {
    let (renderer, system) = text_system();
    let file = Text::with_fonts(&renderer, vec![system_font().to_vec()]);
    // The interface font of macOS sets small letters further apart by design, so its width does not double.
    for (mut text, doubles) in [(system, !cfg!(target_os = "macos")), (file, true)] {
        let small = shape_with(&mut text, spec(400), 10., "Hello");
        let large = shape_with(&mut text, spec(400), 20., "Hello");
        assert!(small.width > 0.);
        let off = (large.width - 2. * small.width).abs();
        assert!(off <= 0.1 || !doubles, "{} is twice {}", large.width, small.width);
        let last = small.glyphs.last().unwrap();
        assert!(small.width > last.x, "the run ends after its last glyph starts");
    }
}

#[test]
fn a_right_to_left_word_has_its_first_character_at_the_right() {
    let (_renderer, mut text) = text_system();
    let run = shape_with(&mut text, spec(400), 24., "\u{5E9}\u{5DC}\u{5D5}\u{5DD}");
    let first = run.glyphs.iter().find(|g| g.cluster == 0).expect("the first character");
    assert!(run.glyphs.iter().all(|g| g.x <= first.x), "the first character is the rightmost");
}

#[test]
fn every_cluster_starts_a_character() {
    let (_renderer, mut text) = text_system();
    for s in ["e\u{301}x", "\u{5E9}\u{5DC}\u{5D5}\u{5DD}", "a\u{1F642}b", "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}"]
    {
        let run = shape_with(&mut text, spec(400), 16., s);
        for g in &run.glyphs {
            let at = g.cluster as usize;
            assert!(at < s.len() && s.is_char_boundary(at), "{at} in {s:?} starts a character");
        }
    }
}

#[test]
fn the_metrics_are_positive_and_the_same_for_empty_and_fallback_text() {
    let (_renderer, mut text) = text_system();
    let empty = shape_with(&mut text, spec(400), 16., "").metrics;
    let latin = shape_with(&mut text, spec(400), 16., "Hi").metrics;
    let fallback = shape_with(&mut text, spec(400), 16., "\u{4E2D}\u{6587}").metrics;
    assert!(empty.ascent > 0. && empty.descent > 0.);
    assert_eq!(empty, latin);
    assert_eq!(empty, fallback);
}

#[test]
fn no_string_panics_and_every_run_has_a_width() {
    let (_renderer, mut text) = text_system();
    let long = "a".repeat(10_000);
    let samples = [
        "a\nb",
        "a\r\nb",
        "x\u{2029}y",
        "\u{5E9}\u{5DC}\nabc",
        "abc\u{5E9}\u{5DC}\u{2029}def",
        "\t\u{7}\u{1b}\u{0}",
        "\u{301}",
        "\u{200D}",
        "\u{E0000}\u{10FFFF}",
        "\u{1F600}\u{1F468}\u{200D}\u{1F469}\u{1F3FD}",
        long.as_str(),
    ];
    for s in samples {
        let run = shape_with(&mut text, spec(400), 14., s);
        assert!(run.width.is_finite() && run.width >= 0., "{s:?} has a width");
    }
}

#[test]
fn a_size_that_gives_no_text_is_an_empty_run_of_width_zero() {
    let (_renderer, mut text) = text_system();
    for size in [0., -3., f32::NAN, f32::INFINITY] {
        let run = shape_with(&mut text, spec(400), size, "Hello");
        assert!(run.glyphs.is_empty(), "size {size}");
        assert_eq!(run.width, 0., "size {size}");
    }
}

#[test]
fn the_same_spec_gives_the_same_font() {
    let (_renderer, mut text) = text_system();
    assert_eq!(text.font(&spec(400)), text.font(&spec(400)));
    assert_ne!(text.font(&spec(400)), text.font(&spec(700)));
}

#[test]
fn a_family_that_is_not_installed_gives_the_platform_font() {
    let (_renderer, mut text) = text_system();
    let missing = FontSpec { family: Some("No Such Family Anywhere".into()), ..Default::default() };
    let a = shape_with(&mut text, missing, 18., "Hello");
    let b = shape_with(&mut text, FontSpec::default(), 18., "Hello");
    assert_eq!(a.width, b.width);
    assert_eq!(a.glyphs.iter().map(|g| g.id).collect::<Vec<_>>(), b.glyphs.iter().map(|g| g.id).collect::<Vec<_>>());
}

#[test]
fn bold_is_a_different_face_from_regular() {
    let (_renderer, mut text) = text_system();
    let regular = shape_with(&mut text, spec(400), 18., "Hello world");
    let bold = shape_with(&mut text, spec(700), 18., "Hello world");
    assert_ne!(regular.width, bold.width);
}

#[test]
fn tabular_figures_have_one_advance() {
    let (_renderer, mut text) = text_system();
    let tabular = FontSpec { tabular: true, ..Default::default() };
    let one = shape_with(&mut text, tabular.clone(), 20., "1");
    let seven = shape_with(&mut text, tabular, 20., "7");
    assert_eq!(one.width, seven.width);
}

#[test]
fn a_character_the_font_lacks_comes_from_another_font() {
    let (_renderer, mut text) = text_system();
    let id = text.font(&FontSpec::default());
    let run = text.shape(id, 18., "a\u{4E2D}");
    assert!(run.glyphs.iter().any(|g| g.font != id), "the Chinese character is from a fallback font");
}

#[test]
fn text_from_given_fonts_never_falls_back_to_a_system_font() {
    let renderer = Renderer::new().unwrap();
    let mut text = Text::with_fonts(&renderer, vec![system_font().to_vec()]);
    let id = text.font(&FontSpec::default());
    let run = text.shape(id, 18., "a\u{4E2D}");
    assert!(!run.glyphs.is_empty());
    assert!(run.glyphs.iter().all(|g| g.font == id), "only the given font is used");
}

/// The bytes of [`system_font`] with its family renamed, so that no installed
/// font has the name: the names of the file are UTF-16, and the new one is as long.
fn app_font() -> (Vec<u8>, String) {
    let name = family_of(system_font()).expect("a name");
    let renamed = format!("Q{}", &name[name.chars().next().expect("a name").len_utf8()..]);
    let utf16 = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    let (from, to) = (utf16(&name), utf16(&renamed));
    assert_eq!(from.len(), to.len());
    let mut bytes = system_font().to_vec();
    let places: Vec<usize> =
        bytes.windows(from.len()).enumerate().filter(|(_, w)| *w == from).map(|(i, _)| i).collect();
    for at in places {
        bytes[at..at + to.len()].copy_from_slice(&to);
    }
    (bytes, renamed)
}

#[test]
fn a_font_of_the_app_is_found_by_name_and_the_system_fills_in_what_it_lacks() {
    let (bytes, name) = app_font();
    let renderer = Renderer::new().unwrap();
    let mut text = Text::with_app_fonts(&renderer, vec![bytes.into(), b"not a font".into()]);
    let mut alone = Text::with_fonts(&renderer, vec![system_font().to_vec()]);
    let ours = FontSpec { family: Some(name.as_str().into()), ..Default::default() };
    let id = text.font(&ours);
    let run = text.shape(id, 18., "Hamburg");
    let expected = shape_with(&mut alone, spec(400), 18., "Hamburg");
    let ids = |run: &ShapedRun| run.glyphs.iter().map(|g| g.id).collect::<Vec<_>>();
    assert!(run.glyphs.iter().all(|g| g.font == id), "the app's font draws its own letters");
    assert_eq!((ids(&run), run.width), (ids(&expected), expected.width));
    let medium = text.font(&FontSpec { weight: 500, ..ours });
    let run = text.shape(medium, 18., "Hamburg, 5%");
    assert!(run.glyphs.iter().all(|g| g.font == medium), "a weight the app does not ship is its nearest one");
    for lacks in ["\u{4E2D}\u{6587}", "\u{1F600}"] {
        let run = text.shape(id, 18., lacks);
        assert!(!run.glyphs.is_empty() && run.glyphs.iter().all(|g| g.id != 0), "{lacks} is drawn");
    }
}

/// A family of one variable font whose weight changes its widths, and the greatest weight of its axis, which is below
/// 1000.
fn variable_family(text: &mut Text) -> Option<(String, u16)> {
    let fonts: Vec<_> = system_fonts()
        .iter()
        .filter_map(|file| fs::read(file).ok())
        .filter_map(|font| Some((family_of(&font)?, weights_of(&font))))
        .collect();
    fonts.iter().find_map(|(name, weights)| {
        let (own, max) = (*weights)?;
        let is_alone = fonts.iter().filter(|(other, _)| other == name).count() == 1;
        let mut width = |weight| {
            let spec = FontSpec { family: Some(name.as_str().into()), weight, ..Default::default() };
            shape_with(text, spec, 100., "Hamburg").width
        };
        (is_alone && max < 1000 && width(max) != width(own)).then(|| (name.clone(), max))
    })
}

#[test]
fn a_weight_past_the_axis_of_a_variable_font_is_the_end_of_the_axis() {
    let (_renderer, mut text) = text_system();
    let found = variable_family(&mut text);
    assert!(found.is_some() || !cfg!(windows), "Windows ships a variable font");
    let Some((name, max)) = found else { return };
    let mut width = |weight| {
        let spec = FontSpec { family: Some(name.as_str().into()), weight, ..Default::default() };
        shape_with(&mut text, spec, 100., "Hamburg").width
    };
    assert_eq!(width(1000), width(max), "{name}");
}

#[test]
fn a_family_of_the_app_hides_the_installed_one_of_the_same_name() {
    let renderer = Renderer::new().unwrap();
    let name = family_of(system_font()).expect("a name");
    let bold = |text: &mut Text| {
        shape_with(
            text,
            FontSpec { family: Some(name.as_str().into()), weight: 700, ..Default::default() },
            18.,
            "Hamburg",
        )
        .width
    };
    let alone = bold(&mut Text::with_fonts(&renderer, vec![system_font().to_vec()]));
    let hidden = bold(&mut Text::with_app_fonts(&renderer, vec![system_font().into()]));
    assert_eq!(hidden, alone, "the installed bold face is not mixed in");
}

#[test]
fn with_no_font_every_run_is_empty_and_a_page_still_draws() {
    let renderer = Renderer::new().unwrap();
    for fonts in [Vec::new(), vec![b"not a font".to_vec()]] {
        let mut text = Text::with_fonts(&renderer, fonts);
        let id = text.font(&FontSpec::default());
        let run = text.shape(id, 18., "Hello");
        assert!(run.glyphs.is_empty());
        assert_eq!(run.width, 0.);
    }
    let mut app = page_with_fonts(Vec::new(), || text("Hello").text_size(20.).text_color(rgb(0)));
    assert!(app.pixels().is_ok());
}

#[test]
fn a_glyph_with_no_ink_gives_none() {
    let (_renderer, mut text) = text_system();
    let id = text.font(&FontSpec::default());
    let run = text.shape(id, 18., " ");
    let key = GlyphKey {
        font: run.glyphs[0].font,
        glyph: run.glyphs[0].id,
        size_bits: 18f32.to_bits(),
        scale_bits: 1f32.to_bits(),
        subpixel: 0,
    };
    assert_eq!(text.glyph(key), None);
}

#[test]
fn a_colour_glyph_is_one_picture_for_every_phase() {
    let (_renderer, mut text) = text_system();
    let id = text.font(&FontSpec::default());
    let run = text.shape(id, 24., "\u{1F600}");
    let glyph = run.glyphs[0];
    let pictures: Vec<_> = (0..SUBPIXEL_VARIANTS as u8)
        .map(|subpixel| {
            text.glyph(GlyphKey {
                font: glyph.font,
                glyph: glyph.id,
                size_bits: 24f32.to_bits(),
                scale_bits: 1f32.to_bits(),
                subpixel,
            })
        })
        .collect();
    let first = pictures[0].expect("a picture");
    assert!(first.colored);
    assert!(pictures.iter().all(|p| *p == Some(first)));
}

#[test]
fn a_colour_picture_has_about_the_size_of_the_text() {
    let (_renderer, mut text) = text_system();
    let id = text.font(&FontSpec::default());
    for (size, scale) in [(16f32, 1f32), (24., 1.5), (32., 2.)] {
        let glyph = text.shape(id, size, "\u{1F600}").glyphs[0];
        let key = GlyphKey { scale_bits: scale.to_bits(), ..glyph_key(glyph, size) };
        let picture = text.glyph(key).expect("a picture");
        // Noto's emoji are 1.17 times the text's size by design, Segoe's 1. So are Apple's from 24 pixels on,
        // and macOS draws them up to 1.25 times as large in smaller text.
        let design = if cfg!(target_os = "macos") && size < 24. { 1.25 } else { 1. };
        let ratio = picture.atlas[3] as f32 / (size * scale * design);
        assert!((0.9..1.25).contains(&ratio), "{ratio} times the size at {size} px, scale {scale}");
    }
}

#[test]
fn a_multi_part_emoji_is_one_cluster() {
    let (_renderer, mut text) = text_system();
    let run = shape_with(&mut text, spec(400), 24., "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}");
    assert!(run.glyphs.iter().all(|g| g.cluster == 0), "every glyph belongs to the first cluster");
}

#[test]
fn a_glyph_larger_than_the_atlas_gives_none_and_is_not_out_of_room() {
    let (_renderer, mut text) = text_system();
    let id = text.font(&FontSpec::default());
    let run = text.shape(id, 9000., "H");
    let glyph = run.glyphs[0];
    let key = GlyphKey {
        font: glyph.font,
        glyph: glyph.id,
        size_bits: 9000f32.to_bits(),
        scale_bits: 1f32.to_bits(),
        subpixel: 0,
    };
    assert_eq!(text.glyph(key), None);
    assert!(!text.out_of_room());
}

#[test]
fn a_mask_puts_its_coverage_in_the_atlas() {
    let (_renderer, mut text) = text_system();
    let place = text.mask(4, 4, &[255; 16]).expect("room");
    assert_eq!(&place[2..], &[4, 4]);
}

#[test]
fn a_full_mask_atlas_reports_out_of_room_once_and_starts_over_empty() {
    let (_renderer, mut text) = text_system();
    assert!(text.mask(4000, 4000, &vec![1; 4000 * 4000]).is_some());
    assert!(text.mask(4000, 4000, &vec![1; 4000 * 4000]).is_none());
    assert!(text.out_of_room());
    assert!(!text.out_of_room(), "reported once");
    text.start_over();
    assert!(text.mask(4000, 4000, &vec![1; 4000 * 4000]).is_some());
}

fn glyph_key(glyph: organza::text::ShapedGlyph, size: f32) -> GlyphKey {
    GlyphKey { font: glyph.font, glyph: glyph.id, size_bits: size.to_bits(), scale_bits: 1f32.to_bits(), subpixel: 0 }
}

#[test]
fn a_full_colour_atlas_starts_over_and_keeps_the_mask_glyphs() {
    let (_renderer, mut text) = text_system();
    let id = text.font(&FontSpec::default());
    let letter = text.shape(id, 24., "H").glyphs[0];
    let letter_key = glyph_key(letter, 24.);
    let before = text.glyph(letter_key);
    assert!(before.is_some());
    let mut full = false;
    for size in 1000..1010 {
        let emoji = text.shape(id, size as f32, "\u{1F600}").glyphs[0];
        text.glyph(glyph_key(emoji, size as f32));
        full |= text.out_of_room();
    }
    assert!(full, "the colour atlas holds only a few emoji this large");
    text.start_over();
    assert_eq!(text.glyph(letter_key), before, "the mask glyph keeps its place");
    let emoji = text.shape(id, 1000., "\u{1F600}").glyphs[0];
    let first = text.glyph(glyph_key(emoji, 1000.)).expect("the emoji after the start over");
    assert_eq!(first.atlas[..2], [0, 0], "the colour atlas starts again at its corner");
}

#[test]
fn a_frame_after_the_atlas_grew_matches_a_fresh_app() {
    /// Adds the lines `from..to` of a page of text at many sizes, so the mask atlas grows.
    fn lines(ui: &mut Ui, from: usize, to: usize) {
        let root = ui.root();
        for i in from..to {
            let size = 8. + (i % 9) as f32 * 2.;
            let el = text(format!("Glyph {i} grows"))
                .text_size(size)
                .text_color(rgb(0))
                .absolute()
                .left(4.)
                .top(4. + i as f32 * 2.);
            ui.append(root, el);
        }
    }
    let big = WindowOptions { width: 600., height: 700., ..Default::default() };
    let mut grown = Headless::new(&big, 1., |ui| {
        lines(ui, 0, 2);
        Box::new(())
    })
    .unwrap();
    grown.pixels().unwrap();
    lines(grown.ui(), 2, 300);
    let after = grown.pixels().unwrap();
    let mut fresh = Headless::new(&big, 1., |ui| {
        lines(ui, 0, 300);
        Box::new(())
    })
    .unwrap();
    assert!(after == fresh.pixels().unwrap(), "the grown atlas draws the same pixels");
}

#[test]
fn a_headless_app_with_the_fake_backend_draws() {
    let mut app = Headless::with_text(
        &options(),
        1.,
        |_: &Renderer| Box::new(FakeText::default()),
        |ui| {
            let root = ui.root();
            ui.append(root, text("Hello").text_size(12.).absolute().left(4.).top(4.));
            Box::new(())
        },
    )
    .unwrap();
    assert_eq!(app.pixels().unwrap().len(), (WIDTH as usize) * (HEIGHT as usize) * 4);
}
