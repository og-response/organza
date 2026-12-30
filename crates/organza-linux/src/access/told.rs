//! What is said to those who listen when a page differs from the one before: they keep what they read, and ask again
//! only for what they are told of.

use organza::{AccessNode, AccessValue, NodeId, Role};
use organza_shell::access::said;

use super::{Page, kind, path_of, text, text_of};
use crate::dbus::{Message, Value};

const OF_OBJECTS: &str = "org.a11y.atspi.Event.Object";
const OF_WINDOWS: &str = "org.a11y.atspi.Event.Window";

/// Of words that are said when the screen reader has finished what it says.
const POLITE: usize = 1;

/// The signal `member` of `object`, with a more exact name, two numbers and a value.
fn signal(object: Option<NodeId>, member: &str, (exact, numbers, value): (&str, [usize; 2], Value)) -> Message {
    let interface = if ["Activate", "Deactivate"].contains(&member) { OF_WINDOWS } else { OF_OBJECTS };
    let [first, second] = numbers.map(|number| Value::I32(number as i32));
    let body = vec![Value::Text(exact.into()), first, second, Value::Variant(Box::new(value)), Value::options([])];
    Message::signal(&path_of(object), interface, member, body)
}

fn state(object: Option<NodeId>, name: &str, is: bool) -> Message {
    signal(object, "StateChanged", (name, [is.into(), 0], Value::I32(0)))
}

fn property(object: Option<NodeId>, name: &str, value: Value) -> Message {
    signal(object, "PropertyChange", (name, [0, 0], value))
}

/// The signals for the change from `old` to `new`. `bus` is the name of the program there.
pub fn changes(old: &Page, new: &Page, bus: &str) -> Vec<Message> {
    let mut all = Vec::new();
    if old.title != new.title {
        all.push(property(None, "accessible-name", text(&new.title)));
    }
    children(old, new, None, bus, &mut all);
    let both = || new.nodes.nodes().iter().filter_map(|node| Some((old.nodes.node(node.id)?, node)));
    both().for_each(|(_, node)| children(old, new, Some(node.id), bus, &mut all));
    both().for_each(|(before, after)| node(before, after, &mut all));
    all.extend(
        said(&old.nodes, &new.nodes).map(|n| signal(Some(n.id), "Announcement", ("", [POLITE, 0], text(&n.label)))),
    );
    if old.active != new.active {
        all.push(signal(None, if new.active { "Activate" } else { "Deactivate" }, ("", [0, 0], text(""))));
        all.push(state(None, "active", new.active));
    }
    // The focus comes after what it is in.
    if old.focus() != new.focus() {
        let lost = old.focus().filter(|&id| new.nodes.node(id).is_some());
        all.extend(lost.map(|id| state(Some(id), "focused", false)));
        all.extend(new.focus().map(|id| state(Some(id), "focused", true)));
    }
    caret(old, new, &mut all);
    all
}

/// The nodes that `parent` lost or got.
fn children(old: &Page, new: &Page, parent: Option<NodeId>, bus: &str, all: &mut Vec<Message>) {
    let (before, after) = (old.nodes.children(parent), new.nodes.children(parent));
    if before == after {
        return;
    }
    let stays = |id: &NodeId, page: &Page| page.nodes.node(*id).is_some_and(|node| node.parent == parent);
    let kept = |ids: &[NodeId], page: &Page| ids.iter().copied().filter(|id| stays(id, page)).collect::<Vec<_>>();
    // Those that changed places go and come again.
    let same = kept(&before, new) == kept(&after, old);
    let mut say = |what: &str, at: usize, id: NodeId| {
        let child = Value::Struct(vec![Value::Text(bus.into()), Value::Path(path_of(Some(id)))]);
        all.push(signal(parent, "ChildrenChanged", (what, [at, 0], child)));
    };
    for (at, &id) in before.iter().enumerate().rev().filter(|(_, id)| !same || !stays(id, new)) {
        say("remove", at, id);
    }
    for (at, &id) in after.iter().enumerate().filter(|(_, id)| !same || !stays(id, old)) {
        say("add", at, id);
    }
}

/// What differs in a node itself.
fn node(old: &AccessNode, new: &AccessNode, all: &mut Vec<Message>) {
    let id = Some(new.id);
    if kind(old) != kind(new) {
        all.push(property(id, "accessible-role", Value::U32(kind(new).0)));
    }
    if old.label != new.label {
        all.push(property(id, "accessible-name", text(&new.label)));
    }
    if old.help != new.help {
        all.push(property(id, "accessible-description", text(&new.help)));
    }
    if old.selected != new.selected {
        all.push(state(id, "selected", new.selected));
    }
    if old.expanded != new.expanded {
        all.push(state(id, "expanded", new.expanded == Some(true)));
    }
    if old.disabled != new.disabled {
        all.extend(["enabled", "sensitive"].map(|name| state(id, name, !new.disabled)));
    }
    if old.value != new.value {
        match new.value {
            AccessValue::Toggled(on) => {
                all.push(state(id, if new.role == Role::Tab { "selected" } else { "checked" }, on));
                all.extend((new.role == Role::Switch).then(|| state(id, "pressed", on)));
            }
            AccessValue::Number { now, .. } => {
                all.push(property(id, "accessible-value", Value::F64(now.into())));
            }
            _ => {}
        }
    }
    if let (Some(before), Some(after)) = (text_of(old), text_of(new))
        && before != after
    {
        letters(new.id, before, after, all);
    }
}

/// The part of a text that went, and the one that came in its place.
fn letters(id: NodeId, old: &str, new: &str, all: &mut Vec<Message>) {
    let [old, new] = [old, new].map(|text| text.chars().collect::<Vec<_>>());
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let ends = old[start..].iter().rev().zip(new[start..].iter().rev());
    let end = ends.take_while(|(a, b)| a == b).count();
    for (what, letters) in [("delete", &old[start..old.len() - end]), ("insert", &new[start..new.len() - end])] {
        if !letters.is_empty() {
            let part = text(&letters.iter().collect::<String>());
            all.push(signal(Some(id), "TextChanged", (what, [start, letters.len()], part)));
        }
    }
}

/// Where the caret went, and what is selected.
fn caret(old: &Page, new: &Page, all: &mut Vec<Message>) {
    let caret_of = |page: &Page| {
        let input = page.nodes.node(page.caret.as_ref()?.input)?;
        page.caret_in(input).map(|(at, chosen)| (input.id, at, chosen))
    };
    let Some((id, at, chosen)) = caret_of(new) else { return };
    let before = caret_of(old).filter(|before| before.0 == id);
    if before.as_ref().is_none_or(|before| before.1 != at) {
        all.push(signal(Some(id), "TextCaretMoved", ("", [at, 0], Value::I32(0))));
    }
    let had = before.map_or(0..0, |before| before.2);
    if had != chosen && !(had.is_empty() && chosen.is_empty()) {
        all.push(signal(Some(id), "TextSelectionChanged", ("", [0, 0], Value::I32(0))));
    }
}
