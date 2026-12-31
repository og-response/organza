//! Helpers for the widget tests: a headless window and the input that drives it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::scene::Instance;
use organza::text::FakeText;
use organza::{
    AccessNode, El, Event, Icon, IconId, Image, ImageId, Key, NodeId, Point, Rect, Ui, div, icons, point, size,
};

/// A window of 400 by 300 with `root` as its page, laid out once. It has the icon that [`an_icon`]
/// names, and the image of [`an_image`].
pub(crate) fn ui_with(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., div().size_full().child(root));
    add_icon(&mut ui);
    add_image(&mut ui);
    ui.prepare();
    ui
}

/// Two windows with what `el` gives. Their pages differ, so the ids of its nodes in one are those of other nodes in the
/// other one.
pub(crate) fn two_windows(el: impl Fn() -> El) -> [Ui; 2] {
    let mut windows = [0, 5].map(|before| {
        let others = (0..before).map(|_| div().h(1.));
        ui_with(div().flex_col().children(others).child(el()))
    });
    windows.iter_mut().for_each(settle);
    windows
}

/// Has each window do what the pages of others asked of it, as after an event, and then a frame.
pub(crate) fn hear(windows: &mut [Ui]) {
    let tasks: Vec<_> = windows.iter_mut().flat_map(Ui::take_window_tasks).collect();
    for (id, task) in tasks {
        task(windows.iter_mut().find(|ui| ui.window_id() == id).expect("an open window"));
    }
    windows.iter_mut().for_each(settle);
}

fn add_icon(ui: &mut Ui) -> IconId {
    ui.add_icon(Icon::from_svg(icons::CLOSE).expect("a valid icon"))
}

/// The icon that each window of [`ui_with`] has: ids count from the first icon of a window.
pub(crate) fn an_icon() -> IconId {
    add_icon(&mut Ui::new(Box::new(FakeText::default()), size(1., 1.), 1., div()))
}

/// Gives the window an image of two pixels. The first one of any window has the same id.
pub(crate) fn add_image(ui: &mut Ui) -> ImageId {
    ui.add_image(Image::new(2, 1, vec![255; 8]).expect("a valid image"))
}

/// The image that each window of [`ui_with`] has.
pub(crate) fn an_image() -> ImageId {
    add_image(&mut Ui::new(Box::new(FakeText::default()), size(1., 1.), 1., div()))
}

/// The first child of the page, which is the widget under test.
pub(crate) fn widget(ui: &Ui) -> NodeId {
    ui.children(ui.root())[0]
}

/// The child `index` of `id`.
pub(crate) fn child(ui: &Ui, id: NodeId, index: usize) -> NodeId {
    ui.children(id)[index]
}

/// The centre of a node's box in the window.
pub(crate) fn centre(ui: &Ui, id: NodeId) -> Point {
    let b = ui.bounds(id).expect("laid out");
    point(b.x + b.w / 2., b.y + b.h / 2.)
}

/// A press at `p`, then a frame.
pub(crate) fn press(ui: &mut Ui, p: Point) {
    ui.dispatch(Event::MouseDown { pos: p });
    ui.prepare();
}

/// A release at `p`, then a frame.
pub(crate) fn release(ui: &mut Ui, p: Point) {
    ui.dispatch(Event::MouseUp { pos: p });
    ui.prepare();
}

/// A press and a release at `p`.
pub(crate) fn click(ui: &mut Ui, p: Point) {
    press(ui, p);
    release(ui, p);
}

/// A move to `p`, then a frame.
pub(crate) fn move_to(ui: &mut Ui, p: Point) {
    ui.dispatch(Event::MouseMove { pos: p });
    ui.prepare();
}

/// A move to `p`, where the pointer rests until what waits for that has come.
pub(crate) fn rest_at(ui: &mut Ui, p: Point) {
    move_to(ui, p);
    settle(ui);
    settle(ui);
}

/// A key press, then a frame. Returns whether a handler used it.
pub(crate) fn key(ui: &mut Ui, name: &str) -> bool {
    let used = ui.key(&Key { name: name.into(), ..Default::default() });
    ui.prepare();
    used
}

/// Moves the focus to the next focusable node, as Tab does, then a frame.
pub(crate) fn tab(ui: &mut Ui) {
    ui.focus_next();
    ui.prepare();
}

/// Whether some drawn box sits at `id`'s box, to the device pixel, with the border colour `color`.
pub(crate) fn border_is(ui: &Ui, id: NodeId, color: organza::Color) -> bool {
    border_is_from(ui, id, color, point(0., 0.))
}

/// As [`border_is`], for a box drawn in a scroll layer: its instances are
/// relative to the layer's origin `from`, which is the scroll container's box.
pub(crate) fn border_is_from(ui: &Ui, id: NodeId, color: organza::Color, from: Point) -> bool {
    let b = ui.bounds(id).expect("laid out");
    let rect = [b.x - from.x, b.y - from.y, b.w, b.h];
    let near = |a: [f32; 4]| a.iter().zip(rect).all(|(x, y)| (x - y).abs() <= 1.);
    (0..ui.layer_slots() as u32)
        .filter(|&l| ui.layer_live(l))
        .any(|l| ui.layer_instances(l).0.iter().any(|i| near(i.rect) && i.border_color == color.pack_premul()))
}

/// A press and a release at the centre of `id`.
pub(crate) fn click_on(ui: &mut Ui, id: NodeId) {
    let p = centre(ui, id);
    click(ui, p);
}

/// Whether any drawn instance carries `color` as its fill or its border.
pub(crate) fn focus_drawn(ui: &Ui, color: organza::Color) -> bool {
    let packed = color.pack_premul();
    (0..ui.layer_slots() as u32)
        .filter(|&l| ui.layer_live(l))
        .any(|l| ui.layer_instances(l).0.iter().any(|i| i.border_color == packed || i.color == packed))
}

/// All that is drawn in the window, in no order.
pub(crate) fn all_drawn(ui: &Ui) -> Vec<String> {
    let mut drawn: Vec<_> = (0..ui.layer_slots() as u32)
        .filter(|&l| ui.layer_live(l))
        // A text that became shorter leaves places with nothing in them.
        .flat_map(|l| ui.layer_instances(l).0.iter().filter(|i| i.rect != [0.; 4]).map(|i| format!("{i:?}")))
        .collect();
    drawn.sort();
    drawn
}

/// The corner radius of the focus ring of `color` drawn `d` px around `id`'s box, if there is one.
pub(crate) fn ring_around(ui: &Ui, id: NodeId, color: organza::Color, d: f32) -> Option<f32> {
    let b = ui.bounds(id).expect("laid out");
    let rect = [b.x - d, b.y - d, b.w + 2. * d, b.h + 2. * d];
    let near = |a: [f32; 4]| a.iter().zip(rect).all(|(x, y)| (x - y).abs() <= 1.);
    let packed = color.pack_premul();
    (0..ui.layer_slots() as u32)
        .filter(|&l| ui.layer_live(l))
        .flat_map(|l| ui.layer_instances(l).0.iter())
        .find(|i| near(i.rect) && i.border_color == packed)
        .map(|i| i.data[0])
}

/// Whether a focus ring of `color` surrounds `id`'s box, 2 px out.
pub(crate) fn ring_is(ui: &Ui, id: NodeId, color: organza::Color) -> bool {
    ring_around(ui, id, color, 2.).is_some()
}

/// Whether a drawn box sits at `id`'s box, to the device pixel, filled with `color`.
pub(crate) fn filled_with(ui: &Ui, id: NodeId, color: organza::Color) -> bool {
    filled_with_from(ui, id, color, point(0., 0.))
}

/// As [`filled_with`], for a box in the scroll container whose box is at `from`.
pub(crate) fn filled_with_from(ui: &Ui, id: NodeId, color: organza::Color, from: Point) -> bool {
    let b = ui.bounds(id).expect("laid out");
    let rect = [b.x - from.x, b.y - from.y, b.w, b.h];
    let near = |a: [f32; 4]| a.iter().zip(rect).all(|(x, y)| (x - y).abs() <= 1.);
    let packed = color.pack_premul();
    (0..ui.layer_slots() as u32)
        .filter(|&l| ui.layer_live(l))
        .any(|l| ui.layer_instances(l).0.iter().any(|i| near(i.rect) && i.color == packed))
}

/// The centre of `id` as it is drawn when its parent `wrapper` is scaled by 2
/// about its centre. Its layout box is not scaled, so this maps it.
pub(crate) fn drawn_centre_at_2(ui: &Ui, wrapper: NodeId, id: NodeId) -> Point {
    let (c, p) = (centre(ui, wrapper), centre(ui, id));
    point(c.x + (p.x - c.x) * 2., c.y + (p.y - c.y) * 2.)
}

/// The values that an `on_change` was called with.
pub(crate) type Log<T> = Rc<RefCell<Vec<T>>>;

/// An `on_change` that writes down what it is called with.
pub(crate) fn logging<T: 'static>(log: &Log<T>) -> impl FnMut(&mut Ui, T) + 'static {
    let log = log.clone();
    move |_, value| log.borrow_mut().push(value)
}

/// Runs frames until every movement has ended.
pub(crate) fn settle(ui: &mut Ui) {
    let start = Instant::now();
    ui.advance_to(start);
    ui.prepare();
    ui.advance_to(start + Duration::from_secs(1));
    ui.prepare();
    ui.prepare();
}

/// Runs frames at 60 a second for three seconds from `now` on, which moves on with them.
pub(crate) fn run_on(ui: &mut Ui, now: &mut Instant) {
    for _ in 0..180 {
        *now += Duration::from_micros(16_667);
        ui.advance_to(*now);
        ui.prepare();
    }
}

const FRAME: Duration = Duration::from_micros(16_667);

/// A page that a clock of its own drives.
pub(crate) struct Film {
    pub ui: Ui,
    pub now: Instant,
}

impl Film {
    /// The clock runs before `el` is there, so each film of it is the same.
    pub fn of(el: El) -> Film {
        Film::with_motion(el, false)
    }

    pub fn with_motion(el: El, reduced: bool) -> Film {
        let mut film = Film { ui: ui_with(div()), now: Instant::now() };
        film.ui.set_reduced_motion(reduced);
        film.go(0.);
        let root = film.ui.root();
        film.ui.clear_children(root);
        film.ui.append(root, el);
        film.go(0.);
        film
    }

    /// Draws the frames of so many seconds, 60 in each.
    pub fn go(&mut self, secs: f32) {
        for _ in 0..=(secs * 60.) as usize {
            self.ui.start_frame(self.now);
            self.ui.prepare();
            self.now += FRAME;
        }
    }

    /// Draws until nothing moves, and returns how many frames that took.
    pub fn rest(&mut self) -> usize {
        let mut frames = 0;
        while self.ui.wants_frame() {
            self.go(0.);
            frames += 1;
            assert!(frames < 600, "it does not come to rest");
        }
        frames
    }

    /// Whether nothing wakes it before the next event.
    pub fn sleeps(&self) -> bool {
        !self.ui.wants_frame() && self.ui.next_wake().is_none()
    }

    pub fn point_at(&mut self, x: f32, y: f32) {
        self.ui.dispatch(Event::MouseMove { pos: point(x, y) });
    }

    pub fn drawn(&self, wanted: impl Fn(&Instance) -> bool) -> Vec<Instance> {
        let layers = (0..self.ui.layer_slots() as u32).filter(|&l| self.ui.layer_live(l));
        let of = |l| {
            self.ui.layer_instances(l).0.iter().filter(|i| i.rect[2] > 0. && wanted(i)).copied().collect::<Vec<_>>()
        };
        layers.flat_map(of).collect()
    }

    /// What a screen reader finds under this name.
    pub fn heard(&self, label: &str) -> Option<AccessNode> {
        self.ui.access_tree().into_iter().find(|node| node.label == label)
    }

    /// Where that is drawn.
    pub fn place(&self, label: &str) -> Rect {
        self.heard(label).unwrap_or_else(|| panic!("no {label}")).bounds
    }

    /// A press on it.
    pub fn click_the(&mut self, label: &str) {
        self.click_at(self.place(label).center());
    }

    /// A press and a release at `pos`, and a frame.
    pub fn click_at(&mut self, pos: Point) {
        self.ui.dispatch(Event::MouseMove { pos });
        self.ui.dispatch(Event::MouseDown { pos });
        self.ui.dispatch(Event::MouseUp { pos });
        self.go(0.);
    }

    /// A drag from a point to another one in so many seconds, that ends in motion, and a frame.
    pub fn drag(&mut self, from: Point, to: Point, secs: f32) {
        self.ui.dispatch(Event::MouseMove { pos: from });
        self.ui.dispatch(Event::MouseDown { pos: from });
        let frames = (secs * 60.).max(1.) as usize;
        for frame in 1..=frames {
            let t = frame as f32 / frames as f32;
            self.ui
                .dispatch(Event::MouseMove { pos: point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t) });
            self.go(0.);
        }
        self.ui.dispatch(Event::MouseUp { pos: to });
        self.go(0.);
    }

    /// A press of a key, and a frame. Returns whether something used it.
    pub fn press_key(&mut self, name: &str) -> bool {
        let used = self.ui.key(&Key { name: name.into(), ..Default::default() });
        self.go(0.);
        used
    }

    /// The name of what has the focus.
    pub fn focused(&self) -> String {
        self.ui.access_tree().into_iter().find(|node| node.focused).map(|node| node.label).unwrap_or_default()
    }
}
