use crate::scene::{Instance, KIND_GLYPH, KIND_QUAD};
use crate::style;
use crate::text::{FakeText, TextAlign, TextStyle};
use crate::*;

fn ui_at(root: El, scale: f32) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 200.), scale, root);
    ui.prepare();
    ui
}

fn ui(root: El) -> Ui {
    ui_at(root, 1.)
}

fn all_instances(ui: &Ui) -> Vec<Instance> {
    (0..ui.layer_slots() as u32)
        .filter(|&l| ui.layer_live(l))
        .flat_map(|l| {
            ui.layer_instances(l).0.iter().filter(|i| !crate::scene::is_spare(i)).copied().collect::<Vec<_>>()
        })
        .collect()
}

/// The x of every glyph, in drawing order.
fn glyph_xs(ui: &Ui) -> Vec<f32> {
    all_instances(ui).iter().filter(|i| i.kind == KIND_GLYPH).map(|i| i.rect[0]).collect()
}

/// The rectangles of every quad, in drawing order.
fn rules(ui: &Ui) -> Vec<[f32; 4]> {
    all_instances(ui).iter().filter(|i| i.kind == KIND_QUAD).map(|i| i.rect).collect()
}

#[test]
fn text_style_starts_left_and_plain() {
    let s = TextStyle::default();
    assert_eq!((s.align, s.underline, s.line_through), (TextAlign::Left, false, false));
}

#[test]
fn center_and_right_shift_each_line_inside_the_box() {
    // Four glyphs of 5 px in a box of 40 px: the line is 20 px wide.
    let plain = |el: El| glyph_xs(&ui(div().w(40.).child(el.text_size(10.))));
    assert_eq!(plain(text("aaaa")), vec![0., 5., 10., 15.]);
    assert_eq!(plain(text("aaaa").text_center()), vec![10., 15., 20., 25.]);
    assert_eq!(plain(text("aaaa").text_right()), vec![20., 25., 30., 35.]);
    assert_eq!(plain(text("aaaa").text_left()), vec![0., 5., 10., 15.]);
}

#[test]
fn a_line_wider_than_the_box_is_not_shifted() {
    let xs = glyph_xs(&ui(div().w(40.).child(text("aaaaaaaaaa").text_size(10.).whitespace_nowrap().text_center())));
    assert_eq!(xs[0], 0.);
}

#[test]
fn each_line_of_a_wrapped_text_is_shifted_on_its_own() {
    // "aa bb" is 25 px and "cc" is 10 px: each centres in the 30 px box. Glyphs snap to
    // whole pixels, and the space draws nothing.
    let xs = glyph_xs(&ui(div().w(30.).child(text("aa bb cc").text_size(10.).text_center())));
    assert_eq!(xs, vec![2., 7., 17., 22., 10., 15.]);
}

#[test]
fn alignment_is_inherited_and_a_nearer_setting_wins() {
    let t = Slot::default();
    let inherited = ui(div().w(40.).text_right().child(div().child(text("aaaa").text_size(10.).slot(&t))));
    assert_eq!(glyph_xs(&inherited)[0], 20.);
    let nearer = ui(div().w(40.).text_right().child(div().text_center().child(text("aaaa").text_size(10.))));
    assert_eq!(glyph_xs(&nearer)[0], 10.);
}

#[test]
fn italic_underline_and_line_through_stay_on_for_the_texts_below() {
    let t = Slot::default();
    let ui =
        ui(div().w(40.).italic().underline().line_through().child(div().child(text("aaaa").text_size(10.).slot(&t))));
    let node = ui.nodes[t.get().unwrap().idx as usize].text.as_ref().unwrap();
    assert!(node.style.font.italic);
    assert!(node.style.underline && node.style.line_through);
    assert_eq!(rules(&ui).len(), 2);
}

#[test]
fn underline_is_a_rule_under_the_baseline() {
    // Size 10: the baseline is at device pixel 11, the rule 1 px below it, 1 px thick.
    let rules = rules(&ui(div().w(40.).child(text("aaaa").text_size(10.).underline())));
    assert_eq!(rules, vec![[0., 12., 20., 1.]]);
}

#[test]
fn line_through_is_a_rule_above_the_baseline() {
    // The rule sits 0.27 em above the baseline: 11 - round(2.7) - floor(1 / 2) = 8.
    let rules = rules(&ui(div().w(40.).child(text("aaaa").text_size(10.).line_through())));
    assert_eq!(rules, vec![[0., 8., 20., 1.]]);
}

#[test]
fn rules_are_measured_in_device_pixels() {
    // At scale 2 the rule is 1 device px thick and 2 px below the baseline at device px 22.
    let under = rules(&ui_at(div().w(40.).child(text("aaaa").text_size(10.).underline()), 2.));
    assert_eq!(under, vec![[0., 12., 20., 0.5]]);
    let through = rules(&ui_at(div().w(40.).child(text("aaaa").text_size(10.).line_through()), 2.));
    assert_eq!(through, vec![[0., 8.5, 20., 0.5]]);
}

#[test]
fn a_large_size_has_a_thicker_rule() {
    // Size 32: 2 px thick, under the baseline at 35 with 3 px of room; through it at 35 - 9 - 1 = 25.
    let under = rules(&ui(div().w(80.).child(text("aa").text_size(32.).underline())));
    assert_eq!(under, vec![[0., 38., 32., 2.]]);
    let through = rules(&ui(div().w(80.).child(text("aa").text_size(32.).line_through())));
    assert_eq!(through, vec![[0., 25., 32., 2.]]);
}

#[test]
fn a_rule_is_as_wide_as_its_line_without_the_hanging_space() {
    // "aa bb" is 25 px on its line. The space after it hangs and is not counted.
    let widths: Vec<f32> =
        rules(&ui(div().w(30.).child(text("aa bb cc").text_size(10.).underline()))).iter().map(|r| r[2]).collect();
    assert_eq!(widths, vec![25., 10.]);
}

#[test]
fn a_cut_line_is_underlined_with_its_ellipsis() {
    // "aaaa" and the ellipsis (5 px) make 25 px. In a box of 28 px the line is right-aligned at 3 px.
    let t = div().w(28.).child(text("aaaaaaaa").text_size(10.).truncate().underline().text_right());
    let ui = ui(t);
    assert_eq!(rules(&ui), vec![[3., 12., 25., 1.]]);
    let xs = glyph_xs(&ui);
    assert_eq!(xs.first(), Some(&3.));
    assert_eq!(xs.last(), Some(&23.), "the ellipsis starts where the line's ellipsis is");
}

#[test]
fn a_hidden_empty_or_zero_size_text_draws_no_rule() {
    let hidden = ui(div().child(text("aa").underline().line_through().hidden()));
    assert!(rules(&hidden).is_empty());
    let empty = ui(div().child(text("").underline().line_through()));
    assert!(rules(&empty).is_empty());
    let zero = ui(div().child(text("aa").text_size(0.).underline()));
    assert!(rules(&zero).is_empty());
}

#[test]
fn an_emoji_line_has_one_rule() {
    assert_eq!(rules(&ui(div().w(80.).child(text("\u{1F600}ok").text_size(10.).underline()))).len(), 1);
}

#[test]
fn each_wrapped_line_has_its_own_rule() {
    assert_eq!(rules(&ui(div().w(40.).child(text("aaa bbb ccc").text_size(10.).underline()))).len(), 2);
}

#[test]
fn a_text_input_ignores_alignment_and_decorations_but_takes_italic() {
    let plain = ui(div().w(100.).child(text_input("aa")));
    let styled = ui(div().w(100.).text_center().underline().line_through().child(text_input("aa")));
    assert_eq!(glyph_xs(&styled), glyph_xs(&plain));
    assert!(rules(&styled).is_empty());
    let t = Slot::default();
    let italic = ui(div().w(100.).italic().child(text_input("aa").slot(&t)));
    let field = italic.nodes[italic.nodes[t.get().unwrap().idx as usize].children[0] as usize].text.as_ref().unwrap();
    assert!(field.style.font.italic);
}

#[test]
fn set_text_keeps_a_centred_line_centred() {
    let t = Slot::default();
    let mut ui = ui(div().w(40.).child(text("aa").text_size(10.).text_center().slot(&t)));
    assert_eq!(glyph_xs(&ui), vec![15., 20.]);
    ui.set_text(t.get().unwrap(), "bb");
    ui.prepare();
    assert_eq!(glyph_xs(&ui), vec![15., 20.]);
    ui.set_text(t.get().unwrap(), "aaaa");
    ui.prepare();
    assert_eq!(glyph_xs(&ui), vec![10., 15., 20., 25.]);
}

#[test]
fn a_change_of_the_box_width_moves_centred_lines() {
    let (d, t) = (Slot::default(), Slot::default());
    let mut ui = ui(div().w(40.).slot(&d).child(text("aa").text_size(10.).text_center().slot(&t)));
    assert_eq!(glyph_xs(&ui), vec![15., 20.]);
    ui.set_style(d.get().unwrap(), |s| s.size.width = style::Dimension::Length(60.));
    ui.prepare();
    assert_eq!(glyph_xs(&ui), vec![25., 30.]);
}
