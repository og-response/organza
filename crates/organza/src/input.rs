use crate::el::HoverHandler;
use crate::geom::{Point, Rect, Size};
use crate::hit::SEARCH_MIN;
use crate::layout::{ellipsis_run, ensure_lines, ensure_run};
use crate::overlay::Reach;
use crate::rich::link_at;
use crate::style;
use crate::text::line_shift;
use crate::tree::{Handlers, LayerKind, NONE, Node, NodeId, Ui};

/// Most rounds of handler calls and layout in one frame.
const SETTLE_ROUNDS: usize = 4;

/// The pointer shape over a node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    /// The arrow.
    Default,
    /// A hand, for things that can be clicked.
    Pointer,
    /// An I-beam, for text.
    Text,
    /// A thin cross, for picking a point.
    Crosshair,
    /// An open hand, for something that can be taken hold of.
    Grab,
    /// A closed hand, for something held.
    Grabbing,
    /// A circle with a slash, for an action that is not allowed.
    NotAllowed,
    /// A two-headed arrow left and right, for resizing across.
    ResizeX,
    /// A two-headed arrow up and down, for resizing up and down.
    ResizeY,
    /// An I-beam on its side, for text whose lines go down.
    VerticalText,
    /// An arrow up, for an edge that can only go there.
    ResizeUp,
    /// An arrow down, for an edge that can only go there.
    ResizeDown,
    /// An arrow to the left, for an edge that can only go there.
    ResizeLeft,
    /// An arrow to the right, for an edge that can only go there.
    ResizeRight,
    /// A two-headed arrow between the top left and the bottom right corner.
    ResizeNwse,
    /// A two-headed arrow between the top right and the bottom left corner.
    ResizeNesw,
    /// For the line between two columns.
    ResizeColumn,
    /// For the line between two rows.
    ResizeRow,
    /// For something that moves in every direction.
    Move,
    /// An arrow with a menu: a click opens the context menu.
    ContextMenu,
    /// An arrow with a bent one: a drop makes a link.
    Alias,
    /// An arrow with a plus: a drop makes a copy.
    Copy,
    /// A magnifying glass with a plus.
    ZoomIn,
    /// A magnifying glass with a minus.
    ZoomOut,
    /// An arrow with a question mark: help is there.
    Help,
    /// An arrow with a sign of work: the app is busy, and can be used.
    Progress,
    /// A sign of work alone: the app is busy, and cannot be used.
    Wait,
    /// No pointer, as over a film or while a game holds the mouse.
    Hidden,
}

impl Cursor {
    /// Every shape. A system shows the nearest one that it has: macOS has no sign of work, Windows no magnifying glass,
    /// and macOS 14 neither that nor the arrows between two corners.
    pub const ALL: [Cursor; 28] = [
        Cursor::Default,
        Cursor::Pointer,
        Cursor::Text,
        Cursor::Crosshair,
        Cursor::Grab,
        Cursor::Grabbing,
        Cursor::NotAllowed,
        Cursor::ResizeX,
        Cursor::ResizeY,
        Cursor::VerticalText,
        Cursor::ResizeUp,
        Cursor::ResizeDown,
        Cursor::ResizeLeft,
        Cursor::ResizeRight,
        Cursor::ResizeNwse,
        Cursor::ResizeNesw,
        Cursor::ResizeColumn,
        Cursor::ResizeRow,
        Cursor::Move,
        Cursor::ContextMenu,
        Cursor::Alias,
        Cursor::Copy,
        Cursor::ZoomIn,
        Cursor::ZoomOut,
        Cursor::Help,
        Cursor::Progress,
        Cursor::Wait,
        Cursor::Hidden,
    ];
}

/// The link span a press landed on: its text and its index. A change of the
/// text's content drops it, see `set_text_node`.
pub(crate) struct PressedLink {
    pub(crate) id: NodeId,
    span: usize,
}

/// A button of the pointer, named by its use and not by its place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerButton {
    /// The button that clicks: the left one of a right-handed mouse.
    #[default]
    Primary,
    /// The button that opens a context menu. On macOS also a Control-click.
    Secondary,
    /// The middle button, or the wheel pressed down.
    Middle,
    /// The side button that goes back.
    Back,
    /// The side button that goes forward.
    Forward,
}

/// A press of a pointer button, given to a node's `on_press` handler. `pos`
/// is in window coordinates and `local` in the node's border box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PressEvent {
    /// The button that went down.
    pub button: PointerButton,
    /// How many presses of this button in a row: 1, 2 for a double press, and
    /// 3 for a triple one and each after it. A press more than half a second or
    /// 4 px away from the last one starts at 1.
    pub count: u32,
    /// The modifier keys held at the press.
    pub modifiers: KeyModifiers,
    /// The pointer in window coordinates, in logical pixels.
    pub pos: Point,
    /// The pointer in the node's border box, in logical pixels.
    pub local: Point,
}

/// A platform input event, in window coordinates in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The pointer moved to `pos`.
    MouseMove {
        /// The pointer's position in window coordinates.
        pos: Point,
    },
    /// A press of the primary button at `pos`.
    MouseDown {
        /// The pointer's position in window coordinates.
        pos: Point,
    },
    /// A press of any button at `pos`. With the primary one it is [`Event::MouseDown`].
    ButtonDown {
        /// The pointer's position in window coordinates.
        pos: Point,
        /// The button that went down.
        button: PointerButton,
    },
    /// A release of the primary button at `pos`. The other buttons have none.
    MouseUp {
        /// The pointer's position in window coordinates.
        pos: Point,
    },
    /// `delta` follows the content: positive x scrolls right, positive y scrolls down.
    Scroll {
        /// The pointer's position in window coordinates.
        pos: Point,
        /// The wheel movement in logical pixels.
        delta: Point,
    },
    /// The pointer left the window.
    MouseExit,
}

/// The modifier keys held during an event: see [`Ui::modifiers`]. They are
/// named as in [`crate::Key`]: on Windows and Linux Control is `command`, the
/// main shortcut key, and Alt is `option`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyModifiers {
    /// Whether Shift is held.
    pub shift: bool,
    /// Whether Control is held, on macOS.
    pub control: bool,
    /// Whether Option (Alt) is held.
    pub option: bool,
    /// Whether Command (Control on Windows and Linux) is held.
    pub command: bool,
}

/// Where a drag is in its course: the press, each move, and the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragPhase {
    /// The press that starts the drag.
    Start,
    /// The pointer moved while the drag runs.
    Move,
    /// The release that ends the drag.
    End,
}

/// A step of a drag, given to the node's `on_drag` handler. `pos` is in
/// window coordinates and `local` in the node's border box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragEvent {
    /// Whether this is the start, a move or the end of the drag.
    pub phase: DragPhase,
    /// The pointer in window coordinates, in logical pixels.
    pub pos: Point,
    /// The pointer in the node's border box, in logical pixels.
    pub local: Point,
}

impl Ui {
    /// Where the pointer is in window coordinates, or None outside the window.
    /// Inside an `on_click` handler it is the point of the click.
    pub fn pointer(&self) -> Option<Point> {
        let viewport = Rect::new(0., 0., self.viewport.w, self.viewport.h);
        self.pointer.filter(|&p| viewport.contains(p))
    }

    /// Whether the primary button or a finger is down. The handlers of its press find it so, and those of its release
    /// do not. For something that goes away by itself, but not while a hand still holds what is on it.
    pub fn is_button_down(&self) -> bool {
        self.button_down
    }

    /// The modifier keys that are held now, for a handler that does something
    /// else with one, as a Shift-click that selects a range. A click runs at
    /// the release of the button, so its handler gets the keys held then, as on
    /// the web, and not those of the press. Enter and Space click with the
    /// modifiers of the key press, and a press by a screen reader
    /// ([`Ui::access_press`]) with none. None are held once the window lost the
    /// keyboard.
    pub fn modifiers(&self) -> KeyModifiers {
        self.modifiers
    }

    /// Says which modifier keys are held. A platform calls it when they change,
    /// before the events that come after; a test calls it before
    /// [`Ui::dispatch`]. It calls no handler and wants no frame.
    pub fn set_modifiers(&mut self, modifiers: KeyModifiers) {
        self.modifiers = modifiers;
    }

    /// The topmost node under `p`, in window coordinates. Overlays come
    /// first, and a modal overlay hides what is under it. Each node is tested
    /// where it is drawn: its base transform, from [`crate::El::scale`],
    /// [`crate::El::rotate`], [`crate::El::translate`] or [`Ui::set_paint`], moves its subtree. Hover,
    /// pressed and focus transforms do not. A node scaled to zero is never
    /// hit, and in place of a disabled one the node above it is. [`Ui::bounds`]
    /// still gives the layout box.
    pub fn hit_test(&self, p: Point) -> Option<NodeId> {
        let hit = self.above_disabled(self.node_at(p)?);
        (hit != NONE).then(|| self.id(hit))
    }

    /// Whether a press at `p`, in window coordinates, starts a drag of a node
    /// with [`crate::El::on_drag`]. A finger moves such a node, and scrolls all else.
    pub fn drags_at(&self, p: Point) -> bool {
        let hit = self.hit_test(p).map_or(NONE, |id| id.idx);
        self.nearest(hit, |n| n.rare.handlers.as_ref().is_some_and(|h| h.on_drag.is_some())) != NONE
    }

    /// The topmost node under `p`, disabled or not.
    pub(crate) fn node_at(&self, p: Point) -> Option<u32> {
        match self.reach(p) {
            Reach::Hit(n) => Some(n),
            Reach::Blocked => None,
            Reach::Page => {
                let viewport = Rect::new(0., 0., self.viewport.w, self.viewport.h);
                self.hit(self.root, Point::default(), viewport, p)
            }
        }
    }

    /// `n`, or the node above all the disabled ones that `n` lies in, which may be NONE.
    fn above_disabled(&self, mut n: u32) -> u32 {
        loop {
            match self.nearest(n, Node::disabled) {
                NONE => return n,
                off => n = self.nodes[off as usize].parent,
            }
        }
    }

    /// The topmost node under `p` in the subtree of `n`. A hidden node, or one
    /// that ignores the pointer, is never hit, and neither is anything under it.
    /// `origin` is the layout origin of `n` and `p` is in the frame that holds
    /// that origin, with the transforms of the ancestors already undone. `clip`
    /// is in the same frame as `p`. What the point cannot be over is skipped, and
    /// the result is the one a walk of every node gives: see [`crate::hit`].
    pub(crate) fn hit(&self, n: u32, origin: Point, clip: Rect, p: Point) -> Option<u32> {
        let node = &self.nodes[n as usize];
        if node.style.display == style::Display::None || node.ignores_pointer {
            return None;
        }
        let size = node.layout.size;
        let rect = Rect::new(origin.x, origin.y, size.width, size.height);
        let centre = Point { x: origin.x + size.width / 2., y: origin.y + size.height / 2. };
        let transform = node.paint.moved();
        let q = transform.inverse(centre, p)?;
        let inside = rect.contains(q) && clip.contains(p);
        if node.children.is_empty() {
            return inside.then_some(n);
        }
        let mut child_clip = transform.inverse_cut(centre, clip, p)?;
        let mut scroll = Point::default();
        if node.clips() && n != self.root {
            child_clip = child_clip.intersect(&node.padding_box(origin));
            if !child_clip.contains(q) {
                return inside.then_some(n);
            }
        }
        if node.own_layer != NONE && n != self.root {
            scroll = self.layers[node.own_layer as usize].scroll;
        }
        // A node with one child is walked: asking about its box costs about what its walk does.
        if !inside && node.children.len() >= 2 && !self.may_hold(n, origin, p) {
            return None;
        }
        let order = self.drawn_order(n);
        let kids = if let Some(order) = &order {
            &order[..]
        } else if node.children.len() < SEARCH_MIN {
            &node.children[..]
        } else {
            &node.children[self.children_near(n, origin, scroll, q)]
        };
        for &c in kids.iter().rev() {
            let loc = self.nodes[c as usize].layout.location;
            let o = Point { x: origin.x + loc.x - scroll.x, y: origin.y + loc.y - scroll.y };
            if let Some(h) = self.hit(c, o, child_clip, q) {
                return Some(h);
            }
        }
        inside.then_some(n)
    }

    /// The window point `p` in the layout coordinates of node `n`, relative to
    /// its layout box: undoes the base transforms of `n` and its ancestors,
    /// from the top down. None when a transform cannot be undone or `n` is stale.
    pub(crate) fn local_point(&self, n: u32, p: Point) -> Option<Point> {
        let mut chain = Vec::new();
        let mut a = n;
        while a != NONE {
            chain.push(a);
            a = self.nodes[a as usize].parent;
        }
        let mut q = p;
        for &a in chain.iter().rev() {
            let transform = self.nodes[a as usize].paint.moved();
            if transform.is_identity() {
                continue;
            }
            let r = self.bounds(self.id(a))?;
            q = transform.inverse(r.center(), q)?;
        }
        let origin = self.bounds(self.id(n))?;
        Some(Point { x: q.x - origin.x, y: q.y - origin.y })
    }

    /// Routes an input event. Returns whether anything reacted.
    pub fn dispatch(&mut self, event: Event) -> bool {
        self.catch_up();
        match event {
            Event::MouseMove { pos } => {
                if self.move_window(pos) {
                    return true;
                }
                if self.is_with_system() {
                    // An event from before the system had the pointer.
                    return false;
                }
                self.pointer = Some(pos);
                self.wake_shaders();
                let dragged = self.drag_to(pos) | self.drag_selection(pos);
                let moved = self.move_node_drag(pos);
                let carried = self.move_value(pos);
                let hovered = self.update_hover();
                let heard = self.tell_move(pos);
                hovered || heard || dragged || moved || carried
            }
            Event::MouseExit => {
                self.pointer = None;
                self.button_down = false;
                self.wake_shaders();
                let cancelled = self.leave_value();
                // A value that goes on outside may come back.
                let ended = !self.holds_value() && self.end_node_drag(self.node_drag_at);
                self.release_drag();
                let released = self.set_active_node(NONE);
                let hovered = self.update_hover();
                ended || cancelled || released || hovered
            }
            Event::MouseDown { pos } => self.press(pos, PointerButton::Primary),
            Event::ButtonDown { pos, button } => self.press(pos, button),
            Event::MouseUp { pos } => {
                self.pointer = Some(pos);
                self.button_down = false;
                self.release_window();
                let ended = self.end_node_drag(pos);
                let hovered = self.update_hover();
                let carried = self.release_value(pos);
                let selected = self.release_selection();
                self.release_drag();
                let released = self.set_active_node(NONE);
                let hit = self.hit_test(pos).map_or(NONE, |id| id.idx);
                let target = self.clickable(hit);
                let pressed = std::mem::replace(&mut self.pressed, NONE);
                let link = self.pressed_link.take();
                if !carried && !selected && self.click_link(link, hit, pos) {
                    return true;
                }
                if !carried && !selected && target != NONE && target == pressed {
                    self.click(target);
                    return true;
                }
                released || ended || hovered || carried || selected
            }
            Event::Scroll { pos, delta } => {
                if !(delta.x.is_finite() && delta.y.is_finite()) {
                    return false;
                }
                self.pointer = Some(pos);
                self.update_hover();
                self.refresh_target();
                let Some(hit) = self.hit_test(pos) else { return false };
                let took = self.wheel_walk(hit, delta);
                if took {
                    self.update_hover();
                    self.refresh_target();
                }
                took
            }
        }
    }

    /// The pointer is at `pos` with the value that the system drags as files.
    pub(crate) fn carry_pointer(&mut self, pos: Point) {
        self.catch_up();
        self.pointer = Some(pos);
        self.move_node_drag(pos);
        self.retarget(pos);
        self.update_hover();
    }

    /// The pointer left the window with that value.
    pub(crate) fn drop_pointer(&mut self) {
        self.pointer = None;
        self.update_hover();
    }

    /// The system had the release of the button, at `pos`: the press ends, and clicks nothing.
    pub(crate) fn end_press(&mut self, pos: Point) {
        self.button_down = false;
        self.end_node_drag(pos);
        self.release_drag();
        self.release_selection();
        self.set_active_node(NONE);
        self.pressed = NONE;
        self.pressed_link = None;
        self.carry.dragged = false;
        self.request_frame();
    }

    /// Has the press that is down now click nothing when it ends: for a handler of [`crate::El::on_drag`] that has taken
    /// what was pressed away, and with it what in it would be clicked at the release. The drag goes on.
    pub fn cancel_click(&mut self) {
        self.set_active_node(NONE);
        self.pressed = NONE;
        self.pressed_link = None;
    }

    /// A press of `button` at `pos`. The overlays see it first. Then the primary
    /// button does what it does by itself, and last the `on_any_press` and the
    /// `on_press` handlers run, so what they change, such as the focus, stays.
    fn press(&mut self, pos: Point, button: PointerButton) -> bool {
        let primary = button == PointerButton::Primary;
        self.pointer = Some(pos);
        self.key_last = false;
        if primary {
            self.button_down = true;
            self.press_window(pos);
        }
        let moved = self.update_hover();
        if let Some(taken) = self.press_overlays(pos) {
            return taken || moved;
        }
        let hit = self.hit_test(pos);
        let count = self.count_press(pos, button);
        let reacted = primary && self.press_primary(hit.map_or(NONE, |id| id.idx), pos, count);
        if let Some(hit) = hit {
            self.tell_press(hit, pos, button, count);
        }
        let taken = hit.is_some_and(|hit| self.press_walk(hit, pos, button, count));
        reacted || taken || moved
    }

    /// What the primary button does by itself on the node `hit` (or NONE): the
    /// focus, the caret, a selection, a drag, and the start of a click.
    fn press_primary(&mut self, hit: u32, pos: Point, count: u32) -> bool {
        self.pressed_link = self.press_link(hit, pos);
        let focused = self.press_focus(hit);
        let typed = self.press_text(hit, pos, count);
        let selecting = self.press_selection(hit, pos, count);
        self.pressed = self.clickable(hit);
        let pressing = self.set_active_node(self.nearest(hit, |n| n.rare.active.is_some()));
        let dragging = self.start_node_drag(hit, pos);
        let carrying = self.press_value(hit, pos);
        self.pressed != NONE || pressing || focused || typed || selecting || dragging || carrying
    }

    /// Tells the `on_any_press` handlers from `hit` up to the root of a press.
    fn tell_press(&mut self, hit: NodeId, pos: Point, button: PointerButton, count: u32) {
        let mut at = Some(hit);
        while let Some(id) = at {
            // A handler may have removed the nodes above its own.
            let Some(n) = self.resolve(id) else { break };
            at = self.parent(id);
            if self.nodes[n as usize].rare.handlers.as_ref().is_some_and(|h| h.on_any_press.is_some()) {
                let event = self.press_event(n, pos, button, count);
                self.call_handler(n, |h| &mut h.on_any_press, |ui, id, h| h(ui, id, event));
            }
        }
    }

    fn press_event(&self, n: u32, pos: Point, button: PointerButton, count: u32) -> PressEvent {
        let local = self.local_point(n, pos).unwrap_or(pos);
        PressEvent { button, count, modifiers: self.modifiers, pos, local }
    }

    /// Sends a press from `hit` up to the root, until an `on_press` handler
    /// takes it. Returns whether one did.
    fn press_walk(&mut self, hit: NodeId, pos: Point, button: PointerButton, count: u32) -> bool {
        let mut at = Some(hit);
        while let Some(id) = at {
            // A handler may have removed the nodes above its own.
            let Some(n) = self.resolve(id) else { break };
            at = self.parent(id);
            if !self.nodes[n as usize].rare.handlers.as_ref().is_some_and(|h| h.on_press.is_some()) {
                continue;
            }
            let event = self.press_event(n, pos, button, count);
            if self.call_handler(n, |h| &mut h.on_press, |ui, id, h| h(ui, id, event)) == Some(true) {
                return true;
            }
        }
        false
    }

    /// Calls the `on_press` of node `n` for a single press of the primary button
    /// in its middle, without a pointer. Returns whether the handler used it.
    pub(crate) fn press_middle(&mut self, n: u32) -> bool {
        let pos = self.drawn_bounds(self.id(n)).unwrap_or_default().center();
        let event = self.press_event(n, pos, PointerButton::Primary, 1);
        self.call_handler(n, |h| &mut h.on_press, |ui, id, h| h(ui, id, event)) == Some(true)
    }

    /// Sends the wheel from `hit` up to the root. At each node its `on_wheel`
    /// handlers run first, then its own scrolling. Each axis goes to the first
    /// node that moves on it, and the walk ends when both axes are spent or an
    /// `on_wheel` handler takes the wheel. Returns whether anything moved.
    fn wheel_walk(&mut self, hit: NodeId, delta: Point) -> bool {
        let mut left = delta;
        let mut moved = false;
        let mut at = Some(hit);
        while let Some(id) = at {
            let Some(n) = self.resolve(id) else { break };
            at = self.parent(id);
            if self.call_wheel(n, left) {
                return true;
            }
            // A handler may have removed its own node, which then has nothing left to scroll.
            let Some(n) = self.resolve(id) else { continue };
            if self.wheel_input(n, left.y) {
                left.y = 0.;
                moved = true;
            }
            let rest = self.scroll_box_wheel(n, left);
            moved |= rest != left;
            left = rest;
            if moved && left == Point::default() {
                return true;
            }
        }
        moved
    }

    /// Calls the `on_wheel` handlers of node `n`. Returns whether one took the wheel.
    fn call_wheel(&mut self, n: u32, delta: Point) -> bool {
        self.call_handler(n, |h| &mut h.on_wheel, |ui, id, h| h(ui, id, delta)) == Some(true)
    }

    /// Scrolls the scroll box `n` by `delta` on each axis it can move. Returns
    /// the part of `delta` it did not move. A box that a handler removed took all of it.
    fn scroll_box_wheel(&mut self, n: u32, delta: Point) -> Point {
        let own = self.nodes[n as usize].own_layer;
        if own == NONE || self.layers[own as usize].kind != LayerKind::Scroll {
            return delta;
        }
        let id = self.id(n);
        let before = self.layers[own as usize].scroll;
        self.set_scroll(id, Point { x: before.x + delta.x, y: before.y + delta.y });
        let Some(after) = self.scroll_at(id) else { return Point::default() };
        Point { x: if after.x != before.x { 0. } else { delta.x }, y: if after.y != before.y { 0. } else { delta.y } }
    }

    /// The nearest of `n` and its ancestors that `has` accepts, or NONE.
    pub(crate) fn nearest(&self, mut n: u32, has: impl Fn(&Node) -> bool) -> u32 {
        while n != NONE {
            if has(&self.nodes[n as usize]) {
                return n;
            }
            n = self.nodes[n as usize].parent;
        }
        NONE
    }

    fn clickable(&self, n: u32) -> u32 {
        self.nearest(n, |node| node.rare.handlers.as_ref().is_some_and(|h| h.on_click.is_some()))
    }

    /// The pointer shape under the pointer: the nearest node that sets one.
    /// While a value is dragged it is [`Cursor::Grabbing`] over the whole window.
    pub fn cursor(&self) -> Cursor {
        if self.value_dragged() {
            return Cursor::Grabbing;
        }
        let Some((p, hit)) = self.pointer.and_then(|p| Some((p, self.hit_test(p)?))) else { return Cursor::Default };
        if self.link_at(hit.idx, p).is_some() {
            return Cursor::Pointer;
        }
        let n = self.nearest(hit.idx, |node| node.cursor().is_some() || node.selectable());
        let own = self.nodes.get(n as usize).and_then(Node::cursor);
        own.or_else(|| self.selection_cursor(hit.idx)).or_else(|| self.cursor_above(n)).unwrap_or_default()
    }

    /// The shape of the nearest node above `n` that sets one.
    fn cursor_above(&self, n: u32) -> Option<Cursor> {
        let parent = self.nodes.get(n as usize)?.parent;
        let n = self.nearest(parent, |node| node.cursor().is_some());
        self.nodes.get(n as usize)?.cursor()
    }

    /// Makes `target` the node whose pressed paint is shown. Returns whether
    /// it changed.
    fn set_active_node(&mut self, target: u32) -> bool {
        if target == self.active_node {
            return false;
        }
        let old = std::mem::replace(&mut self.active_node, target);
        self.move_flag(old, target, |n| &mut n.pressed);
        true
    }

    /// Moves a per-node flag (hovered or pressed) from `old` to `new`, easing
    /// the paint of both.
    pub(crate) fn move_flag(&mut self, old: u32, new: u32, flag: fn(&mut Node) -> &mut bool) {
        let old = if old != NONE && self.nodes[old as usize].live { old } else { NONE };
        let old_from = if old != NONE { self.transition_from(old) } else { None };
        let new_from = if new != NONE { self.transition_from(new) } else { None };
        if old != NONE {
            *flag(&mut self.nodes[old as usize]) = false;
            // A transition cut short may leave its opacity unencoded, so children are encoded again.
            let was_animating = self.nodes[old as usize].rare.anim.is_some();
            self.transition_to(old, old_from);
            self.queue_paint_change(old, was_animating);
        }
        if new != NONE {
            *flag(&mut self.nodes[new as usize]) = true;
            let was_animating = self.nodes[new as usize].rare.anim.is_some();
            self.transition_to(new, new_from);
            self.queue_paint_change(new, was_animating);
        }
    }

    /// The index of the link span of the text `n` that is under the window point `pos`. None
    /// for a node that has no `on_span_click` handler, and for a text whose lines are not
    /// laid out for its box: [`Self::ready_links`] makes them so at a press and a release, and a
    /// frame does at its draw.
    pub(crate) fn link_at(&self, n: u32, pos: Point) -> Option<usize> {
        let node = &self.nodes[n as usize];
        node.rare.handlers.as_ref()?.on_span.as_ref()?;
        let t = node.text.as_deref()?;
        let content = node.content_box(Point::default());
        if t.spans.is_empty() || t.lines_width != t.wrap_width(content.w) {
            return None;
        }
        let local = self.local_point(n, pos)?;
        let (x, y) = (local.x - content.x, local.y - content.y);
        if y.is_nan() || y < 0. {
            return None;
        }
        let line = t.lines.get((y / t.style.line_height_px()) as usize)?;
        link_at(t.drawn().0?, line, &t.spans, x - line_shift(t.style.align, content.w, line.width))
    }

    /// Lays out the lines of the text `n` for its box if it has an `on_span_click` handler and
    /// they are not: the box may be sized without them, and they are made when it is drawn.
    fn ready_links(&mut self, n: u32) {
        if !self.nodes[n as usize].rare.handlers.as_ref().is_some_and(|h| h.on_span.is_some()) {
            return;
        }
        let Ui { nodes, text, shapes, frame, work, .. } = self;
        let node = &mut nodes[n as usize];
        let width = node.content_box(Point::default()).w;
        let Some(t) = node.text.as_deref_mut() else { return };
        let width = t.wrap_width(width);
        if t.lines_width == width {
            return;
        }
        ensure_run(t, &mut **text, shapes, *frame, &mut work.shapes);
        let ellipsis = ellipsis_run(t, &mut **text, shapes, *frame);
        ensure_lines(t, width, ellipsis.as_ref());
    }

    /// The link a press at `pos` on node `hit` (or NONE) lands on.
    fn press_link(&mut self, hit: u32, pos: Point) -> Option<PressedLink> {
        if hit == NONE {
            return None;
        }
        self.ready_links(hit);
        let span = self.link_at(hit, pos)?;
        Some(PressedLink { id: self.id(hit), span })
    }

    /// Calls the `on_span_click` handler for a release at `pos` on node `hit` (or NONE) that
    /// ends `pressed`. Returns whether it ran: the press and the release are on the same
    /// link of the same text, and the text has not changed in between.
    fn click_link(&mut self, pressed: Option<PressedLink>, hit: u32, pos: Point) -> bool {
        let Some(PressedLink { id, span }) = pressed else { return false };
        if hit == NONE || self.id(hit) != id {
            return false;
        }
        self.ready_links(hit);
        if self.link_at(hit, pos) != Some(span) {
            return false;
        }
        self.call_handler(hit, |h| &mut h.on_span, |ui, id, h| h(ui, id, span)).is_some()
    }

    /// Calls the click handler of node `n`. Returns whether it had one.
    pub(crate) fn click(&mut self, n: u32) -> bool {
        self.call_handler(n, |h| &mut h.on_click, |ui, id, h| h(ui, id)).is_some()
    }

    /// Takes out the handler that `slot` picks from node `n`, calls it with
    /// `call` and puts it back if the node is still live. Returns None when
    /// the node has no such handler. The handler is out while it runs, so
    /// it may use the Ui.
    pub(crate) fn call_handler<H: ?Sized, R>(
        &mut self,
        n: u32,
        slot: fn(&mut Handlers) -> &mut Option<Box<H>>,
        call: impl FnOnce(&mut Ui, NodeId, &mut H) -> R,
    ) -> Option<R> {
        let handlers = self.nodes[n as usize].rare.get_mut()?.handlers.as_mut()?;
        let mut handler = slot(handlers).take()?;
        let id = self.id(n);
        let out = call(self, id, &mut *handler);
        if self.is_live(id)
            && let Some(h) = self.nodes[n as usize].rare.get_mut().and_then(|r| r.handlers.as_mut())
        {
            slot(h).get_or_insert(handler);
        }
        Some(out)
    }

    /// Starts a drag of the nearest node above `hit` that has an `on_drag`
    /// handler. Returns whether one started.
    fn start_node_drag(&mut self, hit: u32, pos: Point) -> bool {
        self.end_node_drag(pos);
        let n = self.nearest(hit, |n| n.rare.handlers.as_ref().is_some_and(|h| h.on_drag.is_some()));
        if n == NONE {
            return false;
        }
        self.node_drag = n;
        self.node_drag_at = pos;
        self.send_drag(n, DragPhase::Start, pos);
        true
    }

    /// Sends a move to the dragged node, wherever the pointer is. Returns
    /// whether it was sent: a node that was turned off meanwhile hears only the end.
    fn move_node_drag(&mut self, pos: Point) -> bool {
        let n = self.node_drag;
        if n == NONE || self.is_disabled(n) {
            return false;
        }
        self.node_drag_at = pos;
        self.send_drag(n, DragPhase::Move, pos);
        true
    }

    /// Ends the dragged node's drag with an end at `pos`. Returns whether
    /// there was a drag.
    fn end_node_drag(&mut self, pos: Point) -> bool {
        let n = std::mem::replace(&mut self.node_drag, NONE);
        if n == NONE {
            return false;
        }
        self.send_drag(n, DragPhase::End, pos);
        true
    }

    fn send_drag(&mut self, n: u32, phase: DragPhase, pos: Point) {
        let local = self.local_point(n, pos).unwrap_or(pos);
        self.call_handler(n, |h| &mut h.on_drag, |ui, id, h| h(ui, id, DragEvent { phase, pos, local }));
    }

    /// Calls `on_hover` of the nodes the pointer entered or left since the
    /// last call: leaves from the inside out, then enters from the outside in.
    fn update_enter(&mut self, hit: Option<NodeId>) {
        let old = std::mem::take(&mut self.entered);
        let has = |h: &Handlers| h.on_hover.is_some() || h.on_move.is_some();
        self.entered = self.tell_inside(hit, old, has, |h| &mut h.on_hover);
    }

    /// Tells the `on_move` handlers of the nodes the pointer is in, from the
    /// inside out, that it is at `pos` now. Returns whether there was one.
    fn tell_move(&mut self, pos: Point) -> bool {
        let mut heard = false;
        for id in self.entered.clone() {
            // A handler may have removed the nodes above its own.
            let Some(n) = self.resolve(id) else { continue };
            let local = self.local_point(n, pos).unwrap_or(pos);
            heard |= self.call_handler(n, |h| &mut h.on_move, |ui, id, h| h(ui, id, local)).is_some();
        }
        heard
    }

    /// Calls a handler, which `has` finds and `slot` picks, with false on the
    /// nodes of `old` that `at` is no longer in, from the inside out, and then
    /// with true on the ones it is in now, from the outside in. Returns those.
    pub(crate) fn tell_inside(
        &mut self,
        at: Option<NodeId>,
        old: Vec<NodeId>,
        has: fn(&Handlers) -> bool,
        slot: fn(&mut Handlers) -> &mut Option<HoverHandler>,
    ) -> Vec<NodeId> {
        let mut chain = Vec::new();
        let mut n = at.map_or(NONE, |id| id.idx);
        while n != NONE {
            if self.nodes[n as usize].rare.handlers.as_deref().is_some_and(has) {
                chain.push(self.id(n));
            }
            n = self.nodes[n as usize].parent;
        }
        let left = old.iter().filter(|id| !chain.contains(id)).map(|&id| (id, false));
        let entered = chain.iter().rev().filter(|id| !old.contains(id)).map(|&id| (id, true));
        for (id, inside) in left.chain(entered) {
            if let Some(n) = self.resolve(id) {
                self.call_handler(n, slot, |ui, id, h| h(ui, id, inside));
            }
        }
        chain.retain(|&id| self.is_live(id));
        chain
    }

    pub(crate) fn update_hover(&mut self) -> bool {
        let hit = self.pointer.and_then(|p| self.hit_test(p));
        self.update_enter(hit);
        let target = hit.map_or(NONE, |hit| self.nearest(hit.idx, |n| n.rare.hover.is_some()));
        if target == self.hovered {
            return false;
        }
        let old = std::mem::replace(&mut self.hovered, target);
        self.move_flag(old, target, |n| &mut n.hovered);
        true
    }

    /// Whether the pointer is a finger, which rests over nothing: what comes for a pointer that rests, such as a
    /// tooltip, leaves it alone.
    pub fn pointer_is_finger(&self) -> bool {
        self.finger
    }

    /// Says whether the pointer is a finger from now on. The crates of the systems do, through
    /// `organza_shell::Shell`, and a test may.
    pub fn set_pointer_is_finger(&mut self, is_finger: bool) {
        self.finger = is_finger;
    }

    /// The node under the pointer that has a hover paint: the nearest one, or None.
    pub fn hovered(&self) -> Option<NodeId> {
        (self.hovered != NONE).then(|| self.id(self.hovered))
    }

    /// The size of the box a node's children scroll in: its border box less
    /// the borders and the scrollbars.
    pub(crate) fn scroll_view(&self, n: u32) -> Size {
        let l = &self.nodes[n as usize].layout;
        Size {
            w: l.size.width - l.border.left - l.border.right - l.scrollbar_size.width,
            h: l.size.height - l.border.top - l.border.bottom - l.scrollbar_size.height,
        }
    }

    /// How far the node's content can scroll on each axis, in logical pixels:
    /// the content past its view. An axis that does not scroll gives 0.
    pub(crate) fn max_scroll_of(&self, n: u32) -> Point {
        let node = &self.nodes[n as usize];
        let content = node.layout.scrollable_overflow_rect;
        let view = self.scroll_view(n);
        Point {
            x: if node.style.overflow.x == style::Overflow::Scroll { (content.right - view.w).max(0.) } else { 0. },
            y: if node.style.overflow.y == style::Overflow::Scroll { (content.bottom - view.h).max(0.) } else { 0. },
        }
    }

    /// How far the node's content can scroll down, in logical pixels: the
    /// content's height past its view. 0 when nothing overflows or y does not
    /// scroll, and None for a stale id.
    pub fn max_scroll(&self, id: NodeId) -> Option<f32> {
        self.resolve(id).map(|n| self.max_scroll_of(n).y)
    }

    /// How far the node's content can scroll sideways, as [`Ui::max_scroll`].
    pub fn max_scroll_x(&self, id: NodeId) -> Option<f32> {
        self.resolve(id).map(|n| self.max_scroll_of(n).x)
    }

    /// The scroll offset of a node's layer on each axis, or None for a node
    /// with no layer of its own. A scroll container has one.
    fn scroll_at(&self, id: NodeId) -> Option<Point> {
        let n = self.resolve(id)?;
        let own = self.nodes[n as usize].own_layer;
        (own != NONE).then(|| self.layers[own as usize].scroll)
    }

    /// The vertical scroll offset in logical pixels, or None for a node with no layer of its own.
    pub fn scroll_y(&self, id: NodeId) -> Option<f32> {
        self.scroll_at(id).map(|p| p.y)
    }

    /// The sideways scroll offset in logical pixels, or None for a node with no layer of its own.
    pub fn scroll_x(&self, id: NodeId) -> Option<f32> {
        self.scroll_at(id).map(|p| p.x)
    }

    /// Scrolls a scroll container down, clamped to its content. Leaves the
    /// sideways offset alone. A NaN or infinite `y`, a stale id and a node
    /// without a layer do nothing.
    pub fn scroll_to(&mut self, id: NodeId, y: f32) {
        let Some(at) = self.scroll_at(id) else { return };
        self.set_scroll(id, Point { x: at.x, y });
    }

    /// Scrolls a scroll container sideways, clamped to its content. Leaves the
    /// vertical offset alone. The same no-ops as [`Ui::scroll_to`].
    pub fn scroll_to_x(&mut self, id: NodeId, x: f32) {
        let Some(at) = self.scroll_at(id) else { return };
        self.set_scroll(id, Point { x, y: at.y });
    }

    /// Moves a scroll container to `to`, clamped to its content on each axis,
    /// and calls its `on_scroll` once if the offset changed. Costs no layout,
    /// and no encoding unless it goes far (see [`Layer::scroll_to`](crate::tree::Layer::scroll_to)):
    /// the layer moves at draw time. A NaN or infinite component, a stale id and a node without a layer do nothing.
    pub(crate) fn set_scroll(&mut self, id: NodeId, to: Point) {
        let Some(n) = self.resolve(id) else { return };
        let own = self.nodes[n as usize].own_layer;
        if own == NONE || !(to.x.is_finite() && to.y.is_finite()) {
            return;
        }
        let max = self.max_scroll_of(n);
        let to = Point { x: to.x.clamp(0., max.x), y: to.y.clamp(0., max.y) };
        if self.layers[own as usize].scroll == to {
            return;
        }
        self.layers[own as usize].scroll_to(to);
        self.wants_frame = true;
        self.hover_stale = true;
        self.fire_scroll(n);
    }

    /// Calls the `on_scroll` handler of node `n`, if it has one.
    fn fire_scroll(&mut self, n: u32) {
        self.call_handler(n, |h| &mut h.on_scroll, |ui, id, h| h(ui, id));
    }

    /// Clamps every scroll container's offset to its content, and records the
    /// containers that moved for [`Ui::settle`]. Runs after each layout.
    pub(crate) fn clamp_scrolls(&mut self) {
        for l in 0..self.layers.len() {
            let layer = &self.layers[l];
            if !layer.live || layer.kind != LayerKind::Scroll {
                continue;
            }
            let (n, at) = (layer.root, layer.scroll);
            let max = self.max_scroll_of(n);
            let clamped = Point { x: at.x.clamp(0., max.x), y: at.y.clamp(0., max.y) };
            if clamped != at {
                self.layers[l].scroll_to(clamped);
                self.hover_stale = true;
                let id = self.id(n);
                if !self.scroll_moved.contains(&id) {
                    self.scroll_moved.push(id);
                }
            }
        }
    }

    /// Calls the handlers that a layout makes due: `on_scroll` of the
    /// containers that moved, each once, `on_hover` of the nodes that came
    /// under the pointer or left it, `on_focus_visible` when the focus that shows
    /// moved, and `on_scroll_metrics` of the containers whose metrics changed. Then lays out again, so what a handler changes
    /// is laid out in this frame. A container that was removed in the meantime
    /// is skipped, and a node that takes its slot is not called. After
    /// [`SETTLE_ROUNDS`] the pending moves are dropped: their offsets are
    /// already clamped, and the metrics are reported by the next frame.
    pub(crate) fn settle(&mut self) {
        for _ in 0..SETTLE_ROUNDS {
            let moved = std::mem::take(&mut self.scroll_moved);
            let hover_stale = std::mem::take(&mut self.hover_stale);
            if moved.is_empty() && !hover_stale && !self.metrics_pending() && !self.focus_untold() {
                return;
            }
            for id in moved {
                if let Some(n) = self.resolve(id) {
                    self.fire_scroll(n);
                }
            }
            if hover_stale {
                self.update_hover();
                self.refresh_target();
            }
            self.fire_metrics();
            self.tell_focus();
            self.layout();
            self.reveal_resized_focus();
        }
        self.scroll_moved.clear();
    }

    /// Where the node's layout box is drawn in the window: [`Ui::bounds`] with
    /// the base transforms of the node and of its ancestors applied. Under a
    /// rotation it is the smallest upright box around it. Hover,
    /// pressed and focus transforms are not applied. None for a stale id, or
    /// when a base scale is not finite, since nothing is drawn then.
    pub fn drawn_bounds(&self, id: NodeId) -> Option<Rect> {
        let n = self.resolve(id)?;
        self.map_drawn(n, self.bounds(id)?)
    }

    /// The part of [`Ui::drawn_bounds`] that is inside of the window and of all
    /// the scroll containers and other clipping nodes around the node. None when
    /// nothing is left, as for a row that is scrolled away.
    pub fn seen_bounds(&self, id: NodeId) -> Option<Rect> {
        let mut seen = self.drawn_bounds(id)?.intersect(&Rect::new(0., 0., self.viewport.w, self.viewport.h));
        let mut around = self.nodes[self.resolve(id)? as usize].parent;
        while around != NONE {
            let node = &self.nodes[around as usize];
            if node.clips() && around != self.root {
                let at = self.bounds(self.id(around))?;
                let inside = node.padding_box(Point { x: at.x, y: at.y });
                seen = seen.intersect(&self.map_drawn(around, inside)?);
            }
            around = node.parent;
        }
        (seen.w > 0. && seen.h > 0.).then_some(seen)
    }

    /// Maps the box `r`, given in the layout frame of node `n`, through the
    /// base transforms of `n` and of its ancestors, from `n` upwards, and gives
    /// the smallest upright box around it. Each centre is the untransformed
    /// centre of its node's box.
    pub(crate) fn map_drawn(&self, n: u32, r: Rect) -> Option<Rect> {
        let mut corners = r.corners();
        let mut cur = n;
        while cur != NONE {
            let transform = self.nodes[cur as usize].paint.moved();
            if !transform.is_identity() {
                if !transform.transform.scale.is_finite() {
                    return None;
                }
                let centre = self.bounds(self.id(cur))?.center();
                corners = corners.map(|p| transform.apply(centre, p));
            }
            cur = self.nodes[cur as usize].parent;
        }
        Some(Rect::around(corners))
    }

    /// Where the node's layout box is in the window, after scrolling. Transforms
    /// from [`crate::El::scale`] and [`crate::El::translate`] are not applied: see
    /// [`Ui::drawn_bounds`] for where a node is drawn.
    pub fn bounds(&self, id: NodeId) -> Option<Rect> {
        let n = self.resolve(id)?;
        let size = self.nodes[n as usize].layout.size;
        let mut p = Point::default();
        let mut cur = n;
        while cur != NONE {
            let node = &self.nodes[cur as usize];
            let parent = node.parent;
            if cur != self.root && cur != self.overlay_host {
                p.x += node.layout.location.x;
                p.y += node.layout.location.y;
            }
            if parent != NONE {
                let own = self.nodes[parent as usize].own_layer;
                if own != NONE && parent != self.root {
                    let s = self.layers[own as usize].scroll;
                    p.x -= s.x;
                    p.y -= s.y;
                }
            }
            cur = parent;
        }
        Some(Rect::new(p.x, p.y, size.width, size.height))
    }
}
