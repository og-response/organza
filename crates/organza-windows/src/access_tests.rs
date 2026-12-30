use std::ffi::c_void;
use std::sync::mpsc;
use std::thread;

use organza::text::FakeText;
use organza::{El, div, size, text};
use organza_shell::access::number_at;
use organza_widgets::Theme;

use super::*;
use crate::sys::com::interface;
use crate::sys::{Guid, Interface};

/// A page and the closures that wait for its next turn.
pub struct TestPage {
    pub ui: RefCell<Ui>,
    waiting: RefCell<Vec<queue::Job>>,
}

impl TestPage {
    pub fn new(scale: f32, root: El) -> Rc<TestPage> {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), scale, root);
        ui.prepare();
        Rc::new(TestPage { ui: RefCell::new(ui), waiting: RefCell::default() })
    }

    /// Runs what waits, as the window does when it turns.
    pub fn turn(&self) {
        for job in self.waiting.take() {
            job(&mut self.ui.borrow_mut());
        }
        self.ui.borrow_mut().prepare();
    }

    fn lent(self: &Rc<Self>) -> Weak<dyn Page> {
        let page: Rc<dyn Page> = self.clone();
        Rc::downgrade(&page)
    }

    /// The page as that of a window whose number the system does not know.
    pub fn known_as(self: &Rc<Self>, window: usize) -> Element {
        WINDOWS.with_borrow_mut(|windows| windows.insert(window, Rc::new(Bridge::new(self.lent()))));
        Element { window, node: None }
    }
}

impl Page for TestPage {
    fn read(&self, read: &mut dyn FnMut(&Ui)) -> bool {
        self.ui.try_borrow().map(|ui| read(&ui)).is_ok()
    }

    fn act(&self, act: &mut dyn FnMut(&mut Ui)) -> bool {
        let ran = self.ui.try_borrow_mut().map(|mut ui| act(&mut ui)).is_ok();
        if ran {
            self.turn();
        }
        ran
    }

    fn later(&self, job: queue::Job) {
        self.waiting.borrow_mut().push(job);
    }
}

thread_local! {
    /// How often the page of this thread was saved.
    static SAVED: Cell<u32> = const { Cell::new(0) };
}

fn saved(_: &mut Ui, _: NodeId) {
    SAVED.set(SAVED.get() + 1);
}

fn form() -> El {
    let theme = Theme::light();
    div()
        .size_full()
        .flex_col()
        .child(theme.button("Save").access_help("Writes the file").on_click(saved))
        .child(theme.checkbox("Mail", false, |_, _| {}))
        .child(theme.slider(0.5, |_, _| {}).access_label("Volume"))
        .child(theme.text_field("old").access_label("Name"))
        .child(theme.select(&["Small", "Large"], 0, |_, _| {}).access_label("Size"))
        .child(text("A heading").role(Role::Heading))
}

/// The element of the first node of `window` that `is`.
fn found(window: Element, is: impl Fn(&AccessNode) -> bool) -> Element {
    let page = window.bridge().expect("a window that is known").now();
    let node = page.nodes().iter().find(|n| is(n)).expect("a node like that");
    Element { node: Some(node.id), ..window }
}

pub fn of(window: Element, role: Role) -> Element {
    found(window, |n| n.role == role)
}

fn asked(element: Element, property: i32) -> Variant {
    let object = provider(element.window, element.node).expect("an object");
    let mut value = Variant::empty();
    // SAFETY: the method writes a value.
    unsafe { object.GetPropertyValue(property, &mut value) }.ok("GetPropertyValue").expect("a node that is there");
    value
}

/// The object for a pattern of the element, or `None` when it does not have it.
fn pattern_of<I: Interface>(element: Element, pattern: i32) -> Option<Com<I>> {
    let object = provider(element.window, element.node).expect("an object");
    let mut found = ptr::null_mut();
    // SAFETY: the method writes an owned object or null.
    unsafe {
        object.GetPatternProvider(pattern, &mut found).ok("GetPatternProvider").expect("a node that is there");
        Com::from_raw(found).map(|unknown| unknown.cast().expect("the interface of the pattern"))
    }
}

/// The answer that a method writes to a place.
pub fn got<T: Default>(call: impl FnOnce(*mut T) -> HResult) -> T {
    let mut value = T::default();
    call(&mut value).ok("the method").expect("an answer");
    value
}

#[test]
fn each_node_says_what_it_is() {
    let page = TestPage::new(1., form());
    let window = page.known_as(1);
    let kind_and_name = |role| {
        let element = of(window, role);
        (asked(element, property::CONTROL_TYPE).as_number(), asked(element, property::NAME).as_text())
    };
    let name = |name: &str| Some(name.to_string());
    assert_eq!(kind_and_name(Role::Button), (Some(control::BUTTON), name("Save")));
    assert_eq!(kind_and_name(Role::CheckBox), (Some(control::CHECK_BOX), name("Mail")));
    assert_eq!(kind_and_name(Role::Slider), (Some(control::SLIDER), name("Volume")));
    assert_eq!(kind_and_name(Role::TextField), (Some(control::EDIT), name("Name")));
    assert_eq!(kind_and_name(Role::PopUpButton), (Some(control::COMBO_BOX), name("Size")));
    assert_eq!(kind_and_name(Role::Heading), (Some(control::TEXT), name("A heading")));
    let button = of(window, Role::Button);
    assert_eq!(asked(button, property::HELP_TEXT).as_text(), name("Writes the file"));
    assert_eq!(asked(button, property::ARIA_ROLE).as_text(), name("button"));
    let flags = [property::IS_ENABLED, property::IS_KEYBOARD_FOCUSABLE, property::HAS_KEYBOARD_FOCUS];
    assert_eq!(flags.map(|flag| asked(button, flag).as_flag()), [Some(true), Some(true), Some(false)]);
    assert_eq!(asked(button, property::HEADING_LEVEL).as_number(), None);
    assert_eq!(asked(of(window, Role::Heading), property::HEADING_LEVEL).as_number(), Some(HEADING_LEVEL_2));
    assert_eq!(asked(window, property::CONTROL_TYPE).as_number(), None, "the system knows what the window is");
}

#[test]
fn the_tree_is_walked_by_neighbours_and_ends_at_the_window() {
    let page = TestPage::new(1., form());
    let window = page.known_as(1);
    let all = window.bridge().unwrap().now().children(None);
    assert!(all.len() >= 6);
    let mut walked = Vec::new();
    let mut at = window.neighbour(direction::FIRST_CHILD).unwrap();
    while let Some(Some(id)) = at {
        walked.push(id);
        let here = Element { node: Some(id), ..window };
        assert_eq!(here.neighbour(direction::PARENT).unwrap(), Some(None), "over a top node is the window");
        at = here.neighbour(direction::NEXT_SIBLING).unwrap();
    }
    assert_eq!(walked, all);
    let last = Element { node: Some(all[all.len() - 1]), ..window };
    assert_eq!(window.neighbour(direction::LAST_CHILD).unwrap(), Some(last.node));
    assert_eq!(last.neighbour(direction::PREVIOUS_SIBLING).unwrap(), Some(Some(all[all.len() - 2])));
    let outside = [direction::PARENT, direction::NEXT_SIBLING, direction::PREVIOUS_SIBLING];
    assert_eq!(outside.map(|d| window.neighbour(d).unwrap()), [None; 3], "past the window the system knows the way");
}

#[test]
fn a_press_waits_for_the_window_to_turn_and_a_toggle_does_not() {
    let pressed = Rc::new(Cell::new(0));
    let count = pressed.clone();
    let button = Theme::light().button("Go").on_click(move |_, _| count.set(count.get() + 1));
    let page = TestPage::new(1., div().child(button).child(Theme::light().checkbox("On", false, |_, _| {})));
    let window = page.known_as(1);
    let invoke: Com<IInvokeProvider> =
        pattern_of(of(window, Role::Button), pattern::INVOKE).expect("a button is pressed");
    // SAFETY: the method takes nothing.
    assert_eq!(unsafe { invoke.Invoke() }, HResult::OK);
    assert_eq!(pressed.get(), 0, "the answer comes before the press");
    page.turn();
    assert_eq!(pressed.get(), 1);
    let check = of(window, Role::CheckBox);
    let toggle: Com<IToggleProvider> = pattern_of(check, pattern::TOGGLE).expect("a checkbox is on or off");
    // SAFETY: the methods write a number, or take nothing.
    unsafe {
        assert_eq!(got(|out| toggle.get_ToggleState(out)), 0);
        assert_eq!(toggle.Toggle(), HResult::OK);
        assert_eq!(got(|out| toggle.get_ToggleState(out)), 1);
    }
    assert!(pattern_of::<IInvokeProvider>(check, pattern::INVOKE).is_none(), "a checkbox is not a button");
}

#[test]
fn a_slider_goes_to_the_step_nearest_to_the_number() {
    let page = TestPage::new(1., form());
    let range: Com<IRangeValueProvider> =
        pattern_of(of(page.known_as(1), Role::Slider), pattern::RANGE_VALUE).expect("a slider has a number");
    // SAFETY: the methods write a number, or take one.
    unsafe {
        assert_eq!((got(|out| range.get_Minimum(out)), got(|out| range.get_Maximum(out))), (0., 1.));
        assert_eq!(got::<i32>(|out| range.get_IsReadOnly(out)), 0);
        // The slider's step is 0.05.
        for (asked, near) in [(0.8, 0.8), (0.21, 0.2), (0.24, 0.25), (7., 1.), (-3., 0.), (0.5, 0.5)] {
            assert_eq!(range.SetValue(asked), HResult::OK);
            let now = got::<f64>(|out| range.get_Value(out));
            assert!((now - near).abs() < 1e-4, "asked for {asked}, got {now}");
        }
        for no_number in [f64::NAN, f64::INFINITY] {
            assert_eq!(range.SetValue(no_number), INVALID_ARGUMENT);
        }
        let now = got::<f64>(|out| range.get_Value(out));
        assert!((now - 0.5).abs() < 1e-4, "it moved to {now}");
    }
}

#[test]
fn a_slider_between_its_steps_stays_at_the_nearest_end() {
    let theme = Theme::light();
    let page = TestPage::new(1., div().child(theme.slider(0.98, |_, _| {})).child(theme.slider(0.03, |_, _| {})));
    let window = page.known_as(1);
    let ids: Vec<NodeId> = window.bridge().unwrap().now().nodes().iter().map(|n| n.id).collect();
    for (id, asked, near) in [(ids[0], 0.99, 1.), (ids[1], 0.01, 0.), (ids[0], 0.96, 0.95)] {
        let slider = Element { node: Some(id), ..window };
        assert_eq!(slider.set_number(asked), HResult::OK);
        let now = number_at(&page.ui.borrow(), id).unwrap()[0];
        assert!((now - near).abs() < 1e-4, "asked for {asked}, got {now}");
    }
}

#[test]
fn a_field_is_read_and_written_and_a_closed_select_only_read() {
    let page = TestPage::new(1., form());
    let window = page.known_as(1);
    let read = |value: &IValueProvider| {
        // SAFETY: the method writes a text that is this caller's.
        unsafe {
            let text = got::<Taken>(|out| value.get_Value(out.cast()));
            (read_text(text.0), got::<i32>(|out| value.get_IsReadOnly(out)) != 0)
        }
    };
    let field: Com<IValueProvider> =
        pattern_of(of(window, Role::TextField), pattern::VALUE).expect("a field has a text");
    assert_eq!(read(&field), ("old".into(), false));
    let new: Vec<u16> = "новое 🙂\0".encode_utf16().collect();
    // SAFETY: the text ends with a zero.
    assert_eq!(unsafe { field.SetValue(new.as_ptr()) }, HResult::OK);
    assert_eq!(read(&field).0, "новое 🙂");
    let select = of(window, Role::PopUpButton);
    let chosen: Com<IValueProvider> = pattern_of(select, pattern::VALUE).expect("a select shows its option");
    assert_eq!(read(&chosen), ("Small".into(), true));
    // SAFETY: as above.
    assert_eq!(unsafe { chosen.SetValue(new.as_ptr()) }, INVALID_OPERATION);
}

#[test]
fn a_password_is_written_and_not_read() {
    let field = organza::text_input("s3cret").password().role(Role::TextField);
    let page = TestPage::new(1., div().child(field).child(organza::text_input("open")));
    let window = page.known_as(1);
    let field = of(window, Role::PasswordField);
    assert_eq!(asked(field, property::IS_PASSWORD).as_flag(), Some(true));
    assert_eq!(asked(of(window, Role::TextField), property::IS_PASSWORD).as_flag(), Some(false));
    assert_eq!(asked(field, property::CONTROL_TYPE).as_number(), Some(control::EDIT));
    assert_eq!(asked(field, property::VALUE).as_text(), None);
    assert!(pattern_of::<ITextProvider>(field, pattern::TEXT).is_none());
    let value: Com<IValueProvider> = pattern_of(field, pattern::VALUE).expect("it can be written");
    let mut text = ptr::null_mut();
    // SAFETY: the method writes null or a text, and the other text ends with a zero.
    unsafe {
        assert_eq!((value.get_Value(&mut text), text.is_null()), (INVALID_OPERATION, true));
        assert_eq!(got::<i32>(|out| value.get_IsReadOnly(out)), 0);
        let new: Vec<u16> = "other\0".encode_utf16().collect();
        assert_eq!(value.SetValue(new.as_ptr()), HResult::OK);
    }
    assert_eq!(page.ui.borrow().input_text(field.node.unwrap()), Some("other"));
}

/// A text of the system's own that a method gave.
#[repr(transparent)]
struct Taken(*mut u16);

impl Default for Taken {
    fn default() -> Self {
        Taken(ptr::null_mut())
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        // SAFETY: the text is this value's own.
        unsafe { SysFreeString(self.0) };
    }
}

#[test]
fn a_select_opens_its_menu_whose_items_are_told_and_chosen() {
    let page = TestPage::new(1., form());
    let window = page.known_as(1);
    let select = of(window, Role::PopUpButton);
    let expand: Com<IExpandCollapseProvider> = pattern_of(select, pattern::EXPAND_COLLAPSE).expect("a select opens");
    // SAFETY: the methods write a number, or take nothing.
    unsafe {
        assert_eq!(
            (got::<i32>(|out| expand.get_ExpandCollapseState(out)), expand.Collapse()),
            (COLLAPSED, HResult::OK)
        );
        assert_eq!(expand.Expand(), HResult::OK);
    }
    let bridge = window.bridge().unwrap();
    bridge.untold.take();
    page.turn();
    bridge.stale.set(true);
    let menu = of(window, Role::Menu).node.unwrap();
    let told = bridge.untold.take();
    assert!(told.contains(&Told::Structure) && told.contains(&Told::Opened(menu, event::MENU_OPENED)), "{told:?}");
    // SAFETY: as above.
    assert_eq!(unsafe { expand.Collapse() }, ELEMENT_NOT_AVAILABLE, "under an open menu the page is not listed");
    let large = found(window, |n| n.label == "Large");
    let item: Com<IInvokeProvider> = pattern_of(large, pattern::INVOKE).expect("an item is pressed");
    // SAFETY: as above.
    assert_eq!(unsafe { item.Invoke() }, HResult::OK);
    page.turn();
    bridge.stale.set(true);
    assert_eq!(asked(select, property::VALUE).as_text(), Some("Large".into()));
}

#[test]
fn a_dialog_is_a_modal_window_that_only_its_content_closes() {
    let page = TestPage::new(1., form());
    let window = page.known_as(1);
    let button = of(window, Role::Button);
    Theme::light().open_dialog(&mut page.ui.borrow_mut(), div().access_label("Sure?").w(200.).h(100.));
    page.turn();
    window.bridge().unwrap().stale.set(true);
    let dialog = of(window, Role::Dialog);
    assert_eq!(asked(dialog, property::CONTROL_TYPE).as_number(), Some(control::WINDOW));
    assert_eq!(asked(dialog, property::IS_DIALOG).as_flag(), Some(true));
    let opened = Told::Opened(dialog.node.unwrap(), event::WINDOW_OPENED);
    assert!(window.bridge().unwrap().untold.take().contains(&opened));
    assert!(button.node().is_err(), "the page under it is not listed");
    let object: Com<IWindowProvider> = pattern_of(dialog, pattern::WINDOW).expect("a dialog is a window");
    // SAFETY: the methods write a number, or take one.
    unsafe {
        let said = [
            got::<i32>(|out| object.get_IsModal(out)),
            got::<i32>(|out| object.get_CanMaximize(out)),
            got::<i32>(|out| object.get_CanMinimize(out)),
            got::<i32>(|out| object.get_IsTopmost(out)),
            got::<i32>(|out| object.get_WindowVisualState(out)),
            got::<i32>(|out| object.get_WindowInteractionState(out)),
            got::<i32>(|out| object.WaitForInputIdle(10, out)),
        ];
        assert_eq!(said, [1, 0, 0, 0, WINDOW_NORMAL, WINDOW_READY, 1]);
        assert_eq!((object.Close(), object.SetVisualState(1)), (INVALID_OPERATION, INVALID_OPERATION));
    }
}

#[test]
fn a_box_is_in_device_pixels_and_one_out_of_the_window_is_offscreen() {
    let page = TestPage::new(
        1.5,
        div()
            .size_full()
            .child(div().absolute().left(10.).top(20.).w(100.).h(30.).role(Role::Image).access_label("in"))
            .child(div().absolute().left(10.).top(900.).w(100.).h(30.).role(Role::Image).access_label("out")),
    );
    let window = page.known_as(1);
    let inside = found(window, |n| n.label == "in");
    let fragment = provider(1, inside.node).unwrap().cast::<IRawElementProviderFragment>().unwrap();
    // The window of the test does not exist, so its corner is that of the screen.
    // SAFETY: the method writes a rectangle.
    let rect = got::<UiaRect>(|out| unsafe { fragment.get_BoundingRectangle(out) });
    assert_eq!(rect, UiaRect { left: 15., top: 30., width: 150., height: 45. });
    assert_eq!(window.at(20., 40.).unwrap(), inside.node);
    assert_eq!(window.at(3., 3.).unwrap(), None);
    let off = |name: &str| asked(found(window, |n| n.label == name), property::IS_OFFSCREEN).as_flag();
    assert_eq!((off("in"), off("out")), (Some(false), Some(true)));
}

#[test]
fn a_row_scrolled_out_of_its_list_is_offscreen_though_the_window_is_larger() {
    let row = |name: &str| div().h(30.).flex_shrink_0().role(Role::Image).access_label(name);
    let list =
        div().w(200.).h(60.).flex_col().overflow_y_scroll().child(row("first")).child(row("b")).child(row("last"));
    let page = TestPage::new(1., div().size_full().child(list));
    let window = page.known_as(1);
    let off = |name: &str| asked(found(window, |n| n.label == name), property::IS_OFFSCREEN).as_flag();
    assert_eq!((off("first"), off("last")), (Some(false), Some(true)));
}

#[test]
fn a_node_a_window_or_a_ui_that_is_not_there_is_an_error_and_no_crash() {
    let page = TestPage::new(1., form());
    let window = page.known_as(1);
    let field = of(window, Role::TextField);
    let object = provider(1, field.node).unwrap().cast::<IRawElementProviderFragment>().unwrap();
    // SAFETY: the method takes nothing.
    let focus = || unsafe { object.SetFocus() };
    {
        let _in_use = page.ui.borrow_mut();
        assert_eq!(focus(), INVALID_OPERATION, "a handler runs");
        assert_eq!(asked(field, property::NAME).as_text(), Some("Name".into()), "the last snapshot still answers");
    }
    assert_eq!(focus(), HResult::OK);
    assert_eq!(asked(field, property::HAS_KEYBOARD_FOCUS).as_flag(), Some(true));
    let elsewhere = thread::spawn(move || field.node().err()).join().unwrap();
    assert_eq!(elsewhere, Some(ELEMENT_NOT_AVAILABLE), "another thread finds nothing");
    page.ui.borrow_mut().remove(field.node.unwrap());
    window.bridge().unwrap().stale.set(true);
    assert_eq!(focus(), ELEMENT_NOT_AVAILABLE, "the node went");
    all_fail_and_give_nothing(field);
    WINDOWS.with_borrow_mut(|windows| windows.clear());
    all_fail_and_give_nothing(window);
}

/// Every method of an element that is gone says so, and writes nothing where
/// the caller had something: it may free what it finds there.
fn all_fail_and_give_nothing(element: Element) {
    let simple = provider(element.window, element.node).unwrap();
    let fragment = simple.cast::<IRawElementProviderFragment>().unwrap();
    let garbage = 8 as *mut c_void;
    let mut value = Variant::number(7);
    let (mut next, mut root, mut rect) = (garbage.cast(), garbage.cast(), UiaRect { left: 1., ..Default::default() });
    // SAFETY: each method writes its answer to a place of its type.
    let codes = unsafe {
        [
            simple.GetPropertyValue(property::NAME, &mut value),
            fragment.Navigate(direction::FIRST_CHILD, &mut next),
            fragment.get_FragmentRoot(&mut root),
            fragment.get_BoundingRectangle(&mut rect),
        ]
    };
    assert_eq!(codes[0], ELEMENT_NOT_AVAILABLE);
    assert_eq!(value.as_number(), None);
    if element.node.is_none() {
        assert_eq!(codes[1..3], [ELEMENT_NOT_AVAILABLE; 2]);
        assert!(next.is_null() && root.is_null());
    } else {
        let mut object = garbage.cast();
        // SAFETY: as above.
        let code = unsafe { simple.GetPatternProvider(pattern::VALUE, &mut object) };
        assert_eq!((code, codes[3], rect), (ELEMENT_NOT_AVAILABLE, ELEMENT_NOT_AVAILABLE, UiaRect::default()));
        assert!(object.is_null());
    }
}

#[test]
fn the_whole_page_is_looked_at_only_for_who_waits_for_it() {
    let page = TestPage::new(1., form());
    let window = page.known_as(1);
    let bridge = window.bridge().unwrap();
    let id = bridge.now().nodes()[0].id;
    bridge.look();
    let rename = |name: &str| page.ui.borrow_mut().set_access(id, |a| a.label = Some(name.into()));
    rename("a");
    assert_eq!((bridge.look(), bridge.stale.get()), (vec![], true), "nobody waits for a name");
    let advise = provider(1, None).unwrap().cast::<IRawElementProviderAdviseEvents>().unwrap();
    // SAFETY: the methods take a number, and a list that may be null.
    let count = |event, more: bool| unsafe {
        let null = ptr::null();
        if more { advise.AdviseEventAdded(event, null) } else { advise.AdviseEventRemoved(event, null) }
    };
    assert_eq!(count(event::FOCUS_CHANGED, true), HResult::OK);
    assert_eq!((bridge.look(), bridge.stale.get()), (vec![], true), "the focus is known without the page");
    page.ui.borrow_mut().focus_visible(id);
    assert_eq!(bridge.look(), [Told::Focus(id)], "and is told to whoever waits anywhere");
    assert_eq!(bridge.look(), [], "once");
    assert_eq!(count(event::MENU_OPENED, true), HResult::OK);
    bridge.look();
    rename("c");
    assert_eq!(bridge.look(), [Told::Name(id)], "a client waits for the events of this window");
    assert_eq!(count(event::MENU_OPENED, false), HResult::OK);
    rename("d");
    assert_eq!((bridge.look(), bridge.stale.get()), (vec![], true));
    assert!(provider(1, Some(id)).unwrap().cast::<IRawElementProviderAdviseEvents>().is_err(), "only the window's own");
}

#[test]
fn a_caret_that_moved_is_told_after_the_text_and_the_focus() {
    let page = TestPage::new(1., form());
    let window = page.known_as(1);
    let bridge = window.bridge().unwrap();
    let input = of(window, Role::TextField).node.unwrap();
    bridge.look();
    let select = |range| page.ui.borrow_mut().set_input_selection(input, range);
    page.ui.borrow_mut().focus_visible(input);
    assert_eq!(bridge.look(), [Told::Focus(input)], "nobody waits for a caret");
    bridge.listeners.set(1);
    assert_eq!(bridge.look(), [], "where it stood before is not news");
    select(0..2);
    assert_eq!(bridge.look(), [Told::Chosen(input)]);
    assert_eq!(bridge.look(), [], "once");
    page.ui.borrow_mut().set_input_text(input, "newer");
    assert_eq!(bridge.look(), [Told::Value(input), Told::Chosen(input)], "the caret is behind the new text");
    let button = of(window, Role::Button).node.unwrap();
    page.ui.borrow_mut().focus_visible(button);
    assert_eq!(bridge.look(), [Told::Focus(button)], "no input has the caret now");
}

#[test]
fn a_change_of_very_many_nodes_is_told_as_one() {
    let rows = |name: &str| {
        div()
            .children((0..100).map(|n| div().role(Role::Image).access_label(format!("{name} {n}"))).collect::<Vec<_>>())
    };
    let page = TestPage::new(1., rows("a"));
    let window = page.known_as(1);
    let bridge = window.bridge().unwrap();
    let nodes: Vec<NodeId> = bridge.now().nodes().iter().map(|n| n.id).collect();
    bridge.untold.take();
    let rename = |some: &[NodeId]| {
        for &id in some {
            page.ui.borrow_mut().set_access(id, |a| a.label = a.label.take().map(|l| l + "!"));
        }
        bridge.stale.set(true);
        bridge.refresh();
        bridge.untold.take()
    };
    assert_eq!(rename(&nodes[..2]), [Told::Name(nodes[0]), Told::Name(nodes[1])]);
    assert_eq!(rename(&nodes), [Told::Structure]);
}

/// The system's own client, as a screen reader uses it, on a window that is never shown.
mod with_the_system {
    use super::*;
    use crate::sys::win32::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PostMessageW, RegisterClassExW,
        ShowWindow, WM_DESTROY, WNDCLASSEXW,
    };

    interface! {
        /// The client of UI Automation. Only the first methods are declared, up to the last that is called.
        IUIAutomation, IUIAutomationVtable: IUnknown, 0x30cbe57d_d9d0_452a_ab13_7ac5ac4825ee {
            fn CompareElements(one: *const c_void, other: *const c_void, same: *mut i32) -> HResult;
            fn CompareRuntimeIds(one: *const c_void, other: *const c_void, same: *mut i32) -> HResult;
            fn GetRootElement(root: *mut *mut IUIAutomationElement) -> HResult;
            fn ElementFromHandle(window: Hwnd, element: *mut *mut IUIAutomationElement) -> HResult;
            fn ElementFromPoint(at: POINT, element: *mut *mut c_void) -> HResult;
            fn GetFocusedElement(element: *mut *mut c_void) -> HResult;
            fn GetRootElementBuildCache(cache: *const c_void, root: *mut *mut c_void) -> HResult;
            fn ElementFromHandleBuildCache(window: Hwnd, cache: *const c_void, element: *mut *mut c_void) -> HResult;
            fn ElementFromPointBuildCache(at: POINT, cache: *const c_void, element: *mut *mut c_void) -> HResult;
            fn GetFocusedElementBuildCache(cache: *const c_void, element: *mut *mut c_void) -> HResult;
            fn CreateTreeWalker(condition: *const c_void, walker: *mut *mut c_void) -> HResult;
            fn get_ControlViewWalker(walker: *mut *mut c_void) -> HResult;
            fn get_ContentViewWalker(walker: *mut *mut c_void) -> HResult;
            fn get_RawViewWalker(walker: *mut *mut c_void) -> HResult;
            fn get_RawViewCondition(condition: *mut *mut c_void) -> HResult;
            fn get_ControlViewCondition(condition: *mut *mut c_void) -> HResult;
            fn get_ContentViewCondition(condition: *mut *mut c_void) -> HResult;
            fn CreateCacheRequest(request: *mut *mut c_void) -> HResult;
            fn CreateTrueCondition(condition: *mut *mut IUnknown) -> HResult;
            fn CreateFalseCondition(condition: *mut *mut c_void) -> HResult;
            fn CreatePropertyCondition(property: i32, value: LentVariant, condition: *mut *mut c_void) -> HResult;
            fn CreatePropertyConditionEx(
                property: i32, value: LentVariant, flags: i32, condition: *mut *mut c_void,
            ) -> HResult;
            fn CreateAndCondition(one: *const c_void, other: *const c_void, both: *mut *mut c_void) -> HResult;
            fn CreateAndConditionFromArray(all: *const c_void, both: *mut *mut c_void) -> HResult;
            fn CreateAndConditionFromNativeArray(all: *const c_void, count: i32, both: *mut *mut c_void) -> HResult;
            fn CreateOrCondition(one: *const c_void, other: *const c_void, either: *mut *mut c_void) -> HResult;
            fn CreateOrConditionFromArray(all: *const c_void, either: *mut *mut c_void) -> HResult;
            fn CreateOrConditionFromNativeArray(all: *const c_void, count: i32, either: *mut *mut c_void) -> HResult;
            fn CreateNotCondition(one: *const c_void, not: *mut *mut c_void) -> HResult;
            fn AddAutomationEventHandler(
                event: i32, element: *const IUIAutomationElement, scope: i32, cache: *const c_void,
                handler: *const IUIAutomationEventHandler,
            ) -> HResult;
            fn RemoveAutomationEventHandler(
                event: i32, element: *const IUIAutomationElement, handler: *const IUIAutomationEventHandler,
            ) -> HResult;
            fn AddPropertyChangedEventHandlerNativeArray(
                element: *const IUIAutomationElement, scope: i32, cache: *const c_void,
                handler: *const IUIAutomationPropertyChangedEventHandler, properties: *const i32, count: i32,
            ) -> HResult;
            fn AddPropertyChangedEventHandler(
                element: *const IUIAutomationElement, scope: i32, cache: *const c_void,
                handler: *const IUIAutomationPropertyChangedEventHandler, properties: *const SafeArray,
            ) -> HResult;
            fn RemovePropertyChangedEventHandler(
                element: *const IUIAutomationElement, handler: *const IUIAutomationPropertyChangedEventHandler,
            ) -> HResult;
            fn AddStructureChangedEventHandler(
                element: *const IUIAutomationElement, scope: i32, cache: *const c_void,
                handler: *const IUIAutomationStructureChangedEventHandler,
            ) -> HResult;
            fn RemoveStructureChangedEventHandler(
                element: *const IUIAutomationElement, handler: *const IUIAutomationStructureChangedEventHandler,
            ) -> HResult;
            fn AddFocusChangedEventHandler(
                cache: *const c_void, handler: *const IUIAutomationFocusChangedEventHandler,
            ) -> HResult;
            fn RemoveFocusChangedEventHandler(handler: *const IUIAutomationFocusChangedEventHandler) -> HResult;
            fn RemoveAllEventHandlers() -> HResult;
        }
    }
    interface! {
        /// An element, as a client sees it. The same holds for its methods.
        IUIAutomationElement, IUIAutomationElementVtable: IUnknown, 0xd22108aa_8ac5_49a5_837b_37bbb3d7591e {
            fn SetFocus() -> HResult;
            fn GetRuntimeId(id: *mut *mut c_void) -> HResult;
            fn FindFirst(scope: i32, condition: *const IUnknown, found: *mut *mut IUIAutomationElement) -> HResult;
            fn FindAll(scope: i32, condition: *const IUnknown, found: *mut *mut IUIAutomationElementArray) -> HResult;
            fn FindFirstBuildCache(
                scope: i32, condition: *const IUnknown, cache: *const c_void, found: *mut *mut c_void,
            ) -> HResult;
            fn FindAllBuildCache(
                scope: i32, condition: *const IUnknown, cache: *const c_void, found: *mut *mut c_void,
            ) -> HResult;
            fn BuildUpdatedCache(cache: *const c_void, updated: *mut *mut c_void) -> HResult;
            fn GetCurrentPropertyValue(property: i32, value: *mut Variant) -> HResult;
            fn GetCurrentPropertyValueEx(property: i32, own: i32, value: *mut Variant) -> HResult;
            fn GetCachedPropertyValue(property: i32, value: *mut Variant) -> HResult;
            fn GetCachedPropertyValueEx(property: i32, own: i32, value: *mut Variant) -> HResult;
            fn GetCurrentPatternAs(pattern: i32, id: *const Guid, object: *mut *mut c_void) -> HResult;
        }
    }
    interface! {
        /// Several elements.
        IUIAutomationElementArray, IUIAutomationElementArrayVtable: IUnknown,
        0x14314595_b4bc_4055_95f2_58f2e42c9855 {
            fn get_Length(length: *mut i32) -> HResult;
            fn GetElement(index: i32, element: *mut *mut IUIAutomationElement) -> HResult;
        }
    }
    interface! {
        /// Presses.
        IUIAutomationInvokePattern, IUIAutomationInvokePatternVtable: IUnknown,
        0xfb377fbe_8ea6_46d5_9c73_6499642d3059 {
            fn Invoke() -> HResult;
        }
    }
    interface! {
        /// Writes a text.
        IUIAutomationValuePattern, IUIAutomationValuePatternVtable: IUnknown,
        0xa94cd8b1_0844_4cd6_9d2d_640537ab39e9 {
            fn SetValue(value: *const u16) -> HResult;
        }
    }
    interface! {
        /// Hears an event.
        IUIAutomationEventHandler, IUIAutomationEventHandlerVtable: IUnknown,
        0x146c3c17_f12e_4e22_8c27_f894b9b79c69 {
            fn HandleAutomationEvent(sender: *const IUIAutomationElement, event: i32) -> HResult;
        }
    }

    interface! {
        /// Hears a property that changed.
        IUIAutomationPropertyChangedEventHandler, IUIAutomationPropertyChangedEventHandlerVtable: IUnknown,
        0x40cd37d4_c756_4b0c_8c6f_bddfeeb13b50 {
            fn HandlePropertyChangedEvent(
                sender: *const IUIAutomationElement, property: i32, value: LentVariant,
            ) -> HResult;
        }
    }
    interface! {
        /// Hears that nodes came or went.
        IUIAutomationStructureChangedEventHandler, IUIAutomationStructureChangedEventHandlerVtable: IUnknown,
        0xe81d1b4e_11c5_42f8_9754_e7036c79f054 {
            fn HandleStructureChangedEvent(
                sender: *const IUIAutomationElement, change: i32, id: *const SafeArray,
            ) -> HResult;
        }
    }
    interface! {
        /// Hears that the focus moved.
        IUIAutomationFocusChangedEventHandler, IUIAutomationFocusChangedEventHandlerVtable: IUnknown,
        0xc270f6b5_5c69_4290_9745_7a7f97169468 {
            fn HandleFocusChangedEvent(sender: *const IUIAutomationElement) -> HResult;
        }
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetMessageW(message: *mut MSG, window: Hwnd, first: u32, last: u32) -> i32;
    }

    interface! {
        /// Reads a text letter by letter.
        IUIAutomationTextPattern, IUIAutomationTextPatternVtable: IUnknown,
        0x32eba289_3583_42c9_9c59_3b6d9a1e9b6a {
            fn RangeFromPoint(at: POINT, range: *mut *mut IUIAutomationTextRange) -> HResult;
            fn RangeFromChild(
                child: *const IUIAutomationElement, range: *mut *mut IUIAutomationTextRange,
            ) -> HResult;
            fn GetSelection(ranges: *mut *mut IUIAutomationTextRangeArray) -> HResult;
            fn GetVisibleRanges(ranges: *mut *mut IUIAutomationTextRangeArray) -> HResult;
            fn get_DocumentRange(range: *mut *mut IUIAutomationTextRange) -> HResult;
            fn get_SupportedTextSelection(kind: *mut i32) -> HResult;
        }
    }
    interface! {
        /// A part of a text.
        IUIAutomationTextRange, IUIAutomationTextRangeVtable: IUnknown, 0xa543cc6a_f4ae_494b_8239_c814481187a8 {
            fn Clone(range: *mut *mut IUIAutomationTextRange) -> HResult;
            fn Compare(other: *const IUIAutomationTextRange, same: *mut i32) -> HResult;
            fn CompareEndpoints(
                end: i32, other: *const IUIAutomationTextRange, of_other: i32, order: *mut i32,
            ) -> HResult;
            fn ExpandToEnclosingUnit(unit: i32) -> HResult;
            fn FindAttribute(
                attribute: i32, value: LentVariant, backward: i32, range: *mut *mut IUIAutomationTextRange,
            ) -> HResult;
            fn FindText(
                text: *const u16, backward: i32, any_case: i32, range: *mut *mut IUIAutomationTextRange,
            ) -> HResult;
            fn GetAttributeValue(attribute: i32, value: *mut Variant) -> HResult;
            fn GetBoundingRectangles(sides: *mut *mut SafeArray) -> HResult;
            fn GetEnclosingElement(element: *mut *mut IUIAutomationElement) -> HResult;
            fn GetText(most: i32, text: *mut *mut u16) -> HResult;
            fn Move(unit: i32, count: i32, moved: *mut i32) -> HResult;
            fn MoveEndpointByUnit(end: i32, unit: i32, count: i32, moved: *mut i32) -> HResult;
            fn MoveEndpointByRange(end: i32, other: *const IUIAutomationTextRange, of_other: i32) -> HResult;
            fn Select() -> HResult;
        }
    }
    interface! {
        /// Several parts of a text.
        IUIAutomationTextRangeArray, IUIAutomationTextRangeArrayVtable: IUnknown,
        0xce4ae76a_e717_4c98_81ea_47371d028eb6 {
            fn get_Length(length: *mut i32) -> HResult;
            fn GetElement(index: i32, range: *mut *mut IUIAutomationTextRange) -> HResult;
        }
    }

    #[link(name = "oleaut32")]
    unsafe extern "system" {
        fn SafeArrayGetUBound(array: *const SafeArray, dimension: u32, last: *mut i32) -> HResult;
        fn SafeArrayGetElement(array: *const SafeArray, index: *const i32, value: *mut c_void) -> HResult;
        fn SafeArrayDestroy(array: *mut SafeArray) -> HResult;
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, model: u32) -> HResult;
        fn CoCreateInstance(
            class: *const Guid,
            outer: *mut c_void,
            context: u32,
            id: *const Guid,
            object: *mut *mut c_void,
        ) -> HResult;
    }

    const WM_GETOBJECT: u32 = 0x3d;
    /// The window opens a dialog, renames its button, moves its focus there or to its input, and closes:
    /// messages of the test's own.
    const OPEN_DIALOG: u32 = 0x8001;
    const RENAME: u32 = 0x8002;
    const FOCUS: u32 = 0x8003;
    const CLOSE: u32 = 0x8004;
    const FOCUS_INPUT: u32 = 0x8005;
    const POPUP: u32 = 0x8000_0000;
    const DESCENDANTS: i32 = 4;
    const SUBTREE: i32 = 7;
    const CLIENT: Guid = Guid::new(0xff48dba4_60ef_4201_aa87_54103eef594e);
    /// The names by which a test knows its own window among all of the screen.
    const DIALOG_NAME: &str = "organza-access-test-dialog";
    const NEW_NAME: &str = "organza-access-test-button";

    thread_local! {
        static PAGE: RefCell<Option<Rc<TestPage>>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn procedure(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> isize {
        let page = PAGE.with_borrow(|page| page.clone());
        if let Some(page) = page {
            match message {
                WM_GETOBJECT => {
                    if let Some(answer) = answer(window, wparam, lparam, &page.lent()) {
                        return answer;
                    }
                }
                OPEN_DIALOG => {
                    let mut ui = page.ui.borrow_mut();
                    Theme::light().open_dialog(&mut ui, div().w(200.).h(100.));
                    let dialog = ui.access_tree().iter().find(|n| n.role == Role::Dialog).expect("it opened").id;
                    ui.set_access(dialog, |a| a.label = Some(DIALOG_NAME.into()));
                }
                RENAME | FOCUS | FOCUS_INPUT => {
                    let mut ui = page.ui.borrow_mut();
                    let first = |role| ui.access_tree().iter().find(|n| n.role == role).expect("one like that").id;
                    let (button, input) = (first(Role::Button), first(Role::TextField));
                    match message {
                        RENAME => ui.set_access(button, |a| a.label = Some(NEW_NAME.into())),
                        FOCUS => ui.focus_visible(button),
                        _ => ui.focus_visible(input),
                    }
                }
                WM_DESTROY => closed(window),
                _ => {}
            }
        }
        // SAFETY: the message is passed on as it came.
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }

    /// How a window of the tests is on the screen.
    #[derive(Clone, Copy, PartialEq)]
    enum Showing {
        Hidden,
        /// Shown far outside of every screen, without the focus and without a place in the task bar.
        OffScreen,
    }

    /// Runs a window until it is told to close. It gives its number at once, and again when the
    /// system has said that a client waits for its events. The answer is how often its button was pressed.
    fn window(showing: Showing, numbers: mpsc::Sender<usize>) -> u32 {
        const NO_ACTIVATE_TOOL: u32 = 0x0800_0080;
        const SHOW_NO_ACTIVATE: i32 = 4;
        let (x, y) = if showing == Showing::OffScreen { (-30000, -30000) } else { (37, 53) };
        let page = TestPage::new(1., form());
        PAGE.set(Some(page.clone()));
        let name: Vec<u16> = "organza-access-test\0".encode_utf16().collect();
        let none = ptr::null_mut();
        // SAFETY: the class and its name outlive the call, and the window is only used on this thread.
        unsafe {
            RegisterClassExW(&WNDCLASSEXW {
                size: size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                procedure,
                class_extra: 0,
                window_extra: 0,
                instance: none,
                icon: none,
                cursor: none,
                background: none,
                menu: ptr::null(),
                name: name.as_ptr(),
                small_icon: none,
            });
            let window = CreateWindowExW(
                NO_ACTIVATE_TOOL,
                name.as_ptr(),
                name.as_ptr(),
                POPUP,
                x,
                y,
                400,
                300,
                none,
                none,
                none,
                ptr::null(),
            );
            assert!(!window.is_null(), "a window");
            assert!(enter_apartment());
            // Where things are on the screen: the window has no frame, so its page starts at its corner.
            let whole = page.known_as(window as usize);
            assert_eq!(whole.rect(), Ok(UiaRect { left: x.into(), top: y.into(), width: 400., height: 300. }));
            let button = of(whole, Role::Button);
            let rect = button.rect().unwrap();
            assert_eq!((rect.left, rect.top), (x.into(), y.into()));
            assert_eq!(whole.at(rect.left + rect.width - 2., rect.top + rect.height - 2.), Ok(button.node));
            assert_eq!(whole.at(f64::from(x) - 7., f64::from(y) + 7.), Ok(None), "beside the window");
            if showing == Showing::OffScreen {
                ShowWindow(window, SHOW_NO_ACTIVATE);
            }
            numbers.send(window as usize).unwrap();
            let mut advised = Some(numbers);
            let mut message = MSG::default();
            while GetMessageW(&mut message, none, 0, 0) > 0 && message.message != CLOSE {
                DispatchMessageW(&message);
                page.turn();
                changed(window);
                if bridge(window as usize).is_some_and(|b| b.listeners.get() > 0)
                    && let Some(numbers) = advised.take()
                {
                    // The other test does not wait for this.
                    let _ = numbers.send(window as usize);
                }
            }
            DestroyWindow(window);
            assert!(bridge(window as usize).is_none(), "nothing is kept of a window that closed");
            SAVED.get()
        }
    }

    /// What the client heard: the event or the property, and the name or the new value.
    type Heard = (i32, String);
    type Ear = mpsc::Sender<Heard>;

    /// An event can be of another program, or of a window that closed since: such an element has no name.
    fn name(element: *const IUIAutomationElement) -> String {
        let mut value = Variant::empty();
        // SAFETY: the system gives a live element with an event, and the method writes a value.
        let read = unsafe { element.as_ref().map(|e| e.GetCurrentPropertyValue(property::NAME, &mut value)) };
        read.filter(|code| code.ok("the name").is_ok()).and_then(|_| value.as_text()).unwrap_or_default()
    }

    unsafe extern "system" fn heard(
        this: *const IUIAutomationEventHandler,
        sender: *const IUIAutomationElement,
        event: i32,
    ) -> HResult {
        // SAFETY: the table is only in objects of this type.
        let _ = unsafe { Object::<IUIAutomationEventHandler, Ear>::state(this) }.send((event, name(sender)));
        HResult::OK
    }

    unsafe extern "system" fn heard_property(
        this: *const IUIAutomationPropertyChangedEventHandler,
        _: *const IUIAutomationElement,
        property: i32,
        value: LentVariant,
    ) -> HResult {
        // SAFETY: as above.
        let ear = unsafe { Object::<IUIAutomationPropertyChangedEventHandler, Ear>::state(this) };
        let _ = ear.send((property, value.as_text().unwrap_or_default()));
        HResult::OK
    }

    /// The event has no number that a handler is given.
    const STRUCTURE: i32 = 20002;

    unsafe extern "system" fn heard_structure(
        this: *const IUIAutomationStructureChangedEventHandler,
        _: *const IUIAutomationElement,
        change: i32,
        _: *const SafeArray,
    ) -> HResult {
        // SAFETY: as above.
        let ear = unsafe { Object::<IUIAutomationStructureChangedEventHandler, Ear>::state(this) };
        let _ = ear.send((STRUCTURE, change.to_string()));
        HResult::OK
    }

    unsafe extern "system" fn heard_focus(
        this: *const IUIAutomationFocusChangedEventHandler,
        sender: *const IUIAutomationElement,
    ) -> HResult {
        // SAFETY: as above.
        let ear = unsafe { Object::<IUIAutomationFocusChangedEventHandler, Ear>::state(this) };
        let _ = ear.send((event::FOCUS_CHANGED, name(sender)));
        HResult::OK
    }

    static EVENTS: IUIAutomationEventHandlerVtable = IUIAutomationEventHandlerVtable {
        base: Object::<IUIAutomationEventHandler, Ear>::UNKNOWN,
        HandleAutomationEvent: heard,
    };
    static PROPERTIES: IUIAutomationPropertyChangedEventHandlerVtable =
        IUIAutomationPropertyChangedEventHandlerVtable {
            base: Object::<IUIAutomationPropertyChangedEventHandler, Ear>::UNKNOWN,
            HandlePropertyChangedEvent: heard_property,
        };
    static STRUCTURES: IUIAutomationStructureChangedEventHandlerVtable =
        IUIAutomationStructureChangedEventHandlerVtable {
            base: Object::<IUIAutomationStructureChangedEventHandler, Ear>::UNKNOWN,
            HandleStructureChangedEvent: heard_structure,
        };
    static FOCUSES: IUIAutomationFocusChangedEventHandlerVtable = IUIAutomationFocusChangedEventHandlerVtable {
        base: Object::<IUIAutomationFocusChangedEventHandler, Ear>::UNKNOWN,
        HandleFocusChangedEvent: heard_focus,
    };

    /// Waits for one event among all that come. Those of other windows are not looked at.
    fn wait_for(ear: &mpsc::Receiver<Heard>, event: i32, what: &str) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let left = end.saturating_duration_since(std::time::Instant::now());
            match ear.recv_timeout(left) {
                Ok((e, w)) if e == event && w == what => return,
                Ok(_) => {}
                Err(_) => panic!("event {event} of {what} did not come"),
            }
        }
    }

    /// One test at a time: of two clients that start at once in a process, one fails before it asks its window.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The system's client, on a thread of its own kind.
    fn client() -> Com<IUIAutomation> {
        // SAFETY: the call writes an owned object of the interface asked for.
        unsafe {
            CoInitializeEx(ptr::null_mut(), 0).ok("CoInitializeEx").unwrap();
            Com::made("CoCreateInstance", |out: *mut *mut IUIAutomation| {
                CoCreateInstance(&CLIENT, ptr::null_mut(), 1, &IUIAutomation::IID, out.cast())
            })
            .unwrap()
        }
    }

    fn property(element: &IUIAutomationElement, property: i32) -> Variant {
        let mut value = Variant::empty();
        // SAFETY: the method writes a value.
        unsafe { element.GetCurrentPropertyValue(property, &mut value) }.ok("GetCurrentPropertyValue").unwrap();
        value
    }

    fn pattern<I: Interface>(element: &IUIAutomationElement, pattern: i32) -> Com<I> {
        // SAFETY: the method writes an owned object of the interface asked for.
        unsafe {
            Com::made("GetCurrentPatternAs", |out: *mut *mut I| {
                element.GetCurrentPatternAs(pattern, &I::IID, out.cast())
            })
        }
        .unwrap()
    }

    #[test]
    fn a_client_of_the_system_reads_the_page_acts_on_it_and_hears_what_changed() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (numbers, number) = mpsc::channel();
        let shown = thread::spawn(move || window(Showing::Hidden, numbers));
        let window = number.recv().unwrap() as Hwnd;
        let client = client();
        // SAFETY: every call gets live interfaces and places for its answer.
        unsafe {
            let root = Com::made("ElementFromHandle", |out| client.ElementFromHandle(window, out)).unwrap();
            let any = Com::made("CreateTrueCondition", |out| client.CreateTrueCondition(out)).unwrap();
            let all = Com::made("FindAll", |out| root.FindAll(DESCENDANTS, any.as_ptr(), out)).unwrap();
            let count = got::<i32>(|out| all.get_Length(out));
            let elements: Vec<_> =
                (0..count).map(|n| Com::made("GetElement", |out| all.GetElement(n, out)).unwrap()).collect();
            let seen: Vec<(Option<i32>, String)> = elements
                .iter()
                .map(|e| (property(e, 30003).as_number(), property(e, 30005).as_text().unwrap_or_default()))
                .collect();
            for (kind, name) in [
                (control::BUTTON, "Save"),
                (control::CHECK_BOX, "Mail"),
                (control::SLIDER, "Volume"),
                (control::EDIT, "Name"),
                (control::COMBO_BOX, "Size"),
                (control::TEXT, "A heading"),
            ] {
                assert!(seen.contains(&(Some(kind), name.to_string())), "no {name} in {seen:?}");
            }
            let at = |name: &str| &elements[seen.iter().position(|(_, n)| n == name).unwrap()];
            let text = system_text("written");
            pattern::<IUIAutomationValuePattern>(at("Name"), 10002).SetValue(text).ok("SetValue").unwrap();
            SysFreeString(text);
            assert_eq!(property(at("Name"), 30045).as_text().as_deref(), Some("written"));
            let (ear, heard) = mpsc::channel();
            let events = Object::<IUIAutomationEventHandler, Ear>::make(&EVENTS, ear.clone());
            let properties = Object::<IUIAutomationPropertyChangedEventHandler, Ear>::make(&PROPERTIES, ear.clone());
            let structures = Object::<IUIAutomationStructureChangedEventHandler, Ear>::make(&STRUCTURES, ear);
            let (element, null) = (root.as_ptr(), ptr::null());
            for event in [event::WINDOW_OPENED, event::INVOKED] {
                client
                    .AddAutomationEventHandler(event, element, SUBTREE, null, events.as_ptr())
                    .ok("AddAutomationEventHandler")
                    .unwrap();
            }
            client
                .AddPropertyChangedEventHandlerNativeArray(
                    element,
                    SUBTREE,
                    null,
                    properties.as_ptr(),
                    &property::NAME,
                    1,
                )
                .ok("AddPropertyChangedEventHandlerNativeArray")
                .unwrap();
            client
                .AddStructureChangedEventHandler(element, SUBTREE, null, structures.as_ptr())
                .ok("AddStructureChangedEventHandler")
                .unwrap();
            pattern::<IUIAutomationInvokePattern>(at("Save"), 10000).Invoke().ok("Invoke").unwrap();
            wait_for(&heard, event::INVOKED, "Save");
            PostMessageW(window, RENAME, 0, 0);
            wait_for(&heard, property::NAME, NEW_NAME);
            PostMessageW(window, OPEN_DIALOG, 0, 0);
            wait_for(&heard, STRUCTURE, &CHILDREN_INVALIDATED.to_string());
            wait_for(&heard, event::WINDOW_OPENED, DIALOG_NAME);
            client.RemoveAllEventHandlers().ok("RemoveAllEventHandlers").unwrap();
            PostMessageW(window, CLOSE, 0, 0);
        }
        assert_eq!(shown.join().unwrap(), 1, "the client pressed the button once");
    }

    fn text_of(range: &IUIAutomationTextRange) -> String {
        let mut text = ptr::null_mut();
        // SAFETY: the method writes a text that the caller owns.
        unsafe {
            range.GetText(-1, &mut text).ok("GetText").unwrap();
            let read = read_text(text);
            SysFreeString(text);
            read
        }
    }

    /// The numbers of an array, which is freed.
    fn numbers_of(array: *mut SafeArray) -> Vec<f64> {
        // SAFETY: the array came from the system, holds numbers, and is not used again.
        unsafe {
            let last = got::<i32>(|out| SafeArrayGetUBound(array, 1, out));
            let numbers = (0..=last).map(|at| got::<f64>(|out| SafeArrayGetElement(array, &at, out.cast()))).collect();
            SafeArrayDestroy(array).ok("SafeArrayDestroy").unwrap();
            numbers
        }
    }

    #[test]
    fn a_client_of_the_system_walks_the_text_of_an_input_selects_in_it_and_hears_the_caret() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (numbers, number) = mpsc::channel();
        let shown = thread::spawn(move || window(Showing::Hidden, numbers));
        let window = number.recv().unwrap() as Hwnd;
        let client = client();
        // SAFETY: every call gets live interfaces and places for its answer.
        unsafe {
            let root = Com::made("ElementFromHandle", |out| client.ElementFromHandle(window, out)).unwrap();
            let any = Com::made("CreateTrueCondition", |out| client.CreateTrueCondition(out)).unwrap();
            let all = Com::made("FindAll", |out| root.FindAll(DESCENDANTS, any.as_ptr(), out)).unwrap();
            let input = (0..got::<i32>(|out| all.get_Length(out)))
                .map(|n| Com::made("GetElement", |out| all.GetElement(n, out)).unwrap())
                .find(|e| property(e, property::CONTROL_TYPE).as_number() == Some(control::EDIT))
                .expect("the input");
            let words = system_text("one two three");
            pattern::<IUIAutomationValuePattern>(&input, pattern::VALUE).SetValue(words).ok("SetValue").unwrap();
            SysFreeString(words);

            let text = pattern::<IUIAutomationTextPattern>(&input, pattern::TEXT);
            let all = Com::made("get_DocumentRange", |out| text.get_DocumentRange(out)).unwrap();
            assert_eq!(text_of(&all), "one two three");
            let word = Com::made("Clone", |out| all.Clone(out)).unwrap();
            word.ExpandToEnclosingUnit(unit::WORD).ok("ExpandToEnclosingUnit").unwrap();
            assert_eq!((text_of(&word), got(|out| word.Move(unit::WORD, 1, out))), ("one ".into(), 1));
            assert_eq!(text_of(&word), "two ");
            let order = got(|out| word.CompareEndpoints(endpoint::START, all.as_ptr(), endpoint::START, out));
            assert!(order > 0, "the system gives back the ranges that it got: {order}");
            let mut sides = ptr::null_mut();
            word.GetBoundingRectangles(&mut sides).ok("GetBoundingRectangles").unwrap();
            let sides = numbers_of(sides);
            assert_eq!((sides.len(), sides[2]), (4, 30.), "four letters of 7.5 pixels: {sides:?}");
            let middle = POINT { x: (sides[0] + 1.) as i32, y: (sides[1] + sides[3] / 2.) as i32 };
            let there = Com::made("RangeFromPoint", |out| text.RangeFromPoint(middle, out)).unwrap();
            assert_eq!(got(|out| there.CompareEndpoints(endpoint::START, word.as_ptr(), endpoint::START, out)), 0);
            let mut look = Variant::empty();
            word.GetAttributeValue(IS_READ_ONLY, &mut look).ok("GetAttributeValue").unwrap();
            assert_eq!(look.as_flag(), Some(false));
            const FONT_NAME: i32 = 40005;
            word.GetAttributeValue(FONT_NAME, &mut look).ok("GetAttributeValue").unwrap();
            assert!(look.as_text().is_none() && look.as_flag().is_none(), "the page does not say it");

            let (ear, heard) = mpsc::channel();
            let events = Object::<IUIAutomationEventHandler, Ear>::make(&EVENTS, ear);
            for event in [event::TEXT_SELECTION_CHANGED, event::TEXT_CHANGED] {
                client
                    .AddAutomationEventHandler(event, root.as_ptr(), SUBTREE, ptr::null(), events.as_ptr())
                    .ok("AddAutomationEventHandler")
                    .unwrap();
            }
            PostMessageW(window, FOCUS_INPUT, 0, 0);
            wait_for(&heard, event::TEXT_SELECTION_CHANGED, "Name");
            word.Select().ok("Select").unwrap();
            wait_for(&heard, event::TEXT_SELECTION_CHANGED, "Name");
            let chosen = Com::made("GetSelection", |out| text.GetSelection(out)).unwrap();
            assert_eq!(got::<i32>(|out| chosen.get_Length(out)), 1);
            let chosen = Com::made("GetElement", |out| chosen.GetElement(0, out)).unwrap();
            assert_eq!(text_of(&chosen), "two ");
            let words = system_text("other");
            pattern::<IUIAutomationValuePattern>(&input, pattern::VALUE).SetValue(words).ok("SetValue").unwrap();
            SysFreeString(words);
            wait_for(&heard, event::TEXT_CHANGED, "Name");
            client.RemoveAllEventHandlers().ok("RemoveAllEventHandlers").unwrap();
            PostMessageW(window, CLOSE, 0, 0);
        }
        shown.join().unwrap();
    }

    #[test]
    fn a_client_that_waited_for_the_whole_screen_before_the_window_opened_hears_it() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let client = client();
        let (ear, heard) = mpsc::channel();
        // SAFETY: every call gets live interfaces and places for its answer.
        unsafe {
            let screen = Com::made("GetRootElement", |out| client.GetRootElement(out)).unwrap();
            let events = Object::<IUIAutomationEventHandler, Ear>::make(&EVENTS, ear.clone());
            let focuses = Object::<IUIAutomationFocusChangedEventHandler, Ear>::make(&FOCUSES, ear.clone());
            client
                .AddAutomationEventHandler(event::WINDOW_OPENED, screen.as_ptr(), SUBTREE, ptr::null(), events.as_ptr())
                .ok("AddAutomationEventHandler")
                .unwrap();
            let properties = Object::<IUIAutomationPropertyChangedEventHandler, Ear>::make(&PROPERTIES, ear);
            client
                .AddPropertyChangedEventHandlerNativeArray(
                    screen.as_ptr(),
                    SUBTREE,
                    ptr::null(),
                    properties.as_ptr(),
                    &property::NAME,
                    1,
                )
                .ok("AddPropertyChangedEventHandlerNativeArray")
                .unwrap();
            client
                .AddFocusChangedEventHandler(ptr::null(), focuses.as_ptr())
                .ok("AddFocusChangedEventHandler")
                .unwrap();
            let (numbers, number) = mpsc::channel();
            let shown = thread::spawn(move || window(Showing::OffScreen, numbers));
            let window = number.recv().unwrap() as Hwnd;
            let long = std::time::Duration::from_secs(10);
            number.recv_timeout(long).expect("the system says to the new window that a client waits");
            PostMessageW(window, RENAME, 0, 0);
            wait_for(&heard, property::NAME, NEW_NAME);
            PostMessageW(window, FOCUS, 0, 0);
            wait_for(&heard, event::FOCUS_CHANGED, NEW_NAME);
            PostMessageW(window, OPEN_DIALOG, 0, 0);
            wait_for(&heard, event::WINDOW_OPENED, DIALOG_NAME);
            client.RemoveAllEventHandlers().ok("RemoveAllEventHandlers").unwrap();
            PostMessageW(window, CLOSE, 0, 0);
            assert_eq!(shown.join().unwrap(), 0);
        }
    }
}
