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

/// "aaaa" at size 10, so 5 px a glyph, with `el` around it.
fn spaced(spacing: f32) -> El {
    text("aaaa").text_size(10.).letter_spacing(spacing)
}

#[test]
fn letter_spacing_follows_each_character_and_is_part_of_the_width() {
    let t = Slot::default();
    let ui = ui(div().flex_row().child(spaced(2.).slot(&t)));
    assert_eq!(glyph_xs(&ui), vec![0., 7., 14., 21.]);
    assert_eq!(ui.bounds(t.get().unwrap()).unwrap().w, 28., "the last character has its space too");
}

#[test]
fn letter_spacing_is_inherited_as_a_length_and_zero_takes_it_away() {
    let big = ui(div().text_size(10.).letter_spacing(2.).child(div().child(text("aa").text_size(20.))));
    assert_eq!(glyph_xs(&big), vec![0., 12.]);
    let none = ui(div().letter_spacing(2.).child(spaced(0.)));
    assert_eq!(glyph_xs(&none), vec![0., 5., 10., 15.]);
}

#[test]
fn a_negative_spacing_stops_where_the_characters_meet() {
    assert_eq!(glyph_xs(&ui(div().child(spaced(-1.)))), vec![0., 4., 8., 12.]);
    assert_eq!(glyph_xs(&ui(div().child(spaced(-50.)))), vec![0.; 4]);
    assert_eq!(glyph_xs(&ui(div().child(spaced(f32::NAN)))), vec![0., 5., 10., 15.]);
}

#[test]
fn letter_spacing_moves_the_wrap_and_the_ellipsis() {
    let lines = |spacing: f32, width: f32| {
        let t = Slot::default();
        let el = text("aa bb").text_size(10.).line_height(10.).letter_spacing(spacing);
        let ui = ui(div().w(width).child(el.slot(&t)));
        ui.bounds(t.get().unwrap()).unwrap().h / 10.
    };
    assert_eq!((lines(0., 30.), lines(2., 30.), lines(2., 35.)), (1., 2., 1.));
    // Ten glyphs and their spaces are 70 px. The ellipsis is spaced as well: five glyphs and it are 42 px.
    let cut = text("aaaaaaaaaa").text_size(10.).letter_spacing(2.).line_clamp(1);
    let ui = ui(div().w(43.).child(cut));
    assert_eq!(glyph_xs(&ui), vec![0., 7., 14., 21., 28., 35.]);
}

#[test]
fn a_centred_line_and_the_rule_under_it_count_the_spacing() {
    let ui = ui(div().w(40.).child(spaced(2.).text_center().underline()));
    assert_eq!(glyph_xs(&ui)[0], 6.);
    assert_eq!((rules(&ui)[0][0], rules(&ui)[0][2]), (6., 28.));
}

#[test]
fn the_caret_and_the_selection_of_an_input_follow_the_spacing() {
    let input = text_input("aaaa").text_size(10.).line_height(20.).letter_spacing(2.).w(100.);
    let mut ui = ui(div().child(input));
    let id = ui.children(ui.root())[0];
    let left = glyph_xs(&ui)[0];
    ui.focus(id);
    ui.prepare();
    assert_eq!(ui.caret_rect(id).unwrap().x - left, 28.);
    ui.dispatch(Event::MouseDown { pos: point(left + 15., 10.) });
    ui.prepare();
    assert_eq!(ui.caret_rect(id).unwrap().x - left, 14., "the nearest stop is after the second character");
    ui.edit(EditCommand::Insert("b".into()));
    ui.prepare();
    assert_eq!(ui.caret_rect(id).unwrap().x - left, 21.);
}

#[test]
fn a_text_selection_covers_the_spaced_characters() {
    let mut ui = ui(div().selectable().child(spaced(2.).line_height(20.)));
    ui.dispatch(Event::MouseDown { pos: point(1., 10.) });
    ui.dispatch(Event::MouseMove { pos: point(15., 10.) });
    ui.prepare();
    assert_eq!(ui.selected_text().as_deref(), Some("aa"));
    assert_eq!(rules(&ui)[0][2], 14.);
}

#[test]
fn spaces_between_spans_and_changed_text_keep_the_spacing() {
    let t = Slot::default();
    let spans = [span("aa"), span("aa").font_weight(700)];
    let mut ui = ui(div().letter_spacing(2.).child(rich_text(spans).text_size(10.).slot(&t)));
    assert_eq!(glyph_xs(&ui), vec![0., 7., 14., 21.]);
    ui.set_text(t.get().unwrap(), "bbb");
    ui.prepare();
    assert_eq!(glyph_xs(&ui), vec![0., 7., 14.]);
}

#[test]
fn only_spaced_text_gives_up_its_ligatures() {
    let font = |el: El| {
        let t = Slot::default();
        let ui = ui(div().child(el.slot(&t)));
        ui.nodes[t.get().unwrap().idx as usize].text.as_ref().unwrap().style.font.ligatures
    };
    assert!(font(text("fi")) && !font(text("fi").letter_spacing(1.)) && font(text("fi").letter_spacing(0.)));
}

#[test]
fn a_mark_drawn_past_the_next_letter_keeps_its_place_on_its_own() {
    use crate::text::{FontId, ShapedGlyph, ShapedRun, letter_spaced};
    // "x", "y", the circumflex of the "x" and "z", in the order of their places, as a backend gives them.
    let glyph = |cluster, x| ShapedGlyph { id: 1, x, y: 0., cluster, font: FontId(0) };
    let glyphs = vec![glyph(0, 0.), glyph(3, 8.5), glyph(0, 8.75), glyph(4, 17.5)];
    let run = ShapedRun { glyphs, width: 25.5, ..Default::default() };
    let seen = |spacing| {
        let spaced = letter_spaced(&run, "x\u{302}yz", spacing);
        (spaced.glyphs.iter().map(|g| (g.cluster, g.x)).collect::<Vec<_>>(), spaced.width)
    };
    assert_eq!(seen(4.), (vec![(0, 0.), (0, 8.75), (3, 12.5), (4, 25.5)], 37.5), "three characters, three spaces");
    assert_eq!(seen(-50.), (vec![(0, 0.), (3, 0.), (4, 0.), (0, 8.75)], 0.));
}

#[test]
fn a_character_that_shows_nothing_gets_no_spacing() {
    for hidden in ['\u{200b}', '\u{ad}', '\u{200d}', '\u{2060}'] {
        let word = format!("a{hidden}b");
        let ui = ui(div().flex_row().child(text(&word).text_size(10.).letter_spacing(2.)));
        // The fake font gives the character 5 px as any other, and no space after it.
        assert_eq!(glyph_xs(&ui), vec![0., 7., 12.], "{hidden:?}");
    }
}

/// What a text of 5 px characters looks like in a box `w` px wide, next to `shown` written out.
fn looks_like(el: El, w: f32, shown: &str) {
    let live = ui(div().w(w).child(el.text_size(10.)));
    let written = ui(div().w(w).child(text(shown).text_size(10.).whitespace_nowrap()));
    let glyphs = |u: &Ui| all_instances(u).iter().map(|i| (i.rect, i.data)).collect::<Vec<_>>();
    assert!(!glyphs(&written).is_empty());
    assert_eq!(glyphs(&live), glyphs(&written), "{shown:?} at {w}");
}

#[test]
fn a_text_cut_in_its_middle_is_drawn_as_its_start_and_its_end_around_an_ellipsis() {
    looks_like(text("a-long-name.txt").truncate_middle(), 50., "a-lon….txt");
    looks_like(text("a-long-name.txt").truncate_middle(), 75., "a-long-name.txt");
    looks_like(text("a long name.txt").truncate_middle().whitespace_nowrap(), 50., "a lon….txt");
    looks_like(text("one\ntwo.txt").truncate_middle(), 50., "one…");
}

#[test]
fn a_text_cut_at_its_start_is_drawn_as_its_end_after_an_ellipsis() {
    looks_like(text("a-long-name.txt").truncate_start(), 50., "…-name.txt");
    looks_like(text("a-long-name.txt").truncate_start(), 75., "a-long-name.txt");
    looks_like(text("one\ntwo.txt").truncate_start(), 50., "one…");
    // The nearer one wins.
    let inside = ui(div().w(40.).truncate_start().child(text("abcdefghij").text_size(10.).truncate_middle()));
    let written = ui(div().w(40.).child(text("abcd…hij").text_size(10.).whitespace_nowrap()));
    let glyphs = |u: &Ui| all_instances(u).iter().map(|i| (i.rect, i.data)).collect::<Vec<_>>();
    assert_eq!(glyphs(&inside), glyphs(&written));
}

#[test]
fn a_text_cut_in_its_middle_shows_as_much_in_a_box_that_is_as_wide_as_it() {
    for w in 10..70 {
        let label = || text("a bcdefgh ij.txt").text_size(10.).truncate_middle();
        let wide = ui(div().w(w as f32).child(label()));
        let fitted = ui(div().w(w as f32).flex_col().items_start().child(label()));
        assert_eq!(all_instances(&fitted), all_instances(&wide), "at {w}");
    }
}

#[test]
fn a_cut_in_the_middle_is_inherited_and_a_nearer_limit_wins() {
    let inside = |el: El| ui(div().w(40.).truncate_middle().child(el.text_size(10.)));
    let shown = |u: &Ui| all_instances(u).iter().map(|i| (i.rect, i.data)).collect::<Vec<_>>();
    let written = |s: &str| shown(&ui(div().w(40.).child(text(s).text_size(10.).whitespace_nowrap())));
    assert_eq!(shown(&inside(text("abcdefghij"))), written("abcd…hij"));
    assert_eq!(shown(&inside(text("abcdefghij").truncate())), written("abcdefg…"));
    let two = shown(&inside(text("abcd efgh ijkl").line_clamp(2)));
    assert_eq!(two, shown(&ui(div().w(40.).child(text("abcd efgh ijkl").text_size(10.).line_clamp(2)))));
}

#[test]
fn a_text_cut_in_its_middle_follows_its_box_and_its_words() {
    let (row, label) = (Slot::default(), Slot::default());
    let mut u = ui(div().w(40.).slot(&row).child(text("abcdefghij").text_size(10.).truncate_middle().slot(&label)));
    let shown = |u: &Ui| all_instances(u).iter().map(|i| (i.rect, i.data)).collect::<Vec<_>>();
    let written = |s: &str| shown(&ui(div().child(text(s).text_size(10.).whitespace_nowrap())));
    u.set_style(row.get().unwrap(), |s| s.size.width = style::Dimension::Length(100.));
    u.prepare();
    assert_eq!(shown(&u), written("abcdefghij"));
    u.set_style(row.get().unwrap(), |s| s.size.width = style::Dimension::Length(30.));
    u.prepare();
    assert_eq!(shown(&u), written("abc…ij"));
    u.set_text(label.get().unwrap(), "0123456789");
    u.prepare();
    assert_eq!(shown(&u), written("012…89"));
    u.set_text(label.get().unwrap(), "01");
    u.prepare();
    assert_eq!(shown(&u), written("01"));
}

#[test]
fn an_icon_and_a_placeholder_that_are_set_look_like_those_built_so() {
    let page = |first: bool, placeholder: &str| {
        let (sign, field) = (Slot::default(), Slot::default());
        let mut u = ui(div());
        let ids = [icons::CHECK, icons::STAR].map(|svg| u.add_icon(Icon::from_svg(svg).unwrap()));
        let column = div()
            .flex_col()
            .child(icon(ids[usize::from(!first)]).size(24.).slot(&sign))
            .child(text_input("").placeholder(placeholder).w(100.).slot(&field));
        u.append(u.root(), column);
        u.prepare();
        (u, ids, sign.get().unwrap(), field.get().unwrap())
    };
    let shown = |u: &Ui| all_instances(u).iter().map(|i| (i.rect, i.color)).collect::<Vec<_>>();
    let (mut live, ids, sign, field) = page(true, "Search");
    live.set_icon(sign, ids[1]);
    live.set_placeholder(field, "Search in Documents");
    // Neither changes what it is not for.
    live.set_icon(field, ids[1]);
    live.set_placeholder(sign, "no");
    live.prepare();
    assert_eq!(live.stats().layout_runs, 0, "no box changes");
    let (built, ..) = page(false, "Search in Documents");
    assert_eq!(shown(&live), shown(&built));
    assert_eq!(live.access_tree().last().unwrap().label, "Search in Documents");
}
