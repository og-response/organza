use std::sync::mpsc;
use std::thread;

use organza::text::FakeText;
use organza::{El, div, size, text};
use organza_widgets::Theme;

use super::*;
use crate::sys::com::interface;
use crate::sys::{Guid, Handle, Interface};

/// A page and the closures that wait for its next turn.
struct TestPage {
    ui: RefCell<Ui>,
    waiting: RefCell<Vec<queue::Job>>,
}

impl TestPage {
    fn new(scale: f32, root: El) -> Rc<TestPage> {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), scale, root);
        ui.prepare();
        Rc::new(TestPage { ui: RefCell::new(ui), waiting: RefCell::default() })
    }

    /// Runs what waits, as the window does when it turns.
    fn turn(&self) {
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
    fn known_as(self: &Rc<Self>, window: usize) -> Element {
        let bridge = Bridge {
            page: self.lent(),
            snapshot: RefCell::default(),
            stale: Cell::new(true),
            untold: RefCell::default(),
        };
        WINDOWS.with_borrow_mut(|windows| windows.insert(window, Rc::new(bridge)));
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

fn of(window: Element, role: Role) -> Element {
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
fn got<T: Default>(call: impl FnOnce(*mut T) -> HResult) -> T {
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
        assert_eq!(range.SetValue(f64::NAN), HResult::OK, "no number moves nothing");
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
    WINDOWS.with_borrow_mut(|windows| windows.clear());
    let mut value = Variant::empty();
    // SAFETY: the method writes a value, or leaves it.
    let gone = unsafe { provider(1, None).unwrap().GetPropertyValue(property::NAME, &mut value) };
    assert_eq!(gone, ELEMENT_NOT_AVAILABLE, "the window went");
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

    interface! {
        /// The client of UI Automation. Only the first methods are declared, up to the last that is called.
        IUIAutomation, IUIAutomationVtable: IUnknown, 0x30cbe57d_d9d0_452a_ab13_7ac5ac4825ee {
            fn CompareElements(one: *const c_void, other: *const c_void, same: *mut i32) -> HResult;
            fn CompareRuntimeIds(one: *const c_void, other: *const c_void, same: *mut i32) -> HResult;
            fn GetRootElement(root: *mut *mut c_void) -> HResult;
            fn ElementFromHandle(window: Hwnd, element: *mut *mut IUIAutomationElement) -> HResult;
            fn ElementFromPoint(at: Place, element: *mut *mut c_void) -> HResult;
            fn GetFocusedElement(element: *mut *mut c_void) -> HResult;
            fn GetRootElementBuildCache(cache: *const c_void, root: *mut *mut c_void) -> HResult;
            fn ElementFromHandleBuildCache(window: Hwnd, cache: *const c_void, element: *mut *mut c_void) -> HResult;
            fn ElementFromPointBuildCache(at: Place, cache: *const c_void, element: *mut *mut c_void) -> HResult;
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

    use std::ffi::c_void;

    /// A class of windows.
    #[repr(C)]
    struct WindowClass {
        size: u32,
        style: u32,
        procedure: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize,
        class_extra: i32,
        window_extra: i32,
        instance: Handle,
        icon: Handle,
        cursor: Handle,
        background: Handle,
        menu: *const u16,
        name: *const u16,
        small_icon: Handle,
    }

    #[repr(C)]
    #[derive(Default)]
    struct Message {
        window: usize,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        place: Place,
        extra: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassExW(class: *const WindowClass) -> u16;
        fn CreateWindowExW(
            extended: u32,
            class: *const u16,
            title: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: Hwnd,
            menu: Handle,
            instance: Handle,
            extra: *const c_void,
        ) -> Hwnd;
        fn DestroyWindow(window: Hwnd) -> i32;
        fn DefWindowProcW(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> isize;
        fn GetMessageW(message: *mut Message, window: Hwnd, first: u32, last: u32) -> i32;
        fn DispatchMessageW(message: *const Message) -> isize;
        fn PostMessageW(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> i32;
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

    const WM_DESTROY: u32 = 0x2;
    const WM_GETOBJECT: u32 = 0x3d;
    /// The window opens a dialog, and closes: messages of the test's own.
    const OPEN_DIALOG: u32 = 0x8001;
    const CLOSE: u32 = 0x8002;
    const POPUP: u32 = 0x8000_0000;
    const DESCENDANTS: i32 = 4;
    const SUBTREE: i32 = 7;
    const CLIENT: Guid = Guid::new(0xff48dba4_60ef_4201_aa87_54103eef594e);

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
                    Theme::light().open_dialog(&mut page.ui.borrow_mut(), div().w(200.).h(100.));
                }
                WM_DESTROY => closed(window),
                _ => {}
            }
        }
        // SAFETY: the message is passed on as it came.
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }

    /// Runs a window that is never shown, until it is told to close, and gives its number at once.
    fn window(numbers: mpsc::Sender<usize>) {
        let page = TestPage::new(1., form());
        PAGE.set(Some(page.clone()));
        let name: Vec<u16> = "organza-access-test\0".encode_utf16().collect();
        let none = ptr::null_mut();
        // SAFETY: the class and its name outlive the call, and the window is only used on this thread.
        unsafe {
            RegisterClassExW(&WindowClass {
                size: size_of::<WindowClass>() as u32,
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
            let window =
                CreateWindowExW(0, name.as_ptr(), name.as_ptr(), POPUP, 0, 0, 400, 300, none, none, none, ptr::null());
            assert!(!window.is_null(), "a window that is not shown");
            assert!(enter_apartment());
            numbers.send(window as usize).unwrap();
            let mut message = Message::default();
            while GetMessageW(&mut message, none, 0, 0) > 0 && message.message != CLOSE {
                DispatchMessageW(&message);
                page.turn();
                changed(window);
            }
            assert_eq!(SAVED.get(), 1, "the client pressed the button once");
            DestroyWindow(window);
            assert!(bridge(window as usize).is_none(), "nothing is kept of a window that closed");
        }
    }

    unsafe extern "system" fn heard(
        this: *const IUIAutomationEventHandler,
        _: *const IUIAutomationElement,
        event: i32,
    ) -> HResult {
        // SAFETY: the table is only in objects of this type.
        let events = unsafe { Object::<IUIAutomationEventHandler, mpsc::Sender<i32>>::state(this) };
        let _ = events.send(event);
        HResult::OK
    }

    static HANDLER: IUIAutomationEventHandlerVtable = IUIAutomationEventHandlerVtable {
        base: Object::<IUIAutomationEventHandler, mpsc::Sender<i32>>::UNKNOWN,
        HandleAutomationEvent: heard,
    };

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
    fn a_client_of_the_system_reads_the_page_writes_to_it_and_hears_a_dialog() {
        let (numbers, number) = mpsc::channel();
        let shown = thread::spawn(move || window(numbers));
        let window = number.recv().unwrap() as Hwnd;
        // SAFETY: every call gets live interfaces and places for its answer.
        unsafe {
            CoInitializeEx(ptr::null_mut(), 0).ok("CoInitializeEx").unwrap();
            let client: Com<IUIAutomation> = Com::made("CoCreateInstance", |out: *mut *mut IUIAutomation| {
                CoCreateInstance(&CLIENT, ptr::null_mut(), 1, &IUIAutomation::IID, out.cast())
            })
            .unwrap();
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
            pattern::<IUIAutomationInvokePattern>(at("Save"), 10000).Invoke().ok("Invoke").unwrap();

            let (events, event) = mpsc::channel();
            let handler = Object::<IUIAutomationEventHandler, mpsc::Sender<i32>>::make(&HANDLER, events);
            client
                .AddAutomationEventHandler(event::WINDOW_OPENED, root.as_ptr(), SUBTREE, ptr::null(), handler.as_ptr())
                .ok("AddAutomationEventHandler")
                .unwrap();
            PostMessageW(window, OPEN_DIALOG, 0, 0);
            let heard = event.recv_timeout(std::time::Duration::from_secs(10));
            assert_eq!(heard, Ok(event::WINDOW_OPENED));
            client
                .RemoveAutomationEventHandler(event::WINDOW_OPENED, root.as_ptr(), handler.as_ptr())
                .ok("RemoveAutomationEventHandler")
                .unwrap();
            PostMessageW(window, CLOSE, 0, 0);
        }
        shown.join().unwrap();
    }
}
