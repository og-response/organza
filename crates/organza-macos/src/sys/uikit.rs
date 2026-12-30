//! UIKit: the application, its window and views, fingers, keys, the pasteboard, the font of the system, and what
//! VoiceOver reads.

use std::ffi::{c_char, c_int, c_void};

use super::core_text::CTFont;
use super::foundation::{NSNotification, NSObject, NSString};
use super::geometry::{CGFloat, CGPoint, CGRect};
use super::messages;
use super::quartz::{CADisplayLink, CALayer};
use super::rc::Retained;
use super::runtime::{MainThreadMarker, Object, Sel, object_types};

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C-unwind" {
    static UISceneWillConnectNotification: &'static NSString;
    static UISceneDidEnterBackgroundNotification: &'static NSString;
    static UISceneWillEnterForegroundNotification: &'static NSString;

    static UIAccessibilityTraitButton: usize;
    static UIAccessibilityTraitLink: usize;
    static UIAccessibilityTraitImage: usize;
    static UIAccessibilityTraitSelected: usize;
    static UIAccessibilityTraitStaticText: usize;
    static UIAccessibilityTraitHeader: usize;
    static UIAccessibilityTraitAdjustable: usize;
    static UIAccessibilityTraitNotEnabled: usize;
    static UIAccessibilityTraitUpdatesFrequently: usize;
    static UIAccessibilityScreenChangedNotification: u32;
    static UIAccessibilityLayoutChangedNotification: u32;
    static UIAccessibilityAnnouncementNotification: u32;
    static UIAccessibilityPageScrolledNotification: u32;

    fn UIAccessibilityPostNotification(what: u32, argument: *const Object);
    fn UIAccessibilityConvertFrameToScreenCoordinates(frame: CGRect, view: &UIView) -> CGRect;

    fn UIApplicationMain(
        count: c_int,
        arguments: *const *const c_char,
        principal: *const NSString,
        delegate: *const NSString,
    ) -> c_int;
}

unsafe extern "C" {
    fn dlsym(library: *mut c_void, name: *const c_char) -> *const c_void;
}

/// What VoiceOver calls an element, each a bit of one number.
#[derive(Clone, Copy, Debug)]
pub struct Traits {
    pub button: usize,
    pub link: usize,
    pub image: usize,
    pub selected: usize,
    pub text: usize,
    pub header: usize,
    pub adjustable: usize,
    pub disabled: usize,
    /// Its value changes by itself.
    pub updates: usize,
    /// It is on or off. New in iOS 17.
    pub toggle: Option<usize>,
}

pub fn traits() -> Traits {
    /// `RTLD_DEFAULT`: any library of the program.
    const ANY: *mut c_void = -2isize as *mut c_void;
    // SAFETY: the name ends in NUL. UIKit sets this constant, a number of 8 bytes, before any code of the program runs.
    let toggle = unsafe { dlsym(ANY, c"UIAccessibilityTraitToggleButton".as_ptr()).cast::<usize>().as_ref() };
    // SAFETY: as above.
    unsafe {
        Traits {
            button: UIAccessibilityTraitButton,
            link: UIAccessibilityTraitLink,
            image: UIAccessibilityTraitImage,
            selected: UIAccessibilityTraitSelected,
            text: UIAccessibilityTraitStaticText,
            header: UIAccessibilityTraitHeader,
            adjustable: UIAccessibilityTraitAdjustable,
            disabled: UIAccessibilityTraitNotEnabled,
            updates: UIAccessibilityTraitUpdatesFrequently,
            toggle: toggle.copied(),
        }
    }
}

/// Says that there is something else on the page, or on the whole screen, and which element VoiceOver should go to.
pub fn tell_changed(to: Option<&Object>, whole_screen: bool) {
    // SAFETY: UIKit has set the constants. It retains the element for as long as it needs it.
    unsafe {
        let what = if whole_screen {
            UIAccessibilityScreenChangedNotification
        } else {
            UIAccessibilityLayoutChangedNotification
        };
        UIAccessibilityPostNotification(what, to.map_or(std::ptr::null(), std::ptr::from_ref));
    }
}

/// Says that the page was scrolled, as VoiceOver asked.
pub fn tell_page_scrolled() {
    // SAFETY: as above. Without words VoiceOver says none.
    unsafe { UIAccessibilityPostNotification(UIAccessibilityPageScrolledNotification, std::ptr::null()) };
}

/// Has VoiceOver say something.
pub fn say(words: &NSString) {
    // SAFETY: as above. A string is an object.
    unsafe {
        UIAccessibilityPostNotification(UIAccessibilityAnnouncementNotification, std::ptr::from_ref(words).cast())
    };
}

/// Where a rectangle of `view` is on the screen.
pub fn on_screen(frame: CGRect, view: &UIView) -> CGRect {
    // SAFETY: it reads the view and nothing else.
    unsafe { UIAccessibilityConvertFrameToScreenCoordinates(frame, view) }
}

/// Runs the application's events. It does not come back.
pub fn application_main(_mtm: MainThreadMarker) {
    // SAFETY: this is the main thread. Without names the application is a plain one, and has no delegate.
    unsafe { UIApplicationMain(0, std::ptr::null(), std::ptr::null(), std::ptr::null()) };
}

/// Posted with the scene when the system gives the application a place on the screen.
pub fn scene_will_connect() -> &'static NSString {
    // SAFETY: UIKit sets this constant before any code of the program runs.
    unsafe { UISceneWillConnectNotification }
}

/// Posted when nothing of the application is on the screen any more.
pub fn scene_did_enter_background() -> &'static NSString {
    // SAFETY: as above.
    unsafe { UISceneDidEnterBackgroundNotification }
}

/// Posted before the application is on the screen again.
pub fn scene_will_enter_foreground() -> &'static NSString {
    // SAFETY: as above.
    unsafe { UISceneWillEnterForegroundNotification }
}

/// `UIUserInterfaceStyleLight` and `UIUserInterfaceStyleDark`.
pub const LIGHT: isize = 1;
/// See [`LIGHT`].
pub const DARK: isize = 2;

object_types! {
    /// Some objects in no order.
    class NSSet: NSObject = "OBJC_CLASS_$_NSSet";
    /// What takes events.
    class UIResponder: NSObject = "OBJC_CLASS_$_UIResponder";
    class UIView: UIResponder = "OBJC_CLASS_$_UIView";
    class UIWindow: UIView = "OBJC_CLASS_$_UIWindow";
    /// The place of a window on the screen.
    class UIWindowScene: UIResponder = "OBJC_CLASS_$_UIWindowScene";
    class UIViewController: UIResponder = "OBJC_CLASS_$_UIViewController";
    class UIScreen: NSObject = "OBJC_CLASS_$_UIScreen";
    /// Something on the screen that is not a view, for VoiceOver.
    class UIAccessibilityElement: UIResponder = "OBJC_CLASS_$_UIAccessibilityElement";
    /// The looks that hold for a view: its scale, and whether it is dark.
    class UITraitCollection: NSObject = "OBJC_CLASS_$_UITraitCollection";
    class UIColor: NSObject = "OBJC_CLASS_$_UIColor";
    /// A font at a size, which is a [`CTFont`] too.
    class UIFont: NSObject = "OBJC_CLASS_$_UIFont";
    class UIEvent: NSObject = "OBJC_CLASS_$_UIEvent";
    /// A finger.
    class UITouch: NSObject = "OBJC_CLASS_$_UITouch";
    /// A button or a key that is held.
    class UIPress: NSObject = "OBJC_CLASS_$_UIPress";
    /// The key of a [`UIPress`].
    class UIKey: NSObject = "OBJC_CLASS_$_UIKey";
    class UIPasteboard: NSObject = "OBJC_CLASS_$_UIPasteboard";
    /// A rectangle that views are laid out by.
    class UILayoutGuide: NSObject = "OBJC_CLASS_$_UILayoutGuide";
    /// An edge of a view or a guide.
    class NSLayoutAnchor: NSObject = "OBJC_CLASS_$_NSLayoutAnchor";
    /// Holds two edges together.
    class NSLayoutConstraint: NSObject = "OBJC_CLASS_$_NSLayoutConstraint";
    /// What is changed in a layer at once.
    class CATransaction: NSObject = "OBJC_CLASS_$_CATransaction";
}

messages! {
    const UIKIT;

    impl NSNotification {
        /// Who posted it.
        call object() -> Option<Retained<Object>> = "object";
    }

    impl NSSet {
        /// One of the objects.
        call any() -> Option<Retained<Object>> = "anyObject";
    }

    impl UIResponder {
        /// Gives this object the keyboard. Whether it took it.
        call become_first_responder() -> bool = "becomeFirstResponder";
        /// Takes the keyboard from it.
        call resign_first_responder() -> bool = "resignFirstResponder";
        /// Whether it has the keyboard.
        call is_first_responder() -> bool = "isFirstResponder";
    }

    impl UIView {
        call bounds() -> CGRect = "bounds";
        call layer() -> Retained<CALayer> = "layer";
        /// The looks that hold for the view.
        call traits() -> Retained<UITraitCollection> = "traitCollection";
        call set_background(colour: Option<&UIColor>) = "setBackgroundColor:";
        /// Puts `view` in this one, over the others.
        call add_subview(view: &UIView) = "addSubview:";
        /// Whether the frame of the view stands for constraints. One that has its own needs `false`.
        call set_frame_is_kept(is_kept: bool) = "setTranslatesAutoresizingMaskIntoConstraints:";
        /// The part of the view that no edge of the screen covers.
        call safe_area() -> Retained<UILayoutGuide> = "safeAreaLayoutGuide";
        /// Where the keyboard is, or would come in from below the safe area.
        call keyboard() -> Retained<UILayoutGuide> = "keyboardLayoutGuide";
        call top() -> Retained<NSLayoutAnchor> = "topAnchor";
        call bottom() -> Retained<NSLayoutAnchor> = "bottomAnchor";
        call left() -> Retained<NSLayoutAnchor> = "leftAnchor";
        call right() -> Retained<NSLayoutAnchor> = "rightAnchor";
    }

    impl UILayoutGuide {
        call top() -> Retained<NSLayoutAnchor> = "topAnchor";
        call left() -> Retained<NSLayoutAnchor> = "leftAnchor";
        call right() -> Retained<NSLayoutAnchor> = "rightAnchor";
    }

    impl NSLayoutAnchor {
        /// Holds this edge to `other`, which is of the same direction, once the constraint is active.
        call equal_to(other: &NSLayoutAnchor) -> Retained<NSLayoutConstraint> = "constraintEqualToAnchor:";
    }

    impl NSLayoutConstraint {
        call set_active(is_active: bool) = "setActive:";
    }

    impl UIWindow {
        /// A window in `scene`, not shown yet.
        main_init in_scene(scene: &UIWindowScene) -> Retained<UIWindow> = "initWithWindowScene:";
        call set_root(controller: Option<&UIViewController>) = "setRootViewController:";
        /// Shows the window and lets it have the keys.
        call show() = "makeKeyAndVisible";
        /// [`LIGHT`] or [`DARK`]: also the colour of what the system shows over the window, such as the clock.
        call set_style(style: isize) = "setOverrideUserInterfaceStyle:";
    }

    impl UIViewController {
        main_init new() -> Retained<UIViewController> = "init";
        call view() -> Retained<UIView> = "view";
    }

    impl UIScreen {
        main_class_call main() -> Retained<UIScreen> = "mainScreen";
        call traits() -> Retained<UITraitCollection> = "traitCollection";
    }

    impl UITraitCollection {
        /// The device pixels for a point, or 0 when it is not known yet.
        call scale() -> CGFloat = "displayScale";
        /// [`LIGHT`], [`DARK`] or 0.
        call style() -> isize = "userInterfaceStyle";
    }

    impl UIColor {
        class_call srgb(red: CGFloat, green: CGFloat, blue: CGFloat, alpha: CGFloat) -> Retained<UIColor>
            = "colorWithRed:green:blue:alpha:";
    }

    impl UIFont {
        /// The system's font.
        class_call system(size: CGFloat, weight: CGFloat) -> Retained<UIFont> = "systemFontOfSize:weight:";
        /// The system's font, with figures of one width.
        class_call system_tabular(size: CGFloat, weight: CGFloat) -> Retained<UIFont>
            = "monospacedDigitSystemFontOfSize:weight:";
    }

    impl UITouch {
        /// Where the finger is in `view`.
        call place_in(view: Option<&UIView>) -> CGPoint = "locationInView:";
    }

    impl UIPress {
        /// The key, for a press of a keyboard.
        call key() -> Option<Retained<UIKey>> = "key";
    }

    impl UIKey {
        /// The number of the key in the tables of USB.
        call usage() -> isize = "keyCode";
        call modifiers() -> isize = "modifierFlags";
        /// What the key types without Command, Option and Control.
        call characters() -> Retained<NSString> = "charactersIgnoringModifiers";
    }

    impl UIPasteboard {
        class_call general() -> Retained<UIPasteboard> = "generalPasteboard";
        call text() -> Option<Retained<NSString>> = "string";
        call set_text(text: Option<&NSString>) = "setString:";
    }

    impl CATransaction {
        class_call begin() = "begin";
        class_call commit() = "commit";
        /// Whether the layers change at once, and do not move there.
        class_call set_at_once(at_once: bool) = "setDisableActions:";
    }

    impl CALayer {
        call set_frame(frame: CGRect) = "setFrame:";
        /// Puts `layer` in this one, over the others.
        call add_sublayer(layer: &CALayer) = "addSublayer:";
    }

    impl CADisplayLink {
        /// A link that sends `selector` to `target`, which it retains, for each frame of the display.
        ///
        /// # Safety
        ///
        /// `selector` is a method of `target` that takes one object and answers nothing.
        unsafe_class_call to(target: &Object, selector: Sel) -> Retained<CADisplayLink>
            = "displayLinkWithTarget:selector:";
    }
}

impl UIFont {
    /// The same font for Core Text: the two are one object.
    pub fn into_ct(this: Retained<UIFont>) -> Retained<CTFont> {
        // SAFETY: UIFont and CTFont are toll-free bridged, so either pair of functions counts the references.
        unsafe { this.cast() }
    }
}
