//! Boxes that a shader of their own fills: what the core asks the renderer for, and how their time goes.

use std::time::{Duration, Instant};

use crate::scene::{DrawItem, Instance, KIND_QUAD, KIND_SHADER, KIND_SHADER_MORE};
use crate::text::FakeText;
use crate::*;

pub(crate) static SEA: Shader = Shader { name: "sea", spirv: &[], dxbc: &[], metal: "", wgsl: "" };
pub(crate) static SKY: Shader = Shader { name: "sky", spirv: &[], dxbc: &[], metal: "", wgsl: "" };

const RED: Color = rgb(0xff0000);
const COLORS: [Color; 4] = [RED, rgb(0x00ff00), rgba(0x0000ff80), Color::WHITE];

fn sea() -> ShaderFill {
    ShaderFill::new(&SEA, COLORS, [1., 2., 3., 4.])
}

/// A page of 200 by 200 whose clock the test moves.
struct Page {
    ui: Ui,
    now: Instant,
}

impl Page {
    fn new(root: El) -> Page {
        let mut page =
            Page { ui: Ui::new(Box::new(FakeText::default()), size(200., 200.), 1., root), now: Instant::now() };
        page.after(0);
        page
    }

    /// Draws a frame `millis` later. Whether it wants another one.
    fn after(&mut self, millis: u64) -> bool {
        self.now += Duration::from_millis(millis);
        self.ui.start_frame(self.now);
        self.ui.prepare();
        self.ui.wants_frame()
    }

    fn item(&self) -> DrawItem {
        let items: Vec<_> = self.ui.plan().iter().filter(|i| i.shader.is_some()).copied().collect();
        assert_eq!(items.len(), 1, "one shader");
        items[0]
    }

    fn halves(&self) -> [Instance; 2] {
        let item = self.item();
        assert_eq!(item.len, 2);
        let drawn = &self.ui.layer_instances(item.layer).0[item.start as usize..][..2];
        [drawn[0], drawn[1]]
    }

    fn time(&self) -> f32 {
        self.halves()[0].data[0]
    }

    fn near(&self) -> f32 {
        self.halves()[0].data[3].floor()
    }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn a_shader_is_drawn_by_a_call_of_its_own_between_the_fill_and_the_border() {
    let page = Page::new(
        div()
            .size_full()
            .bg(RED)
            .border(2.)
            .border_color(Color::BLACK)
            .rounded(10.)
            .bg_shader(sea().start(7.))
            .child(div().size(9.).bg(RED)),
    );
    let kinds: Vec<Vec<u32>> = (page.ui.plan().iter())
        .map(|i| {
            page.ui.layer_instances(i.layer).0[i.start as usize..][..i.len as usize].iter().map(|i| i.kind).collect()
        })
        .collect();
    assert_eq!(kinds, [vec![KIND_QUAD], vec![KIND_SHADER, KIND_SHADER_MORE], vec![KIND_QUAD, KIND_QUAD]]);
    assert_eq!(page.item().shader, Some(&SEA));
    let [a, b] = page.halves();
    assert_eq!((a.rect, b.rect), ([2., 2., 196., 196.], [2., 2., 196., 196.]));
    assert_eq!((a.border, b.border), (8., 1.), "the radius inside the border, and the scale");
    assert_eq!((a.data, b.data), ([7., 0., 0., 0.5], [1., 2., 3., 4.]), "opaque, and no pointer");
    assert_eq!([a.color, a.border_color, b.color, b.border_color], [0xff0000ff, 0xff00ff00, 0x80ff0000, 0xffffffff]);
}

#[test]
fn its_time_goes_with_the_frames_and_asks_for_the_next() {
    let mut page = Page::new(div().size_full().bg_shader(sea().speed(2.)));
    assert!(page.ui.wants_frame(), "the first frame asks for the second");
    assert!(page.after(16));
    assert!(close(page.time(), 0.032));
    page.after(16);
    assert!(close(page.time(), 0.064));
    // Nothing was drawn for a minute, as the window was hidden: it goes on from where it was.
    page.after(60_000);
    assert!(close(page.time(), 0.264), "{}", page.time());
}

#[test]
fn a_frame_of_it_patches_and_encodes_nothing() {
    let mut page = Page::new(div().size_full().bg_shader(sea()).child(div().size(9.).bg(RED)));
    page.after(16);
    let stats = page.ui.stats();
    assert_eq!((stats.layers_encoded, stats.patches), (0, 1), "{stats:?}");
}

#[test]
fn it_rests_under_reduced_motion_at_speed_0_and_where_nobody_sees_it() {
    let still = |root: El| {
        let mut page = Page::new(root);
        page.after(16);
        assert!(!page.after(16), "it wants a frame");
        page
    };
    assert!(close(still(div().size_full().bg_shader(sea().speed(0.).start(3.))).time(), 3.));
    still(div().size_full().child(div().hidden().child(div().size(50.).bg_shader(sea()))));
    still(div().size_full().child(div().absolute().left(300.).size(50.).bg_shader(sea())));
    still(div().size_full().child(div().opacity(0.).child(div().size(50.).bg_shader(sea()))));

    let mut page = Page::new(div().size_full().bg_shader(sea().start(5.)));
    page.ui.set_reduced_motion(true);
    page.after(16);
    assert!(!page.after(16));
    let time = page.time();
    page.ui.set_reduced_motion(false);
    page.after(16);
    page.after(16);
    assert!(close(page.time(), time + 0.016), "it goes on from where it rested");
}

#[test]
fn a_page_that_scrolls_it_away_lets_it_rest_and_brings_it_back() {
    let slot = Slot::default();
    let tall = div().h(150.).flex_shrink_0().bg_shader(sea());
    let list = div().size_full().overflow_y_scroll().flex_col().slot(&slot);
    let mut page = Page::new(div().size_full().child(list.child(tall).child(div().h(900.).flex_shrink_0())));
    assert!(page.after(16));
    let list = slot.get().unwrap();
    page.ui.scroll_to(list, 400.);
    page.after(16);
    page.after(16);
    assert!(!page.after(16), "it is scrolled away");
    page.ui.scroll_to(list, 100.);
    page.after(16);
    assert!(page.after(16));
}

#[test]
fn a_limit_of_frames_waits_for_the_next_one_and_keeps_the_time() {
    let mut page = Page::new(div().size_full().bg_shader(sea().max_fps(20.)));
    assert!(!page.ui.wants_frame(), "no frame before its time");
    let wait = |page: &Page| page.ui.next_wake().unwrap().duration_since(page.now).as_micros();
    assert_eq!(wait(&page), 50_000);
    // Frames for something else do not move it.
    page.after(16);
    assert_eq!(page.time(), 0.);
    assert_eq!(wait(&page), 34_000);
    page.after(34);
    assert!(close(page.time(), 0.05));
}

#[test]
fn a_limit_of_few_frames_does_not_slow_its_time() {
    for fps in [0.5, 5., 9.] {
        let mut page = Page::new(div().size_full().bg_shader(sea().max_fps(fps)));
        for _ in 0..3 {
            // A little late, as a display is.
            page.after((1000. / fps) as u64 + 16);
        }
        let real = 3. * (1. / fps + 0.016);
        assert!((page.time() - real).abs() < 0.005, "{fps} a second: {} and not {real}", page.time());
    }
}

#[test]
fn the_pointer_wakes_no_shader_that_nobody_sees() {
    let slot = Slot::default();
    let follows = || div().w_full().h(100.).flex_shrink_0().bg_shader(sea().speed(0.).follow_pointer(true));
    let list = div().size_full().overflow_y_scroll().slot(&slot);
    let away = list.child(div().h(600.).flex_shrink_0()).child(follows());
    let hidden = div().size_full().child(follows().hidden());
    for (root, name) in [(away, "scrolled away"), (hidden, "hidden"), (follows().opacity(0.), "clear")] {
        let mut page = Page::new(root);
        page.after(16);
        assert!(!page.after(16));
        page.ui.dispatch(Event::MouseMove { pos: point(50., 60.) });
        assert!(!page.ui.wants_frame(), "{name}");
        let Some(list) = slot.get().filter(|_| name == "scrolled away") else { continue };
        page.ui.scroll_to(list, 600.);
        while page.after(16) {}
        page.ui.dispatch(Event::MouseMove { pos: point(60., 150.) });
        assert!(page.ui.wants_frame(), "it is back");
    }
}

#[test]
fn the_pointer_is_followed_smoothly_and_forgotten() {
    let mut page = Page::new(div().size_full().bg_shader(sea().speed(0.).follow_pointer(true)));
    page.after(16);
    assert!(!page.after(16), "without the pointer it rests");
    page.ui.dispatch(Event::MouseMove { pos: point(50., 60.) });
    page.after(16);
    page.after(16);
    let [first, _] = page.halves();
    assert_eq!(first.data[1..3], [50., 60.], "it comes in where the pointer does");
    assert!(page.near() > 0. && page.near() < 100.);
    page.ui.dispatch(Event::MouseMove { pos: point(150., 60.) });
    page.after(16);
    let x = page.halves()[0].data[1];
    assert!(x > 50. && x < 100., "{x}");
    while page.after(16) {}
    assert_eq!(page.halves()[0].data[1..3], [150., 60.]);
    assert_eq!(page.near(), 255.);
    page.ui.dispatch(Event::MouseExit);
    page.after(16);
    while page.after(16) {}
    assert_eq!(page.near(), 0.);
}

#[test]
fn another_shader_takes_the_place_of_the_first_and_none_takes_it_away() {
    let mut page = Page::new(div().size_full().bg_shader(sea()));
    let root = page.ui.root();
    page.after(16);
    page.ui.set_paint(root, |p| p.shader.as_mut().unwrap().shader = &SKY);
    page.after(16);
    assert_eq!(page.item().shader, Some(&SKY));
    page.ui.set_paint(root, |p| p.shader = None);
    page.after(16);
    assert!(page.ui.plan().iter().all(|i| i.shader.is_none()));
    assert!(!page.after(16));
    page.ui.set_paint(root, |p| p.shader = Some(Box::new(sea().start(1.))));
    page.after(16);
    page.after(16);
    assert!(close(page.time(), 1.016), "a new one begins at its start");
}

#[test]
fn its_colours_ease_and_its_scale_is_told_apart_from_its_size() {
    let slot = Slot::default();
    let boxed = div().slot(&slot).size(100.).transition(Timing::ease(Duration::from_millis(100), Curve::Linear));
    let mut page = Page::new(div().size_full().child(boxed.bg_shader(sea())));
    let id = slot.get().unwrap();
    page.ui.set_paint(id, |p| p.shader.as_mut().unwrap().colors[0] = Color::BLACK);
    page.after(0);
    page.after(50);
    let red = page.halves()[0].color & 0xff;
    assert!((120..136).contains(&red), "{red}");
    page.after(100);
    page.ui.set_paint(id, |p| p.transform.scale = 0.5);
    page.after(0);
    page.after(200);
    let [a, b] = page.halves();
    assert_eq!((a.rect, b.rect, b.border), ([25., 25., 50., 50.], [25., 25., 50., 50.], 0.5));
}

#[test]
fn numbers_that_are_not_finite_count_as_0() {
    let bad = ShaderFill::new(&SEA, COLORS, [f32::NAN, 1., f32::INFINITY, 2.]).speed(f32::NAN).start(f32::INFINITY);
    let mut page = Page::new(div().size_full().bg_shader(bad));
    page.after(16);
    let [a, b] = page.halves();
    assert_eq!((a.data[0], b.data), (0., [0., 1., 0., 2.]));
    let root = page.ui.root();
    page.ui.set_paint(root, |p| p.shader.as_mut().unwrap().params = [f32::NAN; 4]);
    page.after(16);
    assert_eq!(page.halves()[1].data, [0.; 4]);
}

#[test]
fn its_clock_turns_round_without_a_jump() {
    let at = |clock: f64| crate::shader::turned_clock(clock);
    assert_eq!((at(0.), at(3600.), at(7200.)), (0., 3600., 0.));
    assert!(close(at(3601.), 3599.) && close(at(-1.), 1.));
}
