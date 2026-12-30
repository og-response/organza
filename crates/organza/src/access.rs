//! The access tree: what a screen reader needs to know about the page. The
//! app sets a role, a label, a value or a help text on a node, and the core
//! lists the nodes on request. A node with none of these costs one pointer.

use crate::el::El;
use crate::focus::Key;
use crate::geom::{Point, Rect};
use crate::input::KeyModifiers;
use crate::order::sort_by_key;
use crate::scroll_metrics::ScrollMetrics;
use crate::style;
use crate::tree::{NONE, NodeId, Ui};

/// What a node is, to a screen reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A box that holds other nodes.
    Group,
    /// A control that is pressed.
    Button,
    /// A control that is checked or not.
    CheckBox,
    /// A control that is on or off, like a light switch.
    Switch,
    /// A control that sets a number between a minimum and a maximum.
    Slider,
    /// A control that shows one choice and opens a list of them.
    PopUpButton,
    /// A list of choices, opened by a control.
    Menu,
    /// One choice in a menu.
    MenuItem,
    /// A panel that asks the user something and blocks the page.
    Dialog,
    /// Items one under the other or side by side, such as files or messages.
    List,
    /// One item of a list. What is under it is listed only when it holds a
    /// focusable node, a clickable node or a node with a role.
    ListItem,
    /// A picture.
    Image,
    /// A run of text.
    Text,
    /// A title that starts a section.
    Heading,
    /// A control that opens another place.
    Link,
    /// A box that takes one line of text.
    TextField,
    /// A box that takes several lines of text.
    TextArea,
    /// Tabs side by side, of which one shows its page.
    TabList,
    /// One tab of a [`Role::TabList`]. Its value is whether its page shows.
    Tab,
    /// Radio buttons, of which one is chosen.
    RadioGroup,
    /// One choice of a [`Role::RadioGroup`]. Its value is whether it is the chosen one.
    RadioButton,
    /// How far something has come, which the user does not set. Without a value it is busy, and nobody knows for how long.
    Progress,
    /// A short message that comes by itself, such as "Saved".
    Status,
    /// A box that takes a password: a text input with [`El::password`]. It has no value, so nobody reads the text.
    PasswordField,
}

/// The value of a node: what it holds or how far it is set.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum AccessValue {
    /// No value.
    #[default]
    None,
    /// Whether a checkbox, a switch or a menu item is on, or a tab or a radio button is the chosen one.
    Toggled(bool),
    /// A number, with the least and the most it can be.
    Number {
        /// The current number.
        now: f32,
        /// The least it can be.
        min: f32,
        /// The most it can be.
        max: f32,
    },
    /// Text, such as the text of an input or the chosen option.
    Text(String),
}

/// What the app says about a node. Each field left unset is worked out by
/// the core, or left empty.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Access {
    /// The role. Unset, the core picks one from the node.
    pub role: Option<Role>,
    /// The name a screen reader says. An empty label is a label too.
    pub label: Option<String>,
    /// The value. `AccessValue::None` leaves the core to work it out.
    pub value: AccessValue,
    /// A longer text about the node, such as a tooltip.
    pub help: Option<String>,
    /// Whether the node, and all it holds, is left out of the tree.
    pub hidden: bool,
    /// Whether the node is shown but cannot be used now. It takes no press.
    pub disabled: bool,
    /// Whether the node is one of those chosen in its list.
    pub selected: bool,
    /// The place of the node among all items of its list, from 0, when only
    /// some of them are nodes. A list is read in this order.
    pub index: Option<usize>,
    /// Whether what the node opens and closes on the page is open, such as the
    /// section under a title. None for a node that opens nothing.
    pub expanded: Option<bool>,
}

/// A node of the access tree, as a screen reader sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessNode {
    /// The node's id.
    pub id: NodeId,
    /// The nearest node above this one in the tree that is listed, if any.
    pub parent: Option<NodeId>,
    /// The role.
    pub role: Role,
    /// The name a screen reader says. Empty when there is none.
    pub label: String,
    /// The value.
    pub value: AccessValue,
    /// The help text. Empty when there is none.
    pub help: String,
    /// Where the node is drawn in the window, in logical pixels.
    pub bounds: Rect,
    /// Whether the node can take the keyboard focus.
    pub focusable: bool,
    /// Whether the node has the keyboard focus.
    pub focused: bool,
    /// Whether the node is shown but cannot be used now.
    pub disabled: bool,
    /// Whether the node is one of those chosen in its list.
    pub selected: bool,
    /// The place of the node among all items of its list, if the app or the
    /// list says so.
    pub index: Option<usize>,
    /// Whether what the node opens and closes on the page is open, if it does that.
    pub expanded: Option<bool>,
    /// Whether [`Ui::access_press`] clicks or presses the node.
    pub can_press: bool,
    /// Whether [`Ui::access_adjust`] changes the node.
    pub can_adjust: bool,
}

impl El {
    /// What was set on the element for a screen reader, if anything. [`Ui::access`] says it of a node.
    pub fn access(&self) -> Option<&Access> {
        self.0.access.as_deref()
    }

    /// Sets the role of the node.
    pub fn role(mut self, role: Role) -> Self {
        self.0.access.get_or_insert_default().role = Some(role);
        self
    }

    /// Sets the label of the node, the name a screen reader says.
    pub fn access_label(mut self, label: impl Into<String>) -> Self {
        self.0.access.get_or_insert_default().label = Some(label.into());
        self
    }

    /// Sets the value of the node.
    pub fn access_value(mut self, value: AccessValue) -> Self {
        self.0.access.get_or_insert_default().value = value;
        self
    }

    /// Sets the help text of the node.
    pub fn access_help(mut self, help: impl Into<String>) -> Self {
        self.0.access.get_or_insert_default().help = Some(help.into());
        self
    }

    /// Leaves the node, and all it holds, out of the access tree.
    pub fn access_hidden(mut self) -> Self {
        self.0.access.get_or_insert_default().hidden = true;
        self
    }

    /// Tells a screen reader that the node cannot be used now. It changes
    /// neither the look nor the handlers: [`El::disabled`] turns them off too.
    pub fn access_disabled(mut self) -> Self {
        self.0.access.get_or_insert_default().disabled = true;
        self
    }

    /// Tells a screen reader whether the node is chosen in its list.
    pub fn access_selected(mut self, selected: bool) -> Self {
        self.0.access.get_or_insert_default().selected = selected;
        self
    }

    /// Tells a screen reader that the node opens and closes something on the
    /// page, and whether that is open.
    pub fn access_expanded(mut self, expanded: bool) -> Self {
        self.0.access.get_or_insert_default().expanded = Some(expanded);
        self
    }
}

impl Ui {
    /// What the app set on the node, if anything.
    pub fn access(&self, id: NodeId) -> Option<&Access> {
        let n = self.resolve(id)?;
        self.nodes[n as usize].rare.access.as_deref()
    }

    /// Changes what the app says about the node. Does nothing for a stale id.
    /// A change asks for a frame, and lays out and encodes nothing.
    pub fn set_access(&mut self, id: NodeId, change: impl FnOnce(&mut Access)) {
        let Some(n) = self.resolve(id) else { return };
        let access = self.nodes[n as usize].rare.access.get_or_insert_with(Default::default);
        let before = access.clone();
        change(access);
        if *access != before {
            self.request_frame();
        }
    }

    /// The nodes a screen reader sees, parents before their children. With a
    /// modal open only the modal and the overlays above it are listed.
    pub fn access_tree(&self) -> Vec<AccessNode> {
        let mut out = Vec::new();
        if self.open_overlays.iter().any(|o| o.modal) {
            for root in self.focus_roots() {
                self.list(root, None, &mut out);
            }
        } else {
            self.list(self.root, None, &mut out);
            self.list(self.overlay_host, None, &mut out);
        }
        out
    }

    /// The node of the access tree under `p`: the node [`Ui::hit_test`] finds
    /// there, or its nearest ancestor that is listed. A disabled node is found
    /// too, as a screen reader says that it is. None when there is none.
    /// Changes nothing.
    pub fn access_at(&self, p: Point) -> Option<NodeId> {
        let tree = self.access_tree();
        let mut id = self.id(self.node_at(p)?);
        loop {
            if tree.iter().any(|a| a.id == id) {
                return Some(id);
            }
            id = self.parent(id)?;
        }
    }

    /// Clicks the node, as Enter does on the focused node, without moving the
    /// focus. A control or a [`Role::ListItem`] that has an `on_press` and no
    /// `on_click` gets a single press of the primary button in its middle.
    /// Returns whether the node was clicked, or its `on_press` used the press;
    /// false for one that is not in the access tree or cannot be pressed.
    /// [`Ui::modifiers`] gives none while the handlers run: a key held then
    /// belongs to the shortcut of a screen reader.
    pub fn access_press(&mut self, id: NodeId) -> bool {
        self.catch_up();
        let Some(n) = self.listed_with(id, |a| a.can_press) else { return false };
        self.with_modifiers(KeyModifiers::default(), |ui| ui.click(n) || ui.press_middle(n))
    }

    /// Adjusts a slider in the access tree up (`up`) or down, by the key its
    /// own handler reads. Returns whether that handler used the key. Like
    /// [`Ui::access_press`], it holds no modifier keys.
    pub fn access_adjust(&mut self, id: NodeId, up: bool) -> bool {
        self.catch_up();
        let Some(n) = self.listed_with(id, |a| a.can_adjust) else { return false };
        let key = Key { name: if up { "right" } else { "left" }.into(), ..Default::default() };
        self.with_modifiers(key.modifiers(), |ui| {
            ui.call_handler(n, |h| &mut h.on_key, |ui, id, h| h(ui, id, &key)) == Some(true)
        })
    }

    /// Scrolls each scroll container around the node until the node is inside
    /// it, as a screen reader wants for the node it has come to. The focus stays
    /// where it is. Returns whether the node is in the access tree.
    pub fn access_show(&mut self, id: NodeId) -> bool {
        self.catch_up();
        let Some(n) = self.listed_with(id, |_| true) else { return false };
        self.scroll_into_view(n);
        true
    }

    /// Scrolls the nearest scroll container that holds the node, or is it, and
    /// can go that way: by `pages` times nine tenths of what it shows, x to the
    /// right and y down. Returns whether one moved.
    pub fn access_scroll(&mut self, id: NodeId, pages: Point) -> bool {
        self.catch_up();
        let Some(mut n) = self.listed_with(id, |_| true) else { return false };
        while n != NONE {
            if let Some(metrics) = self.metrics_of(n) {
                let ScrollMetrics { offset, view, .. } = metrics;
                let to = Point { x: offset.x + pages.x * view.w * 0.9, y: offset.y + pages.y * view.h * 0.9 };
                self.set_scroll(self.id(n), to);
                if self.metrics_of(n) != Some(metrics) {
                    return true;
                }
            }
            n = self.nodes[n as usize].parent;
        }
        false
    }

    /// Replaces the whole text of a text input in the access tree, as typing
    /// does: the caret goes to the end and `on_change` is called once when the
    /// text changed. Returns whether the input is in the tree and not disabled.
    pub fn access_set_text(&mut self, id: NodeId, text: &str) -> bool {
        self.catch_up();
        let Some(n) = self.listed_with(id, |a| !a.disabled) else { return false };
        if self.nodes[n as usize].rare.input.is_none() {
            return false;
        }
        if self.replace_input_text_as_step(n, text) {
            self.fire(n, |i| &mut i.on_change);
        }
        true
    }

    /// The node `id` when it is in the access tree and `ok` accepts its entry.
    fn listed_with(&self, id: NodeId, ok: impl Fn(&AccessNode) -> bool) -> Option<u32> {
        let n = self.resolve(id)?;
        self.access_tree().iter().any(|a| a.id == id && ok(a)).then_some(n)
    }

    /// Lists node `n` if it has a role, then its children under it. `parent`
    /// is the nearest listed ancestor.
    fn list(&self, n: u32, parent: Option<NodeId>, out: &mut Vec<AccessNode>) {
        if !self.access_shown(n) {
            return;
        }
        let mut inside = parent;
        if let Some(role) = self.access_role(n) {
            out.push(self.access_node(n, parent, role));
            if self.is_leaf(n, role) {
                return;
            }
            inside = Some(self.id(n));
        }
        let (mut children, mut placed) = (self.access_children(n), Vec::new());
        let index = |&c: &u32| self.access_of(c).and_then(|a| a.index);
        if children.iter().any(|c| index(c).is_some()) {
            // The nodes of a virtual grid are in no order. A child with no place stays before those with one.
            placed.extend(children);
            sort_by_key(&mut placed, |c| index(c).map_or(0, |place| place as u64 + 1));
            children = &placed;
        }
        for &c in children {
            self.list(c, inside, out);
        }
    }

    /// Whether nothing under `n` is listed.
    fn is_leaf(&self, n: u32, role: Role) -> bool {
        match role {
            Role::Group | Role::Menu | Role::Dialog | Role::List | Role::TabList | Role::RadioGroup => false,
            Role::ListItem | Role::Status => !self.holds_target(n),
            _ => true,
        }
    }

    /// The children that can be listed: all but the field of a text input.
    fn access_children(&self, n: u32) -> &[u32] {
        let node = &self.nodes[n as usize];
        let skip = usize::from(node.rare.input.is_some());
        node.children.get(skip..).unwrap_or_default()
    }

    /// Whether `n` is skipped with all it holds: hidden, access-hidden or not drawable.
    fn access_shown(&self, n: u32) -> bool {
        let node = &self.nodes[n as usize];
        node.style.display != style::Display::None
            && !self.access_of(n).is_some_and(|a| a.hidden)
            && node.paint.transform.is_drawable()
    }

    fn access_of(&self, n: u32) -> Option<&Access> {
        self.nodes[n as usize].rare.access.as_deref()
    }

    /// Whether `n` is the page's root, the page itself or the overlay host:
    /// exposed only with a role or a label.
    fn is_root_like(&self, n: u32) -> bool {
        n == self.root || n == self.page || n == self.overlay_host
    }

    fn has_on_click(&self, n: u32) -> bool {
        self.nodes[n as usize].rare.handlers.as_ref().is_some_and(|h| h.on_click.is_some())
    }

    /// Whether `n` is something to press, by its role, and has an `on_press` for it.
    fn is_pressed_at_once(&self, n: u32, role: Role) -> bool {
        let pressed = match role {
            Role::Button
            | Role::CheckBox
            | Role::Switch
            | Role::PopUpButton
            | Role::MenuItem
            | Role::ListItem
            | Role::Link
            | Role::Tab
            | Role::RadioButton => true,
            Role::Group
            | Role::Slider
            | Role::Menu
            | Role::Dialog
            | Role::List
            | Role::Image
            | Role::Text
            | Role::Heading
            | Role::TextField
            | Role::TextArea
            | Role::TabList
            | Role::RadioGroup
            | Role::Progress
            | Role::Status
            | Role::PasswordField => false,
        };
        pressed && self.nodes[n as usize].rare.handlers.as_ref().is_some_and(|h| h.on_press.is_some())
    }

    fn has_on_key(&self, n: u32) -> bool {
        self.nodes[n as usize].rare.handlers.as_ref().is_some_and(|h| h.on_key.is_some())
    }

    /// Whether `n` is a password input. No role and no value that the app sets makes it another one.
    fn is_password_input(&self, n: u32) -> bool {
        self.nodes[n as usize].rare.input.as_deref().is_some_and(|i| i.password)
    }

    /// The role of `n` if it is listed. The order is: a PasswordField for a password input; the set role; for the
    /// page root and the overlay host, a Group when labelled and else none;
    /// a Text for a text node with text; a TextField or TextArea for a text
    /// input; a Button for an `on_click`, or a Group when it holds a target;
    /// a Group for a label or focus. Other nodes are not listed.
    fn access_role(&self, n: u32) -> Option<Role> {
        if self.is_password_input(n) {
            return Some(Role::PasswordField);
        }
        if let Some(role) = self.access_of(n).and_then(|a| a.role) {
            return Some(role);
        }
        if self.is_root_like(n) {
            return self.access_of(n).is_some_and(|a| a.label.is_some()).then_some(Role::Group);
        }
        let node = &self.nodes[n as usize];
        if self.own_text(n).is_some_and(|t| !t.is_empty()) {
            return Some(Role::Text);
        }
        if let Some(input) = node.rare.input.as_deref() {
            return Some(if input.multiline { Role::TextArea } else { Role::TextField });
        }
        if self.has_on_click(n) {
            return Some(if self.holds_target(n) { Role::Group } else { Role::Button });
        }
        let labelled = self.access_of(n).is_some_and(|a| a.label.is_some());
        (labelled || node.focusable).then_some(Role::Group)
    }

    /// Whether a shown node under `n` is focusable, clickable or has a set role.
    fn holds_target(&self, n: u32) -> bool {
        self.access_children(n).iter().any(|&c| self.access_shown(c) && (self.is_target(c) || self.holds_target(c)))
    }

    fn is_target(&self, n: u32) -> bool {
        self.nodes[n as usize].focusable || self.has_on_click(n) || self.access_of(n).is_some_and(|a| a.role.is_some())
    }

    fn access_node(&self, n: u32, parent: Option<NodeId>, role: Role) -> AccessNode {
        let node = &self.nodes[n as usize];
        let id = self.id(n);
        let (disabled, selected, index, expanded) =
            self.access_of(n).map_or((false, false, None, None), |a| (a.disabled, a.selected, a.index, a.expanded));
        let off = self.is_disabled(n);
        let disabled = disabled || off;
        AccessNode {
            id,
            parent,
            role,
            label: self.access_label(n, role),
            value: self.access_value(n, role),
            help: self.access_help(n, role),
            bounds: self.drawn_bounds(id).unwrap_or_default(),
            focusable: node.focusable && !off,
            focused: self.focused == n,
            disabled,
            selected,
            index,
            expanded,
            can_press: !disabled && (self.has_on_click(n) || self.is_pressed_at_once(n, role)),
            can_adjust: !disabled && role == Role::Slider && self.has_on_key(n),
        }
    }

    /// What the app set on the box around `n`: a widget with a field in it, such as a number field, is named by its box.
    fn access_around(&self, n: u32) -> Option<&Access> {
        self.nodes.get(self.nodes[n as usize].parent as usize)?.rare.access.as_deref()
    }

    /// The help text: the set one, else for a text input that of the box around it.
    fn access_help(&self, n: u32, role: Role) -> String {
        let own = self.access_of(n).and_then(|a| a.help.clone());
        let around = || match role {
            Role::TextField | Role::TextArea | Role::PasswordField => self.access_around(n)?.help.clone(),
            _ => None,
        };
        own.or_else(around).unwrap_or_default()
    }

    /// The label: the set one, else the role's rule for the texts.
    fn access_label(&self, n: u32, role: Role) -> String {
        if let Some(label) = self.access_of(n).and_then(|a| a.label.clone()) {
            return label;
        }
        match role {
            Role::Text => self.own_text(n).unwrap_or_default().to_string(),
            Role::TextField | Role::TextArea | Role::PasswordField => {
                let hint = self.nodes[n as usize].rare.input.as_deref().and_then(|i| i.placeholder.clone());
                hint.or_else(|| self.access_around(n)?.label.clone()).unwrap_or_default()
            }
            Role::Button
            | Role::CheckBox
            | Role::Switch
            | Role::MenuItem
            | Role::ListItem
            | Role::Heading
            | Role::Link
            | Role::Image
            | Role::Tab
            | Role::RadioButton
            | Role::Status => self.own_text(n).map_or_else(|| self.shown_texts(n), str::to_string),
            _ => String::new(),
        }
    }

    /// The value: none for a password input, the set one, else the role's rule.
    fn access_value(&self, n: u32, role: Role) -> AccessValue {
        if self.is_password_input(n) {
            return AccessValue::None;
        }
        match self.access_of(n).map(|a| &a.value) {
            Some(v) if *v != AccessValue::None => return v.clone(),
            _ => {}
        }
        match role {
            Role::TextField | Role::TextArea => self.nodes[n as usize]
                .rare
                .input
                .as_deref()
                .map_or(AccessValue::None, |i| AccessValue::Text(i.edit.text.clone())),
            Role::PopUpButton => match self.shown_texts(n) {
                t if t.is_empty() => AccessValue::None,
                t => AccessValue::Text(t),
            },
            _ => AccessValue::None,
        }
    }

    /// The text a node holds itself, if it is a text node.
    fn own_text(&self, n: u32) -> Option<&str> {
        self.nodes[n as usize].text.as_deref().map(|t| &*t.text)
    }

    /// The non-empty texts of the shown, not access-hidden nodes under `n`, in
    /// tree order, joined by one space.
    fn shown_texts(&self, n: u32) -> String {
        let mut texts = Vec::new();
        self.collect_texts(n, &mut texts);
        texts.join(" ")
    }

    fn collect_texts<'a>(&'a self, n: u32, out: &mut Vec<&'a str>) {
        for &c in self.access_children(n) {
            if !self.access_shown(c) {
                continue;
            }
            out.extend(self.own_text(c).filter(|t| !t.is_empty()));
            self.collect_texts(c, out);
        }
    }
}
