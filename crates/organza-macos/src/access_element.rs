//! The AppKit side of the access tree: one `NSAccessibilityElement` for each
//! listed node, the view's answers to the system, and the posting of changes.

use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, Bool, Sel};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibilityButtonRole, NSAccessibilityCheckBoxRole, NSAccessibilityDialogSubrole, NSAccessibilityElement,
    NSAccessibilityFocusedUIElementChangedNotification, NSAccessibilityGroupRole, NSAccessibilityHeadingRole,
    NSAccessibilityImageRole, NSAccessibilityLayoutChangedNotification, NSAccessibilityLinkRole,
    NSAccessibilityMenuItemRole, NSAccessibilityMenuRole, NSAccessibilityNotificationName,
    NSAccessibilityPopUpButtonRole, NSAccessibilityPostNotification, NSAccessibilityRole,
    NSAccessibilityRoleDescription, NSAccessibilitySliderRole, NSAccessibilityStaticTextRole, NSAccessibilitySubrole,
    NSAccessibilitySwitchSubrole, NSAccessibilityTextAreaRole, NSAccessibilityTextFieldRole,
    NSAccessibilityTitleChangedNotification, NSAccessibilityUIElementDestroyedNotification,
    NSAccessibilityUnignoredAncestor, NSAccessibilityValueChangedNotification,
};
use objc2_foundation::{NSArray, NSNumber, NSPoint, NSRect, NSSize, NSString};
use organza::{AccessNode, AccessValue, NodeId, Role};
use rustc_hash::FxHashMap;

use crate::access::{Change, Snapshot, changes};
use crate::view::OrganzaView;

/// What the view keeps for the system: whether the system has asked yet, the
/// snapshot of the tree it last took, and the element of each node it made.
#[derive(Default)]
pub(crate) struct Bridge {
    active: bool,
    snapshot: Snapshot,
    elements: FxHashMap<NodeId, Retained<OrganzaAccessElement>>,
}

/// The node an element stands for, and the view it answers through.
pub(crate) struct ElementIvars {
    id: NodeId,
    view: Weak<OrganzaView>,
}

define_class!(
    #[unsafe(super(NSAccessibilityElement))]
    #[name = "OrganzaAccessElement"]
    #[ivars = ElementIvars]
    pub(crate) struct OrganzaAccessElement;

    impl OrganzaAccessElement {
        #[unsafe(method(accessibilityRole))]
        fn role(&self) -> *mut NSString {
            autorelease(self.role_name())
        }

        #[unsafe(method(accessibilitySubrole))]
        fn subrole(&self) -> *mut NSString {
            autorelease(self.subrole_name())
        }

        #[unsafe(method(accessibilityRoleDescription))]
        fn role_description(&self) -> *mut NSString {
            autorelease(self.node().and_then(|n| {
                let (role, subrole) = ax_role(n.role);
                NSAccessibilityRoleDescription(role, subrole)
            }))
        }

        #[unsafe(method(accessibilityLabel))]
        fn label(&self) -> *mut NSString {
            autorelease(self.node().and_then(|n| (!n.label.is_empty() && n.role != Role::Text).then(|| NSString::from_str(&n.label))))
        }

        #[unsafe(method(accessibilityValue))]
        fn value(&self) -> *mut AnyObject {
            autorelease(self.node().and_then(|n| ax_value(&n)))
        }

        #[unsafe(method(accessibilityMinValue))]
        fn min_value(&self) -> *mut AnyObject {
            autorelease(self.node().and_then(|n| match n.value {
                AccessValue::Number { min, .. } => Some(number(min)),
                _ => None,
            }))
        }

        #[unsafe(method(accessibilityMaxValue))]
        fn max_value(&self) -> *mut AnyObject {
            autorelease(self.node().and_then(|n| match n.value {
                AccessValue::Number { max, .. } => Some(number(max)),
                _ => None,
            }))
        }

        #[unsafe(method(accessibilityHelp))]
        fn help(&self) -> *mut NSString {
            autorelease(self.node().and_then(|n| (!n.help.is_empty()).then(|| NSString::from_str(&n.help))))
        }

        #[unsafe(method(isAccessibilityEnabled))]
        fn enabled(&self) -> bool {
            true
        }

        #[unsafe(method(isAccessibilityFocused))]
        fn focused(&self) -> bool {
            self.node().is_some_and(|n| n.focused)
        }

        #[unsafe(method(isAccessibilityModal))]
        fn modal(&self) -> bool {
            self.node().is_some_and(|n| n.role == Role::Dialog)
        }

        #[unsafe(method(accessibilityChildren))]
        fn children(&self) -> *mut NSArray {
            autorelease(self.child_elements())
        }

        #[unsafe(method(accessibilityParent))]
        fn parent(&self) -> *mut AnyObject {
            autorelease(self.parent_object())
        }

        #[unsafe(method(accessibilityWindow))]
        fn window(&self) -> *mut AnyObject {
            autorelease(self.view().and_then(|v| v.window()).map(any))
        }

        #[unsafe(method(accessibilityTopLevelUIElement))]
        fn top_level(&self) -> *mut AnyObject {
            autorelease(self.view().and_then(|v| v.window()).map(any))
        }

        #[unsafe(method(accessibilityFrame))]
        fn frame(&self) -> NSRect {
            match (self.view(), self.node()) {
                (Some(view), Some(node)) => view.screen_rect(node.bounds),
                _ => NSRect::ZERO,
            }
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn perform_press(&self) -> bool {
            self.act_on(|ui, id| ui.access_press(id))
        }

        #[unsafe(method(accessibilityPerformIncrement))]
        fn perform_increment(&self) -> bool {
            self.act_on(|ui, id| ui.access_adjust(id, true))
        }

        #[unsafe(method(accessibilityPerformDecrement))]
        fn perform_decrement(&self) -> bool {
            self.act_on(|ui, id| ui.access_adjust(id, false))
        }

        #[unsafe(method(setAccessibilityFocused:))]
        fn set_focused(&self, focused: bool) {
            if focused {
                self.act_on(|ui, id| {
                    ui.focus_visible(id);
                    true
                });
            }
        }

        #[unsafe(method(setAccessibilityValue:))]
        unsafe fn set_value(&self, value: Option<&AnyObject>) {
            let Some(text) = value.and_then(|v| v.downcast_ref::<NSString>()).map(|s| s.to_string()) else { return };
            self.act_on(|ui, id| ui.access_set_text(id, &text));
        }

        #[unsafe(method(isAccessibilitySelectorAllowed:))]
        fn selector_allowed(&self, selector: Sel) -> bool {
            match self.own_action(selector) {
                Some(allowed) => allowed,
                None => {
                    let answer: Bool = unsafe { msg_send![super(self), isAccessibilitySelectorAllowed: selector] };
                    answer.as_bool()
                }
            }
        }
    }
);

impl OrganzaAccessElement {
    /// Whether the node offers the action `selector`, for the actions this
    /// element answers. None for any other selector.
    fn own_action(&self, selector: Sel) -> Option<bool> {
        let name = selector.name().to_str().ok()?;
        if !matches!(
            name,
            "accessibilityPerformPress"
                | "accessibilityPerformIncrement"
                | "accessibilityPerformDecrement"
                | "setAccessibilityFocused:"
                | "setAccessibilityValue:"
        ) {
            return None;
        }
        let Some(node) = self.node() else { return Some(false) };
        Some(match name {
            "accessibilityPerformPress" => node.can_press,
            "accessibilityPerformIncrement" | "accessibilityPerformDecrement" => node.can_adjust,
            "setAccessibilityFocused:" => node.focusable,
            _ => matches!(node.role, Role::TextField | Role::TextArea),
        })
    }
}

impl OrganzaAccessElement {
    /// An element for the node `id`, answering through `view`.
    fn new(id: NodeId, view: &OrganzaView) -> Retained<Self> {
        let this = Self::alloc().set_ivars(ElementIvars { id, view: Weak::new(view) });
        unsafe { msg_send![super(this), init] }
    }

    /// The node this element stands for, as the view's snapshot has it now.
    fn node(&self) -> Option<AccessNode> {
        self.view()?.snapshot_node(self.ivars().id)
    }

    fn view(&self) -> Option<Retained<OrganzaView>> {
        self.ivars().view.load()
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
        Some(view.elements_of(view.snapshot_children(Some(self.ivars().id))))
    }

    /// The parent element, or for a top node the unignored ancestor of the view.
    fn parent_object(&self) -> Option<Retained<AnyObject>> {
        let view = self.view()?;
        match self.node()?.parent {
            Some(id) => Some(any(view.element_for(id))),
            None => unsafe { NSAccessibilityUnignoredAncestor(&view) },
        }
    }

    /// Runs `act` on the node in the Ui, as an event does. False when the node
    /// is gone or the state is busy.
    fn act_on(&self, act: impl FnOnce(&mut organza::Ui, NodeId) -> bool) -> bool {
        let Some(view) = self.view() else { return false };
        let id = self.ivars().id;
        let mut done = false;
        view.act(|ui| done = act(ui, id));
        done
    }
}

/// The autoreleased pointer AppKit expects from a method that returns an
/// object, or nil.
pub(crate) fn autorelease<T: objc2::Message>(object: Option<Retained<T>>) -> *mut T {
    object.map_or(std::ptr::null_mut(), Retained::autorelease_return)
}

/// The system's role and subrole for a node's role.
fn ax_role(role: Role) -> (&'static NSAccessibilityRole, Option<&'static NSAccessibilitySubrole>) {
    // SAFETY: the system's role and subrole constants live for the whole process.
    unsafe {
        match role {
            Role::Group => (NSAccessibilityGroupRole, None),
            Role::Button => (NSAccessibilityButtonRole, None),
            Role::CheckBox => (NSAccessibilityCheckBoxRole, None),
            Role::Switch => (NSAccessibilityCheckBoxRole, Some(NSAccessibilitySwitchSubrole)),
            Role::Slider => (NSAccessibilitySliderRole, None),
            Role::PopUpButton => (NSAccessibilityPopUpButtonRole, None),
            Role::Menu => (NSAccessibilityMenuRole, None),
            Role::MenuItem => (NSAccessibilityMenuItemRole, None),
            Role::Dialog => (NSAccessibilityGroupRole, Some(NSAccessibilityDialogSubrole)),
            Role::Image => (NSAccessibilityImageRole, None),
            Role::Text => (NSAccessibilityStaticTextRole, None),
            Role::Heading => (NSAccessibilityHeadingRole, None),
            Role::Link => (NSAccessibilityLinkRole, None),
            Role::TextField => (NSAccessibilityTextFieldRole, None),
            Role::TextArea => (NSAccessibilityTextAreaRole, None),
        }
    }
}

/// The value the system reads: a text's label, a toggle as 1 or 0, a number
/// as its current value, a text as itself, and nothing otherwise.
fn ax_value(node: &AccessNode) -> Option<Retained<AnyObject>> {
    if node.role == Role::Text {
        return Some(any(NSString::from_str(&node.label)));
    }
    match &node.value {
        AccessValue::None => None,
        AccessValue::Toggled(on) => Some(number(if *on { 1. } else { 0. })),
        AccessValue::Number { now, .. } => Some(number(*now)),
        AccessValue::Text(text) => Some(any(NSString::from_str(text))),
    }
}

fn number(value: f32) -> Retained<AnyObject> {
    any(NSNumber::numberWithFloat(value))
}

/// The same object seen as its superclass, which every value the system reads is.
fn any<T: objc2::Message>(object: Retained<T>) -> Retained<AnyObject> {
    unsafe { Retained::cast_unchecked(object) }
}

impl OrganzaView {
    /// Makes the first snapshot the first time the system asks. Nothing is posted for it.
    fn activate(&self) {
        let mut bridge = self.ivars().access.borrow_mut();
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
        if !self.ivars().access.borrow().active {
            return;
        }
        let Some(next) = self.read_ui(|ui| Snapshot::new(ui.access_tree())) else { return };
        for (object, name) in self.pending(next) {
            post_on(&object, name);
        }
    }

    /// The notifications for the changes from the last snapshot to `next`, each
    /// with the object it is posted on, and `next` becomes the last snapshot.
    /// Before the first request this is empty and nothing is kept. A node that
    /// goes leaves the cache, and only a node that had an element posts for it.
    pub(crate) fn pending(
        &self,
        next: Snapshot,
    ) -> Vec<(Retained<AnyObject>, &'static NSAccessibilityNotificationName)> {
        let delta = {
            let mut bridge = self.ivars().access.borrow_mut();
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
    fn notification(&self, change: Change) -> Option<(Retained<AnyObject>, &'static NSAccessibilityNotificationName)> {
        match change {
            Change::Layout => Some((self.as_any(), unsafe { NSAccessibilityLayoutChangedNotification })),
            Change::Gone(id) => {
                let element = self.ivars().access.borrow_mut().elements.remove(&id)?;
                Some((any(element), unsafe { NSAccessibilityUIElementDestroyedNotification }))
            }
            Change::Label(id) => Some((any(self.element_for(id)), unsafe { NSAccessibilityTitleChangedNotification })),
            Change::Value(id) => Some((any(self.element_for(id)), unsafe { NSAccessibilityValueChangedNotification })),
            Change::Focus(id) => {
                Some((any(self.element_for(id)), unsafe { NSAccessibilityFocusedUIElementChangedNotification }))
            }
        }
    }

    /// The element of `id`, made on first use and then kept as long as the node is listed.
    fn element_for(&self, id: NodeId) -> Retained<OrganzaAccessElement> {
        if let Some(element) = self.ivars().access.borrow().elements.get(&id) {
            return element.clone();
        }
        let element = OrganzaAccessElement::new(id, self);
        self.ivars().access.borrow_mut().elements.insert(id, element.clone());
        element
    }

    /// The elements of `ids`, in order.
    fn elements_of(&self, ids: Vec<NodeId>) -> Retained<NSArray> {
        let elements: Vec<Retained<AnyObject>> = ids.into_iter().map(|id| any(self.element_for(id))).collect();
        NSArray::from_retained_slice(&elements)
    }

    fn snapshot_children(&self, parent: Option<NodeId>) -> Vec<NodeId> {
        self.ivars().access.borrow().snapshot.children(parent)
    }

    fn snapshot_node(&self, id: NodeId) -> Option<AccessNode> {
        self.ivars().access.borrow().snapshot.node(id).cloned()
    }

    /// The screen rectangle of a node's bounds, in view coordinates. Zero without a window.
    fn screen_rect(&self, bounds: organza::Rect) -> NSRect {
        let Some(window) = self.window() else { return NSRect::ZERO };
        let in_view =
            NSRect::new(NSPoint::new(bounds.x as f64, bounds.y as f64), NSSize::new(bounds.w as f64, bounds.h as f64));
        let in_window = self.convertRect_toView(in_view, None);
        window.convertRectToScreen(in_window)
    }

    /// The system's first request: a snapshot is made, and the answer is the top nodes.
    pub(crate) fn access_children(&self) -> Option<Retained<NSArray>> {
        self.activate();
        Some(self.elements_of(self.snapshot_children(None)))
    }

    /// The element under a screen point, or the view when there is none.
    pub(crate) fn access_hit_test(&self, screen: NSPoint) -> Retained<AnyObject> {
        self.activate();
        let Some(window) = self.window() else { return self.as_any() };
        let in_window = window.convertPointFromScreen(screen);
        let local = self.convertPoint_fromView(in_window, None);
        let point = organza::point(local.x as f32, local.y as f32);
        match self.read_ui(|ui| ui.access_at(point)).flatten() {
            Some(id) => any(self.element_for(id)),
            None => self.as_any(),
        }
    }

    /// The focused element, or the view when none has the focus.
    pub(crate) fn access_focused(&self) -> Retained<AnyObject> {
        self.activate();
        let focused = self.ivars().access.borrow().snapshot.focused();
        match focused {
            Some(id) => any(self.element_for(id)),
            None => self.as_any(),
        }
    }

    /// The view as an object: its own retained reference.
    fn as_any(&self) -> Retained<AnyObject> {
        let view: Retained<OrganzaView> = Retained::from(self);
        any(view)
    }
}

/// Posts a notification on an object, as AppKit wants it.
fn post_on(object: &AnyObject, name: &NSAccessibilityNotificationName) {
    unsafe { NSAccessibilityPostNotification(object, name) };
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use objc2::runtime::Bool;
    use objc2::sel;
    use objc2_foundation::{MainThreadMarker, NSNumber, NSPoint, NSSize};
    use objc2_quartz_core::CAMetalLayer;
    use organza::text::FakeText;
    use organza::{Key, Role, Ui, div, size, text_input};

    use super::*;
    use crate::renderer::Renderer;
    use crate::view::State;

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
        OrganzaView::new(main_thread(), NSRect::new(NSPoint::new(0., 0.), NSSize::new(800., 600.)))
    }

    fn seeded(ui: Ui) -> Retained<OrganzaView> {
        let view = blank();
        let renderer = Renderer::new().expect("a Metal device");
        view.install(State::new(ui, Box::new(Idle), renderer, CAMetalLayer::new(), Vec::new()));
        let snapshot = view.read_ui(|ui| Snapshot::new(ui.access_tree())).expect("the state is free");
        view.ivars().access.borrow_mut().snapshot = snapshot;
        view
    }

    fn element(view: &OrganzaView, id: NodeId) -> Retained<OrganzaAccessElement> {
        view.element_for(id)
    }

    /// The object a method returned as an autoreleased pointer, or None for nil.
    fn read<T>(ptr: *mut T) -> Option<Retained<AnyObject>> {
        unsafe { Retained::retain_autoreleased(ptr.cast()) }
    }

    fn top(view: &OrganzaView) -> Vec<NodeId> {
        view.ivars().access.borrow().snapshot.children(None)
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
        assert!(
            std::ptr::eq(&*first.objectAtIndex(0), &*again.objectAtIndex(0)),
            "the same object while the node is listed"
        );
        assert!(view.ivars().access.borrow().active);
    }

    #[test]
    fn a_switch_is_a_checkbox_with_the_switch_subrole_and_a_dialog_a_group() {
        let view = seeded(prepared(
            div().child(div().role(Role::Switch).access_label("s")).child(div().role(Role::Dialog).access_label("d")),
        ));
        let (s, d) = (element(&view, top(&view)[0]), element(&view, top(&view)[1]));
        assert_eq!(s.role_name().as_deref(), Some(unsafe { NSAccessibilityCheckBoxRole }));
        assert_eq!(s.subrole_name().as_deref(), Some(unsafe { NSAccessibilitySwitchSubrole }));
        assert_eq!(d.role_name().as_deref(), Some(unsafe { NSAccessibilityGroupRole }));
        assert_eq!(d.subrole_name().as_deref(), Some(unsafe { NSAccessibilityDialogSubrole }));
        assert!(d.modal(sel!(isAccessibilityModal)).as_bool());
        assert!(!s.modal(sel!(isAccessibilityModal)).as_bool());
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
        assert!(read(text.label(sel!(accessibilityLabel))).is_none(), "label is nil for a text");
        assert_eq!(
            read(text.value(sel!(accessibilityValue)))
                .and_then(|v| v.downcast::<NSString>().ok())
                .map(|s| s.to_string()),
            Some("hello".to_string())
        );
        assert_eq!(node.role, Role::Text);
        assert_eq!(text.role_name().as_deref(), Some(unsafe { NSAccessibilityStaticTextRole }));
        let button = element(&view, top(&view)[1]);
        assert_eq!(button.role_name().as_deref(), Some(unsafe { NSAccessibilityButtonRole }));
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
        let number =
            |v: Option<Retained<AnyObject>>| v.and_then(|v| v.downcast_ref::<NSNumber>().map(|n| n.floatValue()));
        assert_eq!(number(read(check.value(sel!(accessibilityValue)))), Some(1.));
        assert_eq!(number(read(slider.value(sel!(accessibilityValue)))), Some(2.5));
        assert_eq!(number(read(slider.min_value(sel!(accessibilityMinValue)))), Some(0.));
        assert_eq!(number(read(slider.max_value(sel!(accessibilityMaxValue)))), Some(10.));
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
        assert_eq!(button.own_action(sel!(accessibilityPerformPress)), Some(true));
        assert_eq!(group.own_action(sel!(accessibilityPerformPress)), Some(false));
        assert_eq!(button.own_action(sel!(description)), None, "another selector is the superclass's to answer");
        assert!(button.perform_press(sel!(accessibilityPerformPress)).as_bool());
        assert_eq!(clicks.get(), 1);
        assert!(!group.perform_press(sel!(accessibilityPerformPress)).as_bool());
        assert_eq!(clicks.get(), 1);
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
        assert_eq!(slider.own_action(sel!(accessibilityPerformIncrement)), Some(true));
        assert!(slider.perform_increment(sel!(accessibilityPerformIncrement)).as_bool());
        assert!(slider.perform_decrement(sel!(accessibilityPerformDecrement)).as_bool());
        assert_eq!(*keys.borrow(), vec!["right".to_string(), "left".to_string()]);
    }

    #[test]
    fn a_focusable_node_takes_the_focus_and_a_text_field_takes_a_string_value() {
        let view = seeded(prepared(
            div().child(div().focusable().access_label("f")).child(text_input("").placeholder("name")),
        ));
        let (f, field) = (element(&view, top(&view)[0]), element(&view, top(&view)[1]));
        assert_eq!(f.own_action(sel!(setAccessibilityFocused:)), Some(true));
        f.set_focused(sel!(setAccessibilityFocused:), Bool::YES);
        assert_eq!(view.read_ui(|ui| ui.focused()).flatten(), Some(top(&view)[0]));
        assert_eq!(field.own_action(sel!(setAccessibilityValue:)), Some(true));
        let text = NSString::from_str("Ada");
        unsafe { field.set_value(sel!(setAccessibilityValue:), Some(&text)) };
        assert_eq!(
            view.read_ui(|ui| ui.input_text(top(&view)[1]).map(str::to_string)).flatten(),
            Some("Ada".to_string())
        );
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
        assert_eq!(stale.own_action(sel!(accessibilityPerformPress)), Some(false));
        assert!(!stale.perform_press(sel!(accessibilityPerformPress)).as_bool());
        assert_eq!(clicks.get(), 0);
    }

    #[test]
    fn an_element_without_a_window_has_a_zero_frame_and_the_view_answers_for_no_hit_and_no_focus() {
        let view = seeded(prepared(div().child(div().role(Role::Button).access_label("ok"))));
        let button = element(&view, top(&view)[0]);
        assert_eq!(button.frame(sel!(accessibilityFrame)).size.width, 0.);
        let hit = view.access_hit_test(NSPoint::new(5., 5.));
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
        view.ivars().access.borrow_mut().active = true;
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
        assert!(view.ivars().access.borrow().snapshot.children(None).is_empty(), "nothing was kept");
    }

    #[test]
    fn a_changed_layout_posts_layout_changed_on_the_view() {
        let view = asked(prepared(
            div().child(div().role(Role::Button).access_label("a")).child(div().role(Role::Button).access_label("b")),
        ));
        let list = view.pending(edited(&view, |n| n.reverse()));
        assert_eq!(list.len(), 1);
        assert!(std::ptr::eq(list[0].1, unsafe { NSAccessibilityLayoutChangedNotification }));
        assert_eq!(Retained::as_ptr(&list[0].0), Retained::as_ptr(&view.as_any()));
    }

    #[test]
    fn a_changed_label_posts_title_changed_on_the_element_the_children_give() {
        let view = asked(prepared(div().child(div().role(Role::Button).access_label("ok"))));
        let list = view.pending(edited(&view, |n| n[0].label = "saved".into()));
        assert_eq!(list.len(), 1);
        assert!(std::ptr::eq(list[0].1, unsafe { NSAccessibilityTitleChangedNotification }));
        let children = view.access_children().expect("the top nodes");
        assert_eq!(Retained::as_ptr(&list[0].0), Retained::as_ptr(&children.objectAtIndex(0)));
    }

    #[test]
    fn a_changed_value_posts_value_changed_on_that_element() {
        let view = asked(prepared(div().child(
            div().role(Role::Slider).access_label("s").access_value(AccessValue::Number { now: 2., min: 0., max: 9. }),
        )));
        let list = view.pending(edited(&view, |n| n[0].value = AccessValue::Number { now: 3., min: 0., max: 9. }));
        assert_eq!(list.len(), 1);
        assert!(std::ptr::eq(list[0].1, unsafe { NSAccessibilityValueChangedNotification }));
        let children = view.access_children().expect("the top nodes");
        assert_eq!(Retained::as_ptr(&list[0].0), Retained::as_ptr(&children.objectAtIndex(0)));
    }

    #[test]
    fn a_moved_focus_posts_focused_element_changed_on_the_new_node() {
        let view = asked(prepared(div().child(div().focusable().access_label("f"))));
        let list = view.pending(edited(&view, |n| n[0].focused = true));
        assert_eq!(list.len(), 1);
        assert!(std::ptr::eq(list[0].1, unsafe { NSAccessibilityFocusedUIElementChangedNotification }));
        let children = view.access_children().expect("the top nodes");
        assert_eq!(Retained::as_ptr(&list[0].0), Retained::as_ptr(&children.objectAtIndex(0)));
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
        assert!(std::ptr::eq(list[0].1, unsafe { NSAccessibilityUIElementDestroyedNotification }));
        assert_eq!(Retained::as_ptr(&list[0].0), Retained::as_ptr(&element));
        assert!(std::ptr::eq(list[1].1, unsafe { NSAccessibilityLayoutChangedNotification }));
        assert!(!view.ivars().access.borrow().elements.contains_key(&b), "the element left the cache");
    }

    #[test]
    fn a_gone_node_that_never_had_an_element_makes_none_and_posts_nothing_for_it() {
        let view = asked(prepared(
            div().child(div().role(Role::Button).access_label("a")).child(div().role(Role::Button).access_label("b")),
        ));
        assert!(view.ivars().access.borrow().elements.is_empty());
        let list = view.pending(edited(&view, |n| {
            n.remove(1);
        }));
        assert_eq!(list.len(), 1, "only the layout changes");
        assert!(std::ptr::eq(list[0].1, unsafe { NSAccessibilityLayoutChangedNotification }));
        assert!(view.ivars().access.borrow().elements.is_empty(), "no element was made to say goodbye");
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
