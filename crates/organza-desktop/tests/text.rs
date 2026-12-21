//! Text drawn headless with wgpu: the pixels of a page with text, the shaping
//! of runs, the fonts they come from, and the glyph atlases.

use std::sync::OnceLock;

use cosmic_text::FontSystem;
use organza::text::{FakeText, FontSpec, GlyphKey, SUBPIXEL_VARIANTS, ShapedRun, TextBackend};
use organza::{Icon, Ui, icon, rgb, text};
use organza_desktop::{Headless, Renderer, Text, WindowOptions};

const WIDTH: f64 = 240.;
const HEIGHT: f64 = 80.;

/// The bytes of one face of the system's fonts, found through the system
/// database once: a Helvetica-like face when there is one, else the first.
fn system_font() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let system = FontSystem::new();
        let db = system.db();
        let faces: Vec<_> =
            db.faces().map(|f| (f.id, f.families.first().map(|n| n.0.clone()).unwrap_or_default())).collect();
        let (id, _) = faces
            .iter()
            .find(|(_, name)| name.contains("Helvetica") || name.contains("Arial"))
            .or(faces.first())
            .expect("the system has a font");
        db.with_face_data(*id, |data, _| data.to_vec()).expect("the font bytes")
    })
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
    let renderer = Renderer::new().expect("a wgpu renderer");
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
    let (_renderer, mut text) = text_system();
    let small = shape_with(&mut text, spec(400), 10., "Hello");
    let large = shape_with(&mut text, spec(400), 20., "Hello");
    assert!(small.width > 0.);
    assert!((large.width - 2. * small.width).abs() <= 0.1, "{} is twice {}", large.width, small.width);
    let last = small.glyphs.last().unwrap();
    assert!(small.width > last.x, "the run ends after its last glyph starts");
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
    let mut db = FontSystem::new_with_locale_and_db("en-US".into(), Default::default());
    db.db_mut().load_font_data(system_font().to_vec());
    let name = db.db().faces().next().expect("a face").families[0].0.clone();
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

/// A family of one upright variable font whose weight changes its widths, and
/// the greatest weight of its axis, which is below 1000.
fn variable_family(text: &mut Text) -> Option<(String, u16)> {
    let mut system = FontSystem::new();
    let faces: Vec<_> = system.db().faces().map(|f| (f.id, f.weight, f.families[0].0.clone())).collect();
    faces.iter().find_map(|(id, own, name)| {
        if faces.iter().filter(|(_, _, other)| other == name).count() != 1 {
            return None;
        }
        let font = system.get_font(*id, *own)?;
        let max = font.as_swash().variations().find_by_tag(u32::from_be_bytes(*b"wght"))?.max_value() as u16;
        let mut width = |weight| {
            let spec = FontSpec { family: Some(name.as_str().into()), weight, ..Default::default() };
            shape_with(text, spec, 100., "Hamburg").width
        };
        (max < 1000 && width(max) != width(own.0)).then(|| (name.clone(), max))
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
    let system = FontSystem::new();
    let name = system
        .db()
        .faces()
        .map(|f| f.families[0].0.clone())
        .find(|name| name.contains("Helvetica") || name.contains("Arial"))
        .or_else(|| system.db().faces().next().map(|f| f.families[0].0.clone()))
        .expect("a font");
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
        // Noto's emoji are 1.17 times the text's size by design, Apple's and Segoe's 1.
        let ratio = picture.atlas[3] as f32 / (size * scale);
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
