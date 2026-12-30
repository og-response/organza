use crate::scene::{Instance, KIND_COLOR_GLYPH, KIND_GLYPH, KIND_QUAD};
use crate::text::{AtlasGlyph, FakeText, FontId, FontSpec, GlyphKey, ShapedRun, TextBackend};
use crate::tree::TextNode;
use crate::*;

/// Fake faces that tell the fonts apart: bold glyphs are 1.5 times as wide,
/// and italic lines have a taller ascent.
#[derive(Default)]
struct Faces {
    inner: FakeText,
}

const BOLD: FontId = FontId(700);
const ITALIC: FontId = FontId(1 << 16);

impl TextBackend for Faces {
    fn font(&mut self, spec: &FontSpec) -> FontId {
        self.inner.font(spec)
    }

    fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun {
        let mut run = ShapedRun::default();
        self.shape_into(font, size, text, &mut run);
        run
    }

    fn shape_into(&mut self, font: FontId, size: f32, text: &str, run: &mut ShapedRun) {
        self.inner.shape_into(font, size, text, run);
        if font == BOLD {
            for g in &mut run.glyphs {
                g.x *= 1.5;
            }
            run.width *= 1.5;
        }
        if font == ITALIC {
            run.metrics.ascent += 3.;
        }
    }

    fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph> {
        self.inner.glyph(key)
    }

    fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]> {
        self.inner.mask(width, height, coverage)
    }
}

fn ui_with(backend: Box<dyn TextBackend>, root: El) -> Ui {
    let mut ui = Ui::new(backend, size(200., 200.), 1., root);
    ui.prepare();
    ui
}

fn ui(root: El) -> Ui {
    ui_with(Box::new(FakeText::default()), root)
}

fn all_instances(ui: &Ui) -> Vec<Instance> {
    (0..ui.layer_slots() as u32).filter(|&l| ui.layer_live(l)).flat_map(|l| ui.layer_instances(l).0.to_vec()).collect()
}

fn is_glyph(i: &Instance) -> bool {
    i.kind == KIND_GLYPH || i.kind == KIND_COLOR_GLYPH
}

fn glyphs(ui: &Ui) -> Vec<Instance> {
    all_instances(ui).into_iter().filter(is_glyph).collect()
}

fn glyph_xs(ui: &Ui) -> Vec<f32> {
    glyphs(ui).iter().map(|i| i.rect[0]).collect()
}

fn glyph_ys(ui: &Ui) -> Vec<f32> {
    glyphs(ui).iter().map(|i| i.rect[1]).collect()
}

fn glyph_colors(ui: &Ui) -> Vec<u32> {
    glyphs(ui).iter().map(|i| i.color).collect()
}

fn quads(ui: &Ui) -> Vec<Instance> {
    all_instances(ui).into_iter().filter(|i| i.kind == KIND_QUAD).collect()
}

fn rects(ui: &Ui) -> Vec<[f32; 4]> {
    quads(ui).iter().map(|i| i.rect).collect()
}

fn packed(c: Color) -> u32 {
    c.pack_premul()
}

/// The text node of `id`, for checks inside the crate.
fn text_node(ui: &Ui, id: NodeId) -> &TextNode {
    let n = ui.resolve(id).unwrap();
    ui.nodes[n as usize].text.as_deref().unwrap()
}

fn instances(ui: &Ui) -> Vec<Instance> {
    all_instances(ui)
}

#[test]
fn rich_text_is_one_text_with_the_joined_spans() {
    let s = Slot::default();
    let ui = ui(div().w(200.).child(rich_text(["ab", "cd"]).slot(&s)));
    assert_eq!(ui.text(s.get().unwrap()), Some("abcd"));
}

#[test]
fn rich_text_with_no_spans_is_an_empty_text() {
    let plain = ui(div().w(200.).child(text("")));
    let none: [&str; 0] = [];
    let rich = ui(div().w(200.).child(rich_text(none)));
    assert_eq!(instances(&plain), instances(&rich));
}

#[test]
fn spans_that_set_nothing_emit_the_instances_of_plain_text() {
    let plain = ui(div().w(30.).child(text("aa bb cc").text_size(10.)));
    let splits: [Vec<&str>; 4] =
        [vec!["aa bb cc"], vec!["aa ", "bb cc"], vec!["a", "a bb", " cc"], vec!["", "aa bb cc", ""]];
    for split in splits {
        let rich = ui(div().w(30.).child(rich_text(split.clone()).text_size(10.)));
        assert_eq!(instances(&rich), instances(&plain), "split {split:?}");
        let weighted = ui(div()
            .w(30.)
            .child(rich_text(split.iter().map(|s| span(*s).font_weight(400)).collect::<Vec<_>>()).text_size(10.)));
        assert_eq!(instances(&weighted), instances(&plain), "split {split:?} at the element's own weight");
    }
}

#[test]
fn a_colour_change_inside_a_word_moves_no_glyph() {
    let plain = ui(div().w(100.).child(text("hello").text_size(10.)));
    let red = rgb(0xff0000);
    let rich = ui(div().w(100.).child(rich_text([span("he"), span("ll").text_color(red), span("o")]).text_size(10.)));
    assert_eq!(glyph_xs(&rich), glyph_xs(&plain));
    assert_eq!(glyph_ys(&rich), glyph_ys(&plain));
    let colors = glyph_colors(&rich);
    assert_eq!(colors[0], packed(Color::BLACK));
    assert_eq!(colors[2], packed(red));
    assert_eq!(colors[3], packed(red));
    assert_eq!(colors[4], packed(Color::BLACK));
}

#[test]
fn a_glyph_takes_the_colour_of_the_span_of_its_first_byte() {
    // The combining mark is the second span's first byte; its glyph is that span's colour.
    let red = rgb(0xff0000);
    let rich = ui(div().w(100.).child(rich_text([span("e"), span("\u{301}").text_color(red)]).text_size(10.)));
    assert_eq!(glyph_colors(&rich), vec![packed(Color::BLACK), packed(red)]);
}

#[test]
fn spans_with_other_fonts_follow_each_other_without_a_gap() {
    // Bold glyphs are 7.5 px wide, so "c" starts at 5 + 7.5 = 12.5, drawn at device pixel 12.
    let rich = ui_with(
        Box::new(Faces::default()),
        div().w(100.).child(rich_text([span("a"), span("b").font_weight(700), span("c")]).text_size(10.)),
    );
    assert_eq!(glyph_xs(&rich), vec![0., 5., 12.]);
}

#[test]
fn line_height_and_baseline_come_from_the_elements_font() {
    let plain = ui_with(Box::new(Faces::default()), div().w(100.).child(text("abc").text_size(10.)));
    let bold = ui_with(
        Box::new(Faces::default()),
        div().w(100.).child(rich_text([span("a"), span("b").font_weight(700), span("c")]).text_size(10.)),
    );
    assert_eq!(glyph_ys(&bold), glyph_ys(&plain));
    let italic = ui_with(
        Box::new(Faces::default()),
        div().w(100.).child(rich_text([span("a"), span("b").italic(), span("c")]).text_size(10.)),
    );
    assert_eq!(glyph_ys(&italic), glyph_ys(&plain));
    let only_italic =
        ui_with(Box::new(Faces::default()), div().w(100.).child(rich_text([span("abc").italic()]).text_size(10.)));
    assert_eq!(glyph_ys(&only_italic), glyph_ys(&plain));
}

#[test]
fn a_background_is_one_rectangle_per_line_of_the_span() {
    // "aa bb cc" wraps after "aa bb" (25 px, the space that hangs is not covered) and "cc".
    let green = rgb(0x00ff00);
    let root = div().w(30.).child(rich_text([span("aa bb cc").bg(green)]).text_size(10.).line_height(20.));
    let ui = ui(root);
    assert_eq!(rects(&ui), vec![[0., 0., 25., 20.], [0., 20., 10., 20.]]);
    assert!(quads(&ui).iter().all(|q| q.color == packed(green)));
}

#[test]
fn touching_backgrounds_of_one_colour_are_one_rectangle() {
    let (green, blue) = (rgb(0x00ff00), rgb(0x0000ff));
    let spans = [
        span("aa").bg(green),
        span("bb").bg(green).text_color(blue),
        span("cc").bg(blue),
        span("dd"),
        span("ee").bg(blue),
    ];
    let ui = ui(div().w(200.).child(rich_text(spans).text_size(10.).line_height(20.)));
    assert_eq!(rects(&ui), vec![[0., 0., 20., 20.], [20., 0., 10., 20.], [40., 0., 10., 20.]]);
}

#[test]
fn a_background_lies_under_every_glyph_and_rule() {
    let green = rgb(0x00ff00);
    let ui = ui(div().w(100.).child(rich_text([span("aa").bg(green), span(" bb").underline()]).text_size(10.)));
    let all = all_instances(&ui);
    let last_bg = all.iter().rposition(|i| i.kind == KIND_QUAD && i.color == packed(green)).unwrap();
    let first_other = all.iter().position(|i| !(i.kind == KIND_QUAD && i.color == packed(green))).unwrap();
    assert!(last_bg < first_other, "backgrounds come first");
}

#[test]
fn spaces_and_newlines_only_draw_no_background() {
    let green = rgb(0x00ff00);
    let ui = ui(div().w(100.).child(rich_text([span(" "), span("\n\n").bg(green), span("  ")]).text_size(10.)));
    assert!(quads(&ui).is_empty());
}

#[test]
fn underline_is_drawn_in_each_span_colour() {
    let plain = ui(div().w(100.).child(text("aabb").text_size(10.).underline()));
    let full = rects(&plain)[0];
    let red = rgb(0xff0000);
    let ui = ui(div().w(100.).child(rich_text([span("aa"), span("bb").text_color(red)]).text_size(10.).underline()));
    assert_eq!(rects(&ui), vec![[full[0], full[1], 10., full[3]], [full[0] + 10., full[1], 10., full[3]]]);
    let q = quads(&ui);
    assert_eq!(q[0].color, packed(Color::BLACK));
    assert_eq!(q[1].color, packed(red));
}

#[test]
fn neighbouring_parts_with_one_rule_and_colour_share_one_rule() {
    let plain = ui(div().w(100.).child(text("aabb").text_size(10.).underline()));
    let full = rects(&plain)[0];
    let both = ui(div().w(100.).child(rich_text([span("aa").underline(), span("bb").underline()]).text_size(10.)));
    assert_eq!(rects(&both), vec![full]);
    let split = ui(div().w(100.).child(rich_text([span("aa").underline(), span("bb")]).text_size(10.)));
    assert_eq!(rects(&split), vec![[full[0], full[1], 10., full[3]]]);
}

#[test]
fn line_through_is_drawn_per_span() {
    let plain = ui(div().w(100.).child(text("aabb").text_size(10.).line_through()));
    let full = rects(&plain)[0];
    let ui = ui(div().w(100.).child(rich_text([span("aa"), span("bb").line_through()]).text_size(10.)));
    assert_eq!(rects(&ui), vec![[full[0] + 10., full[1], 10., full[3]]]);
}

#[test]
fn a_wrapped_span_underline_matches_the_plain_underline() {
    let plain = ui(div().w(30.).child(text("aa bb cc").text_size(10.).underline()));
    let red = rgb(0xff0000);
    let ui = ui(div().w(30.).child(rich_text([span("aa bb cc").text_color(red).underline()]).text_size(10.)));
    assert_eq!(rects(&ui), rects(&plain));
    assert!(quads(&ui).iter().all(|q| q.color == packed(red)));
}

#[test]
fn the_ellipsis_has_the_element_colour_and_font() {
    let red = rgb(0xff0000);
    let ui = ui(div().w(28.).child(rich_text([span("aa"), span("aaaa").text_color(red)]).text_size(10.).truncate()));
    let colors = glyph_colors(&ui);
    assert_eq!(
        colors,
        vec![packed(Color::BLACK), packed(Color::BLACK), packed(red), packed(red), packed(Color::BLACK)]
    );
}

#[test]
fn emoji_keep_their_own_colours_at_the_span_alpha() {
    let c = rgba(0x00000080);
    let ui = ui(div().w(100.).child(rich_text([span("\u{1F642}").text_color(c)]).text_size(10.)));
    let g = glyphs(&ui);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].kind, KIND_COLOR_GLYPH);
    assert_eq!(g[0].color, packed(Color::WHITE.opacity(c.a)));
}

#[test]
fn a_letter_split_between_spans_does_not_panic() {
    let text = "e\u{301}\u{1F44D}\u{1F3FD}x";
    for at in text.char_indices().map(|(i, _)| i).chain([text.len()]) {
        let (a, b) = text.split_at(at);
        let s = Slot::default();
        let root = div().w(100.).child(rich_text([span(a), span(b).font_weight(700)]).text_size(10.).slot(&s));
        let ui = ui_with(Box::new(Faces::default()), root);
        assert_eq!(ui.text(s.get().unwrap()), Some(text));
    }
}

#[test]
fn set_rich_text_replaces_the_text_and_the_styles() {
    let s = Slot::default();
    let red = rgb(0xff0000);
    let mut ui = ui(div().w(100.).child(text("ab").text_size(10.).slot(&s)));
    let id = s.get().unwrap();
    ui.set_rich_text(id, [span("xy").text_color(red)]);
    ui.prepare();
    assert_eq!(ui.text(id), Some("xy"));
    assert_eq!(glyph_colors(&ui), vec![packed(red), packed(red)]);
}

#[test]
fn set_text_makes_a_rich_text_plain_even_with_the_same_string() {
    let s = Slot::default();
    let red = rgb(0xff0000);
    let mut page =
        ui(div().w(100.).child(rich_text([span("ab").font_weight(700).text_color(red)]).text_size(10.).slot(&s)));
    let id = s.get().unwrap();
    page.set_text(id, "ab");
    page.prepare();
    let plain = ui(div().w(100.).child(text("ab").text_size(10.)));
    assert_eq!(instances(&page), instances(&plain));
    assert!(text_node(&page, id).spans.is_empty());
}

#[test]
fn set_rich_text_ignores_stale_ids_non_texts_and_input_fields() {
    let s = Slot::default();
    let container = Slot::default();
    let input = Slot::default();
    let mut ui =
        ui(div().w(100.).child(text("ab").slot(&s)).child(div().slot(&container)).child(text_input("cd").slot(&input)));
    let id = s.get().unwrap();
    ui.remove(id);
    ui.set_rich_text(id, [span("zz")]);
    assert_eq!(ui.text(id), None);
    let container = container.get().unwrap();
    ui.set_rich_text(container, [span("zz")]);
    assert_eq!(ui.text(container), None);
    // The field is the input's first child: its text is the input's, so it is not set here.
    let input = input.get().unwrap();
    let field = ui.resolve(input).map(|n| ui.nodes[n as usize].children[0]).unwrap();
    let field = NodeId { idx: field, generation: ui.nodes[field as usize].generation };
    ui.set_rich_text(field, [span("zz")]);
    assert_eq!(ui.input_text(input), Some("cd"));
}

#[test]
fn the_same_spans_again_change_nothing_and_encode_nothing() {
    let s = Slot::default();
    let red = rgb(0xff0000);
    let mut ui = ui(div().w(100.).child(rich_text([span("ab"), span("cd").text_color(red)]).text_size(10.).slot(&s)));
    let id = s.get().unwrap();
    ui.set_rich_text(id, [span("ab"), span("cd").text_color(red)]);
    ui.prepare();
    let stats = ui.stats();
    assert_eq!((stats.layout_runs, stats.layers_encoded, stats.instances_encoded), (0, 0, 0));
}

#[test]
fn a_colour_change_is_patched_without_layout() {
    let s = Slot::default();
    let mut ui = ui(div().w(100.).child(rich_text([span("ab"), span("cd")]).text_size(10.).slot(&s)));
    let id = s.get().unwrap();
    ui.set_rich_text(id, [span("ab"), span("cd").text_color(rgb(0x00ff00))]);
    ui.prepare();
    assert_eq!(ui.stats().layout_runs, 0);
}

#[test]
fn inherited_colour_reaches_spans_without_their_own() {
    let blue = rgb(0x0000ff);
    let green = rgb(0x00ff00);
    let red = rgb(0xff0000);
    let s = Slot::default();
    let mut ui = ui(div()
        .w(100.)
        .child(rich_text([span("a"), span("b").text_color(red)]).text_size(10.).text_color(blue).slot(&s)));
    assert_eq!(glyph_colors(&ui), vec![packed(blue), packed(red)]);
    ui.set_text_color(s.get().unwrap(), green);
    ui.prepare();
    assert_eq!(glyph_colors(&ui), vec![packed(green), packed(red)]);
}

#[test]
fn newlines_break_a_rich_text_like_a_plain_one() {
    let plain = ui(div().w(100.).child(text("a\nbb").text_size(10.)));
    let rich = ui(div()
        .w(100.)
        .child(rich_text([span("a"), span("\n").text_color(rgb(0xff0000)), span("bb")]).text_size(10.)));
    assert_eq!(glyph_xs(&rich), glyph_xs(&plain));
    assert_eq!(glyph_ys(&rich), glyph_ys(&plain));
}

#[test]
fn a_wrapped_rich_text_with_the_same_advances_wraps_like_the_plain_one() {
    let plain = ui(div().w(30.).child(text("aa bb cc dd").text_size(10.)));
    let rich = ui(div().w(30.).child(rich_text(["aa ", "bb cc dd"]).text_size(10.)));
    assert_eq!(glyph_xs(&rich), glyph_xs(&plain));
    assert_eq!(glyph_ys(&rich), glyph_ys(&plain));
}

#[test]
fn a_plain_text_keeps_no_spans() {
    let s = Slot::default();
    let ui = ui(div().w(100.).child(text("abc").slot(&s)));
    assert!(text_node(&ui, s.get().unwrap()).spans.is_empty());
}

#[test]
fn a_text_node_grows_by_at_most_twenty_four_bytes() {
    // Before rich text the fields made 72 bytes. The span slice adds 16, and the text, a `String` in place of a
    // `Box<str>` so that a new text is written into the room of the old one, adds 8 for its capacity.
    const BEFORE: usize = 72;
    assert!(std::mem::size_of::<TextNode>() <= BEFORE + 24);
}

#[test]
fn the_access_tree_gives_the_joined_text() {
    let ui = ui(div().w(100.).child(rich_text(["hello ", "world"]).text_size(10.)));
    let labels: Vec<String> = ui.access_tree().into_iter().map(|n| n.label).collect();
    assert!(labels.iter().any(|l| l == "hello world"), "{labels:?}");
}

#[test]
fn a_nowrap_and_a_limited_rich_text_cut_like_a_plain_one() {
    let plain = ui(div().w(40.).child(text("aaaa bbbb cccc dddd").text_size(10.).line_clamp(2)));
    let rich = ui(div().w(40.).child(rich_text(["aaaa ", "bbbb cccc", " dddd"]).text_size(10.).line_clamp(2)));
    assert_eq!(glyph_xs(&rich), glyph_xs(&plain));
    assert_eq!(glyph_ys(&rich), glyph_ys(&plain));
}

/// The example of docs/GUIDE.md, kept here so that it is compiled and run.
fn guide_paragraph(ui: &mut Ui) {
    let line = rich_text([
        span("Plain, "),
        span("bold").font_weight(FONT_BOLD),
        span(", "),
        span("red").text_color(rgb(0xdc2626)),
        span(" and "),
        span("highlighted").bg(rgb(0xfde68a)),
        span(" words."),
    ])
    .text_size(16.)
    .w(240.);
    let code = rich_text(["Call ", "set_text"]).font_family("Menlo");
    ui.append(ui.root(), div().flex_col().gap(8.).child(line).child(text("Plain text is still text.")).child(code));
}

#[test]
fn the_guide_example_builds_and_draws() {
    let mut page = Ui::new(Box::new(FakeText::default()), size(300., 200.), 1., div());
    guide_paragraph(&mut page);
    page.prepare();
    assert!(glyphs(&page).len() > 20);
}

#[test]
fn a_nowrap_and_a_truncated_rich_text_cut_like_a_plain_one() {
    let plain = ui(div().w(50.).child(text("aaaa bbbb cccc").text_size(10.).truncate()));
    let rich = ui(div().w(50.).child(rich_text(["aaaa ", "bbbb cccc"]).text_size(10.).truncate()));
    assert_eq!(glyph_xs(&rich), glyph_xs(&plain));
    assert_eq!(glyph_ys(&rich), glyph_ys(&plain));
    let plain = ui(div().w(30.).child(text("aaaa bbbb").text_size(10.).whitespace_nowrap()));
    let rich = ui(div().w(30.).child(rich_text(["aaaa", " bbbb"]).text_size(10.).whitespace_nowrap()));
    assert_eq!(glyph_xs(&rich), glyph_xs(&plain));
    assert_eq!(rects(&rich), rects(&plain));
}

#[test]
fn a_colour_change_in_a_wrapped_text_keeps_its_lines_and_runs() {
    let s = Slot::default();
    let green = rgb(0x00ff00);
    let mut page =
        ui(div().w(30.).child(rich_text([span("aa "), span("bb cc")]).text_size(10.).line_height(20.).slot(&s)));
    let id = s.get().unwrap();
    let before = glyph_xs(&page);
    page.set_rich_text(id, [span("aa "), span("bb cc").bg(green)]);
    page.prepare();
    assert_eq!(page.stats().layout_runs, 0);
    assert_eq!(glyph_xs(&page), before);
    assert_eq!(rects(&page), vec![[15., 0., 10., 20.], [0., 20., 10., 20.]]);
    page.set_rich_text(id, [span("aa "), span("bb cc").text_color(rgb(0xff0000))]);
    page.prepare();
    assert_eq!(page.stats().layout_runs, 0);
    assert_eq!(glyph_colors(&page)[3], packed(rgb(0xff0000)));
}

#[test]
fn a_colour_change_in_a_cut_text_keeps_its_lines_and_runs() {
    let s = Slot::default();
    let red = rgb(0xff0000);
    let mut page = ui(div().w(28.).child(rich_text([span("aa"), span("aaaa")]).text_size(10.).truncate().slot(&s)));
    let id = s.get().unwrap();
    page.set_rich_text(id, [span("aa"), span("aaaa").text_color(red)]);
    page.prepare();
    assert_eq!(page.stats().layout_runs, 0);
    assert_eq!(
        glyph_colors(&page),
        vec![packed(Color::BLACK), packed(Color::BLACK), packed(red), packed(red), packed(Color::BLACK)]
    );
}

#[test]
fn set_text_with_the_same_string_keeps_the_lines_of_a_rich_text_in_the_element_font() {
    let s = Slot::default();
    let red = rgb(0xff0000);
    let mut page =
        ui(div().w(30.).child(rich_text([span("aa bb"), span(" cc").text_color(red)]).text_size(10.).slot(&s)));
    let id = s.get().unwrap();
    page.set_text(id, "aa bb cc");
    page.prepare();
    assert_eq!(page.stats().layout_runs, 0);
    assert!(glyph_colors(&page).iter().all(|&c| c == packed(Color::BLACK)));
}

#[test]
fn a_font_change_still_lays_out_the_text() {
    let s = Slot::default();
    let mut page = ui_with(
        Box::new(Faces::default()),
        div().w(30.).child(rich_text([span("aa "), span("bb cc")]).text_size(10.).slot(&s)),
    );
    let id = s.get().unwrap();
    page.set_rich_text(id, [span("aa "), span("bb cc").font_weight(700)]);
    page.prepare();
    assert_eq!(page.stats().layout_runs, 1);
}

#[test]
fn a_span_rule_stops_at_its_last_glyph_under_an_ellipsis() {
    // "aa" and "aa" fill 20 px, the ellipsis 5 px more. The underlined span ends at 20, not 25.
    let plain = ui(div().w(100.).child(text("aaaa").text_size(10.).underline()));
    let full = rects(&plain)[0];
    let ui = ui(div().w(28.).child(rich_text([span("aa"), span("aaaa").underline()]).text_size(10.).truncate()));
    assert_eq!(rects(&ui), vec![[full[0] + 10., full[1], 10., full[3]]]);
}

#[test]
fn an_underlined_element_puts_its_rule_under_the_ellipsis_in_its_own_colour() {
    let red = rgb(0xff0000);
    let ui = ui(div()
        .w(28.)
        .child(rich_text([span("aa"), span("aaaa").text_color(red)]).text_size(10.).underline().truncate()));
    let r = rects(&ui);
    assert_eq!(r.len(), 3);
    assert_eq!(r[0][2], 10.);
    assert_eq!(r[1][2], 10.);
    assert_eq!(r[2][2], 5., "the ellipsis part");
    let q = quads(&ui);
    assert_eq!(q[1].color, packed(red));
    assert_eq!(q[2].color, packed(Color::BLACK));
}

#[test]
fn a_rule_is_drawn_under_an_ellipsis_that_is_alone_on_its_line() {
    for el in [text("gamma").underline(), text("gamma").line_through(), rich_text([span("gamma")]).underline()] {
        let ui = ui(div().w(16.).child(el.text_size(18.).truncate()));
        assert!(instances(&ui).iter().any(|i| i.kind == KIND_QUAD));
    }
}

#[test]
fn a_rich_text_set_again_and_again_composes_into_the_runs_it_let_go() {
    let s = Slot::default();
    let mut ui = ui(div().w(200.).child(text("ab").text_size(10.).slot(&s)));
    let id = s.get().unwrap();
    let run = |ui: &Ui| std::rc::Rc::as_ptr(text_node(ui, id).run.as_ref().unwrap());
    let mut ptrs = Vec::new();
    for word in ["one", "two", "three", "four"] {
        ui.set_rich_text(id, [span(word).font_weight(FONT_BOLD), span(" and more")]);
        ui.prepare();
        ptrs.push(run(&ui));
    }
    assert_eq!(ptrs[2], ptrs[0], "the third text composes into the run the first let go");
    assert_eq!(ptrs[3], ptrs[1]);
    let fresh = ui_with(
        Box::new(FakeText::default()),
        div().w(200.).child(rich_text([span("four").font_weight(FONT_BOLD), span(" and more")]).text_size(10.)),
    );
    let drawn = |ui: &Ui| instances(ui).into_iter().filter(|i| !crate::scene::is_spare(i)).collect::<Vec<_>>();
    assert_eq!(drawn(&ui), drawn(&fresh));
}
