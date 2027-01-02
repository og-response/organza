//! What the layer says of the system, checked against the running system: every
//! message and every method by its type in the runtime, every number and every
//! struct by the SDK's headers. Then the rules of ownership, blocks and classes.

use std::cell::Cell;
use std::ffi::{CStr, CString, c_char};
use std::mem::{align_of, offset_of, size_of};
use std::process::Command;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(target_os = "macos")]
use super::appkit::NSTextInputClient;
use super::block::Block;
use super::core_foundation::{self, CFRange, CFString};
use super::dispatch::Semaphore;
use super::foundation::{self, NSArray, NSNumber, NSObject, NSString};
use super::geometry::*;
use super::message::{Argument, Sent, To, arguments, gives_ownership};
use super::metal::{
    MTLDepthStencilDescriptor, MTLPixelFormat, MTLRenderPassDescriptor, MTLRenderPipelineDescriptor,
    MTLTextureDescriptor,
};
use super::runtime::{Bool, Class, ClassType, Object, ObjectType, Owner, allocate, object_types};
use super::subclass::{Defined, Protocol, Subclass, objc_getProtocol};
use super::{MainThreadMarker, Retained, Sel, Weak, autoreleasepool, messages, selector, subclass};
#[cfg(target_os = "ios")]
use crate::ios;
use crate::line_text;
#[cfg(target_os = "macos")]
use crate::{access_element, menu, notifications, program, view};

/// `struct objc_method`, which only the runtime looks into.
#[repr(C)]
struct Method(Object);

/// `struct objc_method_description`.
#[repr(C)]
struct Description {
    name: Option<Sel>,
    types: *const c_char,
}

#[link(name = "objc", kind = "dylib")]
unsafe extern "C-unwind" {
    fn objc_getClass(name: *const c_char) -> *const Class;
    fn object_getClass(object: *const Object) -> *const Class;
    fn class_getInstanceMethod(class: *const Class, name: Sel) -> *const Method;
    fn class_getClassMethod(class: *const Class, name: Sel) -> *const Method;
    fn class_getSuperclass(class: *const Class) -> *const Class;
    #[cfg(target_os = "macos")]
    fn class_conformsToProtocol(class: *const Class, protocol: *const Protocol) -> Bool;
    fn method_getTypeEncoding(method: *const Method) -> *const c_char;
    fn protocol_getMethodDescription(
        protocol: *const Protocol,
        name: Sel,
        required: Bool,
        instance: Bool,
    ) -> Description;
}

fn name_of(text: &str) -> CString {
    CString::new(text).expect("a name has no NUL")
}

fn class(name: &str) -> &'static Class {
    // SAFETY: the name ends in NUL, and a class lives as long as the process.
    unsafe { objc_getClass(name_of(name).as_ptr()).as_ref() }.unwrap_or_else(|| panic!("there is no class {name}"))
}

/// The types of a method of `class`, its own or one it inherits.
fn class_types(class: *const Class, selector: &str, of_class: bool) -> Option<String> {
    let name = Sel::register(&name_of(selector));
    // SAFETY: the class is live. A method lives as long as its class, and its types with it.
    unsafe {
        let method = if of_class { class_getClassMethod(class, name) } else { class_getInstanceMethod(class, name) };
        (!method.is_null()).then(|| CStr::from_ptr(method_getTypeEncoding(method)).to_str().expect("ASCII").to_owned())
    }
}

/// The types of an instance method of a protocol, if the process knows the protocol.
fn protocol_types(protocol: &str, selector: &str) -> Option<String> {
    let name = Sel::register(&name_of(selector));
    // SAFETY: the names end in NUL, and a protocol lives as long as the process.
    unsafe {
        let protocol = objc_getProtocol(name_of(protocol).as_ptr());
        if protocol.is_null() {
            return None;
        }
        [true, false].into_iter().find_map(|required| {
            let found = protocol_getMethodDescription(protocol, name, Bool::from(required), Bool::from(true));
            found.name.map(|_| CStr::from_ptr(found.types).to_str().expect("ASCII").to_owned())
        })
    }
}

/// The types of a method as a list, the answer first: without the offsets in
/// the arguments, the words such as `const`, and what a block takes.
fn split(types: &str) -> Vec<String> {
    let mut rest = types.chars().peekable();
    let mut list = Vec::new();
    while rest.peek().is_some() {
        let one = one_type(&mut rest);
        if !one.is_empty() {
            list.push(one);
        }
        while rest.next_if(char::is_ascii_digit).is_some() {}
    }
    list
}

fn one_type(rest: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    while rest.next_if(|c| "rnNoORVA".contains(*c)).is_some() {}
    let Some(first) = rest.next() else { return String::new() };
    let mut one = String::from(first);
    match first {
        '^' => one += &one_type(rest),
        '{' | '(' | '[' | '<' => {
            let close = match first {
                '{' => '}',
                '(' => ')',
                '[' => ']',
                _ => '>',
            };
            let mut depth = 1;
            while depth > 0 {
                let next = rest.next().expect("the brackets of a type are closed");
                depth += usize::from(next == first);
                depth -= usize::from(next == close);
                one.push(next);
            }
        }
        '@' => {
            if rest.next_if_eq(&'?').is_some() {
                one.push('?');
                if rest.peek() == Some(&'<') {
                    one_type(rest);
                }
            } else if rest.next_if_eq(&'"').is_some() {
                while rest.next().is_some_and(|c| c != '"') {}
            }
        }
        _ => {}
    }
    one
}

/// The types that a Rust signature stands for, as [`split`] gives them.
fn declared(reply: &str, arguments: &[&str]) -> Vec<String> {
    [&[reply, "@", ":"], arguments].concat().into_iter().map(str::to_owned).collect()
}

/// An object of a class or protocol whose methods the system keeps in a class of its own.
fn stand_in(owner: &str) -> Option<Retained<Object>> {
    let pipeline = || MTLRenderPipelineDescriptor::new();
    let pass = || MTLRenderPassDescriptor::new();
    Some(match owner {
        // What takes the init methods of a string stands for every string until it has one.
        // SAFETY: the answer of `alloc` is owned.
        "NSString" => unsafe { Retained::from_owned(allocate(NSString::class())) }.expect("an instance"),
        "MTLRenderPipelineDescriptor" => pipeline().into_object(),
        "MTLRenderPipelineColorAttachmentDescriptor" => pipeline().color_attachments().at(0).into_object(),
        "MTLDepthStencilDescriptor" => MTLDepthStencilDescriptor::new().into_object(),
        "MTLTextureDescriptor" => MTLTextureDescriptor::flat(MTLPixelFormat::R8Unorm, 1, 1, false).into_object(),
        "MTLRenderPassDescriptor" => pass().into_object(),
        "MTLRenderPassAttachmentDescriptor" | "MTLRenderPassColorAttachmentDescriptor" => {
            pass().color_attachments().at(0).into_object()
        }
        "MTLRenderPassDepthAttachmentDescriptor" => pass().depth_attachment().into_object(),
        _ => return None,
    })
}

fn types_of(sent: &Sent) -> Option<String> {
    let found = match (sent.owner, sent.to) {
        (Owner::Class(name), To::Object) => class_types(class(name), sent.selector, false),
        (Owner::Class(name), To::Class) => class_types(class(name), sent.selector, true),
        (Owner::Class(name), To::Super) => {
            // SAFETY: the class is live.
            class_types(unsafe { class_getSuperclass(class(name)) }, sent.selector, false)
        }
        (Owner::Protocol(name), _) => protocol_types(name, sent.selector),
    };
    found.or_else(|| {
        let (Owner::Class(name) | Owner::Protocol(name)) = sent.owner;
        let object = stand_in(name)?;
        // SAFETY: the object is live.
        class_types(unsafe { object_getClass(&*object) }, sent.selector, false)
    })
}

/// Makes the classes of the crate that nothing else makes here, which the runtime knows from then on.
#[cfg(target_os = "ios")]
fn define_classes() {
    ios::OrganzaPage::class();
    ios::OrganzaListener::class();
    ios::access::OrganzaElement::class();
}

/// Makes the classes of the crate that nothing else makes here, which the runtime knows from then on.
#[cfg(target_os = "macos")]
fn define_classes() {
    assert!(super::user_notifications::load());
    view::OrganzaView::class();
    access_element::OrganzaAccessElement::class();
    notifications::OrganzaNotices::class();
    program::OrganzaProgram::class();
}

#[test]
fn every_message_has_the_types_that_the_system_has_for_it() {
    define_classes();
    let shared = [foundation::FOUNDATION, super::quartz::QUARTZ, super::metal::METAL, line_text::LINE_TEXT_SENT];
    #[cfg(target_os = "macos")]
    let own = [
        super::appkit::APPKIT,
        view::VIEW_SENT,
        access_element::ELEMENT_SENT,
        super::user_notifications::USER_NOTIFICATIONS,
        notifications::NOTICES_SENT,
        program::PROGRAM_SENT,
    ];
    #[cfg(target_os = "ios")]
    let own = [super::uikit::UIKIT, ios::OWN, ios::access::ELEMENT_SENT];
    let mut wrong = Vec::new();
    for sent in shared.into_iter().chain(own).flatten() {
        let Some(types) = types_of(sent) else {
            wrong.push(format!("{:?} {} is not there", sent.owner, sent.selector));
            continue;
        };
        let ours = declared(sent.reply, sent.arguments);
        if split(&types) != ours {
            wrong.push(format!("{:?} {}: the system has {types}, not {}", sent.owner, sent.selector, ours.concat()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The types of a method that the superclass or one of the protocols has.
fn inherited_types<T: Subclass>(method: &Defined, protocols: &[&str]) -> Option<String> {
    class_types(T::superclass(), method.selector, false)
        .or_else(|| protocols.iter().find_map(|protocol| protocol_types(protocol, method.selector)))
}

/// Whether the system has `protocol`. macOS 26 calls the methods of `CAMetalDisplayLinkDelegate` without having it.
fn has_protocol(protocol: &str) -> bool {
    // SAFETY: the name ends in NUL.
    unsafe { !objc_getProtocol(name_of(protocol).as_ptr()).is_null() }
}

fn check_methods<T: Subclass>(methods: &[Defined], protocols: &[&str]) {
    for method in methods {
        let ours = declared(method.reply, method.arguments);
        match (inherited_types::<T>(method, protocols), method.system) {
            (Some(types), true) => assert_eq!(split(&types), ours, "{}", method.selector),
            (None, false) => assert_eq!(ours, declared("v", &["@"]), "an action: {}", method.selector),
            (None, true) if method.selector.starts_with("metalDisplayLink:") => {
                assert!(!has_protocol("CAMetalDisplayLinkDelegate"), "the system never calls {}", method.selector);
            }
            (None, true) => panic!("the system never calls {}", method.selector),
            (Some(types), false) => panic!("{} is the system's: {types}", method.selector),
        }
        // What the runtime was told is what the method is.
        let registered = class_types(T::class(), method.selector, false).expect("the method is defined");
        assert_eq!(split(&registered), ours, "{}", method.selector);
    }
}

#[cfg(target_os = "ios")]
#[test]
fn every_method_of_ours_has_the_types_that_the_system_calls_it_with() {
    check_methods::<ios::OrganzaPage>(ios::PAGE_METHODS, &["UIKeyInput"]);
    check_methods::<ios::OrganzaListener>(ios::LISTENER_METHODS, &[]);
    check_methods::<ios::access::OrganzaElement>(ios::access::ELEMENT_METHODS, &[]);
    check_methods::<line_text::OrganzaLineText>(line_text::LINE_TEXT_METHODS, &[]);
}

#[cfg(target_os = "macos")]
#[test]
fn every_method_of_ours_has_the_types_that_the_system_calls_it_with() {
    let protocols = [
        "NSTextInputClient",
        "NSDraggingDestination",
        "NSDraggingSource",
        "NSWindowDelegate",
        "NSApplicationDelegate",
        "NSMenuItemValidation",
        "CAMetalDisplayLinkDelegate",
    ];
    check_methods::<view::OrganzaView>(view::VIEW_METHODS, &protocols);
    check_methods::<program::OrganzaProgram>(program::PROGRAM_METHODS, &["NSApplicationDelegate"]);
    check_methods::<access_element::OrganzaAccessElement>(access_element::ELEMENT_METHODS, &[]);
    check_methods::<line_text::OrganzaLineText>(line_text::LINE_TEXT_METHODS, &[]);
    define_classes();
    let protocols = ["UNUserNotificationCenterDelegate"];
    check_methods::<notifications::OrganzaNotices>(notifications::NOTICES_METHODS, &protocols);
}

/// The menu names these actions as text, and AppKit looks for who has them.
#[cfg(target_os = "macos")]
#[test]
fn every_action_of_the_menu_bar_is_a_method_of_the_application_the_window_or_the_view() {
    let menus = [menu::APP, menu::EDIT, menu::WINDOW];
    for item in menus.into_iter().flatten().filter(|item| !item.action.is_empty()) {
        let types = [view::OrganzaView::class(), class("NSWindow"), class("NSApplication")]
            .into_iter()
            .find_map(|class| class_types(class, item.action, false));
        assert_eq!(types.map(|types| split(&types)), Some(declared("v", &["@"])), "{}", item.action);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn the_view_follows_its_protocols() {
    for name in ["NSTextInputClient", "NSDraggingDestination", "NSWindowDelegate", "NSApplicationDelegate"] {
        // SAFETY: the name ends in NUL, and the class is live.
        let follows = unsafe {
            let protocol = objc_getProtocol(name_of(name).as_ptr());
            assert!(!protocol.is_null(), "the system has {name}");
            class_conformsToProtocol(view::OrganzaView::class(), protocol)
        };
        assert!(follows != Bool::from(false), "{name}");
    }
}

#[test]
fn a_type_is_split_without_offsets_words_and_blocks() {
    assert_eq!(split("v24@0:8@16"), ["v", "@", ":", "@"]);
    assert_eq!(split("r^v32@0:8^{_NSRange=QQ}16@?<v@?@>24"), ["^v", "@", ":", "^{_NSRange=QQ}", "@?"]);
    assert_eq!(split("{CGRect={CGPoint=dd}{CGSize=dd}}16@0:8"), ["{CGRect={CGPoint=dd}{CGSize=dd}}", "@", ":"]);
}

/// The numbers of the SDK's headers (macOS 27.2), as a C program printed them.
const SDK: &[(&str, i128)] = &[
    ("NSApplicationActivationPolicyRegular", 0),
    ("NSApplicationActivationPolicyAccessory", 1),
    ("NSApplicationActivationPolicyProhibited", 2),
    ("NSBackingStoreBuffered", 2),
    ("NSWindowStyleMaskTitled", 1),
    ("NSWindowStyleMaskClosable", 2),
    ("NSWindowStyleMaskMiniaturizable", 4),
    ("NSWindowStyleMaskResizable", 8),
    ("NSWindowStyleMaskFullScreen", 16384),
    ("NSWindowStyleMaskFullSizeContentView", 32768),
    ("NSWindowTitleHidden", 1),
    ("NSWindowCloseButton", 0),
    ("NSWindowMiniaturizeButton", 1),
    ("NSWindowZoomButton", 2),
    ("NSWindowOcclusionStateVisible", 2),
    ("NSWindowBelow", -1),
    ("NSViewWidthSizable", 2),
    ("NSViewHeightSizable", 16),
    ("NSVisualEffectBlendingModeBehindWindow", 0),
    ("NSVisualEffectMaterialSidebar", 7),
    ("NSVisualEffectMaterialUnderWindowBackground", 21),
    ("NSTrackingMouseEnteredAndExited", 1),
    ("NSTrackingActiveAlways", 128),
    ("NSTrackingInVisibleRect", 512),
    ("NSEventModifierFlagCapsLock", 65536),
    ("NSEventModifierFlagShift", 131072),
    ("NSEventModifierFlagControl", 262144),
    ("NSEventModifierFlagOption", 524288),
    ("NSEventModifierFlagCommand", 1048576),
    ("NSEventTypeLeftMouseDown", 1),
    ("NSEventTypeLeftMouseUp", 2),
    ("NSEventTypeRightMouseDown", 3),
    ("NSEventTypeMouseMoved", 5),
    ("NSEventTypeLeftMouseDragged", 6),
    ("NSEventTypeKeyDown", 10),
    ("NSDragOperationNone", 0),
    ("NSDragOperationCopy", 1),
    ("NSDragOperationLink", 2),
    ("NSDragOperationGeneric", 4),
    ("NSDraggingContextOutsideApplication", 0),
    ("NSDraggingContextWithinApplication", 1),
    ("NSBitmapImageFileTypePNG", 4),
    ("NSModalResponseOK", 1),
    ("NSModalResponseCancel", 0),
    ("kCGKeyboardEventKeyboardType", 10),
    ("gestaltUnknownThirdPartyKbd", 3),
    ("gestaltThirdPartyANSIKbd", 40),
    ("gestaltThirdPartyISOKbd", 41),
    ("gestaltThirdPartyJISKbd", 42),
    ("kCGImageAlphaPremultipliedLast", 1),
    ("kCGImageAlphaPremultipliedFirst", 2),
    ("kCGImageAlphaNoneSkipFirst", 6),
    ("kCGImageAlphaOnly", 7),
    ("kCGImageByteOrder32Little", 8192),
    ("kCGImageByteOrder32Big", 16384),
    ("kCGInterpolationHigh", 3),
    ("kCGLineCapRound", 1),
    ("kCGLineJoinRound", 1),
    ("kCGPathFill", 0),
    ("kCGPathEOFill", 1),
    ("kCGPathStroke", 2),
    ("kCGPathFillStroke", 3),
    ("kCGPathEOFillStroke", 4),
    ("kCTFontOrientationDefault", 0),
    ("kCTFontTraitItalic", 1),
    ("kCTFontTraitColorGlyphs", 8192),
    ("MTLPixelFormatInvalid", 0),
    ("MTLPixelFormatR8Unorm", 10),
    ("MTLPixelFormatRGBA8Unorm", 70),
    ("MTLPixelFormatBGRA8Unorm", 80),
    ("MTLPixelFormatDepth16Unorm", 250),
    ("MTLResourceStorageModeShared", 0),
    ("MTLStorageModeShared", 0),
    ("MTLStorageModePrivate", 2),
    ("MTLStorageModeMemoryless", 3),
    ("MTLTextureUsageShaderRead", 1),
    ("MTLTextureUsageRenderTarget", 4),
    ("MTLBlendFactorOne", 1),
    ("MTLBlendFactorOneMinusSourceAlpha", 5),
    ("MTLDataTypeUInt", 33),
    ("MTLCompareFunctionGreater", 4),
    ("MTLLoadActionDontCare", 0),
    ("MTLLoadActionLoad", 1),
    ("MTLLoadActionClear", 2),
    ("MTLStoreActionDontCare", 0),
    ("MTLStoreActionStore", 1),
    ("MTLPrimitiveTypeTriangleStrip", 4),
    ("MTLGPUFamilyApple1", 1001),
    ("kCFStringEncodingUTF8", 134217984),
    ("kCFNumberSInt32Type", 3),
    ("kCFNumberCGFloatType", 16),
    ("NSUTF8StringEncoding", 4),
    ("NSNotFound", 9223372036854775807),
];

#[test]
fn every_constant_is_the_one_of_the_headers() {
    let lists = [
        #[cfg(target_os = "macos")]
        super::appkit::APPKIT_CONSTANTS,
        #[cfg(target_os = "macos")]
        super::core_graphics::EVENT_CONSTANTS,
        super::core_graphics::GRAPHICS_CONSTANTS,
        super::core_text::TEXT_CONSTANTS,
        super::metal::METAL_CONSTANTS,
        &[
            ("kCFStringEncodingUTF8", core_foundation::UTF8 as i128),
            ("kCFNumberSInt32Type", core_foundation::NUMBER_I32 as i128),
            ("kCFNumberCGFloatType", core_foundation::NUMBER_CGFLOAT as i128),
            ("NSUTF8StringEncoding", foundation::UTF8 as i128),
            ("NSNotFound", NOT_FOUND as i128),
        ],
    ];
    let ours: Vec<(&str, i128)> = lists.concat();
    let first = SDK.iter().position(|constant| *constant == ours[0]).expect("the headers have the first");
    // AppKit's and those of events come before the others, and iOS does not have them.
    assert!(first == 0 || cfg!(target_os = "ios"));
    assert_eq!(ours, SDK[first..]);
}

/// The strings behind the names, as a program that reads the same constants in
/// Objective-C printed them (macOS 27.2). `AXRoleConstants.h` has the same roles.
#[test]
fn every_constant_string_is_the_one_its_name_says() {
    let mut ours: Vec<(&str, String)> = Vec::new();
    #[cfg(target_os = "macos")]
    {
        use super::appkit::{APPKIT_STRINGS, change, role};
        for (name, string) in [APPKIT_STRINGS, role::ROLES, change::CHANGES].into_iter().flatten() {
            ours.push((name, string().to_string()));
        }
    }
    ours.push(("run_loop_common_modes", foundation::run_loop_common_modes().to_string()));
    for (name, string) in [super::core_text::TEXT_STRINGS, super::image_io::IMAGE_STRINGS].into_iter().flatten() {
        ours.push((name, string().to_string()));
    }
    let expected = [
        ("pasteboard_text", "public.utf8-plain-text"),
        ("pasteboard_file_url", "public.file-url"),
        ("pasteboard_png", "public.png"),
        ("pasteboard_tiff", "public.tiff"),
        ("display_options_changed", "NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification"),
        ("application_will_terminate", "NSApplicationWillTerminateNotification"),
        ("roman_input_sources", "NSAllRomanInputSourcesLocaleIdentifier"),
        ("light_look", "NSAppearanceNameAqua"),
        ("dark_look", "NSAppearanceNameDarkAqua"),
        ("group", "AXGroup"),
        ("button", "AXButton"),
        ("check_box", "AXCheckBox"),
        ("slider", "AXSlider"),
        ("pop_up_button", "AXPopUpButton"),
        ("menu", "AXMenu"),
        ("menu_item", "AXMenuItem"),
        ("image", "AXImage"),
        ("static_text", "AXStaticText"),
        ("link", "AXLink"),
        ("text_field", "AXTextField"),
        ("text_area", "AXTextArea"),
        ("list", "AXList"),
        ("row", "AXRow"),
        ("tab_group", "AXTabGroup"),
        ("radio_group", "AXRadioGroup"),
        ("radio_button", "AXRadioButton"),
        ("progress", "AXProgressIndicator"),
        ("tab", "AXTabButton"),
        ("switch", "AXSwitch"),
        ("dialog", "AXDialog"),
        ("password", "AXSecureTextField"),
        ("focus", "AXFocusedUIElementChanged"),
        ("layout", "AXLayoutChanged"),
        ("title", "AXTitleChanged"),
        ("destroyed", "AXUIElementDestroyed"),
        ("value", "AXValueChanged"),
        ("selected_children", "AXSelectedChildrenChanged"),
        ("chosen", "AXSelectedTextChanged"),
        ("announcement", "AXAnnouncementRequested"),
        ("words", "AXAnnouncementKey"),
        ("run_loop_common_modes", "kCFRunLoopCommonModes"),
        ("font_attribute", "NSFont"),
        ("ligature_attribute", "NSLigature"),
        ("family_name_attribute", "NSFontFamilyAttribute"),
        ("traits_attribute", "NSCTFontTraitsAttribute"),
        ("symbolic_trait", "NSCTFontSymbolicTrait"),
        ("weight_trait", "NSCTFontWeightTrait"),
        ("width_trait", "NSCTFontProportionTrait"),
        ("cascade_list_attribute", "NSCTFontCascadeListAttribute"),
        ("variation_attribute", "NSCTFontVariationAttribute"),
        ("axis_identifier", "NSCTVariationAxisIdentifier"),
        ("axis_minimum", "NSCTVariationAxisMinimumValue"),
        ("axis_maximum", "NSCTVariationAxisMaximumValue"),
        ("should_cache", "kCGImageSourceShouldCache"),
        ("from_image_always", "kCGImageSourceCreateThumbnailFromImageAlways"),
        ("with_transform", "kCGImageSourceCreateThumbnailWithTransform"),
        ("max_pixel_size", "kCGImageSourceThumbnailMaxPixelSize"),
    ];
    let first = expected.iter().position(|(name, _)| *name == ours[0].0).expect("the first is expected");
    assert!(first == 0 || cfg!(target_os = "ios"));
    assert_eq!(ours, expected.map(|(name, string)| (name, string.to_string()))[first..]);
}

#[test]
fn every_struct_is_laid_out_as_in_the_headers() {
    macro_rules! layout {
        ($name:ident { $($field:ident: $offset:literal),* }, size $size:literal, align $align:literal) => {
            assert_eq!((size_of::<$name>(), align_of::<$name>()), ($size, $align), stringify!($name));
            $( assert_eq!(offset_of!($name, $field), $offset, concat!(stringify!($name), ".", stringify!($field))); )*
        };
    }
    layout!(CGPoint { x: 0, y: 8 }, size 16, align 8);
    layout!(CGSize { width: 0, height: 8 }, size 16, align 8);
    layout!(CGRect { origin: 0, size: 16 }, size 32, align 8);
    layout!(NSRange { location: 0, length: 8 }, size 16, align 8);
    layout!(CFRange { location: 0, length: 8 }, size 16, align 8);
    layout!(CAFrameRateRange { minimum: 0, maximum: 4, preferred: 8 }, size 12, align 4);
    layout!(MTLOrigin { x: 0, y: 8, z: 16 }, size 24, align 8);
    layout!(MTLSize { width: 0, height: 8, depth: 16 }, size 24, align 8);
    layout!(MTLRegion { origin: 0, size: 24 }, size 48, align 8);
    layout!(MTLScissorRect { x: 0, y: 8, width: 16, height: 24 }, size 32, align 8);
    layout!(MTLClearColor { red: 0, green: 8, blue: 16, alpha: 24 }, size 32, align 8);
}

#[test]
fn the_name_of_a_method_says_who_owns_its_answer() {
    for owned in ["alloc", "new", "newTextureWithDescriptor:", "copy", "mutableCopy", "init", "initWithFrame:", "_init"]
    {
        assert!(gives_ownership(owned), "{owned}");
    }
    for borrowed in ["newline", "copyright", "initialize", "commandBuffer", "title", "allocation", "renew"] {
        assert!(!gives_ownership(borrowed), "{borrowed}");
    }
}

#[test]
fn a_selector_takes_as_many_arguments_as_it_has_colons() {
    assert_eq!(arguments("title"), 0);
    assert_eq!(arguments("setTitle:"), 1);
    assert_eq!(arguments("convertPoint:fromView:"), 2);
}

#[test]
fn a_selector_is_one_pointer_for_its_name() {
    assert_eq!(selector!("setTitle:"), Sel::register(c"setTitle:"));
    assert_ne!(selector!("setTitle:"), selector!("title"));
    assert_eq!(selector!("setTitle:").name(), c"setTitle:");
}

subclass! {
    /// A class with a state that says when it goes.
    struct OrganzaTestObject: NSObject, state: Rc<Cell<usize>>, protocols: [];
    const TEST_METHODS;

    own "count:" fn count(&self, _sender: Option<&Object>) {
        self.state().set(self.state().get() + 1);
    }

    own "end:" fn end(&self, _sender: Option<&Object>) {
        panic!("a panic in a method");
    }

    own "raise:" fn raise(&self, _sender: Option<&Object>) {
        self.send_unknown(selector!("organzaHasNoSuchMethod"));
    }
}

/// A state that panics when its object goes.
struct Ending;

impl Drop for Ending {
    fn drop(&mut self) {
        panic!("a panic in a dealloc");
    }
}

subclass! {
    /// A class whose objects do not go quietly.
    struct OrganzaEndingObject: NSObject, state: Ending, protocols: [];
    const ENDING_METHODS;
}

object_types! {
    /// A thread of the system.
    class NSThread: NSObject = "OBJC_CLASS_$_NSThread";
}

messages! {
    const TEST_SENT;

    impl OrganzaTestObject {
        super_init with_state() -> Retained<OrganzaTestObject> = "init";
        call send_count(sender: Option<&Object>) = "count:";
        call send_end(sender: Option<&Object>) = "end:";
        call send_raise(sender: Option<&Object>) = "raise:";
        /// Raises an exception that names `selector`.
        call send_unknown(selector: Sel) = "doesNotRecognizeSelector:";
    }

    impl NSThread {
        /// Starts a thread on which the system sends `selector` to `target`.
        ///
        /// # Safety
        ///
        /// `selector` is a method of `target` that takes one object and answers nothing.
        unsafe_class_call start(selector: Sel, target: &Object, argument: Option<&Object>)
            = "detachNewThreadSelector:toTarget:withObject:";
    }

    impl OrganzaEndingObject {
        super_init with_state() -> Retained<OrganzaEndingObject> = "init";
    }
}

#[test]
fn the_state_of_an_object_is_dropped_with_its_last_reference() {
    let state = Rc::new(Cell::new(0));
    let object = OrganzaTestObject::with_state(state.clone());
    assert_eq!(Rc::strong_count(&state), 2);
    let again = object.clone();
    drop(object);
    assert_eq!(Rc::strong_count(&state), 2, "one reference is left");
    drop(again);
    assert_eq!(Rc::strong_count(&state), 1);
}

#[test]
fn a_message_reaches_the_rust_method() {
    let state = Rc::new(Cell::new(0));
    let object = OrganzaTestObject::with_state(state.clone());
    OrganzaEndingObject::class();
    object.send_count(None);
    object.send_count(Some(object.as_object()));
    assert_eq!(state.get(), 2);
    check_methods::<OrganzaTestObject>(TEST_METHODS, &[]);
    check_methods::<OrganzaEndingObject>(ENDING_METHODS, &[]);
    for sent in TEST_SENT {
        let types = types_of(sent).map(|types| split(&types));
        assert_eq!(types, Some(declared(sent.reply, sent.arguments)), "{}", sent.selector);
    }
}

/// Says when it is dropped.
struct Witness(&'static str);

impl Drop for Witness {
    fn drop(&mut self) {
        eprintln!("{}", self.0);
    }
}

/// The tests below start this one in a process of its own, with the variable set.
#[test]
fn end_in_a_call_of_the_system() {
    let Ok(way) = std::env::var("ORGANZA_END_IN_A_CALL") else { return };
    let object = OrganzaTestObject::with_state(Rc::new(Cell::new(0)));
    let caught = |send: &dyn Fn()| {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _witness = Witness("unwound to the caller");
            send();
        }));
    };
    match way.as_str() {
        "panic in a method" => caught(&|| object.send_end(None)),
        "panic in a block" => caught(&|| {
            let block = Block::new(|_: *const Object| panic!("a panic in a block"));
            NSArray::from_slice(&[&*object]).each_at_once(0, &block);
        }),
        "panic in a dealloc" => caught(&|| {
            let ends = OrganzaEndingObject::with_state(Ending);
            drop(ends);
        }),
        "exception in a method" => caught(&|| object.send_raise(None)),
        "exception in a block" => caught(&|| {
            let block = Block::new(|object: *const Object| {
                // SAFETY: the array gives its one object, which is of this class.
                unsafe { &*object.cast::<OrganzaTestObject>() }.send_raise(None);
            });
            NSArray::from_slice(&[&*object]).each_at_once(0, &block);
        }),
        "exception that no one catches" => {
            // SAFETY: the method takes one object. The thread retains the target.
            unsafe { NSThread::start(selector!("raise:"), object.as_object(), None) };
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        _ => panic!("there is no {way}"),
    }
    std::process::exit(0);
}

/// What the test above printed in its own process, which must have aborted.
fn end_of(way: &str) -> String {
    use std::os::unix::process::ExitStatusExt;
    let output = Command::new(std::env::current_exe().expect("the test's own path"))
        .args(["--exact", "sys::tests::end_in_a_call_of_the_system", "--nocapture"])
        .env("ORGANZA_END_IN_A_CALL", way)
        .output()
        .expect("the test starts");
    let printed = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.signal(), Some(6), "{way}: {printed}");
    printed
}

#[test]
fn a_panic_in_a_call_of_the_system_ends_the_process_there() {
    for way in ["panic in a method", "panic in a block", "panic in a dealloc"] {
        let printed = end_of(way);
        assert!(printed.contains(&way.replace("panic in", "a panic in")), "the panic's own message: {printed}");
        assert!(!printed.contains("unwound to the caller"), "{way}: {printed}");
    }
}

/// Rust's own `catch_unwind` stands in for a caller that catches: it stops an
/// exception too, and then ends the process.
#[test]
fn an_exception_of_the_system_passes_through_rust_to_its_caller() {
    for way in ["exception in a method", "exception in a block"] {
        let printed = end_of(way);
        assert!(printed.contains("unwound to the caller"), "{way}: {printed}");
    }
}

#[test]
fn an_exception_that_no_one_catches_ends_the_process_with_its_reason() {
    let printed = end_of("exception that no one catches");
    assert!(printed.contains("NSInvalidArgumentException"), "the name: {printed}");
    assert!(printed.contains("organzaHasNoSuchMethod"), "the reason: {printed}");
}

#[test]
fn a_weak_reference_turns_to_nothing_when_its_object_goes() {
    let object = NSObject::new();
    let weak = Weak::new(&*object);
    assert!(weak.load().is_some_and(|same| std::ptr::eq(&*same, &*object)));
    drop(object);
    assert!(weak.load().is_none());
}

#[test]
fn a_pool_releases_what_was_autoreleased_in_it() {
    let object = NSObject::new();
    let weak = Weak::new(&*object);
    autoreleasepool(|| {
        Retained::autorelease_return(object);
        assert!(weak.load().is_some(), "the pool keeps it");
    });
    assert!(weak.load().is_none());
}

#[test]
fn an_object_is_only_cast_to_a_class_it_is_of() {
    let text = NSString::from_text("text").into_object();
    assert!(text.downcast_ref::<NSNumber>().is_none());
    let Err(text) = text.downcast::<NSNumber>() else { panic!("a string is no number") };
    assert_eq!(text.downcast::<NSString>().expect("a string").to_string(), "text");
}

#[test]
fn text_goes_to_the_system_and_back() {
    let long = "a\u{e9}\u{4f60}\u{1f469}".repeat(50);
    for text in ["", "plain", "with \0 inside", "\u{1f469}\u{1f3fd}\u{200d}\u{2764}", &long] {
        assert_eq!(NSString::from_text(text).to_string(), text);
        assert_eq!(CFString::from_text(text).to_string(), text);
        assert_eq!(CFString::from_text(text).as_ns(), &*NSString::from_text(text));
    }
}

messages! {
    const UNITS_SENT;

    impl NSString {
        /// A string of UTF-16 units, which need not be text.
        ///
        /// # Safety
        ///
        /// `units` points to `length` units.
        unsafe_init from_units(units: *const u16, length: usize) -> Retained<NSString> = "initWithCharacters:length:";
    }
}

/// A string with two halves of UTF-16 pairs that have no other half.
pub(crate) fn broken_text() -> Retained<NSString> {
    let units = [0x61, 0xd83d, 0x62, 0xdc4d];
    // SAFETY: the pointer and the length are those of the array.
    unsafe { NSString::from_units(units.as_ptr(), units.len()) }
}

/// The text around it stays, and every UTF-16 position with it.
#[test]
fn half_a_pair_reads_as_the_replacement_character() {
    assert_eq!(broken_text().to_string(), "a\u{fffd}b\u{fffd}");
    assert_eq!(types_of(&UNITS_SENT[0]).map(|types| split(&types)), Some(declared("@", UNITS_SENT[0].arguments)));
}

#[test]
fn arrays_keep_their_objects_in_order() {
    let (a, b) = (NSString::from_text("a"), NSString::from_text("b"));
    let array = NSArray::from_slice(&[&*a, &*b]);
    drop((a, b));
    let texts: Vec<_> = array.iter().map(|o| o.downcast_ref::<NSString>().map(ToString::to_string)).collect();
    assert_eq!(texts, [Some("a".to_string()), Some("b".to_string())]);
    assert!(NSArray::new().is_empty());
    assert_eq!(NSArray::from_retained::<NSString>(&[]).len(), 0);
}

messages! {
    const BLOCK_SENT;

    impl NSArray {
        /// Runs a block on each object, from more than one thread.
        call each_at_once(options: usize, block: &Block<*const Object>) = "enumerateObjectsWithOptions:usingBlock:";
        /// Runs a block on each object and its place, in order.
        call each_in_order(block: &Block<(*const Object, usize)>) = "enumerateObjectsUsingBlock:";
    }
}

#[test]
fn a_block_of_the_system_runs_with_what_it_takes() {
    static SUM: AtomicUsize = AtomicUsize::new(0);
    let block = Block::new(|number: usize| _ = SUM.fetch_add(number, Ordering::Relaxed));
    // SAFETY: the block is live, and gets the argument that it takes.
    unsafe { Argument::raw(&*block).run_with(7_usize) };
    assert_eq!(SUM.load(Ordering::Relaxed), 7);
}

#[test]
fn a_block_of_two_arguments_gets_both() {
    let seen: Arc<Mutex<Vec<(String, usize)>>> = Arc::default();
    let (kept, words) = (seen.clone(), ["one", "two"].map(NSString::from_text));
    let block = Block::new_pair(move |object: *const Object, at: usize| {
        // SAFETY: the array passes its own strings.
        let word = unsafe { &*object.cast::<NSString>() }.to_string();
        kept.lock().unwrap().push((word, at));
    });
    NSArray::from_retained(&words).each_in_order(&block);
    assert_eq!(*seen.lock().unwrap(), [("one".into(), 0), ("two".into(), 1)]);
}

#[test]
fn a_block_runs_its_closure_on_any_thread_and_drops_it_with_the_last_reference() {
    let count = Arc::new(AtomicUsize::new(0));
    let counted = count.clone();
    let block = Block::new(move |_: *const Object| {
        counted.fetch_add(1, Ordering::SeqCst);
    });
    let one = NSString::from_text("one");
    let array = NSArray::from_slice(&[&*one; 100]);
    // NSEnumerationConcurrent. The block takes the first argument and leaves the two others.
    array.each_at_once(1, &block);
    assert_eq!(count.load(Ordering::SeqCst), 100);
    for sent in BLOCK_SENT {
        assert!(types_of(sent).is_some_and(|types| split(&types) == declared("v", sent.arguments)));
    }
    let again = block.clone();
    drop(block);
    assert_eq!(Arc::strong_count(&count), 2);
    drop(again);
    assert_eq!(Arc::strong_count(&count), 1);
}

#[test]
fn a_semaphore_lets_as_many_through_as_it_counts() {
    let semaphore = Semaphore::new(2);
    semaphore.wait();
    assert!(semaphore.try_wait());
    assert!(!semaphore.try_wait());
    semaphore.signal();
    semaphore.signal();
    assert!(semaphore.try_wait());
    semaphore.signal();
}

#[test]
fn only_the_main_thread_has_the_marker() {
    let marker = std::thread::spawn(|| MainThreadMarker::new().is_some()).join().expect("no panic");
    assert!(!marker);
}

/// The system's side of the view: structs, strings and flags go through the
/// runtime to the Rust methods and come back.
#[cfg(target_os = "macos")]
#[test]
fn the_view_answers_the_messages_of_the_input_system() {
    // SAFETY: the test makes a view only to send it messages, with no window and no event loop.
    let mtm = unsafe { MainThreadMarker::new_unchecked() };
    let view = view::OrganzaView::new(mtm, CGRect::new(0., 0., 80., 60.));
    assert_eq!(view.bounds(), CGRect::new(0., 0., 80., 60.));
    let flipped = view.point_from(CGPoint { x: 3., y: 4. }, None);
    assert_eq!(flipped, CGPoint { x: 3., y: 56. }, "AppKit asks the view which way up it is");
    // SAFETY: the view follows the protocol.
    let client: &NSTextInputClient = unsafe { view.as_text_client() };
    assert!(!client.has_marked_text());
    let mut actual = NSRange { location: 0, length: 0 };
    let asked = NSRange { location: 3, length: 5 };
    // SAFETY: there is room for one range.
    let rect = unsafe { client.first_rect(asked, &mut actual) };
    assert_eq!((rect, actual), (CGRect::ZERO, asked));
}
