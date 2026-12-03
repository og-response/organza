//! Drag and drop. A press on a node with a value holds the value; once the
//! pointer moves past [`DRAG_DISTANCE`] the value is carried, and a release
//! over a node that takes the value's type hands it to that node's `on_drop`
//! handlers. Files from the system are held over the window and dropped the
//! same way, as [`Files`].

use std::any::{Any, TypeId};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use crate::el::HoverHandler;
use crate::geom::Point;
use crate::tree::{NONE, Node, NodeId, Ui};

/// How far, in logical pixels, a press must move before it is a drag.
const DRAG_DISTANCE: f32 = 4.;

/// Where a value or files were let go: the window point and the point in the
/// node's border box, as [`crate::DragEvent`] gives them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropEvent {
    /// The pointer in window coordinates, in logical pixels.
    pub pos: Point,
    /// The pointer in the node's border box, in logical pixels.
    pub local: Point,
}

/// Files from the system. A window gets them as they are dropped on it, and
/// `on_drop::<Files>` takes them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files(pub Vec<PathBuf>);

pub(crate) type DropHandler = Box<dyn FnMut(&mut Ui, NodeId, &dyn Any, DropEvent)>;

/// One `on_drop` handler: the type it takes, and the handler itself, which
/// is taken out while it runs.
pub(crate) struct DropEntry {
    pub(crate) ty: TypeId,
    pub(crate) call: Option<DropHandler>,
}

/// The drag and drop of a node: the value it carries, its `on_drop`
/// handlers in the order added, and its `on_drop_over` handler.
#[derive(Default)]
pub(crate) struct Drops {
    pub(crate) value: Option<Rc<dyn Any>>,
    pub(crate) entries: Vec<DropEntry>,
    pub(crate) over: Option<HoverHandler>,
}

impl Drops {
    fn accepts(&self, ty: TypeId) -> bool {
        self.entries.iter().any(|e| e.ty == ty)
    }
}

/// What the pointer holds: nothing, a value pressed on a node, or files over the window.
#[derive(Default)]
pub(crate) enum Held {
    #[default]
    Nothing,
    /// A value, pressed on `source`, which becomes a drag once `started`.
    Value { source: NodeId, value: Rc<dyn Any>, press: Point, started: bool },
    Files,
}

impl Held {
    /// The type a drop must take: the held value's, or `Files`.
    fn kind(&self) -> Option<TypeId> {
        match self {
            Held::Nothing => None,
            Held::Value { value, .. } => Some(Any::type_id(&**value)),
            Held::Files => Some(TypeId::of::<Files>()),
        }
    }
}

/// The pointer's carry: what it holds, the node that takes it now, the last
/// place it was held at, and whether the press became a drag, so that its
/// release clicks nothing. `over` queues the `on_drop_over` calls made while
/// one runs, and `calling` says that one runs.
#[derive(Default)]
pub(crate) struct Carry {
    held: Held,
    target: Option<NodeId>,
    at: Point,
    dragged: bool,
    over: VecDeque<(NodeId, bool)>,
    calling: bool,
}

/// The drop handlers of a node, if it has any.
fn drops_of(node: &Node) -> Option<&Drops> {
    node.handlers.as_ref()?.drops.as_deref()
}

impl Ui {
    /// Holds the value of the nearest node above `hit` that has one. A press
    /// inside a text input of that node selects text and holds nothing.
    /// Returns whether a value is held.
    pub(crate) fn press_value(&mut self, hit: u32, pos: Point) -> bool {
        self.clear_carry();
        self.carry.dragged = false;
        let source = self.nearest(hit, |n| drops_of(n).is_some_and(|d| d.value.is_some()));
        if source == NONE {
            return false;
        }
        let input = self.nearest(hit, |n| n.input.is_some());
        if input != NONE && self.is_under(input, source) {
            return false;
        }
        let Some(value) = drops_of(&self.nodes[source as usize]).and_then(|d| d.value.clone()) else { return false };
        self.carry.held = Held::Value { source: self.id(source), value, press: pos, started: false };
        true
    }

    /// Starts the drag of a held value once the pointer is past
    /// [`DRAG_DISTANCE`] from its press. Returns whether the held value is
    /// being dragged.
    fn start_drag(&mut self, pos: Point) -> bool {
        let Held::Value { press, started, .. } = &mut self.carry.held else { return false };
        if !*started {
            let (dx, dy) = (pos.x - press.x, pos.y - press.y);
            if dx.hypot(dy) <= DRAG_DISTANCE {
                return false;
            }
            *started = true;
            self.carry.dragged = true;
        }
        true
    }

    /// Moves a held value's drag to `pos`, starting it first when the pointer
    /// is far enough from the press. Returns whether a value is being dragged.
    pub(crate) fn move_value(&mut self, pos: Point) -> bool {
        let dragged = self.start_drag(pos);
        if dragged {
            self.retarget(pos);
        }
        dragged
    }

    /// Ends the press at `pos`. A drag drops its value on the node under
    /// `pos`, if one takes it, and a press that never became a drag is
    /// forgotten. Returns whether the press was a drag, which means the
    /// release clicks nothing.
    pub(crate) fn release_value(&mut self, pos: Point) -> bool {
        if self.start_drag(pos) {
            self.retarget(pos);
            if let Held::Value { value, .. } = std::mem::take(&mut self.carry.held) {
                self.deliver(pos, value);
            }
        } else if matches!(self.carry.held, Held::Value { .. }) {
            self.clear_carry();
        }
        std::mem::take(&mut self.carry.dragged)
    }

    /// Whether a held value is being dragged.
    pub(crate) fn value_dragged(&self) -> bool {
        matches!(self.carry.held, Held::Value { started: true, .. })
    }

    /// Cancels the drag of a value, as Escape does: nothing is dropped and the
    /// target gets `on_drop_over` false. Returns whether a drag was running.
    pub(crate) fn cancel_drag(&mut self) -> bool {
        if !self.value_dragged() {
            return false;
        }
        self.clear_carry();
        true
    }

    /// The pointer left the window. A drag ends as [`Ui::cancel_drag`] ends
    /// it, and a press that has not moved far enough is forgotten. Returns
    /// whether a drag was running.
    pub(crate) fn leave_value(&mut self) -> bool {
        let dragged = self.value_dragged();
        if matches!(self.carry.held, Held::Value { .. }) {
            self.clear_carry();
        }
        dragged
    }

    /// Ends the carry when its source node is gone. Every path that frees a
    /// subtree calls this once the subtree is freed and the tree is whole
    /// again. A removed target is no target any more, and needs no call.
    pub(crate) fn drop_source_gone(&mut self) {
        let gone = matches!(self.carry.held, Held::Value { source, .. } if !self.is_live(source));
        if gone {
            self.clear_carry();
        }
    }

    /// Forgets what is held and gives the target `on_drop_over` false. A
    /// press that was a drag stays one, so its release still clicks nothing.
    fn clear_carry(&mut self) {
        self.carry.held = Held::Nothing;
        if let Some(id) = self.carry.target.take() {
            self.call_over(id, false);
        }
    }

    /// Moves the target to the node under `pos` that takes the held type.
    fn retarget(&mut self, pos: Point) {
        let Some(kind) = self.carry.held.kind() else { return };
        self.carry.at = pos;
        let target = self.drop_target(pos, kind);
        self.set_target(target);
    }

    /// The nearest node above the topmost node under `pos` that has an
    /// `on_drop` for `kind`. Overlays hide what they cover, as for clicks.
    fn drop_target(&self, pos: Point, kind: TypeId) -> Option<NodeId> {
        let hit = self.hit_test(pos)?;
        let n = self.nearest(hit.idx, |n| drops_of(n).is_some_and(|d| d.accepts(kind)));
        (n != NONE).then(|| self.id(n))
    }

    /// Makes `target` the target, calling `on_drop_over` of the node it
    /// leaves with false and of the node it enters with true.
    fn set_target(&mut self, target: Option<NodeId>) {
        let old = std::mem::replace(&mut self.carry.target, target);
        if old == target {
            return;
        }
        if let Some(id) = old {
            self.call_over(id, false);
        }
        if let Some(id) = target {
            self.call_over(id, true);
        }
    }

    /// Moves the target to what is under the place of the drag, when a drag
    /// runs. Runs wherever hover is refreshed after the page moved.
    pub(crate) fn refresh_target(&mut self) {
        if matches!(self.carry.held, Held::Files | Held::Value { started: true, .. }) {
            self.retarget(self.carry.at);
        }
    }

    /// Hands `value` to the target: `on_drop_over` false first, then the
    /// `on_drop` handlers for its type, in the order added. A handler that
    /// removes the target stops the rest. Returns whether a handler ran.
    fn deliver(&mut self, pos: Point, value: Rc<dyn Any>) -> bool {
        let Some(target) = self.carry.target.take() else { return false };
        self.call_over(target, false);
        let ty = Any::type_id(&*value);
        let count = self.resolve(target).map_or(0, |n| drops_of(&self.nodes[n as usize]).map_or(0, |d| d.entries.len()));
        let mut took = false;
        for i in 0..count {
            let Some(n) = self.resolve(target) else { break };
            if drops_of(&self.nodes[n as usize]).and_then(|d| d.entries.get(i)).is_some_and(|e| e.ty == ty) {
                took |= self.call_drop(n, i, &*value, pos);
            }
        }
        took
    }

    /// Calls the `on_drop` handler `i` of node `n`, if it is still there.
    /// Returns whether it ran.
    fn call_drop(&mut self, n: u32, i: usize, value: &dyn Any, pos: Point) -> bool {
        let id = self.id(n);
        let Some(mut call) = self.drops_mut(n).and_then(|d| d.entries.get_mut(i)).and_then(|e| e.call.take()) else { return false };
        let local = self.local_point(n, pos).unwrap_or(pos);
        call(self, id, value, DropEvent { pos, local });
        if self.is_live(id)
            && let Some(entry) = self.drops_mut(n).and_then(|d| d.entries.get_mut(i))
        {
            entry.call.get_or_insert(call);
        }
        true
    }

    /// Calls the `on_drop_over` handler of the node `id`, if it is live and
    /// has one. A call made while a handler runs waits in a queue, and the
    /// outermost call runs every call in the order made.
    fn call_over(&mut self, id: NodeId, entered: bool) {
        self.carry.over.push_back((id, entered));
        if std::mem::replace(&mut self.carry.calling, true) {
            return;
        }
        while let Some((id, entered)) = self.carry.over.pop_front() {
            self.run_over(id, entered);
        }
        self.carry.calling = false;
    }

    fn run_over(&mut self, id: NodeId, entered: bool) {
        let Some(n) = self.resolve(id) else { return };
        let Some(mut call) = self.drops_mut(n).and_then(|d| d.over.take()) else { return };
        call(self, id, entered);
        if self.is_live(id)
            && let Some(drops) = self.drops_mut(n)
        {
            drops.over.get_or_insert(call);
        }
    }

    fn drops_mut(&mut self, n: u32) -> Option<&mut Drops> {
        self.nodes[n as usize].handlers.as_mut()?.drops.as_deref_mut()
    }

    /// Files are held over the window at `pos`. True when a node under `pos`
    /// takes files. A value that is being carried is cancelled first. An
    /// empty list is no files: it returns false and changes nothing.
    pub fn files_over(&mut self, pos: Point, files: &[PathBuf]) -> bool {
        if files.is_empty() {
            return false;
        }
        if matches!(self.carry.held, Held::Value { .. }) {
            self.clear_carry();
        }
        self.carry.held = Held::Files;
        self.retarget(pos);
        self.carry.target.is_some_and(|id| self.is_live(id))
    }

    /// The files left the window, or the system ended the drag.
    pub fn files_exit(&mut self) {
        if !matches!(self.carry.held, Held::Files) {
            return;
        }
        self.carry.held = Held::Nothing;
        if let Some(id) = self.carry.target.take() {
            self.call_over(id, false);
        }
    }

    /// The files were let go at `pos`. Returns true when a node took them.
    /// The paths keep the order given. A value that is being carried is
    /// cancelled first. The target moves to `pos` as [`Ui::files_over`]
    /// would move it, then the drop follows. An empty list ends the hold as
    /// [`Ui::files_exit`] does, and returns false.
    pub fn files_drop(&mut self, pos: Point, files: Vec<PathBuf>) -> bool {
        if files.is_empty() {
            self.files_exit();
            return false;
        }
        if matches!(self.carry.held, Held::Value { .. }) {
            self.clear_carry();
        }
        self.carry.held = Held::Nothing;
        let target = self.drop_target(pos, TypeId::of::<Files>());
        self.set_target(target);
        self.deliver(pos, Rc::new(Files(files)))
    }

    /// The node whose value is being carried now, or None when no value is,
    /// including when only files are over the window.
    pub fn dragged(&self) -> Option<NodeId> {
        match self.carry.held {
            Held::Value { source, started: true, .. } => Some(source).filter(|&id| self.is_live(id)),
            _ => None,
        }
    }
}
