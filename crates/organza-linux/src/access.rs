//! The page for a screen reader, over AT-SPI: the protocol that the programs of a Linux desktop describe themselves
//! with, on a bus of its own.
//!
//! The parts, each in its own module:
//!
//! - [`Tree`], here, answers what is asked of the program: the program itself, its window, and the nodes of the page,
//!   as they were in the last [`Page`] that the window gave.
//! - `told`: what is said when that page differs from the one before.
//! - `parts`: the words and lines of a text.
//! - `link`: the thread that is on the bus, for as long as somebody there wants to know.
//!
//! What changes the page goes to the window's thread as a job, as a click would.

mod parts;
mod told;

#[cfg(target_os = "linux")]
pub mod link;

use std::ops::Range;
use std::sync::mpsc;
use std::time::Duration;

use organza::{AccessNode, AccessValue, EditCommand, NodeId, Point, Rect, Role, Size, Ui};
use organza_shell::access::{Snapshot, step_to};
use organza_shell::queue::Job;

use crate::dbus::{Message, Value};

/// Where the objects are.
const OBJECTS: &str = "/org/a11y/atspi/accessible/";
const NOTHING: &str = "/org/a11y/atspi/null";
/// Where a program may give all of its objects at once, before they are asked for.
const CACHE: &str = "/org/a11y/atspi/cache";
/// The names of the program and of its window there. A node has its number.
const PROGRAM: &str = "root";
const WINDOW: &str = "window";

const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const APPLICATION: &str = "org.a11y.atspi.Application";
const COMPONENT: &str = "org.a11y.atspi.Component";
const ACTION: &str = "org.a11y.atspi.Action";
const VALUE: &str = "org.a11y.atspi.Value";
const TEXT: &str = "org.a11y.atspi.Text";
const EDITABLE: &str = "org.a11y.atspi.EditableText";

/// How long the window may take to say what is at a place.
const PATIENCE: Duration = Duration::from_millis(500);

/// The names of the states, as places in the set of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Active = 1,
    Checked = 4,
    Editable = 7,
    Enabled = 8,
    Expandable = 9,
    Expanded = 10,
    Focusable = 11,
    Focused = 12,
    Horizontal = 14,
    Modal = 16,
    MultiLine = 17,
    Pressed = 20,
    Resizable = 21,
    Selectable = 22,
    Selected = 23,
    Sensitive = 24,
    Showing = 25,
    SingleLine = 26,
    Visible = 30,
    SelectableText = 38,
    Checkable = 41,
    HasPopup = 42,
}

/// What an object is to the protocol, and the name of that.
fn kind(node: &AccessNode) -> (u32, &'static str) {
    match node.role {
        Role::Group => (39, "panel"),
        Role::Button => (43, "push button"),
        Role::CheckBox => (7, "check box"),
        Role::Switch => (62, "toggle button"),
        Role::Slider => (51, "slider"),
        Role::PopUpButton => (11, "combo box"),
        Role::Menu => (33, "menu"),
        Role::MenuItem if is_toggled(node).is_some() => (8, "check menu item"),
        Role::MenuItem => (35, "menu item"),
        Role::Dialog => (16, "dialog"),
        Role::List => (98, "list box"),
        Role::ListItem => (32, "list item"),
        Role::Image => (27, "image"),
        Role::Text => (29, "label"),
        Role::Heading => (83, "heading"),
        Role::Link => (88, "link"),
        Role::TextField => (79, "entry"),
        Role::TextArea => (61, "text"),
        Role::TabList => (38, "page tab list"),
        Role::Tab => (37, "page tab"),
        Role::RadioGroup => (99, "grouping"),
        Role::RadioButton => (44, "radio button"),
        Role::Progress => (42, "progress bar"),
        Role::Status => (101, "notification"),
        Role::PasswordField => (40, "password text"),
    }
}

/// Where the caret is, in the input that has the keyboard.
#[derive(Clone, Debug, PartialEq)]
pub struct Caret {
    input: NodeId,
    /// The bytes that are selected. The caret is at their end.
    chosen: Range<usize>,
    /// Where it is drawn in the window, in points.
    rect: Rect,
}

/// Where a page is on the screen, in the units that other programs name places in, and how many of them a point has.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub unit: f64,
}

/// What the window looks like to a screen reader at one moment.
#[derive(Default)]
pub struct Page {
    /// The nodes, with their places in the window in points.
    nodes: Snapshot,
    title: String,
    /// Whether the window has the keyboard.
    active: bool,
    place: Place,
    size: Size,
    caret: Option<Caret>,
}

impl Page {
    pub fn new(ui: &Ui, title: &str, active: bool, place: Place) -> Page {
        let mut nodes = ui.access_tree();
        for node in &mut nodes {
            node.bounds = ui.page_to_window(node.bounds);
        }
        let caret = ui.focused_input().and_then(|input| {
            let (chosen, rect) = (ui.input_selection(input)?, ui.caret_rect(input)?);
            Some(Caret { input, chosen, rect: ui.page_to_window(rect) })
        });
        let Size { w, h } = ui.viewport();
        let Rect { w, h, .. } = ui.page_to_window(Rect::new(0., 0., w, h));
        let (title, size) = (title.into(), Size { w, h });
        Page { nodes: Snapshot::new(nodes), title, active, place, size, caret }
    }

    /// The node that a screen reader takes for the one with the keyboard.
    fn focus(&self) -> Option<NodeId> {
        self.nodes.focused().filter(|_| self.active)
    }

    /// The caret and the selection of an input, in characters.
    fn caret_in(&self, node: &AccessNode) -> Option<(usize, Range<usize>)> {
        let caret = self.caret.as_ref().filter(|caret| caret.input == node.id)?;
        let text = text_of(node)?;
        let [start, end] = [caret.chosen.start, caret.chosen.end].map(|at| characters(text, at));
        Some((end, start..end))
    }
}

/// How many characters the first `bytes` of `text` are.
fn characters(text: &str, bytes: usize) -> usize {
    text.char_indices().take_while(|(at, _)| *at < bytes).count()
}

/// Where the character with the number `at` starts in `text`, or its end.
fn byte(text: &str, at: usize) -> usize {
    text.char_indices().nth(at).map_or(text.len(), |(start, _)| start)
}

/// Whether the node is on, when it is on or off.
fn is_toggled(node: &AccessNode) -> Option<bool> {
    if let AccessValue::Toggled(on) = node.value { Some(on) } else { None }
}

/// Whether the node is an input whose text can be read. That of a password cannot, nor changed from here.
fn is_input(node: &AccessNode) -> bool {
    matches!(node.role, Role::TextField | Role::TextArea)
}

/// What can be read of the node letter by letter.
fn text_of(node: &AccessNode) -> Option<&str> {
    match &node.value {
        AccessValue::Text(text) => Some(text),
        _ if is_input(node) => Some(""),
        _ if node.role == Role::Text => Some(&node.label),
        _ => None,
    }
}

fn states_of(page: &Page, node: &AccessNode) -> Vec<State> {
    let mut states = vec![State::Showing, State::Visible];
    let mut add = |is: bool, more: &[State]| states.extend_from_slice(if is { more } else { &[] });
    add(!node.disabled, &[State::Enabled, State::Sensitive]);
    add(node.focusable, &[State::Focusable]);
    add(node.role == Role::ListItem, &[State::Selectable]);
    add(node.selected, &[State::Selected]);
    add(page.focus() == Some(node.id), &[State::Focused]);
    let is_tab = node.role == Role::Tab;
    add(is_toggled(node).is_some() && !is_tab, &[State::Checkable]);
    add(is_toggled(node) == Some(true) && !is_tab, &[State::Checked]);
    add(is_tab, &[State::Selectable]);
    add(is_tab && is_toggled(node) == Some(true), &[State::Selected]);
    add(is_toggled(node) == Some(true) && node.role == Role::Switch, &[State::Pressed]);
    add(is_input(node), &[State::Editable, State::SelectableText]);
    add(node.role == Role::PasswordField, &[State::Editable]);
    add(matches!(node.role, Role::TextField | Role::PasswordField), &[State::SingleLine]);
    add(node.role == Role::TextArea, &[State::MultiLine]);
    add(node.role == Role::Dialog, &[State::Modal]);
    add(node.role == Role::Slider, &[State::Horizontal]);
    add(node.role == Role::PopUpButton, &[State::Expandable, State::HasPopup]);
    add(node.expanded.is_some(), &[State::Expandable]);
    add(node.expanded == Some(true), &[State::Expanded]);
    states
}

/// A set of states as the protocol has it: a bit for each, in two numbers.
fn as_bits(states: &[State]) -> Value {
    let bits = states.iter().fold(0, |bits, state| bits | 1u64 << *state as u32);
    Value::Array("u".into(), vec![Value::U32(bits as u32), Value::U32((bits >> 32) as u32)])
}

/// A text for the bus, which takes every character but zero.
fn text(text: &str) -> Value {
    Value::Text(if text.contains('\0') { text.replace('\0', "\u{fffd}") } else { text.into() })
}

/// Named texts.
fn texts<const N: usize>(all: [(&str, &str); N]) -> Value {
    let entry = |(name, value)| Value::Entry(Box::new((text(name), text(value))));
    Value::Array("{ss}".into(), all.into_iter().map(entry).collect())
}

/// One of the objects that the program has on the bus.
#[derive(Clone, Copy)]
enum Object<'a> {
    Program,
    Window,
    Node(&'a AccessNode),
}

fn path_of(object: Option<NodeId>) -> String {
    match object {
        None => format!("{OBJECTS}{WINDOW}"),
        Some(id) => format!("{OBJECTS}{}", id.to_bits()),
    }
}

impl Object<'_> {
    fn path(self) -> String {
        match self {
            Object::Program => format!("{OBJECTS}{PROGRAM}"),
            Object::Window => path_of(None),
            Object::Node(node) => path_of(Some(node.id)),
        }
    }

    /// The groups of methods that it has.
    fn interfaces(self) -> Vec<&'static str> {
        let node = match self {
            Object::Program => return vec![ACCESSIBLE, APPLICATION],
            Object::Window => return vec![ACCESSIBLE, COMPONENT],
            Object::Node(node) => node,
        };
        let more = [
            (node.can_press, ACTION),
            (matches!(node.value, AccessValue::Number { .. }), VALUE),
            (text_of(node).is_some(), TEXT),
            (is_input(node), EDITABLE),
        ];
        let more = more.into_iter().filter_map(|(has, interface)| has.then_some(interface));
        [ACCESSIBLE, COMPONENT].into_iter().chain(more).collect()
    }
}

/// Why a call has no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum No {
    Object,
    Interface,
    /// There is no such method, or it takes something else.
    Method,
    Property,
}

impl No {
    fn name(self) -> &'static str {
        match self {
            No::Object => "org.freedesktop.DBus.Error.UnknownObject",
            No::Interface => "org.freedesktop.DBus.Error.UnknownInterface",
            No::Method => "org.freedesktop.DBus.Error.UnknownMethod",
            No::Property => "org.freedesktop.DBus.Error.UnknownProperty",
        }
    }
}

type Body = Result<Vec<Value>, No>;

/// The program, as it is on the bus.
pub struct Tree<P> {
    /// The name of its connection.
    bus: String,
    /// The name of the program, and what the language of its texts is.
    name: String,
    locale: String,
    /// What it hangs from: the desktop, as the bus and the path of an object.
    pub desktop: (String, String),
    /// The number that the registry gave it.
    id: i32,
    page: P,
}

impl<P: std::ops::Deref<Target = Page>> Tree<P> {
    pub fn new(bus: &str, name: String, locale: String, page: P) -> Tree<P> {
        let desktop = (String::new(), NOTHING.into());
        Tree { bus: bus.into(), name, locale, desktop, id: 0, page }
    }

    /// Takes the page as it is now, and gives the signals that say what changed.
    pub fn show(&mut self, page: P) -> Vec<Message> {
        let told = told::changes(&self.page, &page, &self.bus);
        self.page = page;
        told
    }

    /// The signals that say what somebody who has just come should know.
    pub fn greet(&self) -> Vec<Message> {
        told::changes(&Page { active: false, ..Page::default() }.with_nodes_of(&self.page), &self.page, &self.bus)
    }

    /// The object that hangs from the desktop.
    pub fn itself(&self) -> Value {
        self.reference(Object::Program)
    }

    /// Answers `call`. `run` gives a job to the window's thread.
    pub fn answer(&mut self, call: &Message, run: &dyn Fn(Job)) -> Message {
        match self.body(call, run) {
            Ok(body) => call.answer(body),
            Err(no) => call.refusal(no.name(), &format!("{} {}.{}", call.path, call.interface, call.member)),
        }
    }

    fn reference(&self, object: Object<'_>) -> Value {
        Value::Struct(vec![Value::Text(self.bus.clone()), Value::Path(object.path())])
    }

    /// The object at `path`.
    fn object(&self, path: &str) -> Option<Object<'_>> {
        match path.strip_prefix(OBJECTS)? {
            PROGRAM => Some(Object::Program),
            WINDOW => Some(Object::Window),
            number => {
                let bits: u64 = number.parse().ok()?;
                self.page.nodes.nodes().iter().find(|node| node.id.to_bits() == bits).map(Object::Node)
            }
        }
    }

    fn node(&self, id: NodeId) -> Object<'_> {
        self.page.nodes.node(id).map_or(Object::Window, Object::Node)
    }

    /// What the object hangs from. `None`: from the desktop.
    fn parent(&self, object: Object<'_>) -> Option<Object<'_>> {
        match object {
            Object::Program => None,
            Object::Window => Some(Object::Program),
            Object::Node(node) => Some(node.parent.map_or(Object::Window, |id| self.node(id))),
        }
    }

    fn children(&self, object: Object<'_>) -> Vec<Object<'_>> {
        let nodes = |parent| self.page.nodes.children(parent).into_iter().map(|id| self.node(id)).collect();
        match object {
            Object::Program => vec![Object::Window],
            Object::Window => nodes(None),
            Object::Node(node) => nodes(Some(node.id)),
        }
    }

    fn body(&mut self, call: &Message, run: &dyn Fn(Job)) -> Body {
        let args = call.body.as_slice();
        if let (PROPERTIES, "Set", [Value::Text(interface), Value::Text(name), Value::Variant(value)]) =
            (call.interface.as_str(), call.member.as_str(), args)
        {
            return self.set(&call.path, (interface, name), value, run);
        }
        if call.path == CACHE && call.member == "GetItems" {
            return Ok(vec![Value::Array("((so)(so)(so)iiassusau)".into(), vec![])]);
        }
        let object = self.object(&call.path).ok_or(No::Object)?;
        let interface = call.interface.as_str();
        match (interface, call.member.as_str(), args) {
            ("org.freedesktop.DBus.Peer", "Ping", []) => return Ok(vec![]),
            ("org.freedesktop.DBus.Introspectable", "Introspect", []) => {
                let one = |name| format!("<interface name=\"{name}\"/>");
                let all: String = object.interfaces().into_iter().map(one).collect();
                return Ok(vec![Value::Text(format!("<node>{all}</node>"))]);
            }
            (PROPERTIES, "Get", [Value::Text(interface), Value::Text(name)]) => {
                let found = self.properties(object, interface)?.into_iter().find(|(own, _)| own == name);
                return found.map(|(_, value)| vec![Value::Variant(Box::new(value))]).ok_or(No::Property);
            }
            (PROPERTIES, "GetAll", [Value::Text(interface)]) => {
                return Ok(vec![Value::options(self.properties(object, interface)?)]);
            }
            _ => {}
        }
        if !object.interfaces().contains(&interface) {
            return Err(No::Interface);
        }
        match (interface, object) {
            (ACCESSIBLE, _) => self.accessible(object, call),
            (APPLICATION, _) if call.member == "GetLocale" => Ok(vec![Value::Text(self.locale.clone())]),
            (COMPONENT, _) => self.component(object, call, run),
            (ACTION, Object::Node(node)) => action(node, call, run),
            (TEXT, Object::Node(node)) => self.text(node, call, run),
            (EDITABLE, Object::Node(node)) => edit(node, call, run),
            _ => Err(No::Method),
        }
    }

    /// What can be read of an object by its name.
    fn properties(&self, object: Object<'_>, interface: &str) -> Result<Vec<(&'static str, Value)>, No> {
        if !object.interfaces().contains(&interface) {
            return Err(No::Interface);
        }
        let node = if let Object::Node(node) = object { Some(node) } else { None };
        let numbers = node.map(|node| &node.value);
        Ok(match interface {
            ACCESSIBLE => {
                let name = match object {
                    Object::Program => &self.name,
                    Object::Window => &self.page.title,
                    Object::Node(node) => &node.label,
                };
                let help = || text(node.map_or("", |node| &node.help));
                let desktop = || Value::Struct(vec![text(&self.desktop.0), Value::Path(self.desktop.1.clone())]);
                vec![
                    ("Name", text(name)),
                    ("Description", help()),
                    ("Parent", self.parent(object).map_or_else(desktop, |parent| self.reference(parent))),
                    ("ChildCount", Value::I32(self.children(object).len() as i32)),
                    ("Locale", Value::Text(self.locale.clone())),
                    ("AccessibleId", text("")),
                    ("HelpText", help()),
                ]
            }
            APPLICATION => vec![
                ("ToolkitName", text("Organza")),
                ("Version", text(env!("CARGO_PKG_VERSION"))),
                ("ToolkitVersion", text(env!("CARGO_PKG_VERSION"))),
                ("AtspiVersion", text("2.1")),
                ("Id", Value::I32(self.id)),
            ],
            ACTION => vec![("NActions", Value::I32(1))],
            VALUE => {
                let Some(&AccessValue::Number { now, min, max }) = numbers else { return Err(No::Interface) };
                vec![
                    ("MinimumValue", Value::F64(min.into())),
                    ("MaximumValue", Value::F64(max.into())),
                    // The page does not say how far a step goes, and 0 stands for that.
                    ("MinimumIncrement", Value::F64(0.)),
                    ("CurrentValue", Value::F64(now.into())),
                    ("Text", text("")),
                ]
            }
            TEXT => {
                let node = node.ok_or(No::Interface)?;
                let length = text_of(node).unwrap_or_default().chars().count();
                let caret = self.page.caret_in(node).map_or(-1, |(caret, _)| caret as i32);
                vec![("CharacterCount", Value::I32(length as i32)), ("CaretOffset", Value::I32(caret))]
            }
            _ => vec![],
        })
    }

    fn set(&mut self, path: &str, property: (&str, &str), value: &Value, run: &dyn Fn(Job)) -> Body {
        match (self.object(path).ok_or(No::Object)?, property, value) {
            (Object::Program, (APPLICATION, "Id"), Value::I32(id)) => self.id = *id,
            (Object::Node(node), (VALUE, "CurrentValue"), &Value::F64(number))
                if node.can_adjust && number.is_finite() =>
            {
                let id = node.id;
                run(Box::new(move |ui| {
                    step_to(ui, id, number);
                }));
            }
            _ => return Err(No::Property),
        }
        Ok(vec![])
    }

    fn accessible(&self, object: Object<'_>, call: &Message) -> Body {
        let answer = match (call.member.as_str(), call.body.as_slice()) {
            ("GetChildAtIndex", &[Value::I32(at)]) => {
                let nothing = || Value::Struct(vec![text(""), Value::Path(NOTHING.into())]);
                let child = usize::try_from(at).ok().and_then(|at| self.children(object).get(at).copied());
                child.map_or_else(nothing, |child| self.reference(child))
            }
            ("GetChildren", []) => {
                let children = self.children(object).into_iter().map(|child| self.reference(child));
                Value::Array("(so)".into(), children.collect())
            }
            ("GetIndexInParent", []) => {
                let around = self.parent(object).map_or(Vec::new(), |parent| self.children(parent));
                let path = object.path();
                Value::I32(around.iter().position(|child| child.path() == path).map_or(-1, |at| at as i32))
            }
            ("GetRelationSet", []) => Value::Array("(ua(so))".into(), vec![]),
            ("GetRole", []) => Value::U32(self.kind(object).0),
            ("GetRoleName" | "GetLocalizedRoleName", []) => text(self.kind(object).1),
            ("GetState", []) => match object {
                Object::Program => as_bits(&[]),
                Object::Window => {
                    let mut states =
                        vec![State::Enabled, State::Sensitive, State::Showing, State::Visible, State::Resizable];
                    states.extend(self.page.active.then_some(State::Active));
                    as_bits(&states)
                }
                Object::Node(node) => as_bits(&states_of(&self.page, node)),
            },
            ("GetAttributes", []) => match object {
                // A heading here has no level. The web takes one without for the second.
                Object::Node(node) if node.role == Role::Heading => texts([("toolkit", "Organza"), ("level", "2")]),
                _ => texts([("toolkit", "Organza")]),
            },
            ("GetApplication", []) => self.reference(Object::Program),
            ("GetInterfaces", []) => Value::texts(object.interfaces()),
            _ => return Err(No::Method),
        };
        Ok(vec![answer])
    }

    fn kind(&self, object: Object<'_>) -> (u32, &'static str) {
        match object {
            Object::Program => (75, "application"),
            Object::Window => (23, "frame"),
            Object::Node(node) => kind(node),
        }
    }

    /// Where the object is in the window, in points.
    fn rect(&self, object: Object<'_>) -> Rect {
        if let Object::Node(node) = object {
            return node.bounds;
        }
        Rect::new(0., 0., self.page.size.w, self.page.size.h)
    }

    /// Where the place (0, 0) of the numbers of `object` is that a caller calls `space`, in the units of the screen
    /// from the corner of the page.
    fn origin(&self, object: Object<'_>, space: u32) -> (f64, f64) {
        const SCREEN: u32 = 0;
        const PARENT: u32 = 2;
        match space {
            SCREEN => (-self.page.place.x, -self.page.place.y),
            PARENT => {
                let around = self.parent(object).map_or(Rect::default(), |parent| self.rect(parent));
                (f64::from(around.x) * self.page.place.unit, f64::from(around.y) * self.page.place.unit)
            }
            _ => (0., 0.),
        }
    }

    /// A rectangle of the window in the numbers of `space`: its left, its top, its width and its height.
    fn in_space(&self, object: Object<'_>, rect: Rect, space: u32) -> [Value; 4] {
        let (left, top) = self.origin(object, space);
        let unit = |side: f32| f64::from(side) * self.page.place.unit;
        [unit(rect.x) - left, unit(rect.y) - top, unit(rect.w), unit(rect.h)]
            .map(|side| Value::I32(side.round() as i32))
    }

    /// The place of the window that a caller gives in the numbers of `space`, in points.
    fn to_window(&self, object: Object<'_>, (x, y): (i32, i32), space: u32) -> Point {
        let (left, top) = self.origin(object, space);
        let [x, y] = [f64::from(x) + left, f64::from(y) + top].map(|side| (side / self.page.place.unit) as f32);
        Point { x, y }
    }

    fn component(&self, object: Object<'_>, call: &Message, run: &dyn Fn(Job)) -> Body {
        const OF_A_WINDOW: u32 = 7;
        const OF_A_NODE: u32 = 3;
        let rect = self.rect(object);
        let answer = match (call.member.as_str(), call.body.as_slice()) {
            ("GetExtents", &[Value::U32(space)]) => Value::Struct(self.in_space(object, rect, space).into()),
            ("GetPosition", &[Value::U32(space)]) => return Ok(self.in_space(object, rect, space)[..2].to_vec()),
            ("GetSize", []) => return Ok(self.in_space(object, rect, 1)[2..].to_vec()),
            ("Contains", &[Value::I32(x), Value::I32(y), Value::U32(space)]) => {
                let Point { x, y } = self.to_window(object, (x, y), space);
                Value::Bool(rect.x <= x && x < rect.x + rect.w && rect.y <= y && y < rect.y + rect.h)
            }
            ("GetAccessibleAtPoint", &[Value::I32(x), Value::I32(y), Value::U32(space)]) => {
                let place = self.to_window(object, (x, y), space);
                let found = hear(run, move |ui| ui.access_at(ui.window_to_page(place)));
                self.reference(found.map_or(object, |id| self.node(id)))
            }
            ("GetLayer", []) => Value::U32(if let Object::Node(_) = object { OF_A_NODE } else { OF_A_WINDOW }),
            ("GetMDIZOrder", []) => Value::I16(-1),
            ("GetAlpha", []) => Value::F64(1.),
            ("GrabFocus", []) => {
                let Object::Node(node) = object else { return Ok(vec![Value::Bool(false)]) };
                let id = node.id;
                if node.focusable {
                    run(Box::new(move |ui| ui.focus_visible(id)));
                }
                Value::Bool(node.focusable)
            }
            ("ScrollTo", [Value::U32(_)]) => {
                let Object::Node(node) = object else { return Ok(vec![Value::Bool(false)]) };
                show(node, run);
                Value::Bool(true)
            }
            // The user moves the window, and the page what is in it.
            ("SetExtents" | "SetPosition" | "SetSize" | "ScrollToPoint", _) => Value::Bool(false),
            _ => return Err(No::Method),
        };
        Ok(vec![answer])
    }

    fn text(&self, node: &AccessNode, call: &Message, run: &dyn Fn(Job)) -> Body {
        let letters: Vec<char> = text_of(node).unwrap_or_default().chars().collect();
        let caret = self.page.caret_in(node);
        let length = letters.len();
        // A place in the text. One below zero is its end.
        let place = |at: i32| usize::try_from(at).map_or(length, |at| at.min(length));
        let part =
            |range: Range<usize>| Value::Text(letters[range].iter().collect::<String>().replace('\0', "\u{fffd}"));
        let number = |at: usize| Value::I32(at as i32);
        let whole = |attributes| Ok(vec![attributes, number(0), number(length)]);
        let member = call.member.as_str();
        let answer = match (member, call.body.as_slice()) {
            ("GetText", &[Value::I32(start), Value::I32(end)]) => {
                let (start, end) = (place(start), place(end));
                part(start.min(end)..end)
            }
            ("GetCharacterAtOffset", &[Value::I32(at)]) => {
                let letter = usize::try_from(at).ok().and_then(|at| letters.get(at));
                Value::I32(letter.map_or(0, |&letter| letter as i32))
            }
            ("GetStringAtOffset", &[Value::I32(at), Value::U32(unit)]) => {
                let range = parts::of_granularity(unit).ok_or(No::Method)?.around(&letters, place(at));
                return Ok(vec![part(range.clone()), number(range.start), number(range.end)]);
            }
            (
                "GetTextAtOffset" | "GetTextBeforeOffset" | "GetTextAfterOffset",
                &[Value::I32(at), Value::U32(boundary)],
            ) => {
                let unit = parts::of_boundary(boundary).ok_or(No::Method)?;
                let range = unit.around(&letters, place(at));
                let range = match member {
                    "GetTextBeforeOffset" if range.start == 0 => 0..0,
                    "GetTextBeforeOffset" => unit.around(&letters, range.start - 1),
                    "GetTextAfterOffset" if range.end == length => length..length,
                    "GetTextAfterOffset" => unit.around(&letters, range.end),
                    _ => range,
                };
                return Ok(vec![part(range.clone()), number(range.start), number(range.end)]);
            }
            ("SetCaretOffset", &[Value::I32(at)]) => Value::Bool(select(node, place(at)..place(at), run)),
            ("GetNSelections", []) => Value::I32(caret.is_some_and(|(_, chosen)| !chosen.is_empty()).into()),
            ("GetSelection", [Value::I32(0)]) => {
                let chosen = caret.map_or(0..0, |(_, chosen)| chosen);
                return Ok(vec![number(chosen.start), number(chosen.end)]);
            }
            ("GetSelection", [Value::I32(_)]) => return Ok(vec![number(0), number(0)]),
            ("AddSelection", &[Value::I32(start), Value::I32(end)])
            | ("SetSelection", &[Value::I32(0), Value::I32(start), Value::I32(end)]) => {
                Value::Bool(select(node, place(start)..place(end), run))
            }
            ("SetSelection", _) => Value::Bool(false),
            ("RemoveSelection", [Value::I32(_)]) => {
                Value::Bool(caret.is_some_and(|(caret, chosen)| !chosen.is_empty() && select(node, caret..caret, run)))
            }
            // Only the letters of an input have places of their own, and at the end of its text only the caret.
            ("GetCharacterExtents", &[Value::I32(at), Value::U32(space)]) => {
                let at = place(at);
                let drawn = self.page.caret.as_ref().filter(|_| caret.is_some_and(|(caret, _)| caret == at));
                let letter = drawn_letters(node, at..(at + 1).min(length), run);
                let rect = letter.or(drawn.map(|caret| caret.rect)).unwrap_or(node.bounds);
                return Ok(self.in_space(Object::Node(node), rect, space).into());
            }
            ("GetRangeExtents", &[Value::I32(start), Value::I32(end), Value::U32(space)]) => {
                let rect = drawn_letters(node, place(start)..place(end), run).unwrap_or(node.bounds);
                return Ok(self.in_space(Object::Node(node), rect, space).into());
            }
            ("GetOffsetAtPoint", &[Value::I32(x), Value::I32(y), Value::U32(space)]) => {
                let (id, at) = (node.id, self.to_window(Object::Node(node), (x, y), space));
                let inside = is_input(node) && node.bounds.contains(at);
                let found = inside.then(|| {
                    hear(run, move |ui| {
                        let at = ui.input_offset_at(id, ui.window_to_page(at))?;
                        Some(characters(ui.input_text(id)?, at))
                    })
                });
                found.flatten().map_or(Value::I32(-1), number)
            }
            ("GetBoundedRanges", _) => Value::Array("(iisv)".into(), vec![]),
            ("GetAttributeValue", [Value::I32(_), Value::Text(_)]) => text(""),
            ("GetAttributes", [Value::I32(_)]) | ("GetAttributeRun", [Value::I32(_), Value::Bool(_)]) => {
                return whole(texts([]));
            }
            ("GetDefaultAttributes" | "GetDefaultAttributeSet", []) => texts([]),
            ("ScrollSubstringTo", [_, _, _]) => {
                show(node, run);
                Value::Bool(true)
            }
            ("ScrollSubstringToPoint", _) => Value::Bool(false),
            _ => return Err(No::Method),
        };
        Ok(vec![answer])
    }
}

impl Page {
    /// An older page with the nodes of `page`, of which nothing is new then but what has the keyboard.
    fn with_nodes_of(self, page: &Page) -> Page {
        Page { nodes: Snapshot::new(page.nodes.nodes().to_vec()), title: page.title.clone(), ..self }
    }
}

/// What `ask` finds on the page as it is now. `None` when the page has no time for it.
fn hear<T: Send + 'static>(run: &dyn Fn(Job), ask: impl FnOnce(&Ui) -> Option<T> + Send + 'static) -> Option<T> {
    let (tell, hear) = mpsc::channel();
    run(Box::new(move |ui| {
        // Nobody hears it who had no patience.
        let _ = tell.send(ask(ui));
    }));
    hear.recv_timeout(PATIENCE).ok().flatten()
}

/// The box in the window around the characters `range` of an input, as far as its own box shows them.
fn drawn_letters(node: &AccessNode, range: Range<usize>, run: &dyn Fn(Job)) -> Option<Rect> {
    let id = node.id;
    if !is_input(node) || range.is_empty() {
        return None;
    }
    hear(run, move |ui| {
        let text = ui.input_text(id)?;
        let lines = ui.input_rects(id, byte(text, range.start)..byte(text, range.end));
        lines.into_iter().map(|line| ui.page_to_window(line)).reduce(|all, line| all.union(&line))
    })
}

/// Scrolls the node into view.
fn show(node: &AccessNode, run: &dyn Fn(Job)) {
    let id = node.id;
    run(Box::new(move |ui| ui.reveal(id)));
}

/// Selects the characters `range` of an input, with the caret at their end. Whether it is one.
fn select(node: &AccessNode, range: Range<usize>, run: &dyn Fn(Job)) -> bool {
    let id = node.id;
    if is_input(node) {
        run(Box::new(move |ui| {
            let Some(range) = ui.input_text(id).map(|text| byte(text, range.start)..byte(text, range.end)) else {
                return;
            };
            ui.set_input_selection(id, range);
        }));
    }
    is_input(node)
}

fn action(node: &AccessNode, call: &Message, run: &dyn Fn(Job)) -> Body {
    const NAME: &str = "click";
    let answer = match (call.member.as_str(), call.body.as_slice()) {
        ("GetName" | "GetLocalizedName", [Value::I32(0)]) => text(NAME),
        ("GetDescription" | "GetKeyBinding" | "GetName" | "GetLocalizedName", [Value::I32(_)]) => text(""),
        ("GetActions", []) => Value::Array("(sss)".into(), vec![Value::Struct(vec![text(NAME), text(""), text("")])]),
        ("DoAction", [Value::I32(at)]) => {
            let id = node.id;
            if *at == 0 {
                run(Box::new(move |ui| {
                    ui.access_press(id);
                }));
            }
            Value::Bool(*at == 0)
        }
        _ => return Err(No::Method),
    };
    Ok(vec![answer])
}

/// Puts `new` in the place of the characters `range` of an input, and the caret behind it.
fn replace(ui: &mut Ui, id: NodeId, range: Range<usize>, new: &str) {
    let Some(old) = ui.input_text(id) else { return };
    let (start, end) = (byte(old, range.start), byte(old, range.end.max(range.start)));
    let all = [&old[..start], new, &old[end..]].concat();
    if ui.access_set_text(id, &all) {
        let caret = start + new.len();
        ui.set_input_selection(id, caret..caret);
    }
}

fn edit(node: &AccessNode, call: &Message, run: &dyn Fn(Job)) -> Body {
    let id = node.id;
    let length = text_of(node).unwrap_or_default().chars().count();
    let place = |at: i32| usize::try_from(at).map_or(length, |at| at.min(length));
    match (call.member.as_str(), call.body.as_slice()) {
        ("SetTextContents", [Value::Text(new)]) => {
            let new = new.clone();
            run(Box::new(move |ui| {
                ui.access_set_text(id, &new);
            }));
        }
        ("InsertText", [Value::I32(at), Value::Text(new), Value::I32(letters)]) => {
            let most = usize::try_from(*letters).unwrap_or(usize::MAX);
            let (at, new): (_, String) = (place(*at), new.chars().take(most).collect());
            run(Box::new(move |ui| replace(ui, id, at..at, &new)));
        }
        (what @ ("DeleteText" | "CutText" | "CopyText"), &[Value::I32(start), Value::I32(end)]) => {
            let (range, copies, deletes) = (place(start)..place(end), what != "DeleteText", what != "CopyText");
            run(Box::new(move |ui| {
                if copies && let Some(all) = ui.input_text(id) {
                    let (start, end) = (byte(all, range.start), byte(all, range.end.max(range.start)));
                    let part = all[start..end].to_string();
                    ui.copy_text(&part);
                }
                if deletes {
                    replace(ui, id, range, "");
                }
            }));
            if what == "CopyText" {
                return Ok(vec![]);
            }
        }
        ("PasteText", [Value::I32(at)]) => {
            let at = place(*at);
            run(Box::new(move |ui| {
                ui.focus(id);
                let caret = byte(ui.input_text(id).unwrap_or_default(), at);
                ui.set_input_selection(id, caret..caret);
                ui.edit(EditCommand::Paste);
            }));
        }
        _ => return Err(No::Method),
    }
    Ok(vec![Value::Bool(true)])
}

#[cfg(test)]
mod tests;
