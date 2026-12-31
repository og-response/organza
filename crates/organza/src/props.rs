//! Properties: each test states a rule that held after a bug was fixed and
//! checks it on random input. One generator, `world`, builds a random page
//! with `random_el`; `churn` changes it at random; the properties read it.

use super::*;

const SEEDS: u64 = 30;
const STEPS: usize = 25;

struct World {
    ui: Ui,
    rng: Rng,
    /// A scroll box with rows, so that scroll offsets meet shrinking content.
    scroller: NodeId,
}

fn world(seed: u64) -> World {
    let mut rng = Rng(seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1);
    let slot = Slot::default();
    let rows =
        (0..30).map(|i| div().h(20. + (i % 4) as f32 * 15.).bg(rgb(0x336699)).child(text("row"))).collect::<Vec<_>>();
    let page = div()
        .size_full()
        .flex_col()
        .child(div().w(200.).h(120.).overflow_scroll().slot(&slot).children(rows))
        .child(random_el(&mut rng, 4));
    let ui = ui(page);
    World { ui, rng, scroller: slot.get().unwrap() }
}

impl World {
    fn node(&mut self) -> NodeId {
        let mut nodes = all_nodes(&self.ui);
        if self.rng.below(3) == 0 {
            nodes = vec![self.scroller];
            nodes.extend(self.ui.children(self.scroller));
        }
        nodes[self.rng.below(nodes.len())]
    }

    fn point(&mut self) -> Point {
        point(self.rng.below(800) as f32, self.rng.below(600) as f32)
    }

    /// One random change, then a frame.
    fn churn(&mut self) {
        let n = self.node();
        let not_root = n != self.ui.root();
        match self.rng.below(13) {
            0 => {
                let w = self.rng.below(300) as f32;
                self.ui.set_style(n, |s| s.size.width = style::Dimension::Length(w));
            }
            1 => {
                let h = self.rng.below(200) as f32;
                self.ui.set_style(n, |s| s.size.height = style::Dimension::Length(h));
            }
            2 if not_root => self.ui.set_style(n, |s| {
                s.display = if s.display == style::Display::None { style::Display::Flex } else { style::Display::None }
            }),
            3 => {
                let el = random_el(&mut self.rng, 2);
                self.ui.append(n, el);
            }
            4 if not_root => self.ui.remove(n),
            5 => {
                let t = same_length_text(&mut self.rng, 3);
                self.ui.set_text(n, &t);
            }
            6 => {
                let y = self.rng.below(400) as f32;
                self.ui.scroll_to(n, y);
            }
            7 => {
                let (pos, delta) =
                    (self.point(), point(self.rng.below(160) as f32 - 80., self.rng.below(160) as f32 - 80.));
                self.ui.dispatch(Event::Scroll { pos, delta });
            }
            8 => {
                let pos = self.point();
                self.ui.dispatch(Event::MouseMove { pos });
            }
            9 => self.ui.focus(n),
            10 => self.ui.set_bg(n, rgb(self.rng.next() as u32 & 0xffffff)),
            11 => {
                let now = self.ui.now + Duration::from_millis(self.rng.below(200) as u64);
                self.ui.advance_to(now);
            }
            _ => {
                let pos = self.point();
                self.ui.dispatch(Event::MouseDown { pos });
                self.ui.dispatch(Event::MouseUp { pos });
            }
        }
        self.ui.prepare();
    }
}

/// Runs `check` after every step of every seed.
fn each_step(mut check: impl FnMut(&mut World, u64)) {
    for seed in 1..=SEEDS {
        let mut w = world(seed);
        for _ in 0..STEPS {
            w.churn();
            check(&mut w, seed);
        }
    }
}

#[allow(dead_code)]
fn first_color(ui: &Ui, id: NodeId) -> u32 {
    let n = ui.resolve(id).unwrap() as usize;
    let node = &ui.nodes[n];
    ui.layer_instances(node.layer).0[node.inst_start as usize].color
}

// 995c955: a scroll offset stayed past the end of shorter content. 65aeb3d: a
// wheel or `scroll_to` with a number that is not finite broke the offset.
#[test]
fn a_scroll_offset_stays_inside_its_content_whatever_changes_and_whatever_number_comes() {
    each_step(|w, seed| {
        let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30][w.rng.below(4)];
        let n = w.node();
        match w.rng.below(3) {
            0 => w.ui.scroll_to(n, bad),
            1 => {
                let pos = w.point();
                let (pointer, offset) = (w.ui.pointer(), w.ui.scroll_y(w.scroller));
                let reacted = w.ui.dispatch(Event::Scroll { pos, delta: point(bad, 1.) });
                if !bad.is_finite() {
                    assert!(!reacted, "seed {seed}");
                    assert_eq!((pointer, offset), (w.ui.pointer(), w.ui.scroll_y(w.scroller)), "seed {seed}");
                }
            }
            _ => {}
        }
        w.ui.prepare();
        for n in all_nodes(&w.ui) {
            if let (Some(max), Some(y)) = (w.ui.max_scroll(n), w.ui.scroll_y(n)) {
                assert!(y.is_finite() && y >= -0.01 && y <= max + 0.01, "seed {seed}: offset {y} of {max}");
            }
        }
    });
}

// 995c955: the hover stayed on a node that had moved, gone or hidden under a still pointer.
#[test]
fn a_frame_leaves_the_hover_where_a_fresh_move_to_the_same_point_puts_it() {
    each_step(|w, seed| {
        let Some(p) = w.ui.pointer() else { return };
        let (hovered, cursor) = (w.ui.hovered(), w.ui.cursor());
        w.ui.dispatch(Event::MouseMove { pos: p });
        w.ui.prepare();
        assert_eq!((hovered, cursor), (w.ui.hovered(), w.ui.cursor()), "seed {seed}");
    });
}

// 995c955: `hidden()` followed by a flex setter showed the node again.
#[test]
fn a_hidden_node_stays_hidden_whatever_flex_setters_come_after_it() {
    let setters: [fn(El) -> El; 13] = [
        |e| e.flex(),
        |e| e.flex_col(),
        |e| e.flex_row(),
        |e| e.flex_wrap(),
        |e| e.items_center(),
        |e| e.items_start(),
        |e| e.items_end(),
        |e| e.items_baseline(),
        |e| e.justify_center(),
        |e| e.justify_end(),
        |e| e.justify_between(),
        |e| e.gap(3.),
        |e| e.gap_x(2.),
    ];
    let mut rng = Rng(7);
    for _ in 0..200 {
        let (mut el, at) = (div(), rng.below(6));
        for i in 0..6 {
            if i == at {
                el = el.hidden();
            }
            el = setters[rng.below(setters.len())](el);
        }
        let s = Slot::default();
        let ui = ui(div().size_full().child(el.slot(&s)));
        assert_eq!(ui.style(s.get().unwrap()).unwrap().display, style::Display::None);
    }
}

fn keys_at(px: f32, scale: f32) -> Vec<GlyphKey> {
    let keys = Rc::new(std::cell::RefCell::new(Vec::new()));
    let backend = KeyLog { inner: FakeText::default(), keys: keys.clone() };
    let mut ui = Ui::new(Box::new(backend), size(800., 600.), scale, div().size_full().child(text("ab").text_size(px)));
    ui.prepare();
    keys.take()
}

// 65aeb3d: a size that is not a usable number made non-finite instances. 89ae148: sizes
// are rounded to 1/16 px in the key. a6d1784: the key holds the logical size and the scale.
#[test]
fn a_text_size_draws_glyphs_keyed_by_its_sixteenth_and_the_scale_or_draws_nothing() {
    let mut rng = Rng(11);
    for i in 0..300 {
        let px = match i % 6 {
            0 => [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0., -3., 1e10, 4097.][rng.below(7)],
            1 => rng.below(100) as f32 / 1000.,
            _ => rng.below(60_000) as f32 / 1000.,
        };
        let scale = [1., 2., 3.][rng.below(3)];
        let keys = keys_at(px, scale);
        let rounded = (px / 16f32.recip()).round() / 16.;
        if px.is_finite() && rounded > 0. && rounded <= 4096. {
            assert_eq!(keys.len(), 2, "size {px}");
            assert!(
                keys.iter().all(|k| f32::from_bits(k.size_bits) == rounded && f32::from_bits(k.scale_bits) == scale),
                "size {px}: {keys:?}"
            );
        } else {
            assert!(keys.is_empty(), "size {px} drew {keys:?}");
        }
    }
}

// 65aeb3d, 89ae148: an image whose pixels do not match its size, or whose side is over the limit, is refused.
#[test]
fn an_image_is_made_exactly_when_its_pixels_match_its_size_and_its_sides_are_small() {
    let mut rng = Rng(5);
    for _ in 0..500 {
        let (w, h) = (rng.below(20) as u32, rng.below(20) as u32);
        let len = 4 * (w * h) as usize + [0, 0, 0, 1, 4, 3][rng.below(6)];
        let ok = Image::new(w, h, vec![0u8; len]).is_some();
        assert_eq!(ok, len == 4 * (w * h) as usize, "{w}x{h} with {len} bytes");
    }
    for side in [16383u32, 16384, 16385, 20000] {
        assert_eq!(Image::new(side, 1, vec![0u8; 4 * side as usize]).is_some(), side <= 16384, "side {side}");
        assert_eq!(Image::new(1, side, vec![0u8; 4 * side as usize]).is_some(), side <= 16384, "side {side}");
    }
    assert!(Image::new(u32::MAX, u32::MAX, vec![0u8; 4]).is_none());
}

// 65aeb3d: a dash and gap that sum to nothing, to NaN or to too many dashes looped for ever or drew millions.
#[test]
fn a_dashed_line_draws_one_solid_line_or_a_bounded_run_of_dashes() {
    let mut rng = Rng(3);
    for _ in 0..300 {
        let pick = |rng: &mut Rng| [f32::NAN, 0., -1., 0.001, 1., 5., 40.][rng.below(7)];
        let (dash, gap, len) = (pick(&mut rng), pick(&mut rng), 1. + rng.below(2000) as f32);
        let mut out = Vec::new();
        let mut c = crate::canvas::Canvas {
            size: Size { w: 0., h: 0. },
            origin: Point::default(),
            clip: NO_CLIP,
            alpha: 1.,
            out: &mut out,
        };
        c.dashed_line(point(0., 0.), point(len, 0.), 1., dash, gap, Color::BLACK);
        let shapes = out.len();
        let period = dash + gap;
        if period.is_nan() || period <= 0. || (len / period).ceil() > 4096. {
            assert_eq!(shapes, 1, "dash {dash} gap {gap} len {len}");
        } else {
            assert!(shapes <= 4096, "dash {dash} gap {gap} len {len}: {shapes}");
        }
    }
}

// 65aeb3d: a root with a layer or a scroll was wrapped, and `root()` named the wrapper.
#[test]
fn the_root_is_the_node_the_app_gave_whether_it_has_a_layer_or_scrolls() {
    let mut rng = Rng(21);
    for _ in 0..40 {
        let (layer, scroll) = (rng.below(2) == 0, rng.below(2) == 0);
        let (h, content) = (50. + rng.below(150) as f32, 30. + rng.below(400) as f32);
        let slot = Slot::default();
        let mut root = div().h(h).w(100.);
        root = if layer { root.layer() } else { root };
        root = if scroll { root.overflow_y_scroll() } else { root };
        let mut u = Ui::new(
            Box::new(FakeText::default()),
            size(800., 600.),
            1.,
            root.slot(&slot).child(div().w(10.).h(content).bg(rgb(0x00ff00))),
        );
        u.prepare();
        assert_eq!(u.root(), slot.get().unwrap());
        assert!(
            u.plan().iter().any(|d| u
                .layer_instances(d.layer)
                .0
                .iter()
                .any(|i| i.color == rgb(0x00ff00).pack_premul())),
            "the child is drawn"
        );
        if scroll {
            let max = (content - h).max(0.);
            assert_eq!(u.max_scroll(u.root()), Some(max));
            u.dispatch(Event::Scroll { pos: point(5., 5.), delta: point(0., 30.) });
            assert_eq!(u.scroll_y(u.root()), Some(30f32.min(max)));
        }
    }
}

/// A 60 by 40 card with a colour for each state, at (10, 10) of an 800 by 600 page.
fn card(bg: Color, radius: f32, slot: &Slot) -> El {
    div().size_full().child(
        div()
            .absolute()
            .left(10.)
            .top(10.)
            .w(60.)
            .h(40.)
            .bg(bg)
            .rounded(radius)
            .hover_bg(rgb(0x112233))
            .active_bg(rgb(0x223344))
            .focusable()
            .focus_bg(rgb(0x334455))
            .slot(slot),
    )
}

fn enter_state(ui: &mut Ui, id: NodeId, state: usize) {
    match state {
        0 => drop(ui.dispatch(Event::MouseMove { pos: point(20., 20.) })),
        1 => drop(ui.dispatch(Event::MouseDown { pos: point(20., 20.) })),
        _ => ui.focus_visible(id),
    }
    ui.prepare();
}

// 95152e5: a hovered, pressed or focused node kept the base paint it had when it
// entered the state, and showed the old background or radius after the base changed.
#[test]
fn a_node_in_a_state_shows_what_a_fresh_node_with_the_new_base_shows() {
    let mut rng = Rng(9);
    for i in 0..60 {
        let (state, old, new) = (i % 3, rgb(rng.next() as u32 & 0xffffff), rgb(rng.next() as u32 & 0xffffff));
        let (r_old, r_new) = (rng.below(20) as f32, rng.below(20) as f32);
        let how = rng.below(2);
        let s = Slot::default();
        let mut changed = ui(card(old, r_old, &s));
        let id = s.get().unwrap();
        enter_state(&mut changed, id, state);
        if how == 0 {
            changed.set_paint(id, |p| {
                p.bg = new;
                p.radius = Corners::all(r_new);
            });
        } else {
            changed.set_bg(id, new);
            changed.set_paint(id, |p| p.radius = Corners::all(r_new));
        }
        changed.prepare();
        let t = Slot::default();
        let mut fresh = ui(card(new, r_new, &t));
        enter_state(&mut fresh, t.get().unwrap(), state);
        assert_eq!(instances(&changed), instances(&fresh), "state {state}, change {how}");
    }
}

/// A card at a random place with a random transform, and a child in it.
fn moved_card(rng: &mut Rng, scale: f32) -> (Ui, NodeId, NodeId, Rect) {
    let (x, y, w, h) = (
        50. + rng.below(300) as f32,
        50. + rng.below(200) as f32,
        40. + rng.below(120) as f32,
        30. + rng.below(100) as f32,
    );
    let (dx, dy) = (rng.below(81) as f32 - 40., rng.below(81) as f32 - 40.);
    let (outer, inner) = (Slot::default(), Slot::default());
    let card = div()
        .absolute()
        .left(x)
        .top(y)
        .w(w)
        .h(h)
        .bg(rgb(0x123456))
        .scale(scale)
        .translate(dx, dy)
        .slot(&outer)
        .child(div().size_full().bg(rgb(0x654321)).slot(&inner));
    let drawn =
        Rect::new(x + w / 2. + (-w / 2.) * scale + dx, y + h / 2. + (-h / 2.) * scale + dy, w * scale, h * scale);
    (ui(div().size_full().child(card)), outer.get().unwrap(), inner.get().unwrap(), drawn)
}

// f8dd588: a click landed where the node's box is laid out, not where it is drawn. 887bdd5, 7ebdb0d:
// a scale that is zero, negative, NaN or infinite was hit and drew its subtree.
#[test]
fn a_press_lands_where_the_node_is_drawn_and_a_node_that_cannot_be_drawn_is_never_hit_or_drawn() {
    let mut rng = Rng(13);
    for _ in 0..60 {
        let scale = [0.3, 0.5, 1., 1.7, 2.5][rng.below(5)];
        let (u, outer, inner, drawn) = moved_card(&mut rng, scale);
        for _ in 0..30 {
            let p = point(rng.below(800) as f32 + 0.37, rng.below(600) as f32 + 0.61);
            assert_eq!(u.hit_test(p) == Some(inner), drawn.contains(p), "scale {scale} point {p:?} drawn {drawn:?}");
        }
        assert_eq!(u.hit_test(drawn.center()), Some(inner));
        let _ = outer;
    }
    for scale in [0., -1., f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let (u, outer, inner, _) = moved_card(&mut rng, scale);
        for _ in 0..60 {
            let p = point(rng.below(800) as f32, rng.below(600) as f32);
            assert!(u.hit_test(p) != Some(outer) && u.hit_test(p) != Some(inner), "scale {scale} point {p:?}");
        }
        let drawn_colours: Vec<u32> = u
            .plan()
            .iter()
            .flat_map(|d| {
                u.layer_instances(d.layer).0[d.start as usize..(d.start + d.len) as usize].iter().map(|i| i.color)
            })
            .collect();
        assert!(
            !drawn_colours.contains(&rgb(0x123456).pack_premul())
                && !drawn_colours.contains(&rgb(0x654321).pack_premul()),
            "scale {scale} drew its subtree"
        );
    }
}

// f8dd588: a second handler of a kind replaced the first. Each runs in order, and
// a click handler that removes its node ends the chain; a key handler that returns true does.
#[test]
fn handlers_of_one_kind_run_in_the_order_added_until_the_chain_ends() {
    let mut rng = Rng(17);
    for _ in 0..80 {
        let count = 1 + rng.below(5);
        let ends: Vec<bool> = (0..count).map(|_| rng.below(3) == 0).collect();
        let (log, keys) = (Rc::new(std::cell::RefCell::new(Vec::new())), Rc::new(std::cell::RefCell::new(Vec::new())));
        let mut node = div().absolute().left(10.).top(10.).w(40.).h(40.).focusable();
        for (i, &end) in ends.iter().enumerate() {
            let (log, keys) = (log.clone(), keys.clone());
            node = node.on_click(move |ui, id| {
                log.borrow_mut().push(i);
                if end {
                    ui.remove(id);
                }
            });
            node = node.on_key(move |_, _, _| {
                keys.borrow_mut().push(i);
                end
            });
        }
        let s = Slot::default();
        let mut u = ui(div().size_full().child(node.slot(&s)));
        let id = s.get().unwrap();
        u.focus(id);
        u.key(&Key { name: "x".into(), ..Default::default() });
        u.dispatch(Event::MouseDown { pos: point(20., 20.) });
        u.dispatch(Event::MouseUp { pos: point(20., 20.) });
        let upto = ends.iter().position(|&e| e).map_or(count, |p| p + 1);
        assert_eq!(*keys.borrow(), (0..upto).collect::<Vec<_>>(), "ends {ends:?}");
        assert_eq!(*log.borrow(), (0..upto).collect::<Vec<_>>(), "ends {ends:?}");
    }
}

// f8dd588, 887bdd5: a node that is hidden, or under a hidden node, took or kept the focus.
#[test]
fn the_focus_is_never_on_a_node_that_is_hidden_and_a_hidden_node_cannot_take_it() {
    for seed in 1..=SEEDS {
        let mut w = world(seed);
        for _ in 0..STEPS {
            w.churn();
            // Hide the focused node or one of its ancestors.
            if let Some(f) = w.ui.focused() {
                let mut chain = vec![f];
                while let Some(p) = w.ui.parent(*chain.last().unwrap()) {
                    chain.push(p);
                }
                let hide = chain[w.rng.below(chain.len())];
                if hide != w.ui.root() {
                    w.ui.set_style(hide, |s| s.display = style::Display::None);
                    w.ui.prepare();
                }
            }
            if let Some(f) = w.ui.focused() {
                assert!(w.ui.is_shown(w.ui.resolve(f).unwrap()), "seed {seed}: the focus is on a hidden node");
            }
            let n = w.node();
            if w.ui.resolve(n).is_some_and(|i| !w.ui.is_shown(i)) {
                let before = w.ui.focused();
                w.ui.focus(n);
                w.ui.focus_visible(n);
                assert_eq!(before, w.ui.focused(), "seed {seed}: a hidden node took the focus");
            }
        }
    }
}

// 7ebdb0d: two clips that do not meet gave a rectangle with its far edge before its near edge.
#[test]
fn the_overlap_of_two_clips_is_empty_or_inside_both() {
    let mut rng = Rng(23);
    let clip = |rng: &mut Rng| {
        let (x, y) = (rng.below(200) as f32 - 100., rng.below(200) as f32 - 100.);
        [x, y, x + rng.below(120) as f32, y + rng.below(120) as f32]
    };
    for _ in 0..2000 {
        let (a, b) = (clip(&mut rng), clip(&mut rng));
        let c = crate::scene::intersect(a, b);
        assert!(c[2] >= c[0] && c[3] >= c[1], "{a:?} and {b:?} give an upside-down {c:?}");
        let meet = a[0].max(b[0]) < a[2].min(b[2]) && a[1].max(b[1]) < a[3].min(b[3]);
        assert_eq!(c[2] > c[0] && c[3] > c[1], meet, "{a:?} and {b:?} give {c:?}");
        assert_eq!(crate::scene::intersect(b, a), c);
    }
}

// 4c0ffc4, 887bdd5, 7ebdb0d, ffbb968: an anchored overlay was cut to a strip, left the window, or
// followed the layout box of a scaled anchor. It stays 8 px inside the window, keeps at least 32 px of
// height (or its own, when smaller) and, once it ignores the pointer, lies over an anchor with no room.
#[test]
fn an_anchored_overlay_stays_in_the_window_and_is_never_cut_to_a_strip() {
    const EDGE: f32 = 8.;
    let mut rng = Rng(31);
    for i in 0..400 {
        let (win_w, win_h) = (200. + rng.below(600) as f32, 100. + rng.below(500) as f32);
        let (ax, ay) = (rng.below(win_w as usize + 240) as f32 - 120., rng.below(win_h as usize + 240) as f32 - 120.);
        let (aw, ah) = (20. + rng.below(win_w as usize) as f32, 10. + rng.below(win_h as usize) as f32);
        let k = [1., 1., 0.5, 1.5][rng.below(4)];
        let (w, h) = (10. + rng.below(150) as f32, 10. + rng.below(win_h as usize + 100) as f32);
        let may_cover = i % 2 == 0;
        let align = [AnchorAlign::Start, AnchorAlign::Center, AnchorAlign::End][rng.below(3)];
        let a = Slot::default();
        let mut u = Ui::new(
            Box::new(FakeText::default()),
            size(win_w, win_h),
            1.,
            div().size_full().child(div().absolute().left(ax).top(ay).w(aw).h(ah).scale(k).slot(&a)),
        );
        u.prepare();
        let anchor = a.get().unwrap();
        let el = if may_cover { div().w(w).h(h).ignore_pointer() } else { div().w(w).h(h) };
        let o = u.open_overlay(
            el,
            Overlay { anchor: Some(Anchor { node: anchor, gap: 4., align, match_width: false }), ..Default::default() },
        );
        u.prepare();
        let b = u.bounds(o).unwrap();
        let here = format!(
            "window {win_w}x{win_h}, anchor {ax},{ay} {aw}x{ah} x{k}, overlay {w}x{h}, cover {may_cover}: {b:?}"
        );
        let e = 0.01;
        assert!(b.y >= EDGE - e && b.bottom() <= win_h - EDGE + e, "{here}");
        if w <= win_w - 2. * EDGE {
            assert!(b.x >= EDGE - e && b.right() <= win_w - EDGE + e, "{here}");
        }
        let useful = h.min(32.).min(win_h - 2. * EDGE);
        assert!(b.h >= useful - e, "{here}");
        if may_cover {
            assert!((b.h - h.min(win_h - 2. * EDGE)).abs() <= e, "{here}");
        }
        let d = u.drawn_bounds(anchor).unwrap();
        let (x0, x1, y0, y1) =
            (d.x.clamp(0., win_w), d.right().clamp(0., win_w), d.y.clamp(0., win_h), d.bottom().clamp(0., win_h));
        let below_room = win_h - EDGE - (y1 + 4.).max(EDGE);
        let above_room = (y0 - 4.).min(win_h - EDGE) - EDGE;
        if w <= win_w - 2. * EDGE {
            let across = match align {
                AnchorAlign::Start => x0,
                AnchorAlign::Center => (x0 + x1) / 2. - w / 2.,
                AnchorAlign::End => x1 - w,
                AnchorAlign::Beside => unreachable!("it has a test of its own"),
            };
            assert!((b.x - across.min(win_w - EDGE - w).max(EDGE)).abs() <= e, "{here}: across");
        }
        let apart = b.right() <= x0 || b.x >= x1 || b.y >= y1 || b.bottom() <= y0;
        if h <= below_room.max(above_room) {
            assert!(apart, "{here}: it covers the anchor drawn at {x0},{y0} to {x1},{y1}");
        }
    }
}

// 7ebdb0d, ffbb968: a focus ring was cut by the edge of the scroll box, and a row taller than the view
// was scrolled back and forth by every reveal.
#[test]
fn reveal_leaves_room_for_the_ring_and_a_second_reveal_moves_nothing() {
    let mut rng = Rng(37);
    for _ in 0..60 {
        let (scroller, slots) = (Slot::default(), (0..8).map(|_| Slot::default()).collect::<Vec<_>>());
        let (mut rows, mut els) = (Vec::new(), Vec::new());
        for s in &slots {
            let (h, ring, gap) = (10. + rng.below(160) as f32, rng.below(5) as f32, rng.below(5) as f32);
            rows.push((h, ring + gap));
            els.push(div().h(h).bg(rgb(0x445566)).focusable().focus_ring(rgb(0x2563eb), ring, gap).slot(s));
        }
        let mut u =
            ui(div().size_full().child(div().w(100.).h(100.).overflow_y_scroll().slot(&scroller).children(els)));
        let view = scroller.get().unwrap();
        for _ in 0..12 {
            let k = rng.below(8);
            let (id, (h, room)) = (slots[k].get().unwrap(), rows[k]);
            u.reveal(id);
            u.prepare();
            let at = u.scroll_y(view).unwrap();
            u.reveal(id);
            u.prepare();
            assert_eq!(u.scroll_y(view), Some(at), "a second reveal of row {k} moved the view");
            let (row, port) = (u.bounds(id).unwrap(), u.bounds(view).unwrap());
            if h + 2. * room <= port.h {
                assert!(at == 0. || row.y - room >= port.y - 0.01, "row {k}: the ring is cut above");
                assert!(
                    at >= u.max_scroll(view).unwrap() - 0.01 || row.bottom() + room <= port.bottom() + 0.01,
                    "row {k}: the ring is cut below"
                );
            }
            let to = rng.below(500) as f32;
            u.scroll_to(view, to);
            u.prepare();
        }
    }
}

fn button(slot: &Slot) -> El {
    div().w(20.).h(20.).focusable().slot(slot)
}

fn key_named(ui: &mut Ui, name: &str) -> bool {
    ui.key(&Key { name: name.into(), ..Default::default() })
}

struct Stack {
    /// The Tab order a user must see: the page, or the topmost modal, then the overlays above it.
    order: Vec<NodeId>,
    /// How often each overlay's dismiss handler ran, bottom first, and whether it is modal.
    dismissed: Vec<(Rc<std::cell::Cell<u32>>, bool)>,
}

/// A page of three focusable buttons and a random stack of overlays, each with 0 to 3 of them.
fn overlay_stack(rng: &mut Rng, ui: &mut Ui) -> Stack {
    let mut groups: Vec<(bool, Vec<NodeId>)> = Vec::new();
    let mut dismissed = Vec::new();
    for _ in 0..rng.below(5) {
        let (modal, slots) = (rng.below(2) == 0, (0..rng.below(4)).map(|_| Slot::default()).collect::<Vec<_>>());
        let count = Rc::new(std::cell::Cell::new(0));
        let c = count.clone();
        let on_dismiss: Option<Handler> =
            (!modal || rng.below(2) == 0).then(|| Box::new(move |_: &mut Ui, _: NodeId| c.set(c.get() + 1)) as Handler);
        ui.open_overlay(
            div()
                .absolute()
                .left(100.)
                .top(100.)
                .w(60.)
                .h(30.)
                .flex()
                .children(slots.iter().map(button).collect::<Vec<_>>()),
            Overlay { modal, on_dismiss, ..Default::default() },
        );
        ui.prepare();
        groups.push((modal, slots.iter().map(|s| s.get().unwrap()).collect()));
        dismissed.push((count, modal));
    }
    let top_modal = groups.iter().rposition(|g| g.0);
    let mut order = if top_modal.is_none() { ui.children(ui.children(ui.root())[0]) } else { Vec::new() };
    for g in &groups[top_modal.unwrap_or(0)..] {
        order.extend(&g.1);
    }
    Stack { order, dismissed }
}

fn page_of_three() -> (Ui, Vec<NodeId>) {
    let slots: Vec<Slot> = (0..3).map(|_| Slot::default()).collect();
    let u = ui(div().size_full().flex().child(div().flex().children(slots.iter().map(button).collect::<Vec<_>>())));
    let ids = slots.iter().map(|s| s.get().unwrap()).collect();
    (u, ids)
}

// 643dfa8, f8dd588: Tab skipped the overlays above a modal, or visited a node under it.
// Escape reached an overlay under a modal.
#[test]
fn tab_walks_the_page_or_the_top_modal_then_the_overlays_above_and_escape_stops_at_the_modal() {
    let mut rng = Rng(41);
    for round in 0..80 {
        let (mut u, _) = page_of_three();
        let stack = overlay_stack(&mut rng, &mut u);
        let order = &stack.order;
        let mut seen = Vec::new();
        for _ in 0..order.len() + 1 {
            u.focus_next();
            seen.extend(u.focused());
        }
        let expect: Vec<NodeId> =
            if order.is_empty() { Vec::new() } else { (0..=order.len()).map(|i| order[i % order.len()]).collect() };
        assert_eq!(seen, expect, "round {round}");
        u.blur();
        key_named(&mut u, "escape");
        if let Some(top) = stack.dismissed.iter().rposition(|d| d.1) {
            assert!(
                stack.dismissed[..top].iter().all(|d| d.0.get() == 0),
                "round {round}: escape reached an overlay under the modal"
            );
        }
    }
}

// 643dfa8: a closed modal gave the focus back without the look Tab had given it, or took the
// focus from a node in an overlay that was still open.
#[test]
fn a_closed_modal_gives_back_the_focus_and_its_look_and_keeps_what_an_open_overlay_holds() {
    for by_tab in [true, false] {
        let (mut u, page) = page_of_three();
        let focus = |u: &mut Ui, n: NodeId| if by_tab { u.focus_visible(n) } else { u.focus(n) };
        focus(&mut u, page[1]);
        let x = Slot::default();
        let modal = u.open_overlay(
            div().absolute().left(100.).top(100.).w(60.).h(30.).child(button(&x)),
            Overlay { modal: true, ..Default::default() },
        );
        u.prepare();
        focus(&mut u, x.get().unwrap());
        u.close_overlay(modal);
        u.prepare();
        assert_eq!(u.focused(), Some(page[1]));
        assert_eq!(u.focus_keyboard, by_tab, "the focus look comes back as it was");

        let (y, z) = (Slot::default(), Slot::default());
        let low = u.open_overlay(
            div().absolute().left(100.).top(100.).w(60.).h(30.).child(button(&z)),
            Overlay { modal: true, ..Default::default() },
        );
        let high =
            u.open_overlay(div().absolute().left(300.).top(100.).w(60.).h(30.).child(button(&y)), Overlay::default());
        u.prepare();
        u.focus(y.get().unwrap());
        u.close_overlay(low);
        u.prepare();
        assert_eq!(u.focused(), y.get(), "closing the modal below took the focus from the overlay above");
        u.close_overlay(high);
    }
}

/// A page with a filler of `pad` px over a multi-line input of `text`, `w` px wide and `h` px high.
fn input_page(pad: f32, text: &str, w: f32, h: f32) -> (Ui, NodeId) {
    let slot = Slot::default();
    let u =
        ui(div().flex_col().child(div().h(pad)).child(text_input(text).multiline().w(w).h(h).slot(&slot)).size_full());
    (u, slot.get().unwrap())
}

fn random_text(rng: &mut Rng, len: usize, alphabet: &[char]) -> String {
    (0..len).map(|_| alphabet[rng.below(alphabet.len())]).collect()
}

fn field_quads(u: &Ui, input: NodeId) -> Vec<Rect> {
    let f = u.resolve(u.children(input)[0]).unwrap();
    u.layer_instances(u.nodes[f as usize].layer)
        .0
        .iter()
        .filter(|i| i.kind == KIND_QUAD)
        .map(|i| Rect::new(i.rect[0], i.rect[1], i.rect[2], i.rect[3]))
        .collect()
}

// Dots stand for the text, and places in the dots are other bytes than places in the text.
#[test]
fn a_password_edits_like_an_input_whose_letters_are_dots() {
    const LETTERS: [char; 6] = ['a', ' ', '\u{e9}', '\u{4f60}', '\u{1f600}', '\u{301}'];
    let mut rng = Rng(73);
    for _ in 0..200 {
        let len = rng.below(12);
        let text = random_text(&mut rng, len, &LETTERS);
        let mount = |el: El| {
            let slot = Slot::default();
            let mut u = ui(div().size_full().child(el.w(60.).slot(&slot)));
            let id = slot.get().unwrap();
            u.focus(id);
            (u, id)
        };
        let (mut u, id) = mount(text_input(&text).password());
        // An input that is no password, and is told to go where a password goes in place of a word.
        let (mut plain, plain_id) = mount(text_input(&text));
        let host = plain.resolve(plain_id).unwrap() as usize;
        plain.nodes[host].rare.input.as_mut().unwrap().history = crate::history::History::new(true);
        for _ in 0..20 {
            let shown = rng.below(4) == 0;
            u.set_password_shown(id, shown);
            let motions = [
                (Motion::Left, Motion::Left),
                (Motion::Right, Motion::Right),
                (Motion::Start, Motion::Start),
                (Motion::LineEnd, Motion::LineEnd),
                (Motion::WordLeft, Motion::Start),
                (Motion::WordRight, Motion::End),
            ];
            let (motion, plain_motion) = motions[rng.below(motions.len())];
            let extend = rng.below(2) == 0;
            let typed = random_text(&mut rng, 2, &LETTERS);
            let same = |command: EditCommand| (command.clone(), command);
            let (command, plain_command) = match rng.below(8) {
                0 | 1 => same(EditCommand::Insert(typed)),
                2 => (EditCommand::Move(motion, extend), EditCommand::Move(plain_motion, extend)),
                3 => (EditCommand::Delete(motion), EditCommand::Delete(plain_motion)),
                4 => same(EditCommand::Mark { text: typed, selected: 0..9 }),
                5 => same(EditCommand::Undo),
                6 => same(EditCommand::Redo),
                _ => {
                    let (from, to) = (rng.below(20), rng.below(20));
                    u.set_input_selection(id, from..to);
                    plain.set_input_selection(plain_id, from..to);
                    same(EditCommand::Unmark)
                }
            };
            let what = format!("{command:?}");
            u.edit(command);
            plain.edit(plain_command);
            assert_eq!(u.input_text(id), plain.input_text(plain_id), "the text after {what}");
            assert_eq!(u.input_selection(id), plain.input_selection(plain_id), "the selection after {what}");
            u.set_password_shown(id, false);
            u.prepare();
            let text = u.input_text(id).unwrap().to_string();
            let places: Vec<usize> = text.char_indices().map(|(at, _)| at).chain([text.len()]).collect();
            assert_eq!(u.input_stops(id), places, "the caret stands at each char of {text:?}");
            let chosen = u.input_selection(id).unwrap();
            assert!(places.contains(&chosen.start) && places.contains(&chosen.end), "{chosen:?} in {text:?}");
            let caret = u.caret_rect(id).unwrap();
            assert!(caret.x >= 0. && caret.x + caret.w <= 60.5, "{caret:?} is out of the box");
        }
    }
}

// df191f0: the caret after a space that hangs past a wrapped line was drawn outside the box.
// c809514: a box that was resized lost its caret out of view.
#[test]
fn the_caret_of_a_focused_input_stays_inside_its_box_through_edits_and_resizes() {
    let mut rng = Rng(51);
    for round in 0..80 {
        let (len, w) = (rng.below(24), 24. + rng.below(120) as f32);
        let text = random_text(&mut rng, len, &['a', 'a', ' ', '\n']);
        let (mut u, id) = input_page(rng.below(20) as f32 + 0.3, &text, w, 30. + rng.below(60) as f32);
        u.focus(id);
        for _ in 0..12 {
            match rng.below(5) {
                0 => drop(u.edit(EditCommand::Insert([" ", "a", "aa ", "\n"][rng.below(4)].into()))),
                1 => drop(u.edit(EditCommand::Move(
                    [Motion::Left, Motion::Right, Motion::End, Motion::Start, Motion::Up, Motion::Down][rng.below(6)],
                    false,
                ))),
                2 => {
                    let (nw, nh) = (16. + rng.below(160) as f32, 30. + rng.below(80) as f32);
                    u.set_style(id, |s| {
                        s.size.width = style::Dimension::Length(nw);
                        s.size.height = style::Dimension::Length(nh);
                    });
                }
                3 => drop(u.edit(EditCommand::Delete(Motion::Left))),
                _ => {}
            }
            u.prepare();
            let (c, b) = (u.caret_rect(id).unwrap(), u.bounds(id).unwrap());
            assert!(
                c.x >= b.x - 0.01
                    && c.right() <= b.right() + 0.01
                    && c.y >= b.y - 0.01
                    && c.bottom() <= b.bottom() + 0.01,
                "round {round}: the caret {c:?} is out of its box {b:?}"
            );
        }
    }
}

// df191f0: a selected blank line drew no row. c809514: rows left gaps at a fractional origin.
#[test]
fn a_selection_is_one_whole_pixel_row_per_line_and_the_rows_meet() {
    let mut rng = Rng(53);
    for round in 0..80 {
        let len = 1 + rng.below(12);
        let text = random_text(&mut rng, len, &['a', 'b', '\n', '\n']);
        let lines = text.split('\n').count();
        let (mut u, id) =
            input_page(rng.below(30) as f32 + rng.below(10) as f32 / 10., &text, 200., 20. * lines as f32 + 10.);
        u.set_input_selection(id, 0..text.len());
        u.prepare();
        let rows = field_quads(&u, id);
        assert_eq!(rows.len(), lines - usize::from(text.ends_with('\n')), "round {round}: {text:?}");
        for (i, r) in rows.iter().enumerate() {
            assert!(
                r.w > 0. && (r.y - r.y.round()).abs() < 1e-3 && (r.bottom() - r.bottom().round()).abs() < 1e-3,
                "round {round}: {r:?}"
            );
            if i > 0 {
                assert_eq!(rows[i - 1].bottom(), r.y, "round {round}: rows {i} do not meet");
            }
        }
    }
}

// c809514: losing the focus in the middle of a composition left the mark alive.
#[test]
fn a_composition_ends_when_the_input_loses_the_focus_and_its_text_stays() {
    let mut rng = Rng(57);
    for _ in 0..30 {
        let (mut u, id) = input_page(0., "ab", 100., 30.);
        u.focus(id);
        let mark = ["ni", "hao", "x"][rng.below(3)];
        u.edit(EditCommand::Mark { text: mark.into(), selected: 0..1 });
        assert!(u.input_marked(id).is_some());
        if rng.below(2) == 0 {
            u.blur();
        } else {
            let other = u.append(u.root(), div().w(10.).h(10.).focusable()).unwrap();
            u.prepare();
            u.focus(other);
        }
        assert_eq!(u.input_marked(id), None);
        assert!(u.input_text(id).unwrap().contains(mark));
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn frame_at(ui: &mut Ui, t: std::time::Instant) {
    ui.advance_to(t);
    ui.prepare();
}

fn shown_opacity(ui: &Ui, id: NodeId) -> f32 {
    ui.shown_paint(ui.resolve(id).unwrap()).opacity
}

// e05f43c: an enter ran its clock while its node was not drawn, so it was over before anyone saw it.
// A node under any mix of hidden, transparent, zero-scale, layered and scrolling parents starts from
// its first drawn frame.
#[test]
fn an_enter_starts_its_clock_at_the_first_frame_that_draws_its_node() {
    let mut rng = Rng(61);
    for round in 0..60 {
        let mut kinds: Vec<usize> = (0..1 + rng.below(4)).map(|_| rng.below(5)).collect();
        kinds[0] = rng.below(3);
        let mut wrappers = Vec::new();
        let node = Slot::default();
        let mut el = div()
            .h(20.)
            .bg(rgb(0x0000ff))
            .transition(Timing::ease(ms(200), Curve::Linear))
            .enter_from(|p| p.opacity = 0.2)
            .slot(&node);
        for &k in kinds.iter().rev() {
            let s = Slot::default();
            let w = match k {
                0 => div().hidden(),
                1 => div().opacity(0.),
                2 => div().scale(0.),
                3 => div().layer(),
                _ => div().overflow_y_scroll().h(100.),
            };
            el = w.slot(&s).child(el);
            wrappers.push((k, s));
        }
        let mut u = ui(div().size_full().child(el));
        let t0 = u.now;
        frame_at(&mut u, t0 + Duration::from_secs(2));
        assert!(!u.wants_frame(), "round {round}: a node that is not drawn wants no frame");
        for (k, s) in &wrappers {
            let id = s.get().unwrap();
            match k {
                0 => u.set_style(id, |s| s.display = style::Display::Block),
                1 => u.set_opacity(id, 1.),
                2 => u.set_paint(id, |p| p.transform.scale = 1.),
                _ => {}
            }
        }
        let t1 = t0 + Duration::from_secs(3);
        frame_at(&mut u, t1);
        let start = shown_opacity(&u, node.get().unwrap());
        assert!(
            (start - 0.2).abs() < 1e-3,
            "round {round} {kinds:?}: the first drawn frame shows the start, not {start}"
        );
        frame_at(&mut u, t1 + ms(100));
        let half = shown_opacity(&u, node.get().unwrap());
        assert!((half - 0.6).abs() < 1e-3, "round {round}: half way at half the time, not {half}");
    }
}

// e05f43c: a frame asked for inside `prepare` was lost, and a finished ease asked for one more.
#[test]
fn a_frame_asked_for_while_drawing_is_kept_and_a_finished_ease_asks_for_none() {
    let mut rng = Rng(63);
    for round in 0..40 {
        let (a, dur) = (Slot::default(), 20 + rng.below(200) as u64);
        let mut u = ui(div().size_full().child(
            div()
                .h(20.)
                .shadow(Color::BLACK, point(1., 1.), 4., 0.)
                .transition(Timing::ease(ms(dur), Curve::Linear))
                .slot(&a),
        ));
        let id = a.get().unwrap();
        let t0 = u.now;
        let ask_at = rng.below(2) == 0;
        u.animate(id, Timing::ease(ms(dur), Curve::Linear), move |ui, _, t| {
            if ask_at && t == 1. {
                ui.request_frame();
            }
        });
        u.set_paint(id, |p| p.shadows = Default::default());
        frame_at(&mut u, t0);
        frame_at(&mut u, t0 + ms(dur + 10));
        assert_eq!(u.wants_frame(), ask_at, "round {round}");
        frame_at(&mut u, t0 + ms(dur + 30));
        assert!(!u.wants_frame(), "round {round}");
    }
}

// e05f43c: a curve was wrong where its time curve is flat, and a loop lost its round after a long run.
#[test]
fn a_curve_follows_its_control_points_and_a_loop_keeps_its_round_for_a_year() {
    // A second reading of the curve in f64: find the parameter whose x is `t`, and take its y.
    let reference = |c: [f32; 4], t: f32| {
        let (x1, y1, x2, y2) =
            (f64::from(c[0].clamp(0., 1.)), f64::from(c[1]), f64::from(c[2].clamp(0., 1.)), f64::from(c[3]));
        let b = |a: f64, c: f64, s: f64| 3. * (1. - s) * (1. - s) * s * a + 3. * (1. - s) * s * s * c + s * s * s;
        let (mut lo, mut hi) = (0f64, 1f64);
        for _ in 0..100 {
            let mid = (lo + hi) / 2.;
            if b(x1, x2, mid) < f64::from(t) { lo = mid } else { hi = mid }
        }
        b(y1, y2, (lo + hi) / 2.) as f32
    };
    let mut rng = Rng(66);
    for _ in 0..3000 {
        let mut c = [0f32; 4];
        for v in &mut c {
            *v = rng.below(21) as f32 / 10. - 0.5;
        }
        let t = (1 + rng.below(98)) as f32 / 100.;
        let (got, want) = (Curve::Bezier(c[0], c[1], c[2], c[3]).at(t), reference(c, t));
        assert!((got - want).abs() < 1e-4, "{c:?} at {t}: {got}, not {want}");
    }
    let mut rng = Rng(67);
    for _ in 0..20 {
        let (length, offset) = (100 + rng.below(3000) as u64, rng.below(100) as u64);
        let secs = [3_600, 86_400, 31_536_000][rng.below(3)];
        let a = Slot::default();
        let mut u = ui(div().size_full().child(div().h(20.).slot(&a)));
        let t0 = u.now;
        let last = Rc::new(std::cell::Cell::new(f32::NAN));
        let log = last.clone();
        u.animate_loop(a.get().unwrap(), Timing::ease(ms(length), Curve::Linear), move |_, _, t| log.set(t));
        frame_at(&mut u, t0);
        let whole = secs * 1000 / length * length;
        frame_at(&mut u, t0 + ms(whole + length * offset / 100));
        let want = (length * offset / 100) as f32 / length as f32;
        assert!(
            (last.get() - want).abs() < 2e-3,
            "after {secs} s of rounds of {length} ms the position was {}, not {want}",
            last.get()
        );
    }
}

// a6d1784: a line broke inside a character that is drawn as several glyphs.
#[test]
fn a_line_breaks_only_between_characters_and_leaves_none_out() {
    use crate::text::{FontMetrics, ShapedGlyph, ShapedRun, wrap_lines};
    let mut rng = Rng(71);
    for round in 0..300 {
        let chars = 1 + rng.below(20);
        let text = random_text(&mut rng, chars, &['a', 'b', ' ', 'c']);
        let (mut glyphs, mut x) = (Vec::new(), 0.);
        for (i, c) in text.chars().enumerate() {
            for _ in 0..if c == ' ' { 1 } else { 1 + rng.below(3) } {
                glyphs.push(ShapedGlyph { id: 1, x, y: 0., cluster: i as u32, font: FontId(0) });
                x += 4. + rng.below(9) as f32;
            }
        }
        let run = ShapedRun { glyphs, width: x, metrics: FontMetrics::default() };
        let mut lines = Vec::new();
        wrap_lines(&run, &text, 8. + rng.below(80) as f32, &mut lines);
        for pair in lines.windows(2) {
            let b = pair[1].start as usize;
            assert!(
                pair[0].start < pair[1].start && (b == 0 || run.glyphs[b].cluster != run.glyphs[b - 1].cluster),
                "round {round} {text:?}: line breaks inside a character at glyph {b}"
            );
        }
        for (i, g) in run.glyphs.iter().enumerate() {
            let is_space = text.as_bytes()[g.cluster as usize] == b' ';
            assert!(
                is_space || lines.iter().any(|l| l.start as usize <= i && i < l.end as usize),
                "round {round} {text:?}: glyph {i} is on no line"
            );
        }
    }
}

// 89c9ec1: a removed node that was pressed left its slot marked as pressed, so a new node in that
// slot never showed its pressed paint. 5948ce4: a removed node left its running transition to the node
// that took the slot.
#[test]
fn a_node_that_takes_the_slot_of_a_pressed_or_fading_one_starts_clean() {
    let mut rng = Rng(73);
    for round in 0..40 {
        let (down, to) = (rgb(rng.next() as u32 & 0xffffff), rgb(rng.next() as u32 & 0xffffff));
        let mut u = ui(div().size_full().flex_col());
        let page = u.root();
        let fading = rng.below(2) == 0;
        let first = if fading {
            div().w(40.).h(40.).bg(rgb(0x111111)).transition(Timing::ease(ms(500), Curve::Linear))
        } else {
            div().w(40.).h(40.).bg(rgb(0x111111)).active_bg(rgb(0x222222))
        };
        let a = u.append(page, first).unwrap();
        u.prepare();
        if fading {
            u.set_bg(a, rgb(0x999999));
            u.prepare();
        } else {
            u.dispatch(Event::MouseDown { pos: point(10., 10.) });
            u.prepare();
        }
        u.remove(a);
        u.prepare();
        let b = u.append(page, div().w(40.).h(40.).bg(to).active_bg(down)).unwrap();
        u.prepare();
        assert_eq!(b.idx, a.idx, "round {round}: the slot is reused");
        let t = u.now + ms(100);
        frame_at(&mut u, t);
        assert_eq!(first_color(&u, b), to.pack_premul(), "round {round}: the new node shows its own paint");
        assert!(!u.wants_frame(), "round {round}: nothing is still fading");
        u.dispatch(Event::MouseDown { pos: point(10., 10.) });
        u.prepare();
        assert_eq!(first_color(&u, b), down.pack_premul(), "round {round}: the new node shows its pressed paint");
    }
}

/// A piece of a page built to meet one kind of change, and the nodes its changes use.
struct Piece {
    kind: usize,
    ids: Vec<NodeId>,
}

const PIECES: usize = 9;

fn piece_el(kind: usize, rng: &mut Rng, images: &[ImageId], s: &[Slot]) -> El {
    let c = |rng: &mut Rng| rgb(rng.next() as u32 & 0xffffff);
    let word = |rng: &mut Rng| ["alpha", "be gamma", "x y z", "ab", "7.25"][rng.below(5)];
    match kind {
        // An image with a border: its paint changes move its parts about.
        0 => img(images[0]).w(30.).h(20.).border(1.).border_color(c(rng)).slot(&s[0]),
        // A layer that fades, with a press paint: a transition may end unseen.
        1 => div()
            .layer()
            .transition(Timing::ease(ms(100), Curve::Linear))
            .active_bg(c(rng))
            .bg(c(rng))
            .slot(&s[0])
            .children(boxes(5))
            .child(text("fade").slot(&s[1])),
        // A wrapping row of texts that are cut or kept on one line.
        2 => {
            let t = |rng: &mut Rng, slot: &Slot, n: usize| match n {
                0 => text(word(rng)).line_clamp(1).slot(slot),
                1 => text(word(rng)).line_clamp(2).whitespace_nowrap().flex_shrink_0().slot(slot),
                _ => text(word(rng)).slot(slot),
            };
            div()
                .flex()
                .flex_wrap()
                .w(40. + rng.below(120) as f32)
                .slot(&s[0])
                .child(t(rng, &s[1], 0))
                .child(t(rng, &s[2], 1))
                .child(t(rng, &s[3], 2))
                .child(if rng.below(2) == 0 {
                    text(word(rng)).truncate_middle()
                } else {
                    text(word(rng)).truncate_start()
                })
        }
        // Nodes in and out of the flow, to be swapped.
        3 => div()
            .h(60.)
            .w(200.)
            .slot(&s[0])
            .child(div().w(20.).h(20.))
            .child(swapped_in(rng))
            .child(div().w(10.).h(10.)),
        // Rows that hide and show under a parent whose padding changes.
        4 => div()
            .flex_col()
            .p(3.)
            .slot(&s[0])
            .child(div().h(20.).bg(c(rng)).slot(&s[1]))
            .child(div().h(20.).bg(c(rng)).slot(&s[2]))
            .child(div().h(20.).bg(c(rng)).slot(&s[3])),
        // A tree of padded nodes, to be moved into layers.
        5 => {
            div().p(0.1 + rng.below(30) as f32 * 0.1).slot(&s[0]).child(div().p(0.3).slot(&s[1]).child(
                div().p(0.7 + rng.below(9) as f32 * 0.1).slot(&s[2]).child(div().size(10.).bg(c(rng)).slot(&s[3])),
            ))
        }
        // An input that an ancestor moves.
        6 => div()
            .p(5.)
            .slot(&s[0])
            .child(div().p(3.).slot(&s[1]).child(text_input("ab cd").multiline().w(80.).h(40.).slot(&s[2]))),
        // A text that clips, with a hover paint.
        7 => div().flex().w(80.).child(text("hello world").overflow_hidden().w(60.).hover_bg(c(rng)).slot(&s[0])),
        // Percent heights.
        _ => div()
            .h(200.)
            .flex_col()
            .slot(&s[0])
            .child(div().style(|st| st.size.height = style::Dimension::Percent(0.5)).bg(c(rng)))
            .child(div().style(|st| st.min_size.height = style::LengthPercentageAuto::Percent(0.25)).bg(c(rng))),
    }
}

fn chars_changed(rng: &mut Rng, old: &str) -> String {
    let n = old.chars().count();
    let mut t: Vec<char> = same_length_text(rng, n).chars().collect();
    if rng.below(3) == 0 && n > 0 {
        t[rng.below(n)] = '\n';
    }
    t.into_iter().collect()
}

/// One change aimed at the piece, left for the next frame to show.
fn poke(u: &mut Ui, p: &Piece, rng: &mut Rng, images: &[ImageId], now: &mut std::time::Instant) {
    let id = |i: usize| p.ids[i];
    match p.kind {
        0 => {
            let (a, b) = (rgb(rng.next() as u32 & 0xffffff), rgb(rng.next() as u32 & 0xffffff));
            let fit = [Fit::Fill, Fit::Contain, Fit::Cover][rng.below(3)];
            let pick = rng.below(images.len());
            match rng.below(5) {
                0 => u.set_paint(id(0), |p| p.gradient = Some(Gradient { angle: 45., from: a, to: b })),
                1 => u.set_paint(id(0), |p| p.gradient = None),
                2 => u.set_paint(id(0), |p| {
                    p.border_color = if p.border_color == Color::TRANSPARENT { a } else { Color::TRANSPARENT }
                }),
                3 => u.set_paint(id(0), |p| {
                    p.shadows = if p.shadows.is_empty() {
                        Shadow::new(a, point(1., 1.), 3., 0.).into()
                    } else {
                        Default::default()
                    }
                }),
                _ => u.set_paint(id(0), |p| {
                    p.image = (pick != 0).then_some(ImageFill { id: images[pick], fit, hole: None })
                }),
            }
        }
        1 => match rng.below(5) {
            0 => u.set_opacity(id(0), rng.below(11) as f32 / 10.),
            // The clock runs past the end of a transition while no frame is drawn.
            1 => {
                *now += ms(50 + rng.below(400) as u64);
                u.advance_to(*now);
            }
            2 => u.set_bg(id(0), rgb(rng.next() as u32 & 0xffffff)),
            3 => {
                if let Some(b) = u.bounds(id(0)) {
                    u.dispatch(Event::MouseDown { pos: b.center() });
                    u.dispatch(Event::MouseUp { pos: b.center() });
                }
            }
            _ => u.set_text(id(1), ["fade", "gone", "fade out"][rng.below(3)]),
        },
        2 => {
            let t = id(1 + rng.below(3));
            let new = match u.text(t) {
                Some(old) if rng.below(4) != 0 => chars_changed(rng, old),
                _ => ["alpha", "be gamma", "  ", "x\ny", "a b", "ab"][rng.below(6)].to_owned(),
            };
            u.set_text(t, &new);
        }
        3 => {
            let parent = id(0);
            let kids = u.children(parent);
            if rng.below(3) == 0 {
                u.clear_children(parent);
            } else if let Some(&k) = kids.get(rng.below(kids.len().max(1))) {
                u.remove(k);
            }
            u.append(parent, swapped_in(rng));
            if rng.below(2) == 0 {
                u.append(parent, div().w(20.).h(20.));
            }
        }
        4 => match rng.below(3) {
            0 => {
                let r = id(1 + rng.below(3));
                u.set_style(r, |s| {
                    s.display =
                        if s.display == style::Display::None { style::Display::Flex } else { style::Display::None }
                });
            }
            1 => {
                let pad = rng.below(12) as f32;
                u.set_style(id(0), |s| s.padding.top = style::LengthPercentage::Length(pad));
            }
            _ => u.set_bg(id(1 + rng.below(3)), rgb(rng.next() as u32 & 0xffffff)),
        },
        5 => match rng.below(3) {
            0 => {
                let (k, s) = (rng.below(3), 0.5 + rng.below(10) as f32 / 10.);
                u.set_paint(id(k), move |p| p.transform.scale = s);
            }
            1 => u.set_bg(id(3), rgb(rng.next() as u32 & 0xffffff)),
            _ => {
                let pad = rng.below(9) as f32 * 0.1 + 0.07;
                u.set_style(id(0), |s| s.padding.left = style::LengthPercentage::Length(pad));
            }
        },
        6 => match rng.below(3) {
            0 => {
                let pad = rng.below(15) as f32 + 0.5;
                u.set_style(id(rng.below(2)), |s| s.padding.left = style::LengthPercentage::Length(pad));
            }
            1 => {
                let w = 100. + rng.below(80) as f32;
                u.set_style(id(0), |s| s.size.width = style::Dimension::Length(w));
            }
            _ => drop(u.edit(EditCommand::Insert("z".into()))),
        },
        7 => match rng.below(3) {
            0 => {
                let old = u.text(id(0)).map_or(0, |t| t.chars().count());
                let new = chars_changed(rng, &"x".repeat(old));
                u.set_text(id(0), &new);
            }
            1 => {
                if let Some(b) = u.bounds(id(0)) {
                    u.dispatch(Event::MouseMove { pos: b.center() });
                }
            }
            _ => drop(u.dispatch(Event::MouseMove { pos: point(790., 590.) })),
        },
        _ => {
            let (w, h) = (300. + rng.below(500) as f32, 200. + rng.below(400) as f32);
            u.set_viewport(size(w, h), 1.);
        }
    }
}

// Changes aimed at one kind of bug each, shown on a page by patching and by partial encoding, must
// give what laying out and encoding everything again gives. 094dc57, 03bb6c5, 51f64bb, 99b1f04, bb3212e,
// 77f1e91, aa3321c, 89c9ec1, c21c883, f8dd588, d2c26a7.
#[test]
fn changes_aimed_at_each_known_bug_match_a_full_rebuild() {
    for seed in 1..=60u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut u = ui(div().size_full().flex_col());
        let images: Vec<ImageId> = (0..3).map(|i| u.add_image(picture(8 + 4 * i, 6))).collect();
        let mut pieces = Vec::new();
        for _ in 0..4 {
            let kind = rng.below(PIECES);
            let slots: Vec<Slot> = (0..4).map(|_| Slot::default()).collect();
            let el = piece_el(kind, &mut rng, &images, &slots);
            u.append(u.root(), el);
            pieces.push((kind, slots));
        }
        u.prepare();
        let pieces: Vec<Piece> = pieces
            .into_iter()
            .map(|(kind, s)| Piece {
                kind,
                ids: s.iter().map(|s| s.get().unwrap_or(NodeId { idx: 0, generation: 0 })).collect(),
            })
            .collect();
        let mut now = u.now;
        for step in 0..40 {
            for _ in 0..1 + rng.below(3) {
                let p = &pieces[rng.below(pieces.len())];
                poke(&mut u, p, &mut rng, &images, &mut now);
            }
            if rng.below(3) == 0 {
                u.prepare();
            }
            assert_frames_match_a_full_rebuild(&mut u);
            let _ = (seed, step);
        }
    }
}

/// A page at `viewport` with `el` in it, drawn once: what a build from scratch gives.
fn built(viewport: Size, el: El) -> Ui {
    let mut u = Ui::new(Box::new(FakeText::default()), viewport, 1., el);
    u.prepare();
    u
}

fn same_picture(live: &mut Ui, fresh: &Ui, what: &str) {
    live.prepare();
    assert_eq!(instances(live), instances(fresh), "{what}: the live page differs from a page built from scratch");
    assert_eq!(plan_of_drawn(live), plan_of_drawn(fresh), "{what}: the plan differs from a page built from scratch");
}

/// A text of one of seven kinds in a container of one of two, `w` px wide.
fn text_page(variant: usize, w: f32, t: &str) -> El {
    let node = match variant {
        0 => text(t),
        1 => text(t).truncate(),
        2 => text(t).whitespace_nowrap().line_clamp(1),
        3 => text(t).line_clamp(2),
        4 => text(t).whitespace_nowrap().line_clamp(2).flex_shrink_0(),
        6 => text(t).truncate_middle(),
        _ => text(t).whitespace_nowrap().w(160.).overflow_hidden().hover_bg(rgb(0x445566)),
    };
    if variant.is_multiple_of(2) {
        div().size_full().child(div().w(w).flex().child(node))
    } else {
        div().size_full().child(div().w(w).child(node))
    }
}

// 03bb6c5, 51f64bb, 99b1f04, bb3212e: `set_text` patched a line in place where a layout was due, so the
// page showed a text the way an older text had been laid out. A text set must look as one built.
#[test]
fn a_text_set_looks_like_the_same_text_built_from_scratch() {
    let mut rng = Rng(81);
    for round in 0..300 {
        let (variant, w) = (rng.below(7), 16. + rng.below(120) as f32);
        let words = ["alpha beta", "be gamma", "x y z", "ab cd", "  ", "7.25", "a", "aaaa bb c"];
        let mut t = words[rng.below(words.len())].to_owned();
        let live_el = text_page(variant, w, &t);
        let mut live = built(size(300., 200.), live_el);
        let id = live.children(live.children(live.root())[0])[0];
        for step in 0..4 {
            t = if rng.below(4) == 0 { words[rng.below(words.len())].to_owned() } else { chars_changed(&mut rng, &t) };
            live.set_text(id, &t);
            if rng.below(3) == 0 {
                live.set_viewport(size(300. + rng.below(2) as f32 * 40., 200.), 1.);
            }
            let fresh = built(live.viewport(), text_page(variant, w, &t));
            same_picture(
                &mut live,
                &fresh,
                &format!("round {round} step {step} variant {variant} width {w} text {t:?}"),
            );
            if variant == 5 {
                // A text that clips cuts its glyphs at its own box, whichever way they were drawn.
                let b = live.bounds(id).unwrap();
                for g in instances(&live).into_iter().flat_map(|(_, v)| v).filter(|i| i.kind == KIND_GLYPH) {
                    assert!(
                        g.clip[0] >= b.x - 0.01 && g.clip[2] <= b.right() + 0.01,
                        "round {round} step {step}: a glyph is cut at {:?}, outside the box {b:?}",
                        g.clip
                    );
                }
            }
        }
    }
}

fn percent_page(heights: &[(usize, f32)], column: bool) -> El {
    let mut page = if column { div().size_full().flex_col() } else { div().size_full() };
    for &(kind, p) in heights {
        page = page.child(
            div()
                .style(move |s| match kind {
                    0 => s.size.height = style::Dimension::Percent(p),
                    1 => s.min_size.height = style::LengthPercentageAuto::Percent(p),
                    _ => s.max_size.height = style::LengthPercentageAuto::Percent(p),
                })
                .bg(rgb(0x335577))
                .child(text("c")),
        );
    }
    page
}

// bb3212e: a node with a percent height was not laid out again when the window changed height.
#[test]
fn percent_heights_follow_the_window_as_they_do_in_a_page_built_there() {
    let mut rng = Rng(83);
    for round in 0..120 {
        let spec: Vec<(usize, f32)> =
            (0..1 + rng.below(3)).map(|_| (rng.below(3), [0.1, 0.25, 0.5, 1.][rng.below(4)])).collect();
        let column = rng.below(2) == 0;
        let mut live = built(size(400., 100. + rng.below(500) as f32), percent_page(&spec, column));
        for step in 0..3 {
            let to = size(400., 100. + rng.below(500) as f32);
            live.set_viewport(to, 1.);
            same_picture(
                &mut live,
                &built(to, percent_page(&spec, column)),
                &format!("round {round} step {step} {spec:?} column {column}"),
            );
        }
    }
}

// bb3212e: a node that is out of the flow took the slot of one removed in the same frame and was not laid out.
#[test]
fn an_out_of_flow_node_swapped_in_a_frame_is_laid_out_as_a_page_built_with_it() {
    let positions = [
        (style::Position::Fixed, style::Position::Relative),
        (style::Position::Absolute, style::Position::Static),
        (style::Position::Absolute, style::Position::Relative),
    ];
    let mut rng = Rng(85);
    for round in 0..60 {
        let (pos, holder_pos) = positions[rng.below(3)];
        let holder = |child: El| div().size_full().child(div().style(move |s| s.position = holder_pos).child(child));
        let kid = |w: f32| div().style(move |s| s.position = pos).w(w).h(20.).bg(rgb(0x778899));
        let mut live = built(size(300., 200.), holder(kid(50.)));
        let host = live.children(live.root())[0];
        for step in 0..3 {
            let w = 30. + rng.below(100) as f32;
            if rng.below(2) == 0 {
                live.clear_children(host);
            } else {
                let old = live.children(host)[0];
                live.remove(old);
            }
            live.append(host, kid(w));
            same_picture(&mut live, &built(size(300., 200.), holder(kid(w))), &format!("round {round} step {step}"));
        }
    }
}

fn rows_page(hidden: &[bool], pad: f32, widths: &[f32]) -> El {
    let rows = (0..hidden.len()).map(|i| {
        let row =
            div().flex_row().w(widths[i]).child(text(format!("row {i}"))).child(div().w(40.).child(text("value")));
        if hidden[i] { row.hidden() } else { row }
    });
    div().size_full().flex_col().p(pad).children(rows.collect::<Vec<_>>())
}

// 77f1e91, aa3321c: a row hidden and shown again, or removed from the dirty list too late, was drawn
// from a stale copy of its instances.
#[test]
fn rows_hidden_shown_moved_and_resized_look_like_a_page_built_with_that_state() {
    let mut rng = Rng(87);
    for round in 0..40 {
        let n = 60;
        let (mut hidden, mut pad, mut widths) = (vec![false; n], 0., vec![200.; n]);
        let mut live = built(size(400., 300.), rows_page(&hidden, pad, &widths));
        for step in 0..8 {
            for _ in 0..1 + rng.below(3) {
                let i = rng.below(n);
                match rng.below(3) {
                    0 => {
                        hidden[i] = !hidden[i];
                        let show = !hidden[i];
                        let row = live.children(live.root())[i];
                        live.set_style(row, |s| {
                            s.display = if show { style::Display::Flex } else { style::Display::None }
                        });
                    }
                    1 => {
                        pad = rng.below(10) as f32;
                        live.set_style(live.root(), |s| {
                            s.padding = style::Rect::all(style::LengthPercentage::Length(pad))
                        });
                    }
                    _ => {
                        widths[i] = 100. + rng.below(200) as f32;
                        let (w, row) = (widths[i], live.children(live.root())[i]);
                        live.set_style(row, |s| s.size.width = style::Dimension::Length(w));
                    }
                }
            }
            if rng.below(2) == 0 {
                live.prepare();
            }
            same_picture(
                &mut live,
                &built(size(400., 300.), rows_page(&hidden, pad, &widths)),
                &format!("round {round} step {step}"),
            );
        }
    }
}

// 094dc57: a press that restarted a finished fade left the children encoded at the old opacity.
#[test]
fn a_fading_layer_that_was_pressed_and_painted_ends_as_a_page_built_with_its_last_paint() {
    let mut rng = Rng(89);
    let card = |opacity: f32, bg: Color, child: Color| {
        let s = (Slot::default(), Slot::default());
        (
            div().size_full().child(
                div()
                    .w(100.)
                    .h(100.)
                    .layer()
                    .transition(ms(100))
                    .opacity(opacity)
                    .bg(bg)
                    .active_bg(rgb(0xff0000))
                    .slot(&s.0)
                    .child(div().w(50.).h(50.).bg(child).slot(&s.1)),
            ),
            s,
        )
    };
    for round in 0..60 {
        let (mut opacity, mut bg, mut child) = (1., rgb(0x112233), rgb(0x00ff00));
        let (el, (a, b)) = card(opacity, bg, child);
        let mut live = built(size(300., 200.), el);
        let (a, b) = (a.get().unwrap(), b.get().unwrap());
        for _ in 0..1 + rng.below(4) {
            match rng.below(5) {
                0 => {
                    opacity = rng.below(11) as f32 / 10.;
                    live.set_opacity(a, opacity);
                }
                1 => {
                    let now = live.now + ms(50 + rng.below(300) as u64);
                    live.advance_to(now);
                }
                2 => {
                    bg = rgb(rng.next() as u32 & 0xffffff);
                    live.set_bg(a, bg);
                }
                3 => {
                    child = rgb(rng.next() as u32 & 0xffffff);
                    live.set_bg(b, child);
                }
                _ => drop(live.dispatch(Event::MouseDown { pos: point(10., 10.) })),
            }
            if rng.below(2) == 0 {
                live.prepare();
            }
        }
        live.dispatch(Event::MouseExit);
        let end = live.now + Duration::from_secs(5);
        live.advance_to(end);
        live.prepare();
        live.prepare();
        let (el, _) = card(opacity, bg, child);
        same_picture(&mut live, &built(size(300., 200.), el), &format!("round {round}"));
    }
}

/// A backend that gives each glyph of a run a face of its own and a lift above the baseline,
/// and records the faces it is asked to draw.
struct Shaky {
    inner: FakeText,
    keys: Rc<std::cell::RefCell<Vec<GlyphKey>>>,
}

impl crate::text::TextBackend for Shaky {
    fn font(&mut self, spec: &crate::text::FontSpec) -> FontId {
        self.inner.font(spec)
    }
    fn shape(&mut self, font: FontId, size: f32, text: &str) -> crate::text::ShapedRun {
        let mut run = crate::text::ShapedRun::default();
        self.shape_into(font, size, text, &mut run);
        run
    }
    fn shape_into(&mut self, font: FontId, size: f32, text: &str, run: &mut crate::text::ShapedRun) {
        self.inner.shape_into(font, size, text, run);
        for (i, g) in run.glyphs.iter_mut().enumerate() {
            g.font = FontId(1 + (i % 3) as u32);
            g.y = (i % 5) as f32 * 1.3;
        }
    }
    fn glyph(&mut self, key: GlyphKey) -> Option<crate::text::AtlasGlyph> {
        self.keys.borrow_mut().push(key);
        self.inner.glyph(key)
    }
    fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]> {
        self.inner.mask(width, height, coverage)
    }
}

// d2c26a7: a glyph was drawn from the face of its run, not the face that has it (fallback fonts).
// 447851e: glyphs lost their lift above the baseline, so marks of Hindi and Arabic sat on it.
#[test]
fn a_glyph_is_drawn_from_its_own_face_and_at_its_own_height() {
    let mut rng = Rng(91);
    for _ in 0..20 {
        let (scale, count) = ([1., 2., 3.][rng.below(3)], 3 + rng.below(8));
        let t = "x".repeat(count);
        let keys = Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut u = Ui::new(
            Box::new(Shaky { inner: FakeText::default(), keys: keys.clone() }),
            size(800., 600.),
            scale,
            div().size_full().child(text(t)),
        );
        u.prepare();
        let mut fonts: Vec<u32> = keys.borrow().iter().map(|k| k.font.0).collect();
        fonts.sort();
        fonts.dedup();
        assert_eq!(fonts, (1..=count.min(3) as u32).collect::<Vec<_>>(), "every glyph asks for its own face");
        let ys: Vec<f32> = instances(&u)
            .into_iter()
            .flat_map(|(_, v)| v)
            .filter(|i| i.kind == KIND_GLYPH)
            .map(|i| i.rect[1])
            .collect();
        assert_eq!(ys.len(), count);
        for (i, y) in ys.iter().enumerate() {
            let lift = |i: usize| ((i % 5) as f32 * 1.3 * scale).round() / scale;
            assert!(
                (ys[0] - y - (lift(i) - lift(0))).abs() < 1e-3,
                "glyph {i} sits {} above the first, not {}",
                ys[0] - y,
                lift(i) - lift(0)
            );
        }
    }
}

// a6d1784: a text moved by a fraction of a pixel landed between device pixels and its letters drew unevenly.
#[test]
fn a_text_moved_by_a_fraction_keeps_its_glyphs_on_device_pixels_and_their_gaps() {
    let mut rng = Rng(93);
    for _ in 0..40 {
        let scale = [1., 2., 3.][rng.below(3)];
        let (dx, dy) = (rng.below(40) as f32 / 8. - 2., rng.below(40) as f32 / 8. - 2.);
        let glyphs = |el: El| {
            let u = Ui::new(Box::new(FakeText::default()), size(800., 600.), scale, div().size_full().child(el));
            let mut u = u;
            u.prepare();
            instances(&u)
                .into_iter()
                .flat_map(|(_, v)| v)
                .filter(|i| i.kind == KIND_GLYPH)
                .map(|i| i.rect)
                .collect::<Vec<_>>()
        };
        let (plain, moved) = (glyphs(text("abcdefg")), glyphs(text("abcdefg").translate(dx, dy)));
        assert_eq!(plain.len(), moved.len());
        for (m, p) in moved.iter().zip(&plain) {
            assert!(
                (m[0] * scale - (m[0] * scale).round()).abs() < 1e-3
                    && (m[1] * scale - (m[1] * scale).round()).abs() < 1e-3,
                "{m:?} is between device pixels at scale {scale}"
            );
            assert!(((m[0] - moved[0][0]) - (p[0] - plain[0][0])).abs() < 1e-3, "the gap between glyphs changed");
        }
    }
}

// 65aeb3d: a list on a container that was removed panicked.
#[test]
fn a_virtual_list_whose_container_goes_away_never_panics_and_stays_empty() {
    let mut rng = Rng(95);
    for _ in 0..40 {
        let mut u = ui(div().size_full());
        let container = u.append(u.root(), div().h(100.).overflow_y_scroll()).unwrap();
        u.prepare();
        let remove_first = rng.below(2) == 0;
        if remove_first {
            u.remove(container);
        }
        let mut list = crate::VirtualList::new(&mut u, container, rng.below(300), 10. + rng.below(40) as f32);
        for _ in 0..6 {
            match rng.below(4) {
                0 => u.remove(container),
                1 => list.set_count(&mut u, rng.below(300)),
                2 => {
                    list.update(&mut u, &mut |_, i| div().h(10. + (i % 5) as f32));
                }
                _ => {
                    u.prepare();
                }
            }
        }
        if remove_first {
            assert_eq!(list.items().count(), 0);
        }
    }
}

// 275bd6c: what a hover handler added, when a node came under a still pointer, was laid out one frame late.
#[test]
fn what_a_hover_handler_adds_has_its_place_in_the_frame_of_the_hover() {
    let mut rng = Rng(97);
    for round in 0..40 {
        let (w, h) = (10. + rng.below(80) as f32, 10. + rng.below(40) as f32);
        let added = Rc::new(std::cell::Cell::new(None));
        let a = added.clone();
        let mut u = ui(div().size_full());
        u.dispatch(Event::MouseMove { pos: point(30., 30.) });
        u.prepare();
        u.append(
            u.root(),
            div().absolute().left(20.).top(20.).w(100.).h(60.).on_hover(move |ui, id, on| {
                if on && a.get().is_none() {
                    a.set(ui.append(id, div().w(w).h(h)));
                }
            }),
        );
        u.prepare();
        let kid = added.get().expect("the handler ran");
        assert_eq!(u.layout_size(kid).map(|s| (s.w, s.h)), Some((w, h)), "round {round}");
    }
}

// a470ace, f8dd588: an overlay stayed open after its owner was removed.
#[test]
fn an_overlay_never_outlives_its_owner() {
    each_step(|w, seed| {
        if w.rng.below(4) == 0 {
            let owner = w.node();
            w.ui.open_overlay(
                div().absolute().left(5.).top(5.).w(20.).h(20.),
                Overlay { owner: Some(owner), ..Default::default() },
            );
        }
        w.ui.prepare();
        for o in w.ui.open_overlays.iter() {
            assert!(o.owner.is_none_or(|n| w.ui.is_live(n)), "seed {seed}: an overlay outlived its owner");
        }
    });
}

// 887bdd5: a scale or move on a child of a clipping parent moved the parent's cut with it.
#[test]
fn what_a_scaled_or_moved_child_of_a_clipping_parent_draws_stays_inside_the_parent() {
    let mut rng = Rng(99);
    for round in 0..60 {
        let (k, dx, dy) = ([0.4, 1., 2., 3.5][rng.below(4)], rng.below(120) as f32 - 60., rng.below(120) as f32 - 60.);
        let child =
            if rng.below(2) == 0 { div().scale(k).translate(dx, dy) } else { div().layer().scale(k).translate(dx, dy) };
        let u = ui(div().size_full().child(
            div()
                .absolute()
                .left(60.)
                .top(60.)
                .w(60.)
                .h(60.)
                .overflow_hidden()
                .child(child.w(60.).h(60.).child(div().size(60.).bg(rgb(0x00ff00)))),
        ));
        let parent = Rect::new(60., 60., 60., 60.);
        for r in drawn_areas(&u) {
            assert!(
                r.x >= parent.x - 0.01
                    && r.y >= parent.y - 0.01
                    && r.right() <= parent.right() + 0.01
                    && r.bottom() <= parent.bottom() + 0.01,
                "round {round}: scale {k} move {dx},{dy} draws {r:?}"
            );
        }
    }
}

// 887bdd5: the caret an input reports, for the IME, ignored the scale of the input.
#[test]
fn the_caret_an_input_reports_is_where_a_scaled_input_draws_it() {
    let mut rng = Rng(101);
    for _ in 0..30 {
        let k = [0.5, 1., 1.5, 2.][rng.below(4)];
        let slot = Slot::default();
        let mut u = ui(div()
            .size_full()
            .child(div().absolute().left(40.).top(30.).child(text_input("hello").w(120.).slot(&slot))));
        let id = slot.get().unwrap();
        u.focus(id);
        u.prepare();
        let plain = u.caret_rect(id).unwrap();
        u.set_paint(id, |p| p.transform.scale = k);
        u.prepare();
        let (scaled, b) = (u.caret_rect(id).unwrap(), u.bounds(id).unwrap());
        let c = b.center();
        assert!(
            (scaled.x - (c.x + (plain.x - c.x) * k)).abs() < 1e-2
                && (scaled.w - plain.w * k).abs() < 1e-2
                && (scaled.h - plain.h * k).abs() < 1e-2,
            "{plain:?} at scale {k} became {scaled:?}"
        );
    }
}

// c809514: an input that was scrolled kept its offset past the end when its box grew or its text shrank,
// and showed blank space.
#[test]
fn an_input_whose_box_grows_shows_its_text_from_the_top() {
    let mut rng = Rng(103);
    for round in 0..30 {
        let lines = 6 + rng.below(6);
        let text = (0..lines).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
        let (mut u, id) = input_page(0., &text, 100., 40.);
        let at = u.bounds(id).unwrap().center();
        u.dispatch(Event::Scroll { pos: at, delta: point(0., 1000.) });
        u.prepare();
        let tall = 40. * lines as f32 + rng.below(100) as f32;
        u.set_style(id, |s| s.size.height = style::Dimension::Length(tall));
        u.prepare();
        let f = u.resolve(u.children(id)[0]).unwrap();
        let top = u
            .layer_instances(u.nodes[f as usize].layer)
            .0
            .iter()
            .filter(|i| i.kind == KIND_GLYPH)
            .map(|i| i.rect[1])
            .fold(f32::MAX, f32::min);
        assert!(top >= -0.01, "round {round}: the text starts {top} above the box");
    }
}

// 3333731: a text with an underline or a line-through drew no rule when its line held only the ellipsis.
#[test]
fn a_ruled_text_draws_a_rule_whenever_it_draws_a_glyph_even_a_lone_ellipsis() {
    let mut rng = Rng(111);
    for round in 0..150 {
        let (w, px, word) =
            (rng.below(60) as f32, 10. + rng.below(12) as f32, ["gamma", "a bc", "x", "gamma delta"][rng.below(4)]);
        let el = match round % 4 {
            0 => text(word).underline(),
            1 => text(word).line_through(),
            2 => rich_text([span(word)]).underline(),
            _ => rich_text([span(word), span(" z")]).line_through(),
        };
        let el = match rng.below(3) {
            0 => el.truncate(),
            1 => el.truncate_middle(),
            _ => el.truncate_start(),
        };
        let u = ui(div().w(w).child(el.text_size(px)));
        let drawn: Vec<u32> = instances(&u).into_iter().flat_map(|(_, v)| v).map(|i| i.kind).collect();
        let (glyphs, rules) =
            (drawn.iter().filter(|&&k| k == KIND_GLYPH).count(), drawn.iter().filter(|&&k| k == KIND_QUAD).count());
        assert!(
            glyphs == 0 || rules > 0,
            "round {round}: {glyphs} glyphs and no rule at width {w}, size {px}, {word:?}"
        );
    }
}

/// A grid of one cell, `cell` px wide and high, in a page, with `child` in it. Gives the page and the child.
fn in_a_cell(child: El, cell: (f32, f32)) -> (Ui, NodeId) {
    let u = built(
        size(800., 600.),
        div().child(div().grid_columns([Track::Px(cell.0)]).grid_rows([Track::Px(cell.1)]).child(child)),
    );
    let child = u.children(u.children(u.root())[0])[0];
    (u, child)
}

// ce82722: a grid child with an aspect ratio clamped before it was given its other side, and stretched in height.
#[test]
fn a_grid_child_with_a_ratio_keeps_the_sides_it_states_and_derives_the_other_inside_its_limits() {
    let mut rng = Rng(113);
    for round in 0..300 {
        let ratio = [0.5, 1., 2., 3.][rng.below(4)];
        let mut limits = || {
            let (a, b) = (
                (rng.below(2) == 0).then(|| 10. + rng.below(90) as f32),
                (rng.below(2) == 0).then(|| 10. + rng.below(90) as f32),
            );
            match (a, b) {
                (Some(a), Some(b)) => (Some(a.min(b)), Some(a.max(b))),
                other => other,
            }
        };
        let (w_lim, h_lim) = (limits(), limits());
        let clamp = |v: f32, (lo, hi): (Option<f32>, Option<f32>)| v.max(lo.unwrap_or(0.)).min(hi.unwrap_or(f32::MAX));
        let (w, h, stated) = (10. + rng.below(90) as f32, 10. + rng.below(90) as f32, rng.below(4));
        let mut el = div().style(move |s| s.aspect_ratio = Some(ratio));
        el = if stated != 1 && stated != 3 { el.w(w) } else { el };
        el = if stated != 0 && stated != 3 { el.h(h) } else { el };
        for (limit, set) in [
            (w_lim.0, El::min_w as fn(El, f32) -> El),
            (w_lim.1, El::max_w),
            (h_lim.0, El::min_h),
            (h_lim.1, El::max_h),
        ] {
            if let Some(v) = limit {
                el = set(el, v);
            }
        }
        let (ew, eh) = match stated {
            0 => (clamp(w, w_lim), 0.),
            1 => (0., clamp(h, h_lim)),
            3 => (clamp(400., w_lim), 0.),
            _ => (clamp(w, w_lim), clamp(h, h_lim)),
        };
        let (ew, eh) = match stated {
            0 | 3 => (ew, clamp(ew / ratio, h_lim)),
            1 => (clamp(eh * ratio, w_lim), eh),
            _ => (ew, eh),
        };
        let (u, child) = in_a_cell(el, (400., 400.));
        let b = u.bounds(child).unwrap();
        assert!(
            (b.w - ew).abs() < 0.01 && (b.h - eh).abs() < 0.01,
            "round {round}: {}x{} is not {ew}x{eh}: ratio {ratio}, stated {stated}, w {w} {w_lim:?}, h {h} {h_lim:?}",
            b.w,
            b.h
        );
    }
}

// ce82722: an auto margin took room a small cell did not have, and put the child before the start of the cell.
#[test]
fn auto_margins_share_the_room_of_a_cell_and_never_put_a_child_before_its_start() {
    let mut rng = Rng(115);
    let aligns = [None, Some(style::AlignItems::START), Some(style::AlignItems::END), Some(style::AlignItems::CENTER)];
    for round in 0..300 {
        let (cell, kid) = (
            (20. + rng.below(100) as f32, 20. + rng.below(100) as f32),
            (10. + rng.below(110) as f32, 10. + rng.below(110) as f32),
        );
        let autos: [bool; 4] = std::array::from_fn(|_| rng.below(2) == 0);
        let (justify, align) = (aligns[rng.below(4)], aligns[rng.below(4)]);
        let side = |auto: bool| {
            if auto { style::LengthPercentageAuto::Auto } else { style::LengthPercentageAuto::Length(0.) }
        };
        let el = div().w(kid.0).h(kid.1).style(move |s| {
            s.margin = style::Rect {
                left: side(autos[0]),
                right: side(autos[1]),
                top: side(autos[2]),
                bottom: side(autos[3]),
            };
            (s.justify_self, s.align_self) = (justify, align);
        });
        let (u, child) = in_a_cell(el, cell);
        let b = u.bounds(child).unwrap();
        for (axis, at, room, size, (start, end)) in
            [("x", b.x, cell.0, kid.0, (autos[0], autos[1])), ("y", b.y, cell.1, kid.1, (autos[2], autos[3]))]
        {
            let count = start as u8 + end as u8;
            if count > 0 {
                let want = if start { (room - size).max(0.) / count as f32 } else { 0. };
                assert!(
                    (at - want).abs() < 0.01,
                    "round {round}: {axis} is {at}, not {want}: cell {cell:?}, child {kid:?}, auto {autos:?}"
                );
            }
        }
    }
}

// ce82722: `set_style` could not turn a grid into a flex container, hide it, or make it a grid again.
#[test]
fn a_grid_lays_out_as_the_display_it_was_last_given() {
    let mut rng = Rng(117);
    for round in 0..40 {
        let grid = div()
            .w(300.)
            .h(50.)
            .grid_columns([Track::Px(100.), Track::Px(100.)])
            .children([div().w(30.).h(10.), div().w(30.).h(10.)]);
        let mut u = built(size(800., 600.), div().child(grid));
        let grid = u.children(u.root())[0];
        for step in 0..5 {
            let display = [style::Display::Flex, style::Display::Block, style::Display::None][rng.below(3)];
            u.set_style(grid, |s| s.display = display);
            u.prepare();
            let second = u.bounds(u.children(grid)[1]).filter(|_| display != style::Display::None).map(|b| b.x);
            let (own, want) = (
                u.layout_size(grid),
                match display {
                    style::Display::Flex => Some(30.),
                    style::Display::Block => Some(100.),
                    _ => None,
                },
            );
            assert_eq!(second, want, "round {round} step {step}: {display:?}");
            assert_eq!(
                own == Some(size(0., 0.)),
                display == style::Display::None,
                "round {round} step {step}: {display:?} gives {own:?}"
            );
        }
    }
}

// ce82722, 815d9e6: a track of NaN or infinity was not equal to itself, so setting it again laid out again, and it broke the boxes.
#[test]
fn tracks_of_any_number_give_boxes_that_are_finite_and_setting_them_again_lays_nothing_out() {
    let mut rng = Rng(119);
    let numbers = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -7., 0., 25., 1e30];
    let tracks = |rng: &mut Rng| -> Vec<Track> {
        (0..1 + rng.below(4))
            .map(|_| match rng.below(3) {
                0 => Track::Px(numbers[rng.below(7)]),
                1 => Track::Fr(numbers[rng.below(7)]),
                _ => Track::Auto,
            })
            .collect()
    };
    for round in 0..120 {
        let (columns, rows) = (tracks(&mut rng), tracks(&mut rng));
        let mut u = built(
            size(400., 300.),
            div()
                .grid_columns(columns.clone())
                .grid_rows(rows)
                .gap(3.)
                .children((0..5).map(|i| div().h(10.).w(20. + i as f32))),
        );
        for n in all_nodes(&u) {
            let b = u.bounds(n).unwrap();
            assert!(
                [b.x, b.y, b.w, b.h].iter().all(|v| v.is_finite()) && b.w >= 0. && b.h >= 0.,
                "round {round}: {b:?} for {columns:?}"
            );
        }
        let root = u.root();
        u.set_grid_columns(root, columns.clone());
        u.layout();
        assert_eq!(u.work.nodes_laid_out, 0, "round {round}: the same tracks {columns:?} laid out again");
    }
}

// ce82722: a child could span a million rows, and the grid made them all.
#[test]
fn a_child_spans_at_most_a_thousand_rows() {
    let mut rng = Rng(121);
    for _ in 0..20 {
        let n = 1 + rng.below(30_000);
        let u = built(size(800., 600.), div().grid_cols(1).gap_y(1.).child(div().row_span(n)));
        assert_eq!(u.layout_size(u.root()).unwrap().h, (n.min(1000) - 1) as f32, "a span of {n}");
    }
}

// 815d9e6: `justify-content` did nothing in a grid, and auto tracks kept the size of their content in a room that was larger.
#[test]
fn a_grid_places_its_columns_as_justify_content_says_and_stretches_auto_columns_over_what_is_left() {
    use crate::style::AlignContent as A;
    let mut rng = Rng(123);
    let modes = [
        None,
        Some(A::START),
        Some(A::END),
        Some(A::CENTER),
        Some(A::SPACE_BETWEEN),
        Some(A::SPACE_AROUND),
        Some(A::SPACE_EVENLY),
        Some(A::STRETCH),
    ];
    for round in 0..400 {
        let (n, gap) = (1 + rng.below(4), rng.below(3) as f32 * 4.);
        let widths: Vec<(bool, f32)> = (0..n).map(|_| (rng.below(3) == 0, 20. + rng.below(50) as f32)).collect();
        let used = widths.iter().map(|w| w.1).sum::<f32>() + gap * (n - 1) as f32;
        let (room, mode) = (used + rng.below(150) as f32, rng.below(8));
        let columns = widths.iter().map(|&(auto, w)| if auto { Track::Auto } else { Track::Px(w) });
        let kids = widths.iter().map(|&(auto, w)| if auto { div().w(w).h(10.) } else { div().h(10.) });
        let content = modes[mode];
        let grid = div()
            .w(room)
            .h(40.)
            .grid_columns(columns)
            .gap_x(gap)
            .style(move |s| s.justify_content = content.unwrap_or(s.justify_content))
            .children(kids);
        let u = built(size(800., 600.), div().child(grid));
        let (free, autos) = (room - used, widths.iter().filter(|w| w.0).count());
        let stretch = matches!(mode, 0 | 7) && autos > 0;
        let (lead, between) = match mode {
            3 => (free / 2., 0.),
            2 => (free, 0.),
            4 if n > 1 => (0., free / (n - 1) as f32),
            5 => (free / (2. * n as f32), free / n as f32),
            6 => (free / (n + 1) as f32, free / (n + 1) as f32),
            _ => (0., 0.),
        };
        let mut at = lead;
        for (i, (&kid, &(auto, w))) in u.children(u.children(u.root())[0]).iter().zip(&widths).enumerate() {
            let x = u.bounds(kid).unwrap().x;
            assert!(
                (x - at).abs() < 0.01,
                "round {round}, mode {mode}: column {i} starts at {x}, not {at}: widths {widths:?}, gap {gap}, room {room}"
            );
            at += w + gap + between + if stretch && auto { free / autos as f32 } else { 0. };
        }
    }
}

// f17d782: an icon with a side larger than a mask atlas asked for gigabytes to be rasterized.
#[test]
fn an_icon_wider_than_a_mask_atlas_draws_nothing_and_a_small_one_is_drawn() {
    let mut rng = Rng(125);
    for round in 0..24 {
        let (w, scale) = ([3 + rng.below(30), 1500 + rng.below(3500)][round % 2] as f32, [1., 2.][rng.below(2)]);
        let mut u = icon_ui(div().size_full(), scale);
        let id = u.add_icon(square_icon());
        u.append(u.root(), icon(id).w(w));
        u.prepare();
        let (drawn, device) = (icon_drawn(&u).len(), w * scale);
        assert!(device <= 4095. || drawn == 0, "round {round}: an icon {device} device px wide is drawn");
        assert!(device >= 1000. || drawn > 0, "round {round}: an icon {device} device px wide is not drawn");
    }
}

// d2744d1: a rectangle with a side near `usize::MAX` overflowed `allocate`: a panic in debug, a wrong place in release.
#[test]
fn a_shelf_atlas_gives_a_place_inside_its_square_or_none_whatever_the_sides() {
    let mut rng = Rng(127);
    let side = |rng: &mut Rng| match rng.below(4) {
        0 => usize::MAX - rng.below(3),
        1 => usize::MAX / 2 + rng.below(3),
        _ => rng.below(40),
    };
    for round in 0..300 {
        let square = [usize::MAX - rng.below(2), 16 + rng.below(100), usize::MAX / 2][rng.below(3)];
        let mut shelves = crate::shelves::Shelves::new(square);
        for _ in 0..6 {
            let (w, h) = (side(&mut rng), side(&mut rng));
            if let Some((x, y)) = shelves.allocate(w, h) {
                assert!(
                    x.checked_add(w).is_some_and(|r| r <= square) && y.checked_add(h).is_some_and(|b| b <= square),
                    "round {round}: {w}x{h} at {x},{y} in {square}"
                );
            }
        }
    }
}

// 01c09ae: parsing a key lower-cased its character, so a key written and read again was another key.
#[test]
fn a_key_written_and_read_again_is_the_same_key() {
    let mut rng = Rng(129);
    let chars = ['a', 'Z', 'Q', 'p', '\u{e9}', '\u{c9}', '\u{3a3}', '1', '-', '=', '/'];
    for round in 0..500 {
        let name = if rng.below(3) == 0 {
            KEY_NAMES[rng.below(KEY_NAMES.len())].to_string()
        } else {
            chars[rng.below(chars.len())].to_string()
        };
        let key = Key {
            name,
            shift: rng.below(2) == 0,
            control: rng.below(2) == 0,
            option: rng.below(2) == 0,
            command: rng.below(2) == 0,
        };
        assert_eq!(key.to_string().parse::<Key>().ok().as_ref(), Some(&key), "round {round}: {key} did not read back");
    }
}

// f17d782: a handler that removed its own node left its id in `metric_nodes`.
#[test]
fn metric_handlers_that_remove_nodes_leave_no_dead_id_behind() {
    for seed in 1..=SEEDS {
        let mut w = world(seed);
        let (root, kill) = (w.ui.root(), Rc::new(std::cell::Cell::new(false)));
        for step in 0..STEPS {
            kill.set(false);
            let k = kill.clone();
            let boxed =
                w.ui.append(
                    root,
                    div()
                        .w(50.)
                        .h(50.)
                        .overflow_y_scroll()
                        .on_scroll_metrics(move |ui, id, _| {
                            if k.get() {
                                ui.remove(id)
                            }
                        })
                        .child(div().h(200.)),
                )
                .unwrap();
            w.ui.prepare();
            kill.set(w.rng.below(2) == 0);
            let h = 20. + w.rng.below(60) as f32;
            w.ui.set_style(boxed, |s| s.size.height = style::Dimension::Length(h));
            w.churn();
            let stale = w.ui.metric_nodes.iter().filter(|id| w.ui.resolve(**id).is_none()).count();
            assert_eq!(stale, 0, "seed {seed} step {step}: {stale} dead ids in metric_nodes");
        }
    }
}

// f17d782: a percent of a content box made negative by padding gave a box of negative size.
#[test]
fn no_box_is_negative_where_percent_limits_meet_padding_and_borders_in_a_short_window() {
    let mut rng = Rng(131);
    for round in 0..400 {
        let pct = [0.1, 0.25, 0.5, 1.][rng.below(4)];
        let (kind_row, kind_col, vh) = (rng.below(4), rng.below(4), 1. + rng.below(80) as f32);
        let set = |kind: usize, s: &mut style::Style| match kind {
            0 => s.size.height = style::Dimension::Percent(pct),
            1 => s.min_size.height = style::LengthPercentageAuto::Percent(pct),
            2 => s.max_size.height = style::LengthPercentageAuto::Percent(pct),
            _ => {}
        };
        let column = div()
            .w(40. + rng.below(40) as f32)
            .flex_col()
            .border(rng.below(3) as f32)
            .style(move |s| set(kind_col, s))
            .child(div().h(rng.below(30) as f32));
        let row = div()
            .p(rng.below(14) as f32)
            .flex()
            .h(20. + rng.below(100) as f32)
            .style(move |s| set(kind_row, s))
            .child(column);
        let mut u = Ui::new(Box::new(FakeText::default()), size(800., vh), 1., div().size_full().flex_col().child(row));
        u.prepare();
        for n in all_nodes(&u) {
            let b = u.bounds(n).unwrap();
            assert!(
                b.w >= 0. && b.h >= 0.,
                "round {round}: {b:?}: row {kind_row}, column {kind_col}, {pct}, window {vh}"
            );
        }
    }
}

// ce82722: the sums of many lanes were made in f32 and drifted, so spanning children did not add up to their height.
#[test]
fn children_that_span_rows_add_up_to_the_height_they_ask_for() {
    let mut rng = Rng(133);
    for round in 0..12 {
        let (n, rows, h) = (60 + rng.below(500), 1 + rng.below(5), 3 + rng.below(30));
        let u = built(size(800., 600.), div().grid_cols(1).children((0..n).map(|_| div().row_span(rows).h(h as f32))));
        let got = u.layout_size(u.root()).unwrap().h;
        assert!((got - (n * h) as f32).abs() < 0.01, "round {round}: {n} children of {h} over {rows} rows give {got}");
    }
}

// f17d782, f7fb258: a number that is not finite set through a builder, a hover state or an enter paint reached the frame.
#[test]
fn bad_numbers_given_through_builders_leave_a_frame_of_finite_numbers() {
    let mut rng = Rng(135);
    let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    for round in 0..60 {
        let v = bad[rng.below(3)];
        let el = match round % 4 {
            0 => div().w(40.).h(40.).bg(rgb(0xff0000)).style(move |s| s.size.width = style::Dimension::Length(v)),
            1 => div().w(40.).h(40.).bg(rgb(0xff0000)).hover_shadow(rgb(0), point(v, v), v, v),
            2 => div().w(40.).h(40.).bg(rgb(0xff0000)).hover_translate(v, v),
            _ => div().w(40.).h(40.).bg(rgb(0xff0000)).enter_from(move |p| {
                p.opacity = v;
                p.radius = Corners::all(v);
            }),
        };
        let mut u = built(size(800., 600.), div().size_full().child(el));
        let kid = u.children(u.root())[0];
        let at = u.bounds(kid).unwrap().center();
        u.dispatch(Event::MouseMove { pos: at });
        u.advance_to(u.now + Duration::from_millis(50));
        u.prepare();
        crate::invariants_tests::check_invariants(&u);
    }
}
