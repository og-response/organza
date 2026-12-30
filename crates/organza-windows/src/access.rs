//! The page for a screen reader, over UI Automation: the window lends its page
//! to this module, which answers what is asked and says what changed.
//!
//! An object that the system holds has only the window's number and the node's
//! id in it. What is asked is looked up by them, on the window's thread, in the
//! last [`Snapshot`] of the page. A node or a window that is gone, and a call on
//! another thread, find nothing and are answered so.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::ptr;
use std::rc::{Rc, Weak};

use organza::hash::FastMap;
use organza::style::Overflow;
use organza::{AccessNode, AccessValue, NodeId, Point, Rect, Role, Ui};
use organza_shell::access::{Change, Snapshot, changes, said, step_to};
use organza_shell::queue;

use crate::sys::faces::{Face, Faced, Faces};
use crate::sys::uia::{self, *};
use crate::sys::win32::{ClientToScreen, GetClientRect, POINT, RECT, ScreenToClient};
use crate::sys::{Com, HResult, Hwnd, IUnknown, com::Object};

/// The page of a window, as the window lends it.
pub trait Page {
    /// Reads the Ui. `false` when it is in use: a question may come while a handler runs.
    fn read(&self, read: &mut dyn FnMut(&Ui)) -> bool;

    /// Changes the Ui as an event does. `false` when it is in use.
    fn act(&self, act: &mut dyn FnMut(&mut Ui)) -> bool;

    /// Runs `job` on the Ui when the window next turns.
    fn later(&self, job: queue::Job);
}

/// What is kept for a window that a screen reader has asked for.
struct Bridge {
    page: Weak<dyn Page>,
    snapshot: RefCell<Rc<Snapshot>>,
    /// Whether the page may have changed since the snapshot.
    stale: Cell<bool>,
    /// What changed and is not told yet.
    untold: RefCell<Vec<Told>>,
    /// How many events of this window a client waits for that only a look at the
    /// whole page finds.
    listeners: Cell<u32>,
    /// The node that had the focus when the page last changed.
    focus: Cell<Option<NodeId>>,
    /// The input that had it, and what was selected there.
    chosen: RefCell<Option<(NodeId, Range<usize>)>>,
}

thread_local! {
    /// The windows of this thread that a screen reader has asked for.
    static WINDOWS: RefCell<FastMap<usize, Rc<Bridge>>> = RefCell::default();
}

/// The answer to a `WM_GETOBJECT` of `window`, when it asks for the page. The
/// thread that made the window calls it. `None` when the message asks for
/// something else, or when this Windows or this thread cannot answer.
pub fn answer(window: Hwnd, wparam: usize, lparam: isize, page: &Weak<dyn Page>) -> Option<isize> {
    // The system fills the upper half in one way or the other.
    if lparam as i32 != ROOT_OBJECT || !enter_apartment() {
        return None;
    }
    let bridge = || Bridge::new(page.clone());
    WINDOWS.with_borrow_mut(|windows| {
        windows.entry(window as usize).or_insert_with(|| Rc::new(bridge()));
    });
    let root = provider(window as usize, None)?;
    // SAFETY: the window is alive, and the system takes its own reference to the provider.
    unsafe { UiaReturnRawElementProvider(window, wparam, lparam, root.as_ptr()) }
}

/// The page of `window` may have changed: called after each event and frame,
/// when the Ui is free. It costs one look at a table when nobody has asked for the page.
pub fn changed(window: Hwnd) {
    let Some(bridge) = bridge(window as usize) else { return };
    for told in bridge.look() {
        tell(window as usize, told);
    }
}

/// `window` closes: what the system holds of it answers nothing from now on.
pub fn closed(window: Hwnd) {
    if WINDOWS.with_borrow_mut(|windows| windows.remove(&(window as usize))).is_some() {
        // SAFETY: no provider means that the window has none any more.
        unsafe { UiaReturnRawElementProvider(window, 0, 0, ptr::null()) };
    }
}

fn bridge(window: usize) -> Option<Rc<Bridge>> {
    WINDOWS.with_borrow(|windows| windows.get(&window).cloned())
}

/// Something that a screen reader hears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told {
    /// Nodes came, went or moved.
    Structure,
    /// The name of the node differs.
    Name(NodeId),
    /// The value of the node differs.
    Value(NodeId),
    /// Other items of the list are chosen.
    Selection(NodeId),
    /// The focus moved to the node.
    Focus(NodeId),
    /// The caret of the input moved, or other letters are selected.
    Chosen(NodeId),
    /// A dialog or a menu opened, or a message came.
    Opened(NodeId, i32),
    /// The node was pressed by a client.
    Pressed(NodeId),
}

impl Bridge {
    fn new(page: Weak<dyn Page>) -> Bridge {
        Bridge {
            page,
            snapshot: RefCell::default(),
            stale: Cell::new(true),
            untold: RefCell::default(),
            listeners: Cell::new(0),
            focus: Cell::new(None),
            chosen: RefCell::default(),
        }
    }

    /// What is to be told now that the page may have changed.
    ///
    /// The whole page is looked at only for a client that waits for its events.
    /// The system says so to a window that is shown, also of clients that waited
    /// for the whole screen before it. It does not say who waits for the focus,
    /// and some client nearly always does, so a focus that moved is always told.
    fn look(&self) -> Vec<Told> {
        self.stale.set(true);
        let moved = self.read(Ui::focused).is_some_and(|focus| self.focus.replace(focus) != focus);
        let whole = self.listeners.get() > 0;
        if whole || moved {
            self.refresh();
        }
        let mut told = self.untold.take();
        let chosen = self.read(|ui| ui.focused_input().and_then(|input| Some((input, ui.input_selection(input)?))));
        // The value of the input and the focus come before, so the client knows where the caret is.
        if let Some(chosen) = chosen
            && self.chosen.replace(chosen.clone()) != chosen
        {
            told.extend(chosen.map(|(input, _)| Told::Chosen(input)));
        }
        told.retain(|t| whole || matches!(t, Told::Focus(_) | Told::Pressed(_)));
        told
    }

    /// Takes a new snapshot when the page may have changed, and keeps what is to
    /// be told of it. While the Ui is in use the last snapshot stays.
    fn refresh(&self) {
        let Some(page) = self.page.upgrade().filter(|_| self.stale.get()) else { return };
        let mut next = None;
        page.read(&mut |ui| next = Some(Rc::new(Snapshot::new(ui.access_tree()))));
        let Some(next) = next else { return };
        self.stale.set(false);
        let last = self.snapshot.replace(next.clone());
        self.untold.borrow_mut().extend(told(&last, &next));
    }

    /// The page as it is now, or as it was when the Ui was last free.
    fn now(&self) -> Rc<Snapshot> {
        self.refresh();
        self.snapshot.borrow().clone()
    }

    /// Runs `act` on the Ui, as an event does. `None` when the Ui is in use.
    fn act<R>(&self, mut act: impl FnMut(&mut Ui) -> R) -> Option<R> {
        let mut done = None;
        let ran = self.page.upgrade()?.act(&mut |ui| done = Some(act(ui)));
        self.stale.set(true);
        done.filter(|_| ran)
    }

    fn read<R>(&self, mut read: impl FnMut(&Ui) -> R) -> Option<R> {
        let mut seen = None;
        let ran = self.page.upgrade()?.read(&mut |ui| seen = Some(read(ui)));
        seen.filter(|_| ran)
    }
}

/// What a screen reader is told of the change from `old` to `new`. A change of
/// very many nodes, as when a long list scrolls, is told as one of the whole page.
fn told(old: &Snapshot, new: &Snapshot) -> Vec<Told> {
    const MOST_NODES: usize = 64;
    let mut out: Vec<Told> = changes(old, new)
        .into_iter()
        .filter_map(|change| match change {
            Change::Gone(_) => None,
            Change::Layout => Some(Told::Structure),
            Change::Label(id) => Some(Told::Name(id)),
            // A text has its words for a name, not for a value.
            Change::Value(id) if new.node(id).is_some_and(|n| n.role == Role::Text) => Some(Told::Name(id)),
            Change::Value(id) => Some(Told::Value(id)),
            Change::Selection(id) => Some(Told::Selection(id)),
            Change::Focus(id) => Some(Told::Focus(id)),
        })
        .collect();
    let opened = new.nodes().iter().filter(|n| old.node(n.id).is_none()).filter_map(|n| match n.role {
        Role::Dialog => Some(Told::Opened(n.id, event::WINDOW_OPENED)),
        Role::Menu => Some(Told::Opened(n.id, event::MENU_OPENED)),
        _ => None,
    });
    let opened = opened.chain(said(old, new).map(|n| Told::Opened(n.id, event::LIVE_REGION_CHANGED)));
    let of_a_node = |t: &Told| matches!(t, Told::Name(_) | Told::Value(_));
    if out.iter().filter(|t| of_a_node(t)).count() > MOST_NODES {
        out.retain(|t| !of_a_node(t) && *t != Told::Structure);
        out.insert(0, Told::Structure);
    }
    // The focus comes last, so what it is in is known by then.
    let focus = out.iter().position(|t| matches!(t, Told::Focus(_))).unwrap_or(out.len());
    out.splice(focus..focus, opened);
    out
}

/// Raises the event for `told`. The system may ask the page while it does.
fn tell(window: usize, told: Told) {
    let on = match told {
        Told::Structure => None,
        Told::Name(id) | Told::Value(id) | Told::Selection(id) => Some(id),
        Told::Focus(id) | Told::Chosen(id) => Some(id),
        Told::Opened(id, _) | Told::Pressed(id) => Some(id),
    };
    let Some(provider) = provider(window, on) else { return };
    let provider = provider.as_ptr();
    let property_changed = |property: i32| {
        // A node that went in the meantime is told by the structure.
        let (old, new) = (Variant::empty(), Element { window, node: on }.property(property).ok()?);
        // SAFETY: the provider is alive, and the values outlive the call, which copies them.
        unsafe { UiaRaiseAutomationPropertyChangedEvent(provider, property, old.lent(), new.lent()) }
    };
    // An event that cannot be raised is lost: there is nobody to tell.
    let _ = match told {
        // SAFETY: the provider is alive, and an event about all children has no id with it.
        Told::Structure => unsafe { UiaRaiseStructureChangedEvent(provider, CHILDREN_INVALIDATED, ptr::null(), 0) },
        Told::Name(_) => property_changed(property::NAME),
        Told::Value(id) => {
            let toggled = |n: &AccessNode| matches!(n.value, AccessValue::Toggled(_));
            let Some(node) = bridge(window).and_then(|b| b.snapshot.borrow().node(id).cloned()) else { return };
            if is_input(&node) {
                // SAFETY: the provider is alive.
                let _ = unsafe { UiaRaiseAutomationEvent(provider, event::TEXT_CHANGED) };
            }
            property_changed(match node.value {
                AccessValue::Number { .. } => property::RANGE_VALUE,
                _ if toggled(&node) => property::TOGGLE_STATE,
                _ => property::VALUE,
            })
        }
        // SAFETY: the provider is alive.
        Told::Selection(_) => unsafe { UiaRaiseAutomationEvent(provider, event::SELECTION_CHANGED) },
        // SAFETY: as above.
        Told::Focus(_) => unsafe { UiaRaiseAutomationEvent(provider, event::FOCUS_CHANGED) },
        // SAFETY: as above.
        Told::Chosen(_) => unsafe { UiaRaiseAutomationEvent(provider, event::TEXT_SELECTION_CHANGED) },
        // SAFETY: as above.
        Told::Opened(_, event) => unsafe { UiaRaiseAutomationEvent(provider, event) },
        // SAFETY: as above.
        Told::Pressed(_) => unsafe { UiaRaiseAutomationEvent(provider, event::INVOKED) },
    };
}

/// What the system's objects have in them: the window, and the node, or `None`
/// for the window itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Element {
    window: usize,
    node: Option<NodeId>,
}

type Provider = Faced<Element, 4>;

/// The object for a node of `window`, or for the window itself.
fn provider(window: usize, node: Option<NodeId>) -> Option<Com<IRawElementProviderSimple>> {
    Provider::make(Element { window, node })
}

impl Element {
    fn bridge(&self) -> Result<Rc<Bridge>, HResult> {
        bridge(self.window).ok_or(ELEMENT_NOT_AVAILABLE)
    }

    /// The window's bridge and the node, as they are now.
    fn node(&self) -> Result<(Rc<Bridge>, AccessNode), HResult> {
        let bridge = self.bridge()?;
        let node = self.node.and_then(|id| bridge.now().node(id).cloned()).ok_or(ELEMENT_NOT_AVAILABLE)?;
        Ok((bridge, node))
    }

    /// The same window's object for another node, or for the window itself.
    fn fragment(&self, node: Option<NodeId>) -> *mut IRawElementProviderFragment {
        Provider::make(Element { window: self.window, node }).map_or(ptr::null_mut(), given)
    }

    /// Where `direction` leads. The way out of the window is the system's.
    fn neighbour(&self, direction: i32) -> Result<Option<Option<NodeId>>, HResult> {
        let page = self.bridge()?.now();
        if matches!(direction, direction::FIRST_CHILD | direction::LAST_CHILD) {
            let children = page.children(self.node);
            let child = if direction == direction::FIRST_CHILD { children.first() } else { children.last() };
            return Ok(child.map(|&id| Some(id)));
        }
        let Some(id) = self.node else { return Ok(None) };
        let parent = page.node(id).ok_or(ELEMENT_NOT_AVAILABLE)?.parent;
        let beside = |step: isize| {
            let all = page.children(parent);
            let at = all.iter().position(|&other| other == id)?;
            all.get(at.checked_add_signed(step)?).map(|&id| Some(id))
        };
        Ok(match direction {
            direction::PARENT => Some(parent),
            direction::NEXT_SIBLING => beside(1),
            direction::PREVIOUS_SIBLING => beside(-1),
            _ => None,
        })
    }

    /// Where the page starts on the screen, in device pixels.
    fn corner(&self) -> (f64, f64) {
        let mut corner = POINT::default();
        // It stays as it is when the window is gone.
        ClientToScreen(self.window as Hwnd, &mut corner);
        (f64::from(corner.x), f64::from(corner.y))
    }

    /// Where a place of the screen is on the page.
    fn on_page(&self, x: f64, y: f64) -> impl Fn(&Ui) -> Point + use<> {
        let mut place = POINT { x: x.round() as i32, y: y.round() as i32 };
        // It stays as it is when the window is gone.
        ScreenToClient(self.window as Hwnd, &mut place);
        move |ui| Point { x: place.x as f32 / ui.scale(), y: place.y as f32 / ui.scale() }
    }

    /// Where the element is on the screen, in device pixels.
    fn rect(&self) -> Result<UiaRect, HResult> {
        let (left, top) = self.corner();
        if self.node.is_none() {
            let mut client = RECT::default();
            // It stays as it is when the window is gone.
            GetClientRect(self.window as Hwnd, &mut client);
            return Ok(UiaRect { left, top, width: f64::from(client.right), height: f64::from(client.bottom) });
        }
        let (bridge, node) = self.node()?;
        let scale = f64::from(bridge.read(Ui::scale).ok_or(INVALID_OPERATION)?);
        let Rect { x, y, w, h } = node.bounds;
        let [x, y, w, h] = [x, y, w, h].map(|side| f64::from(side) * scale);
        Ok(UiaRect { left: left + x, top: top + y, width: w, height: h })
    }

    /// The node at a place of the screen.
    fn at(&self, x: f64, y: f64) -> Result<Option<NodeId>, HResult> {
        let place = self.on_page(x, y);
        self.bridge()?.read(|ui| ui.access_at(place(ui))).ok_or(INVALID_OPERATION)
    }

    /// Runs `act` on the node now.
    fn act(&self, act: impl Fn(&mut Ui, NodeId) -> bool) -> HResult {
        let run = || {
            let (bridge, node) = self.node()?;
            bridge.act(|ui| act(ui, node.id)).filter(|&done| done).ok_or(INVALID_OPERATION)
        };
        answered(run().map(drop))
    }

    /// Presses the node soon. A press may open a dialog of the system's that
    /// stays open, and the screen reader must have its answer before that.
    fn press(&self) -> HResult {
        let run = || {
            let (bridge, node) = self.node()?;
            let page = bridge.page.upgrade().filter(|_| node.can_press).ok_or(INVALID_OPERATION)?;
            let window = self.window;
            page.later(Box::new(move |ui: &mut Ui| {
                if ui.access_press(node.id)
                    && let Some(bridge) = self::bridge(window)
                {
                    bridge.untold.borrow_mut().push(Told::Pressed(node.id));
                }
            }));
            Ok(())
        };
        answered(run())
    }

    /// Sets a number by the steps that the node itself makes, to the nearest one it has.
    fn set_number(&self, target: f64) -> HResult {
        if !target.is_finite() {
            return INVALID_ARGUMENT;
        }
        self.act(|ui, id| step_to(ui, id, target))
    }
}

/// The reference of `com`, given to whoever asked.
fn given<I: crate::sys::Interface>(com: Com<I>) -> *mut I {
    let pointer = com.as_ptr();
    std::mem::forget(com);
    pointer
}

fn answered(result: Result<(), HResult>) -> HResult {
    result.err().unwrap_or(HResult::OK)
}

/// What a method writes when it fails: the caller may free whatever is there.
trait Answer {
    fn nothing() -> Self;
}

impl<T> Answer for *mut T {
    fn nothing() -> Self {
        ptr::null_mut()
    }
}

impl Answer for Variant {
    fn nothing() -> Self {
        Variant::empty()
    }
}

impl Answer for UiaRect {
    fn nothing() -> Self {
        UiaRect::default()
    }
}

impl Answer for i32 {
    fn nothing() -> Self {
        0
    }
}

impl Answer for f64 {
    fn nothing() -> Self {
        0.
    }
}

/// Writes the answer of a method to the place given for it.
///
/// # Safety
///
/// `out` is a place for a `T`.
unsafe fn give<T: Answer>(out: *mut T, value: Result<T, HResult>) -> HResult {
    let (value, code) = match value {
        Ok(value) => (value, HResult::OK),
        Err(code) => (T::nothing(), code),
    };
    // SAFETY: the caller says so. What was there is not read.
    unsafe { out.write(value) };
    code
}

/// What a node is to the system, and its name on the web where the system has no such kind.
fn kind(role: Role) -> (i32, &'static str) {
    match role {
        Role::Group => (control::GROUP, "group"),
        Role::Button => (control::BUTTON, "button"),
        Role::CheckBox => (control::CHECK_BOX, "checkbox"),
        Role::Switch => (control::BUTTON, "switch"),
        Role::Slider => (control::SLIDER, "slider"),
        Role::PopUpButton => (control::COMBO_BOX, "combobox"),
        Role::Menu => (control::MENU, "menu"),
        Role::MenuItem => (control::MENU_ITEM, "menuitem"),
        Role::Dialog => (control::WINDOW, "dialog"),
        Role::List => (control::LIST, "listbox"),
        Role::ListItem => (control::LIST_ITEM, "option"),
        Role::Image => (control::IMAGE, "img"),
        Role::Text => (control::TEXT, "text"),
        Role::Heading => (control::TEXT, "heading"),
        Role::Link => (control::HYPERLINK, "link"),
        Role::TextField | Role::TextArea | Role::PasswordField => (control::EDIT, "textbox"),
        Role::TabList => (control::TAB, "tablist"),
        Role::Tab => (control::TAB_ITEM, "tab"),
        Role::RadioGroup => (control::GROUP, "radiogroup"),
        Role::RadioButton => (control::RADIO_BUTTON, "radio"),
        Role::Progress => (control::PROGRESS_BAR, "progressbar"),
        Role::Status => (control::STATUS_BAR, "status"),
    }
}

/// Whether what the node opens and closes on the page is open.
fn is_expanded(ui: &Ui, id: NodeId) -> bool {
    ui.access(id).and_then(|a| a.expanded) == Some(true)
}

fn expansion(node: &AccessNode) -> i32 {
    if node.expanded == Some(true) { uia::EXPANDED } else { uia::COLLAPSED }
}

/// Whether a text is written in the node that a client may read. A password is written too: see [`takes_text`].
fn is_input(node: &AccessNode) -> bool {
    matches!(node.role, Role::TextField | Role::TextArea)
}

/// Whether a text is written in the node.
fn takes_text(node: &AccessNode) -> bool {
    is_input(node) || node.role == Role::PasswordField
}

/// Whether the node answers the pattern.
fn has_pattern(node: &AccessNode, pattern: i32) -> bool {
    let toggled = matches!(node.value, AccessValue::Toggled(_));
    match pattern {
        pattern::INVOKE => {
            node.can_press && node.role != Role::PopUpButton && (!toggled || node.role == Role::MenuItem)
        }
        pattern::TOGGLE => toggled,
        pattern::RANGE_VALUE => matches!(node.value, AccessValue::Number { .. }),
        pattern::VALUE => matches!(node.value, AccessValue::Text(_)) || takes_text(node),
        pattern::TEXT => is_input(node),
        pattern::EXPAND_COLLAPSE => node.role == Role::PopUpButton || node.expanded.is_some(),
        pattern::WINDOW => node.role == Role::Dialog,
        _ => false,
    }
}

impl Element {
    /// The value of a property. Empty for one that the element does not have,
    /// and for the window's own, which the system knows.
    fn property(&self, property: i32) -> Result<Variant, HResult> {
        if self.node.is_some() {
            let (bridge, node) = self.node()?;
            return Ok(property_of(&bridge, &node, property));
        }
        self.bridge()?;
        Ok(match property {
            property::FRAMEWORK_ID => Variant::text("Organza"),
            _ => Variant::empty(),
        })
    }
}

fn property_of(bridge: &Bridge, node: &AccessNode, property: i32) -> Variant {
    let text = |text: &str| if text.is_empty() { Variant::empty() } else { Variant::text(text) };
    match (property, &node.value) {
        (property::CONTROL_TYPE, _) => Variant::number(kind(node.role).0),
        (property::ARIA_ROLE, _) => Variant::text(kind(node.role).1),
        (property::NAME, _) => text(&node.label),
        (property::HELP_TEXT, _) => text(&node.help),
        (property::FRAMEWORK_ID, _) => Variant::text("Organza"),
        (property::IS_ENABLED, _) => Variant::flag(!node.disabled),
        (property::IS_CONTROL_ELEMENT | property::IS_CONTENT_ELEMENT, _) => Variant::flag(true),
        (property::IS_SELECTED, _) if node.role == Role::ListItem => Variant::flag(node.selected),
        (property::IS_SELECTED, AccessValue::Toggled(on)) if matches!(node.role, Role::Tab | Role::RadioButton) => {
            Variant::flag(*on)
        }
        (property::POSITION_IN_SET, _) => node
            .index
            .and_then(|index| i32::try_from(index).ok()?.checked_add(1))
            .map_or_else(Variant::empty, Variant::number),
        (property::HAS_KEYBOARD_FOCUS, _) => Variant::flag(node.focused),
        (property::IS_KEYBOARD_FOCUSABLE, _) => Variant::flag(node.focusable),
        (property::IS_OFFSCREEN, _) => Variant::flag(bridge.read(|ui| is_out_of_view(ui, node.id)).unwrap_or(false)),
        // A heading here has no level. The web takes one without for the second.
        (property::HEADING_LEVEL, _) if node.role == Role::Heading => Variant::number(HEADING_LEVEL_2),
        (property::LIVE_SETTING, _) if node.role == Role::Status => Variant::number(LIVE_POLITE),
        (property::IS_PASSWORD, _) => Variant::flag(node.role == Role::PasswordField),
        (property::IS_DIALOG, _) => Variant::flag(node.role == Role::Dialog),
        (property::TOGGLE_STATE, AccessValue::Toggled(on)) => Variant::number(i32::from(*on)),
        (property::RANGE_VALUE, AccessValue::Number { now, .. }) => Variant::real(f64::from(*now)),
        (property::VALUE, AccessValue::Text(value)) => Variant::text(value),
        _ => Variant::empty(),
    }
}

/// Whether nothing of the node is in the window and in the boxes around it that
/// cut what they hold, such as a list that scrolls.
fn is_out_of_view(ui: &Ui, id: NodeId) -> bool {
    let Some(r) = ui.drawn_bounds(id) else { return true };
    let page = ui.viewport();
    let mut sides = [(r.x.max(0.), (r.x + r.w).min(page.w)), (r.y.max(0.), (r.y + r.h).min(page.h))];
    let mut around = ui.parent(id);
    while let Some(id) = around {
        if let (Some(style), Some(r)) = (ui.style(id), ui.drawn_bounds(id)) {
            let cuts = [(style.overflow.x, r.x, r.x + r.w), (style.overflow.y, r.y, r.y + r.h)];
            for (side, (overflow, start, end)) in sides.iter_mut().zip(cuts) {
                if overflow != Overflow::Visible {
                    *side = (side.0.max(start), side.1.min(end));
                }
            }
        }
        around = ui.parent(id);
    }
    sides.iter().any(|(start, end)| start >= end)
}

/// The methods of the element: place 0.
static SIMPLE: IRawElementProviderSimpleVtable = {
    unsafe fn element(this: *const IRawElementProviderSimple) -> Element {
        // SAFETY: the table is only at place 0 of a provider, which the caller holds during the call.
        *unsafe { Provider::state::<0>(this.cast()) }
    }

    unsafe extern "system" fn options(_: *const IRawElementProviderSimple, out: *mut i32) -> HResult {
        // SAFETY: the system gives a place for the answer.
        unsafe { give(out, Ok(SERVER_SIDE_PROVIDER | USE_COM_THREADING)) }
    }

    unsafe extern "system" fn pattern(
        this: *const IRawElementProviderSimple,
        pattern: i32,
        out: *mut *mut IUnknown,
    ) -> HResult {
        // SAFETY: as above.
        let element = unsafe { element(this) };
        let found = || {
            if element.node.is_none() || !has_pattern(&element.node()?.1, pattern) {
                return Ok(ptr::null_mut());
            }
            Ok(pattern_object(element, pattern).map_or(ptr::null_mut(), given))
        };
        // SAFETY: as above.
        unsafe { give(out, found()) }
    }

    unsafe extern "system" fn property(
        this: *const IRawElementProviderSimple,
        property: i32,
        out: *mut Variant,
    ) -> HResult {
        // SAFETY: as above.
        let element = unsafe { element(this) };
        // SAFETY: as above.
        unsafe { give(out, element.property(property)) }
    }

    unsafe extern "system" fn host(
        this: *const IRawElementProviderSimple,
        out: *mut *mut IRawElementProviderSimple,
    ) -> HResult {
        // SAFETY: as above. The system says so when the window is gone.
        unsafe {
            let element = element(this);
            let nothing = give(out, Ok(ptr::null_mut()));
            if element.node.is_some() {
                return nothing;
            }
            UiaHostProviderFromHwnd(element.window as Hwnd, out).unwrap_or(ELEMENT_NOT_AVAILABLE)
        }
    }

    IRawElementProviderSimpleVtable {
        base: Provider::unknown::<0>(),
        get_ProviderOptions: options,
        GetPatternProvider: pattern,
        GetPropertyValue: property,
        get_HostRawElementProvider: host,
    }
};

/// The methods of the element's place in the tree: place 1.
static FRAGMENT: IRawElementProviderFragmentVtable = {
    unsafe fn element(this: *const IRawElementProviderFragment) -> Element {
        // SAFETY: the table is only at place 1 of a provider, which the caller holds during the call.
        *unsafe { Provider::state::<1>(this.cast()) }
    }

    unsafe extern "system" fn navigate(
        this: *const IRawElementProviderFragment,
        direction: i32,
        out: *mut *mut IRawElementProviderFragment,
    ) -> HResult {
        // SAFETY: the system gives a place for the answer.
        unsafe {
            let element = element(this);
            give(out, element.neighbour(direction).map(|to| to.map_or(ptr::null_mut(), |to| element.fragment(to))))
        }
    }

    unsafe extern "system" fn id(this: *const IRawElementProviderFragment, out: *mut *mut SafeArray) -> HResult {
        // SAFETY: as above.
        let element = unsafe { element(this) };
        // The window's own id is the system's.
        let id = element.node.map_or(ptr::null_mut(), |id| {
            let bits = id.to_bits();
            system_numbers(&[APPEND_RUNTIME_ID, (bits >> 32) as i32, bits as i32])
        });
        // SAFETY: as above.
        unsafe { give(out, Ok(id)) }
    }

    unsafe extern "system" fn rect(this: *const IRawElementProviderFragment, out: *mut UiaRect) -> HResult {
        // SAFETY: as above.
        unsafe { give(out, element(this).rect()) }
    }

    unsafe extern "system" fn roots(_: *const IRawElementProviderFragment, out: *mut *mut SafeArray) -> HResult {
        // SAFETY: as above.
        unsafe { give(out, Ok(ptr::null_mut())) }
    }

    unsafe extern "system" fn focus(this: *const IRawElementProviderFragment) -> HResult {
        // SAFETY: as above.
        let element = unsafe { element(this) };
        // The system has given the window the focus by now.
        if element.node.is_none() {
            return HResult::OK;
        }
        element.act(|ui, id| {
            ui.focus_visible(id);
            ui.focused() == Some(id)
        })
    }

    unsafe extern "system" fn root(
        this: *const IRawElementProviderFragment,
        out: *mut *mut IRawElementProviderFragmentRoot,
    ) -> HResult {
        // SAFETY: as above.
        unsafe {
            let window = Element { node: None, ..element(this) };
            give(out, window.bridge().map(|_| Provider::make(window).map_or(ptr::null_mut(), given)))
        }
    }

    IRawElementProviderFragmentVtable {
        base: Provider::unknown::<1>(),
        Navigate: navigate,
        GetRuntimeId: id,
        get_BoundingRectangle: rect,
        GetEmbeddedFragmentRoots: roots,
        SetFocus: focus,
        get_FragmentRoot: root,
    }
};

/// The methods that only the window itself has: place 2.
static ROOT: IRawElementProviderFragmentRootVtable = {
    unsafe extern "system" fn at(
        this: *const IRawElementProviderFragmentRoot,
        x: f64,
        y: f64,
        out: *mut *mut IRawElementProviderFragment,
    ) -> HResult {
        // SAFETY: the table is only at place 2 of a provider, and the system gives a place for the answer.
        unsafe {
            let element = Provider::state::<2>(this.cast());
            give(out, element.at(x, y).map(|node| element.fragment(node)))
        }
    }

    unsafe extern "system" fn focused(
        this: *const IRawElementProviderFragmentRoot,
        out: *mut *mut IRawElementProviderFragment,
    ) -> HResult {
        // SAFETY: as above.
        unsafe {
            let element = Provider::state::<2>(this.cast());
            let focused = element.bridge().map(|bridge| bridge.now().focused());
            give(out, focused.map(|node| node.map_or(ptr::null_mut(), |id| element.fragment(Some(id)))))
        }
    }

    IRawElementProviderFragmentRootVtable {
        base: Provider::unknown::<2>(),
        ElementProviderFromPoint: at,
        GetFocus: focused,
    }
};

/// The methods by which the window hears who waits for its events: place 3.
static ADVISE: IRawElementProviderAdviseEventsVtable = {
    /// Counts a client that waits for `event`, or one less.
    unsafe fn count(this: *const IRawElementProviderAdviseEvents, event: i32, more: bool) -> HResult {
        // SAFETY: the table is only at place 3 of a provider, which the caller holds during the call.
        let element = unsafe { Provider::state::<3>(this.cast()) };
        let counted = element.bridge().map(|bridge| {
            // The focus and a press are known without a look at the whole page.
            if !matches!(event, event::FOCUS_CHANGED | event::INVOKED) {
                let now = bridge.listeners.get();
                bridge.listeners.set(if more { now + 1 } else { now.saturating_sub(1) });
            }
        });
        answered(counted)
    }

    unsafe extern "system" fn added(
        this: *const IRawElementProviderAdviseEvents,
        event: i32,
        _: *const SafeArray,
    ) -> HResult {
        // SAFETY: as above.
        unsafe { count(this, event, true) }
    }

    unsafe extern "system" fn removed(
        this: *const IRawElementProviderAdviseEvents,
        event: i32,
        _: *const SafeArray,
    ) -> HResult {
        // SAFETY: as above.
        unsafe { count(this, event, false) }
    }

    IRawElementProviderAdviseEventsVtable {
        base: Provider::unknown::<3>(),
        AdviseEventAdded: added,
        AdviseEventRemoved: removed,
    }
};

// SAFETY: each table is made for its place, and reads the state from there.
unsafe impl Faces<4> for Element {
    const FACES: [Face; 4] = [
        Face::new::<IRawElementProviderSimple>(&SIMPLE),
        Face::new::<IRawElementProviderFragment>(&FRAGMENT),
        Face::new::<IRawElementProviderFragmentRoot>(&ROOT),
        Face::new::<IRawElementProviderAdviseEvents>(&ADVISE),
    ];

    fn has(&self, place: usize) -> bool {
        place < 2 || self.node.is_none()
    }
}

/// The object that answers `pattern` for `element`.
fn pattern_object(element: Element, pattern: i32) -> Option<Com<IUnknown>> {
    // SAFETY: each table is the one of its type of object.
    unsafe {
        match pattern {
            pattern::INVOKE => Object::<IInvokeProvider, Element>::make(&INVOKE, element).cast(),
            pattern::TOGGLE => Object::<IToggleProvider, Element>::make(&TOGGLE, element).cast(),
            pattern::RANGE_VALUE => Object::<IRangeValueProvider, Element>::make(&RANGE_VALUE, element).cast(),
            pattern::VALUE => Object::<IValueProvider, Element>::make(&VALUE, element).cast(),
            pattern::TEXT => text::pattern_of(element).cast(),
            pattern::EXPAND_COLLAPSE => Object::<IExpandCollapseProvider, Element>::make(&EXPAND, element).cast(),
            pattern::WINDOW => Object::<IWindowProvider, Element>::make(&DIALOG, element).cast(),
            _ => return None,
        }
    }
    .ok()
}

/// The methods of one pattern, each a closure over the state of its object and the arguments.
macro_rules! pattern_table {
    ($(#[$about:meta])* $table:ident: $interface:ident<$state:ty>, $vtable:ident {
        $(fn $method:ident($this:ident $(, $arg:ident: $type:ty)* $(,)?) $body:block)*
    }) => {
        $(#[$about])*
        static $table: $vtable = {
            $(
                #[allow(non_snake_case)]
                unsafe extern "system" fn $method(this: *const $interface $(, $arg: $type)*) -> HResult {
                    // SAFETY: the table is only in objects of this type, which the caller holds during the call.
                    let $this = unsafe { Object::<$interface, $state>::state(this) };
                    $body
                }
            )*
            $vtable { base: Object::<$interface, $state>::UNKNOWN, $($method),* }
        };
    };
}

pattern_table! {
    /// Something to press.
    INVOKE: IInvokeProvider<Element>, IInvokeProviderVtable {
        fn Invoke(element) { element.press() }
    }
}

pattern_table! {
    /// Something that is on or off.
    TOGGLE: IToggleProvider<Element>, IToggleProviderVtable {
        fn Toggle(element) { element.act(|ui, id| ui.access_press(id)) }
        fn get_ToggleState(element, out: *mut i32) {
            let state = element.node().and_then(|(_, node)| match node.value {
                AccessValue::Toggled(on) => Ok(i32::from(on)),
                _ => Err(INVALID_OPERATION),
            });
            // SAFETY: the system gives a place for the answer.
            unsafe { give(out, state) }
        }
    }
}

/// One of the numbers of a node that has them.
fn number_of(element: &Element, pick: impl Fn(f32, f32, f32) -> f32) -> Result<f64, HResult> {
    match element.node()?.1.value {
        AccessValue::Number { now, min, max } => Ok(f64::from(pick(now, min, max))),
        _ => Err(INVALID_OPERATION),
    }
}

pattern_table! {
    /// A number between two others.
    RANGE_VALUE: IRangeValueProvider<Element>, IRangeValueProviderVtable {
        fn SetValue(element, value: f64) { element.set_number(value) }
        fn get_Value(element, out: *mut f64) {
            // SAFETY: the system gives a place for the answer.
            unsafe { give(out, number_of(element, |now, _, _| now)) }
        }
        fn get_IsReadOnly(element, out: *mut i32) {
            // SAFETY: as above.
            unsafe { give(out, element.node().map(|(_, node)| i32::from(!node.can_adjust))) }
        }
        fn get_Maximum(element, out: *mut f64) {
            // SAFETY: as above.
            unsafe { give(out, number_of(element, |_, _, max| max)) }
        }
        fn get_Minimum(element, out: *mut f64) {
            // SAFETY: as above.
            unsafe { give(out, number_of(element, |_, min, _| min)) }
        }
        fn get_LargeChange(_element, out: *mut f64) {
            // SAFETY: as above. The page does not say how far a step goes, and the system takes 0 for that.
            unsafe { give(out, Ok(0.)) }
        }
        fn get_SmallChange(_element, out: *mut f64) {
            // SAFETY: as above.
            unsafe { give(out, Ok(0.)) }
        }
    }
}

pattern_table! {
    /// Something that holds a text.
    VALUE: IValueProvider<Element>, IValueProviderVtable {
        fn SetValue(element, value: *const u16) {
            // SAFETY: the system gives a text with a zero at its end.
            let text = unsafe { read_wide(value) };
            element.act(|ui, id| ui.access_set_text(id, &text))
        }
        fn get_Value(element, out: *mut *mut u16) {
            let text = element.node().and_then(|(_, node)| match node.value {
                // The system wants an error here, and not an empty text.
                _ if node.role == Role::PasswordField => Err(INVALID_OPERATION),
                AccessValue::Text(text) => Ok(system_text(&text)),
                _ => Ok(system_text("")),
            });
            // SAFETY: the system gives a place for the answer.
            unsafe { give(out, text) }
        }
        fn get_IsReadOnly(element, out: *mut i32) {
            // SAFETY: as above.
            unsafe { give(out, element.node().map(|(_, node)| i32::from(!takes_text(&node)))) }
        }
    }
}

pattern_table! {
    /// A control that opens a list, or a section of the page. While a list is open it is all
    /// there is of the page, so its control is closed when it is listed. A section tells.
    EXPAND: IExpandCollapseProvider<Element>, IExpandCollapseProviderVtable {
        fn Expand(element) { element.act(|ui, id| is_expanded(ui, id) || ui.access_press(id)) }
        fn Collapse(element) { element.act(|ui, id| !is_expanded(ui, id) || ui.access_press(id)) }
        fn get_ExpandCollapseState(element, out: *mut i32) {
            // SAFETY: the system gives a place for the answer.
            unsafe { give(out, element.node().map(|(_, node)| expansion(&node))) }
        }
    }
}

pattern_table! {
    /// A dialog. It closes by what is in it, and has one size.
    DIALOG: IWindowProvider<Element>, IWindowProviderVtable {
        fn SetVisualState(_element, _state: i32) { INVALID_OPERATION }
        fn Close(_element) { INVALID_OPERATION }
        fn WaitForInputIdle(_element, _milliseconds: i32, out: *mut i32) {
            // SAFETY: the system gives a place for the answer. The window's thread is here, so it is idle.
            unsafe { give(out, Ok(1)) }
        }
        fn get_CanMaximize(_element, out: *mut i32) {
            // SAFETY: as above.
            unsafe { give(out, Ok(0)) }
        }
        fn get_CanMinimize(_element, out: *mut i32) {
            // SAFETY: as above.
            unsafe { give(out, Ok(0)) }
        }
        fn get_IsModal(element, out: *mut i32) {
            // SAFETY: as above.
            unsafe { give(out, element.node().map(|_| 1)) }
        }
        fn get_WindowVisualState(_element, out: *mut i32) {
            // SAFETY: as above.
            unsafe { give(out, Ok(uia::WINDOW_NORMAL)) }
        }
        fn get_WindowInteractionState(element, out: *mut i32) {
            // SAFETY: as above.
            unsafe { give(out, element.node().map(|_| uia::WINDOW_READY)) }
        }
        fn get_IsTopmost(_element, out: *mut i32) {
            // SAFETY: as above.
            unsafe { give(out, Ok(0)) }
        }
    }
}

mod text;

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
