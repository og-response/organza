//! A page is asked as a screen reader asks it, and changes under it.

use std::cell::RefCell;
use std::rc::Rc;

use organza::text::FakeText;
use organza::{El, Slot, div, size, text as words};
use organza_widgets::Theme;

use super::*;
use crate::dbus::Kind;

const BUS: &str = ":1.7";
const PLACE: Place = Place { x: 1000., y: 500., unit: 2. };

/// A window with its page on the bus. A job runs at once.
struct Stage {
    ui: RefCell<Ui>,
    tree: Tree<Rc<Page>>,
    active: bool,
}

/// What a method of the protocol takes a value for.
fn number(value: &Value) -> i64 {
    match *value {
        Value::I32(number) => number.into(),
        Value::U32(number) => number.into(),
        Value::Bool(is) => is.into(),
        _ => panic!("{value:?} is no number"),
    }
}

impl Stage {
    fn new(root: El) -> Stage {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 2., root);
        ui.prepare();
        let page = Rc::new(Page::new(&ui, "A page", true, PLACE));
        let tree = Tree::new(BUS, "program".into(), "ru_RU.UTF-8".into(), page);
        Stage { ui: RefCell::new(ui), tree, active: true }
    }

    /// Shows the page as it is now, and gives what is said: whose it is, the signal and what comes with it.
    fn told(&mut self) -> Vec<String> {
        self.ui.get_mut().prepare();
        let page = Page::new(self.ui.get_mut(), "A page", self.active, PLACE);
        let signals = self.tree.show(Rc::new(page));
        let say = |signal: &Message| {
            assert_eq!(signal.kind, Kind::Signal);
            let [Value::Text(exact), Value::I32(first), Value::I32(second), Value::Variant(value), _] =
                signal.body.as_slice()
            else {
                panic!("{signal:?}")
            };
            let value = match &**value {
                Value::Text(text) => text.clone(),
                Value::Struct(child) => self.name_at(child[1].as_text().unwrap()),
                value => format!("{value:?}"),
            };
            format!("{} {}:{exact} {first} {second} {value}", self.name_at(&signal.path), signal.member)
        };
        signals.iter().map(say).collect()
    }

    /// The label of the object at `path`, or how its path ends.
    fn name_at(&self, path: &str) -> String {
        match self.tree.object(path) {
            Some(Object::Node(node)) if !node.label.is_empty() => node.label.clone(),
            Some(Object::Node(node)) => format!("{:?}", node.role),
            _ => path.rsplit('/').next().unwrap().chars().filter(|letter| !letter.is_ascii_digit()).collect(),
        }
    }

    fn call(&mut self, path: &str, interface: &str, member: &str, body: Vec<Value>) -> Message {
        let call = Message { serial: 5, sender: ":1.9".into(), ..Message::call(BUS, path, interface, member, body) };
        let ui = &self.ui;
        let answer = self.tree.answer(&call, &|job| job(&mut ui.borrow_mut()));
        assert_eq!((answer.reply_to, answer.destination.as_str()), (Some(5), ":1.9"));
        answer.to_bytes().expect("an answer that the bus takes");
        answer
    }

    /// The values that a method answers.
    #[track_caller]
    fn ask(&mut self, path: &str, interface: &str, member: &str, body: Vec<Value>) -> Vec<Value> {
        let answer = self.call(path, interface, member, body);
        assert_eq!(answer.kind, Kind::Answer, "{answer:?}");
        answer.body
    }

    #[track_caller]
    fn refuses(&mut self, path: &str, interface: &str, member: &str, body: Vec<Value>, expected: No) {
        let answer = self.call(path, interface, member, body);
        assert_eq!((answer.kind, answer.error.as_str()), (Kind::Error, expected.name()), "{answer:?}");
    }

    #[track_caller]
    fn property(&mut self, path: &str, interface: &str, name: &str) -> Value {
        let found = self.ask(path, PROPERTIES, "Get", vec![text(interface), text(name)]);
        let [Value::Variant(value)] = found.as_slice() else { panic!("{found:?}") };
        (**value).clone()
    }

    /// The path of the first node with this role.
    #[track_caller]
    fn path(&self, role: Role) -> String {
        let node = self.tree.page.nodes.nodes().iter().find(|node| node.role == role);
        path_of(Some(node.expect("a node of that role").id))
    }

    fn id(&self, role: Role) -> NodeId {
        self.tree.page.nodes.nodes().iter().find(|node| node.role == role).unwrap().id
    }

    fn states(&mut self, path: &str) -> Vec<u32> {
        let answer = self.ask(path, ACCESSIBLE, "GetState", vec![]);
        let [Value::Array(_, halves)] = answer.as_slice() else { panic!("{answer:?}") };
        let bits = number(&halves[0]) as u64 | (number(&halves[1]) as u64) << 32;
        (0..64).filter(|state| bits >> state & 1 != 0).collect()
    }
}

fn root() -> String {
    format!("{OBJECTS}{PROGRAM}")
}

fn window() -> String {
    format!("{OBJECTS}{WINDOW}")
}

fn form() -> El {
    let theme = Theme::light();
    div()
        .size_full()
        .flex_col()
        .child(theme.button("Save").access_help("Writes the file").on_click(|_, _| {}))
        .child(theme.checkbox("Mail", false, |_, _| {}))
        .child(theme.slider(0.5, |_, _| {}).access_label("Volume"))
        .child(theme.text_field("old text").access_label("Name"))
        .child(theme.select(&["Small", "Large"], 0, |_, _| {}).access_label("Size"))
        .child(words("A heading").role(Role::Heading))
        .child(words("Some words"))
}

#[test]
fn the_tree_goes_from_the_program_over_its_window_to_the_nodes_and_back() {
    let mut stage = Stage::new(form());
    stage.tree.desktop = (":1.0".into(), "/desktop".into());
    let reference = |bus: &str, path: &str| Value::Struct(vec![text(bus), Value::Path(path.into())]);
    assert_eq!(stage.property(&root(), ACCESSIBLE, "Parent"), reference(":1.0", "/desktop"));
    assert_eq!(stage.tree.itself(), reference(BUS, &root()));
    assert_eq!(stage.property(&root(), ACCESSIBLE, "Name"), text("program"));
    assert_eq!(
        stage.ask(&root(), ACCESSIBLE, "GetChildren", vec![]),
        [Value::Array("(so)".into(), vec![reference(BUS, &window())])]
    );
    assert_eq!(stage.property(&window(), ACCESSIBLE, "Parent"), reference(BUS, &root()));
    assert_eq!(stage.property(&window(), ACCESSIBLE, "Name"), text("A page"));
    let count = number(&stage.property(&window(), ACCESSIBLE, "ChildCount")) as i32;
    assert_eq!(count, 7);
    let mut names = Vec::new();
    for at in 0..count {
        let child = stage.ask(&window(), ACCESSIBLE, "GetChildAtIndex", vec![Value::I32(at)]);
        let [Value::Struct(child)] = child.as_slice() else { panic!("{child:?}") };
        let path = child[1].as_text().unwrap().to_string();
        assert_eq!(stage.property(&path, ACCESSIBLE, "Parent"), reference(BUS, &window()));
        assert_eq!(stage.ask(&path, ACCESSIBLE, "GetIndexInParent", vec![]), [Value::I32(at)]);
        let name = stage.property(&path, ACCESSIBLE, "Name").as_text().unwrap().to_string();
        let role = stage.ask(&path, ACCESSIBLE, "GetRoleName", vec![])[0].as_text().unwrap().to_string();
        names.push(format!("{role} {name}"));
    }
    let expected = [
        "push button Save",
        "check box Mail",
        "slider Volume",
        "entry Name",
        "combo box Size",
        "heading A heading",
        "label Some words",
    ];
    assert_eq!(names, expected);
    let beyond = stage.ask(&window(), ACCESSIBLE, "GetChildAtIndex", vec![Value::I32(count)]);
    assert_eq!(beyond, [reference("", NOTHING)]);
    let roles = [&root(), &window()].map(|path| stage.ask(path, ACCESSIBLE, "GetRole", vec![]));
    assert_eq!(roles, [[Value::U32(75)], [Value::U32(23)]]);
    let button = stage.path(Role::Button);
    assert_eq!(stage.property(&button, ACCESSIBLE, "Description"), text("Writes the file"));
}

#[test]
fn an_object_has_the_methods_of_what_it_is() {
    let mut stage = Stage::new(form());
    let mut has = |path: String| {
        let answer = stage.ask(&path, ACCESSIBLE, "GetInterfaces", vec![]);
        let [Value::Array(_, all)] = answer.as_slice() else { panic!("{answer:?}") };
        let short = |name: &Value| name.as_text().unwrap().rsplit('.').next().unwrap().to_string();
        all[1..].iter().map(short).collect::<Vec<_>>().join(" ")
    };
    assert_eq!((has(root()), has(window())), ("Application".into(), "Component".into()));
    let paths = Stage::new(form());
    let [button, slider, field, select, label] =
        [Role::Button, Role::Slider, Role::TextField, Role::PopUpButton, Role::Text].map(|role| paths.path(role));
    assert_eq!(has(button), "Component Action");
    assert_eq!(has(slider), "Component Value");
    assert_eq!(has(field), "Component Text EditableText");
    assert_eq!(has(select), "Component Action Text");
    assert_eq!(has(label), "Component Text");
}

#[test]
fn what_is_not_there_is_refused() {
    let mut stage = Stage::new(form());
    let button = stage.path(Role::Button);
    stage.refuses("/elsewhere", ACCESSIBLE, "GetRole", vec![], No::Object);
    stage.refuses(&format!("{OBJECTS}99"), ACCESSIBLE, "GetRole", vec![], No::Object);
    stage.refuses(&button, VALUE, "GetRole", vec![], No::Interface);
    stage.refuses(&button, ACCESSIBLE, "Dance", vec![], No::Method);
    stage.refuses(&button, ACCESSIBLE, "GetChildAtIndex", vec![text("one")], No::Method);
    stage.refuses(&button, PROPERTIES, "Get", vec![text(ACCESSIBLE), text("Colour")], No::Property);
    stage.refuses(&button, PROPERTIES, "Get", vec![text(TEXT), text("CaretOffset")], No::Interface);
    let set = vec![text(ACCESSIBLE), text("Name"), Value::Variant(Box::new(text("other")))];
    stage.refuses(&button, PROPERTIES, "Set", set, No::Property);
    assert_eq!(stage.ask(&button, "org.freedesktop.DBus.Peer", "Ping", vec![]), []);
    let shown = stage.ask(&button, "org.freedesktop.DBus.Introspectable", "Introspect", vec![]);
    assert!(shown[0].as_text().unwrap().contains("org.a11y.atspi.Action"));
    let all = stage.ask(CACHE, "org.a11y.atspi.Cache", "GetItems", vec![]);
    assert!(matches!(all.as_slice(), [Value::Array(_, items)] if items.is_empty()), "each is asked for by itself");
}

#[test]
fn the_states_say_what_can_be_done_and_what_is_on() {
    const ALWAYS: [u32; 4] = [8, 24, 25, 30];
    let with = |more: &[u32]| {
        let mut all = [&ALWAYS, more].concat();
        all.sort_unstable();
        all
    };
    let mut stage = Stage::new(form());
    assert_eq!(stage.states(&window()), with(&[State::Active as u32, State::Resizable as u32]));
    let (check, field) = (stage.path(Role::CheckBox), stage.path(Role::TextField));
    let focusable = State::Focusable as u32;
    assert_eq!(stage.states(&check), with(&[focusable, State::Checkable as u32]));
    assert_eq!(stage.ask(&check, ACTION, "DoAction", vec![Value::I32(0)]), [Value::Bool(true)]);
    let id = stage.id(Role::TextField);
    stage.ui.get_mut().focus(id);
    stage.told();
    assert_eq!(stage.states(&check), with(&[focusable, State::Checkable as u32, State::Checked as u32]));
    let input = [State::Editable, State::SelectableText, State::SingleLine, State::Focusable].map(|state| state as u32);
    assert_eq!(stage.states(&field), with(&[&input[..], &[State::Focused as u32]].concat()));
    stage.active = false;
    stage.told();
    assert_eq!(stage.states(&field), with(&input), "the window has not the keyboard");
}

#[test]
fn places_are_said_on_the_screen_in_the_window_and_in_what_is_around() {
    let inside = Slot::default();
    let button = div().absolute().left(10.).top(5.).w(50.).h(20.).role(Role::Button).slot(&inside);
    let group = div().absolute().left(100.).top(50.).w(200.).h(100.).role(Role::Group).child(button);
    let mut stage = Stage::new(div().size_full().child(group));
    let path = stage.path(Role::Button);
    let numbers = |values: &[Value]| values.iter().map(number).collect::<Vec<_>>();
    let mut extents = |path: &str, space: u32| {
        let answer = stage.ask(path, COMPONENT, "GetExtents", vec![Value::U32(space)]);
        let [Value::Struct(sides)] = answer.as_slice() else { panic!("{answer:?}") };
        numbers(sides)
    };
    assert_eq!(extents(&path, 0), [1000 + 220, 500 + 110, 100, 40]);
    assert_eq!(extents(&path, 1), [220, 110, 100, 40]);
    assert_eq!(extents(&path, 2), [20, 10, 100, 40]);
    assert_eq!(extents(&window(), 0), [1000, 500, 800, 600]);
    assert_eq!(numbers(&stage.ask(&path, COMPONENT, "GetPosition", vec![Value::U32(1)])), [220, 110]);
    assert_eq!(numbers(&stage.ask(&path, COMPONENT, "GetSize", vec![])), [100, 40]);
    let at = |x, y, space| vec![Value::I32(x), Value::I32(y), Value::U32(space)];
    for (place, is_in) in [(at(1220, 610, 0), true), (at(220, 110, 1), true), (at(320, 110, 1), false)] {
        assert_eq!(stage.ask(&path, COMPONENT, "Contains", place), [Value::Bool(is_in)]);
    }
    let mut found = |place| {
        let answer = stage.ask(&window(), COMPONENT, "GetAccessibleAtPoint", place);
        let [Value::Struct(found)] = answer.as_slice() else { panic!("{answer:?}") };
        stage.name_at(found[1].as_text().unwrap())
    };
    let places = [at(1230, 620, 0), at(210, 110, 1), at(10, 10, 1)];
    assert_eq!(places.map(&mut found), ["Button", "Group", "window"]);
}

#[test]
fn a_press_the_focus_and_a_number_reach_the_page() {
    let mut stage = Stage::new(form());
    let (check, slider, label) = (stage.path(Role::CheckBox), stage.path(Role::Slider), stage.path(Role::Text));
    assert_eq!(stage.ask(&check, ACTION, "GetName", vec![Value::I32(0)]), [text("click")]);
    stage.ask(&check, ACTION, "DoAction", vec![Value::I32(0)]);
    assert_eq!(stage.told(), ["Mail StateChanged:checked 1 0 I32(0)"]);
    assert_eq!(stage.ask(&check, ACTION, "DoAction", vec![Value::I32(1)]), [Value::Bool(false)]);
    assert_eq!(stage.ask(&label, COMPONENT, "GrabFocus", vec![]), [Value::Bool(false)]);
    assert_eq!(stage.ask(&slider, COMPONENT, "GrabFocus", vec![]), [Value::Bool(true)]);
    assert_eq!(stage.told(), ["Volume StateChanged:focused 1 0 I32(0)"]);
    let limits = ["MinimumValue", "MaximumValue", "CurrentValue"].map(|name| stage.property(&slider, VALUE, name));
    assert_eq!(limits, [0., 1., 0.5].map(Value::F64));
    let set = |number| vec![text(VALUE), text("CurrentValue"), Value::Variant(Box::new(Value::F64(number)))];
    stage.ask(&slider, PROPERTIES, "Set", set(0.25));
    let told = stage.told();
    assert!(told[0].starts_with("Volume PropertyChange:accessible-value 0 0 F64(0.2") && told.len() == 1, "{told:?}");
    let Value::F64(now) = stage.property(&slider, VALUE, "CurrentValue") else { panic!("a number") };
    assert!((now - 0.25).abs() < 1e-4, "it is at {now}");
    stage.refuses(&slider, PROPERTIES, "Set", set(f64::NAN), No::Property);
}

#[test]
fn an_input_is_read_and_written_by_characters() {
    let mut stage = Stage::new(form());
    let (field, id) = (stage.path(Role::TextField), stage.id(Role::TextField));
    assert_eq!(stage.property(&field, TEXT, "CaretOffset"), Value::I32(-1), "it has not the keyboard");
    stage.ui.get_mut().focus(id);
    stage.ask(&field, EDITABLE, "SetTextContents", vec![text("\u{434}\u{430} yes")]);
    let told = stage.told();
    assert_eq!(told[0], "Name TextChanged:delete 0 8 old text");
    assert_eq!(told[1], "Name TextChanged:insert 0 6 \u{434}\u{430} yes");
    assert_eq!(told[2..], ["Name StateChanged:focused 1 0 I32(0)", "Name TextCaretMoved: 6 0 I32(0)"]);
    assert_eq!(stage.property(&field, TEXT, "CharacterCount"), Value::I32(6));
    let mut ask = |member: &str, numbers: &[i32]| {
        let body = numbers.iter().map(|&number| Value::I32(number)).collect();
        stage.ask(&field, TEXT, member, body)
    };
    assert_eq!(ask("GetText", &[1, 4]), [text("\u{430} y")]);
    assert_eq!(ask("GetText", &[3, -1]), [text("yes")]);
    assert_eq!(ask("GetText", &[5, 2]), [text("")]);
    assert_eq!(ask("GetCharacterAtOffset", &[1]), [Value::I32(0x430)]);
    assert_eq!(ask("SetCaretOffset", &[2]), [Value::Bool(true)]);
    assert_eq!(stage.told(), ["Name TextCaretMoved: 2 0 I32(0)"]);
    stage.ask(&field, TEXT, "SetSelection", vec![Value::I32(0), Value::I32(0), Value::I32(2)]);
    assert_eq!(stage.told(), ["Name TextSelectionChanged: 0 0 I32(0)"]);
    assert_eq!(stage.ask(&field, TEXT, "GetNSelections", vec![]), [Value::I32(1)]);
    assert_eq!(stage.ask(&field, TEXT, "GetSelection", vec![Value::I32(0)]), [Value::I32(0), Value::I32(2)]);
    stage.ask(&field, EDITABLE, "InsertText", vec![Value::I32(3), text("or no"), Value::I32(3)]);
    assert_eq!(stage.told()[0], "Name TextChanged:insert 3 3 or ");
    stage.ask(&field, EDITABLE, "CutText", vec![Value::I32(0), Value::I32(3)]);
    stage.told();
    stage.ask(&field, EDITABLE, "PasteText", vec![Value::I32(3)]);
    assert_eq!(stage.ui.get_mut().input_text(id), Some("or \u{434}\u{430} yes"));
}

#[test]
fn nothing_of_a_password_is_read_copied_or_told() {
    let mut stage = Stage::new(div().child(organza::text_input("s3cret").password().role(Role::TextField)));
    let (field, id) = (stage.path(Role::PasswordField), stage.id(Role::PasswordField));
    assert_eq!(stage.ask(&field, ACCESSIBLE, "GetRole", vec![]), [Value::U32(40)]);
    assert_eq!(stage.ask(&field, ACCESSIBLE, "GetRoleName", vec![]), [text("password text")]);
    let states = stage.states(&field);
    let has = |state: State| states.contains(&(state as u32));
    assert!(has(State::Editable) && has(State::SingleLine) && !has(State::SelectableText));
    stage.ui.get_mut().copy_text("before");
    let all = || vec![Value::I32(0), Value::I32(6)];
    stage.refuses(&field, TEXT, "GetText", all(), No::Interface);
    for member in ["CopyText", "CutText"] {
        stage.refuses(&field, EDITABLE, member, all(), No::Interface);
    }
    let ui = stage.ui.get_mut();
    assert_eq!(ui.input_text(id), Some("s3cret"));
    ui.focus(id);
    ui.edit(EditCommand::Paste);
    assert_eq!(ui.input_text(id), Some("s3cretbefore"), "the clipboard is as it was");
    assert_eq!(stage.told(), ["PasswordField StateChanged:focused 1 0 I32(0)"]);
}

#[test]
fn the_letters_of_an_input_are_where_they_are_drawn_and_are_found_there() {
    let field = organza::text_input("\u{434}\u{430} yes no").multiline().absolute().left(10.).top(5.).w(60.).h(100.);
    let mut stage = Stage::new(div().size_full().child(field).child(words("label")));
    let (field, label) = (stage.path(Role::TextArea), stage.path(Role::Text));
    let mut ask = |path: &str, member: &str, numbers: &[i32]| -> Vec<i64> {
        let mut body: Vec<Value> = numbers.iter().map(|&number| Value::I32(number)).collect();
        body.push(Value::U32(1));
        stage.ask(path, TEXT, member, body).iter().map(number).collect()
    };
    // A letter is 8 points wide, a point has two units, and seven letters fit on a line.
    let first = ask(&field, "GetCharacterExtents", &[0]);
    assert_eq!((first[0], first[1], first[2]), (20, 10, 16));
    let third = ask(&field, "GetCharacterExtents", &[3]);
    assert_eq!(third, [20 + 3 * 16, 10, 16, first[3]]);
    let below = ask(&field, "GetCharacterExtents", &[7]);
    assert_eq!((below[0], below[2]), (20, 16), "on the second line: {below:?}");
    assert!(below[1] > 10 + first[3] / 2, "{below:?}");
    assert_eq!(ask(&field, "GetRangeExtents", &[1, 4]), [20 + 16, 10, 3 * 16, first[3]]);
    let both = ask(&field, "GetRangeExtents", &[0, -1]);
    assert_eq!((both[0], both[1], both[1] + both[3]), (20, 10, below[1] + below[3]), "around both lines");
    for (letter, at) in [(&third, 3), (&below, 7)] {
        let place = [letter[0] as i32 + 2, letter[1] as i32 + 4];
        assert_eq!(ask(&field, "GetOffsetAtPoint", &place), [at]);
    }
    assert_eq!(ask(&field, "GetOffsetAtPoint", &[2, 2]), [-1], "outside of the input");
    assert_eq!(ask(&label, "GetOffsetAtPoint", &[2, 2]), [-1], "a label does not say it");
    let whole = ask(&label, "GetRangeExtents", &[0, 1]);
    assert_eq!(ask(&label, "GetCharacterExtents", &[1]), whole, "as the label is all that is known");
}

#[test]
fn the_parts_of_a_text_are_found_around_a_place() {
    let mut stage = Stage::new(div().child(words("One two. Three")));
    let label = stage.path(Role::Text);
    let mut part = |member: &str, at: i32, unit: u32| {
        let answer = stage.ask(&label, TEXT, member, vec![Value::I32(at), Value::U32(unit)]);
        (answer[0].as_text().unwrap().to_string(), number(&answer[1]), number(&answer[2]))
    };
    assert_eq!(part("GetStringAtOffset", 5, 1), ("two. ".into(), 4, 9));
    assert_eq!(part("GetStringAtOffset", 5, 2), ("One two. ".into(), 0, 9));
    assert_eq!(part("GetStringAtOffset", 14, 3), ("One two. Three".into(), 0, 14));
    assert_eq!(part("GetTextAtOffset", 5, 1), ("two. ".into(), 4, 9));
    assert_eq!(part("GetTextBeforeOffset", 5, 1), ("One ".into(), 0, 4));
    assert_eq!(part("GetTextBeforeOffset", 1, 1), (String::new(), 0, 0));
    assert_eq!(part("GetTextAfterOffset", 5, 1), ("Three".into(), 9, 14));
    assert_eq!(part("GetTextAfterOffset", 9, 1), (String::new(), 14, 14));
}

#[test]
fn what_comes_goes_and_moves_is_told() {
    let list = Slot::default();
    let row = |name: &str| div().role(Role::Button).access_label(name.to_string());
    let rows = ["one", "two", "three"].map(row);
    let mut stage = Stage::new(div().child(div().role(Role::Group).access_label("list").slot(&list).children(rows)));
    let list = list.get().unwrap();
    assert_eq!(stage.told(), [""; 0], "nothing changed");
    let ui = stage.ui.get_mut();
    let all: Vec<NodeId> = ui.access_tree().iter().skip(1).map(|node| node.id).collect();
    ui.remove(all[1]);
    let four = ui.append(list, row("four")).unwrap();
    ui.set_access(all[0], |access| access.label = Some("first".into()));
    let expected = [
        "list ChildrenChanged:remove 1 0 ",
        "list ChildrenChanged:add 2 0 four",
        "first PropertyChange:accessible-name 0 0 first",
    ];
    assert_eq!(stage.told(), expected);
    let ui = stage.ui.get_mut();
    ui.append(four, row("inside"));
    ui.set_access(four, |access| access.role = Some(Role::Group));
    assert_eq!(
        stage.told(),
        ["four ChildrenChanged:add 0 0 inside", "four PropertyChange:accessible-role 0 0 U32(39)"]
    );
    stage.active = false;
    assert_eq!(stage.told(), ["window Deactivate: 0 0 ", "window StateChanged:active 0 0 I32(0)"]);
}

#[test]
fn who_comes_later_is_told_what_has_the_keyboard() {
    let mut stage = Stage::new(form());
    let id = stage.id(Role::Button);
    stage.ui.get_mut().focus(id);
    stage.told();
    let greeting = stage.tree.greet();
    let said: Vec<&str> = greeting.iter().map(|signal| signal.member.as_str()).collect();
    assert_eq!(said, ["Activate", "StateChanged", "StateChanged"]);
    assert_eq!(greeting[2].path, stage.path(Role::Button));
}

#[test]
fn a_text_with_a_zero_goes_over_the_bus() {
    let mut stage = Stage::new(div().child(words("a\0b")));
    let label = stage.path(Role::Text);
    assert_eq!(stage.property(&label, ACCESSIBLE, "Name"), text("a\u{fffd}b"));
    assert_eq!(stage.ask(&label, TEXT, "GetText", vec![Value::I32(0), Value::I32(-1)]), [text("a\u{fffd}b")]);
}
