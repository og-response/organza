use crate::text::FakeText;
use crate::*;

fn ui(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
    ui.prepare();
    ui
}

fn instances(ui: &Ui) -> Vec<(u32, Vec<Instance>)> {
    (0..ui.layer_slots() as u32)
        .filter(|&l| ui.layers[l as usize].live)
        .map(|l| (l, ui.layer_instances(l).0.to_vec()))
        .collect()
}

#[test]
fn row_with_flex_child_fills_the_rest() {
    let (a, b) = (Slot::default(), Slot::default());
    let ui = ui(div()
        .size_full()
        .flex()
        .child(div().w(100.).h(20.).slot(&a))
        .child(div().flex_1().h(20.).slot(&b)));
    assert_eq!(ui.bounds(a.get().unwrap()), Some(Rect::new(0., 0., 100., 20.)));
    assert_eq!(ui.bounds(b.get().unwrap()), Some(Rect::new(100., 0., 700., 20.)));
}

#[test]
fn paint_change_patches_without_layout_or_encoding() {
    let a = Slot::default();
    let mut ui = ui(div().size_full().child(div().h(20.).bg(rgb(0xff0000)).slot(&a)).child(div().h(20.).bg(rgb(0x00ff00))));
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
    let mut ui = ui(div().size_full().flex().flex_col().child(div().flex_1().min_h_0().overflow_y_scroll().slot(&s).children(rows)));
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
    let mut ui = ui(div()
        .size_full()
        .child(div().h(20.))
        .child(div().h(20.).bg(rgb(0x111111)).hover_bg(rgb(0x222222)).slot(&a).on_click(move |_, _| c.set(c.get() + 1))));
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

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn random_el(rng: &mut Rng, depth: u32) -> El {
    let mut el = div();
    el = match rng.below(4) {
        0 => el.flex(),
        1 => el.flex_col(),
        2 => el.flex().flex_wrap(),
        _ => el,
    };
    if rng.below(3) == 0 {
        el = el.w(10. + rng.below(200) as f32);
    }
    if rng.below(3) == 0 {
        el = el.h(5. + rng.below(60) as f32);
    }
    if rng.below(4) == 0 {
        el = el.flex_1();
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
    if depth > 0 && rng.below(6) == 0 {
        el = el.overflow_y_scroll().h(80.);
    }
    if depth > 0 && rng.below(8) == 0 {
        el = el.layer();
    }
    let kids = if depth == 0 { 0 } else { rng.below(5) };
    for _ in 0..kids {
        el = el.child(random_el(rng, depth - 1));
    }
    if rng.below(3) == 0 {
        let words = ["alpha", "be", "gamma delta", "7.25", "x"];
        el = el.child(text(words[rng.below(words.len())]));
    }
    el
}

fn all_nodes(ui: &Ui) -> Vec<NodeId> {
    let mut out = vec![ui.root()];
    let mut i = 0;
    while i < out.len() {
        out.extend(ui.children(out[i]));
        i += 1;
    }
    out
}

/// Incremental layout, patches and partial encoding must leave exactly what
/// laying out and encoding everything from scratch gives.
#[test]
fn incremental_frames_match_a_full_rebuild() {
    for seed in 1..=60u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut ui = ui(div().size_full().flex_col().child(random_el(&mut rng, 4)));
        for step in 0..40 {
            let nodes = all_nodes(&ui);
            let n = nodes[rng.below(nodes.len())];
            let op = rng.below(9);
            match op {
                0 => ui.set_bg(n, rgb(rng.next() as u32 & 0xffffff)),
                1 => ui.set_opacity(n, (rng.below(10) as f32) / 10.),
                2 => ui.set_style(n, |s| s.size.width = taffy::Dimension::length(rng.below(300) as f32)),
                3 => ui.set_text(n, ["a", "bb", "cc", "gamma delta", "7.50"][rng.below(5)]),
                4 => {
                    let el = random_el(&mut rng, 2);
                    ui.append(n, el);
                }
                5 if n != ui.root() => ui.remove(n),
                6 => {
                    let y = rng.below(300) as f32;
                    ui.scroll_to(n, y);
                }
                7 => {
                    let p = point(rng.below(800) as f32, rng.below(600) as f32);
                    ui.dispatch(Event::MouseMove { pos: p });
                }
                _ => ui.set_style(n, |s| s.padding.left = taffy::LengthPercentage::length(rng.below(10) as f32)),
            }
            if rng.below(3) == 0 {
                continue;
            }
            ui.prepare();
            let incremental = instances(&ui);
            let plan = ui.plan().to_vec();
            ui.invalidate_all_layout();
            for l in 0..ui.layers.len() {
                if ui.layers[l].live {
                    ui.layers[l].needs_encode = true;
                }
            }
            ui.prepare();
            let full = instances(&ui);
            if incremental != full {
                for ((la, a), (_, b)) in incremental.iter().zip(&full) {
                    if a != b {
                        let first = a.iter().zip(b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
                        panic!(
                            "seed {seed} step {step} op {op}: layer {la} differs at {first} (len {} vs {})\n  inc  {:?}\n  full {:?}",
                            a.len(), b.len(), a.get(first), b.get(first)
                        );
                    }
                }
                panic!("seed {seed} step {step}: layer sets differ");
            }
            assert_eq!(plan, ui.plan(), "seed {seed} step {step}: plan differs");
        }
    }
}
