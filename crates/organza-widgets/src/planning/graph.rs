//! Nodes with links between them, which the user moves, links and looks at from near and far.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use organza::style::{Display, LengthPercentageAuto};
use organza::{
    AccessValue, Canvas, Color, Cursor, DragEvent, DragPhase, El, Key, KeyModifiers, Lasting, Local, Menu, MenuItem,
    NodeId, Point, PointerButton, PressEvent, Rect, Role, Size, Slot, Ui, canvas, div, point, text,
};

use super::{Grasp, Spot, restyle, rewrite, shadows, step};
use crate::callback::Callback;
use crate::effects::follow::{Moves, Spring, run};
use crate::glance::on_size;
use crate::outline::move_focus;
use crate::shortcut::cross;
use crate::show::roll;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The corners of a node.
const ROUND: f32 = 14.;
/// The side of a port, that of the box around it that takes the pointer, and its line.
const PORT: f32 = 12.;
const REACH: f32 = 26.;
const PORT_LINE: f32 = 2.;
/// The space between two dots of the ground, which an arrow key moves a node by.
const CELL: f32 = 22.;
/// The most room that the content of a node has before it wraps.
const WIDEST: f32 = 1000.;
/// How far off one looks at the nodes, at most, and how near.
const FAR: f32 = 0.25;
const NEAR: f32 = 2.;
/// The space around all the nodes when all of them show.
const AROUND: f32 = 36.;
/// How near to a port the end of a link comes to it by itself, and how near to a link the pointer is on it.
const SNAP: f32 = 30.;
const ON_LINK: f32 = 8.;
/// The pieces that a link is drawn in.
const PIECES: usize = 28;
/// The side of the button that takes a link away.
const CUT: f32 = 22.;
/// The seconds that a light takes along a link, and the dots of its tail.
const ALONG: f32 = 1.9;
const TAIL: usize = 10;
/// How near to an edge something that is carried moves the ground, and how fast at most, a second.
const EDGE: f32 = 32.;
const FASTEST: f32 = 620.;

/// A link from an output of one node to an input of another one, in a [`GraphLayout`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GraphLink {
    /// The id of the node that it comes from.
    pub from: u64,
    /// Which output of that, counted from 0 at the top.
    pub output: usize,
    /// The id of the node that it goes to.
    pub to: u64,
    /// Which input of that, counted from 0 at the top.
    pub input: usize,
}

impl GraphLink {
    /// A link from the first output of the node `from` to the first input of the node `to`.
    pub fn new(from: u64, to: u64) -> GraphLink {
        GraphLink { from, output: 0, to, input: 0 }
    }

    /// The same from another output, counted from 0.
    pub fn output(self, output: usize) -> GraphLink {
        GraphLink { output, ..self }
    }

    /// The same to another input, counted from 0.
    pub fn input(self, input: usize) -> GraphLink {
        GraphLink { input, ..self }
    }

    fn touches(&self, node: u64) -> bool {
        self.from == node || self.to == node
    }
}

/// Where the nodes of a [`Theme::node_graph`] are, and the links between them: plain data, for the app to store.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphLayout {
    /// The ids of the nodes, each with the place of its top left corner, in logical pixels on a ground without an end.
    pub places: Vec<(u64, Point)>,
    /// The links.
    pub links: Vec<GraphLink>,
}

impl GraphLayout {
    /// A layout with the nodes at their places, and without links.
    pub fn new(places: impl IntoIterator<Item = (u64, Point)>) -> GraphLayout {
        GraphLayout { places: places.into_iter().collect(), links: Vec::new() }
    }

    /// Adds links to it.
    pub fn links(mut self, links: impl IntoIterator<Item = GraphLink>) -> GraphLayout {
        self.links.extend(links);
        self
    }

    /// Where the node `id` is, if it is there.
    pub fn place(&self, id: u64) -> Option<Point> {
        self.places.iter().find(|(other, _)| *other == id).map(|(_, at)| *at)
    }

    /// Puts the node `id` somewhere, also one that was not there.
    pub fn put(&mut self, id: u64, at: Point) {
        match self.places.iter_mut().find(|(other, _)| *other == id) {
            Some((_, place)) => *place = at,
            None => self.places.push((id, at)),
        }
    }

    /// Takes the node `id` away, with its links.
    pub fn remove(&mut self, id: u64) {
        self.places.retain(|(other, _)| *other != id);
        self.links.retain(|link| !link.touches(id));
    }
}

/// A node of a [`Theme::node_graph`].
pub struct GraphNode {
    id: u64,
    name: String,
    content: El,
    inputs: usize,
    outputs: usize,
    fill: Option<Color>,
    is_removable: bool,
    flows: bool,
    on_open: Option<Callback<()>>,
}

impl GraphNode {
    /// A node with `content` on it, one input at its left and one output at its right. `id` names it in the layout: no two
    /// nodes have the same one. `name` is what menus and screen readers call it.
    pub fn new(id: u64, name: impl Into<String>, content: impl Into<El>) -> GraphNode {
        GraphNode {
            id,
            name: name.into(),
            content: content.into(),
            inputs: 1,
            outputs: 1,
            fill: None,
            is_removable: false,
            flows: false,
            on_open: None,
        }
    }

    /// How many inputs it has, under each other at its left: 0 for one that only gives.
    pub fn inputs(mut self, count: usize) -> GraphNode {
        self.inputs = count;
        self
    }

    /// How many outputs it has, under each other at its right: 0 for one that only takes.
    pub fn outputs(mut self, count: usize) -> GraphNode {
        self.outputs = count;
        self
    }

    /// Fills it with another colour than the surface of the theme.
    pub fn fill(mut self, color: Color) -> GraphNode {
        self.fill = Some(color);
        self
    }

    /// Lets the user take it away, with Delete or by its menu.
    pub fn removable(mut self) -> GraphNode {
        self.is_removable = true;
        self
    }

    /// Has light run along the links that leave it, while something goes through them.
    pub fn flows(mut self, flows: bool) -> GraphNode {
        self.flows = flows;
        self
    }

    /// Calls `f` when the user opens the node, by a click or with Enter.
    pub fn on_open(mut self, mut f: impl FnMut(&mut Ui) + 'static) -> GraphNode {
        self.on_open = Some(Callback::new(move |ui, ()| f(ui)));
        self
    }
}

/// The words in the menu of a node of a [`Theme::node_graph`], for an app in another language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphOptions {
    /// The item that has the nodes under it to which a link can go.
    pub connect: String,
    /// The item that has the links under it that can be taken away. The button on a link is called so too.
    pub disconnect: String,
    /// The item that takes the node away.
    pub remove: String,
    /// The item that shows all the nodes.
    pub show_all: String,
}

impl Default for GraphOptions {
    fn default() -> GraphOptions {
        let [connect, disconnect, remove, show_all] =
            ["Connect to", "Disconnect", "Remove", "Show all"].map(String::from);
        GraphOptions { connect, disconnect, remove, show_all }
    }
}

/// What the graph knows of a node.
struct Node {
    id: u64,
    name: String,
    is_removable: bool,
    flows: bool,
    on_open: Option<Callback<()>>,
    node: Slot,
    /// The ports of its inputs and of its outputs.
    ports: [Vec<Slot>; 2],
}

/// A place where a link begins or ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Port {
    node: u64,
    is_output: bool,
    index: usize,
}

/// Where a node is on its way.
#[derive(Clone, Copy, Default)]
struct Way {
    at: Spot,
    lift: Spring,
    /// How far a new node has come.
    come: Spring,
    size: Size,
}

/// What the pointer has.
enum Held {
    Node {
        id: u64,
        down: Point,
        last: Point,
        grip: Point,
        grasp: Grasp,
    },
    /// The end of a link.
    Wire {
        last: Point,
    },
    Ground {
        last: Point,
    },
}

/// A link of which the user has one end.
#[derive(Clone, Copy)]
struct Wire {
    fixed: Port,
    /// The other end, on the ground.
    tip: Spot,
    /// Where it would go.
    to: Option<Port>,
    /// The link that it was before.
    was: Option<GraphLink>,
    /// Whether the pointer let it go, so that it goes back.
    is_loose: bool,
}

/// How one looks at the ground: a point of it is seen at `off` and `zoom` times itself.
#[derive(Clone, Copy)]
struct Look {
    off: Spot,
    zoom: Spring,
    /// A point of the page, and the one of the ground that stays there while the zoom changes.
    stays: Option<(Point, Point)>,
}

impl Look {
    fn to_page(self, p: Point) -> Point {
        let off = self.off.now();
        point(off.x + p.x * self.zoom.now, off.y + p.y * self.zoom.now)
    }

    fn to_ground(self, p: Point) -> Point {
        let off = self.off.now();
        point((p.x - off.x) / self.zoom.now, (p.y - off.y) / self.zoom.now)
    }
}

struct State {
    me: Weak<State>,
    theme: Given<Theme>,
    options: Given<GraphOptions>,
    nodes: Given<Vec<Node>>,
    layout: Value<GraphLayout>,
    root: Slot,
    ground: Slot,
    wires: Slot,
    dots: Slot,
    /// The button on the link under the pointer.
    cut: Slot,
    said: Slot,
    size: Cell<Size>,
    look: Cell<Look>,
    /// Whether the user has moved something. Until then all of it is kept in view.
    is_moved: Cell<bool>,
    ways: RefCell<HashMap<u64, Way>>,
    /// The links that show, each with how new it is, from 1 to 0.
    links: RefCell<Vec<(GraphLink, Spring)>>,
    held: RefCell<Option<Held>>,
    wire: Cell<Option<Wire>>,
    /// The link under the pointer.
    over: Cell<Option<GraphLink>>,
    /// The node that Tab stops at.
    stop: Cell<Option<u64>>,
    /// How far the lights are, from 0 to 1. None while they stand still.
    light: Cell<Option<f32>>,
    moves: Moves,
    shines: Moves,
    on_change: Callback<GraphLayout>,
}

fn far(a: Point, b: Point) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The points of a link from `a`, where it leaves to the right, to `b`, where it comes from the left.
fn bend(a: Point, b: Point, zoom: f32) -> [Point; 4] {
    let (dx, dy) = (b.x - a.x, (b.y - a.y).abs());
    // One that goes back swings out.
    let out = if dx > 0. { dx * 0.5 } else { (-dx * 0.6).min(160. * zoom) };
    let out = out.max((28. * zoom).min(dx.abs() * 0.5 + dy * 0.5));
    [a, point(a.x + out, a.y), point(b.x - out, b.y), b]
}

fn along([a, b, c, d]: [Point; 4], t: f32) -> Point {
    let (s, u) = (1. - t, t);
    let at = |a: f32, b: f32, c: f32, d: f32| s * s * s * a + 3. * s * s * u * b + 3. * s * u * u * c + u * u * u * d;
    point(at(a.x, b.x, c.x, d.x), at(a.y, b.y, c.y, d.y))
}

fn pieces(bend: [Point; 4]) -> Vec<Point> {
    (0..=PIECES).map(|i| along(bend, i as f32 / PIECES as f32)).collect()
}

/// How far `p` is from the line from `a` to `b`.
fn off_line(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let t = ((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy).max(1e-6);
    let t = t.clamp(0., 1.);
    far(p, point(a.x + dx * t, a.y + dy * t))
}

impl State {
    /// The layout of the nodes that there are, with the links that have both of their ends.
    fn layout(&self) -> GraphLayout {
        let (nodes, given) = (self.nodes.get(), self.layout.get());
        let mut layout = GraphLayout::default();
        for (id, at) in given.places {
            if nodes.iter().any(|node| node.id == id) && layout.place(id).is_none() {
                let sound = |v: f32| if v.is_finite() { v } else { 0. };
                layout.places.push((id, point(sound(at.x), sound(at.y))));
            }
        }
        let has = |id: u64, side: usize, index: usize| {
            layout.place(id).is_some() && nodes.iter().any(|node| node.id == id && index < node.ports[side].len())
        };
        let mut links = Vec::new();
        for link in given.links {
            if has(link.from, 1, link.output) && has(link.to, 0, link.input) && !links.contains(&link) {
                links.push(link);
            }
        }
        layout.links = links;
        layout
    }

    fn name_of(&self, id: u64) -> String {
        self.nodes.get().iter().find(|node| node.id == id).map_or(String::new(), |node| node.name.clone())
    }

    /// Where a port is on the ground.
    fn at_port(&self, port: Port) -> Option<Point> {
        let nodes = self.nodes.get();
        let count = nodes.iter().find(|node| node.id == port.node)?.ports[usize::from(port.is_output)].len();
        let ways = self.ways.borrow();
        let way = ways.get(&port.node)?;
        let (at, share) = (way.at.now(), (port.index + 1) as f32 / (count + 1) as f32);
        Some(point(at.x + if port.is_output { way.size.w } else { 0. }, at.y + way.size.h * share))
    }

    /// The way of a link on the page.
    fn bend_of(&self, link: &GraphLink) -> Option<[Point; 4]> {
        let look = self.look.get();
        let from = self.at_port(Port { node: link.from, is_output: true, index: link.output })?;
        let to = self.at_port(Port { node: link.to, is_output: false, index: link.input })?;
        Some(bend(look.to_page(from), look.to_page(to), look.zoom.now))
    }

    /// Takes the layout to the nodes, which glide there, or are put there `at_once`.
    fn arrange(self: &Rc<Self>, ui: &mut Ui, at_once: bool) {
        let layout = self.layout();
        let nodes = self.nodes.get();
        let carried = self.carried();
        let mut ways = self.ways.borrow_mut();
        ways.retain(|id, _| layout.place(*id).is_some());
        for node in nodes.iter() {
            let Some(el) = node.node.get() else { continue };
            let Some(to) = layout.place(node.id) else {
                restyle(ui, el, |s| s.display = Display::None);
                continue;
            };
            restyle(ui, el, |s| s.display = Display::Flex);
            let is_new = !ways.contains_key(&node.id);
            let way = ways.entry(node.id).or_default();
            way.come.aim = 1.;
            way.at.aim(to);
            if is_new || at_once && carried != Some(node.id) {
                way.at.put(to);
            }
            if at_once {
                way.come.jump();
            }
            let names = layout.links.iter().filter(|link| link.from == node.id).map(|link| self.name_of(link.to));
            let names = names.collect::<Vec<_>>().join(", ");
            let value =
                if names.is_empty() { AccessValue::None } else { AccessValue::Text(format!("\u{2192} {names}")) };
            ui.set_access(el, |a| a.value = value);
        }
        drop(ways);
        {
            let mut links = self.links.borrow_mut();
            let before = std::mem::take(&mut *links);
            links.extend(layout.links.iter().map(|link| {
                let was = before.iter().find(|(other, _)| other == link).map(|(_, new)| *new);
                let mut new = Spring::at(if at_once { 0. } else { 1. });
                new.aim = 0.;
                (*link, was.unwrap_or(new))
            }));
        }
        if self.over.get().is_some_and(|over| !layout.links.contains(&over)) {
            self.over.set(None);
        }
        self.stop_at(ui, self.stop.get());
        ui.layout();
        for node in nodes.iter() {
            self.measure(ui, node);
        }
        if !self.is_moved.get() {
            self.show_all(ui, at_once);
        }
        self.put(ui);
        self.shine(ui);
    }

    fn measure(&self, ui: &Ui, node: &Node) {
        if let (Some(size), Some(way)) =
            (node.node.get().and_then(|el| ui.layout_size(el)), self.ways.borrow_mut().get_mut(&node.id))
        {
            way.size = size;
        }
    }

    /// Goes to where all the nodes show, no larger than they are.
    fn show_all(&self, ui: &mut Ui, at_once: bool) {
        let size = self.size.get();
        let ways = self.ways.borrow();
        let boxes = ways.values().map(|way| Rect::new(way.at.x.aim, way.at.y.aim, way.size.w, way.size.h));
        let Some(all) = boxes.reduce(|all, one| all.union(&one)).filter(|_| size.w > 0. && size.h > 0.) else { return };
        let room = |room: f32| (room - 2. * AROUND).max(1.);
        let zoom = (room(size.w) / all.w.max(1.)).min(room(size.h) / all.h.max(1.)).clamp(FAR, 1.);
        let mut look = self.look.get();
        let middle = all.center();
        look.stays = None;
        look.zoom.aim = zoom;
        // On whole pixels the text is sharp.
        look.off.aim(point((size.w / 2. - middle.x * zoom).round(), (size.h / 2. - middle.y * zoom).round()));
        if at_once {
            look.zoom.jump();
            look.off.put(look.off.end());
        }
        self.look.set(look);
        drop(ways);
        self.put(ui);
    }

    /// Draws all where it is on its way.
    fn put(&self, ui: &mut Ui) {
        let look = self.look.get();
        if let Some(ground) = self.ground.get() {
            ui.set_paint(ground, |p| {
                // The scale is about the middle of the ground.
                let off = look.off.now();
                p.transform.translate = point(off.x + WIDEST / 2. * (look.zoom.now - 1.), off.y);
                p.transform.scale = look.zoom.now;
            });
        }
        let (theme, ways) = (self.theme.get(), self.ways.borrow());
        for node in self.nodes.get().iter() {
            let (Some(el), Some(way)) = (node.node.get(), ways.get(&node.id)) else { continue };
            let come = way.come.now.clamp(0., 1.);
            ui.set_paint(el, |p| {
                p.transform.translate = way.at.now();
                p.transform.scale = 0.92 + 0.08 * come;
                p.opacity = come;
                p.shadows = shadows(&theme, way.lift.now).into();
            });
        }
        drop(ways);
        for canvas in [&self.wires, &self.dots].into_iter().filter_map(Slot::get) {
            ui.repaint(canvas);
        }
        let middle = self.over.get().filter(|_| self.held.borrow().is_none());
        let middle = middle.and_then(|link| self.bend_of(&link)).map(|bend| along(bend, 0.5));
        if let Some(cut) = self.cut.get() {
            restyle(ui, cut, |s| s.display = if middle.is_some() { Display::Flex } else { Display::None });
            if let Some(middle) = middle {
                ui.set_paint(cut, |p| p.transform.translate = point(middle.x - CUT / 2., middle.y - CUT / 2.));
            }
        }
    }

    fn paint_dots(&self, c: &mut Canvas, color: Color) {
        let look = self.look.get();
        let (off, mut cell) = (look.off.now(), CELL * look.zoom.now);
        // From far away there are fewer.
        while cell < CELL * 0.6 {
            cell *= 2.;
        }
        let radius = (1.1 * look.zoom.now).clamp(0.8, 1.6);
        let first = |off: f32| off.rem_euclid(cell);
        let mut y = first(off.y);
        while y < c.size.h {
            let mut x = first(off.x);
            while x < c.size.w {
                let dot = Rect::new(x - radius, y - radius, 2. * radius, 2. * radius);
                c.rounded_rect(dot, organza::Corners::all(radius), color);
                x += cell;
            }
            y += cell;
        }
    }

    fn paint_wires(&self, c: &mut Canvas, [rest, bright]: [Color; 2]) {
        let look = self.look.get();
        let width = (2.6 * look.zoom.now).clamp(1.4, 4.);
        let wire = self.wire.get();
        let nodes = self.nodes.get();
        let flows = |id: u64| nodes.iter().any(|node| node.id == id && node.flows);
        for (index, (link, new)) in self.links.borrow().iter().enumerate() {
            if wire.is_some_and(|wire| wire.was == Some(*link)) {
                continue;
            }
            let Some(bend) = self.bend_of(link) else { continue };
            let (light, flows) = (self.light.get(), flows(link.from));
            let is_bright = self.over.get() == Some(*link) || flows && light.is_none();
            let color = if is_bright { bright } else { rest.lerp(bright, new.now.clamp(0., 1.)) };
            c.polyline(&pieces(bend), width, color);
            let Some(light) = light.filter(|_| flows) else { continue };
            // Each has its own time, so that they do not go in step.
            let head = (light + index as f32 * 0.37).fract() * 1.25;
            for tail in (0..TAIL).rev() {
                let at = head - tail as f32 * 0.022;
                if (0. ..=1.).contains(&at) {
                    let (p, share) = (along(bend, at), 1. - tail as f32 / TAIL as f32);
                    let radius = width * (0.8 + 0.9 * share);
                    let dot = Rect::new(p.x - radius, p.y - radius, 2. * radius, 2. * radius);
                    c.rounded_rect(dot, organza::Corners::all(radius), bright.opacity(share * share));
                }
            }
        }
        let Some(wire) = wire else { return };
        let Some(fixed) = self.at_port(wire.fixed) else { return };
        let (fixed, tip) = (look.to_page(fixed), look.to_page(wire.tip.now()));
        let (a, b) = if wire.fixed.is_output { (fixed, tip) } else { (tip, fixed) };
        c.polyline(&pieces(bend(a, b, look.zoom.now)), width, bright);
        let radius = width * 1.7;
        let dot = Rect::new(tip.x - radius, tip.y - radius, 2. * radius, 2. * radius);
        c.rounded_rect(dot, organza::Corners::all(radius), bright);
    }

    /// Moves all on by a step.
    fn step(self: &Rc<Self>, ui: &mut Ui, secs: Option<f32>) -> bool {
        let mut goes_on = self.drift(ui, secs.unwrap_or(1. / 60.));
        let mut look = self.look.get();
        goes_on |= step(&mut look.zoom, secs, 20., 1., 0.0005);
        match look.stays {
            Some((page, ground)) => {
                let zoom = look.zoom.now;
                look.off.x = Spring::at(page.x - ground.x * zoom);
                look.off.y = Spring::at(page.y - ground.y * zoom);
            }
            None => goes_on |= look.off.step(secs, 20., 1.),
        }
        self.look.set(look);
        let carried = self.carried();
        for (id, way) in self.ways.borrow_mut().iter_mut() {
            let holds = carried == Some(*id);
            way.lift.aim = if holds { 1. } else { 0. };
            goes_on |= !holds && way.at.step(secs, 20., 0.86);
            goes_on |= step(&mut way.lift, secs, 24., 0.9, 0.004);
            goes_on |= step(&mut way.come, secs, 18., 1., 0.004);
        }
        for (_, new) in self.links.borrow_mut().iter_mut() {
            goes_on |= step(new, secs, 5., 1., 0.01);
        }
        if let Some(mut wire) = self.wire.get() {
            let to = if wire.is_loose { Some(wire.fixed) } else { wire.to };
            if let Some(at) = to.and_then(|port| self.at_port(port)) {
                wire.tip.aim(at);
            }
            let moves = wire.tip.step(secs, if wire.is_loose { 24. } else { 55. }, 1.);
            goes_on |= moves;
            self.wire.set((moves || !wire.is_loose).then_some(wire));
        }
        self.put(ui);
        goes_on
    }

    fn play(self: &Rc<Self>, ui: &mut Ui) {
        let Some(ground) = self.ground.get() else { return };
        let state = self.clone();
        run(ui, ground, &self.moves, move |ui, _, secs| state.step(ui, secs));
    }

    /// Has the lights run while there are links with them.
    fn shine(self: &Rc<Self>, ui: &mut Ui) {
        let Some(wires) = self.wires.get() else { return };
        if !self.has_light() {
            return self.light.set(None);
        }
        let state = self.clone();
        let go_on = move |ui: &mut Ui, wires: NodeId, secs: Option<f32>| {
            let light = state.light.get().unwrap_or(0.);
            let goes_on = state.has_light() && secs.is_some();
            state.light.set(secs.filter(|_| goes_on).map(|secs| (light + secs / ALONG).fract()));
            ui.repaint(wires);
            goes_on
        };
        roll(ui, wires, &self.shines, Rc::new(go_on));
    }

    fn has_light(&self) -> bool {
        let nodes = self.nodes.get();
        let flows = |id: u64| nodes.iter().any(|node| node.id == id && node.flows);
        self.links.borrow().iter().any(|(link, _)| flows(link.from))
    }

    fn carried(&self) -> Option<u64> {
        match &*self.held.borrow() {
            Some(Held::Node { id, grasp: Grasp::Carried, .. }) => Some(*id),
            _ => None,
        }
    }

    /// The window point `p` on the graph.
    fn on_page(&self, ui: &Ui, p: Point) -> Point {
        let r = self.root.get().and_then(|root| ui.bounds(root)).unwrap_or_default();
        point(p.x - r.x, p.y - r.y)
    }

    /// Moves the ground while something is carried to its edge. Returns whether it did.
    fn drift(self: &Rc<Self>, ui: &mut Ui, secs: f32) -> bool {
        let last = match &*self.held.borrow() {
            Some(Held::Node { last, grasp: Grasp::Carried, .. } | Held::Wire { last }) => *last,
            _ => return false,
        };
        let (p, size) = (self.on_page(ui, last), self.size.get());
        let pull = |at: f32, room: f32| {
            let edge = EDGE.min(room / 5.).max(1.);
            (((edge - at).max(0.) - (at - room + edge).max(0.)) / edge).clamp(-1., 1.) * FASTEST * secs
        };
        let by = point(pull(p.x, size.w), pull(p.y, size.h));
        if by == Point::default() {
            return false;
        }
        self.pan(by);
        self.follow(ui);
        true
    }

    fn pan(&self, by: Point) {
        let mut look = self.look.get();
        let off = look.off.now();
        look.stays = None;
        look.zoom = Spring::at(look.zoom.now);
        look.off.aim(point(off.x + by.x, off.y + by.y));
        look.off.put(look.off.end());
        self.look.set(look);
        self.is_moved.set(true);
    }

    /// Looks at the ground `times` as near, and leaves what is at `at` there.
    fn zoom(self: &Rc<Self>, ui: &mut Ui, times: f32, at: Point) {
        let mut look = self.look.get();
        look.stays = Some((at, look.to_ground(at)));
        look.zoom.aim = (look.zoom.aim * times).clamp(FAR, NEAR);
        self.look.set(look);
        self.is_moved.set(true);
        self.play(ui);
    }

    /// Has what is carried be where the pointer is.
    fn follow(self: &Rc<Self>, ui: &mut Ui) {
        let look = self.look.get();
        match &*self.held.borrow() {
            Some(Held::Node { id, last, grip, grasp: Grasp::Carried, .. }) => {
                let p = look.to_ground(self.on_page(ui, *last));
                if let Some(way) = self.ways.borrow_mut().get_mut(id) {
                    way.at.put(point(p.x - grip.x, p.y - grip.y));
                }
            }
            Some(Held::Wire { last }) => {
                let p = self.on_page(ui, *last);
                let Some(mut wire) = self.wire.get() else { return };
                let to = self.nearest(&wire, p);
                if to.is_none() {
                    // It is at the pointer, and glides only to a port and away from one.
                    let tip = look.to_ground(p);
                    if wire.to.is_none() {
                        wire.tip.put(tip);
                    }
                    wire.tip.aim(tip);
                }
                let changed = to != wire.to;
                wire.to = to;
                self.wire.set(Some(wire));
                if changed {
                    self.mark_ports(ui);
                }
            }
            _ => return,
        }
        self.put(ui);
    }

    /// The port that a link would go to when it is let go at `p` of the page: one near to that, or the nearest one of the
    /// node there.
    fn nearest(&self, wire: &Wire, p: Point) -> Option<Port> {
        let look = self.look.get();
        let links = self.layout().links;
        let mut best: Option<(f32, Port)> = None;
        for node in self.nodes.get().iter().filter(|node| node.id != wire.fixed.node) {
            let Some(way) = self.ways.borrow().get(&node.id).copied() else { continue };
            let g = look.to_ground(p);
            let at = way.at.now();
            let is_on = Rect::new(at.x, at.y, way.size.w, way.size.h).contains(g);
            for index in 0..node.ports[usize::from(!wire.fixed.is_output)].len() {
                let port = Port { node: node.id, is_output: !wire.fixed.is_output, index };
                let Some(at) = self.at_port(port) else { continue };
                let off = far(look.to_page(at), p);
                let link = link_of(wire.fixed, port);
                let is_free = !links.contains(&link) || wire.was == Some(link);
                if is_free && (is_on || off < SNAP) && best.is_none_or(|(least, _)| off < least) {
                    best = Some((off, port));
                }
            }
        }
        best.map(|(_, port)| port)
    }

    /// Shows which port the carried link goes to.
    fn mark_ports(&self, ui: &mut Ui) {
        let theme = self.theme.get();
        let to = self.wire.get().filter(|wire| !wire.is_loose).and_then(|wire| wire.to);
        for node in self.nodes.get().iter() {
            for (side, ports) in node.ports.iter().enumerate() {
                for (index, port) in ports.iter().enumerate() {
                    let Some(el) = port.get() else { continue };
                    let is_it = to == Some(Port { node: node.id, is_output: side == 1, index });
                    ui.set_paint(el, |p| p.transform.scale = if is_it { 1.45 } else { 1. });
                    if let Some(&ring) = ui.children(el).first() {
                        ui.set_paint(ring, |p| p.border_color = if is_it { theme.focus } else { port_line(&theme) });
                    }
                }
            }
        }
    }

    fn drag_node(self: &Rc<Self>, ui: &mut Ui, id: u64, e: DragEvent) {
        match e.phase {
            DragPhase::Start => {
                let p = self.look.get().to_ground(self.on_page(ui, e.pos));
                let Some(at) = self.ways.borrow().get(&id).map(|way| way.at.now()) else { return };
                let grip = point(p.x - at.x, p.y - at.y);
                self.held.replace(Some(Held::Node { id, down: e.pos, last: e.pos, grip, grasp: Grasp::Pressed }));
                self.stop_at(ui, Some(id));
            }
            DragPhase::Move => {
                let mut lifts = false;
                {
                    let mut held = self.held.borrow_mut();
                    let Some(Held::Node { down, last, grasp, .. }) = &mut *held else { return };
                    *last = e.pos;
                    // There is nothing to scroll here, so a finger carries as the pointer does.
                    if *grasp == Grasp::Pressed && grasp.after(ui, *down, e.pos) != Grasp::Pressed {
                        *grasp = Grasp::Carried;
                        lifts = true;
                    }
                }
                if self.carried().is_none() {
                    return;
                }
                if lifts {
                    ui.cancel_click();
                    self.is_moved.set(true);
                    for node in self.nodes.get().iter() {
                        if let Some(el) = node.node.get() {
                            ui.set_z_index(el, i16::from(node.id == id));
                        }
                    }
                }
                self.follow(ui);
                self.play(ui);
            }
            DragPhase::End => {
                let was_carried = self.carried().is_some();
                self.held.take();
                let at = self.ways.borrow().get(&id).map(|way| way.at.now());
                if let Some(at) = at.filter(|_| was_carried) {
                    let mut layout = self.layout();
                    layout.put(id, point(at.x.round(), at.y.round()));
                    self.change(ui, layout);
                    self.play(ui);
                }
            }
        }
    }

    fn drag_port(self: &Rc<Self>, ui: &mut Ui, port: Port, e: DragEvent) {
        match e.phase {
            DragPhase::Start => {
                let links = self.layout().links;
                // The last link that comes to an input is taken off it.
                let was =
                    links.iter().rev().find(|link| !port.is_output && (link.to, link.input) == (port.node, port.index));
                let fixed = was.map_or(port, |link| Port { node: link.from, is_output: true, index: link.output });
                let Some(at) = self.at_port(port) else { return };
                let mut tip = Spot::default();
                tip.put(at);
                tip.aim(at);
                let to = was.map(|_| port);
                self.wire.set(Some(Wire { fixed, tip, to, was: was.copied(), is_loose: false }));
                self.held.replace(Some(Held::Wire { last: e.pos }));
                self.is_moved.set(true);
            }
            DragPhase::Move => {
                match &mut *self.held.borrow_mut() {
                    Some(Held::Wire { last }) => *last = e.pos,
                    _ => return,
                }
                self.follow(ui);
                self.play(ui);
            }
            DragPhase::End => {
                let held = self.held.take();
                let Some(mut wire) = self.wire.get().filter(|_| matches!(held, Some(Held::Wire { .. }))) else {
                    return;
                };
                let next = wire.to.map(|to| link_of(wire.fixed, to));
                let mut layout = self.layout();
                if next != wire.was {
                    layout.links.retain(|link| Some(*link) != wire.was);
                    layout.links.extend(next);
                }
                (wire.is_loose, wire.was) = (true, None);
                self.wire.set(next.is_none().then_some(wire));
                self.mark_ports(ui);
                self.change(ui, layout);
                self.play(ui);
            }
        }
    }

    fn drag_ground(self: &Rc<Self>, ui: &mut Ui, e: DragEvent) {
        match e.phase {
            DragPhase::Start => {
                self.held.replace(Some(Held::Ground { last: e.pos }));
            }
            DragPhase::Move => {
                let by = match &mut *self.held.borrow_mut() {
                    Some(Held::Ground { last }) => {
                        let last = std::mem::replace(last, e.pos);
                        point(e.pos.x - last.x, e.pos.y - last.y)
                    }
                    _ => return,
                };
                self.pan(by);
                self.put(ui);
            }
            DragPhase::End => _ = self.held.take(),
        }
    }

    /// Leaves what is carried as it was. Returns whether there was something.
    fn let_go(self: &Rc<Self>, ui: &mut Ui) -> bool {
        match self.held.take() {
            Some(Held::Wire { .. }) => {
                if let Some(mut wire) = self.wire.take() {
                    wire.is_loose = true;
                    self.wire.set(wire.was.is_none().then_some(wire));
                }
                self.mark_ports(ui);
            }
            Some(Held::Node { grasp: Grasp::Carried, .. }) => {}
            _ => return false,
        }
        self.arrange(ui, false);
        self.play(ui);
        true
    }

    /// Takes a new layout from the user.
    fn change(self: &Rc<Self>, ui: &mut Ui, next: GraphLayout) {
        let before = self.layout();
        let is_other = next != before;
        if is_other {
            self.is_moved.set(true);
            self.layout.put(next.clone());
        }
        self.arrange(ui, false);
        self.play(ui);
        if is_other {
            self.layout.tell(ui, &self.on_change, next);
        }
    }

    /// Finds the link under the pointer at `at` of the page.
    fn look_under(&self, ui: &mut Ui, at: Point) {
        let ground = self.look.get().to_ground(at);
        let is_over_node = self.ways.borrow().values().any(|way| {
            let place = way.at.now();
            let ports = PORT / 2.;
            Rect::new(place.x - ports, place.y, way.size.w + 2. * ports, way.size.h).contains(ground)
        });
        let mut best = (ON_LINK, None);
        if !is_over_node && self.held.borrow().is_none() && !ui.pointer_is_finger() {
            for (link, _) in self.links.borrow().iter() {
                let Some(bend) = self.bend_of(link) else { continue };
                let line = pieces(bend).windows(2).map(|pair| off_line(at, pair[0], pair[1])).fold(f32::MAX, f32::min);
                // The button on it is wider than the link.
                let is_on_cut = self.over.get() == Some(*link) && far(at, along(bend, 0.5)) < CUT / 2. + 3.;
                let off = if is_on_cut { 0. } else { line };
                if off < best.0 {
                    best = (off, Some(*link));
                }
            }
        }
        self.be_over(ui, best.1);
    }

    fn be_over(&self, ui: &mut Ui, link: Option<GraphLink>) {
        if self.over.replace(link) != link {
            self.put(ui);
        }
    }

    fn cut(self: &Rc<Self>, ui: &mut Ui, link: GraphLink) {
        let mut layout = self.layout();
        layout.links.retain(|other| *other != link);
        self.say(ui, &format!("{} \u{2192} {}: \u{2212}", self.name_of(link.from), self.name_of(link.to)));
        self.change(ui, layout);
    }

    fn connect(self: &Rc<Self>, ui: &mut Ui, link: GraphLink) {
        let mut layout = self.layout();
        if !layout.links.contains(&link) {
            layout.links.push(link);
        }
        self.say(ui, &format!("{} \u{2192} {}", self.name_of(link.from), self.name_of(link.to)));
        self.change(ui, layout);
    }

    fn remove(self: &Rc<Self>, ui: &mut Ui, id: u64) {
        let nodes = self.nodes.get();
        if !nodes.iter().any(|node| node.id == id && node.is_removable) {
            return;
        }
        let had_focus = self.focused(ui) == Some(id);
        let mut layout = self.layout();
        layout.remove(id);
        self.change(ui, layout);
        if had_focus && let Some(next) = self.stop.get() {
            self.go_to(ui, next);
        }
    }

    fn say(&self, ui: &mut Ui, words: &str) {
        rewrite(ui, self.said.get(), words);
    }

    /// Has Tab stop at the node `id`, or at the first one when that is not there.
    fn stop_at(&self, ui: &mut Ui, id: Option<u64>) {
        let layout = self.layout();
        let id = id.filter(|&id| layout.place(id).is_some()).or_else(|| layout.places.first().map(|(id, _)| *id));
        self.stop.set(id);
        for node in self.nodes.get().iter() {
            if let Some(el) = node.node.get() {
                ui.set_tab_index(el, if Some(node.id) == id { 0 } else { -1 });
            }
        }
    }

    fn focused(&self, ui: &Ui) -> Option<u64> {
        let focused = ui.focused()?;
        self.nodes.get().iter().find(|node| node.node.get() == Some(focused)).map(|node| node.id)
    }

    /// Gives the focus to the node `id`, and moves the ground so that it shows.
    fn go_to(self: &Rc<Self>, ui: &mut Ui, id: u64) {
        self.stop_at(ui, Some(id));
        let node = self.nodes.get().iter().find(|node| node.id == id).and_then(|node| node.node.get());
        if let Some(node) = node {
            move_focus(ui, node);
        }
        self.show_node(ui, id);
    }

    fn show_node(self: &Rc<Self>, ui: &mut Ui, id: u64) {
        let Some(way) = self.ways.borrow().get(&id).copied() else { return };
        let (mut look, size) = (self.look.get(), self.size.get());
        let (zoom, off, at) = (look.zoom.aim, look.off.end(), way.at.end());
        // As little as it takes. What is larger than the view shows its beginning.
        let by = |from: f32, long: f32, room: f32| {
            let last = (room - EDGE - from - long).min(0.);
            last.max(EDGE - from).min(if from < EDGE { f32::MAX } else { last })
        };
        let x = by(off.x + at.x * zoom, way.size.w * zoom, size.w);
        let y = by(off.y + at.y * zoom, way.size.h * zoom, size.h);
        if (x, y) != (0., 0.) {
            look.stays = None;
            look.off.aim(point(off.x + x, off.y + y));
            self.look.set(look);
            self.is_moved.set(true);
            self.play(ui);
        }
    }

    /// The nearest node to one side of the node `id`.
    fn beside(&self, id: u64, (x, y): (f32, f32)) -> Option<u64> {
        let ways = self.ways.borrow();
        let middle = |way: &Way| {
            let at = way.at.end();
            point(at.x + way.size.w / 2., at.y + way.size.h / 2.)
        };
        let from = middle(ways.get(&id)?);
        let off = |(other, way): (&u64, &Way)| {
            let to = middle(way);
            let (dx, dy) = (to.x - from.x, to.y - from.y);
            let ahead = dx * x + dy * y;
            let aside = (dx * y).abs() + (dy * x).abs();
            (*other != id && ahead > 1. && aside < ahead * 3.).then_some((ahead + aside, *other))
        };
        ways.iter().filter_map(off).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|(_, id)| id)
    }

    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        if key.name == "escape" {
            return self.let_go(ui);
        }
        let middle = point(self.size.get().w / 2., self.size.get().h / 2.);
        let Some(id) = self.focused(ui).filter(|_| self.held.borrow().is_none()) else { return false };
        let plain = KeyModifiers { shift: key.modifiers().shift, ..Default::default() } == key.modifiers();
        match key.name.as_str() {
            "+" | "=" if plain => self.zoom(ui, 1.25, middle),
            "-" if plain => self.zoom(ui, 0.8, middle),
            "0" if plain => self.whole(ui),
            _ => return self.key_on(ui, id, key),
        }
        true
    }

    fn key_on(self: &Rc<Self>, ui: &mut Ui, id: u64, key: &Key) -> bool {
        let side = match key.name.as_str() {
            "left" => Some((-1., 0.)),
            "right" => Some((1., 0.)),
            "up" => Some((0., -1.)),
            "down" => Some((0., 1.)),
            _ => None,
        };
        let moves = key.modifiers() == (KeyModifiers { option: true, ..Default::default() });
        if let Some((x, y)) = side.filter(|_| moves) {
            let mut layout = self.layout();
            let Some(at) = layout.place(id) else { return false };
            layout.put(id, point(at.x + x * CELL, at.y + y * CELL));
            self.change(ui, layout);
            self.show_node(ui, id);
            return true;
        }
        if key.modifiers() != Default::default() {
            return false;
        }
        if let Some(side) = side {
            let Some(next) = self.beside(id, side) else { return false };
            self.go_to(ui, next);
            return true;
        }
        let nodes = self.nodes.get();
        let Some(node) = nodes.iter().find(|node| node.id == id) else { return false };
        match key.name.as_str() {
            "enter" if node.on_open.is_some() => self.open(ui, id),
            "enter" | "space" => {
                if let Some(el) = node.node.get() {
                    let menu = self.menu(id);
                    self.theme.get().open_menu_under(ui, el, menu);
                }
            }
            "backspace" | "delete" if node.is_removable => self.remove(ui, id),
            _ => return false,
        }
        true
    }

    /// Shows all the nodes again, and keeps them in view.
    fn whole(self: &Rc<Self>, ui: &mut Ui) {
        self.is_moved.set(false);
        self.show_all(ui, false);
        self.play(ui);
    }

    /// The menu of a node: to which it can be linked, which links it has, and to take it away.
    fn menu(self: &Rc<Self>, id: u64) -> Menu {
        let (options, nodes, layout) = (self.options.get(), self.nodes.get(), self.layout());
        let name = self.name_of(id);
        let item = |title: String, f: fn(&Rc<State>, &mut Ui, GraphLink), link: GraphLink| {
            let state = self.clone();
            MenuItem::new(title, move |ui| f(&state, ui, link))
        };
        // Where a node has more than one port, the words tell which.
        let nth = |index: usize, count: usize| if count > 1 { format!(" {}", index + 1) } else { String::new() };
        let words = |link: GraphLink| {
            let count = |id: u64, side: usize| nodes.iter().find(|n| n.id == id).map_or(0, |n| n.ports[side].len());
            let from = nth(link.output, count(link.from, 1));
            let to = format!("{}{}", self.name_of(link.to), nth(link.input, count(link.to, 0)));
            if link.from == id && from.is_empty() {
                to
            } else {
                format!("{}{from} \u{2192} {to}", self.name_of(link.from))
            }
        };
        let mut connect = Menu::new(&*options.connect);
        let outputs = nodes.iter().find(|node| node.id == id).map_or(0, |node| node.ports[1].len());
        for output in 0..outputs {
            for node in nodes.iter().filter(|node| node.id != id && layout.place(node.id).is_some()) {
                for input in 0..node.ports[0].len() {
                    let link = GraphLink { from: id, output, to: node.id, input };
                    if !layout.links.contains(&link) {
                        connect = connect.item(item(words(link), State::connect, link));
                    }
                }
            }
        }
        let mut disconnect = Menu::new(&*options.disconnect);
        for link in layout.links.iter().filter(|link| link.touches(id)) {
            disconnect = disconnect.item(item(words(*link), State::cut, *link));
        }
        let mut menu = Menu::new(name);
        let has_links = !(connect.items.is_empty() && disconnect.items.is_empty());
        for part in [connect, disconnect] {
            if !part.items.is_empty() {
                menu = menu.submenu(part);
            }
        }
        if has_links {
            menu = menu.separator();
        }
        let state = self.clone();
        menu = menu.item(MenuItem::new(&*options.show_all, move |ui| state.whole(ui)));
        if nodes.iter().any(|node| node.id == id && node.is_removable) {
            let state = self.clone();
            menu = menu.item(MenuItem::new(&*options.remove, move |ui| state.remove(ui, id)).danger());
        }
        menu
    }

    fn open(&self, ui: &mut Ui, id: u64) {
        let nodes = self.nodes.get();
        if let Some(on_open) = nodes.iter().find(|node| node.id == id).and_then(|node| node.on_open.as_ref()) {
            on_open.call(ui, ());
        }
    }

    fn wheel(self: &Rc<Self>, ui: &mut Ui, by: Point) -> bool {
        let held = ui.modifiers();
        if (held.command || held.control)
            && let Some(at) = ui.pointer()
        {
            let at = self.on_page(ui, at);
            self.zoom(ui, (-by.y / 240.).clamp(-0.5, 0.5).exp(), at);
        } else {
            self.pan(point(-by.x, -by.y));
            self.put(ui);
        }
        true
    }

    fn sized(self: &Rc<Self>, ui: &mut Ui, size: Size) {
        if self.size.replace(size) == size {
            return;
        }
        // The first time all is put in its place.
        self.arrange(ui, true);
    }
}

/// The link between two ports, one of which is an output.
fn link_of(a: Port, b: Port) -> GraphLink {
    let (from, to) = if a.is_output { (a, b) } else { (b, a) };
    GraphLink { from: from.node, output: from.index, to: to.node, input: to.index }
}

/// The line around a port.
fn port_line(theme: &Theme) -> Color {
    theme.border.lerp(theme.muted, 0.55)
}

impl Show<GraphLayout> for State {
    fn show(&self, ui: &mut Ui, _: GraphLayout) {
        if let Some(state) = self.me.upgrade() {
            state.arrange(ui, false);
            state.play(ui);
        }
    }
}

impl Lasting for State {
    fn fits(&self, next: &Self) -> bool {
        self.layout.fits(&next.layout)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.theme.take(&next.theme);
        self.options.take(&next.options);
        self.nodes.take(&next.nodes);
        self.layout.go_on(ui, self, &next.layout, false);
        let layout = self.layout();
        let is_gone = match &*self.held.borrow() {
            Some(Held::Node { id, .. }) => layout.place(*id).is_none(),
            Some(Held::Wire { .. }) => self.wire.get().is_none_or(|wire| layout.place(wire.fixed.node).is_none()),
            _ => false,
        };
        if is_gone {
            self.held.take();
            self.wire.set(None);
        }
        self.arrange(ui, false);
        self.mark_ports(ui);
        self.play(ui);
    }
}

impl Theme {
    /// Nodes with links between them, on a ground without an end: for a flow of steps, a pipeline or a mind map that the user
    /// builds. The user carries the nodes, and draws a link from the port at the right of one to a port at the left of
    /// another. The end of a link snaps to a port near it, also when it is let go on the node itself. An end that is pulled off
    /// its port goes to another one, and takes the link away when it is let go on the ground. So does the button on the link
    /// under the pointer.
    ///
    /// A drag on the ground, a finger there or the wheel moves the ground. Command or Control with the wheel looks from nearer or
    /// further off, and a double press shows all the nodes, as at first. With the keyboard Tab stops at one node, the arrow keys go to
    /// the others, Option (Alt) with an arrow key moves the node, Space opens its menu, Delete takes a
    /// [removable](GraphNode::removable) one away, and plus, minus and 0 change how near they are. The menu, also under the
    /// secondary button, links nodes without a drag. Its words are in [`GraphOptions`].
    ///
    /// `layout` says where the nodes are and which links there are: see [`GraphLayout`]. A node that is not in it does not show.
    /// `on_change` is called with the new layout after each change, for the app to store. Give a [`Value`] to set it from
    /// outside, as for an undo or to add a node. The nodes glide to the places that they get. The graph lets the user make
    /// any link but one from a node to itself: an app that wants no circles looks at the layout and sets it back.
    ///
    /// The app sets the size of the element. Each node is as large as what is on it.
    ///
    /// ```
    /// use organza::{point, text};
    /// use organza_widgets::{GraphLayout, GraphLink, GraphNode, Theme};
    ///
    /// let theme = Theme::light();
    /// let nodes = [
    ///     GraphNode::new(1, "Orders", text("Orders")).inputs(0),
    ///     GraphNode::new(2, "Only paid", text("Only paid")).removable(),
    ///     GraphNode::new(3, "Report", text("Report")).outputs(0),
    /// ];
    /// let places = [(1, point(0., 40.)), (2, point(180., 0.)), (3, point(380., 40.))];
    /// let layout = GraphLayout::new(places).links([GraphLink::new(1, 2), GraphLink::new(2, 3)]);
    /// let graph = theme.node_graph(nodes, layout, &Default::default(), |_, layout| {
    ///     println!("{} links", layout.links.len());
    /// });
    /// # let _ = graph.size_full();
    /// ```
    pub fn node_graph(
        &self,
        nodes: impl IntoIterator<Item = GraphNode>,
        layout: impl Into<Value<GraphLayout>>,
        options: &GraphOptions,
        on_change: impl FnMut(&mut Ui, GraphLayout) + 'static,
    ) -> El {
        // On the surface of a dark theme a node is a little lighter, as its shadow does not show.
        let own = if self.is_dark() { self.surface.lerp(self.text, 0.06) } else { self.surface };
        let (mut known, mut drawn) = (Vec::new(), Vec::new());
        for GraphNode { id, name, content, inputs, outputs, fill, is_removable, flows, on_open } in nodes {
            let ports = [inputs, outputs].map(|count| (0..count).map(|_| Slot::default()).collect());
            known.push(Node { id, name, is_removable, flows, on_open, node: Slot::default(), ports });
            drawn.push((content, fill.unwrap_or(own)));
        }
        let look = Look { off: Spot::default(), zoom: Spring::at(1.), stays: None };
        let state = Rc::new_cyclic(|me| State {
            me: me.clone(),
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            nodes: Given::new(known),
            layout: layout.into(),
            root: Slot::default(),
            ground: Slot::default(),
            wires: Slot::default(),
            dots: Slot::default(),
            cut: Slot::default(),
            said: Slot::default(),
            size: Cell::default(),
            look: Cell::new(look),
            is_moved: Cell::new(false),
            ways: RefCell::default(),
            links: RefCell::default(),
            held: RefCell::default(),
            wire: Cell::new(None),
            over: Cell::new(None),
            stop: Cell::new(None),
            light: Cell::new(None),
            moves: Moves::default(),
            shines: Moves::default(),
            on_change: Callback::new(on_change),
        });
        state.layout.shown_by(&state);
        let shared = Local::of(&state);
        let nodes = state.nodes.get();
        let nodes = nodes.iter().zip(drawn).map(|(node, (content, fill))| {
            let id = node.id;
            let (dragged, sized, opened, pressed) = (shared.clone(), shared.clone(), shared.clone(), shared.clone());
            let ports = node.ports.iter().enumerate().flat_map(|(side, ports)| {
                let shared = &shared;
                ports.iter().enumerate().map(move |(index, slot)| {
                    let port = Port { node: id, is_output: side == 1, index };
                    let share = (index + 1) as f32 / (ports.len() + 1) as f32;
                    let ring = div().size(PORT).rounded_full().bg(own).border(PORT_LINE).border_color(port_line(self));
                    let dragged = shared.clone();
                    let el = div()
                        .key(("port", side, index))
                        .slot(slot)
                        .access_hidden()
                        .absolute()
                        .size(REACH)
                        .items_center()
                        .justify_center()
                        .cursor(Cursor::Crosshair)
                        .style(move |s| {
                            let middle = LengthPercentageAuto::Length(-REACH / 2.);
                            if port.is_output {
                                s.inset.right = middle
                            } else {
                                s.inset.left = middle
                            }
                            s.inset.top = LengthPercentageAuto::Percent(share);
                            s.margin.top = middle;
                        });
                    el.child(ring).on_drag(move |ui, _, e| dragged.get().drag_port(ui, port, e))
                })
            });
            let el = div()
                .key(("node", id))
                .slot(&node.node)
                .role(Role::ListItem)
                .access_label(&*node.name)
                .focusable()
                .tab_index(-1)
                .absolute()
                .left(0.)
                .top(0.)
                .flex_col()
                .px(16.)
                .py(12.)
                .rounded(ROUND)
                .bg(fill)
                .shadows(shadows(self, 0.))
                .focus_ring(self.focus, 2., 1.)
                .cursor(Cursor::Grab)
                .text_size(self.text_size)
                .text_color(self.text)
                .child(content)
                .child(on_size(move |ui, _| {
                    let state = sized.get();
                    if state.size.get().w > 0. {
                        for node in state.nodes.get().iter().filter(|node| node.id == id) {
                            state.measure(ui, node);
                        }
                        if !state.is_moved.get() {
                            state.show_all(ui, true);
                        }
                        state.put(ui);
                    }
                }))
                .children(ports)
                .on_press(move |ui, _, e: PressEvent| {
                    if e.button != PointerButton::Secondary {
                        return false;
                    }
                    let state = pressed.get();
                    state.stop_at(ui, Some(id));
                    let menu = state.menu(id);
                    state.theme.get().open_menu(ui, e.pos, menu);
                    true
                })
                .on_drag(move |ui, _, e| dragged.get().drag_node(ui, id, e));
            el.when(node.on_open.is_some(), |el| el.on_click(move |ui, _| opened.get().open(ui, id)))
        });
        let nodes: Vec<El> = nodes.collect();
        let all = |el: El| el.absolute().left(0.).right(0.).top(0.).bottom(0.).access_hidden().ignore_pointer();
        let (dotted, wired) = (shared.clone(), shared.clone());
        let dot = self.border.lerp(self.muted, 0.25);
        let dots = all(canvas(move |c: &mut Canvas| dotted.get().paint_dots(c, dot))).slot(&state.dots);
        let colors = [self.border.lerp(self.muted, 0.5), self.focus];
        let wires = all(canvas(move |c: &mut Canvas| wired.get().paint_wires(c, colors))).slot(&state.wires);
        let ground = div().slot(&state.ground).role(Role::List).absolute().left(0.).top(0.).w(WIDEST).h(0.);
        let cutting = shared.clone();
        let cut = div()
            .slot(&state.cut)
            .access_hidden()
            .absolute()
            .left(0.)
            .top(0.)
            .size(CUT)
            .style(|s| s.display = Display::None)
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(self.surface)
            .shadows(shadows(self, 0.3))
            .cursor(Cursor::Pointer)
            .child(cross(self.text))
            .on_click(move |ui, _| {
                let state = cutting.get();
                if let Some(link) = state.over.take() {
                    state.cut(ui, link);
                }
            });
        // It takes no room and draws nothing.
        let said = text("").slot(&state.said).role(Role::Status).absolute().size(1.).overflow_hidden().opacity(0.);
        let (sized, dragged, wheeled) = (shared.clone(), shared.clone(), shared.clone());
        let (moved, left, pressed, keys) = (shared.clone(), shared.clone(), shared.clone(), shared.clone());
        div()
            .slot(&state.root)
            .local(&shared)
            .relative()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .disabled_opacity(DISABLED)
            .child(on_size(move |ui, size| sized.get().sized(ui, size)))
            .child(dots)
            .child(wires)
            .child(ground.children(nodes))
            .child(cut)
            .child(said)
            .on_drag(move |ui, _, e| dragged.get().drag_ground(ui, e))
            .on_wheel(move |ui, _, by| wheeled.get().wheel(ui, by))
            .on_move(move |ui, _, at| moved.get().look_under(ui, at))
            .on_hover(move |ui, _, is_over| {
                if !is_over {
                    left.get().be_over(ui, None);
                }
            })
            .on_press(move |ui, _, e: PressEvent| {
                let is_double = e.button == PointerButton::Primary && e.count == 2;
                if is_double {
                    let state = pressed.get();
                    let at = state.look.get().to_ground(state.on_page(ui, e.pos));
                    let is_on = |way: &Way| {
                        let place = way.at.now();
                        Rect::new(place.x, place.y, way.size.w, way.size.h).contains(at)
                    };
                    if !state.ways.borrow().values().any(is_on) {
                        state.whole(ui);
                    }
                }
                false
            })
            .on_key(move |ui, _, key| keys.get().key(ui, key))
    }
}
