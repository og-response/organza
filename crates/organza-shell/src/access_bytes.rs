//! The access tree for a system whose side of it is in another language: the script of a browser, and Java on Android.
//!
//! The tree goes over whole, as bytes, and only when something in it differs. The other side keeps an element for each
//! node, finds what changed, and answers with the number of a node and what the user wants of it.

use organza::{AccessNode, AccessValue, NodeId, Rect, Role, Ui};

use crate::access::step_to;

/// What a screen reader wants of a node.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    /// Click it, or press it.
    Press,
    /// Set a slider a step higher, or lower.
    Step {
        /// Whether it goes up.
        up: bool,
    },
    /// Set a slider to the number that it has nearest to this.
    Number(f64),
    /// Give it the keyboard.
    Focus,
    /// Scroll to it: the reader has come to it.
    Show,
    /// Write this into a field, instead of what is there.
    Text(String),
}

/// What the other side knows of the page.
#[derive(Default)]
pub struct AccessBytes {
    ids: Vec<NodeId>,
    bytes: Vec<u8>,
}

/// How many numbers there are for each node.
const NUMBERS: usize = 16;

impl AccessBytes {
    /// Looks at the page. Returns the tree as bytes when they are others than the last time.
    ///
    /// All numbers have 4 bytes, the lowest first. The first one says how many nodes there are, parents before their
    /// children. Each node has 16: its id in two parts, the place of its parent in this list or -1, its role in the
    /// order of [`Role`], its [flags](flags), its place among all items of its list or -1, then as `f32` its left and
    /// top edge, its width and height in logical pixels as far as it is seen, and its number with the least and the most it can be, and last
    /// how many bytes its label, its value and its help have. These texts follow after all of the nodes, in UTF-8.
    pub fn changed(&mut self, ui: &Ui) -> Option<&[u8]> {
        let nodes = ui.access_tree();
        let bytes = to_bytes(&nodes, |id| ui.seen_bounds(id));
        if bytes == self.bytes {
            return None;
        }
        self.ids = nodes.iter().map(|node| node.id).collect();
        self.bytes = bytes;
        Some(&self.bytes)
    }

    /// Forgets what the other side knows: it wants all of it again.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// Does what a screen reader wants of the node with this number. Returns whether the page did.
    pub fn grant(&self, ui: &mut Ui, id: u64, wish: Wish) -> bool {
        let Some(&id) = self.ids.iter().find(|known| known.to_bits() == id) else { return false };
        match wish {
            Wish::Press => {
                // A click on a field gives it the keyboard, and it has no other handler for that.
                let is_field = ui.input_text(id).is_some();
                if is_field { focus(ui, id) } else { ui.access_press(id) }
            }
            Wish::Step { up } => ui.access_adjust(id, up),
            Wish::Number(number) => step_to(ui, id, number),
            Wish::Focus => focus(ui, id),
            Wish::Show => ui.access_show(id),
            Wish::Text(text) => ui.access_set_text(id, &text),
        }
    }
}

fn focus(ui: &mut Ui, id: NodeId) -> bool {
    ui.focus_visible(id);
    ui.focused() == Some(id)
}

/// What is so of a node, each a bit of one number.
pub mod flags {
    /// It can take the keyboard.
    pub const FOCUSABLE: u32 = 1;
    /// It has the keyboard.
    pub const FOCUSED: u32 = 1 << 1;
    /// It cannot be used now.
    pub const DISABLED: u32 = 1 << 2;
    /// It is one of those chosen in its list.
    pub const SELECTED: u32 = 1 << 3;
    /// It can be pressed.
    pub const PRESSES: u32 = 1 << 4;
    /// It can be set higher and lower.
    pub const STEPS: u32 = 1 << 5;
    /// It opens something on the page, or closes it.
    pub const OPENS: u32 = 1 << 6;
    /// What it opens is open.
    pub const OPEN: u32 = 1 << 7;
    /// It is on or off.
    pub const TOGGLES: u32 = 1 << 8;
    /// It is on.
    pub const ON: u32 = 1 << 9;
    /// It has a number.
    pub const HAS_NUMBER: u32 = 1 << 10;
    /// It has a value that is a text, which may be empty.
    pub const HAS_TEXT: u32 = 1 << 11;
    /// Nothing of it is seen: it is scrolled away.
    pub const AWAY: u32 = 1 << 12;
}

fn flags_of(node: &AccessNode) -> u32 {
    let value = match node.value {
        AccessValue::None => 0,
        AccessValue::Toggled(on) => flags::TOGGLES | if on { flags::ON } else { 0 },
        AccessValue::Number { .. } => flags::HAS_NUMBER,
        AccessValue::Text(_) => flags::HAS_TEXT,
    };
    [
        (node.focusable, flags::FOCUSABLE),
        (node.focused, flags::FOCUSED),
        (node.disabled, flags::DISABLED),
        (node.selected, flags::SELECTED),
        (node.can_press, flags::PRESSES),
        (node.can_adjust, flags::STEPS),
        (node.expanded.is_some(), flags::OPENS),
        (node.expanded == Some(true), flags::OPEN),
    ]
    .into_iter()
    .filter(|(is_so, _)| *is_so)
    .fold(value, |all, (_, bit)| all | bit)
}

/// The number of a role. The other sides have a list in the same order.
fn number_of(role: Role) -> u32 {
    match role {
        Role::Group => 0,
        Role::Button => 1,
        Role::CheckBox => 2,
        Role::Switch => 3,
        Role::Slider => 4,
        Role::PopUpButton => 5,
        Role::Menu => 6,
        Role::MenuItem => 7,
        Role::Dialog => 8,
        Role::List => 9,
        Role::ListItem => 10,
        Role::Image => 11,
        Role::Text => 12,
        Role::Heading => 13,
        Role::Link => 14,
        Role::TextField => 15,
        Role::TextArea => 16,
        Role::TabList => 17,
        Role::Tab => 18,
        Role::RadioGroup => 19,
        Role::RadioButton => 20,
        Role::Progress => 21,
        Role::Status => 22,
    }
}

/// `seen` gives the part of a node that is not scrolled away. The place of one that is, is where it would be.
fn to_bytes(nodes: &[AccessNode], seen: impl Fn(NodeId) -> Option<Rect>) -> Vec<u8> {
    let place = |place: Option<usize>| place.and_then(|at| i32::try_from(at).ok()).unwrap_or(-1) as u32;
    let mut bytes = Vec::with_capacity(4 + nodes.len() * NUMBERS * 4);
    let mut texts = Vec::new();
    bytes.extend((nodes.len() as u32).to_le_bytes());
    for (at, node) in nodes.iter().enumerate() {
        // It is near: a parent comes before its children.
        let parent = node.parent.and_then(|id| nodes[..at].iter().rposition(|other| other.id == id));
        let (now, min, max) = match node.value {
            AccessValue::Number { now, min, max } => (now, min, max),
            _ => (0., 0., 0.),
        };
        let value = match &node.value {
            AccessValue::Text(text) => text.as_str(),
            _ => "",
        };
        let id = node.id.to_bits();
        let (b, away) = seen(node.id).map_or((node.bounds, flags::AWAY), |part| (part, 0));
        let numbers: [u32; NUMBERS] = [
            id as u32,
            (id >> 32) as u32,
            place(parent),
            number_of(node.role),
            flags_of(node) | away,
            place(node.index),
            b.x.to_bits(),
            b.y.to_bits(),
            b.w.to_bits(),
            b.h.to_bits(),
            now.to_bits(),
            min.to_bits(),
            max.to_bits(),
            node.label.len() as u32,
            value.len() as u32,
            node.help.len() as u32,
        ];
        bytes.extend(numbers.into_iter().flat_map(u32::to_le_bytes));
        texts.extend([&node.label, value, &node.help].into_iter().flat_map(str::bytes));
    }
    bytes.extend(texts);
    bytes
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{Slot, div, size, text, text_input};

    use super::*;

    fn page(build: impl FnOnce() -> organza::El) -> Ui {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 100.), 1., div().size_full());
        ui.append(ui.root(), build());
        ui.prepare();
        ui
    }

    fn number(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at * 4..][..4].try_into().unwrap())
    }

    #[test]
    fn a_node_is_sixteen_numbers_and_three_texts() {
        let ui = page(|| {
            div().role(Role::List).access_label("Größe").w(100.).h(40.).child(
                div()
                    .role(Role::Slider)
                    .access_value(AccessValue::Number { now: 3., min: 1., max: 9. })
                    .access_help("how much")
                    .focusable()
                    .w(50.)
                    .h(10.),
            )
        });
        let nodes = ui.access_tree();
        let mut told = AccessBytes::default();
        let bytes = told.changed(&ui).unwrap().to_vec();
        assert_eq!(number(&bytes, 0), 2);
        let node = |i: usize, at: usize| number(&bytes, 1 + i * NUMBERS + at);
        assert_eq!(u64::from(node(1, 0)) | u64::from(node(1, 1)) << 32, nodes[1].id.to_bits());
        assert_eq!([node(0, 2) as i32, node(1, 2) as i32], [-1, 0], "the parents");
        assert_eq!([node(0, 3), node(1, 3)], [9, 4], "the roles");
        assert_eq!(node(1, 4), flags::FOCUSABLE | flags::HAS_NUMBER);
        assert_eq!(node(1, 5) as i32, -1);
        assert_eq!([8, 9, 10, 11, 12].map(|at| f32::from_bits(node(1, at))), [50., 10., 3., 1., 9.]);
        assert_eq!([node(0, 13), node(0, 14), node(1, 15)], [7, 0, 8], "the texts are counted in bytes");
        assert_eq!(&bytes[4 + 2 * NUMBERS * 4..], "Größehow much".as_bytes());
    }

    #[test]
    fn bytes_come_only_when_something_differs() {
        let label = Slot::default();
        let mut ui = page(|| div().child(text("One").slot(&label)));
        let mut told = AccessBytes::default();
        assert!(told.changed(&ui).is_some());
        assert!(told.changed(&ui).is_none());
        ui.set_text(label.get().unwrap(), "Two");
        assert!(told.changed(&ui).is_some());
        told.forget();
        assert!(told.changed(&ui).is_some());
    }

    #[test]
    fn a_wish_is_granted_to_a_node_that_was_told_of() {
        let (field, area, last) = (Slot::default(), Slot::default(), Slot::default());
        let mut ui = page(|| {
            let rows = (0..10).map(|i| div().h(20.).flex_shrink_0().child(text(format!("Row {i}"))));
            div()
                .flex_col()
                .child(text_input("").w(100.).h(20.).slot(&field))
                .child(div().role(Role::Button).on_click(|ui, id| ui.set_access(id, |a| a.label = Some("hit".into()))))
                .child(
                    div()
                        .h(40.)
                        .flex_shrink_0()
                        .overflow_y_scroll()
                        .slot(&area)
                        .child(div().flex_col().children(rows).child(text("Last").slot(&last))),
                )
        });
        let button = ui.access_tree().into_iter().find(|n| n.role == Role::Button).unwrap().id;
        let mut told = AccessBytes::default();
        assert!(!told.grant(&mut ui, button.to_bits(), Wish::Press), "it was not told of");
        told.changed(&ui);
        assert!(told.grant(&mut ui, button.to_bits(), Wish::Press));
        assert_eq!(ui.access(button).unwrap().label.as_deref(), Some("hit"));
        let input = field.get().unwrap();
        assert!(told.grant(&mut ui, input.to_bits(), Wish::Press));
        assert_eq!(ui.focused(), Some(input));
        assert!(told.grant(&mut ui, input.to_bits(), Wish::Text("Ada".into())));
        assert_eq!(ui.input_text(input), Some("Ada"));
        assert!(told.grant(&mut ui, last.get().unwrap().to_bits(), Wish::Show));
        assert!(ui.scroll_y(area.get().unwrap()).unwrap() > 0.);
        assert!(!told.grant(&mut ui, u64::MAX, Wish::Focus));
    }
}
