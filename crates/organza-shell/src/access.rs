//! What a window tells a screen reader on every system: a snapshot of the
//! access tree, and the changes between two snapshots.

use organza::hash::FastMap;
use organza::{AccessNode, AccessValue, NodeId, Point, Role, Ui};

/// One thing that changed between two snapshots, for the system to hear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The node is no longer listed.
    Gone(NodeId),
    /// The ids, their order, a parent or a role differ.
    Layout,
    /// The label of the node differs.
    Label(NodeId),
    /// The value of the node differs, a text's label does, or what it opens was opened or closed.
    Value(NodeId),
    /// Other children of the node are selected.
    Selection(NodeId),
    /// The focus moved to the node.
    Focus(NodeId),
}

/// The access tree at one moment, indexed by id and by parent.
#[derive(Default)]
pub struct Snapshot {
    nodes: Vec<AccessNode>,
    by_id: FastMap<NodeId, usize>,
    children: FastMap<Option<NodeId>, Vec<NodeId>>,
}

impl Snapshot {
    /// Makes a snapshot of nodes in tree order, parents before their children.
    pub fn new(nodes: Vec<AccessNode>) -> Self {
        let by_id = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        let mut children: FastMap<Option<NodeId>, Vec<NodeId>> = FastMap::default();
        for n in &nodes {
            children.entry(n.parent).or_default().push(n.id);
        }
        Self { nodes, by_id, children }
    }

    /// All nodes, in tree order.
    pub fn nodes(&self) -> &[AccessNode] {
        &self.nodes
    }

    /// The node with this id, if it is listed.
    pub fn node(&self, id: NodeId) -> Option<&AccessNode> {
        self.by_id.get(&id).map(|&i| &self.nodes[i])
    }

    /// The ids of the children of `parent`, in tree order. None gives the top nodes.
    pub fn children(&self, parent: Option<NodeId>) -> Vec<NodeId> {
        self.children.get(&parent).cloned().unwrap_or_default()
    }

    /// The id of the focused node, if one is focused.
    pub fn focused(&self) -> Option<NodeId> {
        self.nodes.iter().find(|n| n.focused).map(|n| n.id)
    }
}

/// The changes from `old` to `new`, in the order the system needs them: the
/// nodes that went, the layout, the labels, the values, the selections and the focus.
pub fn changes(old: &Snapshot, new: &Snapshot) -> Vec<Change> {
    let mut out: Vec<Change> =
        old.nodes.iter().filter(|n| new.node(n.id).is_none()).map(|n| Change::Gone(n.id)).collect();
    if !same_shape(old, new) {
        out.push(Change::Layout);
    }
    let both = || new.nodes.iter().filter_map(|n| old.node(n.id).map(|o| (o, n)));
    out.extend(both().filter(|(o, n)| o.label != n.label && !is_text_pair(o, n)).map(|(_, n)| Change::Label(n.id)));
    out.extend(
        both()
            .filter(|(o, n)| {
                o.value != n.value || o.expanded != n.expanded || (is_text_pair(o, n) && o.label != n.label)
            })
            .map(|(_, n)| Change::Value(n.id)),
    );
    // A chosen item may come, go or change. The cell of a virtual grid is one node for many items, told by their index.
    let chosen = |s: &Snapshot, n: &AccessNode| s.node(n.id).is_some_and(|o| o.selected && o.index == n.index);
    let came = new.nodes.iter().filter(|n| n.selected && !chosen(old, n));
    let went = old.nodes.iter().filter(|n| n.selected && !chosen(new, n));
    let mut lists: Vec<NodeId> = Vec::new();
    for list in came.chain(went).filter_map(|n| n.parent) {
        if new.node(list).is_some() && !lists.contains(&list) {
            lists.push(list);
        }
    }
    out.extend(lists.into_iter().map(Change::Selection));
    if let Some(id) = new.focused().filter(|&id| old.focused() != Some(id)) {
        out.push(Change::Focus(id));
    }
    out
}

/// The messages that came by themselves between `old` and `new`, which a screen
/// reader says without being asked: the nodes with [`Role::Status`] that are new or have other words.
pub fn said<'a>(old: &'a Snapshot, new: &'a Snapshot) -> impl Iterator<Item = &'a AccessNode> {
    let other = |n: &AccessNode| old.node(n.id).is_none_or(|before| before.label != n.label);
    new.nodes.iter().filter(move |n| n.role == Role::Status && !n.label.is_empty() && other(n))
}

/// Whether two snapshots list the same ids in the same order, with the same parents and roles.
fn same_shape(old: &Snapshot, new: &Snapshot) -> bool {
    old.nodes.len() == new.nodes.len()
        && old.nodes.iter().zip(&new.nodes).all(|(o, n)| o.id == n.id && o.parent == n.parent && o.role == n.role)
}

/// Whether a node is a text in both snapshots, whose label is its value.
fn is_text_pair(old: &AccessNode, new: &AccessNode) -> bool {
    old.role == Role::Text && new.role == Role::Text
}

/// The number of a node and the least and the most it can be. Only the app sets one.
pub fn number_at(ui: &Ui, id: NodeId) -> Option<[f64; 3]> {
    match ui.access(id)?.value {
        AccessValue::Number { now, min, max } => Some([now, min, max].map(f64::from)),
        _ => None,
    }
}

/// Steps the number of the node to the one nearest to `target` that it has.
/// Whether it got there.
pub fn step_to(ui: &mut Ui, id: NodeId, target: f64) -> bool {
    /// More steps than a slider has.
    const MOST_STEPS: usize = 10_000;
    let Some([mut now, min, max]) = number_at(ui, id) else { return false };
    // Not `clamp`, which panics when an app gives them the wrong way round.
    let target = target.min(max).max(min);
    let up = target > now;
    let step = |ui: &mut Ui, up: bool| {
        ui.access_adjust(id, up);
        number_at(ui, id).map(|[now, ..]| now)
    };
    let off = |number: f64| (target - number).abs();
    for _ in 0..MOST_STEPS {
        if off(now) == 0. {
            return true;
        }
        let Some(next) = step(ui, up) else { return false };
        if next == now {
            return true;
        }
        let passed = if up { next > target } else { next < target };
        if passed || off(next) >= off(now) {
            // Back when that is nearer. At an end of the scale a step back is a longer one.
            if off(next) > off(now) && step(ui, !up).is_some_and(|back| off(back) > off(next)) {
                step(ui, up);
            }
            return true;
        }
        now = next;
    }
    false
}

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
    /// Scroll what is around it by so many pages: x to the right, y down.
    Page(Point),
    /// Write this into a field, instead of what is there.
    Text(String),
}

/// Does what a screen reader wants of a node. Returns whether the page did.
pub fn grant(ui: &mut Ui, id: NodeId, wish: Wish) -> bool {
    let focus = |ui: &mut Ui| {
        ui.focus_visible(id);
        ui.focused() == Some(id)
    };
    match wish {
        // What a click does to a field.
        Wish::Press if ui.input_text(id).is_some() => focus(ui),
        Wish::Press => ui.access_press(id),
        Wish::Step { up } => ui.access_adjust(id, up),
        Wish::Number(number) => step_to(ui, id, number),
        Wish::Focus => focus(ui),
        Wish::Show => ui.access_show(id),
        Wish::Page(way) => ui.access_scroll(id, way),
        Wish::Text(text) => ui.access_set_text(id, &text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use organza::text::FakeText;
    use organza::{Rect, Slot, div, size, text, text_input};

    /// Five real node ids, from a page with five children.
    fn ids() -> Vec<NodeId> {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
        let root = ui.root();
        (0..5).map(|_| ui.append(root, div()).unwrap()).collect()
    }

    fn node(id: NodeId, parent: Option<NodeId>, role: Role) -> AccessNode {
        AccessNode {
            id,
            parent,
            role,
            label: String::new(),
            value: AccessValue::None,
            help: String::new(),
            bounds: Rect::default(),
            focusable: false,
            focused: false,
            disabled: false,
            selected: false,
            index: None,
            expanded: None,
            can_press: false,
            can_adjust: false,
        }
    }

    fn snap(nodes: Vec<AccessNode>) -> Snapshot {
        Snapshot::new(nodes)
    }

    #[test]
    fn a_snapshot_finds_its_nodes_and_their_children_in_tree_order() {
        let [a, b, c, d, _] = ids()[..] else { unreachable!() };
        let s = snap(vec![
            node(a, None, Role::Group),
            node(b, Some(a), Role::Button),
            node(c, Some(a), Role::Button),
            node(d, None, Role::Text),
        ]);
        assert_eq!(s.node(b).map(|n| n.role), Some(Role::Button));
        assert_eq!(s.children(None), vec![a, d]);
        assert_eq!(s.children(Some(a)), vec![b, c]);
        assert_eq!(s.children(Some(b)), Vec::<NodeId>::new());
    }

    #[test]
    fn a_missing_node_is_none_and_the_default_snapshot_is_empty() {
        let [a, b, ..] = ids()[..] else { unreachable!() };
        let s = snap(vec![node(a, None, Role::Group)]);
        assert!(s.node(b).is_none());
        let empty = Snapshot::default();
        assert!(empty.node(a).is_none());
        assert_eq!(empty.children(None), Vec::<NodeId>::new());
        assert_eq!(empty.focused(), None);
    }

    #[test]
    fn the_focused_node_is_the_one_with_the_flag() {
        let [a, b, ..] = ids()[..] else { unreachable!() };
        let mut f = node(b, None, Role::Button);
        f.focused = true;
        assert_eq!(snap(vec![node(a, None, Role::Button), f]).focused(), Some(b));
    }

    #[test]
    fn equal_snapshots_give_no_changes() {
        let [a, b, ..] = ids()[..] else { unreachable!() };
        let nodes = vec![node(a, None, Role::Group), node(b, Some(a), Role::Text)];
        assert_eq!(changes(&snap(nodes.clone()), &snap(nodes)), vec![]);
    }

    #[test]
    fn bounds_help_and_flags_alone_give_no_change() {
        let [a, ..] = ids()[..] else { unreachable!() };
        let old = node(a, None, Role::Button);
        let mut new = old.clone();
        new.bounds = Rect::new(1., 2., 3., 4.);
        new.help = "tip".into();
        new.focusable = true;
        new.can_press = true;
        new.can_adjust = true;
        assert_eq!(changes(&snap(vec![old]), &snap(vec![new])), vec![]);
    }

    #[test]
    fn a_node_only_in_the_old_snapshot_is_gone_in_old_order_and_the_layout_moves() {
        let [a, b, c, ..] = ids()[..] else { unreachable!() };
        let old =
            snap(vec![node(a, None, Role::Group), node(b, Some(a), Role::Button), node(c, Some(a), Role::Button)]);
        let new = snap(vec![node(a, None, Role::Group)]);
        assert_eq!(changes(&old, &new), vec![Change::Gone(b), Change::Gone(c), Change::Layout]);
    }

    #[test]
    fn a_node_only_in_the_new_snapshot_is_a_layout_change_and_not_gone() {
        let [a, b, ..] = ids()[..] else { unreachable!() };
        let old = snap(vec![node(a, None, Role::Group)]);
        let new = snap(vec![node(a, None, Role::Group), node(b, Some(a), Role::Button)]);
        assert_eq!(changes(&old, &new), vec![Change::Layout]);
    }

    #[test]
    fn a_different_order_is_a_layout_change() {
        let [a, b, ..] = ids()[..] else { unreachable!() };
        let old = snap(vec![node(a, None, Role::Button), node(b, None, Role::Button)]);
        let new = snap(vec![node(b, None, Role::Button), node(a, None, Role::Button)]);
        assert_eq!(changes(&old, &new), vec![Change::Layout]);
    }

    #[test]
    fn a_different_parent_or_role_is_a_layout_change_and_nothing_else_for_that_node() {
        let [a, b, c, ..] = ids()[..] else { unreachable!() };
        let old = snap(vec![node(a, None, Role::Group), node(b, Some(a), Role::Button), node(c, None, Role::Button)]);
        let moved = node(b, None, Role::Button);
        let new = snap(vec![node(a, None, Role::Group), moved, node(c, None, Role::Link)]);
        assert_eq!(changes(&old, &new), vec![Change::Layout]);
    }

    #[test]
    fn a_changed_label_is_a_label_change_in_new_order() {
        let [a, b, c, ..] = ids()[..] else { unreachable!() };
        let mut old = vec![node(a, None, Role::Button), node(b, None, Role::Button), node(c, None, Role::Button)];
        old.iter_mut().for_each(|n| n.label = "old".into());
        let mut new = old.clone();
        new[0].label = "a".into();
        new[2].label = "c".into();
        assert_eq!(changes(&snap(old), &snap(new)), vec![Change::Label(a), Change::Label(c)]);
    }

    #[test]
    fn a_changed_value_is_a_value_change() {
        let [a, ..] = ids()[..] else { unreachable!() };
        let old = node(a, None, Role::Slider);
        let mut new = old.clone();
        new.value = AccessValue::Number { now: 2., min: 0., max: 4. };
        assert_eq!(changes(&snap(vec![old]), &snap(vec![new])), vec![Change::Value(a)]);
    }

    #[test]
    fn what_opens_or_closes_is_a_value_change() {
        let [a, ..] = ids()[..] else { unreachable!() };
        let at = |open| snap(vec![AccessNode { expanded: Some(open), ..node(a, None, Role::Button) }]);
        assert_eq!(changes(&at(false), &at(true)), vec![Change::Value(a)]);
        assert_eq!(changes(&at(true), &at(true)), vec![]);
    }

    #[test]
    fn a_message_is_said_once_when_it_comes() {
        let [a, b, c, ..] = ids()[..] else { unreachable!() };
        let status = |id, label: &str| AccessNode { label: label.into(), ..node(id, None, Role::Status) };
        let heard = |old: &Snapshot, new: &Snapshot| said(old, new).map(|n| n.label.clone()).collect::<Vec<_>>();
        let (one, two) = (snap(vec![status(a, "Saved")]), snap(vec![status(a, "Saved"), status(b, "Sent")]));
        assert_eq!(heard(&snap(vec![]), &one), ["Saved"]);
        assert_eq!(heard(&one, &two), ["Sent"]);
        assert!(heard(&two, &one).is_empty(), "one that goes is not said");
        let (few, many) = (snap(vec![status(a, "2 found")]), snap(vec![status(a, "9 found")]));
        assert_eq!(heard(&few, &many), ["9 found"], "the words of one that stays are said when they change");
        assert!(heard(&many, &many).is_empty());
        let silent = snap(vec![status(a, ""), node(c, None, Role::Text)]);
        assert!(heard(&snap(vec![]), &silent).is_empty());
    }

    #[test]
    fn items_that_are_selected_give_one_change_of_their_list() {
        let [list, a, b, c, _] = ids()[..] else { unreachable!() };
        let item = |id, on| AccessNode { selected: on, ..node(id, Some(list), Role::ListItem) };
        let page =
            |on: [bool; 3]| snap(vec![node(list, None, Role::List), item(a, on[0]), item(b, on[1]), item(c, on[2])]);
        assert_eq!(changes(&page([true, false, false]), &page([false, false, true])), vec![Change::Selection(list)]);
        assert_eq!(changes(&page([true, false, false]), &page([true, false, false])), vec![]);
    }

    #[test]
    fn a_chosen_item_that_comes_or_goes_changes_the_selection_of_its_list() {
        let [list, a, b, ..] = ids()[..] else { unreachable!() };
        let page = |chosen: &[(NodeId, bool)]| {
            let item = |&(id, on)| AccessNode { selected: on, ..node(id, Some(list), Role::ListItem) };
            snap(std::iter::once(node(list, None, Role::List)).chain(chosen.iter().map(item)).collect())
        };
        let (one, both) = (page(&[(a, false)]), page(&[(a, false), (b, true)]));
        assert_eq!(changes(&one, &both), vec![Change::Layout, Change::Selection(list)]);
        assert_eq!(changes(&both, &one), vec![Change::Gone(b), Change::Layout, Change::Selection(list)]);
        let place = |index| {
            let mut page = page(&[(a, true)]);
            page.nodes[1].index = Some(index);
            page
        };
        assert_eq!(changes(&place(0), &place(99)), vec![Change::Selection(list)], "another item in the same cell");
        assert_eq!(changes(&place(99), &place(99)), vec![]);
        let two = page(&[(a, false), (b, false)]);
        assert_eq!(changes(&one, &two), vec![Change::Layout], "an item that is not chosen changes no selection");
        let gone = [list, b].map(Change::Gone).to_vec();
        let rest = snap(vec![node(a, None, Role::Text)]);
        assert_eq!(changes(&both, &rest)[..2], gone, "a list that went has no selection");
        assert!(!changes(&both, &rest).contains(&Change::Selection(list)));
    }

    #[test]
    fn a_text_with_a_new_label_gets_a_value_change_and_no_label_change() {
        let [a, ..] = ids()[..] else { unreachable!() };
        let mut old = node(a, None, Role::Text);
        old.label = "one".into();
        let mut new = old.clone();
        new.label = "two".into();
        assert_eq!(changes(&snap(vec![old]), &snap(vec![new])), vec![Change::Value(a)]);
    }

    #[test]
    fn a_text_whose_label_and_value_both_change_gets_one_value_change() {
        let [a, ..] = ids()[..] else { unreachable!() };
        let mut old = node(a, None, Role::Text);
        old.label = "one".into();
        let mut new = old.clone();
        new.label = "two".into();
        new.value = AccessValue::Text("two".into());
        assert_eq!(changes(&snap(vec![old]), &snap(vec![new])), vec![Change::Value(a)]);
    }

    #[test]
    fn a_label_change_on_a_node_that_became_a_text_is_not_a_text_change() {
        let [a, ..] = ids()[..] else { unreachable!() };
        let mut old = node(a, None, Role::Button);
        old.label = "one".into();
        let mut new = old.clone();
        new.role = Role::Text;
        new.label = "two".into();
        assert_eq!(changes(&snap(vec![old]), &snap(vec![new])), vec![Change::Layout, Change::Label(a)]);
    }

    #[test]
    fn focus_moves_to_the_new_node_but_losing_it_gives_no_focus_change() {
        let [a, b, ..] = ids()[..] else { unreachable!() };
        let mut was = node(a, None, Role::Button);
        was.focused = true;
        let plain = node(a, None, Role::Button);
        let other = node(b, None, Role::Button);
        let mut now = other.clone();
        now.focused = true;
        assert_eq!(
            changes(&snap(vec![was.clone(), other.clone()]), &snap(vec![plain.clone(), now])),
            vec![Change::Focus(b)]
        );
        assert_eq!(changes(&snap(vec![was]), &snap(vec![plain])), vec![]);
    }

    #[test]
    fn the_changes_come_in_the_order_gone_layout_label_value_focus() {
        let [a, b, c, d, ..] = ids()[..] else { unreachable!() };
        let mut old_a = node(a, None, Role::Button);
        old_a.label = "x".into();
        let mut old_b = node(b, None, Role::Slider);
        old_b.value = AccessValue::Toggled(false);
        let mut gone = node(d, None, Role::Button);
        gone.focused = true;
        let old = snap(vec![old_a.clone(), old_b.clone(), node(c, None, Role::Button), gone]);
        let mut new_a = old_a;
        new_a.label = "y".into();
        let mut new_b = old_b;
        new_b.value = AccessValue::Toggled(true);
        let mut new_c = node(c, None, Role::Button);
        new_c.focused = true;
        let new = snap(vec![new_a, new_b, new_c]);
        assert_eq!(
            changes(&old, &new),
            vec![Change::Gone(d), Change::Layout, Change::Label(a), Change::Value(b), Change::Focus(c)]
        );
    }

    #[test]
    fn what_a_screen_reader_wants_is_done() {
        let (field, area, last) = (Slot::default(), Slot::default(), Slot::default());
        let rows = (0..10).map(|i| div().h(20.).flex_shrink_0().child(text(format!("Row {i}"))));
        let rows = div().flex_col().children(rows).child(text("Last").slot(&last));
        let page = div()
            .flex_col()
            .child(text_input("").w(100.).h(20.).slot(&field))
            .child(div().h(40.).flex_shrink_0().overflow_y_scroll().slot(&area).child(rows));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 100.), 1., page);
        ui.prepare();
        let (field, area, last) = (field.get().unwrap(), area.get().unwrap(), last.get().unwrap());
        assert!(grant(&mut ui, field, Wish::Press));
        assert_eq!(ui.focused(), Some(field));
        assert!(grant(&mut ui, field, Wish::Text("Ada".into())));
        assert_eq!(ui.input_text(field), Some("Ada"));
        assert!(!grant(&mut ui, last, Wish::Press), "it is no button");
        assert!(grant(&mut ui, last, Wish::Show));
        let end = ui.scroll_y(area).unwrap();
        assert!(end > 0.);
        let page = |y| Wish::Page(Point { x: 0., y });
        assert!(!grant(&mut ui, last, page(1.)), "there is nothing further down");
        assert!(grant(&mut ui, last, page(-1.)));
        assert!(ui.scroll_y(area).unwrap() < end);
        assert!(!grant(&mut ui, field, page(1.)), "nothing around it scrolls");
    }
}
