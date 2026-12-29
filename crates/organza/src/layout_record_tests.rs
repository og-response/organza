//! Boxes recorded from Taffy 0.15.1, which the layout follows. Each random page of `layout_record.txt` must get the
//! same boxes, to the last bit. The pages have all kinds of containers inside each other, and one node of each page
//! changes after the first layout. The file was made with these pages on Organza as it was when Taffy laid it out.
//! There the page was laid out from scratch after the change; here only what the change reaches is laid out again.
//! A text gave Taffy no baseline, so it gives none in these pages either. Its baseline has tests of its own.

use std::fmt::Write;

use crate::style::*;
use crate::tests::Rng;
use crate::text::FakeText;
use crate::{El, NodeId, Track, Ui, div, size, text};

fn px(v: f32) -> LengthPercentage {
    LengthPercentage::Length(v)
}

fn margin(rng: &mut Rng, v: f32) -> LengthPercentageAuto {
    match rng.below(6) {
        0 => LengthPercentageAuto::Auto,
        1 => LengthPercentageAuto::Percent(v / 200.),
        _ => LengthPercentageAuto::Length(v),
    }
}

fn dimension(rng: &mut Rng, v: f32) -> Dimension {
    match rng.below(14) {
        0 => Dimension::Auto,
        1 => Dimension::MinContent,
        2 => Dimension::MaxContent,
        3 => Dimension::FitContent,
        4 => Dimension::FitContentPx(v),
        5 => Dimension::FitContentPercent(v / 200.),
        6 => Dimension::Stretch,
        7 => Dimension::Content,
        8..=10 => Dimension::Percent(v / 130.),
        _ => Dimension::Length(v),
    }
}

fn number(rng: &mut Rng) -> f32 {
    rng.below(900) as f32 / 7.
}

/// A border, a padding or a margin, some of them below zero.
fn edge(rng: &mut Rng) -> f32 {
    (rng.below(240) as f32 - 40.) / 11.
}

fn pick<T: Copy>(rng: &mut Rng, of: &[T]) -> T {
    of[rng.below(of.len())]
}

fn items(rng: &mut Rng) -> AlignItems {
    use AlignItems as A;
    let all = [
        A::NORMAL,
        A::START,
        A::END,
        A::FLEX_START,
        A::FLEX_END,
        A::SELF_START,
        A::SELF_END,
        A::CENTER,
        A::BASELINE,
        A::STRETCH,
        A::SAFE_END,
        A::SAFE_CENTER,
    ];
    pick(rng, &all)
}

fn content(rng: &mut Rng) -> AlignContent {
    use AlignContent as A;
    let all = [
        A::NORMAL,
        A::START,
        A::END,
        A::FLEX_START,
        A::FLEX_END,
        A::CENTER,
        A::STRETCH,
        A::SPACE_BETWEEN,
        A::SPACE_EVENLY,
        A::SPACE_AROUND,
        A::SAFE_END,
        A::SAFE_CENTER,
    ];
    pick(rng, &all)
}

/// Sets one thing of a style.
fn change(rng: &mut Rng, s: &mut Style, what: usize) {
    let (v, e) = (number(rng), edge(rng));
    let one = rng.below(4);
    let side = |r: &mut Rect<LengthPercentageAuto>, v| match one {
        0 => r.left = v,
        1 => r.right = v,
        2 => r.top = v,
        _ => r.bottom = v,
    };
    match what {
        0 => s.position = pick(rng, &[Position::Static, Position::Relative, Position::Absolute, Position::Fixed]),
        1 => s.box_sizing = BoxSizing::ContentBox,
        2 => s.direction = pick(rng, &[Direction::Ltr, Direction::Rtl]),
        3 => {
            let all = [Overflow::Visible, Overflow::Clip, Overflow::Hidden, Overflow::Scroll];
            s.overflow = Point { x: pick(rng, &all), y: pick(rng, &all) };
            s.scrollbar_width = 5.5;
        }
        4 => s.contain = pick(rng, &[Contain::LAYOUT, Contain::PAINT, Contain::CONTENT]),
        5 => s.item_is_table = true,
        6 => s.item_is_replaced = true,
        7 | 8 => side(&mut s.inset, margin(rng, v / 3.)),
        9 | 10 => s.size.width = dimension(rng, v),
        11 | 12 => s.size.height = dimension(rng, v),
        13 => s.min_size.width = margin(rng, v),
        14 => s.min_size.height = margin(rng, v),
        15 => s.max_size.width = margin(rng, v),
        16 => s.max_size.height = margin(rng, v),
        17 => s.aspect_ratio = Some(pick(rng, &[0.5, 1., 1.7])),
        18 | 19 => side(&mut s.margin, margin(rng, e)),
        20 => {
            s.margin = Rect { left: margin(rng, e), right: margin(rng, e), top: margin(rng, e), bottom: margin(rng, e) }
        }
        21 => s.padding = Rect { left: px(e), right: px(v / 9.), top: px(v / 8.), bottom: px(e) },
        22 => s.border = Rect { left: px(2.), right: px(1.), top: px(3.), bottom: px(e) },
        23 => s.align_items = items(rng),
        24 => s.align_self = Some(items(rng)),
        25 => s.justify_items = items(rng),
        26 => s.justify_self = Some(items(rng)),
        27 => s.align_content = content(rng),
        28 => s.justify_content = content(rng),
        29 => s.gap = Size { width: px(e), height: px(v / 10.) },
        30 => s.text_align = pick(rng, &[TextAlign::LegacyLeft, TextAlign::LegacyRight, TextAlign::LegacyCenter]),
        31 => {
            s.flex_direction =
                pick(rng, &[FlexDirection::Column, FlexDirection::RowReverse, FlexDirection::ColumnReverse])
        }
        32 => s.flex_wrap = pick(rng, &[FlexWrap::Wrap, FlexWrap::WrapReverse]),
        33 => s.flex_basis = dimension(rng, v),
        34 => s.flex_grow = pick(rng, &[0.3, 1., 2.]),
        35 => s.flex_shrink = pick(rng, &[0., 0.3, 2.]),
        _ => s.display = pick(rng, &[Display::Block, Display::FlowRoot, Display::Flex, Display::None]),
    }
}

fn restyle(rng: &mut Rng, s: &mut Style) {
    for what in 0..37 {
        if rng.below(9) == 0 {
            change(rng, s, what);
        }
    }
}

fn element(rng: &mut Rng, depth: usize) -> El {
    if depth > 0 && rng.below(4) == 0 {
        let words = ["a bb ccc dddd", "one two three four five six", "word", "x y z\nw"];
        return text(words[rng.below(4)]).text_size(10.).style(|s| restyle(rng, s));
    }
    let el = match rng.below(5) {
        0 => div(),
        1 => div().grid_columns([Track::Fr(1.), Track::Auto]).grid_rows([Track::Px(30.)]),
        2 => div().grid_cols(3),
        _ => div().flex_row(),
    };
    let kids = if depth < 3 { rng.below(5) } else { 0 };
    let el = el.col_span(1 + rng.below(2)).style(|s| restyle(rng, s));
    el.children((0..kids).map(|_| element(rng, depth + 1)).collect::<Vec<_>>())
}

fn nodes(ui: &Ui, id: NodeId, out: &mut Vec<NodeId>) {
    out.push(id);
    ui.children(id).into_iter().for_each(|child| nodes(ui, child, out));
}

/// The place, the size and the end of the overflow of each node, in the shortest digits that give the number back.
fn boxes(ui: &Ui) -> String {
    let (mut all, mut line) = (Vec::new(), String::new());
    nodes(ui, ui.root(), &mut all);
    for id in all {
        let l = &ui.nodes[id.idx as usize].layout;
        let o = l.scrollable_overflow_rect;
        let numbers = [l.location.x, l.location.y, l.size.width, l.size.height, o.right, o.bottom];
        numbers.iter().for_each(|v| write!(line, "{v} ").unwrap());
        line.pop();
        line.push('|');
    }
    line
}

/// The boxes of page `seed`, and those after one node changed.
fn record(seed: u64) -> String {
    let rng = &mut Rng(0x9e37_79b9_7f4a_7c15 ^ seed);
    (0..8).for_each(|_| _ = rng.next());
    let root = element(rng, 0).style(|s| s.position = Position::Relative);
    let mut ui = Ui::new(Box::new(FakeText::default()), size(300., 200.), 1., root);
    ui.layout_scratch.texts_without_baseline = true;
    ui.prepare();
    let first = boxes(&ui);
    let mut all = Vec::new();
    nodes(&ui, ui.root(), &mut all);
    ui.set_style(all[rng.below(all.len())], |s| restyle(rng, s));
    ui.prepare();
    format!("{first} {}", boxes(&ui))
}

#[test]
fn every_box_is_the_one_taffy_gave() {
    let recorded = include_str!("layout_record.txt");
    assert!(recorded.lines().count() >= 100);
    for (seed, line) in recorded.lines().enumerate() {
        assert_eq!(record(seed as u64), line, "page {seed}");
    }
}

/// Questions that differ only in what a node does not read share an answer. A page gets the same boxes when each
/// question gets an answer of its own, at first and after each of a few changes.
#[test]
fn questions_that_share_an_answer_give_the_boxes_of_questions_answered_apart() {
    for seed in 0..1500 {
        let page = |whole_questions| {
            let rng = &mut Rng(0x51ed_270b_7a2f_9e35 ^ seed);
            (0..8).for_each(|_| _ = rng.next());
            let root = element(rng, 0).style(|s| s.position = Position::Relative);
            let root = match seed % 3 {
                0 => root,
                1 => root.whitespace_nowrap(),
                _ => root.line_clamp(1 + rng.below(2) as u32),
            };
            let mut ui = Ui::new(Box::new(FakeText::default()), size(300., 200.), 1., root);
            ui.layout_scratch.whole_questions = whole_questions;
            ui.prepare();
            let mut all = vec![boxes(&ui)];
            for _ in 0..4 {
                let mut ids = Vec::new();
                nodes(&ui, ui.root(), &mut ids);
                let id = ids[rng.below(ids.len())];
                match rng.below(4) {
                    0 => _ = ui.append(id, element(rng, 2)),
                    1 if ids.len() > 1 => ui.remove(ids[1 + rng.below(ids.len() - 1)]),
                    _ => ui.set_style(id, |s| restyle(rng, s)),
                }
                ui.prepare();
                all.push(boxes(&ui));
            }
            all
        };
        assert_eq!(page(false), page(true), "page {seed}");
    }
}

/// The licence of Taffy asks for its notice in every copy of the code that follows it. The package of this crate
/// has no file from outside its folder, so the notice is here too.
#[test]
fn the_package_of_the_crate_has_the_notice_of_the_repository() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |path: &str| std::fs::read_to_string(folder.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    let own = read("NOTICE");
    assert_eq!(own, read("../../NOTICE"), "crates/organza/NOTICE is a copy of NOTICE");
    for part in ["Taffy", "MIT License", "Permission is hereby granted", "THE SOFTWARE IS PROVIDED \"AS IS\""] {
        assert!(own.contains(part), "{part}");
    }
}
