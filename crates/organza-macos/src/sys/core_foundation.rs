//! Core Foundation: the strings, dictionaries and numbers that Core Text takes.
//! A function with Create or Copy in its name gives a reference to the caller,
//! one with Get does not.

use std::borrow::Cow;
use std::ffi::c_void;
use std::fmt::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{NonNull, null, null_mut};

use super::geometry::CGFloat;
use super::rc::{Counted, Retained};

/// `CFIndex`: a count or a place.
pub type CFIndex = isize;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CFRange {
    pub location: CFIndex,
    pub length: CFIndex,
}

/// A table of functions that a collection keeps its values with. Only its address is used.
#[repr(C)]
struct CallBacks([u8; 0]);

/// Any object of Core Foundation. The type behind every reference here: the
/// framework owns the bytes, so Rust knows none of them.
#[repr(C)]
pub struct CFType(super::runtime::Object);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C-unwind" {
    static kCFTypeDictionaryKeyCallBacks: CallBacks;
    static kCFTypeDictionaryValueCallBacks: CallBacks;
    static kCFTypeSetCallBacks: CallBacks;
    static kCFTypeArrayCallBacks: CallBacks;
    static kCFAllocatorNull: *const c_void;
    static kCFBooleanTrue: &'static CFBoolean;
    static kCFBooleanFalse: &'static CFBoolean;

    fn CFRetain(object: *const CFType) -> *const CFType;
    fn CFRelease(object: *const CFType);
    fn CFEqual(a: *const CFType, b: *const CFType) -> u8;
    fn CFGetTypeID(object: *const CFType) -> usize;

    fn CFStringCreateWithBytes(
        allocator: *const c_void,
        bytes: *const u8,
        length: CFIndex,
        encoding: u32,
        external: u8,
    ) -> *const CFString;
    fn CFStringCreateMutableWithExternalCharactersNoCopy(
        allocator: *const c_void,
        characters: *mut u16,
        length: CFIndex,
        capacity: CFIndex,
        external_allocator: *const c_void,
    ) -> *const CFString;
    fn CFStringSetExternalCharactersNoCopy(
        string: *const CFString,
        characters: *mut u16,
        length: CFIndex,
        capacity: CFIndex,
    );
    fn CFStringGetLength(string: *const CFString) -> CFIndex;
    fn CFStringGetCharacters(string: *const CFString, range: CFRange, buffer: *mut u16);

    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        count: CFIndex,
        key_callbacks: *const CallBacks,
        value_callbacks: *const CallBacks,
    ) -> *const CFDictionary;
    fn CFDictionaryGetValue(dictionary: *const CFDictionary, key: *const c_void) -> *const c_void;

    fn CFDataCreate(allocator: *const c_void, bytes: *const u8, length: CFIndex) -> *const CFData;
    fn CFDataCreateWithBytesNoCopy(
        allocator: *const c_void,
        bytes: *const u8,
        length: CFIndex,
        deallocator: *const c_void,
    ) -> *const CFData;
    fn CFDataGetLength(data: *const CFData) -> CFIndex;
    fn CFDataGetBytePtr(data: *const CFData) -> *const u8;

    fn CFArrayCreate(
        allocator: *const c_void,
        values: *const *const c_void,
        count: CFIndex,
        callbacks: *const CallBacks,
    ) -> *const CFArray;
    fn CFArrayGetCount(array: *const CFArray) -> CFIndex;
    fn CFArrayGetValueAtIndex(array: *const CFArray, index: CFIndex) -> *const c_void;

    fn CFSetCreate(
        allocator: *const c_void,
        values: *const *const c_void,
        count: CFIndex,
        callbacks: *const CallBacks,
    ) -> *const CFSet;

    fn CFNumberCreate(allocator: *const c_void, kind: CFIndex, value: *const c_void) -> *const CFNumber;
    fn CFNumberGetTypeID() -> usize;
    fn CFNumberGetValue(number: *const CFNumber, kind: CFIndex, value: *mut c_void) -> u8;

    fn CFURLCreateFromFileSystemRepresentation(
        allocator: *const c_void,
        path: *const u8,
        length: CFIndex,
        directory: u8,
    ) -> *const CFURL;

    fn CFAttributedStringCreate(
        allocator: *const c_void,
        string: *const CFString,
        attributes: *const CFDictionary,
    ) -> *const CFAttributedString;
}

/// `kCFStringEncodingUTF8`.
pub(super) const UTF8: u32 = 0x0800_0100;
/// `kCFNumberSInt32Type`.
pub(super) const NUMBER_I32: CFIndex = 3;
/// `kCFNumberCGFloatType`.
pub(super) const NUMBER_CGFLOAT: CFIndex = 16;

/// Declares types of Core Foundation objects, each of which derefs to [`CFType`].
macro_rules! cf_types {
    ($( $(#[$doc:meta])* $name:ident; )*) => { $(
        $(#[$doc])*
        #[repr(C)]
        pub struct $name($crate::sys::core_foundation::CFType);

        impl std::ops::Deref for $name {
            type Target = $crate::sys::core_foundation::CFType;

            fn deref(&self) -> &$crate::sys::core_foundation::CFType {
                &self.0
            }
        }

        // SAFETY: `CFRetain` and `CFRelease` take every object of Core Foundation.
        unsafe impl $crate::sys::rc::Counted for $name {
            unsafe fn retain(this: std::ptr::NonNull<Self>) {
                // SAFETY: the caller has a live object.
                unsafe { $crate::sys::rc::Counted::retain(this.cast::<$crate::sys::core_foundation::CFType>()) };
            }

            unsafe fn release(this: std::ptr::NonNull<Self>) {
                // SAFETY: the caller gives up a reference it owns.
                unsafe { $crate::sys::rc::Counted::release(this.cast::<$crate::sys::core_foundation::CFType>()) };
            }
        }
    )* };
}
pub(crate) use cf_types;

// SAFETY: the two functions are Core Foundation's own pair.
unsafe impl Counted for CFType {
    unsafe fn retain(this: NonNull<Self>) {
        // SAFETY: the caller has a live object.
        unsafe { CFRetain(this.as_ptr()) };
    }

    unsafe fn release(this: NonNull<Self>) {
        // SAFETY: the caller gives up a reference it owns.
        unsafe { CFRelease(this.as_ptr()) };
    }
}

cf_types! {
    /// Text. It prints and compares as its characters, and is an NSString too.
    CFString;
    /// Values by key.
    CFDictionary;
    /// Values in order.
    CFArray;
    /// Values that differ, in no order.
    CFSet;
    /// Bytes.
    CFData;
    /// A number as an object.
    CFNumber;
    /// A yes or a no as an object.
    CFBoolean;
    /// The address of a file or of something else.
    CFURL;
    /// Text with attributes.
    CFAttributedString;
}

/// Gives each constant string of a framework as a function, and the list of them
/// for the test that compares each with its text.
macro_rules! strings {
    (const $list:ident; $( $(#[$doc:meta])* $name:ident = $constant:ident; )*) => {
        #[cfg(test)]
        pub(crate) const $list: &[(&str, fn() -> &'static CFString)] = &[$( (stringify!($name), $name) ),*];
        $(
        $(#[$doc])*
        pub fn $name() -> &'static CFString {
            // SAFETY: the framework sets this constant before any code of the program runs.
            unsafe { $constant }
        }
        )*
    };
}
pub(crate) use strings;

impl PartialEq for CFType {
    fn eq(&self, other: &CFType) -> bool {
        // SAFETY: both objects are live.
        unsafe { CFEqual(self, other) != 0 }
    }
}

impl CFString {
    /// A string with the characters of `text`.
    pub fn from_text(text: &str) -> Retained<CFString> {
        // SAFETY: the pointer and the length are those of `text`, which the string
        // copies. The answer is owned.
        let string = unsafe {
            Retained::from_owned(CFStringCreateWithBytes(null(), text.as_ptr(), text.len() as CFIndex, UTF8, 0))
        };
        string.expect("a str is UTF-8")
    }

    /// An empty mutable string that reads its characters where its owner keeps
    /// them, set by [`CFString::read_from`]. It never frees them.
    pub fn external() -> Retained<CFString> {
        // SAFETY: no characters and no room: the string reads nothing until it is given some. The null allocator
        // frees nothing. The answer is owned.
        let string = unsafe {
            Retained::from_owned(CFStringCreateMutableWithExternalCharactersNoCopy(
                null(),
                null_mut(),
                0,
                0,
                kCFAllocatorNull,
            ))
        };
        string.expect("no memory for a string")
    }

    /// Makes the string read its characters from `units`, in place of those it read before.
    ///
    /// # Safety
    ///
    /// The string was made by [`CFString::external`]. `units` stays where it is and nothing changes it for as long
    /// as the string may read it: until the next call, or until the string is gone.
    pub unsafe fn read_from(&self, units: &mut [u16]) {
        // SAFETY: the string is mutable and reads external characters. The slice has its length, which is also the
        // room the string may use, and the caller keeps it.
        unsafe {
            let length = units.len() as CFIndex;
            CFStringSetExternalCharactersNoCopy(self, units.as_mut_ptr(), length, length);
        }
    }

    /// The number of UTF-16 units.
    fn len(&self) -> usize {
        // SAFETY: the string is live.
        unsafe { CFStringGetLength(self) as usize }
    }
}

impl PartialEq for CFString {
    fn eq(&self, other: &CFString) -> bool {
        self.0 == other.0
    }
}

impl fmt::Display for CFString {
    /// Writes the text. A half of a UTF-16 pair with no other half is written as
    /// the replacement character. Nothing is allocated: the units come through a
    /// small buffer.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let length = self.len();
        let mut at = 0;
        let mut units = std::iter::from_fn(|| {
            let mut buffer = [0u16; 64];
            let count = (length - at).min(buffer.len());
            if count == 0 {
                return None;
            }
            let range = CFRange { location: at as CFIndex, length: count as CFIndex };
            // SAFETY: the range is inside the string, and the buffer has room for it.
            unsafe { CFStringGetCharacters(self, range, buffer.as_mut_ptr()) };
            at += count;
            Some(buffer.into_iter().take(count))
        })
        .flatten();
        char::decode_utf16(&mut units).try_for_each(|c| f.write_char(c.unwrap_or(char::REPLACEMENT_CHARACTER)))
    }
}

impl fmt::Debug for CFString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.to_string())
    }
}

impl CFDictionary {
    /// A dictionary of one pair, which it retains.
    pub fn pair(key: &CFType, value: &CFType) -> Retained<CFDictionary> {
        CFDictionary::pairs([(key, value)])
    }

    /// A dictionary of these pairs, which it retains. The keys differ.
    pub fn pairs<const N: usize>(pairs: [(&CFType, &CFType); N]) -> Retained<CFDictionary> {
        let keys = pairs.map(|(key, _)| std::ptr::from_ref(key).cast::<c_void>());
        let values = pairs.map(|(_, value)| std::ptr::from_ref(value).cast::<c_void>());
        // SAFETY: there are `N` keys and `N` values, and the tables are those that retain
        // objects of Core Foundation. The answer is owned.
        let dictionary = unsafe {
            Retained::from_owned(CFDictionaryCreate(
                null(),
                keys.as_ptr(),
                values.as_ptr(),
                N as CFIndex,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            ))
        };
        dictionary.expect("no memory for a dictionary")
    }

    /// The value of `key`.
    ///
    /// # Safety
    ///
    /// The values of the dictionary are objects of Core Foundation.
    pub unsafe fn get(&self, key: &CFString) -> Option<&CFType> {
        // SAFETY: the dictionary keeps the value as long as it lives, and nothing changes it.
        unsafe { CFDictionaryGetValue(self, std::ptr::from_ref(key).cast()).cast::<CFType>().as_ref() }
    }
}

impl CFSet {
    /// A set of this value, which it retains.
    pub fn of(value: &CFType) -> Retained<CFSet> {
        let value = std::ptr::from_ref(value).cast::<c_void>();
        // SAFETY: there is one value, and the table is the one that retains objects of Core Foundation. The answer is
        // owned.
        let set = unsafe { Retained::from_owned(CFSetCreate(null(), &value, 1, &raw const kCFTypeSetCallBacks)) };
        set.expect("no memory for a set")
    }
}

impl CFArray {
    /// An array of these values, which it retains.
    pub fn of<'a>(values: impl IntoIterator<Item = &'a CFType>) -> Retained<CFArray> {
        let values: Vec<*const c_void> = values.into_iter().map(|value| std::ptr::from_ref(value).cast()).collect();
        // SAFETY: there are as many values as said, and the table is the one that retains objects of Core
        // Foundation. The answer is owned.
        let array = unsafe {
            Retained::from_owned(CFArrayCreate(
                null(),
                values.as_ptr(),
                values.len() as CFIndex,
                &raw const kCFTypeArrayCallBacks,
            ))
        };
        array.expect("no memory for an array")
    }

    /// The number of values.
    pub fn len(&self) -> usize {
        // SAFETY: the array is live.
        unsafe { CFArrayGetCount(self) as usize }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The value at `index`.
    ///
    /// # Safety
    ///
    /// The values of the array are `T`s.
    pub unsafe fn get<T: Counted>(&self, index: usize) -> &T {
        assert!(index < self.len(), "value {index} of an array of {}", self.len());
        // SAFETY: the index is inside the array, which keeps its values as long as it lives.
        unsafe { &*CFArrayGetValueAtIndex(self, index as CFIndex).cast::<T>() }
    }

    /// The value at `index` as the number it is, for an array that holds plain
    /// numbers in place of objects, such as the tags of a font's tables.
    pub fn number_at(&self, index: usize) -> usize {
        assert!(index < self.len(), "value {index} of an array of {}", self.len());
        // SAFETY: the index is inside the array. The value is only read as a number.
        unsafe { CFArrayGetValueAtIndex(self, index as CFIndex) as usize }
    }
}

impl CFData {
    /// A copy of `bytes`.
    pub fn from_slice(bytes: &[u8]) -> Retained<CFData> {
        // SAFETY: the pointer and the length are those of `bytes`, which the data copies. The answer is owned.
        unsafe { Retained::from_owned(CFDataCreate(null(), bytes.as_ptr(), bytes.len() as CFIndex)) }
            .expect("no memory for data")
    }

    /// Data with these bytes. Those that the program holds for good are read where they are.
    pub fn of(bytes: Cow<'static, [u8]>) -> Retained<CFData> {
        let bytes = match bytes {
            Cow::Borrowed(bytes) => bytes,
            Cow::Owned(bytes) => return CFData::from_slice(&bytes),
        };
        let (at, length) = (bytes.as_ptr(), bytes.len() as CFIndex);
        // SAFETY: the bytes live as long as the program, and the null allocator frees nothing. The answer is owned.
        unsafe { Retained::from_owned(CFDataCreateWithBytesNoCopy(null(), at, length, kCFAllocatorNull)) }
            .expect("no memory for the bytes")
    }

    /// The bytes, which live as long as the data. A `CFData` that is not mutable
    /// never changes them.
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: the data is live.
        let length = unsafe { CFDataGetLength(self) } as usize;
        if length == 0 {
            return &[];
        }
        // SAFETY: the pointer is to `length` bytes that the data owns as long as it
        // lives. Only a mutable data changes them, and this crate makes none.
        unsafe { std::slice::from_raw_parts(CFDataGetBytePtr(self), length) }
    }
}

impl CFType {
    /// The number this is, if it is one.
    pub fn as_number(&self) -> Option<CGFloat> {
        // SAFETY: both functions only read. The object is a number before it is read as
        // one, and `value` is of the type that the code names.
        unsafe {
            if CFGetTypeID(self) != CFNumberGetTypeID() {
                return None;
            }
            let mut value: CGFloat = 0.;
            let number = std::ptr::from_ref(self).cast::<CFNumber>();
            let exact = CFNumberGetValue(number, NUMBER_CGFLOAT, (&raw mut value).cast());
            (exact != 0).then_some(value)
        }
    }
}

impl CFNumber {
    /// The number `value`.
    pub fn from_i32(value: i32) -> Retained<CFNumber> {
        // SAFETY: `value` is of the type that the code names, and is copied. The answer is owned.
        unsafe { Retained::from_owned(CFNumberCreate(null(), NUMBER_I32, (&raw const value).cast())) }
            .expect("no memory for a number")
    }
}

impl CFBoolean {
    /// The object of `value`: there are two.
    pub fn of(value: bool) -> &'static CFBoolean {
        // SAFETY: Core Foundation sets both constants before any code of the program runs.
        unsafe { if value { kCFBooleanTrue } else { kCFBooleanFalse } }
    }
}

impl CFURL {
    /// The address of the file at `path`. `None` for an empty path.
    pub fn of_file(path: &Path) -> Option<Retained<CFURL>> {
        let path = path.as_os_str().as_bytes();
        // SAFETY: the pointer and the length are those of `path`, which is copied. The answer is owned, or null.
        unsafe {
            Retained::from_owned(CFURLCreateFromFileSystemRepresentation(
                null(),
                path.as_ptr(),
                path.len() as CFIndex,
                0,
            ))
        }
    }
}

impl CFAttributedString {
    /// `string` with `attributes` on all of it.
    pub fn new(string: &CFString, attributes: &CFDictionary) -> Retained<CFAttributedString> {
        // SAFETY: both are live. The answer is owned.
        unsafe { Retained::from_owned(CFAttributedStringCreate(null(), string, attributes)) }
            .expect("no memory for an attributed string")
    }
}
