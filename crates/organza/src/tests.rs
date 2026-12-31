use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use crate::scene::{
    DrawItem, Instance, KIND_ARC, KIND_COLOR_GLYPH, KIND_GLYPH, KIND_GRADIENT, KIND_IMAGE, KIND_POLY4, KIND_QUAD,
    KIND_SEGMENT, KIND_SHADOW, NO_CLIP, is_spare,
};
use crate::style;
use crate::text::{FakeText, FontId, GlyphKey, LineSpan, TextStyle};
use crate::*;

pub(crate) fn ui(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
    ui.prepare();
    ui
}

/// Every instance of every live layer, the room a text keeps included.
fn raw_instances(ui: &Ui) -> Vec<(u32, Vec<Instance>)> {
    (0..ui.layer_slots() as u32)
        .filter(|&l| ui.layers[l as usize].live)
        .map(|l| (l, ui.layer_instances(l).0.to_vec()))
        .collect()
}

/// The plan as if no room were kept: each call counts only the instances that draw, and a call that draws none is left out.
pub(crate) fn plan_of_drawn(ui: &Ui) -> Vec<DrawItem> {
    let drawn = |l: u32, range: std::ops::Range<usize>| {
        ui.layer_instances(l).0[range].iter().filter(|i| !is_spare(i)).count() as u32
    };
    ui.plan()
        .iter()
        .map(|item| DrawItem {
            start: drawn(item.layer, 0..item.start as usize),
            len: drawn(item.layer, item.start as usize..(item.start + item.len) as usize),
            ..*item
        })
        .filter(|item| item.len > 0)
        .collect()
}

/// The instances that draw, per live layer: the room a text keeps is left out.
fn instances(ui: &Ui) -> Vec<(u32, Vec<Instance>)> {
    (0..ui.layer_slots() as u32)
        .filter(|&l| ui.layers[l as usize].live)
        .map(|l| (l, ui.layer_instances(l).0.iter().filter(|i| !is_spare(i)).copied().collect()))
        .collect()
}

#[test]
fn row_with_flex_child_fills_the_rest() {
    let (a, b) = (Slot::default(), Slot::default());
    let ui = ui(div().size_full().flex().child(div().w(100.).h(20.).slot(&a)).child(div().flex_1().h(20.).slot(&b)));
    assert_eq!(ui.bounds(a.get().unwrap()), Some(Rect::new(0., 0., 100., 20.)));
    assert_eq!(ui.bounds(b.get().unwrap()), Some(Rect::new(100., 0., 700., 20.)));
}

#[test]
fn paint_change_patches_without_layout_or_encoding() {
    let a = Slot::default();
    let mut ui =
        ui(div().size_full().child(div().h(20.).bg(rgb(0xff0000)).slot(&a)).child(div().h(20.).bg(rgb(0x00ff00))));
    let version = ui.layer_instances(0).1;
    ui.set_bg(a.get().unwrap(), rgb(0x0000ff));
    ui.prepare();
    let stats = ui.stats();
    assert_eq!(stats.layout_runs, 0);
    assert_eq!(stats.layers_encoded, 0);
    assert_eq!(stats.patches, 1);
    assert!(ui.layer_instances(0).1 > version);
    assert_eq!(ui.layer_instances(0).0[0].color, rgb(0x0000ff).pack_premul());
}

#[test]
fn becoming_visible_falls_back_to_encoding() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(div().h(20.).slot(&a)));
    assert!(ui.layer_instances(0).0.is_empty());
    ui.set_bg(a.get().unwrap(), Color::BLACK);
    ui.prepare();
    assert_eq!(ui.stats().layers_encoded, 1);
    assert_eq!(ui.layer_instances(0).0.len(), 1);
}

#[test]
fn scrolling_moves_the_layer_without_any_work() {
    let s = Slot::default();
    let rows = (0..100).map(|i| div().h(20.).bg(Color::BLACK).child(text(format!("row {i}")).line_height(20.)));
    let mut ui = ui(div()
        .size_full()
        .flex()
        .flex_col()
        .child(div().flex_1().min_h_0().overflow_y_scroll().slot(&s).children(rows)));
    let scroller = s.get().unwrap();
    assert_eq!(ui.max_scroll(scroller), Some(2000. - 600.));
    let before = ui.plan().to_vec();
    ui.scroll_to(scroller, 32.);
    let plan = ui.prepare().to_vec();
    assert_eq!(ui.stats(), FrameStats::default());
    assert_eq!(plan.len(), before.len());
    let moved = plan.iter().zip(&before).find(|(a, b)| a.offset != b.offset).unwrap();
    assert_eq!(moved.0.offset.y, moved.1.offset.y - 32.);
    ui.scroll_to(scroller, 1e9);
    assert_eq!(ui.scroll_y(scroller), Some(1400.));
}

#[test]
fn same_width_text_is_patched_and_wider_text_is_laid_out() {
    let t = Slot::default();
    let mut ui = ui(div().size_full().child(div().child(text("12.50").slot(&t))));
    let id = t.get().unwrap();
    ui.set_text(id, "13.75");
    ui.prepare();
    assert_eq!((ui.stats().layout_runs, ui.stats().patches), (0, 1));
    ui.set_text(id, "113.75");
    ui.prepare();
    assert_eq!(ui.stats().layout_runs, 1);
    assert_eq!(ui.bounds(id).unwrap().w, 800.);
}

#[test]
fn text_wraps_to_its_container() {
    let t = Slot::default();
    let ui = ui(div().size_full().child(div().w(40.).child(text("aaa bbb ccc").text_size(10.).slot(&t))));
    let b = ui.bounds(t.get().unwrap()).unwrap();
    assert_eq!(b.h, 2. * 10. * 1.618_034);
}

#[test]
fn hover_and_click_route_to_the_right_node() {
    let (a, clicks) = (Slot::default(), std::rc::Rc::new(std::cell::Cell::new(0)));
    let c = clicks.clone();
    let mut ui = ui(div().size_full().child(div().h(20.)).child(
        div().h(20.).bg(rgb(0x111111)).hover_bg(rgb(0x222222)).slot(&a).on_click(move |_, _| c.set(c.get() + 1)),
    ));
    let p = point(5., 25.);
    ui.dispatch(Event::MouseMove { pos: p });
    assert_eq!(ui.hovered(), a.get());
    ui.prepare();
    assert_eq!(ui.stats().patches, 1);
    assert_eq!(ui.layer_instances(0).0[0].color, rgb(0x222222).pack_premul());
    ui.dispatch(Event::MouseDown { pos: p });
    ui.dispatch(Event::MouseUp { pos: p });
    assert_eq!(clicks.get(), 1);
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    assert_eq!(ui.hovered(), None);
}

#[test]
fn removed_nodes_free_their_layers_and_stale_ids_are_ignored() {
    let s = Slot::default();
    let mut ui = ui(div().size_full().child(div().h(100.).overflow_y_scroll().slot(&s).child(div().h(500.))));
    let id = s.get().unwrap();
    let layers = ui.layer_count();
    ui.remove(id);
    ui.prepare();
    assert_eq!(ui.layer_count(), layers - 1);
    ui.set_bg(id, Color::BLACK);
    ui.scroll_to(id, 10.);
    assert!(!ui.is_live(id));
    let again = ui.append(ui.root(), div().h(10.).bg(Color::WHITE)).unwrap();
    assert_ne!(again, id);
    ui.prepare();
}

pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Random tracks for a grid: a few pixel, fraction and auto tracks.
pub(crate) fn grid_tracks(rng: &mut Rng) -> Vec<Track> {
    (0..1 + rng.below(4))
        .map(|_| match rng.below(3) {
            0 => Track::Px(10. + rng.below(80) as f32),
            1 => Track::Fr(0.5 + rng.below(3) as f32),
            _ => Track::Auto,
        })
        .collect()
}

/// Random margins: a few pixels, or auto.
fn random_margin(rng: &mut Rng) -> style::Rect<style::LengthPercentageAuto> {
    let mut side = || {
        if rng.below(4) == 0 {
            style::LengthPercentageAuto::Auto
        } else {
            style::LengthPercentageAuto::Length(rng.below(9) as f32)
        }
    };
    style::Rect { left: side(), right: side(), top: side(), bottom: side() }
}

fn random_shader(rng: &mut Rng) -> ShaderFill {
    let shader = [&crate::shader_tests::SEA, &crate::shader_tests::SKY][rng.below(2)];
    let colors = std::array::from_fn(|_| rgb(rng.next() as u32 & 0xffffff));
    ShaderFill::new(shader, colors, [rng.below(9) as f32; 4])
        .speed(rng.below(3) as f32)
        .follow_pointer(rng.below(2) == 0)
        .max_fps([0., 30.][rng.below(2)])
}

pub(crate) fn random_el(rng: &mut Rng, depth: u32) -> El {
    let mut el = div();
    el = match rng.below(5) {
        0 => el.flex(),
        1 => el.flex_col(),
        2 => el.flex().flex_wrap(),
        3 => {
            let grid = el.grid_columns(grid_tracks(rng));
            if rng.below(2) == 0 { grid.grid_rows(grid_tracks(rng)) } else { grid }
        }
        _ => el,
    };
    if rng.below(6) == 0 {
        el = el.col_span(1 + rng.below(3)).row_span(1 + rng.below(2));
    }
    if rng.below(8) == 0 {
        el = el.col_start(1 + rng.below(4));
    }
    if rng.below(6) == 0 {
        el = el.style(|s| s.margin = random_margin(rng));
    }
    if rng.below(8) == 0 {
        let ratio = [0.5, 1., 2.][rng.below(3)];
        el = el.style(|s| s.aspect_ratio = Some(ratio));
    }
    if rng.below(6) == 0 {
        let aligns =
            [style::AlignItems::START, style::AlignItems::END, style::AlignItems::CENTER, style::AlignItems::STRETCH];
        el = el.style(|s| {
            s.justify_self = (rng.below(2) == 0).then(|| aligns[rng.below(4)]);
            s.align_self = (rng.below(2) == 0).then(|| aligns[rng.below(4)]);
            s.justify_items = aligns[rng.below(4)];
        });
    }
    if rng.below(4) == 0 {
        el = el.selectable();
    }
    if rng.below(12) == 0 {
        el = el.absolute().left(rng.below(20) as f32).top(rng.below(20) as f32);
        el = el.z_index(rng.below(4) as i16 - 1);
    }
    if rng.below(3) == 0 {
        el = el.w(10. + rng.below(200) as f32);
    }
    if rng.below(3) == 0 {
        el = el.h(5. + rng.below(60) as f32);
    }
    if rng.below(4) == 0 {
        el = el.flex_1();
    }
    if rng.below(5) == 0 {
        let (which, percent) = (rng.below(3), [0., 0.25, 0.5, 1.][rng.below(4)]);
        el = el.style(|s| match which {
            0 => s.size.height = style::Dimension::Percent(percent),
            1 => s.min_size.height = style::LengthPercentageAuto::Percent(percent),
            _ => s.max_size.height = style::LengthPercentageAuto::Percent(percent),
        });
    }
    if rng.below(3) == 0 {
        el = el.p(rng.below(8) as f32).gap(rng.below(6) as f32);
    }
    if rng.below(2) == 0 {
        el = el.bg(rgb(rng.next() as u32 & 0xffffff));
    }
    if rng.below(4) == 0 {
        el = el.border(1.).border_color(Color::BLACK).rounded(4.);
    }
    if rng.below(5) == 0 {
        el = el.hover_bg(rgb(0x123456));
    }
    if rng.below(4) == 0 {
        el = el.focusable().focus_bg(rgb(0x654321)).focus_border_color(rgb(rng.next() as u32 & 0xffffff)).focus_ring(
            rgb(0x2563eb),
            1. + rng.below(3) as f32,
            rng.below(4) as f32,
        );
        if rng.below(2) == 0 {
            el = el.focus_text_color(rgb(rng.next() as u32 & 0xffffff));
        }
        if rng.below(2) == 0 {
            el = el.focus_shadows(random_shadows(rng));
        }
    }
    if rng.below(5) == 0 {
        el = el.disabled_opacity(0.5).invalid_border_color(rgb(0xdc2626)).invalid(rng.below(4) == 0);
    }
    if rng.below(6) == 0 {
        el = el.on_key(|ui, id, k| {
            if k.name == "down" {
                ui.set_bg(id, rgb(0x00ff00));
                return true;
            }
            false
        });
    }
    if rng.below(6) == 0 {
        el = el.on_drag(|ui, id, e| {
            if e.phase == DragPhase::Move {
                ui.set_opacity(id, 0.5);
            }
        });
    }
    if rng.below(6) == 0 {
        el = el.on_press(|ui, id, e| {
            ui.set_bg(id, if e.button == PointerButton::Primary { rgb(0x22aa55) } else { rgb(0xaa2255) });
            e.count > 1
        });
    }
    if rng.below(6) == 0 {
        el = el.on_hover(|ui, id, on| {
            ui.set_opacity(id, if on { 0.5 } else { 1. });
            if on && ui.children(id).len() < 4 {
                ui.append(id, div().size(6.).bg(rgb(0x3366ff)));
            }
        });
    }
    if depth > 0 && rng.below(6) == 0 {
        el = el.overflow_y_scroll().h(80.).on_scroll_metrics(|ui, id, m| {
            if m.content.h > 400. {
                ui.remove(id);
            } else if m.content.h > m.view.h
                && let Some(&child) = ui.children(id).first()
            {
                ui.set_style(child, |s| s.size.height = style::Dimension::Length(12.));
            }
        });
    }
    if depth > 0 && rng.below(5) == 0 {
        let scroller = if rng.below(2) == 0 { el.overflow_x_scroll() } else { el.overflow_scroll() };
        el = scroller.h(80.).w(20. + rng.below(120) as f32).on_scroll_metrics(|ui, id, m| {
            if m.content.w > 400. {
                ui.remove(id);
            } else if m.content.w > m.view.w
                && let Some(&child) = ui.children(id).first()
            {
                ui.set_style(child, |s| s.size.width = style::Dimension::Length(12.));
            }
        });
    }
    if depth > 0 && rng.below(8) == 0 {
        el = el.overflow_hidden().w(rng.below(120) as f32);
    }
    if depth > 0 && rng.below(8) == 0 {
        el = el.layer();
    }
    if depth < 3 && rng.below(10) == 0 {
        el = el.hidden();
    }
    if rng.below(6) == 0 {
        el = el.ignore_pointer();
    }
    if depth > 0 && rng.below(7) == 0 {
        let mut input = text_input(["", "ab", "gamma delta"][rng.below(3)]).w(20. + rng.below(120) as f32);
        if rng.below(2) == 0 {
            input = input.multiline();
            if rng.below(2) == 0 {
                input = input.h(10. + rng.below(50) as f32);
            }
        }
        if rng.below(2) == 0 {
            input = input.placeholder("hint");
        }
        if rng.below(4) == 0 {
            input = input.password();
        }
        el = el.child(input);
    }
    if rng.below(4) == 0 {
        let offset = point(rng.below(6) as f32 - 2., rng.below(6) as f32 - 2.);
        el = el.shadow(Color::BLACK.opacity(0.4), offset, rng.below(12) as f32, rng.below(7) as f32 - 3.);
    }
    if rng.below(5) == 0 {
        el = el.shadows(random_shadows(rng));
    }
    if rng.below(8) == 0 {
        el = el.hover_shadows(random_shadows(rng));
    }
    if rng.below(8) == 0 {
        el = el.active_shadows(random_shadows(rng));
    }
    if rng.below(6) == 0 {
        el = el.hover_text_color(rgb(rng.next() as u32 & 0xffffff));
    }
    if rng.below(10) == 0 {
        el = el.active_text_color(rgb(rng.next() as u32 & 0xffffff));
    }
    if rng.below(10) == 0 {
        el = el.text_color(rgb(rng.next() as u32 & 0xffffff));
    }
    if rng.below(10) == 0 {
        el = el.letter_spacing(rng.below(9) as f32 / 2. - 1.);
    }
    if rng.below(4) == 0 {
        el =
            el.bg_gradient(rng.below(360) as f32, rgb(rng.next() as u32 & 0xffffff), rgb(rng.next() as u32 & 0xffffff));
    }
    if rng.below(8) == 0 {
        el = el.text_gradient(rng.below(360) as f32, rgb(rng.next() as u32 & 0xffffff), Color::WHITE.opacity(0.4));
    }
    if rng.below(8) == 0 {
        el = el.backdrop_blur(rng.below(12) as f32);
    }
    if rng.below(8) == 0 {
        el = el.bg_shader(random_shader(rng));
    }
    if rng.below(5) == 0 {
        let timing = if rng.below(2) == 0 {
            Timing::ease(
                Duration::from_millis(rng.below(300) as u64),
                [Curve::Linear, Curve::In, Curve::Out, Curve::InOut, Curve::Bezier(0.3, -0.2, 0.7, 1.4)][rng.below(5)],
            )
        } else {
            Timing::spring(Duration::from_millis(rng.below(400) as u64), rng.below(12) as f32 / 10.)
        };
        el = el.transition(timing);
        if rng.below(3) == 0 {
            let (kind, v) = (rng.below(4), rng.below(10) as f32 / 10.);
            el = el.enter_from(move |p| match kind {
                0 => p.opacity = v,
                1 => p.transform.scale = 0.5 + v,
                2 => p.radius = Corners::all(v * 10.),
                _ => p.shadows = Shadow::new(Color::BLACK.opacity(0.3), point(v * 4., 1.), v * 8., 0.).into(),
            });
        }
    }
    if depth > 0 && rng.below(6) == 0 {
        let k = rng.below(5) as f32 / 4.;
        let timing = Timing::ease(Duration::from_millis(rng.below(200) as u64), Curve::Out);
        // A timed call writes a transform, which no handler writes: a handler writes opacity only when the hover changes.
        let call =
            move |ui: &mut Ui, id: NodeId, t: f32| ui.set_paint(id, |p| p.transform.translate = point(k * t * 10., 0.));
        el = if rng.below(2) == 0 { el.animate(timing, call) } else { el.animate_loop(timing, call) };
    }
    if rng.below(5) == 0 {
        el = el.scale(0.5 + rng.below(10) as f32 / 10.).translate(rng.below(9) as f32 - 4., rng.below(9) as f32 - 4.);
    }
    if rng.below(5) == 0 {
        el = el.hover_scale(0.5 + rng.below(20) as f32 / 10.).hover_translate(rng.below(9) as f32 - 4., 0.);
    }
    if rng.below(5) == 0 {
        el = el.active_bg(rgb(rng.next() as u32 & 0xffffff)).active_scale(0.5 + rng.below(10) as f32 / 10.);
    }
    if rng.below(5) == 0 {
        el = el.overflow_hidden();
    }
    let kids = if depth == 0 { 0 } else { rng.below(5) };
    for _ in 0..kids {
        el = el.child(random_el(rng, depth - 1));
    }
    if rng.below(3) == 0 {
        let words = ["alpha", "be", "gamma delta", "7.25", "x", "\u{1F600}ok", "a", " "];
        let mut t = if rng.below(3) == 0 { rich_text(random_spans(rng)) } else { text(words[rng.below(words.len())]) };
        if rng.below(2) == 0 {
            t = t.line_clamp(1 + rng.below(2) as u32);
        }
        if rng.below(4) == 0 {
            t = t.truncate_middle();
        }
        if rng.below(4) == 0 {
            t = t.whitespace_nowrap();
        }
        if rng.below(6) == 0 {
            t = t.absolute();
        }
        if rng.below(2) == 0 {
            t = t.overflow_hidden().shadow(Color::BLACK.opacity(0.3), point(1., 1.), 3., 0.);
        }
        t = match rng.below(4) {
            0 => t.text_center(),
            1 => t.text_right(),
            _ => t,
        };
        if rng.below(3) == 0 {
            t = t.underline();
        }
        if rng.below(3) == 0 {
            t = t.line_through();
        }
        if rng.below(3) == 0 {
            t = t.italic();
        }
        el = el.child(t);
    }
    el
}

/// A small node, in flow or not, to take the slot of one removed in the same frame.
fn swapped_in(rng: &mut Rng) -> El {
    let position = [style::Position::Fixed, style::Position::Absolute, style::Position::Relative][rng.below(3)];
    div().style(move |s| s.position = position).w(50.).h(20.)
}

/// Up to three shadows, inset or not, some of them invisible.
fn random_shadows(rng: &mut Rng) -> Vec<Shadow> {
    (0..rng.below(4))
        .map(|_| {
            let color = Color::BLACK.opacity(rng.below(4) as f32 / 4.);
            let offset = point(rng.below(6) as f32 - 2., rng.below(6) as f32 - 2.);
            let shadow = Shadow::new(color, offset, rng.below(8) as f32, rng.below(5) as f32 - 2.);
            if rng.below(2) == 0 { shadow.inset() } else { shadow }
        })
        .collect()
}

/// Spans of a few words, each with some of the styles a span can set.
fn random_spans(rng: &mut Rng) -> Vec<Span> {
    let words = ["alpha ", "be", " gamma", "7.25", "x", "\u{1F600}", "\u{301}"];
    (0..1 + rng.below(4))
        .map(|_| {
            let mut s = span(words[rng.below(words.len())]);
            if rng.below(3) == 0 {
                s = s.font_weight(700);
            }
            if rng.below(4) == 0 {
                s = s.italic();
            }
            if rng.below(3) == 0 {
                s = s.text_color(rgb(rng.next() as u32 & 0xffffff));
            }
            if rng.below(4) == 0 {
                s = s.bg(rgb(0x00ff00));
            }
            if rng.below(4) == 0 {
                s = s.underline();
            }
            if rng.below(5) == 0 {
                s = s.line_through();
            }
            s
        })
        .collect()
}

/// A text of `count` characters from a few letters, digits and spaces.
fn same_length_text(rng: &mut Rng, count: usize) -> String {
    const CHARS: [char; 6] = ['a', 'x', '7', ' ', ' ', '.'];
    (0..count).map(|_| CHARS[rng.below(CHARS.len())]).collect()
}

pub(crate) fn all_nodes(ui: &Ui) -> Vec<NodeId> {
    let mut out = vec![ui.root()];
    out.extend(ui.overlays());
    let mut i = 0;
    while i < out.len() {
        out.extend(ui.children(out[i]));
        i += 1;
    }
    out
}

/// A frame, to compare with the one a full rebuild gives.
///
/// A node whose angle is 0 again keeps draw calls of its own, with the clip from its ancestors in the call and not
/// in its instances. A rebuild gives it neither. So where there is such a node, its clips are left out of the
/// instances, and each instance is compared with the place it is drawn at and what is left of it by every cut.
pub(crate) struct FrameSeen {
    /// The own instances of the nodes with calls of their own and no angle, as their layer and range.
    rested: Vec<(u32, std::ops::Range<usize>)>,
    instances: Vec<(u32, Vec<Instance>)>,
    plan: Vec<DrawItem>,
    drawn: Vec<(DrawItem, Instance, [f32; 8])>,
}

impl FrameSeen {
    pub(crate) fn of(ui: &Ui) -> FrameSeen {
        let own = (0..ui.nodes.len() as u32).filter(|&i| {
            let n = &ui.nodes[i as usize];
            n.live && n.inst_epoch != 0 && n.turns && !ui.rotates(i)
        });
        let rested = own
            .map(|i| &ui.nodes[i as usize])
            .map(|n| (n.layer, n.inst_start as usize..(n.inst_start + n.inst_len) as usize))
            .collect();
        let drawn = ui.plan().iter().flat_map(|item| {
            let own = &ui.layer_instances(item.layer).0[item.start as usize..][..item.len as usize];
            own.iter().filter(|i| !is_spare(i)).filter_map(|i| Some((what(item), unclipped(i), cuts(item, i)?)))
        });
        FrameSeen { rested, instances: raw_instances(ui), plan: ui.plan().to_vec(), drawn: drawn.collect() }
    }

    /// Whether a node had calls of its own and no angle.
    pub(crate) fn has_rested(&self) -> bool {
        !self.rested.is_empty()
    }

    /// The instances that draw, without the clips of the ranges in `rested`.
    fn instances_without(&self, rested: &[(u32, std::ops::Range<usize>)]) -> Vec<(u32, Vec<Instance>)> {
        let mut all = self.instances.clone();
        for (layer, own) in &mut all {
            for (_, range) in rested.iter().filter(|(l, _)| l == layer) {
                own[range.clone()].iter_mut().filter(|i| !is_spare(i)).for_each(|i| *i = unclipped(i));
            }
            own.retain(|i| !is_spare(i));
        }
        all
    }

    /// Panics when `full`, a full rebuild of this frame, does not draw the same.
    #[track_caller]
    pub(crate) fn assert_rebuilt_as(&self, full: &FrameSeen, what: &str) {
        assert!(full.rested.is_empty(), "{what}: a rebuild left calls of its own to a node that is not rotated");
        let (a, b) = (self.instances_without(&self.rested), full.instances_without(&self.rested));
        for ((la, a), (_, b)) in a.iter().zip(&b) {
            if bit_images(&[(*la, a.clone())]) != bit_images(&[(*la, b.clone())]) {
                let first = a.iter().zip(b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
                panic!(
                    "{what}: layer {la} differs at {first} (len {} vs {})\n  inc  {:?}\n  full {:?}",
                    a.len(),
                    b.len(),
                    a.get(first),
                    b.get(first)
                );
            }
        }
        assert_eq!(a.len(), b.len(), "{what}: layer sets differ");
        if !self.has_rested() {
            assert_eq!(self.plan, full.plan, "{what}: plan differs");
            return;
        }
        assert_eq!(self.drawn.len(), full.drawn.len(), "{what}: not as many instances are drawn");
        for ((item, i, cuts), (item_b, i_b, cuts_b)) in self.drawn.iter().zip(&full.drawn) {
            assert_eq!((item, i), (item_b, i_b), "{what}: an instance is drawn elsewhere");
            assert!(
                cuts.iter().zip(cuts_b).all(|(a, b)| (a - b).abs() <= 1e-3 * a.abs().max(1.)),
                "{what}: {i:?} is cut by {cuts:?} and not {cuts_b:?}"
            );
        }
    }
}

/// What a draw call says of each of its instances, without what cuts it.
fn what(item: &DrawItem) -> DrawItem {
    DrawItem { start: 0, len: 1, clip: Rect::default(), cut: None, ..*item }
}

fn unclipped(i: &Instance) -> Instance {
    Instance { clip: [0.; 4], ..*i }
}

/// What the cuts of a call and the clip of an instance leave of it: a rectangle in the window, and for a turned call
/// the one in the layer too. None when that is nothing.
fn cuts(item: &DrawItem, i: &Instance) -> Option<[f32; 8]> {
    let [x0, y0, x1, y1] = i.clip;
    let clip = Rect::new(x0, y0, x1 - x0, y1 - y0);
    let clip = item.cut.map_or(clip, |cut| cut.intersect(&clip));
    let seen = Rect::around(clip.corners().map(|p| item.to_window(p))).intersect(&item.clip);
    let own = if item.is_turned() { clip } else { Rect::default() };
    (clip.w > 1e-2 && clip.h > 1e-2 && seen.w > 1e-2 && seen.h > 1e-2)
        .then_some([seen.x, seen.y, seen.w, seen.h, own.x, own.y, own.w, own.h])
}

/// Where every shown node keeps its own instances: its layer, its first instance and how many.
fn drawn_ranges(ui: &Ui) -> Vec<(u32, u32, u32, u32)> {
    fn walk(ui: &Ui, n: u32, out: &mut Vec<(u32, u32, u32, u32)>) {
        let node = &ui.nodes[n as usize];
        if node.style.display == style::Display::None {
            return;
        }
        out.push((n, node.layer, node.inst_start, node.inst_len));
        for &c in &node.children {
            walk(ui, c, out);
        }
    }
    let mut out = Vec::new();
    walk(ui, ui.root, &mut out);
    walk(ui, ui.overlay_host, &mut out);
    out
}

/// The instances of every layer as their bits, so that a difference in
/// the sign of a zero or in a NaN counts too.
fn bit_images(all: &[(u32, Vec<Instance>)]) -> Vec<(u32, Vec<u32>)> {
    all.iter()
        .map(|(l, v)| {
            let bits = v
                .iter()
                .flat_map(|i| {
                    i.rect.iter().chain(&i.data).chain(&i.clip).map(|f| f.to_bits()).chain([
                        i.color,
                        i.border_color,
                        i.border.to_bits(),
                        i.kind,
                    ])
                })
                .collect();
            (*l, bits)
        })
        .collect()
}

/// Keeps a copy of every layer the way a renderer keeps a buffer: copies
/// the ranges `layer_changes` names since the copy's version, or everything
/// when it names none. A range that misses an instance leaves a sentinel.
/// Returns how many layers were brought up to date by the ranges alone.
fn follow_changes(ui: &Ui, copies: &mut Vec<(u64, Vec<Instance>)>) -> usize {
    copies.resize_with(ui.layer_slots(), || (0, Vec::new()));
    let sentinel = Instance { kind: u32::MAX, ..Default::default() };
    let mut by_ranges = 0;
    for l in 0..ui.layer_slots() as u32 {
        let (instances, version) = ui.layer_instances(l);
        let copy = &mut copies[l as usize];
        let ranges = match ui.layer_changes(l, copy.0) {
            Some(ranges) => {
                by_ranges += 1;
                ranges
            }
            None => std::iter::once(0..instances.len() as u32).collect(),
        };
        copy.1.resize(instances.len(), sentinel);
        for r in ranges {
            let (a, b) = (r.start as usize, r.end as usize);
            copy.1[a..b].copy_from_slice(&instances[a..b]);
        }
        copy.0 = version;
    }
    by_ranges
}

fn scroll_offsets(ui: &Ui) -> Vec<(u32, Point)> {
    (0..ui.layer_slots() as u32)
        .filter(|&l| ui.layers[l as usize].live && ui.layers[l as usize].kind == LayerKind::Scroll)
        .map(|l| (l, ui.layers[l as usize].scroll))
        .collect()
}

/// Incremental layout, patches and partial encoding must leave exactly what
/// laying out and encoding everything from scratch gives.
#[test]
fn incremental_frames_match_a_full_rebuild() {
    let seeds: u64 = std::env::var("ORGANZA_FUZZ_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
    let mut groups_seen = 0;
    let mut groups_with_text = 0;
    let mut rested_seen = 0;
    let mut ranges_used = 0;
    let (mut springs_seen, mut enters_seen, mut timed_seen) = (0, 0, 0);
    let (mut in_place_frames, mut partial_frames, mut spare_frames) = (0, 0, 0);
    for seed in 1..=seeds {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut ui = ui(div().size_full().flex_col().child(random_el(&mut rng, 4)));
        let mut images: Vec<ImageId> = (0..3).map(|i| ui.add_image(picture(8 + 4 * i, 6))).collect();
        let svg_icons: Vec<IconId> =
            [0, 7, 19].iter().map(|&i| ui.add_icon(Icon::from_svg(crate::icons::ALL[i].1).unwrap())).collect();
        let mut now = ui.now;
        let mut copies: Vec<(u64, Vec<Instance>)> = Vec::new();
        // Trims come from their own numbers, so the edits of a seed stay what they were.
        let mut trims = Rng(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93));
        // So do the nodes turned to an angle and back to 0.
        let mut angles = Rng(seed.wrapping_mul(0xA076_1D64_78BD_642F));
        // And the nodes turned off and on.
        let mut switches = Rng(seed.wrapping_mul(0xE703_7ED1_A0B4_28DB));
        // On every third seed a part of the page is a view, and its state changes between the edits.
        let mut states = Rng(seed.wrapping_mul(0x8EBC_6AF0_9C88_C6E3) | 1);
        let view = (seed % 3 == 0).then(|| crate::view_tests::random_view(&mut states, true));
        if let Some(view) = &view {
            ui.append(ui.root(), view.el());
        }
        for step in 0..40 {
            if let Some(view) = view.as_ref().filter(|_| states.below(3) == 0) {
                crate::view_tests::change_random_view(view, &mut ui, &mut states);
            }
            if switches.below(3) == 0 {
                let all = all_nodes(&ui);
                ui.set_disabled(all[switches.below(all.len())], switches.below(3) != 0);
                ui.set_invalid(all[switches.below(all.len())], switches.below(3) != 0);
            }
            if angles.below(3) == 0 {
                let rotated = |&id: &NodeId| ui.paint(id).is_some_and(|p| p.transform.rotate != 0.);
                let all = all_nodes(&ui);
                let back: Vec<NodeId> = all.iter().copied().filter(rotated).collect();
                let (from, degrees) = if back.is_empty() { (&all, 30.) } else { (&back, 0.) };
                let id = from[angles.below(from.len())];
                if id != ui.root() {
                    ui.set_paint(id, |p| p.transform.rotate = degrees);
                }
            }
            match trims.below(8) {
                0 => ui.trim_memory(Trim::Idle),
                1 => ui.trim_memory(Trim::Hidden),
                _ => {}
            }
            let nodes = all_nodes(&ui);
            let n = nodes[rng.below(nodes.len())];
            let op = rng.below(64);
            match op {
                0 => ui.set_bg(n, rgb(rng.next() as u32 & 0xffffff)),
                1 => ui.set_opacity(n, (rng.below(11) as f32) / 10.),
                2 => ui.set_style(n, |s| s.size.width = style::Dimension::Length(rng.below(300) as f32)),
                3 => {
                    // Mostly a text of the same length, with spaces anywhere, so a patch can meet a line break or a shrink.
                    let same = ui.text(n).map(|old| old.chars().count());
                    let new = match same {
                        Some(count) if rng.below(3) != 0 => same_length_text(&mut rng, count),
                        _ => ["a", "bb", "cc", "gamma delta", "7.50", "\u{1F642}", "x\ny", " ", "  ", "a b"]
                            [rng.below(10)]
                        .to_owned(),
                    };
                    ui.set_text(n, &new);
                }
                4 => {
                    let el = if rng.below(3) == 0 {
                        let fit = [Fit::Fill, Fit::Contain, Fit::Cover][rng.below(3)];
                        img(images[rng.below(images.len())])
                            .w(10. + rng.below(80) as f32)
                            .h(10. + rng.below(40) as f32)
                            .rounded(rng.below(12) as f32)
                            .object_fit(fit)
                    } else if rng.below(3) == 0 {
                        icon(svg_icons[rng.below(svg_icons.len())])
                            .w(10. + rng.below(60) as f32)
                            .text_color(rgb(rng.next() as u32 & 0xffffff))
                    } else {
                        random_el(&mut rng, 2)
                    };
                    ui.append(n, el);
                }
                5 if n != ui.root() => ui.remove(n),
                6 => {
                    let y = rng.below(300) as f32;
                    ui.scroll_to(n, y);
                }
                31 => ui.scroll_to_x(n, rng.below(300) as f32),
                // A subtree large enough to be a fade group, with text in it, faded at once.
                33 => {
                    if let Some(c) =
                        ui.append(n, div().flex_col().child(text("faded text in a large subtree")).children(boxes(40)))
                    {
                        ui.set_opacity(c, (rng.below(10) as f32) / 10.);
                    }
                }
                59 => ui.set_rich_text(n, random_spans(&mut rng)),
                60 => {
                    let shadows: Shadows = random_shadows(&mut rng).into();
                    if rng.below(2) == 0 {
                        ui.set_hover(n, move |h| h.shadows = Some(shadows));
                    } else {
                        ui.set_paint(n, move |p| p.shadows = shadows);
                    }
                }
                63 => {
                    let fill = (rng.below(3) > 0).then(|| Box::new(random_shader(&mut rng)));
                    ui.set_paint(n, move |p| p.shader = fill);
                }
                61 | 62 => {
                    let color = (rng.below(3) > 0).then(|| rgb(rng.next() as u32 & 0xffffff));
                    if rng.below(2) == 0 {
                        ui.set_hover(n, move |h| h.text_color = color);
                    } else {
                        ui.set_paint(n, move |p| p.text_color = color);
                    }
                }
                7 => {
                    let p = point(rng.below(800) as f32, rng.below(600) as f32);
                    ui.dispatch(Event::MouseMove { pos: p });
                }
                8 => ui.set_style(n, |s| s.padding.left = style::LengthPercentage::Length(rng.below(10) as f32)),
                10 => {
                    now += Duration::from_millis(rng.below(150) as u64);
                    ui.advance_to(now);
                }
                11 => {
                    let c = rgb(rng.next() as u32 & 0xffffff);
                    let shadow = Shadow::new(
                        Color::BLACK.opacity(0.3),
                        point(2., 3.),
                        rng.below(10) as f32,
                        rng.below(5) as f32 - 2.,
                    );
                    let gradient = (rng.below(2) == 0).then(|| Gradient {
                        angle: rng.below(360) as f32,
                        from: c,
                        to: Color::WHITE,
                    });
                    if rng.below(2) == 0 {
                        ui.set_hover(n, move |h| {
                            h.bg = Some(c);
                            h.gradient = gradient;
                        });
                    } else {
                        ui.set_paint(n, move |p| {
                            p.shadows = shadow.into();
                            p.gradient = gradient;
                            p.text_gradient = gradient;
                            p.backdrop_blur = shadow.blur;
                        });
                    }
                }
                12 => {
                    let transform = Transform {
                        scale: 0.5 + rng.below(10) as f32 / 10.,
                        translate: point(rng.below(9) as f32 - 4., 0.),
                        rotate: [0., 0., 90., 45., -720.5][rng.below(5)],
                    };
                    if rng.below(2) == 0 {
                        ui.set_paint(n, move |p| p.transform = transform);
                    } else {
                        ui.set_hover(n, move |h| {
                            h.scale = Some(transform.scale);
                            h.translate = Some(transform.translate);
                        });
                    }
                }
                13 => {
                    let pos = point(rng.below(800) as f32, rng.below(600) as f32);
                    let button = [PointerButton::Primary, PointerButton::Secondary][rng.below(2)];
                    ui.dispatch(Event::ButtonDown { pos, button });
                }
                14 => {
                    ui.dispatch(Event::MouseUp { pos: point(rng.below(800) as f32, rng.below(600) as f32) });
                }
                15 => {
                    let fill = (rng.below(3) > 0).then(|| ImageFill {
                        id: images[rng.below(images.len())],
                        fit: [Fit::Fill, Fit::Contain, Fit::Cover][rng.below(3)],
                        hole: (rng.below(3) == 0).then(|| Hole {
                            centre: point(rng.below(80) as f32 - 20., rng.below(60) as f32 - 10.),
                            radius: rng.below(40) as f32,
                        }),
                    });
                    ui.set_paint(n, move |p| p.image = fill);
                }
                17 => ui.set_text_color(n, rgb(rng.next() as u32 & 0xffffff)),
                16 => {
                    let k = rng.below(images.len());
                    ui.remove_image(images[k]);
                    images[k] = ui.add_image(picture(6 + rng.below(20) as u32, 4 + rng.below(20) as u32));
                }
                18 => ui.focus(n),
                19 => {
                    let motion = [
                        Motion::Left,
                        Motion::Right,
                        Motion::WordLeft,
                        Motion::WordRight,
                        Motion::Up,
                        Motion::Down,
                        Motion::LineStart,
                        Motion::LineEnd,
                        Motion::Start,
                        Motion::End,
                    ][rng.below(10)];
                    let command = match rng.below(11) {
                        0 => EditCommand::Insert(["a", "x y", "\n", "é"][rng.below(4)].into()),
                        1 => EditCommand::Enter,
                        2 | 3 => EditCommand::Move(motion, rng.below(2) == 0),
                        4 | 5 => EditCommand::Delete(motion),
                        6 => EditCommand::SelectAll,
                        7 => EditCommand::Mark { text: ["ni", "hao"][rng.below(2)].into(), selected: 0..1 },
                        8 => EditCommand::Unmark,
                        9 => EditCommand::Copy,
                        _ => EditCommand::Paste,
                    };
                    ui.edit(command);
                }
                20 => ui.set_input_text(n, ["", "set", "two\nlines"][rng.below(3)]),
                21 => ui.blur(),
                23 => {
                    // Resizes the focused input, which must keep its caret in view.
                    if let Some(f) = ui.focused() {
                        let (w, h) = (20. + rng.below(200) as f32, 10. + rng.below(120) as f32);
                        ui.set_style(f, |s| {
                            s.size.width = style::Dimension::Length(w);
                            s.size.height = style::Dimension::Length(h);
                        });
                    }
                }
                24 => ui.focus_next(),
                25 => ui.focus_previous(),
                26 => {
                    let name = ["tab", "enter", "space", "escape", "down", "a"][rng.below(6)];
                    ui.key(&Key { name: name.into(), shift: rng.below(2) == 0, ..Default::default() });
                }
                27 => {
                    let (a, b) = (
                        point(rng.below(800) as f32, rng.below(600) as f32),
                        point(rng.below(800) as f32, rng.below(600) as f32),
                    );
                    ui.dispatch(Event::MouseDown { pos: a });
                    ui.dispatch(Event::MouseMove { pos: b });
                    if rng.below(2) == 0 {
                        ui.dispatch(Event::MouseUp { pos: b });
                    }
                }
                28 => ui.set_style(n, |s| s.size.height = style::Dimension::Length(rng.below(40) as f32)),
                22 => {
                    let (dx, dy) = (rng.below(120) as f32 - 60., rng.below(120) as f32 - 60.);
                    if let Some(b) = ui.bounds(n) {
                        ui.dispatch(Event::Scroll { pos: point(b.x + b.w / 2., b.y + b.h / 2.), delta: point(dx, dy) });
                    }
                }
                29 => {
                    let on_dismiss: Option<Handler> = (rng.below(2) == 0)
                        .then(|| Box::new(|ui: &mut Ui, id: NodeId| ui.close_overlay(id)) as Handler);
                    let owner = (rng.below(2) == 0).then(|| nodes[rng.below(nodes.len())]);
                    let align = if rng.below(2) == 0 { AnchorAlign::Start } else { AnchorAlign::Center };
                    let anchor = (rng.below(2) == 0).then(|| Anchor {
                        node: nodes[rng.below(nodes.len())],
                        gap: rng.below(12) as f32,
                        align,
                        match_width: rng.below(2) == 0,
                    });
                    let options = Overlay { modal: rng.below(3) == 0, on_dismiss, owner, anchor };
                    let el = random_el(&mut rng, 2).absolute().left(rng.below(300) as f32).top(rng.below(200) as f32);
                    ui.open_overlay(el, options);
                }
                30 => {
                    let open = ui.overlays();
                    if !open.is_empty() {
                        ui.close_overlay(open[rng.below(open.len())]);
                    }
                }
                34 => {
                    // A timed animation of a random node, looping or not, on a spring or an ease.
                    let timing = if rng.below(2) == 0 {
                        Timing::spring(Duration::from_millis(rng.below(300) as u64), rng.below(10) as f32 / 10.)
                    } else {
                        Timing::ease(Duration::from_millis(rng.below(200) as u64), Curve::Linear)
                    };
                    let k = rng.below(5) as f32 / 4.;
                    let call = move |ui: &mut Ui, id: NodeId, t: f32| {
                        ui.set_paint(id, |p| p.transform.translate = point(k * t * 10., 0.))
                    };
                    if rng.below(2) == 0 {
                        ui.animate(n, timing, call);
                    } else {
                        ui.animate_loop(n, timing, call);
                    }
                }
                35 => ui.stop_animation(n),
                36 => ui.set_reduced_motion(rng.below(4) == 0),
                32 => {
                    // A change of scale: every layer is drawn again at the new scale.
                    let (viewport, scale) = (ui.viewport, if ui.scale == 1. { 2. } else { 1. });
                    ui.set_viewport(viewport, scale);
                }
                // A margin of a node: its box and its siblings move.
                37 => {
                    let m = style::LengthPercentageAuto::Length(rng.below(30) as f32 - 6.);
                    ui.set_style(n, |s| {
                        s.margin.top = m;
                        s.margin.left = m;
                    });
                }
                // A size in percent of the parent, which a change of the parent moves.
                38 => ui.set_style(n, |s| s.size.width = style::Dimension::Percent(0.2 + rng.below(9) as f32 / 10.)),
                // Position through the style: in flow, relative, absolute or fixed, with an inset.
                39 => {
                    let position = [
                        style::Position::Static,
                        style::Position::Relative,
                        style::Position::Absolute,
                        style::Position::Fixed,
                    ][rng.below(4)];
                    let (left, bottom) = (rng.below(60) as f32, rng.below(40) as f32);
                    ui.set_style(n, |s| {
                        s.position = position;
                        s.inset.left = style::LengthPercentageAuto::Length(left);
                        s.inset.bottom = style::LengthPercentageAuto::Length(bottom);
                    });
                }
                // Baselines: a row whose children share a first line.
                40 => ui.set_style(n, |s| {
                    s.align_items = [style::AlignItems::BASELINE, style::AlignItems::START, style::AlignItems::STRETCH]
                        [rng.below(3)]
                }),
                // A window of another size: the root and the overlay host lay out again.
                41 => {
                    let (w, h) = (300. + rng.below(600) as f32, 200. + rng.below(500) as f32);
                    let scale = ui.scale;
                    ui.set_viewport(size(w, h), scale);
                }
                // An overflow of a node: what its content reaches the parent or clips.
                43 => {
                    let axis = [style::Overflow::Visible, style::Overflow::Hidden, style::Overflow::Scroll];
                    let (x, y) = (axis[rng.below(3)], axis[rng.below(3)]);
                    ui.set_style(n, |s| s.overflow = style::Point { x, y });
                }
                // A child inserted at a random index among many siblings.
                51 => {
                    let index = rng.below(ui.children(n).len() + 1);
                    ui.insert(n, index, random_el(&mut rng, 2));
                }
                52 => ui.clear_children(n),
                // Many siblings at once: a column of equal rows, and a row of boxes.
                53 => {
                    let column = rng.below(2) == 0;
                    for k in 0..24 {
                        let row = div().h(3. + (k % 3) as f32).bg(rgb(0x200000 + k as u32));
                        ui.append(n, if column { row } else { row.w(4.) });
                    }
                }
                // A style change in a bare subtree, the subtree removed, and a node appended in another layer, in one frame.
                54 => {
                    let inner = Slot::default();
                    if let Some(bare) = ui.append(n, div().absolute().child(div().slot(&inner))) {
                        ui.prepare();
                        ui.set_style(inner.get().unwrap(), |s| s.flex_grow = 1.);
                        ui.remove(bare);
                        let layer_of = |ui: &Ui, id: NodeId| ui.resolve(id).map(|i| ui.nodes[i as usize].layer);
                        let others: Vec<NodeId> =
                            all_nodes(&ui).into_iter().filter(|&o| layer_of(&ui, o) != layer_of(&ui, n)).collect();
                        if !others.is_empty() {
                            ui.append(others[rng.below(others.len())], swapped_in(&mut rng));
                        }
                    }
                }
                // Grows or shrinks a flex child.
                42 => ui.set_style(n, |s| {
                    s.flex_grow = rng.below(3) as f32;
                    s.flex_shrink = rng.below(2) as f32;
                }),
                // A height, a least height or a greatest height in percent of the parent's height, or none of them.
                44 => {
                    let percent = rng.below(4) as f32 / 3.;
                    let which = rng.below(4);
                    ui.set_style(n, |s| match which {
                        0 => s.size.height = style::Dimension::Percent(percent),
                        1 => s.min_size.height = style::LengthPercentageAuto::Percent(percent),
                        2 => s.max_size.height = style::LengthPercentageAuto::Percent(percent),
                        _ => {
                            s.size.height = style::Dimension::Auto;
                            s.min_size.height = style::LengthPercentageAuto::Auto;
                            s.max_size.height = style::LengthPercentageAuto::Auto;
                        }
                    });
                }
                45 => {
                    let ratio = [None, Some(1.), Some(2.), Some(0.5)][rng.below(4)];
                    ui.set_style(n, |s| s.aspect_ratio = ratio);
                }
                // A window of another height and the same width, which a percent of its height follows.
                46 => {
                    let (width, scale) = (ui.viewport.w, ui.scale);
                    ui.set_viewport(size(width, [0., 1., 100., 300., 600.][rng.below(5)]), scale);
                }
                // A node swapped for another in one frame: the new one takes the slot of the old one.
                47 => {
                    if let Some(parent) = ui.parent(n).filter(|_| n != ui.root() && !ui.overlays().contains(&n)) {
                        ui.remove(n);
                        ui.append(parent, swapped_in(&mut rng));
                    }
                }
                48 => {
                    ui.clear_children(n);
                    ui.append(n, swapped_in(&mut rng));
                }
                // A box as narrow as a letter or less: texts wrap and are cut in it.
                49 => ui.set_style(n, |s| s.size.width = style::Dimension::Length([0., 1., 8., 20.][rng.below(4)])),
                // A text of one character, a space now and then.
                50 => ui.set_text(n, [" ", "a", "b", " "][rng.below(4)]),
                58 => ui.set_grid_columns(n, grid_tracks(&mut rng)),
                55 => {
                    let margin = random_margin(&mut rng);
                    ui.set_style(n, |s| s.margin = margin);
                }
                56 => ui.set_style(n, |s| s.aspect_ratio = [None, Some(1.), Some(2.)][rng.below(3)]),
                57 => ui.set_style(n, |s| {
                    s.min_size.width = style::LengthPercentageAuto::Length(rng.below(60) as f32);
                    s.max_size.height = style::LengthPercentageAuto::Length(20. + rng.below(80) as f32);
                }),
                _ if n != ui.root() => ui.set_style(n, |s| {
                    s.display =
                        if s.display == style::Display::None { style::Display::Block } else { style::Display::None };
                }),
                _ => {}
            }
            if rng.below(3) == 0 {
                continue;
            }
            if trims.below(8) == 0 {
                ui.trim_memory([Trim::Idle, Trim::Hidden][trims.below(2)]);
            }
            ui.prepare();
            if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::invariants_tests::check_invariants(&ui)
            })) {
                let what = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                panic!("seed {seed} step {step} op {op}: {what}");
            }
            groups_seen += ui.nodes.iter().filter(|n| n.live && n.fades).count();
            springs_seen += ui.animating.iter().filter(|&&n| matches!(ui.nodes[n as usize].rare.anim.as_deref(), Some(a) if matches!(a.timing, Timing::Spring { .. }))).count();
            enters_seen += ui
                .animating
                .iter()
                .filter(|&&n| ui.nodes[n as usize].rare.anim.as_deref().is_some_and(|a| a.start.is_none()))
                .count();
            timed_seen += ui.timed.len();
            groups_with_text += (0..ui.nodes.len() as u32)
                .filter(|&i| ui.nodes[i as usize].live && ui.nodes[i as usize].fades && holds_text(&ui, i))
                .count();
            for (l, offset) in scroll_offsets(&ui) {
                let id = ui.id(ui.layers[l as usize].root);
                assert!(
                    offset.y <= ui.max_scroll(id).unwrap() && offset.x <= ui.max_scroll_x(id).unwrap(),
                    "seed {seed} step {step} op {op}: a scroll past its content"
                );
            }
            let stats = ui.stats();
            if stats.instances_encoded > 0 && stats.instances_copied == 0 {
                in_place_frames += 1;
            }
            if stats.instances_copied > 0 {
                partial_frames += 1;
            }
            if raw_instances(&ui).iter().any(|(_, v)| v.iter().any(is_spare)) {
                spare_frames += 1;
            }
            let incremental = FrameSeen::of(&ui);
            rested_seen += usize::from(incremental.has_rested());
            ranges_used += follow_changes(&ui, &mut copies);
            for (l, v) in &raw_instances(&ui) {
                assert!(
                    bit_images(&[(*l, copies[*l as usize].1.clone())]) == bit_images(&[(*l, v.clone())]),
                    "seed {seed} step {step} op {op}: a copy of layer {l} made from the changes differs"
                );
            }
            let ranges = drawn_ranges(&ui);
            let (hovered, offsets) = (ui.hovered(), scroll_offsets(&ui));
            ui.invalidate_all_layout();
            for l in 0..ui.layers.len() {
                if ui.layers[l].live {
                    ui.layers[l].mark_whole();
                }
            }
            ui.prepare();
            let full = FrameSeen::of(&ui);
            follow_changes(&ui, &mut copies);
            assert_eq!(
                (hovered, offsets),
                (ui.hovered(), scroll_offsets(&ui)),
                "seed {seed} step {step} op {op}: hover or scroll differs"
            );
            incremental.assert_rebuilt_as(&full, &format!("seed {seed} step {step} op {op}"));
            assert_eq!(
                ranges,
                drawn_ranges(&ui),
                "seed {seed} step {step} op {op}: a node's instances are not where its range says"
            );
        }
    }
    assert!(groups_seen > 0, "the fuzz never made a fade group");
    assert!(groups_with_text > 0, "the fuzz never made a fade group that holds text");
    assert!(rested_seen > 0, "the fuzz never turned a node back to 0");
    assert!(ranges_used > 0, "the fuzz never brought a copy up to date from ranges");
    assert!(springs_seen > 0, "the fuzz never ran a spring");
    assert!(enters_seen > 0, "the fuzz never built a node that enters");
    assert!(timed_seen > 0, "the fuzz never started a timed animation");
    assert!(in_place_frames > 0, "the fuzz never wrote a frame in place");
    assert!(spare_frames > 0, "the fuzz never kept room for a text");
    assert!(partial_frames > 0, "the fuzz never copied the rest of a layer");
}

fn list_ui(count: usize, row: impl Fn(usize) -> f32 + 'static) -> (Ui, VirtualList) {
    let c = Slot::default();
    let mut ui = ui(div().size_full().child(div().h(100.).overflow_y_scroll().slot(&c)));
    let mut list = VirtualList::new(&mut ui, c.get().unwrap(), count, 20.);
    list.update(&mut ui, &mut |_, i| div().h(row(i)).bg(rgb(0x112233)));
    ui.prepare();
    (ui, list)
}

fn indices(list: &VirtualList) -> Vec<usize> {
    list.items().map(|(i, _)| i).collect()
}

#[test]
fn virtual_list_builds_only_what_is_in_view() {
    let (mut ui, mut list) = list_ui(1000, |_| 20.);
    assert_eq!(indices(&list), (0..5).collect::<Vec<_>>());
    assert!(ui.node_count() < 12);
    let c = list.container();
    assert_eq!(ui.max_scroll(c), Some(1000. * 20. - 100.));
    ui.scroll_to(c, 30.);
    list.update(&mut ui, &mut |_, _| div().h(20.));
    assert_eq!(indices(&list), (1..7).collect::<Vec<_>>());
    let first = list.item(1).unwrap();
    assert_eq!(ui.bounds(first).map(|r| r.y), Some(20. - 30.));
    ui.scroll_to(c, 1e9);
    list.update(&mut ui, &mut |_, _| div().h(20.));
    assert_eq!(indices(&list), (995..1000).collect::<Vec<_>>());
    assert_eq!(ui.max_scroll(c), Some(1000. * 20. - 100.));
    ui.scroll_to(c, 0.);
    list.update(&mut ui, &mut |_, _| div().h(20.));
    assert_eq!(indices(&list), (0..5).collect::<Vec<_>>());
}

#[test]
fn virtual_list_keeps_content_still_while_items_come_and_go() {
    let (mut ui, mut list) = list_ui(500, |i| 10. + (i % 7) as f32 * 9.);
    let c = list.container();
    let build = &mut |_: &mut Ui, i: usize| div().h(10. + (i % 7) as f32 * 9.);
    for step in 0..400 {
        let before = ui.scroll_y(c).unwrap();
        let anchor = list.items().map(|(i, n)| (i, ui.bounds(n).unwrap().y)).last().unwrap();
        ui.scroll_to(c, before + 13.);
        let moved = ui.scroll_y(c).unwrap() - before;
        list.update(&mut ui, build);
        ui.prepare();
        if let Some(n) = list.item(anchor.0) {
            assert_eq!(ui.bounds(n).unwrap().y, anchor.1 - moved, "step {step}");
        }
        let view = ui.bounds(c).unwrap();
        let rects: Vec<Rect> = list.items().map(|(_, n)| ui.bounds(n).unwrap()).collect();
        assert!(rects.first().unwrap().y <= view.y + 0.01, "step {step}: a gap above");
        assert!(rects.last().unwrap().bottom() >= view.bottom() - 0.01 || list.items().last().unwrap().0 == 499);
        for w in rects.windows(2) {
            assert_eq!(w[0].bottom(), w[1].y, "step {step}: items overlap or leave a gap");
        }
    }
}

#[test]
fn a_jump_to_the_end_of_a_long_list_builds_only_what_is_in_view() {
    let (mut ui, mut list) = list_ui(100_000, |_| 30.);
    let mut built = 0;
    for _ in 0..4 {
        ui.scroll_to(list.container(), 1e9);
        list.update(&mut ui, &mut |_, _| {
            built += 1;
            div().h(30.)
        });
        ui.prepare();
    }
    assert!(list.item(99_999).is_some());
    assert!(built < 30, "{built} rows were built");
}

/// One jump, as a drag of the scrollbar makes, with rows lower and higher than the estimate.
#[test]
fn one_jump_to_the_end_of_a_list_reaches_the_end() {
    for (estimate, tall) in [(200., 10.), (120., 45.), (80., 60.), (50., 400.), (30., 30.)] {
        for overscan in [0., 100.] {
            let case = format!("estimate {estimate}, tall {tall}, overscan {overscan}");
            let mut ui = ui(div().size_full());
            let scroller = ui.append(ui.root(), div().w(400.).h(300.).overflow_y_scroll()).unwrap();
            let mut list = VirtualList::new(&mut ui, scroller, 300, estimate).with_overscan(overscan);
            let built = Rc::new(std::cell::Cell::new(0));
            let count = built.clone();
            let mut build = move |_: &mut Ui, _: usize| {
                count.set(count.get() + 1);
                div().h(tall).w_full()
            };
            list.update(&mut ui, &mut build);
            ui.prepare();
            built.set(0);
            ui.scroll_to(scroller, 1e7);
            list.update(&mut ui, &mut build);
            ui.prepare();
            let m = ui.scroll_metrics(scroller).unwrap();
            let gap = m.content.h - m.view.h - m.offset.y;
            assert!(gap.abs() < 0.5 && list.item(299).is_some(), "{case}: {gap} before the end");
            let fit = ((300. + overscan) / tall).ceil() as usize + 3;
            assert!(built.get() <= 2 * fit, "{case}: {} rows were built, and {fit} fit", built.get());
            // From there a small step up moves what is in view by just that step.
            for _ in 0..40 {
                let at = ui.scroll_y(scroller).unwrap();
                let (index, node) = list.items().next().unwrap();
                let before = ui.bounds(node).unwrap().y;
                ui.scroll_to(scroller, at - 7.);
                list.update(&mut ui, &mut build);
                ui.prepare();
                let after = ui.bounds(list.item(index).unwrap()).unwrap().y;
                assert!((after - before - 7.).abs() < 0.1, "{case}: row {index} went from {before} to {after}");
            }
        }
    }
}

/// A jump up passes over the rows between, as a jump down does.
#[test]
fn a_jump_up_a_list_builds_only_what_is_in_view() {
    for (estimate, tall) in [(30., 30.), (80., 60.), (200., 10.), (50., 400.)] {
        for part in [0., 0.25, 0.5] {
            let case = format!("estimate {estimate}, tall {tall}, to {part} of the way");
            let mut ui = ui(div().size_full());
            let scroller = ui.append(ui.root(), div().w(400.).h(300.).overflow_y_scroll()).unwrap();
            let mut list = VirtualList::new(&mut ui, scroller, 5000, estimate).with_overscan(100.);
            let built = Rc::new(std::cell::Cell::new(0));
            let count = built.clone();
            let mut build = move |_: &mut Ui, _: usize| {
                count.set(count.get() + 1);
                div().h(tall).w_full()
            };
            ui.prepare();
            ui.scroll_to(scroller, 1e9);
            list.update(&mut ui, &mut build);
            ui.prepare();
            built.set(0);
            let to = ui.scroll_y(scroller).unwrap() * part;
            ui.scroll_to(scroller, to);
            list.update(&mut ui, &mut build);
            ui.prepare();
            // Rows are built by the estimate until they are measured.
            let fit = (500. / estimate.min(tall)).ceil() as usize + 3;
            assert!(built.get() <= 2 * fit, "{case}: {} rows were built, and {fit} fit", built.get());
            let view = ui.bounds(scroller).unwrap();
            // The scroll may move with the heights above, but the row asked for is at the top.
            let asked = (to / estimate) as usize;
            let top = list.items().find(|&(_, n)| {
                let row = ui.bounds(n).unwrap();
                row.y + row.h > view.y + 0.1
            });
            let top = top.unwrap().0;
            // The place asked for can be anywhere in the estimated height of its row.
            let slack = (estimate / tall).ceil() as usize;
            assert!(top >= asked && top - asked <= slack, "{case}: row {top} is at the top, not {asked}");
            let first = ui.bounds(list.items().next().unwrap().1).unwrap();
            let last = ui.bounds(list.items().last().unwrap().1).unwrap();
            assert!(first.y <= view.y + 0.1 && last.y + last.h >= view.y + view.h - 0.1, "{case}: a gap");
        }
    }
}

/// A row that is added does not pull the view down: the app decides whether to follow.
#[test]
fn a_row_added_to_a_list_at_its_end_does_not_scroll_it() {
    let (mut ui, mut list) = list_ui(50, |_| 30.);
    let mut build = |_: &mut Ui, _: usize| div().h(30.);
    let id = list.container();
    ui.scroll_to(id, 1e7);
    list.update(&mut ui, &mut build);
    ui.prepare();
    let at = ui.scroll_y(id);
    list.set_count(&mut ui, 51);
    list.update(&mut ui, &mut build);
    ui.prepare();
    assert_eq!(ui.scroll_y(id), at);
}

/// A list that opens at its end, as a chat does, knows no height above it.
#[test]
fn virtual_list_keeps_content_still_when_rows_above_are_not_as_high_as_estimated() {
    let mut steps = 0;
    for tall in [20., 130., 700.] {
        let height = move |i: usize| if i.is_multiple_of(3) { tall } else { 45. };
        let mut ui = ui(div().size_full());
        let scroller = ui.append(ui.root(), div().w(400.).h(300.).overflow_y_scroll()).unwrap();
        let mut list = VirtualList::new(&mut ui, scroller, 200, 80.);
        let mut build = move |_: &mut Ui, i: usize| div().h(height(i)).w_full();
        for _ in 0..6 {
            ui.scroll_to(scroller, 1e7);
            list.update(&mut ui, &mut build);
            ui.prepare();
        }
        assert!(list.item(199).is_some() && list.item(0).is_none());
        loop {
            let (index, node) = list.items().next().unwrap();
            let (before, at) = (ui.bounds(node).unwrap().y, ui.scroll_y(scroller).unwrap());
            if at < 37. {
                break;
            }
            ui.scroll_to(scroller, at - 37.);
            list.update(&mut ui, &mut build);
            ui.prepare();
            let after = ui.bounds(list.item(index).unwrap()).unwrap().y;
            assert!((after - before - 37.).abs() < 0.1, "tall {tall}: row {index} went from {before} to {after}");
            steps += 1;
            assert!(steps < 10_000, "the list never reaches its start");
        }
        ui.scroll_to(scroller, 0.);
        list.update(&mut ui, &mut build);
        ui.prepare();
        assert_eq!(ui.bounds(list.item(0).unwrap()).unwrap().y, 0., "tall {tall}");
    }
    assert!(steps > 300);
}

#[test]
fn hidden_nodes_lay_out_and_draw_nothing_with_text_inside() {
    let badge = Slot::default();
    let mut ui = ui(div()
        .size_full()
        .child(div().w(40.).h(40.).bg(rgb(0x112233)).child(div().bg(rgb(0xff0000)).hidden().slot(&badge).child("12"))));
    let drawn = |ui: &Ui| instances(ui).iter().map(|(_, v)| v.len()).sum::<usize>();
    assert_eq!(drawn(&ui), 1);
    let badge = badge.get().unwrap();
    ui.set_style(badge, |s| s.display = style::Display::Block);
    ui.prepare();
    assert_eq!(drawn(&ui), 1 + 1 + 2);
    ui.set_style(badge, |s| s.display = style::Display::None);
    ui.prepare();
    assert_eq!(drawn(&ui), 1);
}

#[test]
fn hovering_patches_and_never_encodes() {
    let rows: Vec<El> = (0..20).map(|i| div().h(20.).hover_bg(rgb(0x334455)).child(format!("row {i}"))).collect();
    let mut ui = ui(div().size_full().child(div().h(200.).overflow_y_scroll().children(rows)));
    for y in 0..40 {
        ui.dispatch(Event::MouseMove { pos: point(50., 5. + y as f32 * 4.) });
        ui.prepare();
        assert_eq!(ui.stats().layers_encoded, 0, "move {y}");
    }
    let c = ui.children(ui.root())[0];
    for _ in 0..10 {
        ui.dispatch(Event::Scroll { pos: point(50., 50.), delta: point(0., 13.) });
        ui.prepare();
        assert_eq!(ui.stats().layers_encoded, 0);
        assert_eq!(ui.stats().layout_runs, 0);
    }
    assert!(ui.scroll_y(c).unwrap() > 0.);
}

#[test]
fn overflow_hidden_clips_each_instance_without_a_layer() {
    let (outer, inner) = (Slot::default(), Slot::default());
    let ui = ui(div().size_full().child(
        div()
            .w(100.)
            .h(50.)
            .border(2.)
            .border_color(Color::BLACK)
            .overflow_hidden()
            .slot(&outer)
            .child(div().w(300.).h(20.).bg(rgb(0xff0000)).slot(&inner).child(text("long text"))),
    ));
    assert_eq!(ui.layer_count(), 2, "the page root's layer and the overlay host's");
    let quads = ui.layer_instances(0).0;
    let (own, below) = quads.split_first().unwrap();
    assert_eq!(own.clip, NO_CLIP, "a node is not cut by its own clip");
    assert!(!below.is_empty());
    for i in below {
        assert_eq!(i.clip, [2., 2., 98., 48.], "children are cut to the padding box");
    }
    let inside = ui.hit_test(point(50., 10.)).unwrap();
    assert!(inside == inner.get().unwrap() || ui.children(inner.get().unwrap()).contains(&inside));
    assert_eq!(ui.hit_test(point(150., 10.)), Some(ui.root()), "no hit past the clip");
    assert_ne!(ui.hit_test(point(150., 10.)), outer.get());
}

#[test]
fn a_patch_keeps_the_clip_of_its_ancestors() {
    let a = Slot::default();
    let mut ui = ui(div()
        .size_full()
        .child(div().w(40.).h(40.).overflow_hidden().child(div().w(80.).h(20.).bg(Color::BLACK).slot(&a))));
    ui.set_bg(a.get().unwrap(), rgb(0x00ff00));
    ui.prepare();
    assert_eq!(ui.stats().patches, 1);
    assert_eq!(ui.stats().layers_encoded, 0);
    assert_eq!(ui.layer_instances(0).0[0].clip, [0., 0., 40., 40.]);
}

#[test]
fn a_canvas_draws_in_its_own_coordinates_with_the_clip_and_opacity_around_it() {
    let ui = ui(div().size_full().p(10.).child(
        div().w(50.).h(50.).overflow_hidden().opacity(0.5).child(
            canvas(|c| {
                assert_eq!(c.size, size(40., 20.));
                c.line(point(0., 0.), point(40., 20.), 2., Color::BLACK);
                c.triangle(point(0., 0.), point(6., 0.), point(3., 4.), Color::BLACK);
                c.arc(point(20., 10.), 8., 0., 1., 4., Color::BLACK);
            })
            .w(40.)
            .h(20.),
        ),
    ));
    let shapes = ui.layer_instances(0).0;
    assert_eq!(shapes.iter().map(|i| i.kind).collect::<Vec<_>>(), [KIND_SEGMENT, KIND_POLY4, KIND_ARC]);
    assert_eq!(shapes[0].rect, [10., 10., 50., 30.], "both ends, moved to the node");
    assert_eq!(shapes[0].data[0], 1., "half the width");
    assert_eq!(shapes[2].rect, [30., 20., 8., 2.]);
    for s in shapes {
        assert_eq!(s.clip, [10., 10., 60., 60.]);
        assert_eq!(s.color, Color::BLACK.opacity(0.5).pack_premul());
    }
}

#[test]
fn repainting_the_same_shapes_patches_and_more_shapes_re_encode() {
    use std::cell::Cell;
    use std::rc::Rc;
    let (points, slot) = (Rc::new(Cell::new(3usize)), Slot::default());
    let data = points.clone();
    let mut ui = ui(div().size_full().child(
        canvas(move |c| {
            let pts: Vec<Point> = (0..data.get()).map(|i| point(i as f32 * 10., (i % 2) as f32 * 5.)).collect();
            c.area(&pts, 20., Color::BLACK);
            c.polyline(&pts, 1., Color::WHITE);
        })
        .w(100.)
        .h(20.)
        .slot(&slot),
    ));
    let canvas_node = slot.get().unwrap();
    assert_eq!(ui.layer_instances(0).0.len(), 4);
    ui.repaint(canvas_node);
    ui.prepare();
    assert_eq!((ui.stats().patches, ui.stats().layers_encoded), (1, 0));
    points.set(5);
    ui.repaint(canvas_node);
    ui.prepare();
    assert_eq!(ui.stats().layers_encoded, 1);
    assert_eq!(ui.layer_instances(0).0.len(), 8);
}

fn shown_color(ui: &Ui) -> u32 {
    instances(ui)[0].1[0].color
}

/// The ease-out cubic at halfway, which the transitions below land on.
const HALF_EASED: f32 = 0.875;

#[test]
fn shadow_spread_grows_and_offsets_the_shape() {
    let ui = ui(div().size_full().child(div().w(100.).h(50.).rounded(4.).shadow(Color::BLACK, point(4., 6.), 10., 3.)));
    let s = instances(&ui)[0].1[0];
    assert_eq!(s.kind, KIND_SHADOW);
    // The shape is 106 x 56 at (1, 3); the blur adds 1.5 * 10 on each side.
    assert_eq!(s.rect, [-14., -12., 136., 86.]);
    assert_eq!(s.data, [7.; 4]);
    assert_eq!(s.border, 10.);
}

#[test]
fn a_negative_spread_shrinks_the_shape_and_its_corners_stop_at_zero() {
    let ui = ui(div().size_full().child(div().w(100.).h(50.).rounded(4.).shadow(Color::BLACK, point(0., 0.), 0., -6.)));
    let s = instances(&ui)[0].1[0];
    assert_eq!(s.rect, [6., 6., 88., 38.]);
    assert_eq!(s.data, [0.; 4]);
}

#[test]
fn a_shadow_is_one_instance_under_the_node() {
    let ui =
        ui(div().size_full().child(div().w(100.).h(50.).bg(rgb(0xff0000)).shadow(Color::BLACK, point(0., 2.), 4., 0.)));
    let kinds: Vec<u32> = instances(&ui)[0].1.iter().map(|i| i.kind).collect();
    assert_eq!(kinds, [KIND_SHADOW, KIND_QUAD]);
}

#[test]
fn a_gradient_is_one_instance_with_both_colours() {
    let ui = ui(div().size_full().child(div().w(100.).h(50.).bg_gradient(90., rgb(0xff0000), rgb(0x0000ff))));
    let v = &instances(&ui)[0].1;
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].kind, KIND_GRADIENT);
    assert_eq!(v[0].rect, [0., 0., 100., 50.]);
    assert_eq!(v[0].color, rgb(0xff0000).pack_premul());
    assert_eq!(v[0].border_color, rgb(0x0000ff).pack_premul());
    assert_eq!(v[0].border, std::f32::consts::FRAC_PI_2);
}

#[test]
fn a_state_has_its_own_gradient_and_border() {
    let (rest, over, held) = (rgb(0xff0000), rgb(0x00ff00), rgb(0x0000ff));
    let mut ui = ui(div().size_full().child(
        div()
            .w(100.)
            .h(50.)
            .border(1.)
            .bg_gradient(90., rest, rest)
            .hover_bg_gradient(90., over, over)
            .active_bg_gradient(90., held, held)
            .active_border_color(held),
    ));
    let colors = |ui: &Ui| instances(ui).iter().flat_map(|(_, v)| v.iter().map(|i| i.color)).collect::<Vec<_>>();
    ui.prepare();
    assert!(colors(&ui).contains(&rest.pack_premul()));
    ui.dispatch(Event::MouseMove { pos: point(10., 10.) });
    ui.prepare();
    assert!(colors(&ui).contains(&over.pack_premul()) && !colors(&ui).contains(&rest.pack_premul()));
    ui.dispatch(Event::MouseDown { pos: point(10., 10.) });
    ui.prepare();
    assert!(colors(&ui).contains(&held.pack_premul()) && !colors(&ui).contains(&over.pack_premul()));
    let pressed = held.pack_premul();
    let border = instances(&ui).iter().flat_map(|(_, v)| v).any(|i| i.border_color == pressed && i.color != pressed);
    assert!(border, "the pressed border");
}

#[test]
fn a_gradient_with_a_border_is_two_instances() {
    let ui = ui(div().size_full().child(
        div()
            .w(100.)
            .h(50.)
            .rounded(8.)
            .bg_gradient(0., Color::BLACK, Color::WHITE)
            .border(2.)
            .border_color(rgb(0x333333)),
    ));
    let v = &instances(&ui)[0].1;
    assert_eq!(v.iter().map(|i| i.kind).collect::<Vec<_>>(), [KIND_GRADIENT, KIND_QUAD]);
    assert_eq!(v[1].color, 0, "the border quad has no fill");
    assert_eq!(v[1].border_color, rgb(0x333333).pack_premul());
    assert_eq!(v[1].border, 2.);
}

#[test]
fn a_hover_transition_eases_the_shown_colour_and_only_patches() {
    let a = Slot::default();
    let mut ui = ui(div()
        .size_full()
        .child(div().h(20.).bg(rgb(0xff0000)).hover_bg(rgb(0x0000ff)).transition(Duration::from_millis(200)).slot(&a)));
    let t0 = ui.now;
    let (red, blue) = (rgb(0xff0000), rgb(0x0000ff));
    ui.advance_to(t0);
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    ui.prepare();
    assert_eq!(shown_color(&ui), red.pack_premul());
    assert_eq!((ui.stats().layout_runs, ui.stats().layers_encoded, ui.stats().patches), (0, 0, 1));
    assert!(ui.wants_frame());

    ui.advance_to(t0 + Duration::from_millis(100));
    ui.prepare();
    assert_eq!(shown_color(&ui), red.lerp(blue, HALF_EASED).pack_premul());
    assert_eq!((ui.stats().layout_runs, ui.stats().layers_encoded, ui.stats().patches), (0, 0, 1));
    assert!(ui.wants_frame());

    ui.advance_to(t0 + Duration::from_millis(200));
    ui.prepare();
    assert_eq!(shown_color(&ui), blue.pack_premul());
    assert!(!ui.wants_frame());
    assert!(a.get().is_some());
}

#[test]
fn a_change_during_a_transition_starts_from_the_paint_shown_then() {
    let mut ui = ui(div()
        .size_full()
        .child(div().h(20.).bg(rgb(0xff0000)).hover_bg(rgb(0x0000ff)).transition(Duration::from_millis(200))));
    let t0 = ui.now;
    let (red, blue) = (rgb(0xff0000), rgb(0x0000ff));
    let mid = red.lerp(blue, HALF_EASED);
    ui.advance_to(t0);
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    ui.advance_to(t0 + Duration::from_millis(100));
    ui.prepare();
    ui.dispatch(Event::MouseMove { pos: point(500., 500.) });
    ui.prepare();
    assert_eq!(shown_color(&ui), mid.pack_premul(), "leaving starts where the paint was");
    ui.advance_to(t0 + Duration::from_millis(200));
    ui.prepare();
    assert_eq!(shown_color(&ui), mid.lerp(red, HALF_EASED).pack_premul());
    ui.advance_to(t0 + Duration::from_millis(300));
    ui.prepare();
    assert_eq!(shown_color(&ui), red.pack_premul());
    assert!(!ui.wants_frame());
}

#[test]
fn set_bg_eases_and_a_zero_duration_jumps() {
    let a = Slot::default();
    let mut ui =
        ui(div().size_full().child(div().h(20.).bg(rgb(0xff0000)).transition(Duration::from_millis(100)).slot(&a)));
    let t0 = ui.now;
    let id = a.get().unwrap();
    ui.advance_to(t0);
    ui.set_bg(id, rgb(0x0000ff));
    ui.prepare();
    assert_eq!(shown_color(&ui), rgb(0xff0000).pack_premul());
    ui.advance_to(t0 + Duration::from_millis(50));
    ui.prepare();
    assert_eq!(shown_color(&ui), rgb(0xff0000).lerp(rgb(0x0000ff), HALF_EASED).pack_premul());
    assert_eq!((ui.stats().layout_runs, ui.stats().layers_encoded), (0, 0));
    ui.advance_to(t0 + Duration::from_millis(100));
    ui.prepare();
    assert_eq!(shown_color(&ui), rgb(0x0000ff).pack_premul());
    assert!(!ui.wants_frame());
}

#[test]
fn a_zero_duration_transition_jumps_at_once() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(div().h(20.).bg(rgb(0xff0000)).transition(Duration::ZERO).slot(&a)));
    ui.set_bg(a.get().unwrap(), rgb(0x0000ff));
    ui.prepare();
    assert_eq!(shown_color(&ui), rgb(0x0000ff).pack_premul());
    assert!(!ui.wants_frame());
}

#[test]
fn a_missing_shadow_or_gradient_moves_from_transparent_or_the_background() {
    let plain = Paint { bg: rgb(0xff0000), ..Default::default() };
    let shadowed = Paint {
        bg: rgb(0xff0000),
        shadows: Shadow::new(Color::BLACK, point(0., 4.), 8., 2.).into(),
        gradient: Some(Gradient { angle: 90., from: rgb(0x00ff00), to: rgb(0x0000ff) }),
        ..Default::default()
    };
    let mid = plain.lerp(&shadowed, 0.5);
    let s = mid.shadows[0];
    assert_eq!(s.color.a, 0.5);
    assert_eq!((s.offset.y, s.blur, s.spread), (4., 8., 2.), "the missing shadow keeps the other one's shape");
    let g = mid.gradient.unwrap();
    assert_eq!(g.angle, 90.);
    assert_eq!(g.from, rgb(0xff0000).lerp(rgb(0x00ff00), 0.5));
    assert_eq!(g.to, rgb(0xff0000).lerp(rgb(0x0000ff), 0.5));
    let end = shadowed.lerp(&plain, 1.);
    assert_eq!(end.shadows[0].color.a, 0.);
    assert_eq!(end.gradient.unwrap().from, rgb(0xff0000));
}

#[test]
fn a_hover_shadow_replaces_the_base_shadow_while_hovered() {
    let mut ui = ui(div().size_full().child(
        div().w(100.).h(50.).bg(rgb(0xff0000)).shadow(Color::BLACK, point(0., 2.), 4., 0.).hover_shadow(
            Color::BLACK,
            point(0., 8.),
            20.,
            0.,
        ),
    ));
    let blur = |ui: &Ui| instances(ui)[0].1.iter().find(|i| i.kind == KIND_SHADOW).expect("a shadow").border;
    assert_eq!(blur(&ui), 4.);
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    ui.prepare();
    assert_eq!(blur(&ui), 20.);
    ui.dispatch(Event::MouseMove { pos: point(500., 500.) });
    ui.prepare();
    assert_eq!(blur(&ui), 4.);
}

#[test]
fn without_a_hover_shadow_the_base_shadow_stays_on_hover() {
    let mut ui = ui(div().size_full().child(div().w(100.).h(50.).bg(rgb(0xff0000)).hover_bg(rgb(0x0000ff)).shadow(
        Color::BLACK,
        point(0., 2.),
        4.,
        0.,
    )));
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    ui.prepare();
    let shadow = instances(&ui)[0].1.iter().find(|i| i.kind == KIND_SHADOW).expect("a shadow").border;
    assert_eq!(shadow, 4.);
}

fn shown_transform(ui: &Ui, id: NodeId) -> Transform {
    let n = ui.resolve(id).unwrap();
    ui.shown_paint(n).transform
}

fn press_at(ui: &mut Ui, pos: Point) {
    ui.dispatch(Event::MouseDown { pos });
    ui.prepare();
}

#[test]
fn a_scale_maps_the_own_box_about_its_centre_and_keeps_the_layout() {
    let a = Slot::default();
    let ui = ui(div().size_full().child(div().w(100.).h(50.).bg(rgb(0xff0000)).scale(2.).slot(&a)));
    let quad = ui.layer_instances(0).0[0];
    assert_eq!(quad.rect, [-50., -25., 200., 100.]);
    assert_eq!(ui.layout_size(a.get().unwrap()), Some(Size { w: 100., h: 50. }));
}

#[test]
fn a_transform_scales_radii_and_border_and_moves_the_box() {
    let ui = ui(div().size_full().child(
        div()
            .w(100.)
            .h(50.)
            .rounded(4.)
            .border(1.)
            .border_color(Color::BLACK)
            .bg(rgb(0xff0000))
            .scale(2.)
            .translate(10., 5.),
    ));
    let quad = ui.layer_instances(0).0[0];
    assert_eq!(quad.kind, KIND_QUAD);
    assert_eq!(quad.rect, [-40., -20., 200., 100.]);
    assert_eq!(quad.data, [8.; 4]);
    assert_eq!(quad.border, 2.);
}

#[test]
fn a_transform_scales_glyphs_about_the_text_box_centre() {
    let plain = ui(div().size_full().child(text("ab")));
    let scaled = ui(div().size_full().child(text("ab").scale(2.)));
    let (g, s) = (plain.layer_instances(0).0, scaled.layer_instances(0).0);
    assert!(!g.is_empty());
    assert_eq!(g.len(), s.len());
    let size = scaled.layout_size(scaled.children(scaled.root())[0]).unwrap();
    let c = Point { x: size.w / 2., y: size.h / 2. };
    for (a, b) in g.iter().zip(s) {
        assert_eq!(
            b.rect,
            [c.x + (a.rect[0] - c.x) * 2., c.y + (a.rect[1] - c.y) * 2., a.rect[2] * 2., a.rect[3] * 2.]
        );
        assert_eq!(b.data, a.data, "the atlas rectangle is not scaled");
    }
}

fn text_glyphs(ui: &Ui) -> Vec<Instance> {
    ui.layer_instances(0).0.to_vec()
}

#[test]
fn an_emoji_is_a_colour_glyph_and_the_other_glyphs_stay_plain() {
    let ui = ui(div().size_full().child(text("a\u{1F600}b")));
    let kinds: Vec<u32> = text_glyphs(&ui).iter().map(|g| g.kind).collect();
    assert_eq!(kinds, vec![KIND_GLYPH, KIND_COLOR_GLYPH, KIND_GLYPH]);
}

#[test]
fn a_colour_glyph_ignores_the_text_colour_and_takes_its_alpha() {
    let ui = ui(div().size_full().child(text("\u{1F600}").text_color(rgb(0xff0000).opacity(0.5)).opacity(0.5)));
    let glyphs = text_glyphs(&ui);
    assert_eq!(glyphs.len(), 1);
    assert_eq!(glyphs[0].color, Color::WHITE.opacity(0.25).pack_premul());
}

#[test]
fn a_colour_glyph_keeps_its_atlas_rectangle_and_kind_under_a_transform() {
    let plain = ui(div().size_full().child(text("\u{1F600}")));
    let scaled = ui(div().size_full().child(text("\u{1F600}").scale(2.)));
    let (g, s) = (text_glyphs(&plain), text_glyphs(&scaled));
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].kind, KIND_COLOR_GLYPH);
    assert_eq!(s[0].data, g[0].data);
    assert_eq!(s[0].rect[2], g[0].rect[2] * 2.);
}

/// A fake backend that records every glyph key it is asked for.
struct Recording {
    inner: FakeText,
    keys: Rc<std::cell::RefCell<Vec<GlyphKey>>>,
}

impl crate::text::TextBackend for Recording {
    fn font(&mut self, spec: &crate::text::FontSpec) -> crate::text::FontId {
        self.inner.font(spec)
    }
    fn shape(&mut self, font: crate::text::FontId, size: f32, text: &str) -> crate::text::ShapedRun {
        self.inner.shape(font, size, text)
    }
    fn shape_into(&mut self, font: crate::text::FontId, size: f32, text: &str, out: &mut crate::text::ShapedRun) {
        self.inner.shape_into(font, size, text, out)
    }
    fn glyph(&mut self, key: GlyphKey) -> Option<crate::text::AtlasGlyph> {
        self.keys.borrow_mut().push(key);
        self.inner.glyph(key)
    }
    fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]> {
        self.inner.mask(width, height, coverage)
    }
}

#[test]
fn a_glyph_key_holds_the_logical_size_and_the_scale() {
    let keys = Rc::new(std::cell::RefCell::new(Vec::new()));
    let backend = Recording { inner: FakeText::default(), keys: keys.clone() };
    let mut ui = Ui::new(Box::new(backend), size(800., 600.), 2., div().size_full().child(text("a").text_size(16.)));
    ui.prepare();
    let keys = keys.borrow();
    let key = keys.first().expect("one glyph");
    assert_eq!(f32::from_bits(key.size_bits), 16.);
    assert_eq!(f32::from_bits(key.scale_bits), 2.);
}

#[test]
fn a_coloured_glyph_sits_on_the_device_pixel_nearest_its_origin() {
    // FakeText advances by half the size: the emoji starts at 7.7, which
    // rounds to 8, where a plain glyph would floor to 7.
    let ui = ui(div().size_full().child(text("a\u{1F600}").text_size(15.4)));
    let glyphs = text_glyphs(&ui);
    assert_eq!(glyphs[1].kind, KIND_COLOR_GLYPH);
    assert_eq!(glyphs[1].rect[0], 8.);
}

#[test]
fn a_glyph_moved_by_a_fractional_translate_lands_on_a_device_pixel() {
    let root = div().size_full().child(text("a").translate(0.25, 0.));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 2., root);
    ui.prepare();
    let glyphs: Vec<Instance> =
        instances(&ui).into_iter().flat_map(|(_, v)| v).filter(|i| i.kind == KIND_GLYPH).collect();
    assert_eq!(glyphs.len(), 1);
    let device_x = glyphs[0].rect[0] * 2.;
    assert!((device_x - device_x.round()).abs() < 1e-4, "x is {device_x} device pixels");
}

#[test]
fn a_scaled_node_moves_its_subtree_in_its_own_layer_and_the_plan_places_it() {
    let a = Slot::default();
    let ui = ui(div().size_full().child(
        div()
            .absolute()
            .left(100.)
            .top(100.)
            .w(100.)
            .h(100.)
            .scale(2.)
            .slot(&a)
            .child(div().size(10.).bg(rgb(0x00ff00))),
    ));
    let root_layer = ui.nodes[ui.root as usize].own_layer;
    let item = ui.plan().iter().find(|d| d.layer != root_layer).expect("the subtree has a layer");
    assert_eq!((item.offset, item.zoom), (point(50., 50.), 2.));
    assert_eq!(ui.layer_instances(item.layer).0[0].rect, [0., 0., 10., 10.]);
    assert!(a.get().is_some());
}

#[test]
fn a_transform_set_after_mount_moves_the_children_too() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div().absolute().left(100.).top(100.).w(100.).h(100.).slot(&a).child(div().size(10.).bg(rgb(0x00ff00))),
    ));
    let id = a.get().unwrap();
    ui.set_paint(id, |p| p.transform = Transform { scale: 2., translate: point(30., 0.), rotate: 0. });
    ui.prepare();
    let root_layer = ui.nodes[ui.root as usize].own_layer;
    let item = ui.plan().iter().find(|d| d.layer != root_layer).expect("the subtree has a layer");
    assert_eq!((item.offset, item.zoom), (point(80., 50.), 2.));
}

/// The window areas of the drawn instances, each cut to the clip of its draw call. Empty areas are left out.
fn visible_windows(ui: &Ui) -> Vec<Rect> {
    let mut out = Vec::new();
    for d in ui.plan() {
        let (instances, _) = ui.layer_instances(d.layer);
        for i in &instances[d.start as usize..(d.start + d.len) as usize] {
            let [x, y, w, h] = i.rect;
            let r = Rect::new(d.offset.x + d.zoom * x, d.offset.y + d.zoom * y, d.zoom * w, d.zoom * h);
            let visible = r.intersect(&d.clip);
            if !visible.is_empty() {
                out.push(visible);
            }
        }
    }
    out
}

/// A 60 by 60 clipping parent at (60, 60) holding `child`, which holds a filled 60 by 60 box.
fn clipping_parent_of(child: El) -> Ui {
    ui(div().size_full().child(
        div()
            .absolute()
            .left(60.)
            .top(60.)
            .w(60.)
            .h(60.)
            .overflow_hidden()
            .child(child.w(60.).h(60.).child(div().size(60.).bg(rgb(0x00ff00)))),
    ))
}

#[test]
fn a_scaled_child_of_a_clipping_parent_draws_only_inside_the_parent() {
    let ui = clipping_parent_of(div().scale(2.));
    assert_eq!(visible_windows(&ui), vec![Rect::new(60., 60., 60., 60.)]);
}

#[test]
fn a_moved_child_of_a_clipping_parent_draws_nothing_outside_the_parent() {
    let ui = clipping_parent_of(div().translate(60., 0.));
    assert!(visible_windows(&ui).is_empty());
}

#[test]
fn a_node_with_a_zero_negative_or_infinite_scale_is_never_hit_nor_is_anything_under_it() {
    for scale in [0., -1., f32::NAN, f32::INFINITY] {
        let (node, child) = (Slot::default(), Slot::default());
        let ui = ui(div().size_full().child(
            div()
                .absolute()
                .left(100.)
                .top(100.)
                .w(100.)
                .h(100.)
                .scale(scale)
                .slot(&node)
                .child(div().size(50.).slot(&child)),
        ));
        assert_ne!(ui.hit_test(point(120., 120.)), node.get(), "scale {scale}");
        assert_ne!(ui.hit_test(point(150., 150.)), child.get(), "scale {scale}");
    }
}

#[test]
fn drawn_bounds_is_the_layout_box_with_the_base_transforms_of_the_node_and_its_ancestors() {
    let (outer, inner) = (Slot::default(), Slot::default());
    let ui = ui(div().size_full().child(
        div()
            .absolute()
            .left(0.)
            .top(0.)
            .w(200.)
            .h(200.)
            .scale(0.5)
            .slot(&outer)
            .child(div().w(100.).h(100.).scale(2.).slot(&inner)),
    ));
    assert_eq!(ui.drawn_bounds(inner.get().unwrap()), Some(Rect::new(25., 25., 100., 100.)));
    assert_eq!(ui.drawn_bounds(outer.get().unwrap()), Some(Rect::new(50., 50., 100., 100.)));
}

#[test]
fn drawn_bounds_equals_bounds_without_a_base_transform_and_ignores_hover() {
    let a = Slot::default();
    let ui = ui(div().size_full().child(div().absolute().left(30.).top(40.).w(50.).h(20.).hover_scale(0.5).slot(&a)));
    let id = a.get().unwrap();
    assert_eq!(ui.drawn_bounds(id), ui.bounds(id));
}

#[test]
fn drawn_bounds_of_a_node_scaled_to_zero_is_a_box_of_no_size_where_it_shrinks_to() {
    let a = Slot::default();
    let ui = ui(div().size_full().child(div().absolute().left(100.).top(100.).w(100.).h(100.).scale(0.).slot(&a)));
    assert_eq!(ui.drawn_bounds(a.get().unwrap()), Some(Rect::new(150., 150., 0., 0.)));
}

#[test]
fn a_focused_node_that_is_hidden_loses_the_focus_and_does_not_get_it_back() {
    let (parent, child) = (Slot::default(), Slot::default());
    let mut ui = ui(div().size_full().child(div().focusable().slot(&parent).child(div().focusable().slot(&child))));
    let (parent, child) = (parent.get().unwrap(), child.get().unwrap());
    ui.focus(child);
    ui.set_style(parent, |s| s.display = style::Display::None);
    assert_eq!(ui.focused(), None, "the focused node is hidden with its ancestor");
    ui.set_style(parent, |s| s.display = style::Display::Flex);
    assert_eq!(ui.focused(), None, "showing it again does not focus it");
    ui.focus(parent);
    ui.set_style(parent, |s| s.display = style::Display::None);
    assert_eq!(ui.focused(), None, "a hidden node is focused by no one");
}

/// The instances a node draws itself, in order. Call after `prepare`.
fn own_instances(ui: &Ui, id: NodeId) -> Vec<Instance> {
    let node = &ui.nodes[id.idx as usize];
    let (all, _) = ui.layer_instances(node.layer);
    all[node.inst_start as usize..(node.inst_start + node.inst_len) as usize].to_vec()
}

/// The focus ring of a node: the last instance it draws.
fn ring_of(ui: &Ui, id: NodeId) -> Instance {
    *own_instances(ui, id).last().expect("a ring instance")
}

/// A focusable 40 by 30 box at (10, 20), with a focus ring of `width` and `gap`, focused from the keyboard.
fn ringed(gap: f32, width: f32, radius: f32) -> (Ui, NodeId) {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div()
            .absolute()
            .left(10.)
            .top(20.)
            .w(40.)
            .h(30.)
            .rounded(radius)
            .focusable()
            .focus_ring(rgb(0x2563eb), width, gap)
            .slot(&a),
    ));
    let id = a.get().unwrap();
    ui.focus_visible(id);
    ui.prepare();
    (ui, id)
}

#[test]
fn a_focus_ring_sits_gap_px_outside_the_box_and_is_as_wide_as_it_is_set() {
    for gap in [0., 2.] {
        let (ui, id) = ringed(gap, 1., 0.);
        let b = ui.bounds(id).unwrap();
        let ring = ring_of(&ui, id);
        let d = gap + 1.;
        assert_eq!(ring.rect, [b.x - d, b.y - d, b.w + 2. * d, b.h + 2. * d], "gap {gap}");
        assert_eq!(ring.border, 1.);
        assert_eq!(ring.border_color, rgb(0x2563eb).pack_premul());
        assert_eq!(ring.color, Color::TRANSPARENT.pack_premul(), "the fill is clear, so nothing inside is covered");
        assert_eq!(ring.data, [0.; 4], "a corner of radius 0 stays square");
    }
}

#[test]
fn a_focus_ring_has_the_box_radius_plus_gap_and_width_at_its_outer_edge() {
    let (ui, id) = ringed(2., 1., 8.);
    assert_eq!(ring_of(&ui, id).data, [11.; 4], "the inner edge is 8 + 2, the outer 8 + 2 + 1");
}

#[test]
fn a_focus_ring_changes_no_layout_and_is_not_hit() {
    let (mut ui, id) = ringed(2., 1., 0.);
    let size = ui.layout_size(id);
    ui.prepare();
    assert_eq!(ui.stats().layout_runs, 0);
    assert_eq!(ui.layout_size(id), size);
    assert_ne!(ui.hit_test(point(8.5, 25.)), Some(id), "the ring is outside the box, and nothing is hit there");
}

#[test]
fn moving_focus_with_tab_patches_the_rings_and_encodes_no_layer() {
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = ui(div()
        .size_full()
        .child(div().absolute().left(10.).top(20.).w(40.).h(30.).focusable().focus_ring(rgb(0x2563eb), 1., 2.).slot(&a))
        .child(
            div().absolute().left(100.).top(20.).w(40.).h(30.).focusable().focus_ring(rgb(0x2563eb), 1., 2.).slot(&b),
        ));
    ui.focus_next();
    ui.prepare();
    ui.focus_next();
    ui.prepare();
    assert_eq!(ui.focused(), b.get());
    assert_eq!(ui.stats().layers_encoded, 0);
    assert!(ui.stats().patches >= 2, "{:?}", ui.stats());
}

#[test]
fn a_focus_ring_eases_in_with_the_transition() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div()
            .absolute()
            .left(10.)
            .top(20.)
            .w(40.)
            .h(30.)
            .focusable()
            .focus_ring(rgb(0x2563eb), 1., 2.)
            .transition(Duration::from_millis(100))
            .slot(&a),
    ));
    let id = a.get().unwrap();
    let full = rgb(0x2563eb).pack_premul();
    let mut now = ui.now;
    ui.focus_visible(id);
    ui.prepare();
    now += Duration::from_millis(50);
    ui.advance_to(now);
    ui.prepare();
    let halfway = ring_of(&ui, id).border_color;
    assert!(halfway != 0 && halfway != full, "halfway the ring is partly shown: {halfway:#x}");
    now += Duration::from_millis(100);
    ui.advance_to(now);
    ui.prepare();
    assert_eq!(ring_of(&ui, id).border_color, full);
}

#[test]
fn a_focus_ring_moves_and_scales_with_the_node() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div()
            .absolute()
            .left(10.)
            .top(20.)
            .w(40.)
            .h(30.)
            .scale(2.)
            .focusable()
            .focus_ring(rgb(0x2563eb), 1., 2.)
            .slot(&a),
    ));
    let id = a.get().unwrap();
    ui.focus_visible(id);
    ui.prepare();
    // The ring is (7, 17) 46 by 36 unscaled, and scales 2 about the box centre (30, 35).
    assert_eq!(ring_of(&ui, id).rect, [-16., -1., 92., 72.]);
    assert_eq!(ring_of(&ui, id).border, 2.);
}

#[test]
fn a_focus_ring_is_cut_by_a_scrolling_ancestor_but_not_by_its_own_overflow() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div().absolute().left(0.).top(100.).w(100.).h(50.).overflow_y_scroll().child(
            div()
                .absolute()
                .left(10.)
                .top(0.)
                .w(40.)
                .h(30.)
                .overflow_hidden()
                .focusable()
                .focus_ring(rgb(0x2563eb), 2., 2.)
                .slot(&a),
        ),
    ));
    ui.focus_visible(a.get().unwrap());
    ui.prepare();
    let visible = visible_windows(&ui);
    assert!(!visible.is_empty());
    assert!(visible.iter().all(|r| r.y >= 100. - 1e-3), "the ring above the scroll view is cut: {visible:?}");
}

#[test]
fn a_focus_ring_is_not_cut_by_its_own_overflow_hidden() {
    let (ui, id) = ringed(2., 1., 0.);
    assert_eq!(ring_of(&ui, id).clip, NO_CLIP);
}

#[test]
fn a_node_given_two_slots_gives_its_id_to_both() {
    let (a, b) = (Slot::default(), Slot::default());
    let ui = ui(div().size_full().child(div().w(10.).h(10.).slot(&a).slot(&b)));
    assert!(a.get().is_some());
    assert_eq!(a.get(), b.get());
    assert_eq!(a.get(), Some(ui.id(ui.nodes[ui.root as usize].children[0])));
}

#[test]
fn hit_testing_follows_a_scale_to_where_the_node_is_drawn() {
    let a = Slot::default();
    let ui = ui(div().size_full().child(div().w(100.).h(20.).scale(2.).slot(&a)));
    assert_eq!(ui.hit_test(point(120., 10.)), a.get(), "outside the layout box, inside the drawing");
    assert_eq!(ui.hit_test(point(5., 5.)), a.get());
    assert_ne!(ui.hit_test(point(160., 10.)), a.get(), "past the drawn right edge at 150");
    assert_eq!(ui.bounds(a.get().unwrap()), Some(Rect::new(0., 0., 100., 20.)), "bounds still give the layout box");
}

#[test]
fn hit_testing_follows_a_translate() {
    let a = Slot::default();
    let ui = ui(div().size_full().child(div().w(100.).h(20.).translate(50., 0.).slot(&a)));
    assert_eq!(ui.hit_test(point(120., 10.)), a.get());
    assert_ne!(ui.hit_test(point(20., 10.)), a.get(), "where the layout box was");
}

#[test]
fn a_node_scaled_to_zero_is_never_hit() {
    let a = Slot::default();
    let ui = ui(div().size_full().child(div().w(100.).h(20.).scale(0.).slot(&a)));
    assert_ne!(ui.hit_test(point(50., 10.)), a.get());
}

#[test]
fn a_subtree_moves_with_its_scaled_or_translated_parent() {
    let (a, b) = (Slot::default(), Slot::default());
    let ui = ui(div()
        .size_full()
        .child(div().w(100.).h(100.).translate(30., 0.).slot(&a).child(div().w(20.).h(20.).slot(&b))));
    assert_eq!(ui.hit_test(point(40., 5.)), b.get(), "the child moved with its parent");
    assert_ne!(ui.hit_test(point(10., 5.)), b.get());
}

#[test]
fn hover_and_pressed_transforms_do_not_move_the_hit_area() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(div().w(100.).h(20.).hover_scale(3.).active_translate(200., 0.).slot(&a)));
    assert_ne!(ui.hit_test(point(160., 10.)), a.get(), "the hover scale is not the base transform");
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    ui.prepare();
    assert_ne!(ui.hit_test(point(160., 10.)), a.get(), "a hovered node is hit where its base paint is");
    assert_eq!(ui.hit_test(point(5., 5.)), a.get());
}

#[test]
fn a_part_drawn_outside_a_clipping_ancestor_is_not_hit() {
    let (outer, inner) = (Slot::default(), Slot::default());
    let ui = ui(div().size_full().child(
        div()
            .absolute()
            .left(0.)
            .top(0.)
            .w(100.)
            .h(100.)
            .overflow_hidden()
            .slot(&outer)
            .child(div().absolute().left(60.).top(60.).w(50.).h(50.).scale(2.).slot(&inner)),
    ));
    assert_eq!(ui.hit_test(point(40., 40.)), inner.get(), "drawn inside the clip");
    assert_eq!(ui.hit_test(point(120., 120.)), Some(ui.root()), "drawn past the clip, so the page under it is hit");
}

#[test]
fn a_drag_reports_its_local_point_in_the_scaled_node() {
    let a = Slot::default();
    let seen = Rc::new(std::cell::Cell::new(None));
    let s = seen.clone();
    let mut ui = ui(div().size_full().child(div().w(100.).h(20.).scale(2.).slot(&a).on_drag(move |_, _, e| {
        if e.phase == DragPhase::Start {
            s.set(Some(e.local));
        }
    })));
    ui.dispatch(Event::MouseDown { pos: point(120., 10.) });
    assert_eq!(seen.get(), Some(point(85., 10.)));
}

#[test]
fn moving_a_subtree_patches_its_root_and_encodes_nothing() {
    let a = Slot::default();
    let kids = (0..100).map(|i| div().h(10.).bg(rgb(0x123456)).child(text(format!("n{i}"))));
    let mut ui = ui(div().size_full().child(div().bg(rgb(0xff0000)).scale(1.2).slot(&a).children(kids)));
    let id = a.get().unwrap();
    ui.set_paint(id, |p| p.transform.scale = 1.5);
    ui.prepare();
    let s = ui.stats();
    assert_eq!((s.layout_runs, s.layers_encoded, s.patches), (0, 0, 1));
    assert_eq!(shown_transform(&ui, id).scale, 1.5);
}

#[test]
fn a_transform_builder_gives_a_layer_even_at_identity() {
    let a = Slot::default();
    let kids = (0..300).map(|i| div().h(10.).bg(rgb(0x123456)).child(text(format!("n{i}"))));
    let mut ui = ui(div().size_full().child(div().bg(rgb(0xff0000)).scale(1.).slot(&a).children(kids)));
    let id = a.get().unwrap();
    ui.set_paint(id, |p| p.transform = Transform { scale: 1.5, translate: point(10., 10.), rotate: 0. });
    ui.prepare();
    let s = ui.stats();
    assert_eq!(s.layers_encoded, 0);
    assert_eq!(s.instances_encoded, 0);
    assert!(s.patches <= 1);
    assert_eq!(shown_transform(&ui, id), Transform { scale: 1.5, translate: point(10., 10.), rotate: 0. });
}

#[test]
fn a_hover_transform_eases_and_only_patches() {
    let a = Slot::default();
    let mut ui = ui(div()
        .size_full()
        .child(div().w(100.).h(20.).bg(rgb(0xff0000)).hover_scale(3.).transition(Duration::from_millis(200)).slot(&a)));
    let id = a.get().unwrap();
    let t0 = ui.now;
    ui.advance_to(t0);
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    ui.prepare();
    assert_eq!(shown_transform(&ui, id).scale, 1.);
    ui.advance_to(t0 + Duration::from_millis(100));
    ui.prepare();
    assert!((shown_transform(&ui, id).scale - (1. + 2. * HALF_EASED)).abs() < 1e-5);
    assert_eq!((ui.stats().layers_encoded, ui.stats().patches), (0, 1));
    ui.advance_to(t0 + Duration::from_millis(200));
    ui.prepare();
    assert_eq!(shown_transform(&ui, id).scale, 3.);
    assert!(!ui.wants_frame());
}

#[test]
fn a_press_shows_the_active_paint_until_the_mouse_goes_up_or_leaves() {
    let a = Slot::default();
    let mut ui =
        ui(div().size_full().child(div().w(100.).h(20.).bg(rgb(0xff0000)).hover_scale(2.).active_scale(0.5).slot(&a)));
    let id = a.get().unwrap();
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    ui.prepare();
    assert_eq!(shown_transform(&ui, id).scale, 2., "hovered");
    press_at(&mut ui, point(5., 5.));
    assert_eq!(shown_transform(&ui, id).scale, 0.5, "pressed beats hover");
    ui.dispatch(Event::MouseUp { pos: point(5., 5.) });
    ui.prepare();
    assert_eq!(shown_transform(&ui, id).scale, 2., "back to hover after the release");
    press_at(&mut ui, point(5., 5.));
    ui.dispatch(Event::MouseExit);
    ui.prepare();
    assert_eq!(shown_transform(&ui, id).scale, 1., "leaving the window releases and drops the hover");
}

#[test]
fn a_press_on_a_child_presses_its_nearest_ancestor_with_an_active_paint() {
    let (outer, inner) = (Slot::default(), Slot::default());
    let mut ui = ui(div()
        .size_full()
        .child(div().w(100.).h(100.).active_scale(0.5).slot(&outer).child(div().w(50.).h(50.).slot(&inner))));
    press_at(&mut ui, point(10., 10.));
    assert_eq!(shown_transform(&ui, outer.get().unwrap()).scale, 0.5);
    ui.dispatch(Event::MouseUp { pos: point(10., 10.) });
    ui.prepare();
    assert_eq!(shown_transform(&ui, outer.get().unwrap()).scale, 1.);
}

#[test]
fn only_the_nearest_node_with_an_active_paint_is_pressed() {
    let (outer, inner) = (Slot::default(), Slot::default());
    let mut ui = ui(div().size_full().child(
        div().w(100.).h(100.).active_scale(0.5).slot(&outer).child(div().w(50.).h(50.).active_scale(0.8).slot(&inner)),
    ));
    press_at(&mut ui, point(10., 10.));
    assert_eq!(shown_transform(&ui, inner.get().unwrap()).scale, 0.8);
    assert_eq!(shown_transform(&ui, outer.get().unwrap()).scale, 1.);
}

#[test]
fn the_cursor_is_the_nearest_one_set_above_the_pointer() {
    let card = Slot::default();
    let mut ui = ui(div().size_full().child(
        div()
            .w(100.)
            .h(100.)
            .cursor(Cursor::Pointer)
            .slot(&card)
            .child(div().w(50.).h(20.).cursor(Cursor::Text))
            .child(div().w(50.).h(20.)),
    ));
    assert_eq!(ui.cursor(), Cursor::Default, "no pointer yet");
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    assert_eq!(ui.cursor(), Cursor::Text);
    ui.dispatch(Event::MouseMove { pos: point(5., 25.) });
    assert_eq!(ui.cursor(), Cursor::Pointer);
    ui.dispatch(Event::MouseMove { pos: point(500., 500.) });
    assert_eq!(ui.cursor(), Cursor::Default);
}

#[test]
fn handlers_set_in_any_order_share_one_node_and_a_later_cursor_wins() {
    let clicks = Rc::new(std::cell::Cell::new(0));
    let c = clicks.clone();
    let mut ui = ui(div().size_full().child(
        div().w(100.).h(100.).cursor(Cursor::Text).on_click(move |_, _| c.set(c.get() + 1)).cursor(Cursor::Pointer),
    ));
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    assert_eq!(ui.cursor(), Cursor::Pointer);
    ui.dispatch(Event::MouseDown { pos: point(5., 5.) });
    ui.dispatch(Event::MouseUp { pos: point(5., 5.) });
    assert_eq!(clicks.get(), 1);
}

fn tree_of(depth: usize) -> El {
    (0..depth).fold(text("leaf"), |inner, _| div().child(inner).child(div()).child(text_input("x").child(div())))
}

#[test]
fn an_el_counts_the_nodes_mounting_it_makes() {
    for el in [div(), text("a"), text_input("a"), text_input("a").child(div()), tree_of(3)] {
        let mut ui = ui(div());
        let (before, count) = (ui.node_count(), el.count());
        let root = ui.root();
        ui.append(root, el);
        assert_eq!(ui.node_count() - before, count);
    }
}

#[test]
fn mounting_a_tree_takes_freed_slots_first() {
    let mut ui = ui(div());
    let root = ui.root();
    let old: Vec<NodeId> = (0..100).map(|_| ui.append(root, div()).unwrap()).collect();
    for id in old {
        ui.remove(id);
    }
    let capacity = ui.nodes.capacity();
    let page = (0..100).fold(div(), |page, _| page.child(div()));
    ui.append(root, page);
    assert_eq!(ui.nodes.capacity(), capacity, "freed slots take the new nodes");
}

#[test]
fn inserting_one_small_child_many_times_copies_the_arena_a_few_times_in_all() {
    let mut ui = ui(div());
    let root = ui.root();
    let (mut copied, mut room) = (0, ui.nodes.capacity());
    for _ in 0..4000 {
        ui.append(root, div());
        if ui.nodes.capacity() != room {
            copied += room;
            room = ui.nodes.capacity();
        }
    }
    assert!(copied <= 6 * ui.nodes.len(), "{copied} nodes copied for {}", ui.nodes.len());
}

/// The room a vector has after `len` pushes: it doubles from 4.
fn doubled(len: usize) -> usize {
    len.next_power_of_two().max(4)
}

#[test]
fn a_big_tree_gets_exactly_the_room_it_needs_in_a_fresh_arena() {
    let mut ui = ui(div());
    let root = ui.root();
    ui.append(root, (0..1000).fold(div(), |page, _| page.child(div())));
    assert_eq!(ui.nodes.capacity(), ui.nodes.len());
}

#[test]
fn the_arena_never_holds_more_room_than_doubling_gives() {
    for n in (0..=70).chain([100, 255, 256, 257, 1000, 4096, 4097, 5000]) {
        let mut ui = ui(div());
        let root = ui.root();
        ui.append(root, (0..n).fold(div(), |page, _| page.child(div())));
        assert!(
            ui.nodes.capacity() <= doubled(ui.nodes.len()),
            "{n} nodes: room for {} of {}",
            ui.nodes.capacity(),
            ui.nodes.len()
        );
        for _ in 0..70 {
            ui.append(root, div());
            assert!(
                ui.nodes.capacity() <= doubled(ui.nodes.len()),
                "{n} nodes, then small ones: room for {} of {}",
                ui.nodes.capacity(),
                ui.nodes.len()
            );
        }
    }
}

fn picture(width: u32, height: u32) -> Image {
    Image { width, height, pixels: vec![255; (width * height * 4) as usize].into() }
}

fn images_drawn(ui: &Ui) -> Vec<Instance> {
    instances(ui).into_iter().flat_map(|(_, v)| v).filter(|i| i.kind == KIND_IMAGE).collect()
}

fn the_image(ui: &Ui) -> Instance {
    let drawn = images_drawn(ui);
    assert_eq!(drawn.len(), 1, "one image instance");
    drawn[0]
}

#[test]
fn an_image_fills_its_box_by_default_and_keeps_its_colour_at_full_opacity() {
    let mut ui = ui(div().size_full());
    let id = ui.add_image(picture(40, 20));
    ui.append(ui.root(), img(id).w(100.).h(50.));
    ui.prepare();
    let image = the_image(&ui);
    assert_eq!(image.rect, [0., 0., 100., 50.]);
    assert_eq!(image.data, [0., 0., 1., 1.]);
    assert_eq!(image.color, Color::WHITE.pack_premul());
}

#[test]
fn an_unsized_image_takes_the_image_size_in_logical_pixels() {
    let mut ui = ui(div().size_full());
    let id = ui.add_image(picture(40, 20));
    let node = ui.append(ui.root(), img(id)).unwrap();
    ui.prepare();
    assert_eq!(ui.layout_size(node), Some(size(40., 20.)));
    assert_eq!(the_image(&ui).rect, [0., 0., 40., 20.]);
}

#[test]
fn contain_draws_the_whole_image_centred_with_the_radius_clamped_to_it() {
    let mut ui = ui(div().size_full());
    let id = ui.add_image(picture(200, 100));
    ui.append(ui.root(), img(id).w(100.).h(100.).rounded(60.).object_fit(Fit::Contain));
    ui.prepare();
    let image = the_image(&ui);
    assert_eq!(image.rect, [0., 25., 100., 50.]);
    assert_eq!(image.data, [0., 0., 1., 1.]);
    assert_eq!(image.border, 25.);
}

#[test]
fn cover_fills_the_box_and_shows_the_centre_of_the_image() {
    let mut ui = ui(div().size_full());
    let id = ui.add_image(picture(200, 100));
    ui.append(ui.root(), img(id).w(100.).h(100.).object_fit(Fit::Cover));
    ui.prepare();
    let image = the_image(&ui);
    assert_eq!(image.rect, [0., 0., 100., 100.]);
    assert_eq!(image.data, [0.25, 0., 0.75, 1.]);
}

#[test]
fn the_radius_is_the_largest_corner_and_the_opacity_fades_the_colour() {
    let mut ui = ui(div().size_full());
    let id = ui.add_image(picture(4, 4));
    ui.append(ui.root(), img(id).w(40.).h(40.).rounded(12.).opacity(0.5));
    ui.prepare();
    let image = the_image(&ui);
    assert_eq!(image.border, 12.);
    assert_eq!(image.color, Color::WHITE.opacity(0.5).pack_premul());
}

#[test]
fn an_image_is_drawn_over_the_background_and_under_the_border() {
    let mut ui = ui(div().size_full());
    let id = ui.add_image(picture(4, 4));
    ui.append(ui.root(), img(id).w(40.).h(40.).bg(Color::BLACK).border(2.).border_color(Color::WHITE));
    ui.prepare();
    let kinds: Vec<u32> = instances(&ui).into_iter().flat_map(|(_, v)| v).map(|i| i.kind).collect();
    assert_eq!(kinds, [KIND_QUAD, KIND_IMAGE, KIND_QUAD]);
}

#[test]
fn an_image_with_a_hole_is_cut_to_its_edge_wherever_a_transform_draws_it() {
    let mut ui = ui(div().size_full());
    let id = ui.add_image(picture(4, 4));
    let slot = Slot::default();
    // The box around it cuts it at 200.
    let around = div().w(200.).h(200.).overflow_hidden();
    ui.append(ui.root(), around.child(img(id).slot(&slot).absolute().left(50.).top(50.).size(80.)));
    let node = slot.get().unwrap();
    let hole = Hole { centre: point(20., 40.), radius: 10. };
    ui.set_paint(node, |p| p.image.as_mut().unwrap().hole = Some(hole));
    ui.prepare();
    let still = the_image(&ui);
    assert_eq!((still.rect, still.clip), ([10., 50., 120., 80.], [50., 50., 130., 130.]));
    for (scale, x, clip) in [
        (1., 40., [90., 50., 170., 130.]),
        (1., 100., [150., 50., 200., 130.]),
        (1.5, 0., [30., 30., 150., 150.]),
        (0.5, -10., [60., 70., 100., 110.]),
        (1., 0., still.clip),
    ] {
        ui.set_paint(node, |p| p.transform = Transform { scale, translate: point(x, 0.), ..Default::default() });
        ui.prepare();
        assert_eq!(the_image(&ui).clip, clip, "patched at {scale}, {x}");
        ui.set_style(node, |s| s.flex_grow = 1. - s.flex_grow);
        ui.prepare();
        assert_eq!(the_image(&ui).clip, clip, "encoded at {scale}, {x}");
    }
}

#[test]
fn an_image_gets_a_draw_call_of_its_own_with_its_id() {
    let mut ui = ui(div().size_full());
    let id = ui.add_image(picture(4, 4));
    ui.append(ui.root(), div().w(20.).h(20.).bg(Color::BLACK));
    ui.append(ui.root(), img(id).w(20.).h(20.));
    ui.append(ui.root(), div().w(20.).h(20.).bg(Color::WHITE));
    ui.prepare();
    let plan = ui.plan().to_vec();
    let bound: Vec<_> = plan.iter().filter_map(|d| d.image.map(|i| (d.start, d.len, i))).collect();
    assert_eq!(bound.len(), 1);
    assert_eq!(bound[0].1, 1);
    assert_eq!(bound[0].2, id);
    assert!(plan.iter().filter(|d| d.image.is_none()).all(|d| d.len > 0));
}

#[test]
fn a_new_image_id_encodes_and_a_new_fit_only_patches() {
    let mut ui = ui(div().size_full());
    let (a, b) = (ui.add_image(picture(8, 4)), ui.add_image(picture(8, 4)));
    let node = ui.append(ui.root(), img(a).w(10.).h(10.)).unwrap();
    ui.prepare();
    ui.set_paint(node, |p| p.image = Some(ImageFill { id: b, fit: Fit::Fill, hole: None }));
    ui.prepare();
    assert_eq!((ui.stats().layers_encoded, ui.stats().patches), (1, 0));
    assert_eq!(ui.plan().iter().find_map(|d| d.image), Some(b));

    ui.set_paint(node, |p| p.image.as_mut().unwrap().fit = Fit::Contain);
    ui.prepare();
    assert_eq!((ui.stats().layers_encoded, ui.stats().patches), (0, 1));
    assert_eq!(the_image(&ui).rect, [0., 2.5, 10., 5.]);
}

#[test]
fn a_removed_image_draws_nothing_and_its_id_stays_dead() {
    let mut ui = ui(div().size_full());
    let a = ui.add_image(picture(4, 4));
    ui.append(ui.root(), img(a).w(10.).h(10.));
    ui.prepare();
    assert_eq!(images_drawn(&ui).len(), 1);
    ui.remove_image(a);
    ui.prepare();
    assert!(images_drawn(&ui).is_empty());
    assert!(ui.plan().iter().all(|d| d.image.is_none()));
    assert!(ui.image(a).is_none());

    let b = ui.add_image(picture(2, 2));
    assert_ne!(a, b);
    ui.remove_image(a);
    assert!(ui.image(b).is_some(), "a stale id removes nothing");
}

#[test]
fn an_image_moves_and_scales_with_its_transform_and_keeps_its_uv() {
    let mut ui = ui(div().size_full());
    let id = ui.add_image(picture(8, 4));
    ui.append(ui.root(), img(id).w(10.).h(10.).rounded(2.).scale(2.).object_fit(Fit::Cover));
    ui.prepare();
    let image = the_image(&ui);
    assert_eq!(image.rect, [-5., -5., 20., 20.]);
    assert_eq!(image.border, 4.);
    assert_eq!(image.data, [0.25, 0., 0.75, 1.]);
}

#[test]
fn hover_press_and_focus_paints_follow_a_change_of_the_base_paint() {
    let mut ui = ui(div().size_full());
    let (red, green, blue, grey) = (rgb(0xff0000), rgb(0x00ff00), rgb(0x0000ff), rgb(0x888888));
    let node = ui
        .append(
            ui.root(),
            div()
                .size(20.)
                .bg(red)
                .rounded(2.)
                .focusable()
                .hover_border_color(blue)
                .active_bg(green)
                .focus_border_color(green),
        )
        .unwrap();
    ui.prepare();
    ui.set_paint(node, |p| {
        p.bg = grey;
        p.radius = Corners::all(6.);
    });
    let shown = |ui: &mut Ui, event: Event| {
        ui.dispatch(event);
        let paint = ui.nodes[node.idx as usize].paint();
        (paint.bg, paint.border_color, paint.radius)
    };
    let (pos, round) = (point(5., 5.), Corners::all(6.));
    assert_eq!(shown(&mut ui, Event::MouseMove { pos }), (grey, blue, round), "the hover keeps what it does not set");
    assert_eq!(shown(&mut ui, Event::MouseDown { pos }), (green, Color::TRANSPARENT, round));
    ui.set_bg(node, red);
    ui.set_hover(node, |h| h.bg = Some(blue));
    assert_eq!(
        shown(&mut ui, Event::MouseUp { pos }),
        (blue, blue, round),
        "a hover set from code keeps what was set before"
    );
    ui.set_active(node, |a| a.border_color = Some(red));
    assert_eq!(shown(&mut ui, Event::MouseDown { pos }), (green, red, round), "and so does a pressed look");
    ui.set_active(node, |a| a.bg = Some(grey));
    assert_eq!(ui.nodes[node.idx as usize].paint().bg, grey, "at once while the node is pressed");
    ui.dispatch(Event::MouseUp { pos });
    ui.dispatch(Event::MouseExit);
    ui.focus_next();
    assert_eq!(shown(&mut ui, Event::MouseExit), (red, green, round));
}

#[test]
fn an_image_fills_the_padding_box_inside_the_border_with_the_radius_inset() {
    let mut ui = ui(div().size_full());
    let id = ui.add_image(picture(4, 4));
    ui.append(ui.root(), img(id).w(100.).h(60.).border(4.).border_color(Color::BLACK).rounded(10.));
    ui.prepare();
    let image = the_image(&ui);
    assert_eq!(image.rect, [4., 4., 92., 52.]);
    assert_eq!(image.border, 6.);
}

#[test]
fn contain_fits_the_padding_box_and_a_radius_inside_the_border_stops_at_zero() {
    let mut ui = ui(div().size_full());
    let id = ui.add_image(picture(200, 100));
    ui.append(
        ui.root(),
        img(id).w(100.).h(60.).border(4.).border_color(Color::BLACK).rounded(2.).object_fit(Fit::Contain),
    );
    ui.prepare();
    let image = the_image(&ui);
    assert_eq!(image.rect, [4., 7., 92., 46.]);
    assert_eq!(image.border, 0.);
}

#[test]
fn an_unsized_image_with_one_side_set_keeps_its_aspect_ratio() {
    let mut ui = ui(div().size_full());
    let id = ui.add_image(picture(400, 100));
    let by_width = ui.append(ui.root(), img(id).w(200.)).unwrap();
    let by_height = ui.append(ui.root(), img(id).h(50.)).unwrap();
    let both = ui.append(ui.root(), img(id).w(100.).h(10.)).unwrap();
    ui.prepare();
    assert_eq!(ui.layout_size(by_width), Some(size(200., 50.)));
    assert_eq!(ui.layout_size(by_height), Some(size(200., 50.)));
    assert_eq!(ui.layout_size(both), Some(size(100., 10.)));
}

// Icons

fn icon_ui(root: El, scale: f32) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), scale, root);
    ui.prepare();
    ui
}

fn square_icon() -> Icon {
    Icon::from_svg(r#"<svg viewBox="0 0 24 12"><rect width="24" height="12"/></svg>"#).unwrap()
}

fn icon_drawn(ui: &Ui) -> Vec<Instance> {
    instances(ui).into_iter().flat_map(|(_, v)| v).filter(|i| i.kind == KIND_GLYPH).collect()
}

#[test]
fn an_icon_takes_its_view_box_size_unless_one_side_is_set() {
    let mut ui = icon_ui(div().size_full(), 1.);
    let id = ui.add_icon(square_icon());
    let plain = ui.append(ui.root(), icon(id)).unwrap();
    let wide = ui.append(ui.root(), icon(id).w(48.)).unwrap();
    let tall = ui.append(ui.root(), icon(id).h(6.)).unwrap();
    ui.prepare();
    assert_eq!(ui.layout_size(plain), Some(size(24., 12.)));
    assert_eq!(ui.layout_size(wide), Some(size(48., 24.)));
    assert_eq!(ui.layout_size(tall), Some(size(12., 6.)));
}

#[test]
fn an_icon_is_fitted_and_centred_in_its_content_box() {
    let mut ui = icon_ui(div().size_full(), 1.);
    let id = ui.add_icon(square_icon());
    ui.append(ui.root(), icon(id).w(40.).h(40.).p(4.));
    ui.prepare();
    let drawn = icon_drawn(&ui);
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn[0].rect, [4., 12., 32., 16.]);
}

/// ICON-1: an icon whose device side is larger than a mask atlas can hold draws nothing, and rasterizes nothing.
#[test]
fn an_icon_larger_than_a_mask_atlas_side_draws_nothing() {
    let mut ui = icon_ui(div().size_full(), 1.);
    let id = ui.add_icon(square_icon());
    ui.append(ui.root(), icon(id).w(4096.));
    ui.prepare();
    assert!(icon_drawn(&ui).is_empty());
}

#[test]
fn an_icon_is_tinted_by_its_text_colour_and_inherits_it() {
    let red = rgb(0xff0000);
    let mut ui = icon_ui(div().size_full().text_color(red), 1.);
    let id = ui.add_icon(square_icon());
    ui.append(ui.root(), icon(id));
    ui.append(ui.root(), icon(id).text_color(rgb(0x0000ff)));
    ui.prepare();
    let colours: Vec<u32> = icon_drawn(&ui).iter().map(|i| i.color).collect();
    assert_eq!(colours, vec![red.pack_premul(), rgb(0x0000ff).pack_premul()]);
}

#[test]
fn set_text_color_changes_only_its_node_and_a_second_change_copies_no_style() {
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = ui(div().size_full().text_color(rgb(0x0000ff)).child(text("a").slot(&a)).child(text("b").slot(&b)));
    let (a, b) = (a.get().unwrap(), b.get().unwrap());
    let style = |ui: &Ui, n: NodeId| ui.nodes[n.idx as usize].text.as_ref().unwrap().style.clone();
    assert!(Rc::ptr_eq(&style(&ui, a), &style(&ui, b)), "the two texts share their style");
    ui.set_text_color(a, rgb(0xff0000));
    let own = Rc::as_ptr(&style(&ui, a));
    assert_eq!(style(&ui, a).color, rgb(0xff0000));
    assert_eq!(style(&ui, b).color, rgb(0x0000ff), "the other text keeps the shared style");
    ui.set_text_color(a, rgb(0x00ff00));
    assert_eq!(Rc::as_ptr(&style(&ui, a)), own, "the node's own style is changed in place");
    assert_eq!(style(&ui, a).color, rgb(0x00ff00));
    ui.prepare();
}

#[test]
fn set_text_color_on_an_icon_patches_and_keeps_its_opacity() {
    let mut ui = icon_ui(div().size_full(), 1.);
    let id = ui.add_icon(square_icon());
    let node = ui.append(ui.root(), icon(id).opacity(0.5)).unwrap();
    ui.prepare();
    ui.set_text_color(node, rgb(0x00ff00));
    ui.prepare();
    let stats = ui.stats();
    assert_eq!(stats.layers_encoded, 0);
    assert_eq!(stats.patches, 1);
    assert_eq!(icon_drawn(&ui)[0].color, rgb(0x00ff00).opacity(0.5).pack_premul());
}

#[test]
fn an_icon_is_rasterized_once_per_size_and_shared_by_its_nodes() {
    let mut ui = icon_ui(div().size_full(), 1.);
    let id = ui.add_icon(square_icon());
    for _ in 0..3 {
        ui.append(ui.root(), icon(id));
    }
    ui.prepare();
    assert_eq!(ui.icon_masks.len(), 1);
    ui.append(ui.root(), icon(id).w(48.));
    ui.prepare();
    assert_eq!(ui.icon_masks.len(), 2);
}

#[test]
fn an_icon_sits_on_whole_device_pixels() {
    let mut ui = icon_ui(div().size_full().p(0.3), 2.);
    let id = ui.add_icon(square_icon());
    ui.append(ui.root(), icon(id));
    ui.prepare();
    assert_eq!(icon_drawn(&ui)[0].rect, [0.5, 0.5, 24., 12.]);
}

#[test]
fn an_icon_at_zero_opacity_draws_nothing() {
    let mut ui = icon_ui(div().size_full(), 1.);
    let id = ui.add_icon(square_icon());
    ui.append(ui.root(), icon(id).opacity(0.));
    ui.prepare();
    assert!(icon_drawn(&ui).is_empty());
}

/// A patch re-emits one node at its place in the layer. The place is the sum
/// of the locations down from the layer root, added in that order, so a patch
/// must match a full encode bit for bit, even with fractional locations.
#[test]
fn a_patched_node_at_a_fractional_depth_encodes_like_a_full_rebuild() {
    for k in 1..60u32 {
        let (a, b, c) = (k as f32 / 7.3, k as f32 / 3.1, k as f32 / 11.7);
        let deep = Slot::default();
        let leaf = div().w(4.).h(4.);
        let mid = div().w(10.).h(10.).bg(rgb(0x000000)).scale(1.3).slot(&deep).child(div().p(c).child(leaf));
        let inner = div().p(a + b).child(mid);
        let mut ui = ui(div().size_full().child(div().p(a).child(div().p(b).child(div().p(c).child(inner)))));
        let target = deep.get().unwrap();
        ui.set_bg(target, rgb(0x123456));
        ui.prepare();
        assert_eq!(ui.stats().patches, 1, "a recolour is a patch");
        let patched = instances(&ui);
        ui.invalidate_all_layout();
        for l in 0..ui.layers.len() {
            if ui.layers[l].live {
                ui.layers[l].mark_whole();
            }
        }
        ui.prepare();
        assert_eq!(patched, instances(&ui), "padding set {k}");
    }
}

#[test]
fn a_half_pixel_translate_keeps_the_gaps_between_glyphs_at_scale_three() {
    let line = "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefgh";
    let gaps = |el: El| {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 3., div().size_full().child(el));
        ui.prepare();
        let xs: Vec<f32> = instances(&ui)
            .into_iter()
            .flat_map(|(_, v)| v)
            .filter(|i| i.kind == KIND_GLYPH)
            .map(|i| i.rect[0] * 3.)
            .collect();
        xs.windows(2).map(|w| w[1] - w[0]).collect::<Vec<f32>>()
    };
    let (plain, moved) = (gaps(text(line).text_size(13.)), gaps(text(line).text_size(13.).translate(0.5, 0.)));
    assert_eq!(plain.len(), 59);
    for (i, (a, b)) in plain.iter().zip(&moved).enumerate() {
        assert!((a - b).abs() < 1e-3, "gap {i}: {a} against {b}");
    }
}

#[test]
fn a_glyph_above_the_baseline_is_drawn_higher_on_whole_device_pixels() {
    let mut ui = Ui::new(Box::new(FakeText::default()), Size { w: 100., h: 100. }, 2., div());
    let tops = |ui: &mut Ui, y: f32| {
        let mut run = ui.text.shape(FontId(0), 10., "ab");
        run.glyphs[1].y = y;
        let lines = [LineSpan::whole(&run)];
        let mut out = Vec::new();
        let style = TextStyle::default();
        let draw = crate::scene::TextDraw::new(
            ui.scale(),
            &style,
            &[],
            Point::default(),
            crate::scene::Placement::plain(),
            1.,
            crate::scene::NO_CLIP,
        );
        ui.push_glyphs(&run, &lines, &draw, &mut out);
        (out[0].rect[1], out[1].rect[1])
    };
    let (base, raised) = tops(&mut ui, 3.);
    assert_eq!(raised, base - 3.);
    let (base, lowered) = tops(&mut ui, -3.1);
    assert_eq!(lowered, base + 3., "rounded to the device pixel");
}

#[test]
fn flex_setters_make_the_node_a_flex_container() {
    let each = [
        div().flex_row(),
        div().flex_wrap(),
        div().items_center(),
        div().items_start(),
        div().items_end(),
        div().items_baseline(),
        div().justify_center(),
        div().justify_end(),
        div().justify_between(),
        div().gap(4.),
        div().gap_x(4.),
        div().gap_y(4.),
    ];
    for el in each {
        let s = Slot::default();
        let ui = ui(div().size_full().child(el.slot(&s)));
        assert_eq!(ui.style(s.get().unwrap()).unwrap().display, style::Display::Flex);
    }
}

#[test]
fn hidden_wins_over_the_flex_setters_in_any_order() {
    let each = [
        div().hidden().flex_row(),
        div().flex_row().hidden(),
        div().hidden().flex_wrap(),
        div().hidden().flex_col(),
        div().flex().hidden().items_center(),
        div().hidden().justify_between().flex(),
        div().gap(4.).hidden(),
        div().hidden().gap(4.),
    ];
    for el in each {
        let s = Slot::default();
        let ui = ui(div().size_full().child(el.slot(&s)));
        assert_eq!(ui.style(s.get().unwrap()).unwrap().display, style::Display::None);
    }
}

const RED: Color = rgb(0xff0000);
const HALF_RED: Color = rgba(0xff000080);

#[test]
fn the_colour_constructors_are_const_and_keep_their_values() {
    assert_eq!(RED, Color { r: 1., g: 0., b: 0., a: 1. });
    assert_eq!(rgb(0x112233), Color { r: 0x11 as f32 / 255., g: 0x22 as f32 / 255., b: 0x33 as f32 / 255., a: 1. });
    assert_eq!(HALF_RED, Color { r: 1., g: 0., b: 0., a: 0x80 as f32 / 255. });
}

#[test]
fn a_scroll_past_shorter_content_moves_to_its_new_end_and_calls_on_scroll_once() {
    let (c, child) = (Slot::default(), Slot::default());
    let calls = Rc::new(std::cell::Cell::new(0));
    let k = calls.clone();
    let mut ui = ui(div().size_full().child(
        div()
            .h(100.)
            .overflow_y_scroll()
            .slot(&c)
            .on_scroll(move |_, _| k.set(k.get() + 1))
            .child(div().h(500.).slot(&child)),
    ));
    let (c, child) = (c.get().unwrap(), child.get().unwrap());
    ui.scroll_to(c, 400.);
    assert_eq!(calls.get(), 1);
    ui.set_style(child, |s| s.size.height = style::Dimension::Length(150.));
    ui.prepare();
    assert_eq!(ui.scroll_y(c), Some(50.));
    assert_eq!(calls.get(), 2);
    ui.prepare();
    assert_eq!(calls.get(), 2, "a frame with no change calls nothing");
}

#[test]
fn what_on_scroll_changes_is_laid_out_in_the_same_frame() {
    let (c, child, marker) = (Slot::default(), Slot::default(), Slot::default());
    let (m, armed) = (marker.clone(), Rc::new(std::cell::Cell::new(false)));
    let a = armed.clone();
    let mut ui = ui(div().size_full().child(
        div()
            .h(100.)
            .overflow_y_scroll()
            .slot(&c)
            .on_scroll(move |ui, _| {
                if let (true, Some(n)) = (a.get(), m.get()) {
                    ui.set_style(n, |s| s.size.height = style::Dimension::Length(77.));
                }
            })
            .child(div().h(500.).slot(&child))
            .child(div().h(10.).slot(&marker)),
    ));
    let (c, child, marker) = (c.get().unwrap(), child.get().unwrap(), marker.get().unwrap());
    ui.scroll_to(c, 1e9);
    ui.set_style(child, |s| s.size.height = style::Dimension::Length(150.));
    armed.set(true);
    ui.prepare();
    assert_eq!(ui.layout_size(marker).unwrap().h, 77.);
    assert_eq!(ui.max_scroll(c), Some(127.));
    assert_eq!(ui.scroll_y(c), Some(60.), "clamped to the end of the content the frame started with");
}

#[test]
fn a_handler_that_keeps_shrinking_the_content_runs_at_most_four_times_a_frame() {
    let (c, child) = (Slot::default(), Slot::default());
    let steps = Rc::new(std::cell::Cell::new(0));
    let (k, ch) = (steps.clone(), child.clone());
    let mut ui = ui(div().size_full().child(
        div()
            .h(100.)
            .overflow_y_scroll()
            .slot(&c)
            .on_scroll(move |ui, _| {
                k.set(k.get() + 1);
                if let Some(n) = ch.get() {
                    let h = 500. - 40. * k.get() as f32;
                    ui.set_style(n, |s| s.size.height = style::Dimension::Length(h));
                }
            })
            .child(div().h(500.).slot(&child)),
    ));
    let (c, child_id) = (c.get().unwrap(), child.get().unwrap());
    ui.scroll_to(c, 1e9);
    let before = steps.get();
    ui.prepare();
    assert_eq!(steps.get() - before, 4);
    assert!(ui.scroll_y(c).unwrap() <= ui.max_scroll(c).unwrap());
    assert!(ui.is_live(child_id));
}

#[test]
fn a_virtual_list_that_shrank_while_scrolled_down_shows_its_last_items() {
    let (c, list) = (Slot::default(), Rc::new(std::cell::RefCell::new(None::<VirtualList>)));
    let l = list.clone();
    let mut ui = ui(div().size_full().child(div().h(100.).overflow_y_scroll().slot(&c).on_scroll(move |ui, _| {
        if let Some(list) = l.borrow_mut().as_mut() {
            list.update(ui, &mut |_, _| div().h(20.));
        }
    })));
    let c = c.get().unwrap();
    *list.borrow_mut() = Some(VirtualList::new(&mut ui, c, 1000, 20.));
    list.borrow_mut().as_mut().unwrap().update(&mut ui, &mut |_, _| div().h(20.));
    ui.scroll_to(c, 1e9);
    ui.prepare();
    *list.borrow_mut() = Some(VirtualList::new(&mut ui, c, 10, 20.));
    ui.prepare();
    let shown: Vec<usize> = list.borrow().as_ref().unwrap().items().map(|(i, _)| i).collect();
    assert_eq!(shown, (5..10).collect::<Vec<_>>());
}

#[test]
fn a_node_added_over_a_still_pointer_is_hovered_in_the_same_frame() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(div().h(20.).hover_bg(rgb(0x222222)).slot(&a)));
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    assert_eq!(ui.hovered(), a.get());
    let b = ui.insert(ui.root(), 0, div().h(20.).hover_bg(rgb(0x333333))).unwrap();
    ui.prepare();
    assert_eq!(ui.hovered(), Some(b));
}

#[test]
fn a_node_that_replaces_the_hovered_one_in_its_place_is_hovered() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(div().h(20.).hover_bg(rgb(0x222222)).slot(&a)));
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    ui.remove(a.get().unwrap());
    let new = ui.append(ui.root(), div().h(20.).hover_bg(rgb(0x333333))).unwrap();
    ui.prepare();
    assert_eq!(ui.hovered(), Some(new));
}

#[test]
fn a_hidden_node_under_a_still_pointer_is_not_hovered() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(div().h(20.).hover_bg(rgb(0x222222)).slot(&a)));
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    assert_eq!(ui.hovered(), a.get());
    ui.set_style(a.get().unwrap(), |s| s.display = style::Display::None);
    ui.prepare();
    assert_eq!(ui.hovered(), None);
}

#[test]
fn scrolling_under_a_still_pointer_moves_the_hover_to_the_row_now_there() {
    let rows: Vec<Slot> = (0..10).map(|_| Slot::default()).collect();
    let c = Slot::default();
    let els: Vec<El> = rows
        .iter()
        .enumerate()
        .map(|(i, s)| div().h(20.).hover_bg(rgb(0x334455)).slot(s).child(format!("row {i}")))
        .collect();
    let mut ui = ui(div().size_full().child(div().h(100.).overflow_y_scroll().slot(&c).children(els)));
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    assert_eq!(ui.hovered(), rows[0].get());
    ui.scroll_to(c.get().unwrap(), 20.);
    ui.prepare();
    assert_eq!(ui.hovered(), rows[1].get());
}

#[test]
fn the_cursor_follows_a_still_pointer_when_the_node_under_it_is_removed() {
    let card = Slot::default();
    let mut ui = ui(div().size_full().child(div().w(100.).h(100.).cursor(Cursor::Pointer).slot(&card)));
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    assert_eq!(ui.cursor(), Cursor::Pointer);
    ui.remove(card.get().unwrap());
    ui.prepare();
    assert_eq!(ui.cursor(), Cursor::Default);
}

#[test]
fn pointer_is_where_the_pointer_is_in_the_window_and_the_click_inside_on_click() {
    let seen = Rc::new(std::cell::Cell::new(None::<Point>));
    let s = seen.clone();
    let mut ui = ui(div().size_full().child(div().w(100.).h(100.).on_click(move |ui, _| s.set(ui.pointer()))));
    assert_eq!(ui.pointer(), None);
    ui.dispatch(Event::MouseMove { pos: point(10., 12.) });
    assert_eq!(ui.pointer(), Some(point(10., 12.)));
    ui.dispatch(Event::MouseDown { pos: point(20., 30.) });
    ui.dispatch(Event::MouseUp { pos: point(20., 30.) });
    assert_eq!(seen.get(), Some(point(20., 30.)));
    ui.dispatch(Event::MouseExit);
    assert_eq!(ui.pointer(), None);
    ui.dispatch(Event::MouseMove { pos: point(900., 10.) });
    assert_eq!(ui.pointer(), None, "outside the 800 by 600 window");
}

#[test]
fn a_clamp_made_by_a_layout_outside_prepare_calls_the_handler_in_the_next_prepare() {
    let (c, child) = (Slot::default(), Slot::default());
    let calls = Rc::new(std::cell::Cell::new(0));
    let k = calls.clone();
    let mut ui = ui(div().size_full().child(
        div()
            .h(100.)
            .overflow_y_scroll()
            .slot(&c)
            .on_scroll(move |_, _| k.set(k.get() + 1))
            .child(div().h(500.).slot(&child)),
    ));
    let (c, child) = (c.get().unwrap(), child.get().unwrap());
    ui.scroll_to(c, 400.);
    ui.set_style(child, |s| s.size.height = style::Dimension::Length(150.));
    ui.layout();
    assert_eq!(ui.scroll_y(c), Some(50.), "the layout clamps");
    assert_eq!(calls.get(), 1, "the handler waits for the frame");
    ui.prepare();
    assert_eq!(calls.get(), 2);
    ui.prepare();
    assert_eq!(calls.get(), 2);
}

#[test]
fn a_virtual_list_replaced_by_a_shorter_one_while_scrolled_to_the_end_shows_its_last_items() {
    let c = Slot::default();
    let mut ui = ui(div().size_full().child(div().h(300.).overflow_y_scroll().slot(&c)));
    let c = c.get().unwrap();
    let mut list = VirtualList::new(&mut ui, c, 200, 44.);
    list.update(&mut ui, &mut |_, _| div().h(44.));
    ui.scroll_to(c, 1e9);
    ui.prepare();
    assert_eq!(ui.scroll_y(c), Some(200. * 44. - 300.));
    let mut list = VirtualList::new(&mut ui, c, 50, 44.);
    list.update(&mut ui, &mut |_, _| div().h(44.));
    ui.prepare();
    assert_eq!(ui.scroll_y(c), Some(1900.));
    let last = list.item(49).expect("item 49 is built in the frame");
    let (row, view) = (ui.bounds(last).unwrap(), ui.bounds(c).unwrap());
    assert!(row.y < view.bottom() && row.bottom() > view.y, "item 49 is in view");
}

#[test]
fn a_handler_that_removes_a_container_clamped_in_the_same_frame_never_calls_the_node_that_takes_its_slot() {
    let (a, b, root) = (Slot::default(), Slot::default(), Slot::default());
    let (a_child, b_child) = (Slot::default(), Slot::default());
    let (armed, new_calls) = (Rc::new(std::cell::Cell::new(false)), Rc::new(std::cell::Cell::new(0)));
    let (arm, bs, rs, nc) = (armed.clone(), b.clone(), root.clone(), new_calls.clone());
    let mut ui = ui(div()
        .size_full()
        .slot(&root)
        .child(
            div()
                .h(100.)
                .overflow_y_scroll()
                .slot(&a)
                .on_scroll(move |ui, _| {
                    if !arm.get() {
                        return;
                    }
                    if let Some(gone) = bs.get() {
                        ui.remove(gone);
                    }
                    let calls = nc.clone();
                    let fresh = div()
                        .h(100.)
                        .overflow_y_scroll()
                        .on_scroll(move |_, _| calls.set(calls.get() + 1))
                        .child(div().h(500.));
                    ui.append(rs.get().unwrap(), fresh);
                })
                .child(div().h(500.).slot(&a_child)),
        )
        .child(div().h(100.).overflow_y_scroll().slot(&b).child(div().h(500.).slot(&b_child))));
    let (a, b, a_child, b_child) = (a.get().unwrap(), b.get().unwrap(), a_child.get().unwrap(), b_child.get().unwrap());
    ui.scroll_to(a, 400.);
    ui.scroll_to(b, 400.);
    ui.set_style(a_child, |s| s.size.height = style::Dimension::Length(150.));
    ui.set_style(b_child, |s| s.size.height = style::Dimension::Length(150.));
    armed.set(true);
    ui.prepare();
    assert!(!ui.is_live(b), "the first handler removed the second container");
    assert_eq!(new_calls.get(), 0, "the node that took its slot was not clamped");
}

fn fixed_container() -> (Ui, NodeId) {
    let c = Slot::default();
    let ui = ui(div().size_full().child(div().h(300.).overflow_y_scroll().slot(&c)));
    (ui, c.get().unwrap())
}

fn row(_: &mut Ui, _: usize) -> El {
    div().h(44.)
}

#[test]
fn set_count_to_zero_leaves_no_items() {
    let (mut ui, c) = fixed_container();
    let mut list = VirtualList::new(&mut ui, c, 100, 44.);
    list.update(&mut ui, &mut row);
    list.set_count(&mut ui, 0);
    list.update(&mut ui, &mut row);
    assert_eq!(indices(&list), Vec::<usize>::new());
    assert_eq!(ui.scroll_y(c), Some(0.));
}

#[test]
fn growing_the_count_while_scrolled_to_the_middle_keeps_the_offset_and_the_rows() {
    let (mut ui, c) = fixed_container();
    let mut list = VirtualList::new(&mut ui, c, 100, 44.);
    list.update(&mut ui, &mut row);
    ui.scroll_to(c, 1000.);
    list.update(&mut ui, &mut row);
    let before: Vec<(usize, f32)> = list.items().map(|(i, n)| (i, ui.bounds(n).unwrap().y)).collect();
    list.set_count(&mut ui, 300);
    list.update(&mut ui, &mut row);
    assert_eq!(ui.scroll_y(c), Some(1000.));
    for (i, y) in before {
        let n = list.item(i).expect("the built rows stay");
        assert_eq!(ui.bounds(n).unwrap().y, y, "row {i} did not move");
    }
}

#[test]
fn shrinking_below_the_first_visible_item_shows_the_last_items() {
    let (mut ui, c) = fixed_container();
    let mut list = VirtualList::new(&mut ui, c, 1000, 44.);
    list.update(&mut ui, &mut row);
    ui.scroll_to(c, 5000.);
    list.update(&mut ui, &mut row);
    list.set_count(&mut ui, 100);
    list.update(&mut ui, &mut row);
    assert_eq!(ui.scroll_y(c), Some(100. * 44. - 300.));
    let shown = indices(&list);
    assert_eq!(shown.last(), Some(&99));
    assert_eq!(shown.first().copied(), Some(4100 / 44), "the first row at the offset, 4100 pixels down");
    assert!(shown.windows(2).all(|w| w[1] == w[0] + 1));
}

#[test]
fn shrinking_keeps_the_rows_that_stay_where_they_were() {
    let (mut ui, c) = fixed_container();
    let mut list = VirtualList::new(&mut ui, c, 1000, 44.);
    list.update(&mut ui, &mut row);
    ui.scroll_to(c, 2000.);
    list.update(&mut ui, &mut row);
    let n = list.item(48).unwrap();
    let y = ui.bounds(n).unwrap().y;
    list.set_count(&mut ui, 900);
    list.update(&mut ui, &mut row);
    assert_eq!(ui.bounds(list.item(48).unwrap()).unwrap().y, y);
}

#[test]
fn set_count_then_update_matches_a_fresh_list_at_the_same_offset() {
    for seed in 1..=40u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let (mut ui, c) = fixed_container();
        let mut count = 1 + rng.below(300);
        let mut list = VirtualList::new(&mut ui, c, count, 44.);
        list.update(&mut ui, &mut row);
        for step in 0..60 {
            match rng.below(3) {
                0 => {
                    count = rng.below(400);
                    list.set_count(&mut ui, count);
                }
                1 => ui.scroll_to(c, rng.below(20000) as f32),
                _ => {}
            }
            list.update(&mut ui, &mut row);
            let y = ui.scroll_y(c).unwrap();
            let (mut fresh_ui, fresh_c) = fixed_container();
            let mut fresh = VirtualList::new(&mut fresh_ui, fresh_c, count, 44.);
            fresh_ui.layout();
            fresh_ui.scroll_to(fresh_c, y);
            fresh.update(&mut fresh_ui, &mut row);
            let ours: Vec<(usize, f32)> = list.items().map(|(i, n)| (i, ui.bounds(n).unwrap().y)).collect();
            let theirs: Vec<(usize, f32)> = fresh.items().map(|(i, n)| (i, fresh_ui.bounds(n).unwrap().y)).collect();
            assert_eq!(ours, theirs, "seed {seed} step {step}");
            assert_eq!(fresh_ui.scroll_y(fresh_c), Some(y), "seed {seed} step {step}");
        }
    }
}

#[test]
fn a_font_size_that_is_not_usable_draws_no_glyphs_and_no_non_finite_instance() {
    for size in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -4., 0., 1e10] {
        let u = ui(div().size_full().child(div().child(text("hello world").text_size(size))));
        for l in 0..u.layer_slots() as u32 {
            for inst in u.layer_instances(l).0 {
                assert!(inst.rect.iter().chain(&inst.data).all(|v| v.is_finite()), "size {size}: {inst:?}");
                assert!(inst.kind != KIND_GLYPH && inst.kind != KIND_COLOR_GLYPH, "size {size} drew a glyph");
            }
        }
    }
}

#[test]
fn a_virtual_list_on_a_removed_container_stays_empty() {
    let mut u = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., div().size_full());
    let slot = Slot::default();
    let container = u.append(u.root(), div().h(100.).overflow_y_scroll().slot(&slot)).unwrap();
    u.remove(container);
    let mut list = crate::VirtualList::new(&mut u, container, 100, 20.);
    assert!(!list.update(&mut u, &mut |_, _| div()));
    assert_eq!(list.items().count(), 0);
}

#[test]
fn a_root_that_scrolls_answers_the_wheel_and_scroll_to() {
    let mut u = Ui::new(
        Box::new(FakeText::default()),
        size(800., 600.),
        1.,
        div().h(100.).overflow_y_scroll().child(div().h(300.)),
    );
    u.prepare();
    let root = u.root();
    assert_eq!(u.max_scroll(root), Some(200.));
    u.dispatch(Event::Scroll { pos: point(5., 5.), delta: point(0., 30.) });
    assert_eq!(u.scroll_y(root), Some(30.));
    u.scroll_to(root, 50.);
    assert_eq!(u.scroll_y(root), Some(50.));
}

#[test]
fn a_root_with_a_layer_is_still_the_users_element_and_draws_its_children() {
    let slot = Slot::default();
    let mut u = Ui::new(
        Box::new(FakeText::default()),
        size(800., 600.),
        1.,
        div().layer().slot(&slot).child(div().w(10.).h(10.).bg(rgb(0x000000))),
    );
    u.prepare();
    assert_eq!(u.root(), slot.get().unwrap());
    assert!(!u.plan().is_empty(), "the child is drawn");
}

/// A backend whose atlas holds `capacity` rectangles, as the macOS atlas
/// does at its largest size. A rectangle's position carries the generation,
/// so an instance encoded before a start over is easy to spot. A rectangle
/// that finds no room is refused; the refusal is reported by `out_of_room`
/// and the atlas empties at the next `start_over` after a refusal.
struct Tight {
    inner: FakeText,
    capacity: usize,
    placed: std::collections::HashMap<GlyphKey, [u16; 4]>,
    next: usize,
    refused: bool,
    full: bool,
    generation: Rc<std::cell::Cell<u64>>,
}

impl Tight {
    fn place(&mut self, w: u16, h: u16) -> Option<[u16; 4]> {
        if self.next == self.capacity {
            self.refused = true;
            self.full = true;
            return None;
        }
        let at = [self.generation.get() as u16 * 100 + self.next as u16 * 4, 0, w, h];
        self.next += 1;
        Some(at)
    }
}

impl crate::text::TextBackend for Tight {
    fn font(&mut self, spec: &crate::text::FontSpec) -> crate::text::FontId {
        self.inner.font(spec)
    }
    fn shape(&mut self, font: crate::text::FontId, size: f32, text: &str) -> crate::text::ShapedRun {
        self.inner.shape(font, size, text)
    }
    fn shape_into(&mut self, font: crate::text::FontId, size: f32, text: &str, out: &mut crate::text::ShapedRun) {
        self.inner.shape_into(font, size, text, out)
    }
    fn glyph(&mut self, key: GlyphKey) -> Option<crate::text::AtlasGlyph> {
        if key.glyph == ' ' as u16 {
            return None;
        }
        let atlas = match self.placed.get(&key) {
            Some(&at) => at,
            None => {
                let at = self.place(4, 8)?;
                self.placed.insert(key, at);
                at
            }
        };
        Some(crate::text::AtlasGlyph { atlas, left: 0, top: 8, colored: false })
    }
    fn mask(&mut self, width: usize, height: usize, _coverage: &[u8]) -> Option<[u16; 4]> {
        self.place(width as u16, height as u16)
    }
    fn out_of_room(&mut self) -> bool {
        std::mem::take(&mut self.refused)
    }
    fn start_over(&mut self) {
        if self.full {
            self.full = false;
            self.placed.clear();
            self.next = 0;
            self.generation.set(self.generation.get() + 1);
        }
    }
}

/// A UI on a `Tight` atlas of `capacity` rectangles, and the generation counter it reports.
fn tight(capacity: usize, root: El) -> (Ui, Rc<std::cell::Cell<u64>>) {
    let generation = Rc::new(std::cell::Cell::new(0));
    let backend = Tight {
        inner: FakeText::default(),
        capacity,
        placed: std::collections::HashMap::new(),
        next: 0,
        refused: false,
        full: false,
        generation: generation.clone(),
    };
    (Ui::new(Box::new(backend), size(800., 600.), 1., root), generation)
}

/// The atlas rectangles of every glyph and icon instance in the live layers.
fn glyph_data(ui: &Ui) -> Vec<[f32; 4]> {
    instances(ui).into_iter().flat_map(|(_, list)| list).filter(|i| i.kind == KIND_GLYPH).map(|i| i.data).collect()
}

/// Whether every rectangle was placed in generation `generation`.
fn all_in(data: &[[f32; 4]], generation: u64) -> bool {
    data.iter().all(|d| d[0] as u64 / 100 == generation)
}

#[test]
fn a_start_over_encodes_every_layer_again_so_no_instance_is_stale() {
    let label = Slot::default();
    let (mut ui, generation) = tight(
        6,
        div().size_full().child(text("ab")).child(div().layer().child(text("cd"))).child(text("x").slot(&label)),
    );
    ui.prepare();
    assert_eq!(glyph_data(&ui).len(), 5);
    ui.set_text(label.get().unwrap(), "yz");
    ui.prepare();
    assert_eq!(generation.get(), 1, "one start over");
    let data = glyph_data(&ui);
    assert_eq!(data.len(), 6);
    assert!(all_in(&data, 1), "every glyph is placed in the new generation: {data:?}");
    ui.prepare();
    assert_eq!(ui.stats().layers_encoded, 0, "nothing changed, nothing is encoded");
}

#[test]
fn a_text_with_room_is_placed_again_after_a_start_over() {
    let label = Slot::default();
    let (mut ui, generation) = tight(6, div().size_full().child(text("ab")).child(text("x").slot(&label)));
    ui.prepare();
    ui.set_text(label.get().unwrap(), "yz");
    ui.prepare();
    assert_eq!(generation.get(), 0);
    assert!(raw_instances(&ui).iter().any(|(_, list)| list.iter().any(crate::scene::is_spare)), "the label keeps room");
    ui.set_text(label.get().unwrap(), "yzwv");
    ui.prepare();
    assert_eq!(generation.get(), 1, "the sixth place was taken, so the atlas started over");
    let data = glyph_data(&ui);
    assert_eq!(data.len(), 6);
    assert!(all_in(&data, 1), "{data:?}");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn icons_are_placed_again_after_a_start_over() {
    let (mut ui, generation) = tight(3, div().size_full());
    let id = ui.add_icon(square_icon());
    ui.append(ui.root(), icon(id).w(10.).h(10.));
    ui.append(ui.root(), text("abc"));
    ui.prepare();
    assert_eq!(generation.get(), 1, "the frame starts over once");
    let data = glyph_data(&ui);
    assert_eq!(data.len(), 3, "the icon and two glyphs fit");
    assert!(all_in(&data, 1), "{data:?}");
    assert_eq!(
        ui.stats().layers_encoded,
        2 * 2,
        "the page and the empty overlay host, encoded before and after the start over"
    );
}

#[test]
fn a_frame_that_needs_more_than_the_atlas_draws_what_fits_and_starts_over_once() {
    let (mut ui, generation) = tight(3, div().size_full().child(text("abcdef")));
    ui.prepare();
    let data = glyph_data(&ui);
    assert_eq!(data.len(), 3, "three glyphs fit, the rest draw nothing");
    assert!(all_in(&data, generation.get()));
    assert_eq!(generation.get(), 1, "one start over in the frame");
    assert_eq!(ui.stats().layers_encoded, 2 * 2, "encoded once, then again after the start over");
}

#[test]
fn an_over_full_page_costs_nothing_on_the_frames_that_follow() {
    let (mut ui, generation) = tight(3, div().size_full().child(text("abcdef")));
    ui.prepare();
    for _ in 0..3 {
        ui.prepare();
        assert_eq!(ui.stats().layers_encoded, 0, "no glyph is asked for, so nothing is encoded");
        assert_eq!(generation.get(), 1, "and the atlas is not started over");
        assert_eq!(ui.next_wake(), None, "a page that asks for no refused glyph asks for no wake");
    }
}

#[test]
fn a_glyph_refused_soon_after_a_start_over_waits_for_the_wake_and_then_draws() {
    let label = Slot::default();
    let (mut ui, generation) = tight(4, div().size_full().child(text("abcdef").slot(&label)));
    let t0 = std::time::Instant::now();
    ui.advance_to(t0);
    ui.prepare();
    assert_eq!(generation.get(), 1, "the first frame starts over once");
    assert_eq!(ui.next_wake(), None);
    ui.advance_to(t0 + Duration::from_millis(100));
    ui.set_text(label.get().unwrap(), "uv");
    ui.prepare();
    assert_eq!(generation.get(), 1, "a refused glyph does not start the atlas over before the hold ends");
    assert!(ui.stats().layers_encoded <= 1, "nothing is encoded again at once");
    assert_eq!(ui.next_wake(), Some(t0 + Duration::from_secs(1)));
    ui.advance_to(t0 + Duration::from_millis(999));
    ui.prepare();
    assert_eq!(generation.get(), 1, "still held back");
    ui.start_frame(t0 + Duration::from_secs(1));
    assert!(ui.wants_frame(), "the end of the hold is drawn");
    ui.prepare();
    assert_eq!(generation.get(), 2, "the wake frame starts the atlas over");
    let data = glyph_data(&ui);
    assert_eq!(data.len(), 2, "the new text fits and is drawn");
    assert!(all_in(&data, 2), "{data:?}");
}

#[test]
fn the_next_frame_that_needs_less_draws_right() {
    let label = Slot::default();
    let (mut ui, generation) = tight(3, div().size_full().child(text("abcdef").slot(&label)));
    ui.prepare();
    ui.set_text(label.get().unwrap(), "ab");
    ui.prepare();
    let data = glyph_data(&ui);
    assert_eq!(data.len(), 2);
    assert!(all_in(&data, generation.get()));
}

#[test]
fn text_that_keeps_changing_never_leaves_a_visible_glyph_blank() {
    let label = Slot::default();
    let (mut ui, generation) = tight(4, div().size_full().child(text("ab").slot(&label)));
    ui.prepare();
    for step in 0..300u32 {
        let text: String = [0x100 + 2 * step, 0x101 + 2 * step].iter().filter_map(|&c| char::from_u32(c)).collect();
        ui.set_text(label.get().unwrap(), &text);
        ui.prepare();
        let data = glyph_data(&ui);
        assert_eq!(data.len(), 2, "step {step}: both glyphs are drawn");
        assert!(all_in(&data, generation.get()), "step {step}: a stale position");
    }
    assert!(generation.get() >= 100, "the atlas started over {} times", generation.get());
}

#[test]
fn a_one_line_text_that_turns_to_spaces_lays_out_again_in_a_wrapping_row() {
    let label = Slot::default();
    let grower = |h: f32| div().flex_1().h(h).bg(rgb(0x00ff00));
    let row = div()
        .w(200.)
        .flex_row()
        .flex_wrap()
        .gap(3.)
        .child(div().w(197.).bg(rgb(0xff0000)))
        .child(grower(30.).flex_col().child(text("be").line_clamp(1).slot(&label)))
        .child(grower(10.));
    let mut ui = ui(div().size_full().child(row));
    ui.prepare();
    ui.set_text(label.get().unwrap(), "  ");
    assert_frames_match_a_full_rebuild(&mut ui);
}

/// Asserts that the frame the Ui has now, and its plan, equal a full rebuild.
pub(crate) fn assert_frames_match_a_full_rebuild(ui: &mut Ui) {
    ui.prepare();
    let incremental = FrameSeen::of(ui);
    ui.invalidate_all_layout();
    for l in 0..ui.layers.len() {
        if ui.layers[l].live {
            ui.layers[l].mark_whole();
        }
    }
    ui.prepare();
    incremental.assert_rebuilt_as(&FrameSeen::of(ui), "not the frame of a full rebuild");
}

#[test]
fn a_press_that_restarts_a_finished_opacity_transition_encodes_its_children() {
    let (node, child) = (Slot::default(), Slot::default());
    let mut ui = ui(div().size_full().child(
        div()
            .w(100.)
            .h(100.)
            .layer()
            .transition(Duration::from_millis(100))
            .active_bg(rgb(0xff0000))
            .slot(&node)
            .child(div().w(50.).h(50.).bg(rgb(0x00ff00)).slot(&child)),
    ));
    ui.set_opacity(node.get().unwrap(), 0.5);
    ui.prepare();
    let later = ui.now + Duration::from_millis(200);
    ui.advance_to(later);
    ui.dispatch(Event::MouseDown { pos: point(10., 10.) });
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_paint_change_that_moves_an_image_within_its_node_encodes_the_layer() {
    let node = Slot::default();
    let mut ui = ui(div().size_full());
    let image = ui.add_image(picture(4, 4));
    ui.append(ui.root(), img(image).w(40.).h(40.).border(1.).border_color(Color::BLACK).slot(&node));
    ui.prepare();
    ui.set_paint(node.get().unwrap(), |p| {
        p.gradient = Some(Gradient { angle: 0., from: rgb(0xff0000), to: rgb(0x0000ff) });
        p.border_color = Color::TRANSPARENT;
    });
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn max_h_caps_the_height_as_max_w_caps_the_width() {
    let slot = Slot::default();
    let ui = ui(div().size_full().child(div().w(300.).h(300.).max_w(120.).max_h(90.).slot(&slot)));
    assert_eq!(ui.layout_size(slot.get().unwrap()), Some(size(120., 90.)));
}

/// A backend that records the glyph keys it is asked for.
struct KeyLog {
    inner: FakeText,
    keys: Rc<std::cell::RefCell<Vec<GlyphKey>>>,
}

impl crate::text::TextBackend for KeyLog {
    fn font(&mut self, spec: &crate::text::FontSpec) -> FontId {
        self.inner.font(spec)
    }
    fn shape(&mut self, font: FontId, size: f32, text: &str) -> crate::text::ShapedRun {
        self.inner.shape(font, size, text)
    }
    fn shape_into(&mut self, font: FontId, size: f32, text: &str, out: &mut crate::text::ShapedRun) {
        self.inner.shape_into(font, size, text, out)
    }
    fn glyph(&mut self, key: GlyphKey) -> Option<crate::text::AtlasGlyph> {
        self.keys.borrow_mut().push(key);
        self.inner.glyph(key)
    }
    fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]> {
        self.inner.mask(width, height, coverage)
    }
}

/// The glyph keys a frame asks for when a text of two glyphs is `size` px.
fn glyph_keys_at(px: f32) -> Vec<GlyphKey> {
    let keys = Rc::new(std::cell::RefCell::new(Vec::new()));
    let backend = KeyLog { inner: FakeText::default(), keys: keys.clone() };
    let mut ui = Ui::new(Box::new(backend), size(800., 600.), 1., div().size_full().child(text("ab").text_size(px)));
    ui.prepare();
    keys.take()
}

#[test]
fn a_font_size_is_rounded_to_a_sixteenth_in_the_glyph_key() {
    assert_eq!(glyph_keys_at(10.03)[0].size_bits, 10f32.to_bits());
    assert_eq!(glyph_keys_at(10.04)[0].size_bits, (161f32 / 16.).to_bits());
    assert_eq!(glyph_keys_at(10.25)[0].size_bits, 10.25f32.to_bits(), "a multiple of 1/16 is unchanged");
}

#[test]
fn a_font_size_that_rounds_to_zero_draws_nothing() {
    assert!(glyph_keys_at(0.01).is_empty());
    assert!(glyph_keys_at(0.03).is_empty());
    assert_eq!(glyph_keys_at(0.032).len(), 2, "1/16 is the smallest size that draws");
}

// Handlers added more than once.

type Log = Rc<std::cell::RefCell<Vec<&'static str>>>;

fn logged(log: &Log, name: &'static str) -> impl FnMut(&mut Ui, NodeId) + 'static {
    let log = log.clone();
    move |_, _| log.borrow_mut().push(name)
}

#[test]
fn every_click_handler_runs_in_the_order_it_was_added() {
    let log = Log::default();
    let a = Slot::default();
    let mut ui = ui(div()
        .size_full()
        .child(div().w(50.).h(50.).slot(&a).on_click(logged(&log, "first")).on_click(logged(&log, "second"))));
    let c = ui.bounds(a.get().unwrap()).unwrap().center();
    ui.dispatch(Event::MouseDown { pos: c });
    ui.dispatch(Event::MouseUp { pos: c });
    assert_eq!(*log.borrow(), ["first", "second"]);
}

#[test]
fn a_later_click_handler_does_not_run_once_an_earlier_one_removed_the_node() {
    let log = Log::default();
    let a = Slot::default();
    let remove = {
        let log = log.clone();
        move |ui: &mut Ui, id: NodeId| {
            log.borrow_mut().push("remove");
            ui.remove(id);
        }
    };
    let mut ui =
        ui(div().size_full().child(div().w(50.).h(50.).slot(&a).on_click(remove).on_click(logged(&log, "later"))));
    let c = ui.bounds(a.get().unwrap()).unwrap().center();
    ui.dispatch(Event::MouseDown { pos: c });
    ui.dispatch(Event::MouseUp { pos: c });
    assert_eq!(*log.borrow(), ["remove"]);
}

#[test]
fn every_scroll_handler_runs_and_set_on_scroll_replaces_them_all() {
    let log = Log::default();
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div()
            .w(50.)
            .h(50.)
            .overflow_y_scroll()
            .slot(&a)
            .on_scroll(logged(&log, "first"))
            .on_scroll(logged(&log, "second"))
            .child(div().h(200.)),
    ));
    let id = a.get().unwrap();
    ui.scroll_to(id, 10.);
    assert_eq!(*log.borrow(), ["first", "second"]);
    log.borrow_mut().clear();
    ui.set_on_scroll(id, Box::new(logged(&log, "replaced")));
    ui.scroll_to(id, 20.);
    assert_eq!(*log.borrow(), ["replaced"]);
}

#[test]
fn a_move_is_heard_by_each_node_the_pointer_is_in_with_the_point_in_its_box() {
    let log: Rc<RefCell<Vec<(&str, Point)>>> = Rc::default();
    let note = |name: &'static str| {
        let log = log.clone();
        move |_: &mut Ui, _: NodeId, at: Point| log.borrow_mut().push((name, at))
    };
    let inner = div().w(40.).h(20.).on_move(note("inner")).on_move(note("again"));
    let page = div().p(10.).child(div().w(100.).h(80.).p(10.).on_move(note("outer")).child(inner));
    let mut ui = ui(page);
    ui.prepare();
    assert!(ui.dispatch(Event::MouseMove { pos: point(25., 30.) }));
    let at = point(5., 10.);
    assert_eq!(log.take(), [("inner", at), ("again", at), ("outer", point(15., 20.))]);
    ui.dispatch(Event::MouseMove { pos: point(105., 85.) });
    assert_eq!(log.take(), [("outer", point(95., 75.))]);
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    ui.dispatch(Event::MouseExit);
    assert!(log.borrow().is_empty(), "it is over neither");
}

#[test]
fn a_handler_of_a_move_may_remove_the_node_it_is_on() {
    let log: Rc<RefCell<Vec<Point>>> = Rc::default();
    let heard = log.clone();
    let inner = div().w(40.).h(20.).on_move(|ui, id, _| ui.remove(id));
    let mut ui = ui(div().size(100.).on_move(move |_, _, at| heard.borrow_mut().push(at)).child(inner));
    ui.prepare();
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    ui.dispatch(Event::MouseMove { pos: point(6., 5.) });
    assert_eq!(*log.borrow(), [point(5., 5.), point(6., 5.)]);
}

#[test]
fn every_hover_handler_is_called_on_enter_and_leave() {
    let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
    let (s1, s2) = (seen.clone(), seen.clone());
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div()
            .w(50.)
            .h(50.)
            .slot(&a)
            .on_hover(move |_, _, entered| s1.borrow_mut().push(("first", entered)))
            .on_hover(move |_, _, entered| s2.borrow_mut().push(("second", entered))),
    ));
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    ui.prepare();
    ui.dispatch(Event::MouseMove { pos: point(700., 500.) });
    ui.prepare();
    assert_eq!(*seen.borrow(), [("first", true), ("second", true), ("first", false), ("second", false)]);
}

#[test]
fn every_drag_handler_gets_each_step() {
    let log = Log::default();
    let a = Slot::default();
    let first = {
        let log = log.clone();
        move |_: &mut Ui, _: NodeId, _: DragEvent| log.borrow_mut().push("a")
    };
    let second = {
        let log = log.clone();
        move |_: &mut Ui, _: NodeId, _: DragEvent| log.borrow_mut().push("b")
    };
    let mut ui = ui(div().size_full().child(div().w(50.).h(50.).slot(&a).on_drag(first).on_drag(second)));
    ui.dispatch(Event::MouseDown { pos: point(5., 5.) });
    ui.dispatch(Event::MouseUp { pos: point(5., 5.) });
    assert_eq!(*log.borrow(), ["a", "b", "a", "b"]);
}

#[test]
fn every_scroll_metrics_handler_is_called_for_a_change() {
    let log = Log::default();
    let a = Slot::default();
    let _ui = ui(div().size_full().child(
        div()
            .w(50.)
            .h(50.)
            .overflow_y_scroll()
            .slot(&a)
            .on_scroll_metrics({
                let log = log.clone();
                move |_, _, _| log.borrow_mut().push("first")
            })
            .on_scroll_metrics(logged_metrics(&log, "second")),
    ));
    assert_eq!(*log.borrow(), ["first", "second"]);
}

fn logged_metrics(log: &Log, name: &'static str) -> impl FnMut(&mut Ui, NodeId, ScrollMetrics) + 'static {
    let log = log.clone();
    move |_, _, _| log.borrow_mut().push(name)
}

#[test]
fn the_first_key_handler_that_returns_true_stops_the_later_ones() {
    let log = Log::default();
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div()
            .w(50.)
            .h(50.)
            .focusable()
            .slot(&a)
            .on_key({
                let log = log.clone();
                move |_, _, _| {
                    log.borrow_mut().push("first");
                    true
                }
            })
            .on_key({
                let log = log.clone();
                move |_, _, _| {
                    log.borrow_mut().push("second");
                    true
                }
            }),
    ));
    ui.focus(a.get().unwrap());
    assert!(ui.key(&Key { name: "x".into(), ..Default::default() }));
    assert_eq!(*log.borrow(), ["first"]);
}

#[test]
fn a_key_handler_that_returns_false_lets_the_later_one_run() {
    let log = Log::default();
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div()
            .w(50.)
            .h(50.)
            .focusable()
            .slot(&a)
            .on_key({
                let log = log.clone();
                move |_, _, _| {
                    log.borrow_mut().push("first");
                    false
                }
            })
            .on_key({
                let log = log.clone();
                move |_, _, _| {
                    log.borrow_mut().push("second");
                    true
                }
            }),
    ));
    ui.focus(a.get().unwrap());
    assert!(ui.key(&Key { name: "x".into(), ..Default::default() }));
    assert_eq!(*log.borrow(), ["first", "second"]);
}

// A text node that clips, and moving the view to a node.

#[test]
fn a_clipping_text_node_cuts_its_glyphs_at_its_border_box() {
    let a = Slot::default();
    let ui = ui(div().size_full().child(
        text("one line that is far too long for its box").whitespace_nowrap().w(160.).overflow_hidden().slot(&a),
    ));
    let glyphs: Vec<Instance> = ui.layer_instances(0).0.iter().copied().filter(|i| i.kind == KIND_GLYPH).collect();
    assert!(!glyphs.is_empty());
    assert!(glyphs.iter().all(|g| g.clip[2] == 160.), "every glyph is cut at the box's right edge");
    let box_h = ui.layout_size(a.get().unwrap()).unwrap().h;
    assert!(glyphs.iter().all(|g| g.clip[3] == box_h));
}

#[test]
fn a_text_change_that_only_patches_keeps_the_clip_of_a_clipping_text_node() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(text("fives").whitespace_nowrap().w(160.).overflow_hidden().slot(&a)));
    let id = a.get().unwrap();
    ui.set_text(id, "abcde");
    ui.prepare();
    let s = ui.stats();
    assert!(s.patches >= 1, "the change is patched in place: {s:?}");
    let glyphs: Vec<Instance> = ui.layer_instances(0).0.iter().copied().filter(|i| i.kind == KIND_GLYPH).collect();
    assert!(glyphs.iter().all(|g| g.clip[2] == 160.), "the patched glyphs keep the box clip");
}

/// The rectangles of every glyph drawn, in every layer.
fn glyph_rects(ui: &Ui) -> Vec<[f32; 4]> {
    instances(ui).into_iter().flat_map(|(_, v)| v).filter(|i| i.kind == KIND_GLYPH).map(|i| i.rect).collect()
}

/// The height of the node `a` names in the page `root`.
fn height_of(root: El, a: &Slot) -> f32 {
    let ui = ui(root);
    ui.layout_size(a.get().unwrap()).unwrap().h
}

#[test]
fn a_text_cut_by_a_line_limit_is_drawn_like_the_text_it_shows() {
    let cut = ui(div().size_full().child(div().w(40.).child(text("aaa bbb ccc").text_size(10.).truncate())));
    let shown = ui(div().size_full().child(div().w(40.).child(text("aaa bbb…").text_size(10.))));
    assert!(!glyph_rects(&cut).is_empty());
    assert_eq!(glyph_rects(&cut), glyph_rects(&shown));
}

#[test]
fn a_text_within_its_line_limit_is_drawn_as_without_it() {
    let limited = ui(div().size_full().child(div().w(40.).child(text("aaa bbb").text_size(10.).line_clamp(2))));
    let plain = ui(div().size_full().child(div().w(40.).child(text("aaa bbb").text_size(10.))));
    assert_eq!(glyph_rects(&limited), glyph_rects(&plain));
}

#[test]
fn a_line_limit_is_inherited_and_a_nearer_setting_wins() {
    let a = Slot::default();
    let one = height_of(div().size_full().child(text("x").text_size(10.).slot(&a)), &a);
    let inherited = height_of(
        div().size_full().child(div().w(40.).line_clamp(1).child(text("aaa bbb ccc").text_size(10.).slot(&a))),
        &a,
    );
    let nearer = height_of(
        div()
            .size_full()
            .child(div().w(40.).line_clamp(1).child(text("aaa bbb ccc").text_size(10.).line_clamp(2).slot(&a))),
        &a,
    );
    assert_eq!(inherited, one);
    assert_eq!(nearer, 2. * one);
}

#[test]
fn a_truncated_text_in_a_row_shrinks_without_min_w_0() {
    let a = Slot::default();
    let ui = ui(div().w(40.).flex().child(text("aaa bbb ccc").text_size(10.).truncate().slot(&a)));
    let w = ui.layout_size(a.get().unwrap()).unwrap().w;
    assert!((w - 40.).abs() < 0.01, "the text takes the row: {w}");
}

#[test]
fn set_text_on_a_cut_text_gives_the_picture_of_a_new_build() {
    let a = Slot::default();
    let mut page =
        ui(div().size_full().child(div().w(40.).child(text("aaa bbb ccc").text_size(10.).truncate().slot(&a))));
    page.set_text(a.get().unwrap(), "ddd eee fff");
    page.prepare();
    let fresh = ui(div().size_full().child(div().w(40.).child(text("ddd eee fff").text_size(10.).truncate())));
    assert_eq!(glyph_rects(&page), glyph_rects(&fresh));
}

#[test]
fn set_text_that_moves_the_line_break_gives_the_picture_of_a_new_build() {
    let a = Slot::default();
    let mut page = ui(div().size_full().child(div().w(43.).child(text("aaaaa ").slot(&a))));
    page.set_text(a.get().unwrap(), "aaax y");
    page.prepare();
    let fresh = ui(div().size_full().child(div().w(43.).child(text("aaax y"))));
    assert_eq!(glyph_rects(&page), glyph_rects(&fresh));
}

#[test]
fn set_text_that_lets_a_flex_item_shrink_gives_the_picture_of_a_new_build() {
    let a = Slot::default();
    let mut page = ui(div().w(40.).flex().child(text("abcdefgh").slot(&a)));
    page.set_text(a.get().unwrap(), "abc defg");
    page.prepare();
    let fresh = ui(div().w(40.).flex().child(text("abc defg")));
    assert_eq!(glyph_rects(&page), glyph_rects(&fresh));
}

#[test]
fn a_wrapping_text_measured_without_a_width_is_as_wide_as_its_whole_text_after_a_narrow_layout() {
    let (a, boxed) = (Slot::default(), Slot::default());
    let mut page = ui(div().size_full().flex().child(div().w(43.).flex().slot(&boxed).child(text("aaaaa ").slot(&a))));
    page.set_style(boxed.get().unwrap(), |s| s.size.width = style::Dimension::Auto);
    page.prepare();
    assert_eq!(page.layout_size(a.get().unwrap()).unwrap().w, 48.);
}

#[test]
fn a_number_that_changes_to_another_of_the_same_width_is_patched_without_layout() {
    let a = Slot::default();
    let mut page = ui(div().size_full().child(text("12.50").slot(&a)));
    page.set_text(a.get().unwrap(), "13.75");
    page.prepare();
    assert_eq!(page.stats().layout_runs, 0, "{:?}", page.stats());
    assert_eq!(glyph_rects(&page), glyph_rects(&ui(div().size_full().child(text("13.75")))));
}

#[test]
fn set_text_to_a_text_with_a_newline_of_the_same_width_lays_it_out_in_lines() {
    let a = Slot::default();
    let mut page = ui(div().size_full().child(div().w(100.).child(text("abc").text_size(10.).slot(&a))));
    page.set_text(a.get().unwrap(), "a\nb");
    page.prepare();
    let fresh = ui(div().size_full().child(div().w(100.).child(text("a\nb").text_size(10.))));
    assert_eq!(glyph_rects(&page), glyph_rects(&fresh));
}

#[test]
fn a_text_input_ignores_the_line_limit_of_its_ancestors() {
    let plain = ui(div().size_full().child(div().w(60.).child(text_input("aaa bbb ccc ddd").text_size(10.))));
    let inside =
        ui(div().size_full().line_clamp(1).child(div().w(60.).child(text_input("aaa bbb ccc ddd").text_size(10.))));
    assert_eq!(glyph_rects(&plain), glyph_rects(&inside));
}

#[test]
fn reveal_scrolls_a_node_into_view_and_does_nothing_for_a_stale_id() {
    let (list, item) = (Slot::default(), Slot::default());
    let mut ui = ui(div().size_full().child(
        div()
            .w(100.)
            .h(50.)
            .overflow_y_scroll()
            .slot(&list)
            .child(div().h(200.).child(div().absolute().left(0.).top(150.).w(20.).h(20.).slot(&item))),
    ));
    let id = item.get().unwrap();
    assert_eq!(ui.scroll_y(list.get().unwrap()), Some(0.));
    ui.reveal(id);
    ui.prepare();
    let view = ui.bounds(list.get().unwrap()).unwrap();
    let r = ui.bounds(id).unwrap();
    assert!(r.y >= view.y && r.bottom() <= view.y + 50., "{r:?} in {view:?}");
    ui.remove(id);
    ui.reveal(id);
}

#[test]
fn overflow_hidden_on_a_text_node_cuts_only_its_text_not_its_shadow_or_fill() {
    let a = Slot::default();
    let page = div().size_full().child(
        div().w(300.).h(100.).overflow_hidden().child(
            text("one line that is far too long for its box")
                .whitespace_nowrap()
                .w(160.)
                .bg(rgb(0x123456))
                .shadow(Color::BLACK, point(2., 2.), 4., 0.)
                .overflow_hidden()
                .slot(&a),
        ),
    );
    let mut ui = ui(page);
    let id = a.get().unwrap();
    let parent_clip = [0., 0., 300., 100.];
    let check = |ui: &Ui, box_h: f32| {
        let inst = ui.layer_instances(0).0;
        let shadow = inst.iter().find(|i| i.kind == KIND_SHADOW).expect("a shadow");
        let fill = inst.iter().find(|i| i.kind == KIND_QUAD).expect("a fill");
        assert_eq!(shadow.clip, parent_clip, "the shadow keeps the parent's clip");
        assert_eq!(fill.clip, parent_clip, "the fill keeps the parent's clip");
        let glyphs: Vec<Instance> = inst.iter().copied().filter(|i| i.kind == KIND_GLYPH).collect();
        assert!(!glyphs.is_empty(), "kinds {:?}", inst.iter().map(|i| i.kind).collect::<Vec<_>>());
        assert!(
            glyphs.iter().all(|g| g.clip == [0., 0., 160., box_h]),
            "the glyphs are cut at the box: {:?}",
            glyphs[0].clip
        );
    };
    let box_h = ui.layout_size(id).unwrap().h;
    check(&ui, box_h);

    ui.set_text(id, "abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopq");
    ui.prepare();
    check(&ui, box_h);

    ui.set_paint(id, |p| p.transform = Transform { scale: 1.5, translate: point(4., 0.), rotate: 0. });
    ui.prepare();
    let inst = ui.layer_instances(0).0;
    let glyphs: Vec<Instance> = inst.iter().copied().filter(|i| i.kind == KIND_GLYPH).collect();
    assert!(!glyphs.is_empty());
    assert!(glyphs.iter().all(|g| g.clip == [0., 0., 160., box_h]), "a transform keeps the box clip");
}

#[test]
fn a_hover_patch_of_a_clipping_text_node_keeps_its_clips() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        text("one line that is far too long for its box")
            .whitespace_nowrap()
            .w(160.)
            .bg(rgb(0x123456))
            .hover_bg(rgb(0x654321))
            .shadow(Color::BLACK, point(2., 2.), 4., 0.)
            .overflow_hidden()
            .slot(&a),
    ));
    let id = a.get().unwrap();
    let box_h = ui.layout_size(id).unwrap().h;
    let shadow_clip = ui.layer_instances(0).0.iter().find(|i| i.kind == KIND_SHADOW).unwrap().clip;
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    ui.prepare();
    assert!(ui.stats().patches >= 1, "the hover is a patch: {:?}", ui.stats());
    let inst = ui.layer_instances(0).0;
    let glyphs: Vec<Instance> = inst.iter().copied().filter(|i| i.kind == KIND_GLYPH).collect();
    assert!(glyphs.iter().all(|g| g.clip == [0., 0., 160., box_h]), "the hover patch keeps the glyph clip");
    assert!(inst.iter().filter(|i| i.kind == KIND_SHADOW).all(|s| s.clip == shadow_clip), "the shadow keeps its clip");
}

/// The window areas that the draw calls and the instance clips let through, one per visible instance.
fn drawn_areas(ui: &Ui) -> Vec<Rect> {
    let mut out = Vec::new();
    for d in ui.plan() {
        let (instances, _) = ui.layer_instances(d.layer);
        for i in &instances[d.start as usize..(d.start + d.len) as usize] {
            let [x, y, w, h] = i.rect;
            let [x0, y0, x1, y1] = i.clip;
            let (lx0, ly0) = (x.max(x0), y.max(y0));
            let (lx1, ly1) = ((x + w).min(x1), (y + h).min(y1));
            if lx1 <= lx0 || ly1 <= ly0 {
                continue;
            }
            let to_window = |p: Point| Point { x: d.offset.x + d.zoom * p.x, y: d.offset.y + d.zoom * p.y };
            let (a, b) = (to_window(Point { x: lx0, y: ly0 }), to_window(Point { x: lx1, y: ly1 }));
            let visible = Rect::new(a.x, a.y, b.x - a.x, b.y - a.y).intersect(&d.clip);
            if !visible.is_empty() {
                out.push(visible);
            }
        }
    }
    out
}

/// A 220 by 100 panel at (20, 20) with a 200 by 50 card at (20, 60) and a 60 by 30 button at (30, 70) in the card, moved up by `lift`.
fn panel_card_button(card_layer: bool, button_layer: bool, lift: f32) -> Ui {
    let card = div().absolute().left(0.).top(40.).w(200.).h(50.).overflow_hidden();
    let card = if card_layer { card.layer() } else { card };
    let button = div().absolute().left(10.).top(10.).w(60.).h(30.).bg(rgb(0xff0000)).translate(0., -lift);
    let button = if button_layer { button.layer() } else { button };
    ui(div()
        .size_full()
        .child(div().absolute().left(20.).top(20.).w(220.).h(100.).overflow_hidden().child(card.child(button))))
}

#[test]
fn a_translated_button_in_two_overlapping_cuts_is_drawn_where_both_cuts_meet() {
    let ui = panel_card_button(false, false, 6.);
    assert!(drawn_areas(&ui).contains(&Rect::new(30., 64., 60., 30.)), "{:?}", drawn_areas(&ui));
}

#[test]
fn a_translated_button_in_a_layered_card_in_two_overlapping_cuts_is_drawn() {
    let ui = panel_card_button(true, false, 6.);
    assert!(drawn_areas(&ui).contains(&Rect::new(30., 64., 60., 30.)), "{:?}", drawn_areas(&ui));
}

#[test]
fn a_translated_layered_button_in_two_overlapping_cuts_is_drawn() {
    let ui = panel_card_button(false, true, 6.);
    assert!(drawn_areas(&ui).contains(&Rect::new(30., 64., 60., 30.)), "{:?}", drawn_areas(&ui));
}

#[test]
fn nested_cuts_that_do_not_meet_draw_nothing_of_what_is_inside_both() {
    let ui = ui(div().size_full().child(
        div().absolute().left(20.).top(20.).w(220.).h(100.).overflow_hidden().child(
            div()
                .absolute()
                .left(0.)
                .top(130.)
                .w(200.)
                .h(50.)
                .overflow_hidden()
                .child(div().absolute().left(10.).top(10.).w(60.).h(30.).bg(rgb(0xff0000)).translate(0., -6.)),
        ),
    ));
    assert!(drawn_areas(&ui).is_empty(), "{:?}", drawn_areas(&ui));
}

#[test]
fn a_layered_child_in_nested_cuts_that_do_not_meet_draws_nothing() {
    let card = div().absolute().left(0.).top(130.).w(200.).h(50.).overflow_hidden();
    let button = div().absolute().left(10.).top(-30.).w(60.).h(30.).child(div().size(60.).bg(rgb(0xff0000))).layer();
    let ui = ui(div()
        .size_full()
        .child(div().absolute().left(20.).top(20.).w(220.).h(100.).overflow_hidden().child(card.child(button))));
    assert!(drawn_areas(&ui).is_empty(), "{:?}", drawn_areas(&ui));
}

#[test]
fn a_node_with_a_zero_negative_nan_or_infinite_scale_draws_nothing_of_itself_or_its_subtree() {
    for scale in [0., -1., f32::NAN, f32::INFINITY] {
        let ui = ui(div().size_full().child(
            div()
                .absolute()
                .left(100.)
                .top(100.)
                .w(100.)
                .h(100.)
                .bg(rgb(0xff0000))
                .scale(scale)
                .child(div().size(50.).bg(rgb(0x00ff00))),
        ));
        assert!(!has_color(&ui, rgb(0xff0000)) && !has_color(&ui, rgb(0x00ff00)), "scale {scale}");
    }
}

#[test]
fn a_negative_scale_ancestor_hides_a_subtree_whatever_the_scale_of_its_child() {
    for inner in [-1., 1., 2.] {
        let ui = ui(div().size_full().child(
            div()
                .absolute()
                .left(100.)
                .top(100.)
                .w(100.)
                .h(100.)
                .scale(-1.)
                .child(div().absolute().left(0.).top(0.).w(50.).h(50.).bg(rgb(0x00ff00)).scale(inner)),
        ));
        assert!(!has_color(&ui, rgb(0x00ff00)), "inner scale {inner}");
    }
}

#[test]
fn a_sibling_of_a_node_with_a_bad_scale_is_still_drawn() {
    let ui = ui(div()
        .size_full()
        .child(div().absolute().left(0.).top(0.).w(50.).h(50.).bg(rgb(0x0000ff)).scale(0.))
        .child(div().absolute().left(100.).top(100.).w(50.).h(50.).bg(rgb(0x00ff00))));
    assert_eq!(drawn_areas(&ui), vec![Rect::new(100., 100., 50., 50.)]);
}

/// Whether any instance drawn in the plan has the packed colour of `c` as its fill.
fn has_color(ui: &Ui, c: Color) -> bool {
    ui.plan().iter().any(|d| {
        ui.layer_instances(d.layer).0[d.start as usize..(d.start + d.len) as usize]
            .iter()
            .any(|i| i.color == c.pack_premul())
    })
}

#[test]
fn a_node_whose_scale_turns_drawable_again_is_drawn_with_its_subtree() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div()
            .absolute()
            .left(100.)
            .top(100.)
            .w(100.)
            .h(100.)
            .bg(rgb(0xff0000))
            .slot(&a)
            .child(div().size(50.).bg(rgb(0x00ff00))),
    ));
    let id = a.get().unwrap();
    ui.set_paint(id, |p| p.transform = Transform { scale: 0., translate: point(0., 0.), rotate: 0. });
    ui.prepare();
    assert!(!has_color(&ui, rgb(0xff0000)) && !has_color(&ui, rgb(0x00ff00)));
    ui.set_paint(id, |p| p.transform = Transform::IDENTITY);
    ui.prepare();
    assert!(has_color(&ui, rgb(0xff0000)) && has_color(&ui, rgb(0x00ff00)), "the node and its child are drawn again");
    assert_eq!(drawn_areas(&ui), vec![Rect::new(100., 100., 100., 100.), Rect::new(100., 100., 50., 50.)]);
}

/// A 200 by 100 scroll box, scrolled to `start`, of ten 40 px rows. Row `at` is focusable, with a focus ring of `width` and `gap` when `ring` is Some.
fn scroll_rows(at: usize, ring: Option<(f32, f32)>, start: f32) -> (Ui, NodeId, NodeId) {
    let (scroller, row) = (Slot::default(), Slot::default());
    let rows = (0..10).map(|i| {
        let r = div().h(40.).w(200.);
        if i != at {
            return r;
        }
        let r = r.focusable().slot(&row);
        match ring {
            Some((width, gap)) => r.focus_ring(rgb(0xff0000), width, gap),
            None => r,
        }
    });
    let mut ui = ui(div()
        .size_full()
        .child(div().absolute().left(0.).top(0.).w(200.).h(100.).overflow_y_scroll().slot(&scroller).children(rows)));
    let scroller = scroller.get().unwrap();
    ui.scroll_to(scroller, start);
    ui.prepare();
    (ui, scroller, row.get().unwrap())
}

#[test]
fn reveal_leaves_the_focus_ring_room_below_a_row() {
    let (mut ui, scroller, row) = scroll_rows(5, Some((4., 2.)), 0.);
    ui.reveal(row);
    assert_eq!(ui.scroll_y(scroller), Some(146.), "the row's bottom plus 6 px meets the box's bottom");
}

#[test]
fn reveal_leaves_the_focus_ring_room_above_a_row() {
    let (mut ui, scroller, row) = scroll_rows(1, Some((4., 2.)), 300.);
    ui.reveal(row);
    assert_eq!(ui.scroll_y(scroller), Some(34.), "the row's top less 6 px meets the box's top");
}

#[test]
fn reveal_stops_at_the_ends_of_the_content_even_with_a_ring() {
    let (mut ui, scroller, row) = scroll_rows(0, Some((4., 2.)), 300.);
    ui.reveal(row);
    assert_eq!(ui.scroll_y(scroller), Some(0.));
    let (mut ui, scroller, row) = scroll_rows(9, Some((4., 2.)), 0.);
    ui.reveal(row);
    assert_eq!(ui.scroll_y(scroller), Some(300.));
}

#[test]
fn reveal_of_a_row_without_a_ring_is_flush() {
    let (mut ui, scroller, row) = scroll_rows(5, None, 0.);
    ui.reveal(row);
    assert_eq!(ui.scroll_y(scroller), Some(140.));
}

#[test]
fn reveal_of_a_row_taller_than_the_view_with_its_ring_moves_once_and_then_stays() {
    let (mut ui, scroller, row) = scroll_rows(5, Some((40., 0.)), 0.);
    for _ in 0..3 {
        ui.reveal(row);
        ui.prepare();
        assert_eq!(ui.scroll_y(scroller), Some(160.), "the ring's top meets the box's top");
    }
}

#[test]
fn a_negative_or_infinite_ring_value_counts_as_zero_room() {
    for (ring, expect) in [((-4., 2.), 142.), ((4., f32::NAN), 144.), ((f32::INFINITY, 2.), 142.)] {
        let (mut ui, scroller, row) = scroll_rows(5, Some(ring), 0.);
        ui.reveal(row);
        assert_eq!(ui.scroll_y(scroller), Some(expect), "ring {ring:?}");
    }
}

#[test]
fn content_with_its_own_layer_in_nested_cuts_that_do_not_meet_draws_nothing() {
    let kinds: [fn(El) -> El; 4] =
        [|b| b.layer(), |b| b.translate(0., -6.), |b| b.scale(2.), |b| b.overflow_y_scroll()];
    for (k, kind) in kinds.iter().enumerate() {
        let inner = kind(div().absolute().left(10.).top(-30.).w(60.).h(30.).child(div().size(60.).bg(rgb(0xff0000))));
        let card = div().absolute().left(0.).top(130.).w(200.).h(50.).overflow_hidden().child(inner);
        let ui = ui(div()
            .size_full()
            .child(div().absolute().left(20.).top(20.).w(220.).h(100.).overflow_hidden().child(card)));
        assert!(drawn_areas(&ui).is_empty(), "kind {k}: {:?}", drawn_areas(&ui));
    }
}

#[test]
fn a_bare_node_whose_scale_turns_drawable_again_draws_its_subtree() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div().absolute().left(100.).top(100.).w(100.).h(100.).slot(&a).child(div().size(50.).bg(rgb(0x00ff00))),
    ));
    let id = a.get().unwrap();
    ui.set_paint(id, |p| p.transform = Transform { scale: 0., translate: point(0., 0.), rotate: 0. });
    ui.prepare();
    assert!(!has_color(&ui, rgb(0x00ff00)));
    ui.set_paint(id, |p| p.transform = Transform::IDENTITY);
    ui.prepare();
    assert!(has_color(&ui, rgb(0x00ff00)), "the child is drawn again");
}

#[test]
fn reveal_scrolls_both_axes_by_the_shorter_way_to_an_edge() {
    let (scroller, item) = (Slot::default(), Slot::default());
    let mut ui = ui(div().size_full().child(
        div()
            .w(100.)
            .h(50.)
            .overflow_scroll()
            .slot(&scroller)
            .child(div().w(300.).h(200.).child(div().absolute().left(250.).top(150.).w(20.).h(20.).slot(&item))),
    ));
    let (c, id) = (scroller.get().unwrap(), item.get().unwrap());
    ui.reveal(id);
    ui.prepare();
    assert_eq!(
        ui.scroll_metrics(c).unwrap().offset,
        point(170., 120.),
        "the item's right and bottom edges meet the view's"
    );
    let view = ui.bounds(c).unwrap();
    let r = ui.bounds(id).unwrap();
    assert!(
        view.contains(point(r.x, r.y)) && r.right() <= view.right() && r.bottom() <= view.bottom(),
        "{r:?} in {view:?}"
    );
}

#[test]
fn reveal_of_a_node_wider_than_the_view_that_covers_it_leaves_the_sideways_offset() {
    let (scroller, item) = (Slot::default(), Slot::default());
    let mut ui = ui(div().size_full().child(
        div()
            .w(100.)
            .h(50.)
            .overflow_x_scroll()
            .slot(&scroller)
            .child(div().w(300.).h(20.).child(div().absolute().left(50.).top(0.).w(200.).h(20.).slot(&item))),
    ));
    let c = scroller.get().unwrap();
    ui.scroll_to_x(c, 80.);
    ui.reveal(item.get().unwrap());
    assert_eq!(ui.scroll_x(c), Some(80.));
}

#[test]
fn a_fractional_sideways_offset_snaps_the_layer_to_device_pixels_at_zoom_one() {
    let slot = Slot::default();
    let mut ui = ui(div()
        .size_full()
        .child(div().w(100.).h(50.).overflow_x_scroll().slot(&slot).child(div().w(300.).h(20.).bg(rgb(0xff0000)))));
    ui.scroll_to_x(slot.get().unwrap(), 0.4);
    ui.prepare();
    let layer =
        ui.plan().iter().find(|d| ui.layers[d.layer as usize].kind == LayerKind::Scroll).expect("the scroll layer");
    assert_eq!(layer.offset.x.fract(), 0., "the layer lands on a device pixel: {:?}", layer.offset);
}

/// The page of the prepare benchmark: 60 rows of 20 texts, each text in its own box.
fn bench_page() -> (Ui, Vec<NodeId>) {
    let mut page = div().size_full().flex_col();
    for _ in 0..60 {
        let mut row = div().flex().h(20.);
        for _ in 0..20 {
            row = row.child(div().w(60.).h(20.).child(text("item 0000")));
        }
        page = page.child(row);
    }
    let mut ui = Ui::new(Box::new(FakeText::default()), size(1200., 1300.), 1., page);
    ui.prepare();
    let texts = all_nodes(&ui).into_iter().filter(|&n| ui.text(n).is_some()).collect();
    (ui, texts)
}

/// Times `Ui::prepare` on the 1200-text page, headless. Run it before and
/// after a change with:
/// `cargo test --release -p organza prepare_bench -- --ignored --nocapture`
/// Scenario A: 8 texts change in a frame, and one of them gets longer or
/// shorter. Scenario B: every text gets longer or shorter in every frame.
#[test]
#[ignore]
fn prepare_bench() {
    const FRAMES: usize = 400;
    const REPEATS: usize = 5;
    let mut a_times = Vec::new();
    let mut b_times = Vec::new();
    for _ in 0..REPEATS {
        let (mut ui, texts) = bench_page();
        let mut total = Duration::ZERO;
        for frame in 0..FRAMES {
            for k in 0..8 {
                let i = (frame * 131 + k * 151) % texts.len();
                ui.set_text(texts[i], &format!("item {:04}", (frame + k) % 9000));
            }
            let longer = frame % 2 == 0;
            ui.set_text(texts[(frame * 7) % texts.len()], if longer { "item 0000 more" } else { "item 0000" });
            let start = std::time::Instant::now();
            ui.prepare();
            if frame >= 20 {
                total += start.elapsed();
            }
        }
        a_times.push(total.as_secs_f64() * 1e6 / (FRAMES - 20) as f64);

        let (mut ui, texts) = bench_page();
        let mut total = Duration::ZERO;
        for frame in 0..FRAMES {
            for &n in &texts {
                ui.set_text(n, if frame % 2 == 0 { "item 0000 more" } else { "item 0000" });
            }
            let start = std::time::Instant::now();
            ui.prepare();
            if frame >= 20 {
                total += start.elapsed();
            }
        }
        b_times.push(total.as_secs_f64() * 1e6 / (FRAMES - 20) as f64);
    }
    let median = |v: &mut Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v[v.len() / 2]
    };
    println!(
        "prepare, 8 texts change and one changes length: {:.1} us per frame (median of {REPEATS})",
        median(&mut a_times)
    );
    println!("prepare, every text changes length: {:.1} us per frame (median of {REPEATS})", median(&mut b_times));
}

#[test]
fn a_node_pays_one_pointer_for_what_it_does_not_have() {
    assert_eq!(std::mem::size_of::<crate::tree::RareBox>(), 8);
    assert_eq!(std::mem::size_of::<crate::tree::Node>(), 368);
    let (plain, button, field) = (Slot::default(), Slot::default(), Slot::default());
    let page = View::new(0, {
        let (plain, button, field) = (plain.clone(), button.clone(), field.clone());
        move |count, view| {
            div()
                .child(div().h(20.).bg(rgb(0x112233 + *count)).child(text(format!("{count}"))).slot(&plain))
                .child(div().h(20.).hover_bg(rgb(0xff0000)).on_click(view.on(|n: &mut u32| *n += 1)).slot(&button))
                .child(div().h(20.).slot(&field))
        }
    });
    let mut ui = ui(page.el());
    let at = |ui: &Ui, slot: &Slot| ui.resolve(slot.get().unwrap()).unwrap() as usize;
    let made = |ui: &Ui, slot: &Slot| ui.nodes[at(ui, slot)].rare.is_made();
    for y in [10., 30., 50.] {
        let pos = point(5., y);
        ui.dispatch(Event::MouseMove { pos });
        ui.dispatch(Event::MouseDown { pos });
        ui.dispatch(Event::MouseUp { pos });
        ui.prepare();
    }
    let id = plain.get().unwrap();
    ui.set_paint(id, |p| p.opacity = 0.5);
    ui.set_style(id, |s| s.flex_grow = 1.);
    ui.set_grid_columns(id, [Track::Fr(1.)]);
    ui.prepare();
    assert_eq!([&plain, &button, &field].map(|slot| made(&ui, slot)), [false, true, false]);
    // Asking for what is not there makes nothing, and a part that is set later makes the box.
    assert!(ui.nodes[at(&ui, &plain)].rare.hover.is_none() && !made(&ui, &plain));
    ui.set_on_click(id, Box::new(|_, _| {}));
    assert!(made(&ui, &plain) && !made(&ui, &field));
    ui.remove(id);
    assert!(ui.nodes.iter().filter(|n| !n.live).all(|n| !n.rare.is_made()));
}

#[test]
fn a_text_that_gets_longer_encodes_its_own_part_and_copies_the_rest() {
    let (mut ui, texts) = bench_page();
    ui.set_text(texts[300], "item 0000 more");
    ui.prepare();
    let s = ui.stats();
    let page_layer = ui.nodes[ui.root as usize].layer;
    assert_eq!(
        s.instances_encoded + s.instances_copied,
        ui.layer_instances(page_layer).0.len() as u32,
        "what is written and what is copied make the layer: {s:?}"
    );
    assert_eq!(s.layers_encoded, 1, "the page's layer is encoded once, in part");
    assert!(s.instances_encoded > 0 && s.instances_encoded < 40, "only the text is written again: {s:?}");
    assert!(s.instances_copied > 10 * s.instances_encoded, "the other texts are copied: {s:?}");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_text_that_moves_its_neighbours_copies_the_rest_of_the_page() {
    let mut rows = div().size_full().flex_col();
    let label = Slot::default();
    for k in 0..40 {
        let mut row = div().flex().h(20.).child(div().w(50.).h(20.).bg(rgb(0x204060 + k)));
        row = if k == 0 { row.child(text("abc").slot(&label)) } else { row.child(text("abc")) };
        rows = rows.child(row.child(div().w(50.).h(20.).bg(rgb(0x806020 + k))));
    }
    let mut ui = ui(rows);
    ui.set_text(label.get().unwrap(), "abcdefgh");
    ui.prepare();
    let s = ui.stats();
    assert_eq!(s.layers_encoded, 1);
    assert!(s.instances_copied > 20 * s.instances_encoded, "the rows below are copied: {s:?}");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_paint_queued_in_the_frame_of_a_copy_is_drawn() {
    let (mut ui, texts) = bench_page();
    let box_of_row_5 = ui.parent(texts[5 * 20]).unwrap();
    ui.set_text(texts[300], "item 0000 more");
    ui.set_bg(box_of_row_5, rgb(0xff0000));
    ui.prepare();
    assert!(ui.stats().instances_copied > 0);
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_node_that_is_hidden_asks_for_a_whole_encode() {
    let (mut ui, texts) = bench_page();
    let row = ui.parent(ui.parent(texts[0]).unwrap()).unwrap();
    ui.set_style(row, |s| s.display = style::Display::None);
    ui.prepare();
    assert_eq!(ui.stats().instances_copied, 0, "nothing is copied when a row goes");
    assert_frames_match_a_full_rebuild(&mut ui);
}

/// Encodes a page with one layer of 5000 instances and six layers of 10, in
/// turn, whole and partial. A small layer must not keep a buffer of the big one.
#[test]
fn a_small_layer_keeps_no_buffer_of_a_large_one() {
    let big = Slot::default();
    let smalls: Vec<Slot> = (0..6).map(|_| Slot::default()).collect();
    let mut big_layer = div().layer().flex_col().slot(&big).child(text("t"));
    for _ in 0..5000 {
        big_layer = big_layer.child(div().h(1.).bg(rgb(0x123456)));
    }
    let mut page = div().size_full().flex_col().child(big_layer);
    for s in &smalls {
        let mut small = div().layer().flex_col().slot(s).child(text("t"));
        for _ in 0..10 {
            small = small.child(div().h(1.).bg(rgb(0x654321)));
        }
        page = page.child(small);
    }
    let mut ui = ui(page);
    let small_texts: Vec<NodeId> = smalls.iter().map(|s| ui.children(s.get().unwrap())[0]).collect();
    let big_text = ui.children(big.get().unwrap())[0];
    for round in 0..50 {
        for (k, &t) in small_texts.iter().enumerate() {
            ui.set_text(t, if round % 2 == 0 { "tt" } else { "t" });
            let child = ui.children(smalls[k].get().unwrap())[1];
            ui.set_style(child, |s| s.size.height = style::Dimension::Length(1. + (round % 3) as f32));
        }
        ui.set_text(big_text, if round % 2 == 0 { "tt" } else { "t" });
        ui.prepare();
    }
    let biggest =
        (0..ui.layer_slots()).filter(|&l| ui.layers[l].live).max_by_key(|&l| ui.layers[l].instances.len()).unwrap();
    let small_caps: usize = (0..ui.layer_slots())
        .filter(|&l| ui.layers[l].live && l != biggest)
        .map(|l| ui.layers[l].instances.capacity() + ui.layers[l].spare.capacity())
        .sum();
    assert!(ui.layers[biggest].instances.len() >= 5000);
    assert!(small_caps <= 6 * 64, "the small layers keep {small_caps} instances of capacity");
}

/// The draw calls of the plan cover this many instances in total.
fn planned_instances(ui: &Ui) -> u32 {
    ui.plan().iter().map(|d| d.len).sum()
}

/// A column of `count` boxes, each one instance.
fn boxes(count: usize) -> Vec<El> {
    (0..count).map(|i| div().h(2.).bg(rgb(0x100000 + i as u32))).collect()
}

#[test]
fn a_fade_of_a_node_whose_children_have_a_layer_of_their_own_encodes_nothing() {
    let s = Slot::default();
    let mut ui = ui(div()
        .size_full()
        .child(div().w(100.).h(100.).bg(rgb(0x111111)).layer().slot(&s).child(div().w(50.).h(50.).bg(rgb(0x222222)))));
    ui.set_opacity(s.get().unwrap(), 0.5);
    ui.prepare();
    assert_eq!(ui.stats().layers_encoded, 0);
    assert_eq!(ui.plan().iter().filter(|d| d.opacity == 0.5).count(), 1, "the layer is drawn at the fade");
}

#[test]
fn a_large_subtree_fades_by_one_number_after_its_first_change() {
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = ui(div()
        .size_full()
        .flex_col()
        .child(div().h(100.).slot(&a).children(boxes(40)))
        .child(div().h(20.).bg(rgb(0x00ff00)).slot(&b)));
    let node = a.get().unwrap();
    ui.set_opacity(node, 0.5);
    ui.prepare();
    let first = ui.stats();
    assert!(first.layers_encoded <= 1, "{first:?}");
    assert!(first.instances_copied >= 40, "the 40 boxes are copied: {first:?}");
    for opacity in [0.7, 0.2, 1., 0.4] {
        ui.set_opacity(node, opacity);
        ui.prepare();
        assert_eq!(ui.stats().layers_encoded, 0, "opacity {opacity}");
        assert!(ui.plan().iter().any(|d| d.opacity == opacity), "opacity {opacity} is in the plan");
    }
}

/// 40 text rows, for a node with a large subtree.
fn rows() -> Vec<El> {
    (0..40).map(|i| text(format!("row {i}"))).collect()
}

/// Sets `node` to each opacity in turn, one frame each, and checks that none
/// after the first two encodes a layer or changes the instances of layer 0.
fn assert_steps_encode_nothing(ui: &mut Ui, node: NodeId, steps: &[f32]) {
    for (k, &opacity) in steps.iter().enumerate() {
        let before = ui.layer_instances(0).1;
        ui.set_opacity(node, opacity);
        ui.prepare();
        if k >= 2 {
            assert_eq!(ui.stats().layers_encoded, 0, "step {k}, opacity {opacity}");
            assert_eq!(ui.layer_instances(0).1, before, "step {k}, opacity {opacity}: the layer changed");
        }
        assert!(ui.plan().iter().all(|d| (0. ..=1.).contains(&d.opacity) && d.opacity > 0.));
    }
}

const FADE_STEPS: [f32; 12] = [0.9, 0.7, 0.5, 0.3, 0.1, 0., 0.2, 0.6, 1., 0.5, 0., 1.];

#[test]
fn a_large_subtree_with_a_background_and_a_shadow_fades_without_changing_its_layer() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div()
            .w(300.)
            .h(300.)
            .flex_col()
            .bg(rgb(0x335577))
            .shadow(rgb(0x000000), point(2., 4.), 8., 0.)
            .slot(&a)
            .children(rows()),
    ));
    assert_steps_encode_nothing(&mut ui, a.get().unwrap(), &FADE_STEPS);
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_large_subtree_with_a_picture_fades_without_changing_its_layer() {
    let a = Slot::default();
    let mut ui = ui(div().size_full());
    let image = ui.add_image(picture(4, 4));
    ui.append(ui.root(), img(image).w(300.).h(300.).flex_col().slot(&a).children(rows()));
    ui.prepare();
    assert_steps_encode_nothing(&mut ui, a.get().unwrap(), &FADE_STEPS);
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_large_subtree_fades_without_changing_its_layer_by_paint_and_by_transition() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(
        div()
            .w(300.)
            .h(300.)
            .flex_col()
            .bg(rgb(0x335577))
            .transition(Duration::from_millis(100))
            .slot(&a)
            .children(rows()),
    ));
    let node = a.get().unwrap();
    for opacity in [0.5, 0.25] {
        ui.set_paint(node, |p| p.opacity = opacity);
        ui.prepare();
    }
    let before = ui.layer_instances(0).1;
    for k in 1..=12 {
        let at = ui.now + Duration::from_millis(10 * k);
        ui.advance_to(at);
        ui.set_paint(node, |p| p.opacity = if k % 2 == 0 { 0. } else { 1. });
        ui.prepare();
        assert_eq!(ui.stats().layers_encoded, 0, "step {k}");
    }
    assert_eq!(ui.layer_instances(0).1, before);
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_small_subtree_fades_by_encoding_only_its_part() {
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = ui(div()
        .size_full()
        .flex_col()
        .child(div().h(10.).slot(&a).children(boxes(3)))
        .child(div().h(20.).bg(rgb(0x00ff00)).slot(&b)));
    ui.set_opacity(a.get().unwrap(), 0.5);
    ui.prepare();
    let stats = ui.stats();
    assert_eq!(stats.layers_encoded, 1);
    assert_eq!(stats.instances_copied, 0, "the sibling is left where it is: {stats:?}");
    assert_eq!(stats.instances_encoded, 3, "{stats:?}");
}

#[test]
fn an_opacity_of_zero_is_not_in_the_plan() {
    let a = Slot::default();
    let mut ui = ui(div()
        .size_full()
        .flex_col()
        .child(div().h(100.).slot(&a).children(boxes(40)))
        .child(div().h(20.).bg(rgb(0x00ff00))));
    ui.set_opacity(a.get().unwrap(), 0.);
    ui.prepare();
    assert_eq!(planned_instances(&ui), 1, "only the green box is drawn");
    assert!(ui.plan().iter().all(|d| d.opacity > 0.));
}

#[test]
fn a_node_that_never_faded_costs_no_draw_call_of_its_own() {
    let ui = ui(div()
        .size_full()
        .flex_col()
        .child(div().h(100.).opacity(0.5).children(boxes(40)))
        .child(div().h(20.).bg(rgb(0x00ff00))));
    assert_eq!(ui.plan().len(), 1, "one call for the whole layer");
    assert_eq!(ui.plan()[0].opacity, 1.);
}

#[test]
fn a_faded_subtree_back_at_one_costs_no_draw_call_of_its_own() {
    let a = Slot::default();
    let mut ui = ui(div()
        .size_full()
        .flex_col()
        .child(div().h(100.).slot(&a).children(boxes(40)))
        .child(div().h(20.).bg(rgb(0x00ff00))));
    let node = a.get().unwrap();
    ui.set_opacity(node, 0.5);
    ui.prepare();
    assert!(ui.plan().len() > 1, "the faded subtree has a call of its own");
    ui.set_opacity(node, 1.);
    ui.prepare();
    assert_eq!(ui.plan().len(), 1, "the calls on both sides and its own are one again");
    assert_eq!(ui.plan()[0].opacity, 1.);
}

#[test]
fn a_fade_moves_no_instance_and_changes_no_clip() {
    let build = |opacity: f32| {
        let a = Slot::default();
        let mut ui = ui(div()
            .size_full()
            .flex_col()
            .child(div().h(100.).overflow_hidden().slot(&a).children(boxes(40)))
            .child(div().h(20.).bg(rgb(0x00ff00))));
        ui.set_opacity(a.get().unwrap(), opacity);
        ui.prepare();
        ui
    };
    let (full, faded) = (build(1.), build(0.5));
    let geometry = |ui: &Ui| {
        instances(ui)
            .into_iter()
            .map(|(l, v)| {
                (
                    l,
                    v.into_iter()
                        .map(|i| {
                            (
                                i.rect.map(f32::to_bits),
                                i.data.map(f32::to_bits),
                                i.clip.map(f32::to_bits),
                                i.border.to_bits(),
                                i.kind,
                            )
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(geometry(&full), geometry(&faded));
}

#[test]
fn an_opacity_outside_zero_to_one_or_not_a_number_stays_in_the_plan_range() {
    let a = Slot::default();
    let mut ui = ui(div()
        .size_full()
        .flex_col()
        .child(div().h(100.).slot(&a).children(boxes(40)))
        .child(div().h(20.).bg(rgb(0x00ff00))));
    let node = a.get().unwrap();
    for opacity in [2., -1., f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        ui.set_opacity(node, opacity);
        ui.prepare();
        assert!(ui.plan().iter().all(|d| (0. ..=1.).contains(&d.opacity)), "opacity {opacity}: {:?}", ui.plan());
    }
}

/// Each node's effective colour, the colour of its own box times the plan's
/// opacity for it, is the product of the opacities of it and all its ancestors.
#[test]
fn a_node_shows_the_product_of_its_ancestors_opacities() {
    let mut checked = 0;
    for seed in 1..=40u64 {
        let mut rng = Rng(seed.wrapping_mul(0x2545_F491_4F6C_DD1D));
        let mut ui = ui(faded_tree(&mut rng, 3, 3));
        ui.prepare();
        let mut all = Vec::new();
        collect_products(&ui, ui.root(), 1., 0, &mut all);
        for (id, product, depth) in all {
            let Some(n) = ui.resolve(id) else { continue };
            let node = &ui.nodes[n as usize];
            if node.inst_len == 0 || product == 0. {
                continue;
            }
            let (layer, at) = (node.layer, node.inst_start);
            let Some(item) = ui.plan().iter().find(|d| d.layer == layer && d.start <= at && at < d.start + d.len)
            else {
                continue;
            };
            let alpha = (ui.layer_instances(layer).0[at as usize].color >> 24) as f32 / 255.;
            let shown = alpha * item.opacity;
            let tolerance = (depth as f32 + 2.) / 255.;
            assert!(
                (shown - product).abs() <= tolerance,
                "seed {seed}: node shows {shown}, the ancestors give {product} (depth {depth})"
            );
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked} nodes were checked");
}

fn faded_tree(rng: &mut Rng, depth: u32, max_depth: u32) -> El {
    let opacity = [1., 0.75, 0.5, 0.25, 0.5][rng.below(5)];
    let mut el = div().h(40.).bg(rgb(rng.next() as u32 & 0xffffff)).opacity(opacity);
    if rng.below(3) == 0 {
        el = el.layer();
    }
    if rng.below(4) == 0 {
        el = el.overflow_y_scroll();
    }
    if depth == 0 {
        return el;
    }
    let kids = if depth == max_depth && rng.below(2) == 0 { 40 } else { rng.below(3) };
    for _ in 0..kids {
        el = el.child(faded_tree(rng, depth - 1, max_depth));
    }
    el
}

fn collect_products(ui: &Ui, id: NodeId, above: f32, depth: u32, out: &mut Vec<(NodeId, f32, u32)>) {
    let product = above * ui.paint(id).map_or(1., |p| p.opacity);
    out.push((id, product, depth));
    for c in ui.children(id) {
        collect_products(ui, c, product, depth + 1, out);
    }
}

#[test]
fn a_fade_group_is_drawn_with_its_opacity_across_layers() {
    let s = Slot::default();
    let mut ui =
        ui(div().size_full().child(div().opacity(0.5).child(div().size_full().layer().slot(&s).children(boxes(40)))));
    let inner = s.get().unwrap();
    ui.set_opacity(inner, 0.5);
    ui.prepare();
    assert!(ui.plan().iter().any(|d| d.opacity == 0.25), "the layer is drawn at 0.5 times 0.5: {:?}", ui.plan());
}

/// Whether node `n` or something below it has text.
fn holds_text(ui: &Ui, n: u32) -> bool {
    let node = &ui.nodes[n as usize];
    node.text.is_some() || node.children.iter().any(|&c| holds_text(ui, c))
}

#[test]
fn a_faded_text_of_200_letters_encodes_nothing_after_the_first_change() {
    let b = Slot::default();
    let mut ui =
        ui(div().size_full().child(div().slot(&b).child(text("a".repeat(200)))).child(div().h(20.).bg(rgb(0x00ff00))));
    let node = b.get().unwrap();
    ui.set_opacity(node, 0.5);
    ui.prepare();
    for opacity in [0.4, 0.3, 0.2] {
        ui.set_opacity(node, opacity);
        ui.prepare();
        assert_eq!(ui.stats().layers_encoded, 0, "opacity {opacity}");
    }
}

#[test]
fn a_faded_canvas_with_100_strokes_encodes_nothing_after_the_first_change() {
    let b = Slot::default();
    let strokes = canvas(|c| {
        for i in 0..100 {
            c.line(point(0., i as f32), point(100., i as f32), 1., rgb(0x123456));
        }
    });
    let mut ui = ui(div().size_full().child(div().slot(&b).child(strokes)));
    let node = b.get().unwrap();
    ui.set_opacity(node, 0.5);
    ui.prepare();
    for opacity in [0.4, 0.3] {
        ui.set_opacity(node, opacity);
        ui.prepare();
        assert_eq!(ui.stats().layers_encoded, 0, "opacity {opacity}");
    }
}

#[test]
fn a_faded_text_whose_bytes_change_by_a_patch_matches_a_full_rebuild() {
    let (b, label) = (Slot::default(), Slot::default());
    let mut ui = ui(div()
        .size_full()
        .child(div().slot(&b).child(text("ab").slot(&label)).children(boxes(3)))
        .child(div().h(20.).bg(rgb(0x00ff00))));
    ui.set_opacity(b.get().unwrap(), 0.5);
    ui.prepare();
    ui.set_text(label.get().unwrap(), "\u{e9}b");
    assert_frames_match_a_full_rebuild(&mut ui);
}

/// The contract of `Ui::layer_changes`, checked against the instances the
/// layer had at version `since`: the ranges are sorted, disjoint, non-empty
/// and inside the layer, and every instance outside them is what it was at
/// the same index.
fn assert_changes_explain(before: &[Instance], since: u64, ui: &Ui, layer: u32) {
    let (now, _) = ui.layer_instances(layer);
    let ranges = ui.layer_changes(layer, since).expect("an answer for a version that is kept");
    let mut end = 0;
    for r in &ranges {
        assert!(r.start < r.end && r.start >= end && r.end as usize <= now.len(), "bad range {r:?} in {ranges:?}");
        end = r.end;
    }
    for (i, inst) in now.iter().enumerate() {
        if ranges.iter().any(|r| r.contains(&(i as u32))) {
            continue;
        }
        assert!(i < before.len(), "instance {i} is new but no range has it");
        assert_eq!(
            bit_images(&[(0, vec![before[i]])]),
            bit_images(&[(0, vec![*inst])]),
            "instance {i} changed but no range has it"
        );
    }
}

#[test]
fn a_layer_with_no_change_since_a_version_has_no_changes() {
    let ui = ui(div().size_full().children(boxes(5)));
    let (_, version) = ui.layer_instances(0);
    assert_eq!(ui.layer_changes(0, version), Some(vec![]));
}

#[test]
fn a_version_newer_than_the_current_one_or_never_written_has_no_answer() {
    let mut ui = ui(div().size_full().children(boxes(5)));
    let (_, version) = ui.layer_instances(0);
    assert_eq!(ui.layer_changes(0, version + 1), None, "newer than the current version");
    assert_eq!(ui.layer_changes(0, 0), None, "a buffer that was never written");
    let second = ui.children(ui.root())[2];
    ui.set_bg(second, rgb(0x00ff00));
    ui.prepare();
    assert_eq!(ui.layer_changes(0, 0), None, "still none after changes");
}

#[test]
#[allow(clippy::single_range_in_vec_init)]
fn a_patch_logs_only_the_instances_of_its_node() {
    let a = Slot::default();
    let mut ui =
        ui(div().size_full().flex_col().children(boxes(20)).child(div().w(10.).h(10.).bg(rgb(0x000000)).slot(&a)));
    let target = a.get().unwrap();
    let (before, since) = (ui.layer_instances(0).0.to_vec(), ui.layer_instances(0).1);
    ui.set_bg(target, rgb(0x123456));
    ui.prepare();
    assert_eq!(ui.stats().patches, 1);
    let node = ui.resolve(target).unwrap();
    let (_, layer, start, len) = drawn_ranges(&ui).into_iter().find(|r| r.0 == node).unwrap();
    assert_eq!(layer, 0);
    assert_eq!(ui.layer_changes(0, since), Some(vec![start..start + len]));
    assert_changes_explain(&before, since, &ui, 0);
}

#[test]
#[allow(clippy::single_range_in_vec_init)]
fn a_partial_encode_logs_what_it_wrote_and_not_what_stayed_in_place() {
    let a = Slot::default();
    let mut ui = ui(div()
        .size_full()
        .flex_col()
        .children(boxes(3))
        .child(div().h(2.).bg(rgb(0x00ff00)).slot(&a))
        .children(boxes(10)));
    let (before, since) = (ui.layer_instances(0).0.to_vec(), ui.layer_instances(0).1);
    let shadow = Shadow::new(Color::BLACK.opacity(0.3), point(2., 3.), 4., 0.);
    ui.set_paint(a.get().unwrap(), move |p| p.shadows = shadow.into());
    ui.prepare();
    assert!(ui.stats().instances_copied > 0, "the children before it were copied, not emitted");
    let now = ui.layer_instances(0).0.len() as u32;
    assert_eq!(ui.layer_changes(0, since), Some(vec![3..now]), "the first three stayed in place");
    assert_changes_explain(&before, since, &ui, 0);
}

#[test]
fn a_partial_encode_that_moves_every_later_instance_logs_them_all() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().flex_col().child(div().h(2.).bg(rgb(0x010101)).slot(&a)).children(boxes(10)));
    let (before, since) = (ui.layer_instances(0).0.to_vec(), ui.layer_instances(0).1);
    let shadow = Shadow::new(Color::BLACK.opacity(0.3), point(2., 3.), 4., 0.);
    ui.set_paint(a.get().unwrap(), move |p| p.shadows = shadow.into());
    ui.prepare();
    assert_changes_explain(&before, since, &ui, 0);
    let written: u32 = ui.layer_changes(0, since).unwrap().iter().map(|r| r.end - r.start).sum();
    assert_eq!(written as usize, ui.layer_instances(0).0.len(), "each box moved one index on");
}

#[test]
fn a_whole_encode_gives_no_answer_for_any_older_version() {
    let mut ui = ui(div().size_full().flex_col().children(boxes(8)));
    let (_, since) = ui.layer_instances(0);
    let second = ui.children(ui.root())[1];
    ui.set_bg(second, rgb(0x00ff00));
    ui.prepare();
    ui.invalidate_all_layout();
    ui.layers[0].mark_whole();
    ui.prepare();
    let (_, now) = ui.layer_instances(0);
    assert_eq!(ui.layer_changes(0, since), None);
    assert_eq!(ui.layer_changes(0, now), Some(vec![]));
}

#[test]
fn a_reused_layer_slot_gives_no_answer_for_the_versions_of_its_earlier_life() {
    let slot = Slot::default();
    let holder = div().size_full();
    let mut ui =
        ui(div().size_full().child(holder.child(div().layer().slot(&slot).child(div().h(2.).bg(rgb(0x111111))))));
    let first = (1..ui.layer_slots() as u32).find(|&l| ui.layer_live(l)).unwrap();
    let old_version = ui.layer_instances(first).1;
    ui.remove(slot.get().unwrap());
    ui.prepare();
    let parent = ui.children(ui.root())[0];
    ui.append(parent, div().layer().child(div().h(2.).bg(rgb(0x222222))));
    ui.prepare();
    assert_eq!(first, (1..ui.layer_slots() as u32).find(|&l| ui.layer_live(l)).unwrap(), "the slot is reused");
    assert_eq!(ui.layer_changes(first, old_version), None);
}

#[test]
fn the_log_of_a_layer_is_bounded_however_many_patches_happen_without_a_draw() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(div().w(10.).h(10.).bg(rgb(0x000000)).slot(&a)));
    let target = a.get().unwrap();
    let since = ui.layer_instances(0).1;
    for step in 0..2 * crate::changes::MAX_ENTRIES as u32 {
        ui.set_bg(target, rgb(step + 1));
        ui.prepare();
    }
    assert_eq!(ui.layers[0].changes.log.len(), crate::changes::MAX_ENTRIES);
    assert_eq!(ui.layer_changes(0, since), None, "the oldest version is forgotten");
    let now = ui.layer_instances(0).1;
    assert_eq!(ui.layer_changes(0, now - 1).unwrap().len(), 1);
}

/// A column of `count` rows, each a label and a value, the way a long list is built.
fn list_of_rows(count: usize) -> Ui {
    let rows: Vec<El> = (0..count)
        .map(|i| div().flex_row().child(text(format!("row {i}"))).child(div().w(40.).child(text("value"))))
        .collect();
    ui(div().size_full().flex_col().children(rows))
}

#[test]
fn a_style_of_one_row_encodes_that_row_and_copies_the_rest() {
    let mut ui = list_of_rows(200);
    let row = ui.children(ui.root())[100];
    ui.set_style(row, |s| s.size.width = style::Dimension::Length(150.));
    ui.prepare();
    let stats = ui.stats();
    assert_eq!(stats.layers_encoded, 1);
    assert!(stats.instances_encoded < 20, "{stats:?}");
    assert_eq!(stats.instances_copied, 0, "{stats:?}");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn appending_and_removing_a_row_encodes_that_row_only() {
    let mut ui = list_of_rows(200);
    let page = ui.root();
    ui.append(page, div().flex_row().child(text("new")));
    ui.prepare();
    let stats = ui.stats();
    assert!(stats.instances_encoded < 20 && stats.instances_copied > 1000, "append: {stats:?}");
    let last = *ui.children(page).last().unwrap();
    ui.remove(last);
    ui.prepare();
    let stats = ui.stats();
    assert!(stats.instances_encoded < 20 && stats.instances_copied > 1000, "remove: {stats:?}");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn inserting_and_clearing_children_keeps_the_frame_of_a_full_rebuild() {
    let mut ui = list_of_rows(50);
    let page = ui.root();
    ui.insert(page, 10, div().flex_row().child(text("in front")).child(div().size(8.).bg(rgb(0x123456))));
    assert_frames_match_a_full_rebuild(&mut ui);
    let row = ui.children(page)[20];
    ui.clear_children(row);
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_row_hidden_and_shown_again_is_drawn_like_a_full_rebuild() {
    let mut ui = list_of_rows(50);
    let page = ui.root();
    let (a, b) = (ui.children(page)[3], ui.children(page)[30]);
    ui.set_style(a, |s| s.display = style::Display::None);
    assert_frames_match_a_full_rebuild(&mut ui);
    ui.set_style(page, |s| s.padding.top = style::LengthPercentage::Length(5.));
    assert_frames_match_a_full_rebuild(&mut ui);
    ui.set_style(a, |s| s.display = style::Display::Flex);
    ui.set_style(b, |s| s.size.width = style::Dimension::Length(90.));
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_row_that_moves_is_written_in_place_and_nothing_is_copied() {
    let mut ui = list_of_rows(200);
    let row = ui.children(ui.root())[180];
    ui.set_style(row, |s| s.margin.top = style::LengthPercentageAuto::Length(4.));
    ui.prepare();
    let stats = ui.stats();
    assert_eq!(stats.layers_encoded, 1, "{stats:?}");
    assert_eq!(stats.instances_copied, 0, "{stats:?}");
    assert!(stats.instances_encoded > 0, "the rows below the moved one are written again: {stats:?}");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_text_laid_out_again_with_the_same_glyph_count_is_written_in_place() {
    let mut ui = list_of_rows(200);
    let label = ui.children(ui.children(ui.root())[100])[0];
    // Wider letters at the same places: the same glyphs, and spaces where they were.
    let wider: String = ui.text(label).unwrap().chars().map(|c| if c == ' ' { ' ' } else { 'W' }).collect();
    ui.set_text(label, &wider);
    ui.prepare();
    let stats = ui.stats();
    assert_eq!(stats.instances_copied, 0, "{stats:?}");
    assert!(stats.instances_encoded < 40, "{stats:?}");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_change_in_the_number_of_instances_copies_the_rest_of_the_layer() {
    let mut ui = list_of_rows(200);
    let label = ui.children(ui.children(ui.root())[100])[0];
    ui.set_text(label, "a much longer label than before, with many more glyphs");
    ui.prepare();
    let stats = ui.stats();
    assert!(stats.instances_copied > 1000, "{stats:?}");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_copy_that_writes_the_same_instances_raises_no_version() {
    let mut ui = list_of_rows(50);
    let page = ui.root();
    // A node with a layer of its own is never copyable, so a change of its style copies the layer.
    let layered = ui.append(page, div().layer().w(20.).h(10.)).unwrap();
    ui.prepare();
    let before = ui.layer_instances(0).1;
    ui.set_style(layered, |s| s.align_self = Some(style::AlignItems::START));
    ui.prepare();
    let stats = ui.stats();
    assert_eq!(stats.layers_encoded, 1, "{stats:?}");
    assert!(stats.instances_copied > 0, "the rows are copied: {stats:?}");
    assert_eq!(ui.layer_instances(0).1, before, "the same instances in the same draw calls keep the version");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn an_outer_layer_with_a_higher_index_is_copied_while_the_inner_one_is_written_in_place() {
    // Frees layers 1 and 2, so the next layers take 2 for the outer one and 1 for the inner one.
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = ui(div().size_full().flex_col().child(div().layer().slot(&a)).child(div().layer().slot(&b)));
    ui.remove(a.get().unwrap());
    ui.remove(b.get().unwrap());
    ui.prepare();
    let (inner, label, outer) = (Slot::default(), Slot::default(), Slot::default());
    let outer_el = div()
        .layer()
        .flex_col()
        .slot(&outer)
        .child(div().layer().overflow_hidden().w(50.).slot(&inner).child(text("value").slot(&label)));
    ui.append(ui.root(), outer_el);
    ui.prepare();
    ui.set_text(label.get().unwrap(), "WWWWW");
    ui.set_style(inner.get().unwrap(), |s| s.size.width = style::Dimension::Length(60.));
    ui.append(outer.get().unwrap(), div().h(4.));
    ui.prepare();
    assert!(ui.stats().layers_encoded >= 2, "{:?}", ui.stats());
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_node_appended_after_a_dead_dirty_node_in_another_layer_is_drawn() {
    let (p, x, mid) = (Slot::default(), Slot::default(), Slot::default());
    let mut ui =
        ui(div()
            .size_full()
            .child(
                div().layer().w(50.).h(50.).child(
                    div().w(40.).h(40.).bg(rgb(0x0000ff)).child(div().slot(&p).absolute().child(div().slot(&x))),
                ),
            )
            .child(
                div()
                    .layer()
                    .w(50.)
                    .h(50.)
                    .child(div().w(50.).h(50.).child(div().w(40.).h(40.).slot(&mid).bg(rgb(0x888888)))),
            ));
    ui.prepare();
    ui.set_style(x.get().unwrap(), |s| s.flex_grow = 1.);
    ui.remove(p.get().unwrap());
    ui.append(mid.get().unwrap(), div().w(20.).h(10.).bg(rgb(0xff0000)).absolute());
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_node_that_is_dirty_twice_counts_once() {
    let long = "a".repeat(400);
    let mut ui =
        ui(div().size_full().flex_col().children((0..200).map(|_| div().w(500.).child(text(long.clone()).w(400.)))));
    ui.prepare();
    for &b in &ui.children(ui.root())[..20] {
        ui.set_style(b, |s| s.size.width = style::Dimension::Length(510.));
        ui.set_style(b, |s| s.align_self = Some(style::AlignItems::START));
    }
    ui.prepare();
    assert_eq!(ui.stats().instances_copied, 0, "{:?}", ui.stats());
    assert!(!ui.in_place_job.frames.is_empty(), "a tenth of the layer changed, so it is written in place");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_moved_row_with_a_dirty_cell_is_counted_with_its_subtree() {
    let first = Slot::default();
    let row = |i: u32| div().h(20.).children((0..12).map(move |k| div().w(8.).h(8.).bg(rgb(0x200000 + i + k))));
    let mut ui = ui(div().size_full().child(div().flex_col().child(row(0).slot(&first)).children((1..200).map(row))));
    ui.prepare();
    ui.set_style(first.get().unwrap(), |s| s.size.height = style::Dimension::Length(22.));
    for r in ui.children(ui.children(ui.root())[0]).to_vec() {
        let c = ui.children(r)[0];
        ui.set_style(c, |s| s.size.width = style::Dimension::Length(9.));
    }
    assert_frames_match_a_full_rebuild(&mut ui);
    assert!(ui.in_place_job.frames.is_empty(), "every row moved with its cells, so the layer is walked");
}

#[test]
fn a_layer_that_is_mostly_dirty_is_walked_and_a_mostly_clean_one_is_written_in_place() {
    let leaf = Slot::default();
    let mut nested = ui(div().size_full().child(
        (0..100).fold(div().flex_col().child(div().w(10.).h(10.).bg(rgb(0xff0000)).slot(&leaf)), |inner, _| {
            div().flex_col().bg(rgb(0x303030)).child(inner)
        }),
    ));
    nested.prepare();
    nested.set_style(leaf.get().unwrap(), |s| s.size.height = style::Dimension::Length(12.));
    assert_frames_match_a_full_rebuild(&mut nested);
    assert!(nested.in_place_job.frames.is_empty(), "every box moved, so the layer is walked");

    let cell = Slot::default();
    let rows = (0..1000).map(|i| div().h(10.).child(div().w(20.).h(10.).bg(rgb(0x100000 + i))));
    let mut big = ui(div()
        .size_full()
        .child(div().flex_col().children(rows).child(div().w(20.).h(10.).bg(rgb(0x00ff00)).slot(&cell))));
    big.prepare();
    big.set_style(cell.get().unwrap(), |s| s.size.width = style::Dimension::Length(30.));
    assert_frames_match_a_full_rebuild(&mut big);
    assert!(!big.in_place_job.frames.is_empty(), "one cell changed, so it is written in place");

    let first = Slot::default();
    let row = |i: u32| {
        div().h(20.).bg(rgb(0x100000 + i)).children((0..12).map(move |k| div().w(8.).h(8.).bg(rgb(0x200000 + i + k))))
    };
    let mut moved =
        ui(div().size_full().child(div().flex_col().child(row(0).slot(&first)).children((1..200).map(row))));
    moved.prepare();
    moved.set_style(first.get().unwrap(), |s| s.size.height = style::Dimension::Length(22.));
    assert_frames_match_a_full_rebuild(&mut moved);
    assert!(
        moved.in_place_job.frames.is_empty(),
        "every row below the first moved, and they hold most of the instances, so the layer is walked"
    );
}

#[path = "props.rs"]
mod props;

/// A row of texts with styles of their own: plain, rich, cut to one line and with a line limit. Every third row is
/// in a layer of its own.
fn reuse_row(i: usize) -> El {
    let cells = (0..4).map(|k| {
        let t = format!("{i}-{k} {}", "x".repeat((i * 7 + k) % 13));
        let cell = div().w(60.).px(2.);
        match (i + k) % 4 {
            0 => cell.child(text(t).text_size(12.).text_color(rgb(0x112233))),
            1 => cell.child(rich_text([span(t).font_weight(FONT_BOLD), span("!").text_color(rgb(0x00ff00))])),
            2 => cell.overflow_hidden().whitespace_nowrap().child(t),
            _ => cell.child(text(t).line_clamp(1).text_color(rgb(0xff0000))),
        }
    });
    let row = div().flex_row().h(20.).children(cells.collect::<Vec<_>>());
    if i.is_multiple_of(3) { row.layer() } else { row }
}

/// The instances of every live layer, sorted, so that pages whose layers sit in other slots compare.
fn sorted_instances(ui: &Ui) -> Vec<String> {
    let mut all: Vec<String> = instances(ui).into_iter().flat_map(|(_, l)| l).map(|i| format!("{i:?}")).collect();
    all.sort();
    all
}

#[test]
fn texts_mounted_into_what_removed_ones_left_draw_as_on_a_new_page() {
    let body = Slot::default();
    let page = || div().size_full().flex_col();
    let mut ui = ui(page().slot(&body));
    let body = body.get().unwrap();
    let mut rng = Rng(5);
    let mut live: Vec<(usize, NodeId)> = Vec::new();
    for _ in 0..80 {
        if !live.is_empty() && rng.below(3) > 0 {
            let (_, id) = live.remove(rng.below(live.len()));
            ui.remove(id);
        }
        let i = rng.below(1000);
        let at = rng.below(live.len() + 1);
        live.insert(at, (i, ui.insert(body, at, reuse_row(i)).unwrap()));
        ui.prepare();
    }
    let fresh = crate::tests::ui(page().children(live.iter().map(|&(i, _)| reuse_row(i)).collect::<Vec<_>>()));
    assert_eq!(sorted_instances(&ui), sorted_instances(&fresh));
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn a_new_layer_is_encoded_into_the_list_of_a_layer_freed_before_the_frame() {
    let page = |count| div().layer().flex_col().children(boxes(count));
    let mut ui = ui(div().size_full());
    let root = ui.root();
    let list = |ui: &Ui, page: NodeId| {
        let layer = &ui.layers[ui.nodes[page.idx as usize].own_layer as usize];
        (layer.instances.as_ptr(), layer.instances.len(), layer.instances.capacity())
    };
    let first = ui.append(root, page(1000)).unwrap();
    ui.prepare();
    let (place, _, room) = list(&ui, first);

    ui.remove(first);
    let as_large = ui.append(root, page(900)).unwrap();
    ui.prepare();
    assert_eq!(list(&ui, as_large), (place, 900, room), "a page about as large takes the list");
    assert_eq!(ui.freed_instances.capacity(), 0);
    assert_frames_match_a_full_rebuild(&mut ui);

    ui.remove(as_large);
    let (small, second) = (ui.append(root, page(300)).unwrap(), ui.append(root, page(800)).unwrap());
    ui.prepare();
    let (_, len, room_of_small) = list(&ui, small);
    assert_eq!((len, room_of_small), (300, 300), "a smaller page leaves the list to the next one");
    assert_eq!(list(&ui, second), (place, 800, room));
    assert_frames_match_a_full_rebuild(&mut ui);

    ui.remove(second);
    assert!(ui.freed_instances.capacity() >= room);
    ui.prepare();
    assert_eq!(ui.freed_instances.capacity(), 0, "a frame that needs no list drops it");
    assert_frames_match_a_full_rebuild(&mut ui);
}

#[test]
fn what_removed_nodes_leave_for_new_ones_is_bounded() {
    let body = Slot::default();
    let mut ui = ui(div().size_full().flex_col().slot(&body));
    let body = body.get().unwrap();
    let rows: Vec<NodeId> = (0..300).map(|i| ui.append(body, reuse_row(i)).unwrap()).collect();
    ui.prepare();
    for row in rows {
        ui.remove(row);
    }
    assert_eq!(ui.spare_texts.len(), crate::tree::SPARE_TEXTS);
    assert_eq!(ui.spare_styles.len(), crate::tree::SPARE_TEXTS);
    assert_eq!(ui.kept_layers, crate::tree::KEPT_LAYERS);
    assert!(ui.spare_texts.iter().all(|t| t.run.is_none() && t.cut.is_none() && t.text.capacity() == 0));
}
