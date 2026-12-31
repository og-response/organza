//! Drag and drop. A press on a node with a value holds the value; once the
//! pointer moves past [`DRAG_DISTANCE`] the value is carried, and a release
//! over a node that takes the value's type hands it to that node's `on_drop`
//! handlers. Files from the system are held over the window and dropped the
//! same way, as [`Files`].
//!
//! A value whose node has an [`El::on_drag_out`](crate::El::on_drag_out) can go on outside of the
//! window, as files that the system drags. The page then says which files,
//! and the platform takes them with [`Ui::take_files_out`]. When they come
//! back over the window they are the value again.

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

/// What an `on_drag_out` handler is called with.
pub(crate) type OutHandler = Box<dyn FnMut(&mut Ui, NodeId)>;

/// The drag and drop of a node: the value it carries, its `on_drop`
/// handlers in the order added, its `on_drop_over` handler and its
/// `on_drag_out` handler.
#[derive(Default)]
pub(crate) struct Drops {
    pub(crate) value: Option<Rc<dyn Any>>,
    pub(crate) entries: Vec<DropEntry>,
    pub(crate) over: Option<HoverHandler>,
    pub(crate) out: Option<OutHandler>,
}

impl Drops {
    fn accepts(&self, ty: TypeId) -> bool {
        self.entries.iter().any(|e| e.ty == ty)
    }
}

/// Where a dragged value is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Whereabouts {
    /// Over the window.
    #[default]
    Inside,
    /// Outside of it. The page was asked which files it goes on as.
    Left,
    /// The system drags files in its place, over the window or outside of it.
    WithSystem,
}

/// What the pointer holds: nothing, a value pressed on a node, or files over the window.
#[derive(Default)]
pub(crate) enum Held {
    #[default]
    Nothing,
    /// A value, pressed on `source`, which becomes a drag once `started`.
    Value {
        source: NodeId,
        value: Rc<dyn Any>,
        press: Point,
        started: bool,
        whereabouts: Whereabouts,
    },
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
    pub(crate) dragged: bool,
    over: VecDeque<(NodeId, bool)>,
    calling: bool,
    /// Whether the platform drags files out of the window, and those that it is to drag now.
    drags_out: bool,
    files_out: Option<Vec<PathBuf>>,
}

/// The drop handlers of a node, if it has any.
fn drops_of(node: &Node) -> Option<&Drops> {
    node.rare.handlers.as_ref()?.drops.as_deref()
}

impl Ui {
    /// Holds the value of the nearest node above `hit` that has one. A press
    /// inside a text input of that node selects text and holds nothing.
    /// Returns whether a value is held.
    pub(crate) fn press_value(&mut self, hit: u32, pos: Point) -> bool {
        self.clear_carry();
        self.carry.dragged = false;
        let Some(source) = self.source_of(hit) else { return false };
        let Some(value) = drops_of(&self.nodes[source as usize]).and_then(|d| d.value.clone()) else { return false };
        self.carry.held = Held::Value {
            source: self.id(source),
            value,
            press: pos,
            started: false,
            whereabouts: Whereabouts::Inside,
        };
        true
    }

    /// The nearest node above `hit` whose value a press there holds.
    fn source_of(&self, hit: u32) -> Option<u32> {
        let source = self.nearest(hit, |n| drops_of(n).is_some_and(|d| d.value.is_some()));
        if source == NONE {
            return None;
        }
        let input = self.nearest(hit, |n| n.rare.input.is_some());
        (input == NONE || !self.is_under(input, source)).then_some(source)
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
        if dragged && !self.is_in_viewport(pos) && self.go_out() {
            return true;
        }
        if dragged {
            self.set_whereabouts(Whereabouts::Inside);
            self.retarget(pos);
        }
        dragged
    }

    fn is_in_viewport(&self, pos: Point) -> bool {
        let size = self.viewport();
        (0. ..size.w).contains(&pos.x) && (0. ..size.h).contains(&pos.y)
    }

    /// Where the dragged value is. None when none is dragged.
    pub(crate) fn whereabouts(&self) -> Option<Whereabouts> {
        match self.carry.held {
            Held::Value { started: true, whereabouts, .. } => Some(whereabouts),
            _ => None,
        }
    }

    /// Whether a value is held: it is dragged, or a move would start that.
    pub(crate) fn holds_value(&self) -> bool {
        matches!(self.carry.held, Held::Value { .. })
    }

    /// Whether the system drags files in the place of the value.
    pub(crate) fn is_with_system(&self) -> bool {
        self.whereabouts() == Some(Whereabouts::WithSystem)
    }

    /// Files that no platform has taken yet stay here when the value is somewhere else by then.
    fn set_whereabouts(&mut self, new: Whereabouts) {
        if let Held::Value { whereabouts, .. } = &mut self.carry.held {
            *whereabouts = new;
            self.carry.files_out = None;
        }
    }

    /// The dragged value leaves the window: its node is asked, once each time,
    /// which files it goes on as. Returns whether the value stays held.
    fn go_out(&mut self) -> bool {
        if matches!(self.whereabouts(), Some(Whereabouts::Left | Whereabouts::WithSystem)) {
            return true;
        }
        if !self.can_drag_out() {
            return false;
        }
        let Held::Value { source, .. } = self.carry.held else { return false };
        self.set_whereabouts(Whereabouts::Left);
        self.set_target(None);
        let Some(n) = self.resolve(source) else { return true };
        let Some(mut call) = self.drops_mut(n).and_then(|d| d.out.take()) else { return true };
        call(self, source);
        if self.is_live(source)
            && let Some(drops) = self.drops_mut(n)
        {
            drops.out.get_or_insert(call);
        }
        true
    }

    /// Ends the press at `pos`. A drag drops its value on the node under
    /// `pos`, if one takes it, and a press that never became a drag is
    /// forgotten. Returns whether the press was a drag, which means the
    /// release clicks nothing.
    pub(crate) fn release_value(&mut self, pos: Point) -> bool {
        if matches!(self.whereabouts(), Some(Whereabouts::Left | Whereabouts::WithSystem)) {
            self.clear_carry();
        } else if self.start_drag(pos) {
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
    /// One that the system has ends when the system says so.
    pub(crate) fn cancel_drag(&mut self) -> bool {
        if !self.value_dragged() || self.is_with_system() {
            return false;
        }
        self.clear_carry();
        true
    }

    /// The pointer left the window. A drag ends as [`Ui::cancel_drag`] ends
    /// it, unless it can go on outside. A press that has not moved far enough is
    /// forgotten, unless its value could go out: a fast pointer is outside
    /// before it is seen to move. Returns whether a drag was running.
    pub(crate) fn leave_value(&mut self) -> bool {
        let dragged = self.value_dragged();
        if dragged && self.go_out() {
            return true;
        }
        if matches!(self.carry.held, Held::Value { source, .. } if dragged || !self.goes_out(source)) {
            self.clear_carry();
        }
        dragged
    }

    /// Ends the carry when its source node is gone. Every path that frees a
    /// subtree calls this once the subtree is freed and the tree is whole
    /// again. A removed target is no target any more, and needs no call. What
    /// the system drags goes on: it cannot be taken back, and must not come
    /// over the window as the files of another application.
    pub(crate) fn drop_source_gone(&mut self) {
        let gone =
            !self.is_with_system() && matches!(self.carry.held, Held::Value { source, .. } if !self.is_live(source));
        if gone {
            self.clear_carry();
        }
    }

    /// Forgets what is held and gives the target `on_drop_over` false. A
    /// press that was a drag stays one, so its release still clicks nothing.
    fn clear_carry(&mut self) {
        self.carry.held = Held::Nothing;
        self.carry.files_out = None;
        if let Some(id) = self.carry.target.take() {
            self.call_over(id, false);
        }
    }

    /// Moves the target to the node under `pos` that takes the held type.
    pub(crate) fn retarget(&mut self, pos: Point) {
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
        let is_over = match self.whereabouts() {
            Some(Whereabouts::Inside) => true,
            // Its target is there for as long as it is over the window.
            Some(Whereabouts::WithSystem) => self.carry.target.is_some(),
            Some(Whereabouts::Left) => false,
            None => matches!(self.carry.held, Held::Files),
        };
        if is_over {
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
        let count =
            self.resolve(target).map_or(0, |n| drops_of(&self.nodes[n as usize]).map_or(0, |d| d.entries.len()));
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
        let Some(mut call) = self.drops_mut(n).and_then(|d| d.entries.get_mut(i)).and_then(|e| e.call.take()) else {
            return false;
        };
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
        self.nodes[n as usize].rare.get_mut()?.handlers.as_mut()?.drops.as_deref_mut()
    }

    /// Files are held over the window at `pos`. True when a node under `pos`
    /// takes files. A value that is being carried is cancelled first. An
    /// empty list is no files: it returns false and changes nothing. While the
    /// system drags the files of this page, see [`Ui::take_files_out`], they
    /// are the value that they stand for, and the pointer moves with them.
    pub fn files_over(&mut self, pos: Point, files: &[PathBuf]) -> bool {
        if self.is_with_system() {
            self.carry_pointer(pos);
            return self.carry.target.is_some_and(|id| self.is_live(id));
        }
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
        if self.is_with_system() {
            self.set_target(None);
            self.drop_pointer();
            return;
        }
        if !matches!(self.carry.held, Held::Files) {
            return;
        }
        self.clear_carry();
    }

    /// The files were let go at `pos`. Returns true when a node took them.
    /// The paths keep the order given. A value that is being carried is
    /// cancelled first. The target moves to `pos` as [`Ui::files_over`]
    /// would move it, then the drop follows. An empty list ends the hold as
    /// [`Ui::files_exit`] does, and returns false. Files of this page are its
    /// value here too, and the drag is over then.
    pub fn files_drop(&mut self, pos: Point, files: Vec<PathBuf>) -> bool {
        if self.is_with_system() {
            self.carry_pointer(pos);
            let took = match std::mem::take(&mut self.carry.held) {
                Held::Value { value, .. } => self.deliver(pos, value),
                _ => false,
            };
            self.end_press(pos);
            return took;
        }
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

    /// Has the dragged value go on outside of the window as `files`, whole
    /// paths, which the system then drags for other applications. They may
    /// copy the files or, except on macOS, link to them. None is asked to move one, and
    /// nothing is ever deleted here. An [`El::on_drag_out`](crate::El::on_drag_out)
    /// handler calls this, at once or some frames later. Returns whether the
    /// drag goes out: not without files, and not when the pointer came back or
    /// let go meanwhile.
    pub fn drag_files_out(&mut self, files: Vec<PathBuf>) -> bool {
        if files.is_empty() || self.whereabouts() != Some(Whereabouts::Left) {
            return false;
        }
        self.carry.files_out = Some(files);
        true
    }

    /// For a platform crate: whether it drags files out of its window. Without
    /// that no `on_drag_out` handler runs, and a drag ends as it leaves.
    pub fn set_drags_out(&mut self, drags_out: bool) {
        self.carry.drags_out = drags_out;
    }

    /// For a platform crate: whether a value is dragged over the window that
    /// can go on outside of it. The platform then also tells the page with
    /// [`crate::Event::MouseExit`] that the pointer is over another window,
    /// though that one lies above this one.
    pub fn can_drag_out(&self) -> bool {
        let Held::Value { source, started: true, whereabouts: Whereabouts::Inside, .. } = self.carry.held else {
            return false;
        };
        self.goes_out(source)
    }

    /// For a platform crate: whether a press at `pos` holds a value that can go
    /// on outside of the window. The window then stays behind the others until
    /// the button is up, where the platform can have it so.
    pub fn can_drag_out_from(&self, pos: Point) -> bool {
        let source = self.hit_test(pos).and_then(|hit| self.source_of(hit.idx));
        source.is_some_and(|source| self.goes_out(self.id(source)))
    }

    /// Whether what is dragged from `source` can go on outside of the window.
    fn goes_out(&self, source: NodeId) -> bool {
        let source = self.resolve(source).map(|n| &self.nodes[n as usize]);
        self.carry.drags_out && source.and_then(drops_of).is_some_and(|d| d.out.is_some())
    }

    /// For a platform crate: the files that the system is to drag from now on,
    /// with the button that is down. The platform goes on to call
    /// [`Ui::files_over`], [`Ui::files_exit`] and [`Ui::files_drop`] when they
    /// are over this window, as for all files, and [`Ui::files_out_ended`] when
    /// the drag is over or could not start.
    pub fn take_files_out(&mut self) -> Option<Vec<PathBuf>> {
        let files = self.carry.files_out.take()?;
        self.set_whereabouts(Whereabouts::WithSystem);
        Some(files)
    }

    /// For a platform crate: the drag of [`Ui::take_files_out`] is over,
    /// wherever it ended. The system had the release of the button.
    pub fn files_out_ended(&mut self) {
        if self.is_with_system() {
            self.clear_carry();
            self.end_press(self.carry.at);
        }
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
