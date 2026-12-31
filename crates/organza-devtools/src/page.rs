//! The page in words: what a screen reader finds on it, and what one node is.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use organza::style::Style;
use organza::{AccessNode, AccessValue, Color, NodeId, Paint, Rect, Role, Ui};

/// How many characters of a label or a value an outline shows.
const LONG: usize = 200;
/// How many lines an outline has at most.
const LINES: usize = 1000;

/// The short names of the nodes, `e1`, `e2` and so on. A node keeps its name, and no other one ever gets it.
#[derive(Default)]
pub struct Names {
    nodes: Vec<NodeId>,
    numbers: HashMap<NodeId, usize>,
}

impl Names {
    /// The name of `id`, which is a new one the first time.
    pub fn of(&mut self, id: NodeId) -> String {
        let number = *self.numbers.entry(id).or_insert_with(|| {
            self.nodes.push(id);
            self.nodes.len()
        });
        format!("e{number}")
    }

    /// The node with this name, which may be gone from the page by now.
    pub fn node(&self, name: &str) -> Option<NodeId> {
        let number: usize = name.strip_prefix('e')?.parse().ok()?;
        self.nodes.get(number.checked_sub(1)?).copied()
    }
}

/// The page as an outline: a line for each node that a screen reader finds, under the one that holds it.
pub fn outline(ui: &Ui, names: &mut Names) -> String {
    let nodes = ui.access_tree();
    let mut depths: HashMap<NodeId, usize> = HashMap::new();
    let mut out = String::new();
    for node in nodes.iter().take(LINES) {
        let depth = node.parent.and_then(|parent| depths.get(&parent)).map_or(0, |depth| depth + 1);
        depths.insert(node.id, depth);
        let _ = writeln!(out, "{}- {}", "  ".repeat(depth), line(ui, names, node));
    }
    if nodes.len() > LINES {
        let _ = writeln!(out, "({} more are not listed)", nodes.len() - LINES);
    }
    if nodes.is_empty() {
        out.push_str("(nothing that a screen reader finds)\n");
    }
    out
}

/// What the outline says about a node.
pub fn line(ui: &Ui, names: &mut Names, node: &AccessNode) -> String {
    let mut out = role_name(node.role).to_string();
    if !node.label.is_empty() {
        let _ = write!(out, " {:?}", cut(&node.label));
    }
    let _ = write!(out, " [{}]", names.of(node.id));
    match &node.value {
        AccessValue::None => {}
        AccessValue::Toggled(on) => out.push_str(if *on { " on" } else { " off" }),
        AccessValue::Number { now, min, max } => {
            let _ = write!(out, " {now} of {min} to {max}");
        }
        AccessValue::Text(text) => {
            let _ = write!(out, " value {:?}", cut(text));
        }
    }
    if let Some(index) = node.index {
        let _ = write!(out, " item {}", index + 1);
    }
    let states = [
        (node.focused, "focused"),
        (node.selected, "selected"),
        (node.disabled, "disabled"),
        (node.expanded == Some(true), "open"),
        (node.expanded == Some(false), "closed"),
        (ui.seen_bounds(node.id).is_none(), "out of view"),
    ];
    for (_, state) in states.into_iter().filter(|(is, _)| *is) {
        let _ = write!(out, " {state}");
    }
    if !node.help.is_empty() && node.help != node.label {
        let _ = write!(out, " help {:?}", cut(&node.help));
    }
    out
}

/// The name of a role in an outline: `button`, `text field`.
pub fn role_name(role: Role) -> &'static str {
    match role {
        Role::Group => "group",
        Role::Button => "button",
        Role::CheckBox => "checkbox",
        Role::Switch => "switch",
        Role::Slider => "slider",
        Role::PopUpButton => "select",
        Role::Menu => "menu",
        Role::MenuItem => "menu item",
        Role::Dialog => "dialog",
        Role::List => "list",
        Role::ListItem => "list item",
        Role::Image => "image",
        Role::Text => "text",
        Role::Heading => "heading",
        Role::Link => "link",
        Role::TextField => "text field",
        Role::TextArea => "text area",
        Role::TabList => "tabs",
        Role::Tab => "tab",
        Role::RadioGroup => "radio group",
        Role::RadioButton => "radio button",
        Role::Progress => "progress",
        Role::Status => "status",
        Role::PasswordField => "password field",
    }
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(LONG) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_string(),
    }
}

/// The lines of `now` that are not in `before`, and those of `before` that are gone. None when that is no shorter than
/// the whole outline.
pub fn changes(before: &str, now: &str) -> Option<String> {
    let old: HashSet<&str> = before.lines().map(str::trim).collect();
    let new: HashSet<&str> = now.lines().map(str::trim).collect();
    let gone = before.lines().map(str::trim).filter(|line| !new.contains(line)).map(|line| ('-', line));
    let come = now.lines().map(str::trim).filter(|line| !old.contains(line)).map(|line| ('+', line));
    let mut out = String::new();
    for (sign, line) in gone.chain(come) {
        let _ = writeln!(out, "{sign} {}", line.strip_prefix("- ").unwrap_or(line));
    }
    (out.len() * 2 < now.len()).then_some(out)
}

/// What there is to know about a node, as names and values: where it is, what it says, and each property of its style
/// and paint that is not the default.
pub fn describe(ui: &Ui, id: NodeId) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    let mut row = |name: &str, value: String| rows.push((name.to_string(), value));
    let Some(bounds) = ui.bounds(id) else { return rows };
    row("place", place(bounds));
    // As words they are the same when only the rounding of the transforms is between them.
    let drawn = place(ui.drawn_bounds(id).unwrap_or_default());
    if drawn != place(bounds) {
        row("drawn at", drawn.clone());
    }
    let seen = ui.seen_bounds(id).map_or("no part of it".to_string(), place);
    if seen != drawn {
        row("seen", seen);
    }
    row("children", ui.children(id).len().to_string());
    if let Some(text) = ui.text(id) {
        row("text", format!("{text:?}"));
    }
    if let Some(access) = ui.access_tree().into_iter().find(|node| node.id == id) {
        row("role", role_name(access.role).into());
        for (name, value) in [("label", &access.label), ("help", &access.help)] {
            if !value.is_empty() {
                row(name, format!("{value:?}"));
            }
        }
        match access.value {
            AccessValue::None => {}
            AccessValue::Text(text) => row("value", format!("{text:?}")),
            AccessValue::Toggled(on) => row("value", if on { "on" } else { "off" }.into()),
            AccessValue::Number { now, min, max } => row("value", format!("{now} of {min} to {max}")),
        }
        if access.disabled {
            row("disabled", "yes".into());
        }
    }
    if let Some(style) = ui.style(id) {
        rows.extend(differences(&format!("{:?}", Style::DEFAULT), &format!("{style:?}")));
    }
    if let Some(paint) = ui.paint(id) {
        rows.extend(differences(&format!("{:?}", Paint::default()), &format!("{paint:?}")));
    }
    rows
}

/// A box in words, in logical pixels of the window.
pub fn place(rect: Rect) -> String {
    let round = |v: f32| (v * 100.).round() / 100.;
    format!("{} × {} at {}, {}", round(rect.w), round(rect.h), round(rect.x), round(rect.y))
}

/// The fields of `value` that `default` has otherwise. Both are what `Debug` gives for one struct.
fn differences(default: &str, value: &str) -> Vec<(String, String)> {
    let default = fields(default);
    let is_new = |field: &&(&str, &str)| !default.contains(field);
    fields(value).iter().filter(is_new).map(|(name, value)| (name.replace('_', " "), short(plain(value)))).collect()
}

/// A value of four equal sides as one of them, and an alignment without the safety that all have.
fn short(value: String) -> String {
    match fields(&value)[..] {
        [(_, a), (_, b), (_, c), (_, d)] if a == b && b == c && c == d => a.to_string(),
        [("keyword", keyword), ("safety", "Default")] => keyword.to_string(),
        _ => value,
    }
}

/// A value that `Debug` gave, with its colours as `#rrggbb` and its lengths as numbers, which say the same in less.
fn plain(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(at) = ["Color { ", "Length(", "Percent("].iter().filter_map(|name| rest.find(name)).min() {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = if rest.starts_with("Color") { rest.find('}') } else { rest.find(')') };
        let Some(end) = end else { break };
        let inside = &rest[..end];
        let numbers: Vec<f32> = inside
            .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
            .filter_map(|number| number.parse().ok())
            .collect();
        match numbers[..] {
            [r, g, b, a] => out.push_str(&Color { r, g, b, a }.to_string()),
            [part] if inside.starts_with("Percent") => out.push_str(&format!("{}%", part * 100.)),
            [length] => out.push_str(&length.to_string()),
            _ => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out + rest
}

/// The names and values in `Name { a: 1, b: B { c: 2 } }`, without going into the values.
fn fields(debug: &str) -> Vec<(&str, &str)> {
    let Some((_, inside)) = debug.split_once('{') else { return Vec::new() };
    let inside = inside.trim_end().strip_suffix('}').unwrap_or(inside);
    let (mut depth, mut start, mut parts) = (0, 0, Vec::new());
    for (at, c) in inside.char_indices() {
        match c {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&inside[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&inside[start..]);
    parts.into_iter().filter_map(|part| part.trim().split_once(": ")).collect()
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{El, div, rgb, size, text, text_input};

    use super::*;

    fn page(el: El) -> Ui {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 100.), 1., el);
        ui.prepare();
        ui
    }

    #[test]
    fn an_outline_names_each_node_once_and_says_its_state() {
        let list = div().role(Role::List).access_label("Tasks").flex_col().children([
            div().role(Role::CheckBox).access_label("Buy milk").access_value(AccessValue::Toggled(true)).h(10.),
            div().role(Role::Button).access_label("Add \"it\"").access_disabled(),
        ]);
        let mut ui = page(div().flex_col().child(list).child(text_input("Ada").placeholder("Name").w(50.)));
        let mut names = Names::default();
        let first = outline(&ui, &mut names);
        assert_eq!(
            first,
            "- list \"Tasks\" [e1]\n  - checkbox \"Buy milk\" [e2] on\n  \
             - button \"Add \\\"it\\\"\" [e3] disabled out of view\n- text field \"Name\" [e4] value \"Ada\"\n"
        );
        assert_eq!(outline(&ui, &mut names), first);
        let field = names.node("e4").expect("a node");
        assert_eq!(ui.input_text(field), Some("Ada"));
        assert_eq!([names.node("e0"), names.node("e5"), names.node("x1")], [None; 3]);

        // Only what is other than before is told, and all of it when that is most of the page.
        ui.focus(field);
        let second = outline(&ui, &mut names);
        assert_eq!(changes(&first, &second), None);
        let rest = "- text \"More\" [e9]\n".repeat(20);
        assert_eq!(
            changes(&format!("{first}{rest}"), &format!("{second}{rest}")).as_deref(),
            Some("- text field \"Name\" [e4] value \"Ada\"\n+ text field \"Name\" [e4] value \"Ada\" focused\n")
        );
        assert_eq!(changes(&second, &second).as_deref(), Some(""));
    }

    #[test]
    fn an_outline_of_very_many_nodes_is_cut_and_says_so() {
        let ui = page(div().children((0..LINES + 5).map(|n| text(n.to_string()))));
        let outline = outline(&ui, &mut Names::default());
        assert_eq!(outline.lines().count(), LINES + 1);
        assert!(outline.ends_with("(5 more are not listed)\n"));
    }

    #[test]
    fn a_node_is_described_by_what_was_set_on_it() {
        let ui = page(div().child(div().w(40.).h(300.).bg(rgb(0x336699)).child(text("Hi"))));
        let node = ui.children(ui.root())[0];
        let rows = describe(&ui, node);
        let value = |name: &str| rows.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str());
        assert_eq!(value("place"), Some("40 × 300 at 0, 0"));
        assert_eq!(value("seen"), Some("40 × 100 at 0, 0"));
        assert_eq!(value("children"), Some("1"));
        assert_eq!(value("bg"), Some("#336699"));
        assert_eq!(value("size"), Some("Size { width: 40, height: 300 }"));
        assert_eq!((value("opacity"), value("margin"), value("text")), (None, None, None), "defaults are left out");
        let words = describe(&ui, ui.children(node)[0]);
        assert!(words.contains(&("text".into(), "\"Hi\"".into())), "{words:?}");
    }

    #[test]
    fn the_fields_of_a_struct_are_told_apart_at_its_own_level() {
        let debug = "A { a: B { c: 1, d: [2, 3] }, e: Some(F(4, 5)), g: 6 }";
        assert_eq!(fields(debug), [("a", "B { c: 1, d: [2, 3] }"), ("e", "Some(F(4, 5))"), ("g", "6")]);
        assert_eq!(differences(debug, &debug.replace('6', "7")), [("g".to_string(), "7".to_string())]);
        assert!(fields("Unit").is_empty());
        assert_eq!(plain("Some([Percent(0.5), Auto, Length(-1.5)])"), "Some([50%, Auto, -1.5])");
        assert_eq!(short("Corners { tl: 6, tr: 6, br: 6, bl: 6 }".into()), "6");
        assert_eq!(short("AlignItems { keyword: Center, safety: Default }".into()), "Center");
        assert_eq!(short("Corners { tl: 6, tr: 6, br: 6, bl: 0 }".into()), "Corners { tl: 6, tr: 6, br: 6, bl: 0 }");
        assert_eq!(plain("Length(NaN) Color { }"), "Length(NaN) Color { }");
    }
}
