//! The AppKit side of the access tree: one `NSAccessibilityElement` for each
//! listed node, the view's answers to the system, and the posting of changes.

use std::ops::Range;

use organza::hash::FastMap;
use organza::{AccessNode, AccessValue, NodeId, Role};
use organza_shell::access::{Change, Snapshot, changes, said};

use crate::access_text::OF_INPUTS;
use crate::sys::appkit::{self, NSAccessibilityElement, change, role};
use crate::sys::foundation::{NSArray, NSNumber, NSString};
use crate::sys::geometry::{CGPoint, CGRect, NSRange};
use crate::sys::runtime::ObjectType;
use crate::sys::subclass::Subclass;
use crate::sys::{Object, Retained, Sel, Weak, messages, subclass};
use crate::view::OrganzaView;

/// What the view keeps for the system: whether the system has asked yet, the
/// snapshot of the tree it last took, and the element of each node it made.
#[derive(Default)]
pub(crate) struct Bridge {
    active: bool,
    snapshot: Snapshot,
    elements: FastMap<NodeId, Retained<OrganzaAccessElement>>,
    /// The input with the keyboard, and what was selected there.
    chosen: Option<(NodeId, Range<usize>)>,
}

/// The node an element stands for, and the view it answers through.
pub(crate) struct ElementState {
    id: NodeId,
    view: Weak<OrganzaView>,
}

subclass! {
    /// What a screen reader reads of one node.
    pub(crate) struct OrganzaAccessElement: NSAccessibilityElement, state: ElementState, protocols: [];
    /// What the tests ask the runtime about.
    const ELEMENT_METHODS;

    override "accessibilityRole" fn role(&self) -> Option<Retained<NSString>> {
        self.role_name()
    }

    override "accessibilitySubrole" fn subrole(&self) -> Option<Retained<NSString>> {
        self.subrole_name()
    }

    override "accessibilityRoleDescription" fn role_description(&self) -> Option<Retained<NSString>> {
        self.node().and_then(|n| {
            let (role, subrole) = ax_role(n.role);
            appkit::role_description(role, subrole)
        })
    }

    override "accessibilityLabel" fn label(&self) -> Option<Retained<NSString>> {
        self.node().and_then(|n| (!n.label.is_empty() && n.role != Role::Text).then(|| NSString::from_text(&n.label)))
    }

    override "accessibilityValue" fn value(&self) -> Option<Retained<Object>> {
        self.node().and_then(|n| ax_value(&n))
    }

    override "accessibilityMinValue" fn min_value(&self) -> Option<Retained<Object>> {
        self.node().and_then(|n| match n.value {
            AccessValue::Number { min, .. } => Some(number(min)),
            _ => None,
        })
    }

    override "accessibilityMaxValue" fn max_value(&self) -> Option<Retained<Object>> {
        self.node().and_then(|n| match n.value {
            AccessValue::Number { max, .. } => Some(number(max)),
            _ => None,
        })
    }

    override "accessibilityHelp" fn help(&self) -> Option<Retained<NSString>> {
        self.node().and_then(|n| (!n.help.is_empty()).then(|| NSString::from_text(&n.help)))
    }

    override "isAccessibilityEnabled" fn enabled(&self) -> bool {
        self.node().is_none_or(|n| !n.disabled)
    }

    override "isAccessibilitySelected" fn selected(&self) -> bool {
        self.node().is_some_and(|n| n.selected)
    }

    override "isAccessibilityExpanded" fn expanded(&self) -> bool {
        self.node().and_then(|n| n.expanded).unwrap_or(false)
    }

    override "accessibilityIndex" fn index(&self) -> isize {
        self.node().and_then(|n| n.index).and_then(|i| isize::try_from(i).ok()).unwrap_or(0)
    }

    override "accessibilitySelectedChildren" fn selected_children(&self) -> Option<Retained<NSArray>> {
        self.selected_elements()
    }

    override "isAccessibilityFocused" fn focused(&self) -> bool {
        self.node().is_some_and(|n| n.focused)
    }

    override "isAccessibilityModal" fn modal(&self) -> bool {
        self.node().is_some_and(|n| n.role == Role::Dialog)
    }

    override "accessibilityChildren" fn children(&self) -> Option<Retained<NSArray>> {
        self.child_elements()
    }

    override "accessibilityParent" fn parent(&self) -> Option<Retained<Object>> {
        self.parent_object()
    }

    override "accessibilityWindow" fn window(&self) -> Option<Retained<Object>> {
        self.view().and_then(|v| v.window()).map(any)
    }

    override "accessibilityTopLevelUIElement" fn top_level(&self) -> Option<Retained<Object>> {
        self.view().and_then(|v| v.window()).map(any)
    }

    override "accessibilityFrame" fn frame(&self) -> CGRect {
        match (self.view(), self.node()) {
            (Some(view), Some(node)) => view.screen_rect(node.bounds),
            _ => CGRect::ZERO,
        }
    }

    override "accessibilityPerformPress" fn perform_press(&self) -> bool {
        self.act_on(|ui, id| ui.access_press(id))
    }

    override "accessibilityPerformIncrement" fn perform_increment(&self) -> bool {
        self.act_on(|ui, id| ui.access_adjust(id, true))
    }

    override "accessibilityPerformDecrement" fn perform_decrement(&self) -> bool {
        self.act_on(|ui, id| ui.access_adjust(id, false))
    }

    override "setAccessibilityFocused:" fn set_focused(&self, focused: bool) {
        if focused {
            self.act_on(|ui, id| {
                ui.focus_visible(id);
                true
            });
        }
    }

    override "setAccessibilityValue:" fn set_value(&self, value: Option<&Object>) {
        let Some(text) = value.and_then(|v| v.downcast_ref::<NSString>()).map(|s| s.to_string()) else { return };
        self.act_on(|ui, id| ui.access_set_text(id, &text));
    }

    override "accessibilityNumberOfCharacters" fn number_of_characters(&self) -> isize {
        self.letters()
    }

    override "accessibilitySelectedText" fn selected_text(&self) -> Option<Retained<NSString>> {
        self.chosen_text()
    }

    override "accessibilitySelectedTextRange" fn selected_text_range(&self) -> NSRange {
        self.chosen()
    }

    override "setAccessibilitySelectedTextRange:" fn set_selected_text_range(&self, range: NSRange) {
        self.choose(range);
    }

    override "accessibilityVisibleCharacterRange" fn visible_character_range(&self) -> NSRange {
        self.seen()
    }

    override "accessibilityInsertionPointLineNumber" fn insertion_point_line(&self) -> isize {
        self.caret_line()
    }

    override "accessibilityStringForRange:" fn string_for_range(&self, range: NSRange) -> Option<Retained<NSString>> {
        self.text_in(range)
    }

    override "accessibilityLineForIndex:" fn line_for_index(&self, index: isize) -> isize {
        self.line_at(index)
    }

    override "accessibilityRangeForLine:" fn range_for_line(&self, line: isize) -> NSRange {
        self.letters_on(line)
    }

    override "accessibilityRangeForPosition:" fn range_for_position(&self, position: CGPoint) -> NSRange {
        self.letter_under(position)
    }

    override "accessibilityRangeForIndex:" fn range_for_index(&self, index: isize) -> NSRange {
        self.letter_with(index)
    }

    override "accessibilityFrameForRange:" fn frame_for_range(&self, range: NSRange) -> CGRect {
        self.frame_of(range)
    }

    override "isAccessibilitySelectorAllowed:" fn selector_allowed(&self, selector: Sel) -> bool {
        match self.own_action(selector) {
            Some(allowed) => allowed,
            None => self.allowed_by_element(selector),
        }
    }
}

messages! {
    /// What the tests ask the runtime about.
    const ELEMENT_SENT;

    impl OrganzaAccessElement {
        /// An element with this state.
        super_init with_state() -> Retained<OrganzaAccessElement> = "init";
        /// Whether the system may send `selector`, as an element answers by itself.
        super_call allowed_by_element(selector: Sel) -> bool = "isAccessibilitySelectorAllowed:";
    }
}

impl OrganzaAccessElement {
    /// Whether the node offers `selector`, for the actions this element
    /// answers and for the place in a list, which only an item has. None for
    /// any other selector.
    fn own_action(&self, selector: Sel) -> Option<bool> {
        let name = selector.name().to_str().ok()?;
        if !matches!(
            name,
            "accessibilityPerformPress"
                | "accessibilityPerformIncrement"
                | "accessibilityPerformDecrement"
                | "accessibilityIndex"
                | "isAccessibilityExpanded"
                | "setAccessibilityFocused:"
        ) && !OF_INPUTS.contains(&name)
        {
            return None;
        }
        let Some(node) = self.node() else { return Some(false) };
        Some(match name {
            "accessibilityPerformPress" => node.can_press,
            "accessibilityPerformIncrement" | "accessibilityPerformDecrement" => node.can_adjust,
            "accessibilityIndex" => node.index.is_some(),
            "isAccessibilityExpanded" => node.expanded.is_some(),
            "setAccessibilityFocused:" => node.focusable,
            // A password can be written, as a program that keeps passwords does, but nothing of it is read.
            "setAccessibilityValue:" if node.role == Role::PasswordField => true,
            _ => matches!(node.role, Role::TextField | Role::TextArea),
        })
    }
}

impl OrganzaAccessElement {
    /// An element for the node `id`, answering through `view`.
    fn new(id: NodeId, view: &OrganzaView) -> Retained<Self> {
        OrganzaAccessElement::with_state(ElementState { id, view: Weak::new(view) })
    }

    /// The node this element stands for, as the view's snapshot has it now.
    fn node(&self) -> Option<AccessNode> {
        self.view()?.snapshot_node(self.state().id)
    }

    pub(crate) fn view(&self) -> Option<Retained<OrganzaView>> {
        self.state().view.load()
    }

    pub(crate) fn id(&self) -> NodeId {
        self.state().id
    }

    fn role_name(&self) -> Option<Retained<NSString>> {
        self.node().map(|n| Retained::from(ax_role(n.role).0))
    }

    fn subrole_name(&self) -> Option<Retained<NSString>> {
        self.node().and_then(|n| ax_role(n.role).1).map(Retained::from)
    }

    /// The elements of the children, in order. Nil when the node is gone.
    fn child_elements(&self) -> Option<Retained<NSArray>> {
        let view = self.view()?;
        self.node()?;
        Some(view.elements_of(view.snapshot_children(Some(self.state().id))))
    }

    /// The elements of the selected children, in order. Nil when the node is gone.
    fn selected_elements(&self) -> Option<Retained<NSArray>> {
        let view = self.view()?;
        self.node()?;
        let mut children = view.snapshot_children(Some(self.state().id));
        children.retain(|&id| view.snapshot_node(id).is_some_and(|n| n.selected));
        Some(view.elements_of(children))
    }

    /// The parent element, or for a top node the unignored ancestor of the view.
    fn parent_object(&self) -> Option<Retained<Object>> {
        let view = self.view()?;
        match self.node()?.parent {
            Some(id) => Some(any(view.element_for(id))),
            None => appkit::unignored_ancestor(view.as_object()),
        }
    }

    /// Runs `act` on the node in the Ui, as an event does. False when the node
    /// is gone or the state is busy.
    pub(crate) fn act_on(&self, act: impl FnOnce(&mut organza::Ui, NodeId) -> bool) -> bool {
        let Some(view) = self.view() else { return false };
        let id = self.state().id;
        let mut done = false;
        view.act(|ui| done = act(ui, id));
        done
    }
}

/// The system's role and subrole for a node's role.
fn ax_role(role: Role) -> (&'static NSString, Option<&'static NSString>) {
    match role {
        Role::Group => (role::group(), None),
        Role::Button => (role::button(), None),
        Role::CheckBox => (role::check_box(), None),
        Role::Switch => (role::check_box(), Some(role::switch())),
        Role::Slider => (role::slider(), None),
        Role::PopUpButton => (role::pop_up_button(), None),
        Role::Menu => (role::menu(), None),
        Role::MenuItem => (role::menu_item(), None),
        Role::Dialog => (role::group(), Some(role::dialog())),
        Role::List => (role::list(), None),
        Role::ListItem => (role::row(), None),
        Role::Image => (role::image(), None),
        Role::Text => (role::static_text(), None),
        Role::Heading => (appkit::heading_role(), None),
        Role::Link => (role::link(), None),
        Role::TextField => (role::text_field(), None),
        Role::TextArea => (role::text_area(), None),
        Role::TabList => (role::tab_group(), None),
        Role::Tab => (role::radio_button(), Some(role::tab())),
        Role::RadioGroup => (role::radio_group(), None),
        Role::RadioButton => (role::radio_button(), None),
        Role::Progress => (role::progress(), None),
        Role::Status => (role::group(), None),
        Role::PasswordField => (role::text_field(), Some(role::password())),
    }
}

/// The value the system reads: a text's label, a toggle as 1 or 0, a number
/// as its current value, a text as itself, and nothing otherwise.
fn ax_value(node: &AccessNode) -> Option<Retained<Object>> {
    if node.role == Role::Text {
        return Some(any(NSString::from_text(&node.label)));
    }
    match &node.value {
        AccessValue::None => None,
        AccessValue::Toggled(on) => Some(number(if *on { 1. } else { 0. })),
        AccessValue::Number { now, .. } => Some(number(*now)),
        AccessValue::Text(text) => Some(any(NSString::from_text(text))),
    }
}

fn number(value: f32) -> Retained<Object> {
    any(NSNumber::with_f32(value))
}

/// The same object seen as its superclass, which every value the system reads is.
fn any<T: ObjectType>(object: Retained<T>) -> Retained<Object> {
    object.into_object()
}

impl OrganzaView {
    /// Makes the first snapshot the first time the system asks. Nothing is posted for it.
    fn activate(&self) {
        let mut bridge = self.state().access.borrow_mut();
        if bridge.active {
            return;
        }
        bridge.active = true;
        if let Some(next) = self.read_ui(|ui| Snapshot::new(ui.access_tree())) {
            bridge.snapshot = next;
        }
    }

    /// Takes a new snapshot and posts what changed since the last one. Called
    /// after an event or a frame, when no borrow of the state is held.
    pub(crate) fn sync_access(&self) {
        if !self.state().access.borrow().active {
            return;
        }
        let Some(next) = self.read_ui(|ui| Snapshot::new(ui.access_tree())) else { return };
        let words = self.words_to_say(&next);
        if let Some(window) = self.window().filter(|_| !words.is_empty()) {
            words.iter().for_each(|words| appkit::announce(&window, &NSString::from_text(words)));
        }
        for (object, name) in self.pending(next).into_iter().chain(self.moved_caret()) {
            post_on(&object, name);
        }
    }

    /// The messages in `next` that came by themselves since the last snapshot.
    fn words_to_say(&self, next: &Snapshot) -> Vec<String> {
        said(&self.state().access.borrow().snapshot, next).map(|n| n.label.clone()).collect()
    }

    /// The notification for a caret that moved, or for other letters that are selected, since this was last asked.
    pub(crate) fn moved_caret(&self) -> Option<(Retained<Object>, &'static NSString)> {
        let chosen = |ui: &organza::Ui| ui.focused_input().and_then(|id| Some((id, ui.input_selection(id)?)));
        let chosen = self.read_ui(chosen)?;
        let last = std::mem::replace(&mut self.state().access.borrow_mut().chosen, chosen.clone());
        let (input, _) = chosen.filter(|now| last.as_ref() != Some(now))?;
        Some((any(self.element_for(input)), change::chosen()))
    }

    /// The notifications for the changes from the last snapshot to `next`, each
    /// with the object it is posted on, and `next` becomes the last snapshot.
    /// Before the first request this is empty and nothing is kept. A node that
    /// goes leaves the cache, and only a node that had an element posts for it.
    pub(crate) fn pending(&self, next: Snapshot) -> Vec<(Retained<Object>, &'static NSString)> {
        let delta = {
            let mut bridge = self.state().access.borrow_mut();
            if !bridge.active {
                return Vec::new();
            }
            let delta = changes(&bridge.snapshot, &next);
            bridge.snapshot = next;
            delta
        };
        delta.into_iter().filter_map(|change| self.notification(change)).collect()
    }

    /// The object and the notification for one change, if there is one to post.
    fn notification(&self, change: Change) -> Option<(Retained<Object>, &'static NSString)> {
        match change {
            Change::Layout => Some((self.as_any(), change::layout())),
            Change::Gone(id) => {
                let element = self.state().access.borrow_mut().elements.remove(&id)?;
                Some((any(element), change::destroyed()))
            }
            Change::Label(id) => Some((any(self.element_for(id)), change::title())),
            Change::Value(id) => Some((any(self.element_for(id)), change::value())),
            Change::Selection(id) => Some((any(self.element_for(id)), change::selected_children())),
            Change::Focus(id) => Some((any(self.element_for(id)), change::focus())),
        }
    }

    /// The element of `id`, made on first use and then kept as long as the node is listed.
    fn element_for(&self, id: NodeId) -> Retained<OrganzaAccessElement> {
        if let Some(element) = self.state().access.borrow().elements.get(&id) {
            return element.clone();
        }
        let element = OrganzaAccessElement::new(id, self);
        self.state().access.borrow_mut().elements.insert(id, element.clone());
        element
    }

    /// The elements of `ids`, in order.
    fn elements_of(&self, ids: Vec<NodeId>) -> Retained<NSArray> {
        let elements: Vec<Retained<Object>> = ids.into_iter().map(|id| any(self.element_for(id))).collect();
        NSArray::from_retained(&elements)
    }

    fn snapshot_children(&self, parent: Option<NodeId>) -> Vec<NodeId> {
        self.state().access.borrow().snapshot.children(parent)
    }

    fn snapshot_node(&self, id: NodeId) -> Option<AccessNode> {
        self.state().access.borrow().snapshot.node(id).cloned()
    }

    /// The screen rectangle of a node's bounds on the page. Zero without a window.
    pub(crate) fn screen_rect(&self, bounds: organza::Rect) -> CGRect {
        let Some(window) = self.window() else { return CGRect::ZERO };
        let bounds = self.read_ui(|ui| ui.page_to_window(bounds)).unwrap_or(bounds);
        let in_view = CGRect::new(bounds.x as f64, bounds.y as f64, bounds.w as f64, bounds.h as f64);
        let in_window = self.rect_to(in_view, None);
        window.rect_to_screen(in_window)
    }

    /// The system's first request: a snapshot is made, and the answer is the top nodes.
    pub(crate) fn access_children(&self) -> Option<Retained<NSArray>> {
        self.activate();
        Some(self.elements_of(self.snapshot_children(None)))
    }

    /// Where a point of the screen is on the page. `None` without a window.
    pub(crate) fn page_point(&self, screen: CGPoint) -> Option<organza::Point> {
        let local = self.point_from(self.window()?.point_from_screen(screen), None);
        Some(self.on_page(organza::point(local.x as f32, local.y as f32)))
    }

    /// The element under a screen point, or the view when there is none.
    pub(crate) fn access_hit_test(&self, screen: CGPoint) -> Retained<Object> {
        self.activate();
        let Some(point) = self.page_point(screen) else { return self.as_any() };
        match self.read_ui(|ui| ui.access_at(point)).flatten() {
            Some(id) => any(self.element_for(id)),
            None => self.as_any(),
        }
    }

    /// The focused element, or the view when none has the focus.
    pub(crate) fn access_focused(&self) -> Retained<Object> {
        self.activate();
        let focused = self.state().access.borrow().snapshot.focused();
        match focused {
            Some(id) => any(self.element_for(id)),
            None => self.as_any(),
        }
    }

    /// The view as an object: its own retained reference.
    fn as_any(&self) -> Retained<Object> {
        let view: Retained<OrganzaView> = Retained::from(self);
        any(view)
    }
}

/// Posts a notification on an object, as AppKit wants it.
fn post_on(object: &Object, name: &NSString) {
    appkit::post_notification(object, name);
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::ffi::CString;
    use std::rc::Rc;

    use organza::text::FakeText;
    use organza::{Key, Role, Ui, div, size, text_input};

    use super::*;
    use crate::renderer::Renderer;
    use crate::sys::quartz::CAMetalLayer;
    use crate::sys::{MainThreadMarker, selector};
    use crate::view::{State, no_range};

    struct Idle;
    impl crate::App for Idle {}

    /// The main-thread marker of a test. The tests never touch AppKit's windows or events.
    fn main_thread() -> MainThreadMarker {
        // SAFETY: the tests make views only to ask them questions, with no window and no event loop.
        unsafe { MainThreadMarker::new_unchecked() }
    }

    fn prepared(root: organza::El) -> Ui {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
        ui.prepare();
        ui
    }

    /// A view with `ui` as its state and the snapshot of `ui` already taken, but
    /// not activated: the view posts nothing, as it would not before a system request.
    fn blank() -> Retained<OrganzaView> {
        OrganzaView::new(main_thread(), CGRect::new(0., 0., 800., 600.))
    }

    fn seeded(ui: Ui) -> Retained<OrganzaView> {
        let view = blank();
        let renderer = Renderer::new().expect("a Metal device");
        view.install(State::new(ui, Box::new(Idle), renderer, CAMetalLayer::new(), Vec::new()));
        let snapshot = view.read_ui(|ui| Snapshot::new(ui.access_tree())).expect("the state is free");
        view.state().access.borrow_mut().snapshot = snapshot;
        view
    }

    fn element(view: &OrganzaView, id: NodeId) -> Retained<OrganzaAccessElement> {
        view.element_for(id)
    }

    fn top(view: &OrganzaView) -> Vec<NodeId> {
        view.state().access.borrow().snapshot.children(None)
    }

    #[test]
    fn the_first_request_lists_the_top_nodes_and_keeps_their_element_objects() {
        let view = seeded(prepared(
            div()
                .size_full()
                .child(div().role(Role::Button).access_label("ok"))
                .child(div().role(Role::Group).access_label("g")),
        ));
        let first = view.access_children().expect("the top nodes");
        assert_eq!(first.len(), 2);
        let again = view.access_children().expect("the top nodes");
        assert!(std::ptr::eq(&*first.object_at(0), &*again.object_at(0)), "the same object while the node is listed");
        assert!(view.state().access.borrow().active);
    }

    /// By the strings a screen reader gets, so that a wrong line in either table shows.
    #[test]
    fn every_role_is_the_systems_role_for_it() {
        let expected = [
            (Role::Group, "AXGroup", None),
            (Role::Button, "AXButton", None),
            (Role::CheckBox, "AXCheckBox", None),
            (Role::Switch, "AXCheckBox", Some("AXSwitch")),
            (Role::Slider, "AXSlider", None),
            (Role::PopUpButton, "AXPopUpButton", None),
            (Role::Menu, "AXMenu", None),
            (Role::MenuItem, "AXMenuItem", None),
            (Role::Dialog, "AXGroup", Some("AXDialog")),
            (Role::List, "AXList", None),
            (Role::ListItem, "AXRow", None),
            (Role::Image, "AXImage", None),
            (Role::Text, "AXStaticText", None),
            (Role::Heading, "AXHeading", None),
            (Role::Link, "AXLink", None),
            (Role::TextField, "AXTextField", None),
            (Role::TextArea, "AXTextArea", None),
            (Role::TabList, "AXTabGroup", None),
            (Role::Tab, "AXRadioButton", Some("AXTabButton")),
            (Role::RadioGroup, "AXRadioGroup", None),
            (Role::RadioButton, "AXRadioButton", None),
            (Role::Progress, "AXProgressIndicator", None),
            (Role::Status, "AXGroup", None),
            (Role::PasswordField, "AXTextField", Some("AXSecureTextField")),
        ];
        for (role, name, subrole) in expected {
            let (ours, our_subrole) = ax_role(role);
            assert_eq!(ours.to_string(), name, "{role:?}");
            assert_eq!(our_subrole.map(ToString::to_string).as_deref(), subrole, "{role:?}");
        }
    }

    #[test]
    fn a_switch_is_a_checkbox_with_the_switch_subrole_and_a_dialog_a_group() {
        let view = seeded(prepared(
            div().child(div().role(Role::Switch).access_label("s")).child(div().role(Role::Dialog).access_label("d")),
        ));
        let (s, d) = (element(&view, top(&view)[0]), element(&view, top(&view)[1]));
        assert_eq!(s.role_name().as_deref(), Some(role::check_box()));
        assert_eq!(s.subrole_name().as_deref(), Some(role::switch()));
        assert_eq!(d.role_name().as_deref(), Some(role::group()));
        assert_eq!(d.subrole_name().as_deref(), Some(role::dialog()));
        assert!(d.modal());
        assert!(!s.modal());
    }

    #[test]
    fn a_text_has_its_label_as_its_value_and_no_label_of_its_own() {
        let view = seeded(prepared(
            div()
                .child(div().role(Role::Text).access_label("hello"))
                .child(div().role(Role::Button).access_label("ok")),
        ));
        let text = element(&view, top(&view)[0]);
        let node = text.node().expect("listed");
        assert!(text.label().is_none(), "label is nil for a text");
        assert_eq!(
            text.value().and_then(|v| v.downcast::<NSString>().ok()).map(|s| s.to_string()),
            Some("hello".to_string())
        );
        assert_eq!(node.role, Role::Text);
        assert_eq!(text.role_name().as_deref(), Some(role::static_text()));
        let button = element(&view, top(&view)[1]);
        assert_eq!(button.role_name().as_deref(), Some(role::button()));
    }

    #[test]
    fn a_toggle_is_one_or_zero_and_a_number_is_its_now_with_min_and_max() {
        let view = seeded(prepared(
            div().child(div().role(Role::CheckBox).access_label("c").access_value(AccessValue::Toggled(true))).child(
                div().role(Role::Slider).access_label("s").access_value(AccessValue::Number {
                    now: 2.5,
                    min: 0.,
                    max: 10.,
                }),
            ),
        ));
        let (check, slider) = (element(&view, top(&view)[0]), element(&view, top(&view)[1]));
        let number = |v: Option<Retained<Object>>| v.and_then(|v| v.downcast_ref::<NSNumber>().map(|n| n.f32_value()));
        assert_eq!(number(check.value()), Some(1.));
        assert_eq!(number(slider.value()), Some(2.5));
        assert_eq!(number(slider.min_value()), Some(0.));
        assert_eq!(number(slider.max_value()), Some(10.));
    }

    #[test]
    fn a_button_presses_through_the_element_and_only_a_pressable_node_offers_the_press() {
        let clicks = Rc::new(Cell::new(0));
        let c = clicks.clone();
        let view = seeded(prepared(
            div()
                .child(div().role(Role::Button).access_label("ok").on_click(move |_, _| c.set(c.get() + 1)))
                .child(div().role(Role::Group).access_label("g")),
        ));
        let (button, group) = (element(&view, top(&view)[0]), element(&view, top(&view)[1]));
        assert_eq!(button.own_action(selector!("accessibilityPerformPress")), Some(true));
        assert_eq!(group.own_action(selector!("accessibilityPerformPress")), Some(false));
        assert_eq!(button.own_action(selector!("description")), None, "another selector is the superclass's to answer");
        assert!(button.perform_press());
        assert_eq!(clicks.get(), 1);
        assert!(!group.perform_press());
        assert_eq!(clicks.get(), 1);
    }

    #[test]
    fn only_an_item_with_a_place_in_its_list_offers_it() {
        let item = || div().role(Role::ListItem).access_label("item");
        let mut ui = prepared(div().role(Role::List).child(item()).child(item()));
        let placed = ui.children(ui.root())[1];
        ui.set_access(placed, |a| a.index = Some(7));
        let view = seeded(ui);
        let rows = view.snapshot_children(Some(top(&view)[0]));
        let offered = |id| element(&view, id).own_action(selector!("accessibilityIndex"));
        assert_eq!([offered(rows[0]), offered(rows[1])], [Some(false), Some(true)]);
        assert_eq!(element(&view, rows[1]).index(), 7);
    }

    #[test]
    fn a_list_gives_its_selected_rows_and_a_disabled_button_says_so() {
        let item = |on| div().role(Role::ListItem).access_selected(on).access_label("item");
        let list = div().role(Role::List).child(item(false)).child(item(true));
        let button = div().on_click(|_, _| {}).access_label("Save").access_disabled();
        let view = seeded(prepared(div().child(list).child(button)));
        let (list, button) = (element(&view, top(&view)[0]), element(&view, top(&view)[1]));
        let rows = view.snapshot_children(Some(top(&view)[0]));
        let chosen = list.selected_children().expect("a live list");
        assert_eq!(chosen.len(), 1);
        assert!(std::ptr::eq(&*chosen.object_at(0), element(&view, rows[1]).as_object()));
        assert_eq!(rows.iter().map(|&id| element(&view, id).selected()).collect::<Vec<_>>(), [false, true]);
        assert!(list.enabled() && !button.enabled());
        assert_eq!(button.own_action(selector!("accessibilityPerformPress")), Some(false));
    }

    #[test]
    fn a_slider_adjusts_up_and_down_and_offers_it_only_with_a_key_handler() {
        let keys = Rc::new(RefCell::new(Vec::new()));
        let k = keys.clone();
        let view =
            seeded(prepared(div().child(div().role(Role::Slider).access_label("s").on_key(move |_, _, key: &Key| {
                k.borrow_mut().push(key.name.clone());
                true
            }))));
        let slider = element(&view, top(&view)[0]);
        assert_eq!(slider.own_action(selector!("accessibilityPerformIncrement")), Some(true));
        assert!(slider.perform_increment());
        assert!(slider.perform_decrement());
        assert_eq!(*keys.borrow(), vec!["right".to_string(), "left".to_string()]);
    }

    #[test]
    fn a_focusable_node_takes_the_focus_and_a_text_field_takes_a_string_value() {
        let view = seeded(prepared(
            div().child(div().focusable().access_label("f")).child(text_input("").placeholder("name")),
        ));
        let (f, field) = (element(&view, top(&view)[0]), element(&view, top(&view)[1]));
        assert_eq!(f.own_action(selector!("setAccessibilityFocused:")), Some(true));
        f.set_focused(true);
        assert_eq!(view.read_ui(|ui| ui.focused()).flatten(), Some(top(&view)[0]));
        assert_eq!(field.own_action(selector!("setAccessibilityValue:")), Some(true));
        let text = NSString::from_text("Ada");
        field.set_value(Some(text.as_object()));
        assert_eq!(
            view.read_ui(|ui| ui.input_text(top(&view)[1]).map(str::to_string)).flatten(),
            Some("Ada".to_string())
        );
    }

    #[test]
    fn the_text_of_an_input_is_read_by_letters_and_lines_and_is_selected() {
        let range = |location, length| NSRange { location, length };
        let input = text_input("a\u{1f600}c\nde").multiline().w(200.).h(100.);
        let view = seeded(prepared(div().child(input).child(div().role(Role::Button).access_label("ok"))));
        let (area, button) = (element(&view, top(&view)[0]), element(&view, top(&view)[1]));
        let read = |text: Option<Retained<NSString>>| text.map(|text| text.to_string());
        assert_eq!(area.number_of_characters(), 7, "an emoji is two units");
        assert_eq!(area.selected_text_range(), range(7, 0), "the caret is at the end");
        assert_eq!((area.insertion_point_line(), area.line_for_index(1), area.line_for_index(5)), (1, 0, 1));
        assert_eq!((area.range_for_line(0), area.range_for_line(1)), (range(0, 5), range(5, 2)));
        assert_eq!((area.range_for_line(2), area.range_for_line(-1)), (no_range(), no_range()));
        assert_eq!((area.range_for_index(1), area.range_for_index(2)), (range(1, 2), range(1, 2)));
        assert_eq!(read(area.string_for_range(range(1, 3))).as_deref(), Some("\u{1f600}c"));
        assert_eq!(read(area.string_for_range(range(5, 99))).as_deref(), Some("de"), "as far as there are letters");
        assert_eq!(area.visible_character_range(), range(0, 7));
        area.set_selected_text_range(range(1, 3));
        assert_eq!(area.selected_text_range(), range(1, 3));
        assert_eq!(read(area.selected_text()).as_deref(), Some("\u{1f600}c"));
        area.set_selected_text_range(no_range());
        assert_eq!(area.selected_text_range(), range(1, 3), "no range selects nothing");
        for name in OF_INPUTS {
            let selector = Sel::register(&CString::new(name).unwrap());
            assert_eq!((area.own_action(selector), button.own_action(selector)), (Some(true), Some(false)), "{name}");
        }
        assert_eq!((button.number_of_characters(), button.selected_text_range()), (0, no_range()));
        assert_eq!(button.selected_text(), None);
    }

    #[test]
    fn a_password_is_written_and_nothing_of_it_is_read() {
        let range = |location, length| NSRange { location, length };
        let view = seeded(prepared(div().child(text_input("s3cret").password().role(Role::TextField))));
        let input = top(&view)[0];
        for shown in [false, true] {
            view.act(|ui| {
                ui.focus(input);
                ui.set_input_selection(input, 0..3);
                ui.set_password_shown(input, shown);
            });
            let field = element(&view, input);
            assert_eq!(field.subrole_name().as_deref(), Some(role::password()));
            assert!(field.value().is_none() && field.selected_text().is_none());
            assert_eq!(field.string_for_range(range(0, 6)), None);
            assert_eq!((field.number_of_characters(), field.selected_text_range()), (0, no_range()));
            assert_eq!((field.visible_character_range(), field.range_for_index(1)), (no_range(), no_range()));
            assert_eq!(field.frame_for_range(range(0, 2)), CGRect::ZERO);
            for name in OF_INPUTS {
                let selector = Sel::register(&CString::new(name).unwrap());
                assert_eq!(field.own_action(selector), Some(name == "setAccessibilityValue:"), "{name}");
            }
        }
        element(&view, input).set_value(Some(NSString::from_text("other").as_object()));
        assert_eq!(view.read_ui(|ui| ui.input_text(input).map(str::to_string)).flatten().as_deref(), Some("other"));
    }

    #[test]
    fn a_caret_that_moved_posts_once_on_the_input_with_the_keyboard() {
        let mut ui = prepared(div().child(text_input("one two")).child(div().focusable().access_label("f")));
        let (input, other) = (ui.children(ui.root())[0], ui.children(ui.root())[1]);
        ui.focus(input);
        let view = asked(ui);
        let posted = |change: &dyn Fn(&mut Ui)| {
            // Not as an event, which would post it.
            change(&mut view.hold_state().as_mut().expect("the state").ui);
            view.moved_caret()
        };
        let (object, name) = posted(&|_| {}).expect("the first look finds the caret");
        assert!(std::ptr::eq(name, change::chosen()));
        assert_eq!(Retained::as_ptr(&object), Retained::as_ptr(&any(element(&view, input))));
        assert!(posted(&|_| {}).is_none());
        assert!(posted(&|ui| ui.set_input_selection(input, 0..3)).is_some());
        assert!(posted(&|ui| ui.focus(other)).is_none(), "no input has the keyboard");
    }

    #[test]
    fn a_removed_node_answers_nothing_and_its_actions_do_nothing() {
        let clicks = Rc::new(Cell::new(0));
        let c = clicks.clone();
        let mut ui = prepared(
            div().child(div().role(Role::Button).access_label("gone").on_click(move |_, _| c.set(c.get() + 1))),
        );
        let gone = ui.children(ui.root())[0];
        ui.remove(gone);
        let view = seeded(ui);
        let stale = element(&view, gone);
        assert!(stale.node().is_none());
        assert!(stale.role_name().is_none());
        assert!(stale.child_elements().is_none());
        assert_eq!(stale.own_action(selector!("accessibilityPerformPress")), Some(false));
        assert!(!stale.perform_press());
        assert_eq!(clicks.get(), 0);
    }

    #[test]
    fn an_element_without_a_window_has_a_zero_frame_and_the_view_answers_for_no_hit_and_no_focus() {
        let view = seeded(prepared(div().child(div().role(Role::Button).access_label("ok"))));
        let button = element(&view, top(&view)[0]);
        assert_eq!(button.frame().size.width, 0.);
        let hit = view.access_hit_test(CGPoint { x: 5., y: 5. });
        assert_eq!(Retained::as_ptr(&hit), Retained::as_ptr(&view.as_any()));
        let focused = view.access_focused();
        assert_eq!(Retained::as_ptr(&focused), Retained::as_ptr(&view.as_any()));
    }

    #[test]
    fn the_focused_element_is_the_focused_node_and_the_view_when_none_has_the_focus() {
        let mut ui = prepared(div().child(div().focusable().access_label("f")));
        let f = ui.children(ui.root())[0];
        ui.focus(f);
        let view = seeded(ui);
        let got = view.access_focused();
        let expected = any(element(&view, f));
        assert_eq!(Retained::as_ptr(&got), Retained::as_ptr(&expected));
        let plain = seeded(prepared(div().child(div().role(Role::Button).access_label("ok"))));
        let none = plain.access_focused();
        assert_eq!(Retained::as_ptr(&none), Retained::as_ptr(&plain.as_any()));
    }

    /// A view that has been asked once, so its changes are kept. Nothing is posted by these tests.
    fn asked(ui: Ui) -> Retained<OrganzaView> {
        let view = seeded(ui);
        view.state().access.borrow_mut().active = true;
        view
    }

    /// The tree of `view` as it is now, with `edit` applied to its nodes.
    fn edited(view: &OrganzaView, edit: impl FnOnce(&mut Vec<AccessNode>)) -> Snapshot {
        let mut nodes = view.read_ui(|ui| ui.access_tree()).expect("the state is free");
        edit(&mut nodes);
        Snapshot::new(nodes)
    }

    #[test]
    fn before_the_first_request_there_is_no_snapshot_and_no_list() {
        let view = blank();
        let next = Snapshot::new(prepared(div().child(div().role(Role::Button).access_label("ok"))).access_tree());
        assert!(view.pending(next).is_empty());
        assert!(view.state().access.borrow().snapshot.children(None).is_empty(), "nothing was kept");
    }

    #[test]
    fn a_message_that_comes_is_said_once() {
        let view = asked(prepared(div().child(div().role(Role::Status).access_label("Saved"))));
        assert!(view.words_to_say(&edited(&view, |_| {})).is_empty(), "it was there before");
        view.state().access.borrow_mut().snapshot = Snapshot::default();
        assert_eq!(view.words_to_say(&edited(&view, |_| {})), ["Saved"]);
    }

    #[test]
    fn a_changed_layout_posts_layout_changed_on_the_view() {
        let view = asked(prepared(
            div().child(div().role(Role::Button).access_label("a")).child(div().role(Role::Button).access_label("b")),
        ));
        let list = view.pending(edited(&view, |n| n.reverse()));
        assert_eq!(list.len(), 1);
        assert!(std::ptr::eq(list[0].1, change::layout()));
        assert_eq!(Retained::as_ptr(&list[0].0), Retained::as_ptr(&view.as_any()));
    }

    #[test]
    fn a_changed_label_posts_title_changed_on_the_element_the_children_give() {
        let view = asked(prepared(div().child(div().role(Role::Button).access_label("ok"))));
        let list = view.pending(edited(&view, |n| n[0].label = "saved".into()));
        assert_eq!(list.len(), 1);
        assert!(std::ptr::eq(list[0].1, change::title()));
        let children = view.access_children().expect("the top nodes");
        assert_eq!(Retained::as_ptr(&list[0].0), Retained::as_ptr(&children.object_at(0)));
    }

    #[test]
    fn a_changed_value_posts_value_changed_on_that_element() {
        let view = asked(prepared(div().child(
            div().role(Role::Slider).access_label("s").access_value(AccessValue::Number { now: 2., min: 0., max: 9. }),
        )));
        let list = view.pending(edited(&view, |n| n[0].value = AccessValue::Number { now: 3., min: 0., max: 9. }));
        assert_eq!(list.len(), 1);
        assert!(std::ptr::eq(list[0].1, change::value()));
        let children = view.access_children().expect("the top nodes");
        assert_eq!(Retained::as_ptr(&list[0].0), Retained::as_ptr(&children.object_at(0)));
    }

    #[test]
    fn a_moved_selection_posts_one_change_of_the_list() {
        let item = || div().role(Role::ListItem).access_label("item");
        let view = asked(prepared(div().child(div().role(Role::List).child(item()).child(item()))));
        let list = view.pending(edited(&view, |n| {
            n[1].selected = true;
            n[2].selected = true;
        }));
        assert_eq!(list.len(), 1);
        assert!(std::ptr::eq(list[0].1, change::selected_children()));
        let children = view.access_children().expect("the top nodes");
        assert_eq!(Retained::as_ptr(&list[0].0), Retained::as_ptr(&children.object_at(0)));
    }

    #[test]
    fn a_moved_focus_posts_focused_element_changed_on_the_new_node() {
        let view = asked(prepared(div().child(div().focusable().access_label("f"))));
        let list = view.pending(edited(&view, |n| n[0].focused = true));
        assert_eq!(list.len(), 1);
        assert!(std::ptr::eq(list[0].1, change::focus()));
        let children = view.access_children().expect("the top nodes");
        assert_eq!(Retained::as_ptr(&list[0].0), Retained::as_ptr(&children.object_at(0)));
    }

    #[test]
    fn a_gone_node_with_an_element_posts_destroyed_and_leaves_the_cache() {
        let view = asked(prepared(
            div().child(div().role(Role::Button).access_label("a")).child(div().role(Role::Button).access_label("b")),
        ));
        let b = top(&view)[1];
        let element = any(element(&view, b));
        let list = view.pending(edited(&view, |n| {
            n.remove(1);
        }));
        assert_eq!(list.len(), 2, "the node goes, and the layout changes");
        assert!(std::ptr::eq(list[0].1, change::destroyed()));
        assert_eq!(Retained::as_ptr(&list[0].0), Retained::as_ptr(&element));
        assert!(std::ptr::eq(list[1].1, change::layout()));
        assert!(!view.state().access.borrow().elements.contains_key(&b), "the element left the cache");
    }

    #[test]
    fn a_gone_node_that_never_had_an_element_makes_none_and_posts_nothing_for_it() {
        let view = asked(prepared(
            div().child(div().role(Role::Button).access_label("a")).child(div().role(Role::Button).access_label("b")),
        ));
        assert!(view.state().access.borrow().elements.is_empty());
        let list = view.pending(edited(&view, |n| {
            n.remove(1);
        }));
        assert_eq!(list.len(), 1, "only the layout changes");
        assert!(std::ptr::eq(list[0].1, change::layout()));
        assert!(view.state().access.borrow().elements.is_empty(), "no element was made to say goodbye");
    }

    #[test]
    fn a_request_while_the_state_is_borrowed_answers_from_the_last_snapshot() {
        let view = seeded(prepared(div().child(div().role(Role::Button).access_label("ok"))));
        let _busy = view.hold_state();
        let children = view.access_children();
        assert!(
            children.is_some_and(|c| c.len() == 1),
            "nothing new was read: the last snapshot, seeded before the borrow, still answers"
        );
    }
}
