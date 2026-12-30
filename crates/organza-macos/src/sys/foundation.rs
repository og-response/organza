//! Foundation: strings, arrays, data, errors, URLs, timers and the run loop.

use std::ffi::{CStr, c_void};
use std::fmt;

use super::core_foundation::{CFAttributedString, CFString};
use super::geometry::NSRange;
use super::messages;
use super::rc::Retained;
use super::runtime::{Class, Object, ObjectType, Sel, object_types};

#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {
    static NSRunLoopCommonModes: &'static NSString;
}

/// The run loop modes that a timer or a display link runs in while a menu is
/// open or a window is resized too.
pub fn run_loop_common_modes() -> &'static NSString {
    // SAFETY: Foundation sets this constant before any code of the program runs.
    unsafe { NSRunLoopCommonModes }
}

/// `NSZone`, which only the runtime looks into. A method that takes one ignores it.
#[repr(C)]
pub struct NSZone([u8; 0]);

super::message::plain! { *mut NSZone = "^{_NSZone=}" }

/// `NSUTF8StringEncoding`.
pub(super) const UTF8: usize = 4;

object_types! {
    /// The root of every class here.
    class NSObject: Object = "OBJC_CLASS_$_NSObject";
    /// Text. It prints and compares as its characters.
    class NSString: NSObject = "OBJC_CLASS_$_NSString";
    /// Text with attributes.
    class NSAttributedString: NSObject = "OBJC_CLASS_$_NSAttributedString";
    /// Objects in order.
    class NSArray: NSObject = "OBJC_CLASS_$_NSArray";
    /// Objects by key.
    class NSDictionary: NSObject = "OBJC_CLASS_$_NSDictionary";
    /// Bytes.
    class NSData: NSObject = "OBJC_CLASS_$_NSData";
    /// A number as an object.
    class NSNumber: NSObject = "OBJC_CLASS_$_NSNumber";
    /// Why something failed.
    class NSError: NSObject = "OBJC_CLASS_$_NSError";
    /// A folder of the program's files, such as an app.
    class NSBundle: NSObject = "OBJC_CLASS_$_NSBundle";
    /// The address of a file or a page.
    class NSURL: NSObject = "OBJC_CLASS_$_NSURL";
    /// What AppKit posts to those who asked.
    class NSNotification: NSObject = "OBJC_CLASS_$_NSNotification";
    /// Hands notifications to those who asked for them.
    class NSNotificationCenter: NSObject = "OBJC_CLASS_$_NSNotificationCenter";
    /// The loop that waits for events and timers.
    class NSRunLoop: NSObject = "OBJC_CLASS_$_NSRunLoop";
    /// Calls a method after a time.
    class NSTimer: NSObject = "OBJC_CLASS_$_NSTimer";
}

messages! {
    const FOUNDATION;

    impl Object {
        /// Whether the object is of `class` or a subclass of it.
        call is_kind_of(class: &Class) -> bool = "isKindOfClass:";
    }

    impl NSObject {
        /// An object with nothing in it.
        init new() -> Retained<NSObject> = "init";
    }

    impl NSString {
        /// The empty string.
        init new() -> Retained<NSString> = "init";
        /// A string of `length` bytes of text.
        ///
        /// # Safety
        ///
        /// `bytes` points to `length` bytes.
        unsafe_init with_bytes(bytes: *const c_void, length: usize, encoding: usize) -> Option<Retained<NSString>>
            = "initWithBytes:length:encoding:";
        /// Whether the characters are the same.
        call is_equal(other: &NSString) -> bool = "isEqualToString:";
        /// The range of the whole character, as a reader sees one, that holds
        /// the UTF-16 unit at `index`. An index past the end is an exception.
        call composed_character_at(index: usize) -> NSRange = "rangeOfComposedCharacterSequenceAtIndex:";
    }

    impl NSAttributedString {
        /// The text without its attributes.
        call string() -> Retained<NSString> = "string";
    }

    impl NSArray {
        /// An array of no objects.
        init new() -> Retained<NSArray> = "init";
        /// An array of `count` objects, which it retains.
        ///
        /// # Safety
        ///
        /// `objects` points to `count` live objects.
        unsafe_init with_objects(objects: *const *const Object, count: usize) -> Retained<NSArray>
            = "initWithObjects:count:";
        /// The number of objects.
        call len() -> usize = "count";
        /// The object at `index`. An index past the end is an exception.
        call object_at(index: usize) -> Retained<Object> = "objectAtIndex:";
    }

    impl NSDictionary {
        /// A dictionary of nothing.
        init new() -> Retained<NSDictionary> = "init";
        /// A dictionary of `object` by `key`.
        class_call of_one(object: &Object, key: &Object) -> Retained<NSDictionary> = "dictionaryWithObject:forKey:";
    }

    impl NSData {
        /// A copy of `length` bytes.
        ///
        /// # Safety
        ///
        /// `bytes` points to `length` bytes.
        unsafe_init copy_of(bytes: *const c_void, length: usize) -> Retained<NSData> = "initWithBytes:length:";
        /// The number of bytes.
        call length() -> usize = "length";
        /// Copies `length` bytes into `buffer`.
        ///
        /// # Safety
        ///
        /// `buffer` has room for `length` bytes.
        unsafe_call copy_into(buffer: *mut c_void, length: usize) = "getBytes:length:";
    }

    impl NSNumber {
        /// The number as an object.
        class_call with_f32(value: f32) -> Retained<NSNumber> = "numberWithFloat:";
        /// The object's number.
        call f32_value() -> f32 = "floatValue";
    }

    impl NSError {
        /// The reason, in the user's language.
        call localized_description() -> Retained<NSString> = "localizedDescription";
        /// Its number among the errors of its kind.
        call code() -> isize = "code";
    }

    impl NSBundle {
        /// The bundle of this program, or the folder that it is in when it has none.
        class_call main() -> Retained<NSBundle> = "mainBundle";
        /// Where it is.
        call path() -> Retained<NSString> = "bundlePath";
        /// Its name for the system, such as `org.example.mail`.
        call identifier() -> Option<Retained<NSString>> = "bundleIdentifier";
    }

    impl NSURL {
        /// The address of the file at `path`, whose letters stay as they are written.
        class_call of_file(path: &CStr, folder: bool, base: Option<&NSURL>) -> Retained<NSURL>
            = "fileURLWithFileSystemRepresentation:isDirectory:relativeToURL:";
        /// Whether the URL is the address of a file.
        call is_file() -> bool = "isFileURL";
        /// The path, for the URL of a file.
        call path() -> Option<Retained<NSString>> = "path";
    }

    impl NSNotificationCenter {
        /// Sends `selector` to `observer` for each notification `name`, of any
        /// object for `None`.
        ///
        /// # Safety
        ///
        /// `selector` is a method of `observer` that takes one object and answers nothing.
        unsafe_call add_observer(observer: &Object, selector: Sel, name: Option<&NSString>, object: Option<&Object>)
            = "addObserver:selector:name:object:";
        /// The center that the frameworks of this process post to.
        class_call shared() -> Retained<NSNotificationCenter> = "defaultCenter";
        /// Sends nothing to `observer` any more.
        call remove_observer(observer: &Object) = "removeObserver:";
    }

    impl NSRunLoop {
        /// The run loop of the main thread.
        class_call main() -> Retained<NSRunLoop> = "mainRunLoop";
        /// Lets `timer` fire in `mode`.
        call add_timer(timer: &NSTimer, mode: &NSString) = "addTimer:forMode:";
    }

    impl NSTimer {
        /// A timer that sends `selector` to `target`, which it retains, after
        /// `seconds`. It fires once it is in a run loop.
        ///
        /// # Safety
        ///
        /// `selector` is a method of `target` that takes one object and answers nothing.
        unsafe_class_call after(seconds: f64, target: &Object, selector: Sel, info: Option<&Object>, repeats: bool)
            -> Retained<NSTimer> = "timerWithTimeInterval:target:selector:userInfo:repeats:";
        /// Stops the timer and lets go of its target.
        call invalidate() = "invalidate";
        /// Whether it is still to fire.
        call is_valid() -> bool = "isValid";
    }
}

impl NSString {
    /// A string with the characters of `text`.
    pub fn from_text(text: &str) -> Retained<NSString> {
        // SAFETY: the pointer and the length are those of `text`, which the string copies.
        let string = unsafe { NSString::with_bytes(text.as_ptr().cast(), text.len(), UTF8) };
        string.expect("a str is UTF-8")
    }

    /// The same string for Core Foundation: the two are one object.
    pub fn as_cf(&self) -> &CFString {
        // SAFETY: NSString and CFString are toll-free bridged.
        unsafe { &*std::ptr::from_ref(self).cast() }
    }
}

impl NSAttributedString {
    /// The same string for Core Foundation: the two are one object.
    pub fn as_cf(&self) -> &CFAttributedString {
        // SAFETY: NSAttributedString and CFAttributedString are toll-free bridged.
        unsafe { &*std::ptr::from_ref(self).cast() }
    }
}

impl CFString {
    /// The same string for Foundation: the two are one object.
    pub fn as_ns(&self) -> &NSString {
        // SAFETY: CFString and NSString are toll-free bridged.
        unsafe { &*std::ptr::from_ref(self).cast() }
    }
}

impl fmt::Display for NSString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_cf().fmt(f)
    }
}

impl fmt::Debug for NSString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_cf().fmt(f)
    }
}

impl PartialEq for NSString {
    fn eq(&self, other: &NSString) -> bool {
        self.is_equal(other)
    }
}

impl NSArray {
    /// An array of `objects`, which it retains.
    pub fn from_slice<T: ObjectType>(objects: &[&T]) -> Retained<NSArray> {
        // SAFETY: a reference to an object is a pointer to it, and the slice holds its length of them.
        unsafe { NSArray::with_objects(objects.as_ptr().cast(), objects.len()) }
    }

    /// An array of `objects`, which it retains.
    pub fn from_retained<T: ObjectType>(objects: &[Retained<T>]) -> Retained<NSArray> {
        // SAFETY: a `Retained` is a pointer to its object, and the slice holds its length of them.
        unsafe { NSArray::with_objects(objects.as_ptr().cast(), objects.len()) }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The objects, in order.
    pub fn iter(&self) -> impl Iterator<Item = Retained<Object>> + '_ {
        (0..self.len()).map(|index| self.object_at(index))
    }
}

impl NSData {
    /// Data with a copy of `bytes`.
    pub fn from_slice(bytes: &[u8]) -> Retained<NSData> {
        // SAFETY: the pointer and the length are those of `bytes`, which the data copies.
        unsafe { NSData::copy_of(bytes.as_ptr().cast(), bytes.len()) }
    }

    /// A copy of the bytes.
    pub fn to_vec(&self) -> Vec<u8> {
        let mut bytes = vec![0; self.length()];
        // SAFETY: the buffer has the length that is copied.
        unsafe { self.copy_into(bytes.as_mut_ptr().cast(), bytes.len()) };
        bytes
    }
}
