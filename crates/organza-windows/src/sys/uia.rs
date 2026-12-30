//! UI Automation: what a window answers a screen reader. Its library is loaded
//! when one first asks.

use std::ffi::c_void;
use std::mem::ManuallyDrop;

use super::Hwnd;
use super::com::{Com, HResult, IUnknown, interface};
use super::library::late_functions;

/// The `lparam` of a `WM_GETOBJECT` that asks for the window's provider.
pub const ROOT_OBJECT: i32 = -25;
/// The first number of the id of an element inside a window.
pub const APPEND_RUNTIME_ID: i32 = 3;

/// The element is no longer there.
pub const ELEMENT_NOT_AVAILABLE: HResult = HResult(0x8004_0201_u32 as i32);
/// An argument that is no use.
pub const INVALID_ARGUMENT: HResult = HResult(0x8007_0057_u32 as i32);
/// The element cannot do that now.
pub const INVALID_OPERATION: HResult = HResult(0x8013_1509_u32 as i32);

/// The provider answers from the process that has the window.
pub const SERVER_SIDE_PROVIDER: i32 = 0x2;
/// Calls come on the thread that made the provider.
pub const USE_COM_THREADING: i32 = 0x20;

/// The patterns: what an element can do.
pub mod pattern {
    pub const INVOKE: i32 = 10000;
    pub const VALUE: i32 = 10002;
    pub const RANGE_VALUE: i32 = 10003;
    pub const EXPAND_COLLAPSE: i32 = 10005;
    pub const WINDOW: i32 = 10009;
    pub const TEXT: i32 = 10014;
    pub const TOGGLE: i32 = 10015;
}

/// The properties of an element.
pub mod property {
    pub const CONTROL_TYPE: i32 = 30003;
    pub const NAME: i32 = 30005;
    pub const HAS_KEYBOARD_FOCUS: i32 = 30008;
    pub const IS_KEYBOARD_FOCUSABLE: i32 = 30009;
    pub const IS_ENABLED: i32 = 30010;
    pub const HELP_TEXT: i32 = 30013;
    pub const IS_CONTROL_ELEMENT: i32 = 30016;
    pub const IS_CONTENT_ELEMENT: i32 = 30017;
    pub const IS_PASSWORD: i32 = 30019;
    pub const IS_OFFSCREEN: i32 = 30022;
    pub const FRAMEWORK_ID: i32 = 30024;
    pub const VALUE: i32 = 30045;
    pub const RANGE_VALUE: i32 = 30047;
    pub const IS_SELECTED: i32 = 30079;
    pub const TOGGLE_STATE: i32 = 30086;
    pub const ARIA_ROLE: i32 = 30101;
    pub const LIVE_SETTING: i32 = 30135;
    pub const POSITION_IN_SET: i32 = 30152;
    pub const HEADING_LEVEL: i32 = 30173;
    pub const IS_DIALOG: i32 = 30174;
}

/// The events that a provider raises itself.
pub mod event {
    pub const MENU_OPENED: i32 = 20003;
    pub const FOCUS_CHANGED: i32 = 20005;
    pub const INVOKED: i32 = 20009;
    pub const SELECTION_CHANGED: i32 = 20013;
    pub const TEXT_SELECTION_CHANGED: i32 = 20014;
    pub const TEXT_CHANGED: i32 = 20015;
    pub const WINDOW_OPENED: i32 = 20016;
    /// A message came that nobody asked for.
    pub const LIVE_REGION_CHANGED: i32 = 20024;
}

/// What an element is.
pub mod control {
    pub const BUTTON: i32 = 50000;
    pub const CHECK_BOX: i32 = 50002;
    pub const COMBO_BOX: i32 = 50003;
    pub const EDIT: i32 = 50004;
    pub const HYPERLINK: i32 = 50005;
    pub const IMAGE: i32 = 50006;
    pub const LIST_ITEM: i32 = 50007;
    pub const LIST: i32 = 50008;
    pub const MENU: i32 = 50009;
    pub const MENU_ITEM: i32 = 50011;
    pub const PROGRESS_BAR: i32 = 50012;
    pub const RADIO_BUTTON: i32 = 50013;
    pub const SLIDER: i32 = 50015;
    pub const STATUS_BAR: i32 = 50017;
    pub const TAB: i32 = 50018;
    pub const TAB_ITEM: i32 = 50019;
    pub const TEXT: i32 = 50020;
    pub const GROUP: i32 = 50026;
    pub const WINDOW: i32 = 50032;
}

/// The parts that a client walks a text by.
pub mod unit {
    pub const CHARACTER: i32 = 0;
    /// Letters with one look.
    pub const FORMAT: i32 = 1;
    pub const WORD: i32 = 2;
    pub const LINE: i32 = 3;
    pub const PARAGRAPH: i32 = 4;
    pub const PAGE: i32 = 5;
    pub const DOCUMENT: i32 = 6;
}

/// The end of a range that a client means.
pub mod endpoint {
    pub const START: i32 = 0;
    pub const END: i32 = 1;
}

/// The attribute of a text that nobody can change it.
pub const IS_READ_ONLY: i32 = 40015;
/// A text of which one part at a time can be selected.
pub const SINGLE_SELECTION: i32 = 1;

/// Of a message that is said when the screen reader has finished what it says.
pub const LIVE_POLITE: i32 = 1;

/// The second level of heading.
pub const HEADING_LEVEL_2: i32 = 80052;

/// Where [`IRawElementProviderFragment::Navigate`] goes.
pub mod direction {
    pub const PARENT: i32 = 0;
    pub const NEXT_SIBLING: i32 = 1;
    pub const PREVIOUS_SIBLING: i32 = 2;
    pub const FIRST_CHILD: i32 = 3;
    pub const LAST_CHILD: i32 = 4;
}

/// Something that opens is closed.
pub const COLLAPSED: i32 = 0;
pub const EXPANDED: i32 = 1;
/// A window that is neither maximized nor minimized.
pub const WINDOW_NORMAL: i32 = 0;
/// A window that takes input.
pub const WINDOW_READY: i32 = 2;

/// All children of an element may be others now.
pub const CHILDREN_INVALIDATED: i32 = 2;

/// A rectangle of the screen, in device pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiaRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// A place on the screen, in device pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiaPoint {
    pub x: f64,
    pub y: f64,
}

/// An array of the system's, which its reader frees.
pub type SafeArray = c_void;

const VT_EMPTY: u16 = 0;
const VT_I4: u16 = 3;
const VT_R8: u16 = 5;
const VT_BSTR: u16 = 8;
const VT_BOOL: u16 = 11;
const VT_UNKNOWN: u16 = 13;

/// A value of one of several types. It owns its text or its object until the system takes it.
#[repr(C)]
pub struct Variant {
    kind: u16,
    reserved: [u16; 3],
    value: VariantValue,
}

/// A [`Variant`] whose text or object belongs to another.
pub type LentVariant = ManuallyDrop<Variant>;

#[repr(C)]
union VariantValue {
    long: i32,
    double: f64,
    flag: i16,
    text: *mut u16,
    object: *mut IUnknown,
    /// The largest member, for the size.
    record: [*mut c_void; 2],
}

impl Variant {
    fn new(kind: u16, value: VariantValue) -> Variant {
        Variant { kind, reserved: [0; 3], value }
    }

    /// No value.
    pub fn empty() -> Variant {
        Variant::new(VT_EMPTY, VariantValue { record: [std::ptr::null_mut(); 2] })
    }

    /// A whole number.
    pub fn number(value: i32) -> Variant {
        Variant::new(VT_I4, VariantValue { long: value })
    }

    /// A number.
    pub fn real(value: f64) -> Variant {
        Variant::new(VT_R8, VariantValue { double: value })
    }

    /// Yes or no.
    pub fn flag(value: bool) -> Variant {
        Variant::new(VT_BOOL, VariantValue { flag: if value { -1 } else { 0 } })
    }

    /// A text.
    pub fn text(value: &str) -> Variant {
        Variant::new(VT_BSTR, VariantValue { text: system_text(value) })
    }

    /// An object.
    pub fn object(value: Com<IUnknown>) -> Variant {
        Variant::new(VT_UNKNOWN, VariantValue { object: ManuallyDrop::new(value).as_ptr() })
    }

    /// The value for a call that takes it whole and leaves it to the caller.
    /// It is only read while this one lives.
    pub fn lent(&self) -> LentVariant {
        // SAFETY: the copy is never dropped, so the text or the object keeps its one owner.
        ManuallyDrop::new(unsafe { std::ptr::read(self) })
    }

    /// The whole number, if it is one.
    pub fn as_number(&self) -> Option<i32> {
        match self.kind {
            // SAFETY: the kind says which member was written.
            VT_I4 => Some(unsafe { self.value.long }),
            _ => None,
        }
    }

    /// Yes or no, if it is that.
    pub fn as_flag(&self) -> Option<bool> {
        match self.kind {
            // SAFETY: the kind says which member was written.
            VT_BOOL => Some(unsafe { self.value.flag } != 0),
            _ => None,
        }
    }

    /// The text, if it is one.
    pub fn as_text(&self) -> Option<String> {
        match self.kind {
            // SAFETY: the kind says which member was written, and the variant still owns the text.
            VT_BSTR => Some(unsafe { read_text(self.value.text) }),
            _ => None,
        }
    }
}

impl Drop for Variant {
    fn drop(&mut self) {
        // SAFETY: the kind says which member was written. The variant owns it, and is not used again.
        unsafe {
            match self.kind {
                VT_BSTR => drop(SysFreeString(self.value.text)),
                VT_UNKNOWN => drop(Com::from_raw(self.value.object)),
                _ => {}
            }
        }
    }
}

late_functions! { "oleaut32.dll":
    /// A text of the system's own, with its length before it. Null when there is no memory.
    fn SysAllocStringLen(text: *const u16, length: u32) -> *mut u16;
    /// Frees such a text. Null is fine.
    fn SysFreeString(text: *mut u16) -> ();
    /// The length of such a text. Zero for null.
    fn SysStringLen(text: *const u16) -> u32;
    fn SafeArrayCreateVector(kind: u16, first: i32, count: u32) -> *mut SafeArray;
    fn SafeArrayPutElement(array: *mut SafeArray, index: *const i32, value: *const c_void) -> HResult;
}

late_functions! { "ole32.dll":
    fn CoInitializeEx(reserved: *mut c_void, model: u32) -> HResult;
}

late_functions! { "uiautomationcore.dll":
    /// The answer to a `WM_GETOBJECT`. With no provider, the window has none any more.
    fn UiaReturnRawElementProvider(
        window: Hwnd, wparam: usize, lparam: isize, provider: *const IRawElementProviderSimple,
    ) -> isize;
    fn UiaHostProviderFromHwnd(window: Hwnd, provider: *mut *mut IRawElementProviderSimple) -> HResult;
    fn UiaRaiseAutomationEvent(provider: *const IRawElementProviderSimple, event: i32) -> HResult;
    fn UiaRaiseAutomationPropertyChangedEvent(
        provider: *const IRawElementProviderSimple, property: i32, old: LentVariant, new: LentVariant,
    ) -> HResult;
    fn UiaRaiseStructureChangedEvent(
        provider: *const IRawElementProviderSimple, change: i32, id: *const i32, length: i32,
    ) -> HResult;
    fn UiaGetReservedNotSupportedValue(value: *mut *mut IUnknown) -> HResult;
}

/// The answer for an attribute of a text that the text does not know.
pub fn not_supported() -> Variant {
    let mut value = std::ptr::null_mut();
    // SAFETY: the call writes a reference that the caller owns, or nothing.
    let value = unsafe { UiaGetReservedNotSupportedValue(&mut value).and_then(|_| Com::from_raw(value)) };
    value.map_or_else(Variant::empty, Variant::object)
}

/// The apartment in which every call comes on the thread that made the object.
const APARTMENT_THREADED: u32 = 2;

/// Puts this thread in an apartment where calls to its objects come on the
/// thread itself. `false` when the thread is already in the other kind.
pub fn enter_apartment() -> bool {
    // SAFETY: the reserved argument is null. The thread stays in the apartment as long as it lives.
    unsafe { CoInitializeEx(std::ptr::null_mut(), APARTMENT_THREADED) }.is_some_and(|code| code.0 >= 0)
}

/// `text` as a text of the system's own, which its reader frees. Null when there is no memory.
pub fn system_text(text: &str) -> *mut u16 {
    let units: Vec<u16> = text.encode_utf16().collect();
    let Ok(length) = u32::try_from(units.len()) else { return std::ptr::null_mut() };
    // SAFETY: the pointer has as many units as the length says.
    unsafe { SysAllocStringLen(units.as_ptr(), length) }.unwrap_or(std::ptr::null_mut())
}

/// The characters of a text of the system's own.
///
/// # Safety
///
/// `text` is null or came from the system as such a text and is not freed.
pub unsafe fn read_text(text: *const u16) -> String {
    // SAFETY: the caller says what it is, and null has the length zero.
    unsafe {
        match SysStringLen(text) {
            Some(length) if length > 0 => String::from_utf16_lossy(std::slice::from_raw_parts(text, length as usize)),
            _ => String::new(),
        }
    }
}

/// The characters up to the zero at the end of `text`. Empty for null.
///
/// # Safety
///
/// `text` is null or ends with a zero.
pub unsafe fn read_wide(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: the caller says that a zero comes, and nothing past it is read.
    unsafe {
        let length = (0..).take_while(|&at| *text.add(at) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
    }
}

/// An array of `kind` with the values that `elements` point to, which its reader frees. Null when there is no memory.
///
/// # Safety
///
/// Each pointer is what `SafeArrayPutElement` takes for a value of `kind`, and is good during the call.
unsafe fn system_array(kind: u16, elements: impl ExactSizeIterator<Item = *const c_void>) -> *mut SafeArray {
    // SAFETY: the array has room for as many values as are put in it, each at its own index. The caller vouches
    // for the values, which the array copies.
    unsafe {
        let array = SafeArrayCreateVector(kind, 0, elements.len() as u32).unwrap_or(std::ptr::null_mut());
        if !array.is_null() {
            for (at, element) in elements.enumerate() {
                let _ = SafeArrayPutElement(array, &(at as i32), element);
            }
        }
        array
    }
}

/// An array of whole numbers, which its reader frees. Null when there is no memory.
pub fn system_numbers(numbers: &[i32]) -> *mut SafeArray {
    // SAFETY: a whole number is taken by a pointer to it.
    unsafe { system_array(VT_I4, numbers.iter().map(|number| std::ptr::from_ref(number).cast())) }
}

/// An array of numbers, as [`system_numbers`].
pub fn system_reals(numbers: &[f64]) -> *mut SafeArray {
    // SAFETY: a number is taken by a pointer to it.
    unsafe { system_array(VT_R8, numbers.iter().map(|number| std::ptr::from_ref(number).cast())) }
}

/// An array of objects, as [`system_numbers`]. It has references of its own.
pub fn system_objects(objects: &[Com<IUnknown>]) -> *mut SafeArray {
    // SAFETY: an object is taken by its own pointer.
    unsafe { system_array(VT_UNKNOWN, objects.iter().map(|object| object.as_ptr().cast_const().cast())) }
}

interface! {
    /// An element: its properties and what it can do.
    IRawElementProviderSimple, IRawElementProviderSimpleVtable: IUnknown, 0xd6dd68d1_86fd_4332_8666_9abedea2d24c {
        fn get_ProviderOptions(options: *mut i32) -> HResult;
        fn GetPatternProvider(pattern: i32, provider: *mut *mut IUnknown) -> HResult;
        fn GetPropertyValue(property: i32, value: *mut Variant) -> HResult;
        fn get_HostRawElementProvider(host: *mut *mut IRawElementProviderSimple) -> HResult;
    }
}

interface! {
    /// An element inside a window: its place and its neighbours.
    IRawElementProviderFragment, IRawElementProviderFragmentVtable: IUnknown, 0xf7063da8_8359_439c_9297_bbc5299a7d87 {
        fn Navigate(direction: i32, to: *mut *mut IRawElementProviderFragment) -> HResult;
        fn GetRuntimeId(id: *mut *mut SafeArray) -> HResult;
        fn get_BoundingRectangle(rect: *mut UiaRect) -> HResult;
        fn GetEmbeddedFragmentRoots(roots: *mut *mut SafeArray) -> HResult;
        fn SetFocus() -> HResult;
        fn get_FragmentRoot(root: *mut *mut IRawElementProviderFragmentRoot) -> HResult;
    }
}

interface! {
    /// The element of the window itself.
    IRawElementProviderFragmentRoot, IRawElementProviderFragmentRootVtable: IUnknown,
    0x620ce2a5_ab8f_40a9_86cb_de3c75599b58 {
        fn ElementProviderFromPoint(x: f64, y: f64, provider: *mut *mut IRawElementProviderFragment) -> HResult;
        fn GetFocus(provider: *mut *mut IRawElementProviderFragment) -> HResult;
    }
}

interface! {
    /// Hears which events a client waits for.
    IRawElementProviderAdviseEvents, IRawElementProviderAdviseEventsVtable: IUnknown,
    0xa407b27b_0f6d_4427_9292_473c7bf93258 {
        fn AdviseEventAdded(event: i32, properties: *const SafeArray) -> HResult;
        fn AdviseEventRemoved(event: i32, properties: *const SafeArray) -> HResult;
    }
}

interface! {
    /// Something to press.
    IInvokeProvider, IInvokeProviderVtable: IUnknown, 0x54fcb24b_e18e_47a2_b4d3_eccbe77599a2 {
        fn Invoke() -> HResult;
    }
}

interface! {
    /// Something that is on or off.
    IToggleProvider, IToggleProviderVtable: IUnknown, 0x56d00bd0_c4f4_433c_a836_1a52a57e0892 {
        fn Toggle() -> HResult;
        fn get_ToggleState(state: *mut i32) -> HResult;
    }
}

interface! {
    /// A number between two others.
    IRangeValueProvider, IRangeValueProviderVtable: IUnknown, 0x36dc7aef_33e6_4691_afe1_2be7274b3d33 {
        fn SetValue(value: f64) -> HResult;
        fn get_Value(value: *mut f64) -> HResult;
        fn get_IsReadOnly(fixed: *mut i32) -> HResult;
        fn get_Maximum(value: *mut f64) -> HResult;
        fn get_Minimum(value: *mut f64) -> HResult;
        fn get_LargeChange(value: *mut f64) -> HResult;
        fn get_SmallChange(value: *mut f64) -> HResult;
    }
}

interface! {
    /// Something that holds a text.
    IValueProvider, IValueProviderVtable: IUnknown, 0xc7935180_6fb3_4201_b174_7df73adbf64a {
        fn SetValue(value: *const u16) -> HResult;
        fn get_Value(value: *mut *mut u16) -> HResult;
        fn get_IsReadOnly(fixed: *mut i32) -> HResult;
    }
}

interface! {
    /// Something that opens and closes.
    IExpandCollapseProvider, IExpandCollapseProviderVtable: IUnknown, 0xd847d3a5_cab0_4a98_8c32_ecb45c59ad24 {
        fn Expand() -> HResult;
        fn Collapse() -> HResult;
        fn get_ExpandCollapseState(state: *mut i32) -> HResult;
    }
}

interface! {
    /// A window, or a dialog in one.
    IWindowProvider, IWindowProviderVtable: IUnknown, 0x987df77b_db06_4d77_8f8a_86a9c3bb90b9 {
        fn SetVisualState(state: i32) -> HResult;
        fn Close() -> HResult;
        fn WaitForInputIdle(milliseconds: i32, idle: *mut i32) -> HResult;
        fn get_CanMaximize(can: *mut i32) -> HResult;
        fn get_CanMinimize(can: *mut i32) -> HResult;
        fn get_IsModal(modal: *mut i32) -> HResult;
        fn get_WindowVisualState(state: *mut i32) -> HResult;
        fn get_WindowInteractionState(state: *mut i32) -> HResult;
        fn get_IsTopmost(topmost: *mut i32) -> HResult;
    }
}

interface! {
    /// A text that is read letter by letter.
    ITextProvider, ITextProviderVtable: IUnknown, 0x3589c92c_63f3_4367_99bb_ada653b77cf2 {
        fn GetSelection(ranges: *mut *mut SafeArray) -> HResult;
        fn GetVisibleRanges(ranges: *mut *mut SafeArray) -> HResult;
        fn RangeFromChild(child: *const IRawElementProviderSimple, range: *mut *mut ITextRangeProvider) -> HResult;
        fn RangeFromPoint(at: UiaPoint, range: *mut *mut ITextRangeProvider) -> HResult;
        fn get_DocumentRange(range: *mut *mut ITextRangeProvider) -> HResult;
        fn get_SupportedTextSelection(kind: *mut i32) -> HResult;
    }
}

interface! {
    /// A part of a text, whose ends a client moves.
    ITextRangeProvider, ITextRangeProviderVtable: IUnknown, 0x5347ad7b_c355_46f8_aff5_909033582f63 {
        fn Clone(range: *mut *mut ITextRangeProvider) -> HResult;
        fn Compare(other: *const ITextRangeProvider, same: *mut i32) -> HResult;
        fn CompareEndpoints(end: i32, other: *const ITextRangeProvider, of_other: i32, order: *mut i32) -> HResult;
        fn ExpandToEnclosingUnit(unit: i32) -> HResult;
        fn FindAttribute(
            attribute: i32, value: LentVariant, backward: i32, range: *mut *mut ITextRangeProvider,
        ) -> HResult;
        fn FindText(text: *const u16, backward: i32, any_case: i32, range: *mut *mut ITextRangeProvider) -> HResult;
        fn GetAttributeValue(attribute: i32, value: *mut Variant) -> HResult;
        fn GetBoundingRectangles(sides: *mut *mut SafeArray) -> HResult;
        fn GetEnclosingElement(element: *mut *mut IRawElementProviderSimple) -> HResult;
        fn GetText(most: i32, text: *mut *mut u16) -> HResult;
        fn Move(unit: i32, count: i32, moved: *mut i32) -> HResult;
        fn MoveEndpointByUnit(end: i32, unit: i32, count: i32, moved: *mut i32) -> HResult;
        fn MoveEndpointByRange(end: i32, other: *const ITextRangeProvider, of_other: i32) -> HResult;
        fn Select() -> HResult;
        fn AddToSelection() -> HResult;
        fn RemoveFromSelection() -> HResult;
        fn ScrollIntoView(to_top: i32) -> HResult;
        fn GetChildren(children: *mut *mut SafeArray) -> HResult;
    }
}
