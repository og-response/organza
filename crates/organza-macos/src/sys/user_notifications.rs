//! UserNotifications: the messages of programs that the system shows. The framework is loaded at the first one, as most
//! programs send none and would start later for it.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::OnceLock;

use super::block::Block;
use super::foundation::{NSArray, NSError, NSObject, NSString};
use super::messages;
use super::rc::Retained;
use super::runtime::{Bool, Object, object_types};

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
}

const FRAMEWORK: &CStr = c"/System/Library/Frameworks/UserNotifications.framework/UserNotifications";

/// Loads the framework. Nothing else here may be used before. Whether it is there.
pub fn load() -> bool {
    const LAZY: c_int = 1;
    static LOADED: OnceLock<bool> = OnceLock::new();
    // SAFETY: the path ends in NUL and is that of a framework of the system, which stays loaded.
    *LOADED.get_or_init(|| !unsafe { dlopen(FRAMEWORK.as_ptr(), LAZY) }.is_null())
}

object_types! {
    /// Where a program gives its notifications.
    newer class UNUserNotificationCenter: NSObject = c"UNUserNotificationCenter";
    /// What a notification says.
    newer class UNNotificationContent: NSObject = c"UNNotificationContent";
    /// The same, while it is written.
    newer class UNMutableNotificationContent: UNNotificationContent = c"UNMutableNotificationContent";
    /// A notification to show, with its name.
    newer class UNNotificationRequest: NSObject = c"UNNotificationRequest";
    /// A notification that was shown.
    newer class UNNotification: NSObject = c"UNNotification";
    /// What the user did with one.
    newer class UNNotificationResponse: NSObject = c"UNNotificationResponse";
}

/// `UNAuthorizationOptions`: what the user is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct UNAuthorizationOptions(pub usize);

impl UNAuthorizationOptions {
    pub const ALERT: UNAuthorizationOptions = UNAuthorizationOptions(1 << 2);
    /// Shows them in the list alone, and does not ask the user.
    pub const PROVISIONAL: UNAuthorizationOptions = UNAuthorizationOptions(1 << 6);
}

/// `UNNotificationPresentationOptions`: how a notification of the program in front shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct UNNotificationPresentationOptions(pub usize);

impl UNNotificationPresentationOptions {
    /// In the list, and as a banner.
    pub const LIST_AND_BANNER: UNNotificationPresentationOptions = UNNotificationPresentationOptions(1 << 3 | 1 << 4);
}

super::message::plain! {
    UNAuthorizationOptions = usize::CODE,
    UNNotificationPresentationOptions = usize::CODE,
}

messages! {
    const USER_NOTIFICATIONS;

    impl UNUserNotificationCenter {
        /// The center of this program. An exception for one that is in no app bundle.
        class_call current() -> Retained<UNUserNotificationCenter> = "currentNotificationCenter";
        /// Who hears of clicks. The center does not keep it.
        ///
        /// # Safety
        ///
        /// The object has the methods of `UNUserNotificationCenterDelegate` with their types.
        unsafe_call set_delegate(delegate: Option<&Object>) = "setDelegate:";
        /// Asks the user, unless they answered before, and calls `then` on any thread.
        call ask(options: UNAuthorizationOptions, then: &Block<(Bool, *const Object)>)
            = "requestAuthorizationWithOptions:completionHandler:";
        /// Shows `request`, in the place of one with the same name, and calls `then` on any thread, with an error or nil.
        call add(request: &UNNotificationRequest, then: Option<&Block<*const Object>>)
            = "addNotificationRequest:withCompletionHandler:";
        /// Calls `with` on any thread with an array of the notifications in the list.
        call list(with: &Block<*const Object>) = "getDeliveredNotificationsWithCompletionHandler:";
        /// Takes the notifications with these names out of the list.
        call take_away(names: &NSArray) = "removeDeliveredNotificationsWithIdentifiers:";
    }

    impl UNNotificationContent {
        /// The title.
        call title() -> Retained<NSString> = "title";
        /// The text under it.
        call body() -> Retained<NSString> = "body";
    }

    impl UNMutableNotificationContent {
        /// One that says nothing.
        init new() -> Retained<UNMutableNotificationContent> = "init";
        /// Sets the title.
        call set_title(title: &NSString) = "setTitle:";
        /// Sets the text under it.
        call set_body(text: &NSString) = "setBody:";
    }

    impl UNNotificationRequest {
        /// A request with this name, which is shown at once when it has no trigger.
        class_call named(name: &NSString, content: &UNNotificationContent, trigger: Option<&Object>)
            -> Retained<UNNotificationRequest> = "requestWithIdentifier:content:trigger:";
        /// The name.
        call name() -> Retained<NSString> = "identifier";
        /// What it says.
        call content() -> Retained<UNNotificationContent> = "content";
    }

    impl UNNotification {
        /// What was asked for.
        call request() -> Retained<UNNotificationRequest> = "request";
    }

    impl UNNotificationResponse {
        /// The notification that the user clicked.
        call notification() -> Retained<UNNotification> = "notification";
    }
}

/// The number of an error that says that the user lets this program show none: `UNErrorCodeNotificationsNotAllowed`.
pub const NOT_ALLOWED: isize = 1;

/// The error behind the pointer that a block got.
///
/// # Safety
///
/// It is nil or a live `NSError` for as long as the block runs.
pub unsafe fn error<'a>(error: *const Object) -> Option<&'a NSError> {
    // SAFETY: the caller's promise.
    unsafe { error.cast::<NSError>().as_ref() }
}
