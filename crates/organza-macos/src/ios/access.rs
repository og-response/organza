//! What VoiceOver finds of the page: an element for each node that it reads, one after the other. Nothing is made
//! before the system asks for them.
//!
//! VoiceOver reads no element that is inside of another one. So the elements are a list in the order of the page, and
//! a box is one of them only when it has something to say or to do itself.

use std::cell::RefCell;

use organza::hash::FastMap;
use organza::{AccessNode, AccessValue, NodeId, Point, Role};
use organza_shell::access::{Change, Snapshot, Wish, changes, grant, said};

use super::{OrganzaPage, follow, with};
use crate::sys::foundation::{NSArray, NSString};
use crate::sys::geometry::CGRect;
use crate::sys::runtime::ObjectType;
use crate::sys::subclass::Subclass;
use crate::sys::uikit::{self, Traits, UIAccessibilityElement};
use crate::sys::{Object, Retained, messages, subclass};

thread_local! {
    static FOUND: RefCell<Found> = RefCell::default();
}

/// What the system has of the page.
#[derive(Default)]
struct Found {
    /// Whether it asked for something yet.
    is_asked: bool,
    snapshot: Snapshot,
    elements: FastMap<NodeId, Retained<OrganzaElement>>,
    /// The node that VoiceOver came to while it was scrolled away. It is told again where that is.
    sought: Option<NodeId>,
}

subclass! {
    /// What VoiceOver reads of one node.
    pub(crate) struct OrganzaElement: UIAccessibilityElement, state: NodeId, protocols: [];
    const ELEMENT_METHODS;

    override "accessibilityLabel" fn label(&self) -> Option<Retained<NSString>> {
        self.node().and_then(|node| words(&node.label))
    }

    override "accessibilityValue" fn value(&self) -> Option<Retained<NSString>> {
        self.node().and_then(|node| words(&value_of(&node)))
    }

    override "accessibilityHint" fn hint(&self) -> Option<Retained<NSString>> {
        self.node().and_then(|node| words(&node.help))
    }

    override "accessibilityTraits" fn traits(&self) -> usize {
        self.node().map_or(0, |node| traits_of(&node, uikit::traits()))
    }

    override "accessibilityFrame" fn frame(&self) -> CGRect {
        let id = *self.state();
        let place = with(|live| {
            let ui = live.shell.ui();
            // A finger that looks for something does not find what is scrolled away, and a swipe still goes there.
            let away = |ui: &organza::Ui| ui.drawn_bounds(id).map(|b| organza::Rect { w: 0.5, h: 0.5, ..b });
            Some((ui.seen_bounds(id).or_else(|| away(ui))?, live.screen.clone()?.view))
        });
        let Some(Some((b, view))) = place else { return CGRect::ZERO };
        uikit::on_screen(CGRect::new(b.x.into(), b.y.into(), b.w.into(), b.h.into()), &view)
    }

    override "accessibilityActivate" fn activate(&self) -> bool {
        self.wants(Wish::Press)
    }

    override "accessibilityIncrement" fn increment(&self) {
        self.wants(Wish::Step { up: true });
    }

    override "accessibilityDecrement" fn decrement(&self) {
        self.wants(Wish::Step { up: false });
    }

    override "accessibilityScroll:" fn scroll(&self, direction: isize) -> bool {
        let Some(way) = way_of(direction) else { return false };
        let moved = self.wants(Wish::Page(way));
        if moved {
            uikit::tell_page_scrolled();
        }
        moved
    }

    override "accessibilityElementDidBecomeFocused" fn did_become_focused(&self) {
        let id = *self.state();
        if with(|live| live.shell.ui().seen_bounds(id).is_none()) == Some(true) && self.wants(Wish::Show) {
            FOUND.with_borrow_mut(|found| found.sought = Some(id));
        }
    }
}

messages! {
    const ELEMENT_SENT;

    impl OrganzaElement {
        /// An element that belongs to `container`, which it does not retain.
        super_init within(container: &Object) -> Retained<OrganzaElement> = "initWithAccessibilityContainer:";
    }
}

impl OrganzaElement {
    /// The node of this element, as the system knows it.
    fn node(&self) -> Option<AccessNode> {
        FOUND.with_borrow(|found| found.snapshot.node(*self.state()).cloned())
    }

    /// Does what VoiceOver wants of the node. Whether the page did.
    fn wants(&self, wish: Wish) -> bool {
        let (id, mut done) = (*self.state(), false);
        with(|live| live.shell.run_job(|ui| done = grant(ui, id, wish)));
        follow();
        done
    }
}

/// The elements of the page, in the order in which they are read. The first time the system asks, it is told of every
/// change from then on.
pub(super) fn elements(view: &OrganzaPage) -> Retained<NSArray> {
    let is_first = FOUND.with_borrow_mut(|found| !std::mem::replace(&mut found.is_asked, true));
    if is_first && let Some(now) = look() {
        FOUND.with_borrow_mut(|found| found.snapshot = now);
    }
    let ids: Vec<NodeId> = FOUND.with_borrow(|found| {
        let nodes = found.snapshot.nodes().iter();
        nodes.filter(|node| is_read(node, !found.snapshot.children(Some(node.id)).is_empty())).map(|n| n.id).collect()
    });
    let elements: Vec<Retained<Object>> = ids.into_iter().map(|id| element(id, view).into_object()).collect();
    NSArray::from_retained(&elements)
}

/// Tells the system what changed since the last time, once it has asked for the page.
pub(super) fn tell(view: &OrganzaPage) {
    if !FOUND.with_borrow(|found| found.is_asked) {
        return;
    }
    let Some(now) = look() else { return };
    let (words, delta, sought) = FOUND.with_borrow_mut(|found| {
        let words: Vec<String> = said(&found.snapshot, &now).map(|node| node.label.clone()).collect();
        let delta = changes(&found.snapshot, &now);
        found.snapshot = now;
        (words, delta, found.sought.take())
    });
    let is_dialog =
        |id: NodeId| FOUND.with_borrow(|found| found.snapshot.node(id).map(|n| n.role)) == Some(Role::Dialog);
    let (mut moved, mut came, mut opened) = (false, sought, false);
    for change in delta {
        match change {
            Change::Gone(id) => _ = FOUND.with_borrow_mut(|found| found.elements.remove(&id)),
            Change::Layout => moved = true,
            Change::Focus(id) => {
                came = Some(id);
                opened |= is_dialog(id);
            }
            // It is read when VoiceOver comes to it, or has just changed it.
            Change::Label(_) | Change::Value(_) | Change::Selection(_) => {}
        }
    }
    if moved || came.is_some() {
        let to = came.map(|id| element(id, view));
        uikit::tell_changed(to.as_deref().map(|element| element.as_object()), opened);
    }
    if !words.is_empty() {
        uikit::say(&NSString::from_text(&words.join("\n")));
    }
}

fn look() -> Option<Snapshot> {
    with(|live| Snapshot::new(live.shell.ui().access_tree()))
}

/// The element of a node, made the first time and kept as long as the node is there.
fn element(id: NodeId, view: &OrganzaPage) -> Retained<OrganzaElement> {
    if let Some(known) = FOUND.with_borrow(|found| found.elements.get(&id).cloned()) {
        return known;
    }
    let made = OrganzaElement::within(id, view.as_object());
    FOUND.with_borrow_mut(|found| found.elements.insert(id, made.clone()));
    made
}

/// Whether VoiceOver stops at the node. One that `holds` others is only their box, unless it can be pressed.
fn is_read(node: &AccessNode, holds: bool) -> bool {
    let has_words = !node.label.is_empty();
    if holds {
        return has_words && node.can_press;
    }
    has_words || node.can_press || node.can_adjust || node.focusable || node.value != AccessValue::None
}

/// The words for the value of a node. The system has its own for 1 and 0 of what is on or off.
fn value_of(node: &AccessNode) -> String {
    match &node.value {
        AccessValue::Toggled(on) if is_toggle(node.role) => if *on { "1" } else { "0" }.into(),
        AccessValue::None | AccessValue::Toggled(_) => String::new(),
        AccessValue::Number { now, min, max } if (*min, *max) == (0., 1.) => format!("{}%", (now * 100.).round()),
        AccessValue::Number { now, .. } => ((now * 100.).round() / 100.).to_string(),
        AccessValue::Text(text) => text.clone(),
    }
}

/// Whether the node is on or off, and not the chosen one of several.
fn is_toggle(role: Role) -> bool {
    matches!(role, Role::CheckBox | Role::Switch)
}

/// What the node is, in the bits of the system.
fn traits_of(node: &AccessNode, traits: Traits) -> usize {
    let is_on = node.value == AccessValue::Toggled(true);
    let kind = match node.role {
        Role::CheckBox | Role::Switch => traits.toggle.unwrap_or(traits.button),
        Role::Button | Role::PopUpButton | Role::MenuItem | Role::Tab | Role::RadioButton => traits.button,
        Role::Link => traits.link,
        Role::Slider => traits.adjustable,
        Role::Image => traits.image,
        Role::Heading => traits.header,
        Role::Text | Role::Status => traits.text,
        Role::Progress => traits.updates,
        Role::Group
        | Role::Menu
        | Role::Dialog
        | Role::List
        | Role::ListItem
        | Role::TextField
        | Role::TextArea
        | Role::PasswordField
        | Role::TabList
        | Role::RadioGroup => {
            if node.can_press {
                traits.button
            } else {
                0
            }
        }
    };
    let is_chosen = node.selected || (is_on && (!is_toggle(node.role) || traits.toggle.is_none()));
    kind | if is_chosen { traits.selected } else { 0 } | if node.disabled { traits.disabled } else { 0 }
}

/// How many pages a scroll of three fingers moves the page. The system names the way that the bar moves.
fn way_of(direction: isize) -> Option<Point> {
    let (x, y) = match direction {
        // Right and previous, left and next, up, and down.
        1 | 6 => (-1., 0.),
        2 | 5 => (1., 0.),
        3 => (0., -1.),
        4 => (0., 1.),
        _ => return None,
    };
    Some(Point { x, y })
}

/// The text for the system. `None` for an empty one, which it would read as "blank".
fn words(text: &str) -> Option<Retained<NSString>> {
    (!text.is_empty()).then(|| NSString::from_text(text))
}

#[cfg(test)]
mod tests {
    use organza::{Slot, Ui, div, size, text, text_input};

    use super::*;

    const TRAITS: Traits = Traits {
        button: 1,
        link: 2,
        image: 4,
        selected: 8,
        text: 16,
        header: 32,
        adjustable: 64,
        disabled: 128,
        updates: 256,
        toggle: Some(512),
    };

    fn nodes(page: organza::El) -> (Ui, Vec<AccessNode>) {
        let mut ui = Ui::new(Box::new(organza::text::FakeText::default()), size(200., 100.), 1., page);
        ui.prepare();
        let nodes = ui.access_tree();
        (ui, nodes)
    }

    #[test]
    fn boxes_are_not_read_and_what_is_in_them_is() {
        let card = Slot::default();
        let (_, nodes) = nodes(
            div()
                .role(Role::List)
                .access_label("Files")
                .child(text("One"))
                .child(
                    div()
                        .role(Role::ListItem)
                        .slot(&card)
                        .access_label("Two")
                        .on_click(|_, _| {})
                        .child(div().role(Role::Button).access_label("Delete").on_click(|_, _| {})),
                )
                .child(div().role(Role::Group)),
        );
        let all = Snapshot::new(nodes.clone());
        let read: Vec<&str> = nodes
            .iter()
            .filter(|n| is_read(n, !all.children(Some(n.id)).is_empty()))
            .map(|n| n.label.as_str())
            .collect();
        assert_eq!(read, ["One", "Two", "Delete"]);
    }

    #[test]
    fn a_node_has_the_words_and_the_traits_of_the_system() {
        let number = |now, min, max| AccessValue::Number { now, min, max };
        let of = |role, value| {
            let (_, nodes) = nodes(div().role(role).access_value(value).on_click(|_, _| {}).focusable());
            (value_of(&nodes[0]), traits_of(&nodes[0], TRAITS))
        };
        assert_eq!(of(Role::CheckBox, AccessValue::Toggled(true)), ("1".into(), 512));
        assert_eq!(of(Role::Switch, AccessValue::Toggled(false)), ("0".into(), 512));
        assert_eq!(of(Role::Tab, AccessValue::Toggled(true)), (String::new(), 1 | 8));
        assert_eq!(of(Role::Slider, number(0.4, 0., 1.)), ("40%".into(), 64));
        assert_eq!(of(Role::Slider, number(12.5, 1., 20.)), ("12.5".into(), 64));
        assert_eq!(of(Role::PopUpButton, AccessValue::Text("Medium".into())), ("Medium".into(), 1));
        let (_, nodes) = nodes(div().role(Role::CheckBox).access_value(AccessValue::Toggled(true)).access_disabled());
        let old = Traits { toggle: None, ..TRAITS };
        assert_eq!(traits_of(&nodes[0], old), 1 | 8 | 128, "before iOS 17");
    }

    #[test]
    fn a_field_is_read_with_its_name_and_its_text() {
        let (_, nodes) = nodes(div().child(text_input("Ada").placeholder("Name").w(100.).h(20.)));
        assert!(is_read(&nodes[0], false));
        assert_eq!((nodes[0].label.as_str(), value_of(&nodes[0])), ("Name", "Ada".into()));
        assert_eq!(traits_of(&nodes[0], TRAITS), 0);
    }

    #[test]
    fn a_scroll_goes_the_way_of_the_bar() {
        assert_eq!(way_of(4), Some(Point { x: 0., y: 1. }));
        assert_eq!(way_of(3), Some(Point { x: 0., y: -1. }));
        assert_eq!(way_of(2), Some(Point { x: 1., y: 0. }));
        assert_eq!(way_of(9), None);
    }
}
