//! Messages: what goes to a method and what comes back, and the macro that
//! declares each message once. A message is one call through `objc_msgSend`
//! with the method's own signature. Nothing is allocated for it.

use std::ffi::{CStr, c_char, c_void};

use super::rc::Retained;
use super::runtime::{Bool, Class, ClassType, Object, ObjectType, Owner, Sel};

#[link(name = "objc", kind = "dylib")]
unsafe extern "C-unwind" {
    fn objc_msgSend();
    fn objc_msgSendSuper();
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret();
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSendSuper_stret();
}

/// An entry of the runtime, before it is cast to the signature of a method.
pub type Entry = unsafe extern "C-unwind" fn();

/// The entry that sends a message whose answer is an `R`. On x86_64 a struct of
/// more than 16 bytes comes back in memory that the caller makes room for, and
/// the runtime has an entry of its own for that. On arm64 one entry does for all.
#[inline(always)]
pub const fn entry<R: Encode>() -> Entry {
    #[cfg(target_arch = "x86_64")]
    if size_of::<R>() > 16 {
        return objc_msgSend_stret;
    }
    objc_msgSend
}

/// The entry that sends a message to the superclass's method, whose answer is an
/// `R`. See [`entry`].
#[inline(always)]
pub const fn super_entry<R: Encode>() -> Entry {
    #[cfg(target_arch = "x86_64")]
    if size_of::<R>() > 16 {
        return objc_msgSendSuper_stret;
    }
    objc_msgSendSuper
}

/// `struct objc_super`: an object, and the class whose method it is to run.
#[repr(C)]
pub struct Super {
    pub receiver: *const Object,
    pub class: *const Class,
}

/// A value as the C side has it, in a register or on the stack.
///
/// # Safety
///
/// The type has the layout of the C type that `CODE` names, as `@encode` gives it.
pub unsafe trait Encode: Copy {
    const CODE: &'static str;
}

/// A type that goes to a method as one argument.
///
/// # Safety
///
/// `raw` is a valid argument for as long as `self` is.
pub unsafe trait Argument {
    type Raw: Encode;
    fn raw(self) -> Self::Raw;
}

/// A type that a method's answer is read as.
///
/// # Safety
///
/// `take` keeps the runtime's ownership rules.
pub unsafe trait Reply {
    type Raw: Encode;

    /// # Safety
    ///
    /// `raw` is the answer of a method that was declared with this type.
    /// `owned` says that the answer comes with a reference for the caller.
    unsafe fn take(raw: Self::Raw, owned: bool) -> Self;
}

// SAFETY: `unichar` is an unsigned short, and a C array of them is a pointer to the first.
#[cfg(test)]
unsafe impl Encode for *const u16 {
    const CODE: &'static str = "^S";
}

// SAFETY: the pointer is the argument itself. Its method says what it points to.
#[cfg(test)]
unsafe impl Argument for *const u16 {
    type Raw = *const u16;
    fn raw(self) -> *const u16 {
        self
    }
}

// SAFETY: a C string is a pointer to its first character.
unsafe impl Encode for *const c_char {
    const CODE: &'static str = "*";
}

// SAFETY: the text has a 0 at its end and lives as long as the reference.
unsafe impl Argument for &CStr {
    type Raw = *const c_char;
    fn raw(self) -> *const c_char {
        self.as_ptr()
    }
}

/// Declares C values that are the same in Rust: they go to a method, come back
/// from one, and pass through a method Organza defines, as they are.
macro_rules! plain {
    ($($ty:ty = $code:expr),* $(,)?) => { $(
        // SAFETY: the type is the C type of that code.
        unsafe impl $crate::sys::message::Encode for $ty {
            const CODE: &'static str = $code;
        }
        // SAFETY: the value is its own argument.
        unsafe impl $crate::sys::message::Argument for $ty {
            type Raw = $ty;
            #[inline(always)]
            fn raw(self) -> $ty { self }
        }
        // SAFETY: the value owns nothing.
        unsafe impl $crate::sys::message::Reply for $ty {
            type Raw = $ty;
            #[inline(always)]
            unsafe fn take(raw: $ty, _owned: bool) -> $ty { raw }
        }
        // SAFETY: the value is as the caller gave it.
        unsafe impl $crate::sys::subclass::Received for $ty {
            type Raw = $ty;
            #[inline(always)]
            unsafe fn receive(raw: $ty) -> $ty { raw }
        }
        impl $crate::sys::subclass::Answer for $ty {
            type Raw = $ty;
            #[inline(always)]
            fn answer(self) -> $ty { self }
        }
    )* };
}
pub(crate) use plain;

plain! {
    () = "v",
    isize = "q",
    u16 = "S",
    usize = "Q",
    f32 = "f",
    f64 = "d",
    Sel = ":",
    *const c_void = "^v",
    *mut c_void = "^v",
}

// SAFETY: an optional selector is a pointer that may be null, as `SEL` is.
unsafe impl Encode for Option<Sel> {
    const CODE: &'static str = Sel::CODE;
}

// SAFETY: as above.
unsafe impl Argument for Option<Sel> {
    type Raw = Option<Sel>;
    fn raw(self) -> Option<Sel> {
        self
    }
}

// SAFETY: as above.
unsafe impl Reply for Option<Sel> {
    type Raw = Option<Sel>;
    unsafe fn take(raw: Option<Sel>, _owned: bool) -> Option<Sel> {
        raw
    }
}

// SAFETY: `Bool` is `BOOL`, with the code it has on each processor.
unsafe impl Encode for Bool {
    const CODE: &'static str = if cfg!(target_arch = "x86_64") { "c" } else { "B" };
}

// SAFETY: 0 and 1 are the two values of `BOOL`.
unsafe impl Argument for bool {
    type Raw = Bool;
    #[inline(always)]
    fn raw(self) -> Bool {
        Bool::from(self)
    }
}

// SAFETY: a `BOOL` owns nothing.
unsafe impl Reply for bool {
    type Raw = Bool;
    #[inline(always)]
    unsafe fn take(raw: Bool, _owned: bool) -> bool {
        raw != Bool::from(false)
    }
}

// SAFETY: an object is a pointer.
unsafe impl Encode for *const Object {
    const CODE: &'static str = "@";
}

// SAFETY: a C array of objects is a pointer to the first.
unsafe impl Encode for *const *const Object {
    const CODE: &'static str = "^@";
}

// SAFETY: the pointer is the argument itself. Its methods say what it points to.
unsafe impl Argument for *const *const Object {
    type Raw = *const *const Object;
    fn raw(self) -> *const *const Object {
        self
    }
}

// SAFETY: a class is a pointer.
unsafe impl Encode for *const Class {
    const CODE: &'static str = "#";
}

// SAFETY: the reference keeps the object alive for the call.
unsafe impl<T: ObjectType> Argument for &T {
    type Raw = *const Object;
    #[inline(always)]
    fn raw(self) -> *const Object {
        std::ptr::from_ref(self).cast()
    }
}

// SAFETY: as above, with nil for `None`.
unsafe impl<T: ObjectType> Argument for Option<&T> {
    type Raw = *const Object;
    #[inline(always)]
    fn raw(self) -> *const Object {
        self.map_or(std::ptr::null(), Argument::raw)
    }
}

// SAFETY: a class lives as long as the process.
unsafe impl Argument for &Class {
    type Raw = *const Class;
    fn raw(self) -> *const Class {
        self
    }
}

// SAFETY: an owned answer is taken over, and another one is retained.
unsafe impl<T: ObjectType> Reply for Option<Retained<T>> {
    type Raw = *const Object;
    #[inline(always)]
    unsafe fn take(raw: *const Object, owned: bool) -> Option<Retained<T>> {
        // SAFETY: the method's answer is nil or a `T`, owned or not as the caller says.
        unsafe { if owned { Retained::from_owned(raw.cast()) } else { Retained::from_autoreleased(raw.cast()) } }
    }
}

// SAFETY: as above. The headers mark such an answer as never nil, and nil ends in a panic.
unsafe impl<T: ObjectType> Reply for Retained<T> {
    type Raw = *const Object;
    #[inline(always)]
    unsafe fn take(raw: *const Object, owned: bool) -> Retained<T> {
        // SAFETY: the caller's promise is the same.
        match unsafe { <Option<Retained<T>> as Reply>::take(raw, owned) } {
            Some(object) => object,
            None => nil_answer(),
        }
    }
}

#[cold]
fn nil_answer() -> ! {
    panic!("a method that always answers with an object answered nil")
}

/// The number of arguments a selector takes: its colons.
pub const fn arguments(selector: &str) -> usize {
    let name = selector.as_bytes();
    let (mut at, mut colons) = (0, 0);
    while at < name.len() {
        colons += (name[at] == b':') as usize;
        at += 1;
    }
    colons
}

/// Whether the answer of a method comes with a reference for the caller, which
/// its selector says: the methods of the families alloc, new, copy, mutableCopy
/// and init. A name is in a family when it starts with it, after underscores,
/// and no lower-case letter follows: `newTexture` is, `newline` is not.
pub const fn gives_ownership(selector: &str) -> bool {
    const FAMILIES: [&str; 5] = ["alloc", "new", "copy", "mutableCopy", "init"];
    let name = selector.as_bytes();
    let mut start = 0;
    while start < name.len() && name[start] == b'_' {
        start += 1;
    }
    let mut family = 0;
    while family < FAMILIES.len() {
        let prefix = FAMILIES[family].as_bytes();
        let mut at = 0;
        while at < prefix.len() && start + at < name.len() && name[start + at] == prefix[at] {
            at += 1;
        }
        let follows = if start + at < name.len() { name[start + at] } else { b':' };
        if at == prefix.len() && !follows.is_ascii_lowercase() {
            return true;
        }
        family += 1;
    }
    false
}

/// Who has the method of a message.
#[derive(Clone, Copy, Debug)]
pub enum To {
    /// An object.
    Object,
    /// The class itself.
    Class,
    /// The superclass of a class Organza defines.
    Super,
}

/// One declared message, for the test that asks the runtime about it.
#[derive(Clone, Copy, Debug)]
pub struct Sent {
    pub owner: Owner,
    pub to: To,
    pub selector: &'static str,
    pub reply: &'static str,
    pub arguments: &'static [&'static str],
}

/// The receiver of a message to a class.
pub fn class_receiver<T: ClassType>() -> *const Object {
    T::class().as_object()
}

/// Declares the messages of some types, each once: the Rust function that sends
/// it, and its entry in the list that the tests check against the runtime.
///
/// ```text
/// messages! {
///     const SENT;
///     impl NSWindow {
///         /// The title in the title bar.
///         call title() -> Retained<NSString> = "title";
///     }
/// }
/// ```
///
/// The word before the name says what kind of message it is:
///
/// - `call` goes to an object, and is safe: the types of its arguments are all
///   that the method asks for. `unsafe_call` has a `# Safety` note.
/// - `class_call` goes to the class. `main_class_call` needs the main thread, and
///   `unsafe_class_call` has a `# Safety` note.
/// - `init` makes an instance and sends it an init method. `main_init` needs the
///   main thread, and `unsafe_main_init` and `unsafe_init` have a `# Safety` note.
/// - `super_call` and `super_init` send to the superclass of a class made with
///   [`subclass!`](crate::subclass). A `super_init` takes the state first.
///
/// Whether the answer is owned follows from the selector. The number of
/// arguments must be the number of its colons, or the build stops.
#[doc(hidden)]
#[macro_export]
macro_rules! messages {
    (
        $(#[$list_doc:meta])* const $list:ident;
        $( impl $owner:ident {
            $( $(#[$doc:meta])* $kind:ident $name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)? = $sel:literal; )*
        } )+
    ) => {
        $( impl $owner { $(
            $crate::messages! { @$kind $(#[$doc])* $name($($arg: $ty),*) -> $crate::messages!(@type $($ret)?) = $sel }
        )* } )+

        $(#[$list_doc])*
        #[cfg(test)]
        pub(crate) const $list: &[$crate::sys::message::Sent] = &[ $( $(
            $crate::sys::message::Sent {
                owner: <$owner as $crate::sys::runtime::ObjectType>::OWNER,
                to: $crate::messages!(@to $kind),
                selector: $sel,
                reply: $crate::messages!(@code Reply $crate::messages!(@type $($ret)?)),
                arguments: &[$( $crate::messages!(@code Argument $ty) ),*],
            },
        )* )+ ];
    };

    (@type) => { () };
    (@type $ty:ty) => { $ty };
    (@code $role:ident $ty:ty) => {
        <<$ty as $crate::sys::message::$role>::Raw as $crate::sys::message::Encode>::CODE
    };

    (@to call) => { $crate::sys::message::To::Object };
    (@to unsafe_call) => { $crate::sys::message::To::Object };
    (@to class_call) => { $crate::sys::message::To::Class };
    (@to main_class_call) => { $crate::sys::message::To::Class };
    (@to unsafe_class_call) => { $crate::sys::message::To::Class };
    (@to init) => { $crate::sys::message::To::Object };
    (@to main_init) => { $crate::sys::message::To::Object };
    (@to unsafe_init) => { $crate::sys::message::To::Object };
    (@to unsafe_main_init) => { $crate::sys::message::To::Object };
    (@to super_call) => { $crate::sys::message::To::Super };
    (@to super_init) => { $crate::sys::message::To::Super };

    // The one place that sends: casts the entry to the signature, calls it and reads the answer.
    (@send $entry:ident, $receiver_type:ty, $receiver:expr, $sel:literal, $ret:ty $(, $arg:ident: $ty:ty)*) => {{
        use $crate::sys::message::Reply;
        const {
            let given: &[&str] = &[$(stringify!($arg)),*];
            assert!($crate::sys::message::arguments($sel) == given.len(), "one argument for each colon");
        }
        let entry = std::mem::transmute::<
            $crate::sys::message::Entry,
            unsafe extern "C-unwind" fn($receiver_type, $crate::sys::Sel $(, <$ty as $crate::sys::message::Argument>::Raw)*) -> <$ret as Reply>::Raw,
        >($crate::sys::message::$entry::<<$ret as Reply>::Raw>());
        let selector = $crate::selector!($sel);
        let raw = entry($receiver, selector $(, <$ty as $crate::sys::message::Argument>::raw($arg))*);
        <$ret as Reply>::take(raw, const { $crate::sys::message::gives_ownership($sel) })
    }};

    (@call $(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $sel:literal) => {
        $(#[$doc])*
        #[inline]
        pub fn $name(&self $(, $arg: $ty)*) -> $ret {
            // SAFETY: the receiver is live and has this method, with this signature, which a
            // test asks the runtime about. `call` says that its arguments' types are all it needs.
            unsafe { $crate::messages!(@send entry, *const $crate::sys::Object, std::ptr::from_ref(self).cast(), $sel, $ret $(, $arg: $ty)*) }
        }
    };
    (@unsafe_call $(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $sel:literal) => {
        $(#[$doc])*
        #[inline]
        pub unsafe fn $name(&self $(, $arg: $ty)*) -> $ret {
            // SAFETY: as for `call`, and the caller keeps what the `# Safety` note asks.
            unsafe { $crate::messages!(@send entry, *const $crate::sys::Object, std::ptr::from_ref(self).cast(), $sel, $ret $(, $arg: $ty)*) }
        }
    };
    (@class_call $(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $sel:literal) => {
        $(#[$doc])*
        #[inline]
        pub fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: as for `call`, with the class as the receiver.
            unsafe { $crate::messages!(@send entry, *const $crate::sys::Object, $crate::sys::message::class_receiver::<Self>(), $sel, $ret $(, $arg: $ty)*) }
        }
    };
    (@unsafe_class_call $(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $sel:literal) => {
        $(#[$doc])*
        #[inline]
        pub unsafe fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: as for `class_call`, and the caller keeps what the `# Safety` note asks.
            unsafe { $crate::messages!(@send entry, *const $crate::sys::Object, $crate::sys::message::class_receiver::<Self>(), $sel, $ret $(, $arg: $ty)*) }
        }
    };
    (@main_class_call $(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $sel:literal) => {
        $(#[$doc])*
        #[inline]
        pub fn $name(_mtm: $crate::sys::MainThreadMarker $(, $arg: $ty)*) -> $ret {
            // SAFETY: as for `call`, with the class as the receiver, on the main thread.
            unsafe { $crate::messages!(@send entry, *const $crate::sys::Object, $crate::sys::message::class_receiver::<Self>(), $sel, $ret $(, $arg: $ty)*) }
        }
    };
    (@init $(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $sel:literal) => {
        $(#[$doc])*
        #[inline]
        pub fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: as for `call`, with a new instance that the init method takes over.
            unsafe {
                let new = $crate::sys::runtime::allocate(<Self as $crate::sys::runtime::ClassType>::class());
                $crate::messages!(@send entry, *const $crate::sys::Object, new, $sel, $ret $(, $arg: $ty)*)
            }
        }
    };
    (@main_init $(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $sel:literal) => {
        $(#[$doc])*
        #[inline]
        pub fn $name(_mtm: $crate::sys::MainThreadMarker $(, $arg: $ty)*) -> $ret {
            // SAFETY: as for `init`, on the main thread.
            unsafe {
                let new = $crate::sys::runtime::allocate(<Self as $crate::sys::runtime::ClassType>::class());
                $crate::messages!(@send entry, *const $crate::sys::Object, new, $sel, $ret $(, $arg: $ty)*)
            }
        }
    };
    (@unsafe_init $(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $sel:literal) => {
        $(#[$doc])*
        #[inline]
        pub unsafe fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: as for `init`, and the caller keeps what the `# Safety` note asks.
            unsafe {
                let new = $crate::sys::runtime::allocate(<Self as $crate::sys::runtime::ClassType>::class());
                $crate::messages!(@send entry, *const $crate::sys::Object, new, $sel, $ret $(, $arg: $ty)*)
            }
        }
    };
    (@unsafe_main_init $(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $sel:literal) => {
        $(#[$doc])*
        #[inline]
        pub unsafe fn $name(_mtm: $crate::sys::MainThreadMarker $(, $arg: $ty)*) -> $ret {
            // SAFETY: as for `init`, on the main thread, and the caller keeps what the `# Safety` note asks.
            unsafe {
                let new = $crate::sys::runtime::allocate(<Self as $crate::sys::runtime::ClassType>::class());
                $crate::messages!(@send entry, *const $crate::sys::Object, new, $sel, $ret $(, $arg: $ty)*)
            }
        }
    };
    (@super_call $(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $sel:literal) => {
        $(#[$doc])*
        fn $name(&self $(, $arg: $ty)*) -> $ret {
            let target = $crate::sys::message::Super {
                receiver: std::ptr::from_ref(self).cast(),
                class: <Self as $crate::sys::subclass::Subclass>::superclass(),
            };
            // SAFETY: as for `call`, with the superclass's method.
            unsafe { $crate::messages!(@send super_entry, *const $crate::sys::message::Super, &target, $sel, $ret $(, $arg: $ty)*) }
        }
    };
    (@super_init $(#[$doc:meta])* $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = $sel:literal) => {
        $(#[$doc])*
        fn $name(state: <Self as $crate::sys::subclass::Subclass>::State $(, $arg: $ty)*) -> $ret {
            let target = $crate::sys::message::Super {
                receiver: $crate::sys::subclass::allocate::<Self>(state),
                class: <Self as $crate::sys::subclass::Subclass>::superclass(),
            };
            // SAFETY: as for `init`, with the superclass's method and an instance that has its state.
            unsafe { $crate::messages!(@send super_entry, *const $crate::sys::message::Super, &target, $sel, $ret $(, $arg: $ty)*) }
        }
    };
}
