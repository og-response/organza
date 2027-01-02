//! AppKit: the application, its window and menus, events, the pasteboard,
//! cursors, pictures and accessibility.

use super::block::Block;
use super::core_graphics::{CGEvent, CGImage};
use super::core_text::CTFont;
use super::foundation::{NSArray, NSData, NSDictionary, NSNotificationCenter, NSObject, NSString, NSURL};
use super::geometry::{CGFloat, CGPoint, CGRect, CGSize, NSRange, bits, constants};
use super::quartz::{CADisplayLink, CALayer};
use super::rc::Retained;
use super::runtime::{ClassType, MainThreadMarker, Object, Sel, object_types};
use super::{messages, selector};

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C-unwind" {
    static NSPasteboardTypeString: &'static NSString;
    static NSPasteboardTypeFileURL: &'static NSString;
    static NSPasteboardTypePNG: &'static NSString;
    static NSPasteboardTypeTIFF: &'static NSString;
    static NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification: &'static NSString;
    static NSApplicationWillTerminateNotification: &'static NSString;
    static NSAllRomanInputSourcesLocaleIdentifier: &'static NSString;
    static NSAppearanceNameAqua: &'static NSString;
    static NSAppearanceNameDarkAqua: &'static NSString;

    static NSAccessibilityGroupRole: &'static NSString;
    static NSAccessibilityButtonRole: &'static NSString;
    static NSAccessibilityCheckBoxRole: &'static NSString;
    static NSAccessibilitySliderRole: &'static NSString;
    static NSAccessibilityPopUpButtonRole: &'static NSString;
    static NSAccessibilityMenuRole: &'static NSString;
    static NSAccessibilityMenuItemRole: &'static NSString;
    static NSAccessibilityImageRole: &'static NSString;
    static NSAccessibilityStaticTextRole: &'static NSString;
    static NSAccessibilityLinkRole: &'static NSString;
    static NSAccessibilityTextFieldRole: &'static NSString;
    static NSAccessibilityTextAreaRole: &'static NSString;
    static NSAccessibilityListRole: &'static NSString;
    static NSAccessibilityRowRole: &'static NSString;
    static NSAccessibilityTabGroupRole: &'static NSString;
    static NSAccessibilityRadioGroupRole: &'static NSString;
    static NSAccessibilityRadioButtonRole: &'static NSString;
    static NSAccessibilityProgressIndicatorRole: &'static NSString;
    static NSAccessibilityTabButtonSubrole: &'static NSString;
    static NSAccessibilitySwitchSubrole: &'static NSString;
    static NSAccessibilityDialogSubrole: &'static NSString;
    static NSAccessibilitySecureTextFieldSubrole: &'static NSString;

    static NSAccessibilityFocusedUIElementChangedNotification: &'static NSString;
    static NSAccessibilityLayoutChangedNotification: &'static NSString;
    static NSAccessibilityTitleChangedNotification: &'static NSString;
    static NSAccessibilityUIElementDestroyedNotification: &'static NSString;
    static NSAccessibilityValueChangedNotification: &'static NSString;
    static NSAccessibilitySelectedChildrenChangedNotification: &'static NSString;
    static NSAccessibilitySelectedTextChangedNotification: &'static NSString;
    static NSAccessibilityAnnouncementRequestedNotification: &'static NSString;
    static NSAccessibilityAnnouncementKey: &'static NSString;

    fn NSAccessibilityRoleDescription(role: *const NSString, subrole: *const NSString) -> *const NSString;
    fn NSAccessibilityUnignoredAncestor(element: *const Object) -> *const Object;
    fn NSAccessibilityPostNotification(element: *const Object, notification: *const NSString);
    fn NSAccessibilityPostNotificationWithUserInfo(
        element: *const Object,
        notification: *const NSString,
        info: *const NSDictionary,
    );
}

/// Gives each constant string of AppKit as a function, and the list of them
/// for the test that compares each with its text.
macro_rules! strings {
    (const $list:ident; $( $(#[$doc:meta])* $name:ident = $constant:ident; )*) => {
        #[cfg(test)]
        pub(crate) const $list: &[(&str, fn() -> &'static NSString)] = &[$( (stringify!($name), $name) ),*];
        $(
        $(#[$doc])*
        pub fn $name() -> &'static NSString {
            // SAFETY: AppKit sets this constant before any code of the program runs.
            unsafe { $constant }
        }
        )*
    };
}

strings! {
    const APPKIT_STRINGS;

    /// The pasteboard type of plain text.
    pasteboard_text = NSPasteboardTypeString;
    /// The pasteboard type of a file's URL.
    pasteboard_file_url = NSPasteboardTypeFileURL;
    /// The pasteboard type of a PNG file's bytes.
    pasteboard_png = NSPasteboardTypePNG;
    /// The pasteboard type of a TIFF file's bytes.
    pasteboard_tiff = NSPasteboardTypeTIFF;
    /// Posted when the user changes the display options for accessibility, such as reduced motion.
    display_options_changed = NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification;
    /// Posted when the application is about to end.
    application_will_terminate = NSApplicationWillTerminateNotification;
    /// Stands for the locales of all input sources that type Latin letters.
    roman_input_sources = NSAllRomanInputSourcesLocaleIdentifier;
    /// The name of the light look.
    light_look = NSAppearanceNameAqua;
    /// The name of the dark look.
    dark_look = NSAppearanceNameDarkAqua;
}

/// The roles of accessibility elements.
pub mod role {
    use super::*;

    strings! {
        const ROLES;

        group = NSAccessibilityGroupRole;
        button = NSAccessibilityButtonRole;
        check_box = NSAccessibilityCheckBoxRole;
        slider = NSAccessibilitySliderRole;
        pop_up_button = NSAccessibilityPopUpButtonRole;
        menu = NSAccessibilityMenuRole;
        menu_item = NSAccessibilityMenuItemRole;
        image = NSAccessibilityImageRole;
        static_text = NSAccessibilityStaticTextRole;
        link = NSAccessibilityLinkRole;
        text_field = NSAccessibilityTextFieldRole;
        text_area = NSAccessibilityTextAreaRole;
        list = NSAccessibilityListRole;
        row = NSAccessibilityRowRole;
        tab_group = NSAccessibilityTabGroupRole;
        radio_group = NSAccessibilityRadioGroupRole;
        radio_button = NSAccessibilityRadioButtonRole;
        progress = NSAccessibilityProgressIndicatorRole;
        /// A subrole, of a radio button.
        tab = NSAccessibilityTabButtonSubrole;
        /// A subrole, of a check box.
        switch = NSAccessibilitySwitchSubrole;
        /// A subrole, of a group.
        dialog = NSAccessibilityDialogSubrole;
        /// A subrole, of a text field.
        password = NSAccessibilitySecureTextFieldSubrole;
    }
}

/// The role of a heading. AppKit has a constant for it since macOS 26, and
/// a program that is linked to the constant does not start on an older system.
pub fn heading_role() -> &'static NSString {
    thread_local! {
        static ROLE: &'static NSString = {
            // SAFETY: the reference that comes with the pointer is never given back.
            unsafe { &*Retained::into_ptr(NSString::from_text("AXHeading")) }
        };
    }
    ROLE.with(|role| *role)
}

/// The notifications that tell the system what changed in an element.
pub mod change {
    use super::*;

    strings! {
        const CHANGES;

        focus = NSAccessibilityFocusedUIElementChangedNotification;
        layout = NSAccessibilityLayoutChangedNotification;
        title = NSAccessibilityTitleChangedNotification;
        destroyed = NSAccessibilityUIElementDestroyedNotification;
        value = NSAccessibilityValueChangedNotification;
        selected_children = NSAccessibilitySelectedChildrenChangedNotification;
        chosen = NSAccessibilitySelectedTextChangedNotification;
        announcement = NSAccessibilityAnnouncementRequestedNotification;
        /// The key of the words of an announcement.
        words = NSAccessibilityAnnouncementKey;
    }
}

constants! {
    /// The numbers of AppKit's headers.
    const APPKIT_CONSTANTS;

    /// Whether the application is in the Dock and has a menu bar.
    NSApplicationActivationPolicy(isize = "q") "NSApplicationActivationPolicy" {
        Regular = 0, Accessory = 1, Prohibited = 2,
    }
    /// How a window's pixels are kept.
    NSBackingStoreType(usize = "Q") "NSBackingStore" { Buffered = 2 }
    /// The frame and the buttons of a window, as a set of bits.
    NSWindowStyleMask(usize = "Q") "NSWindowStyleMask" {
        Titled = 1 << 0, Closable = 1 << 1, Miniaturizable = 1 << 2, Resizable = 1 << 3,
        FullScreen = 1 << 14, FullSizeContentView = 1 << 15,
    }
    /// Whether the title is shown.
    NSWindowTitleVisibility(isize = "q") "NSWindowTitle" { Hidden = 1 }
    /// A button of the title bar.
    NSWindowButton(usize = "Q") "NSWindow" { CloseButton = 0, MiniaturizeButton = 1, ZoomButton = 2 }
    /// Whether some part of a window is on the screen, as a set of bits.
    NSWindowOcclusionState(usize = "Q") "NSWindowOcclusionState" { Visible = 1 << 1 }
    /// Where a view goes among those beside it.
    NSWindowOrderingMode(isize = "q") "NSWindow" { Below = -1 }
    /// What follows the size of the view around, as a set of bits.
    NSAutoresizingMaskOptions(usize = "Q") "NSView" { WidthSizable = 1 << 1, HeightSizable = 1 << 4 }
    /// What a material is mixed with.
    NSVisualEffectBlendingMode(isize = "q") "NSVisualEffectBlendingMode" { BehindWindow = 0 }
    /// A material, by where the system uses it.
    NSVisualEffectMaterial(isize = "q") "NSVisualEffectMaterial" { Sidebar = 7, UnderWindowBackground = 21 }
    /// What a tracking area tells its owner and when, as a set of bits.
    NSTrackingAreaOptions(usize = "Q") "NSTracking" {
        MouseEnteredAndExited = 0x01, ActiveAlways = 0x80, InVisibleRect = 0x200,
    }
    /// The modifier keys that are held, as a set of bits.
    NSEventModifierFlags(usize = "Q") "NSEventModifierFlag" {
        CapsLock = 1 << 16, Shift = 1 << 17, Control = 1 << 18, Option = 1 << 19, Command = 1 << 20,
    }
    /// What an event is.
    NSEventType(usize = "Q") "NSEventType" {
        LeftMouseDown = 1, LeftMouseUp = 2, RightMouseDown = 3, MouseMoved = 5, LeftMouseDragged = 6, KeyDown = 10,
    }
    /// What a drop would do, which the badge at the pointer shows.
    NSDragOperation(usize = "Q") "NSDragOperation" { None = 0, Copy = 1, Link = 2, Generic = 4 }
    /// Whether a drag is over a window of the application that it comes from.
    NSDraggingContext(isize = "q") "NSDraggingContext" { OutsideApplication = 0, WithinApplication = 1 }
    /// The format of a picture's file.
    NSBitmapImageFileType(usize = "Q") "NSBitmapImageFileType" { PNG = 4 }
    /// How the user left a panel.
    NSModalResponse(isize = "q") "NSModalResponse" { OK = 1, Cancel = 0 }
}

bits!(
    NSWindowStyleMask,
    NSWindowOcclusionState,
    NSAutoresizingMaskOptions,
    NSTrackingAreaOptions,
    NSEventModifierFlags,
    NSDragOperation
);

object_types! {
    /// What a drag over a window brings.
    protocol NSDraggingInfo: Object;
    /// A view as an input method sees it. The system sends these to Organza's
    /// view. Organza sends them only where its tests and examples stand in for the system.
    protocol NSTextInputClient: Object;
}

object_types! {
    /// Something that takes events.
    class NSResponder: NSObject = "OBJC_CLASS_$_NSResponder";
    /// The one application of the process.
    class NSApplication: NSResponder = "OBJC_CLASS_$_NSApplication";
    /// The look of the system: light or dark.
    class NSAppearance: NSObject = "OBJC_CLASS_$_NSAppearance";
    /// A window.
    class NSWindow: NSResponder = "OBJC_CLASS_$_NSWindow";
    /// A display.
    class NSScreen: NSObject = "OBJC_CLASS_$_NSScreen";
    /// A window beside the ones of the documents.
    class NSPanel: NSWindow = "OBJC_CLASS_$_NSPanel";
    /// The panel that asks where to save.
    class NSSavePanel: NSPanel = "OBJC_CLASS_$_NSSavePanel";
    /// The panel that asks what to open.
    class NSOpenPanel: NSSavePanel = "OBJC_CLASS_$_NSOpenPanel";
    /// An area of a window.
    class NSView: NSResponder = "OBJC_CLASS_$_NSView";
    /// A view of the system's material, which shows what is behind it.
    class NSVisualEffectView: NSView = "OBJC_CLASS_$_NSVisualEffectView";
    /// A colour in some colour space.
    class NSColor: NSObject = "OBJC_CLASS_$_NSColor";
    /// Asks for the movements of the pointer over an area.
    class NSTrackingArea: NSObject = "OBJC_CLASS_$_NSTrackingArea";
    /// A menu, or the menu bar.
    class NSMenu: NSObject = "OBJC_CLASS_$_NSMenu";
    /// An item of a menu.
    class NSMenuItem: NSObject = "OBJC_CLASS_$_NSMenuItem";
    /// A key press, a click or a scroll.
    class NSEvent: NSObject = "OBJC_CLASS_$_NSEvent";
    /// The shape of the pointer.
    class NSCursor: NSObject = "OBJC_CLASS_$_NSCursor";
    /// A picture that AppKit shows.
    class NSImage: NSObject = "OBJC_CLASS_$_NSImage";
    /// What is copied and pasted, or dragged.
    class NSPasteboard: NSObject = "OBJC_CLASS_$_NSPasteboard";
    /// One of the things that a drag takes along.
    class NSDraggingItem: NSObject = "OBJC_CLASS_$_NSDraggingItem";
    /// A drag that this application started.
    class NSDraggingSession: NSObject = "OBJC_CLASS_$_NSDraggingSession";
    /// The desktop and its settings.
    class NSWorkspace: NSObject = "OBJC_CLASS_$_NSWorkspace";
    /// The input method's side of a view that takes text.
    class NSTextInputContext: NSObject = "OBJC_CLASS_$_NSTextInputContext";
    /// The pixels of a picture.
    class NSBitmapImageRep: NSObject = "OBJC_CLASS_$_NSBitmapImageRep";
    /// A font at a size, which is a [`CTFont`] too.
    class NSFont: NSObject = "OBJC_CLASS_$_NSFont";
    /// Something a screen reader can read.
    class NSAccessibilityElement: NSObject = "OBJC_CLASS_$_NSAccessibilityElement";
}

// AppKit loads it, for its panels.
#[link(name = "UniformTypeIdentifiers", kind = "framework")]
unsafe extern "C" {}

object_types! {
    /// A type of files.
    class UTType: NSObject = "OBJC_CLASS_$_UTType";
}

object_types! {
    /// A view of Liquid Glass. macOS 26 and newer have it.
    newer class NSGlassEffectView: NSView = c"NSGlassEffectView";
}

messages! {
    const APPKIT;

    impl NSApplication {
        /// The application, made by the first call.
        main_class_call shared() -> Retained<NSApplication> = "sharedApplication";
        call appearance() -> Retained<NSAppearance> = "effectiveAppearance";
        /// Answers whether the policy was taken.
        call set_activation_policy(policy: NSApplicationActivationPolicy) -> bool = "setActivationPolicy:";
        call set_main_menu(menu: Option<&NSMenu>) = "setMainMenu:";
        call main_menu() -> Option<Retained<NSMenu>> = "mainMenu";
        /// The delegate, which the application does not retain.
        ///
        /// # Safety
        ///
        /// `delegate` follows `NSApplicationDelegate`. The application refers to it weakly.
        unsafe_call set_delegate(delegate: Option<&Object>) = "setDelegate:";
        /// Asks to become the active application.
        call activate() = "activate";
        call is_active() -> bool = "isActive";
        /// The windows of the application, an array of [`NSWindow`]s.
        call windows() -> Retained<NSArray> = "windows";
        /// Handles events until the application ends.
        call run() = "run";
    }

    impl NSAppearance {
        call name() -> Retained<NSString> = "name";
        /// The look of this name, such as [`dark_look`], or `None` when the system has none.
        class_call named(name: &NSString) -> Option<Retained<NSAppearance>> = "appearanceNamed:";
    }

    impl NSColor {
        /// A colour from its parts in sRGB, each from 0 to 1.
        class_call srgb(red: CGFloat, green: CGFloat, blue: CGFloat, alpha: CGFloat) -> Retained<NSColor>
            = "colorWithSRGBRed:green:blue:alpha:";
    }

    impl NSWindow {
        /// A window of `content` inside its frame, not shown yet. Closing it
        /// releases it once more. [`NSWindow::with_content`] makes one that stays.
        ///
        /// # Safety
        ///
        /// The window is told not to release itself before it can close.
        unsafe_main_init init_with_content(
            content: CGRect,
            style: NSWindowStyleMask,
            backing: NSBackingStoreType,
            later: bool,
        ) -> Retained<NSWindow> = "initWithContentRect:styleMask:backing:defer:";
        /// Whether closing the window releases it once more.
        ///
        /// # Safety
        ///
        /// With `true`, the window is not used once it closed.
        unsafe_call set_released_when_closed(released: bool) = "setReleasedWhenClosed:";
        call is_released_when_closed() -> bool = "isReleasedWhenClosed";
        /// Takes the window from the screen, for good.
        call close() = "close";
        call title() -> Retained<NSString> = "title";
        call set_title(title: &NSString) = "setTitle:";
        call style() -> NSWindowStyleMask = "styleMask";
        /// Whether the title bar shows what is under it.
        call set_titlebar_transparent(transparent: bool) = "setTitlebarAppearsTransparent:";
        call set_title_visibility(visibility: NSWindowTitleVisibility) = "setTitleVisibility:";
        /// A button of the title bar, or `None` when the window has none of the kind.
        call standard_button(kind: NSWindowButton) -> Option<Retained<NSView>> = "standardWindowButton:";
        /// The least size that the user can give the content.
        call set_least_content(size: CGSize) = "setContentMinSize:";
        call least_content() -> CGSize = "contentMinSize";
        /// Gives the window the size of the screen, or its own again.
        call zoom(sender: Option<&Object>) = "zoom:";
        call is_zoomed() -> bool = "isZoomed";
        /// Fills the screen, without the menu bar, or goes back from that.
        call toggle_full_screen(sender: Option<&Object>) = "toggleFullScreen:";
        call miniaturize(sender: Option<&Object>) = "miniaturize:";
        call is_miniaturized() -> bool = "isMiniaturized";
        /// Moves the window with the pointer until the button goes up, from the press `event`.
        call drag_with(event: &NSEvent) = "performWindowDragWithEvent:";
        call set_accepts_mouse_moved(accepts: bool) = "setAcceptsMouseMovedEvents:";
        call content_view() -> Option<Retained<NSView>> = "contentView";
        call set_content_view(view: Option<&NSView>) = "setContentView:";
        /// What is drawn where the content leaves the window free.
        call set_background_color(color: Option<&NSColor>) = "setBackgroundColor:";
        /// How much of the window is seen, from 0 to 1.
        call set_alpha(alpha: CGFloat) = "setAlphaValue:";
        /// Whether the pointer goes to what is behind the window.
        call set_ignores_pointer(ignores: bool) = "setIgnoresMouseEvents:";
        /// Whether some part of the window is on the screen.
        call occlusion_state() -> NSWindowOcclusionState = "occlusionState";
        /// Gives the keys to `responder`. Answers whether it took them.
        call make_first_responder(responder: Option<&NSResponder>) -> bool = "makeFirstResponder:";
        /// The delegate, which the window does not retain.
        ///
        /// # Safety
        ///
        /// `delegate` follows `NSWindowDelegate`. The window refers to it weakly.
        unsafe_call set_delegate(delegate: Option<&Object>) = "setDelegate:";
        /// Moves the window to the middle of the screen.
        call center() = "center";
        /// Moves the upper left corner of the window to `at`, unless that is zero, and answers where the next window of a
        /// cascade has its own.
        call cascade(at: CGPoint) -> CGPoint = "cascadeTopLeftFromPoint:";
        call frame() -> CGRect = "frame";
        /// The pixels for each point.
        call scale() -> CGFloat = "backingScaleFactor";
        /// Shows the window in front, with the keys.
        call make_key_and_order_front(sender: Option<&Object>) = "makeKeyAndOrderFront:";
        /// Takes the window out of the Dock, if it is there.
        call deminiaturize(sender: Option<&Object>) = "deminiaturize:";
        /// Shows the window in front, without the keys, even when another application is active.
        call order_front_regardless() = "orderFrontRegardless";
        call is_key() -> bool = "isKeyWindow";
        /// Whether the window is on the screen, covered or not.
        call is_visible() -> bool = "isVisible";
        call number() -> isize = "windowNumber";
        /// Runs the shortcut that `event` is. Answers whether there is one.
        call perform_key_equivalent(event: &NSEvent) -> bool = "performKeyEquivalent:";
        call send_event(event: &NSEvent) = "sendEvent:";
        /// `rect` of the window as a rectangle of the screen.
        call rect_to_screen(rect: CGRect) -> CGRect = "convertRectToScreen:";
        /// `point` of the window as a point of the screen.
        call point_to_screen(point: CGPoint) -> CGPoint = "convertPointToScreen:";
        /// The number of the window, of any application, that a press at `point` of the screen goes to, or 0. It looks
        /// below the window of the number `below`, or at all of them for 0.
        main_class_call number_at(point: CGPoint, below: isize) -> isize
            = "windowNumberAtPoint:belowWindowWithWindowNumber:";
        /// Whether presses and drags go to what is behind the window.
        call set_gives_way(gives: bool) = "setIgnoresMouseEvents:";
        /// `point` of the screen as a point of the window.
        call point_from_screen(point: CGPoint) -> CGPoint = "convertPointFromScreen:";
    }

    impl NSScreen {
        /// The display of the window that has the keys, or the first one.
        main_class_call main() -> Option<Retained<NSScreen>> = "mainScreen";
        call frame() -> CGRect = "frame";
        /// The part of the display that the menu bar and the Dock leave free.
        call visible_frame() -> CGRect = "visibleFrame";
    }

    impl NSSavePanel {
        main_class_call save_panel() -> Retained<NSSavePanel> = "savePanel";
        /// The words above the files. A panel that belongs to a window has no title bar.
        call set_message(message: &NSString) = "setMessage:";
        /// The word on the button that chooses.
        call set_button(word: &NSString) = "setPrompt:";
        /// The folder that the panel shows first.
        call set_folder(folder: Option<&NSURL>) = "setDirectoryURL:";
        call set_name(name: &NSString) = "setNameFieldStringValue:";
        /// The types that can be chosen, an array of [`UTType`]s. An empty one stands for all.
        call set_types(types: &NSArray) = "setAllowedContentTypes:";
        /// Whether the panel has a button that makes a folder.
        call set_makes_folders(makes: bool) = "setCanCreateDirectories:";
        /// What was chosen, once the panel closed with [`NSModalResponse::OK`].
        call url() -> Option<Retained<NSURL>> = "URL";
        /// Shows the panel on `window`, and runs `done` with the answer when it closes.
        call begin_on(window: &NSWindow, done: &Block<NSModalResponse>)
            = "beginSheetModalForWindow:completionHandler:";
    }

    impl NSOpenPanel {
        main_class_call open_panel() -> Retained<NSOpenPanel> = "openPanel";
        call set_chooses_files(chooses: bool) = "setCanChooseFiles:";
        call set_chooses_folders(chooses: bool) = "setCanChooseDirectories:";
        call set_chooses_many(many: bool) = "setAllowsMultipleSelection:";
        /// What was chosen, an array of [`NSURL`]s. See [`NSSavePanel::url`].
        call urls() -> Retained<NSArray> = "URLs";
    }

    impl UTType {
        /// The type of the files with this extension, or `None` when it cannot be one.
        class_call of_extension(extension: &NSString) -> Option<Retained<UTType>> = "typeWithFilenameExtension:";
    }

    impl NSView {
        /// A view with nothing in it, at `frame` of the view it goes into.
        main_init with_frame(frame: CGRect) -> Retained<NSView> = "initWithFrame:";
        call window() -> Option<Retained<NSWindow>> = "window";
        call bounds() -> CGRect = "bounds";
        /// The place of the view in the view around it.
        call frame() -> CGRect = "frame";
        /// See [`NSView::frame`].
        call set_frame(frame: CGRect) = "setFrame:";
        call set_hidden(hidden: bool) = "setHidden:";
        call is_hidden() -> bool = "isHidden";
        /// The views in this one, an array of [`NSView`]s from the back.
        call subviews() -> Retained<NSArray> = "subviews";
        /// The view that this one is in.
        call superview() -> Option<Retained<NSView>> = "superview";
        /// The view in this one, or this one, that a press goes to at `point` of the view around it.
        call hit(point: CGPoint) -> Option<Retained<NSView>> = "hitTest:";
        /// Puts `view` in this one, over the others.
        call add_subview(view: &NSView) = "addSubview:";
        /// Puts `view` in this one, over or under `other`, which is in it too.
        call add_subview_at(view: &NSView, place: NSWindowOrderingMode, other: Option<&NSView>)
            = "addSubview:positioned:relativeTo:";
        /// Takes the view out of the one around it, which then no longer retains it.
        call remove_from_superview() = "removeFromSuperview";
        /// What of the view follows the size of the one around it.
        call set_autoresizing_mask(mask: NSAutoresizingMaskOptions) = "setAutoresizingMask:";
        /// The look of the view, or `None` for that of the view around it.
        call set_appearance(look: Option<&NSAppearance>) = "setAppearance:";
        #[cfg(test)]
        call effective_appearance() -> Retained<NSAppearance> = "effectiveAppearance";
        call layer() -> Option<Retained<CALayer>> = "layer";
        call set_layer(layer: Option<&CALayer>) = "setLayer:";
        call set_wants_layer(wants: bool) = "setWantsLayer:";
        call add_tracking_area(area: &NSTrackingArea) = "addTrackingArea:";
        /// Takes drags that bring one of `types`, an array of [`NSString`]s.
        ///
        /// # Safety
        ///
        /// `types` holds only strings.
        unsafe_call register_for_drags(types: &NSArray) = "registerForDraggedTypes:";
        /// The types the view takes drags of, an array of [`NSString`]s.
        call drag_types() -> Retained<NSArray> = "registeredDraggedTypes";
        /// Drags `items`, an array of [`NSDraggingItem`]s, from the press `event` until the button is up.
        ///
        /// # Safety
        ///
        /// `items` holds only such items. `source` follows `NSDraggingSource`.
        unsafe_call begin_drag(items: &NSArray, event: &NSEvent, source: &Object) -> Retained<NSDraggingSession>
            = "beginDraggingSessionWithItems:event:source:";
        /// `point` of `view`, or of the window for `None`, as a point of this view.
        call point_from(point: CGPoint, view: Option<&NSView>) -> CGPoint = "convertPoint:fromView:";
        /// `rect` of this view as a rectangle of `view`, or of the window for `None`.
        call rect_to(rect: CGRect, view: Option<&NSView>) -> CGRect = "convertRect:toView:";
        /// Types the key presses of `events`, an array of [`NSEvent`]s, through
        /// the input method, which answers through `NSTextInputClient`.
        ///
        /// # Safety
        ///
        /// `events` holds only events.
        unsafe_call interpret_key_events(events: &NSArray) = "interpretKeyEvents:";
        call input_context() -> Option<Retained<NSTextInputContext>> = "inputContext";
        /// A link that sends `selector` to `target`, which it retains, for each
        /// frame of the display that shows the view.
        ///
        /// # Safety
        ///
        /// `selector` is a method of `target` that takes one object and answers nothing.
        unsafe_call display_link(target: &Object, selector: Sel) -> Retained<CADisplayLink>
            = "displayLinkWithTarget:selector:";
    }

    impl NSVisualEffectView {
        /// A view with no size yet.
        main_init new() -> Retained<NSVisualEffectView> = "init";
        call set_blending_mode(mode: NSVisualEffectBlendingMode) = "setBlendingMode:";
        call set_material(material: NSVisualEffectMaterial) = "setMaterial:";
    }

    impl NSGlassEffectView {
        /// A view with no size yet. It needs a system that [has the class](NSGlassEffectView::is_there).
        main_init new() -> Retained<NSGlassEffectView> = "init";
        call set_corner_radius(radius: CGFloat) = "setCornerRadius:";
    }

    impl NSTrackingArea {
        /// An area of a view that tells `owner`, which it does not retain, of the pointer.
        ///
        /// # Safety
        ///
        /// `owner` has the methods for what `options` asks, such as `mouseMoved:`,
        /// and lives as long as the area is in a view.
        unsafe_init new(rect: CGRect, options: NSTrackingAreaOptions, owner: Option<&Object>, info: Option<&NSDictionary>)
            -> Retained<NSTrackingArea> = "initWithRect:options:owner:userInfo:";
    }

    impl NSMenu {
        /// A menu with no title.
        main_init new() -> Retained<NSMenu> = "init";
        main_init with_title(title: &NSString) -> Retained<NSMenu> = "initWithTitle:";
        /// Adds `item` at the end. An item that is in a menu already is an exception.
        call add_item(item: &NSMenuItem) = "addItem:";
        call count() -> isize = "numberOfItems";
        /// The item at `index`, or `None` past the end.
        call item_at(index: isize) -> Option<Retained<NSMenuItem>> = "itemAtIndex:";
        /// Whether the menu asks for each item if it is enabled.
        call set_autoenables_items(on: bool) = "setAutoenablesItems:";
        /// Runs the item whose shortcut `event` is. Answers whether there is one.
        call perform_key_equivalent(event: &NSEvent) -> bool = "performKeyEquivalent:";
    }

    impl NSMenuItem {
        /// An item that sends `action`, or none, to its target or the first
        /// responder that has it.
        ///
        /// # Safety
        ///
        /// `action` takes one object and answers nothing, whoever has it.
        unsafe_main_init new(title: &NSString, action: Option<Sel>, key: &NSString) -> Retained<NSMenuItem>
            = "initWithTitle:action:keyEquivalent:";
        /// A line between items.
        main_class_call separator() -> Retained<NSMenuItem> = "separatorItem";
        call is_separator() -> bool = "isSeparatorItem";
        call title() -> Retained<NSString> = "title";
        call submenu() -> Option<Retained<NSMenu>> = "submenu";
        call set_submenu(menu: Option<&NSMenu>) = "setSubmenu:";
        call action() -> Option<Sel> = "action";
        /// Who gets the action. The item does not retain it.
        ///
        /// # Safety
        ///
        /// `target` outlives the item, or is taken away before it goes.
        unsafe_call set_target(target: Option<&Object>) = "setTarget:";
        call tag() -> isize = "tag";
        call set_tag(tag: isize) = "setTag:";
        /// Whether the item has a check mark: 1 with it, and 0 without.
        call set_state(state: isize) = "setState:";
        call key_equivalent() -> Retained<NSString> = "keyEquivalent";
        call modifiers() -> NSEventModifierFlags = "keyEquivalentModifierMask";
        call set_modifiers(flags: NSEventModifierFlags) = "setKeyEquivalentModifierMask:";
    }

    impl NSEvent {
        /// Where the pointer is, in the window.
        call location() -> CGPoint = "locationInWindow";
        call modifiers() -> NSEventModifierFlags = "modifierFlags";
        /// The modifier keys that are held now, whatever event is handled.
        class_call modifiers_now() -> NSEventModifierFlags = "modifierFlags";
        /// The number of the mouse button: 0 is the left one, 1 the right one and 2 the middle one.
        /// An event that is no press, release or drag of a button is an exception.
        call button() -> isize = "buttonNumber";
        /// The place of the key on the keyboard. An event that is no key press is an exception.
        call key_code() -> u16 = "keyCode";
        /// The event of the window server that this one was made from.
        call cg_event() -> Option<Retained<CGEvent>> = "CGEvent";
        class_call from_cg_event(event: &CGEvent) -> Option<Retained<NSEvent>> = "eventWithCGEvent:";
        /// What the key types with no modifier but Shift. An event that is no key press is an exception.
        call characters_ignoring_modifiers() -> Option<Retained<NSString>> = "charactersIgnoringModifiers";
        call scroll_x() -> CGFloat = "scrollingDeltaX";
        call scroll_y() -> CGFloat = "scrollingDeltaY";
        /// Whether the scroll is in points, as a trackpad gives it, and not in lines.
        call has_precise_scroll() -> bool = "hasPreciseScrollingDeltas";
        /// A press, a release or a movement of the pointer, as the window server would send it.
        #[allow(clippy::too_many_arguments, reason = "the method takes as many")]
        class_call mouse_event(
            kind: NSEventType,
            location: CGPoint,
            flags: NSEventModifierFlags,
            time: f64,
            window: isize,
            context: Option<&Object>,
            number: isize,
            clicks: isize,
            pressure: f32,
        ) -> Option<Retained<NSEvent>> = "mouseEventWithType:location:modifierFlags:timestamp:windowNumber:context:eventNumber:clickCount:pressure:";
        /// A key press, as the window server would send it.
        #[allow(clippy::too_many_arguments, reason = "the method takes as many")]
        class_call key_event(
            kind: NSEventType,
            location: CGPoint,
            flags: NSEventModifierFlags,
            time: f64,
            window: isize,
            context: Option<&Object>,
            characters: &NSString,
            ignoring_modifiers: &NSString,
            repeated: bool,
            key_code: u16,
        ) -> Option<Retained<NSEvent>> = "keyEventWithType:location:modifierFlags:timestamp:windowNumber:context:characters:charactersIgnoringModifiers:isARepeat:keyCode:";
    }

    impl NSCursor {
        class_call arrow() -> Retained<NSCursor> = "arrowCursor";
        class_call pointing_hand() -> Retained<NSCursor> = "pointingHandCursor";
        class_call i_beam() -> Retained<NSCursor> = "IBeamCursor";
        class_call crosshair() -> Retained<NSCursor> = "crosshairCursor";
        class_call open_hand() -> Retained<NSCursor> = "openHandCursor";
        class_call closed_hand() -> Retained<NSCursor> = "closedHandCursor";
        class_call not_allowed() -> Retained<NSCursor> = "operationNotAllowedCursor";
        class_call vertical_i_beam() -> Retained<NSCursor> = "IBeamCursorForVerticalLayout";
        class_call context_menu() -> Retained<NSCursor> = "contextualMenuCursor";
        class_call drag_link() -> Retained<NSCursor> = "dragLinkCursor";
        class_call drag_copy() -> Retained<NSCursor> = "dragCopyCursor";
        class_call resize_left_right() -> Retained<NSCursor> = "resizeLeftRightCursor";
        class_call resize_up_down() -> Retained<NSCursor> = "resizeUpDownCursor";
        class_call resize_up() -> Retained<NSCursor> = "resizeUpCursor";
        class_call resize_down() -> Retained<NSCursor> = "resizeDownCursor";
        class_call resize_left() -> Retained<NSCursor> = "resizeLeftCursor";
        class_call resize_right() -> Retained<NSCursor> = "resizeRightCursor";
        /// Only with [`NSCursor::has_newer_shapes`], as are the four below.
        class_call column_resize() -> Retained<NSCursor> = "columnResizeCursor";
        class_call row_resize() -> Retained<NSCursor> = "rowResizeCursor";
        class_call zoom_in() -> Retained<NSCursor> = "zoomInCursor";
        class_call zoom_out() -> Retained<NSCursor> = "zoomOutCursor";
        /// For an edge or a corner, which are bits: 1 top, 2 left, 4 bottom, 8 right. The directions are 1 inwards and
        /// 2 outwards.
        class_call frame_resize(position: usize, directions: usize) -> Retained<NSCursor>
            = "frameResizeCursorFromPosition:inDirections:";
        /// A shape of `image`, whose point `hot` points.
        init with_image(image: &NSImage, hot: CGPoint) -> Retained<NSCursor> = "initWithImage:hotSpot:";
        /// Shows this shape.
        call set() = "set";
    }

    impl NSImage {
        /// A picture of this size with nothing on it.
        init with_size(size: CGSize) -> Retained<NSImage> = "initWithSize:";
    }

    impl NSPasteboard {
        /// The pasteboard that every application shares.
        class_call general() -> Retained<NSPasteboard> = "generalPasteboard";
        /// The pasteboard of this name, made if there is none.
        class_call named(name: &NSString) -> Retained<NSPasteboard> = "pasteboardWithName:";
        call string(kind: &NSString) -> Option<Retained<NSString>> = "stringForType:";
        /// Empties the pasteboard, and answers the number of its changes.
        call clear() -> isize = "clearContents";
        /// Answers whether the pasteboard took the text.
        call set_string(text: &NSString, kind: &NSString) -> bool = "setString:forType:";
        call data(kind: &NSString) -> Option<Retained<NSData>> = "dataForType:";
        /// Answers whether the pasteboard took the bytes.
        call set_data(data: Option<&NSData>, kind: &NSString) -> bool = "setData:forType:";
        /// The contents as objects of `classes`, an array of classes.
        ///
        /// # Safety
        ///
        /// `classes` holds only classes that can be read from a pasteboard.
        unsafe_call read_objects(classes: &NSArray, options: Option<&NSDictionary>) -> Option<Retained<NSArray>>
            = "readObjectsForClasses:options:";
        /// Puts `objects` on the pasteboard, and answers whether it took them.
        ///
        /// # Safety
        ///
        /// `objects` holds only objects that can be written to a pasteboard, such as [`NSURL`]s.
        unsafe_call write_objects(objects: &NSArray) -> bool = "writeObjects:";
        /// Frees what the system keeps for the pasteboard, in every process.
        call release_globally() = "releaseGlobally";
    }

    impl NSDraggingInfo {
        call pasteboard() -> Retained<NSPasteboard> = "draggingPasteboard";
        /// Where the pointer is, in the window.
        call location() -> CGPoint = "draggingLocation";
        /// What the source allows, with the modifier keys that are held.
        call offered() -> NSDragOperation = "draggingSourceOperationMask";
    }

    impl NSDraggingItem {
        /// An item that gives `object` to whoever takes it.
        ///
        /// # Safety
        ///
        /// `object` can be written to a pasteboard, as an [`NSURL`] can.
        unsafe_init new(object: &Object) -> Retained<NSDraggingItem> = "initWithPasteboardWriter:";
        /// Where the item is in the view that the drag starts from, and what it shows there.
        ///
        /// # Safety
        ///
        /// `contents` is a picture, such as an [`NSImage`].
        unsafe_call set_place(place: CGRect, contents: Option<&Object>) = "setDraggingFrame:contents:";
    }

    impl NSDraggingSession {
        /// Whether what nobody took flies back to where it was.
        call set_flies_back(flies: bool) = "setAnimatesToStartingPositionsOnCancelOrFail:";
    }

    impl NSTextInputClient {
        /// Types `text`, an [`NSString`] or an attributed one, over the UTF-16 range `replaced`.
        ///
        /// # Safety
        ///
        /// `text` is a string of one of the two kinds.
        unsafe_call insert_text(text: &Object, replaced: NSRange) = "insertText:replacementRange:";
        /// Shows `text` as being composed, with `selected` selected in it.
        ///
        /// # Safety
        ///
        /// As for [`NSTextInputClient::insert_text`].
        unsafe_call set_marked_text(text: &Object, selected: NSRange, replaced: NSRange)
            = "setMarkedText:selectedRange:replacementRange:";
        call has_marked_text() -> bool = "hasMarkedText";
        /// Where the characters of `range` are on the screen. The range that the
        /// answer is for goes to `actual`.
        ///
        /// # Safety
        ///
        /// `actual` is null or has room for a range.
        unsafe_call first_rect(range: NSRange, actual: *mut NSRange) -> CGRect
            = "firstRectForCharacterRange:actualRange:";
    }

    impl NSWorkspace {
        class_call shared() -> Retained<NSWorkspace> = "sharedWorkspace";
        call notification_center() -> Retained<NSNotificationCenter> = "notificationCenter";
        /// The icon of the file or folder at `path`.
        call icon_of(path: &NSString) -> Retained<NSImage> = "iconForFile:";
        /// Whether the user asks for less motion.
        call reduces_motion() -> bool = "accessibilityDisplayShouldReduceMotion";
    }

    impl NSTextInputContext {
        /// Drops the text that is being composed.
        call discard_marked_text() = "discardMarkedText";
        /// The locales whose input sources may type here. `None`: all of them.
        call allowed_sources() -> Option<Retained<NSArray>> = "allowedInputSourceLocales";
        /// # Safety
        ///
        /// `locales` holds only strings.
        unsafe_call allow_sources(locales: Option<&NSArray>) = "setAllowedInputSourceLocales:";
    }

    impl NSBitmapImageRep {
        /// The first picture in `data`, or `None` when it is none that the system reads.
        init from_data(data: &NSData) -> Option<Retained<NSBitmapImageRep>> = "initWithData:";
        init from_image(image: &CGImage) -> Retained<NSBitmapImageRep> = "initWithCGImage:";
        call image() -> Option<Retained<CGImage>> = "CGImage";
        /// The bytes of a file of this format.
        ///
        /// # Safety
        ///
        /// `properties` holds only properties of the format, with values of their types.
        unsafe_call file(format: NSBitmapImageFileType, properties: &NSDictionary) -> Option<Retained<NSData>>
            = "representationUsingType:properties:";
    }

    impl NSFont {
        /// The system's font.
        class_call system(size: CGFloat, weight: CGFloat) -> Retained<NSFont> = "systemFontOfSize:weight:";
        /// The system's font, with figures of one width.
        class_call system_tabular(size: CGFloat, weight: CGFloat) -> Retained<NSFont>
            = "monospacedDigitSystemFontOfSize:weight:";
    }
}

impl NSWindow {
    /// A window of `content` inside its frame, not shown yet. It lives as long as
    /// something owns it, closed or not.
    pub fn with_content(
        mtm: MainThreadMarker,
        content: CGRect,
        style: NSWindowStyleMask,
        backing: NSBackingStoreType,
        later: bool,
    ) -> Retained<NSWindow> {
        // SAFETY: the window is new, and is told at once that closing does not release it.
        unsafe {
            let window = NSWindow::init_with_content(mtm, content, style, backing, later);
            window.set_released_when_closed(false);
            window
        }
    }
}

impl NSCursor {
    /// Whether this system has the shapes that came with macOS 15.
    pub fn has_newer_shapes() -> bool {
        NSCursor::class().has_class_method(selector!("frameResizeCursorFromPosition:inDirections:"))
    }
}

impl NSView {
    /// Whether the views of this system have display links, which they do since macOS 14.
    pub fn has_display_links() -> bool {
        NSView::class().has_instance_method(selector!("displayLinkWithTarget:selector:"))
    }

    /// The view as an input method sees it.
    ///
    /// # Safety
    ///
    /// The view follows `NSTextInputClient`.
    pub unsafe fn as_text_client(&self) -> &NSTextInputClient {
        // SAFETY: the caller knows that the view has these methods.
        unsafe { &*std::ptr::from_ref(self).cast() }
    }
}

impl NSFont {
    /// The same font for Core Text: the two are one object.
    pub fn into_ct(this: Retained<NSFont>) -> Retained<CTFont> {
        // SAFETY: NSFont and CTFont are toll-free bridged, so either pair of functions counts
        // the references.
        unsafe { this.cast() }
    }
}

/// The words a screen reader says for a role, in the user's language.
pub fn role_description(role: &NSString, subrole: Option<&NSString>) -> Option<Retained<NSString>> {
    let subrole = subrole.map_or(std::ptr::null(), std::ptr::from_ref);
    // SAFETY: the strings are live. The answer is autoreleased.
    unsafe { Retained::from_autoreleased(NSAccessibilityRoleDescription(role, subrole)) }
}

/// `element`, or the nearest of its ancestors that a screen reader does not skip.
pub fn unignored_ancestor(element: &Object) -> Option<Retained<Object>> {
    // SAFETY: the element is live. The answer is autoreleased.
    unsafe { Retained::from_autoreleased(NSAccessibilityUnignoredAncestor(element)) }
}

/// Tells the system that something changed in `element`.
pub fn post_notification(element: &Object, name: &NSString) {
    // SAFETY: both are live.
    unsafe { NSAccessibilityPostNotification(element, name) };
}

/// Has the screen reader say `words`, for the window or the application `element`.
pub fn announce(element: &Object, words: &NSString) {
    let info = NSDictionary::of_one(words, change::words());
    // SAFETY: all three are live, and the words under this key are a text, as the system wants.
    unsafe { NSAccessibilityPostNotificationWithUserInfo(element, change::announcement(), &*info) };
}
