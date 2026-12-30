//! The Objective-C runtime: objects, classes, selectors, autorelease pools and
//! the main thread. Declared as in `objc/runtime.h` and `objc/message.h`.

use std::cell::UnsafeCell;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::fmt;
use std::marker::{PhantomData, PhantomPinned};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicPtr, Ordering};

use super::rc::{Counted, Retained};

#[link(name = "objc", kind = "dylib")]
unsafe extern "C-unwind" {
    fn object_getClassName(object: *const Object) -> *const c_char;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn sel_getName(sel: Sel) -> *const c_char;
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
    fn objc_retain(object: *mut Object) -> *mut Object;
    fn objc_release(object: *mut Object);
    fn objc_alloc(class: *const Class) -> *mut Object;
    fn objc_getClass(name: *const c_char) -> *const Class;
    fn class_respondsToSelector(class: *const Class, name: Sel) -> Bool;
    fn object_getClass(object: *const Object) -> *const Class;
}

unsafe extern "C" {
    fn pthread_main_np() -> c_int;
}

/// An Objective-C object of any class: the type behind every reference. The
/// runtime owns the bytes, so Rust knows none of them, and what is behind a
/// shared reference may change.
#[repr(C)]
pub struct Object {
    bytes: UnsafeCell<[u8; 0]>,
    /// An object stays where it is, and stays on its thread.
    rules: PhantomData<(*mut u8, PhantomPinned)>,
}

/// A class. Classes live as long as the process, and the runtime locks what it
/// changes in them.
#[repr(C)]
pub struct Class(Object);

// SAFETY: a class is never freed, and the runtime guards its own data.
unsafe impl Send for Class {}
// SAFETY: as above.
unsafe impl Sync for Class {}

impl Class {
    /// The class of this name, or `None` when the running system has none.
    pub fn named(name: &CStr) -> Option<&'static Class> {
        // SAFETY: the name ends in NUL, and a class lives as long as the process.
        unsafe { objc_getClass(name.as_ptr()).as_ref() }
    }

    /// Whether the objects of the class answer `name`.
    pub fn has_instance_method(&self, name: Sel) -> bool {
        // SAFETY: the class is live, and the runtime knows the name.
        unsafe { class_respondsToSelector(self, name) != Bool::from(false) }
    }

    /// Whether the class itself answers `name`.
    pub fn has_class_method(&self, name: Sel) -> bool {
        // SAFETY: the class is live, and so is its own class, which the runtime knows.
        unsafe { class_respondsToSelector(object_getClass(&raw const self.0), name) != Bool::from(false) }
    }

    /// The class as an object, for an array of classes.
    pub fn as_object(&self) -> &Object {
        &self.0
    }
}

/// A type whose references point to an Objective-C object.
///
/// # Safety
///
/// The type is `repr(C)`, has no bytes of its own and stands for objects only,
/// which take `retain` and `release`.
pub unsafe trait ObjectType {
    /// The class or the protocol that has the methods this type declares.
    const OWNER: Owner;

    /// The object, with its class forgotten.
    fn as_object(&self) -> &Object
    where
        Self: Sized,
    {
        // SAFETY: the trait says that a reference to the type is one to an object.
        unsafe { &*std::ptr::from_ref(self).cast() }
    }
}

/// What has a method: a class or a protocol, by name.
#[derive(Clone, Copy, Debug)]
pub enum Owner {
    Class(&'static str),
    Protocol(&'static str),
}

/// A type that stands for the objects of one class and its subclasses.
///
/// # Safety
///
/// `class` gives the class whose instances the type stands for.
pub unsafe trait ClassType: ObjectType {
    fn class() -> &'static Class;
}

// SAFETY: `Object` is the object itself.
unsafe impl ObjectType for Object {
    const OWNER: Owner = Owner::Class("NSObject");
}

// SAFETY: `objc_retain` and `objc_release` are the runtime's own pair, and take any object.
unsafe impl<T: ObjectType> Counted for T {
    unsafe fn retain(this: NonNull<T>) {
        // SAFETY: the caller has a live object.
        unsafe { objc_retain(this.as_ptr().cast()) };
    }

    unsafe fn release(this: NonNull<T>) {
        // SAFETY: the caller gives up a reference it owns.
        unsafe { objc_release(this.as_ptr().cast()) };
    }
}

/// Declares the types of the objects of a class, or of the objects that follow
/// a protocol. A type derefs to its superclass.
///
/// `class NSView: NSResponder` is bound to the class at link time, so a class
/// that does not exist stops the build. `newer class` is looked up by its name
/// when it is asked for, as not every system that Organza runs on has it. `protocol
/// MTLDevice` has no class: the system alone makes such objects.
macro_rules! object_types {
    (@type $(#[$doc:meta])* $name:ident, $super:ty, $owner:expr) => {
        $(#[$doc])*
        #[repr(C)]
        pub struct $name($super);

        // SAFETY: the type holds its superclass alone, down to `Object`, which has no bytes.
        unsafe impl $crate::sys::runtime::ObjectType for $name {
            const OWNER: $crate::sys::runtime::Owner = $owner;
        }

        impl std::ops::Deref for $name {
            type Target = $super;

            fn deref(&self) -> &$super {
                &self.0
            }
        }
    };
    ($( $(#[$doc:meta])* class $name:ident: $super:ty = $link:literal; )*) => { $(
        object_types!(@type $(#[$doc])* $name, $super, $crate::sys::runtime::Owner::Class(stringify!($name)));

        // SAFETY: the link name is the class's own symbol.
        unsafe impl $crate::sys::runtime::ClassType for $name {
            #[inline]
            fn class() -> &'static $crate::sys::runtime::Class {
                unsafe extern "C" {
                    #[link_name = $link]
                    static CLASS: $crate::sys::runtime::Class;
                }
                // SAFETY: the framework that defines the class is loaded with the process and stays.
                unsafe { &CLASS }
            }
        }
    )* };
    ($( $(#[$doc:meta])* newer class $name:ident: $super:ty = $class:literal; )*) => { $(
        object_types!(@type $(#[$doc])* $name, $super, $crate::sys::runtime::Owner::Class(stringify!($name)));

        impl $name {
            /// Whether the running system has the class.
            pub fn is_there() -> bool {
                $crate::sys::runtime::Class::named($class).is_some()
            }
        }

        // SAFETY: the class is found by its name.
        unsafe impl $crate::sys::runtime::ClassType for $name {
            /// Panics on a system without the class.
            fn class() -> &'static $crate::sys::runtime::Class {
                $crate::sys::runtime::Class::named($class).expect("this system has the class")
            }
        }
    )* };
    ($( $(#[$doc:meta])* protocol $name:ident: $super:ty; )*) => { $(
        object_types!(@type $(#[$doc])* $name, $super, $crate::sys::runtime::Owner::Protocol(stringify!($name)));
    )* };
}
pub(crate) use object_types;

impl Object {
    /// This object as a `T`, if it is of `T`'s class or a subclass.
    pub fn downcast_ref<T: ClassType>(&self) -> Option<&T> {
        // SAFETY: the object is an instance of the class that `T` stands for.
        self.is_kind_of(T::class()).then(|| unsafe { &*std::ptr::from_ref(self).cast() })
    }
}

impl fmt::Debug for Object {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // SAFETY: the object is alive, and the name of a class is a string that is never freed.
        let class = unsafe { CStr::from_ptr(object_getClassName(self)) };
        write!(f, "{} at {self:p}", class.to_string_lossy())
    }
}

impl<T: ObjectType> Retained<T> {
    /// The same object with its class forgotten.
    pub fn into_object(self) -> Retained<Object> {
        // SAFETY: every object is an `Object`.
        unsafe { self.cast() }
    }

    /// The object as a `T`, or back as it was when it is of another class.
    pub fn downcast<U: ClassType>(self) -> Result<Retained<U>, Retained<T>> {
        // SAFETY: the object is an instance of the class that `U` stands for.
        if self.as_object().downcast_ref::<U>().is_some() { Ok(unsafe { self.cast() }) } else { Err(self) }
    }
}

/// A new instance of `class` with zeroed state, for an `init` method to take.
///
/// # Safety
///
/// The instance goes to one `init` method, or is released.
pub unsafe fn allocate(class: &Class) -> *mut Object {
    // SAFETY: the class is live. The runtime ends the process when memory runs out or
    // gives nil, which `init` answers with nil.
    unsafe { objc_alloc(class) }
}

/// A selector: the name of a method, one pointer for each name in the process.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub struct Sel(NonNull<c_void>);

// SAFETY: a selector is a name that never changes or goes away.
unsafe impl Send for Sel {}
// SAFETY: as above.
unsafe impl Sync for Sel {}

impl Sel {
    /// The selector of this name.
    pub fn register(name: &CStr) -> Sel {
        // SAFETY: the name ends in NUL. The runtime copies it.
        let sel = unsafe { sel_registerName(name.as_ptr()) };
        Sel(NonNull::new(sel).expect("the runtime registers every name"))
    }

    /// The name, such as `copy:`.
    pub fn name(self) -> &'static CStr {
        // SAFETY: the runtime keeps the names it registers, each ending in NUL.
        unsafe { CStr::from_ptr(sel_getName(self)) }
    }
}

impl fmt::Debug for Sel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.name())
    }
}

/// A selector in a static, looked up the first time it is asked for.
pub struct SelectorSlot {
    name: &'static CStr,
    sel: AtomicPtr<c_void>,
}

impl SelectorSlot {
    /// A slot for a name that ends in NUL. Anything else stops the build.
    pub const fn new(name: &'static str) -> SelectorSlot {
        match CStr::from_bytes_with_nul(name.as_bytes()) {
            Ok(name) => SelectorSlot { name, sel: AtomicPtr::new(std::ptr::null_mut()) },
            Err(_) => panic!("a selector has one NUL, at its end"),
        }
    }

    #[inline]
    pub fn get(&self) -> Sel {
        // Every thread that looks the name up finds the same pointer, and the
        // pointer is all there is to read, so no order between threads is needed.
        match NonNull::new(self.sel.load(Ordering::Relaxed)) {
            Some(sel) => Sel(sel),
            None => self.look_up(),
        }
    }

    #[cold]
    fn look_up(&self) -> Sel {
        let sel = Sel::register(self.name);
        self.sel.store(sel.0.as_ptr(), Ordering::Relaxed);
        sel
    }
}

/// The selector of a name, kept in a static: `selector!("copy:")`.
#[doc(hidden)]
#[macro_export]
macro_rules! selector {
    ($name:literal) => {{
        static SELECTOR: $crate::sys::runtime::SelectorSlot =
            $crate::sys::runtime::SelectorSlot::new(concat!($name, "\0"));
        SELECTOR.get()
    }};
}

/// `BOOL`: `bool` on arm64, a signed char on x86_64.
#[cfg(not(target_arch = "x86_64"))]
pub type Bool = bool;
/// `BOOL`: `bool` on arm64, a signed char on x86_64.
#[cfg(target_arch = "x86_64")]
pub type Bool = i8;

/// Runs `f` in an autorelease pool of its own: what the system autoreleases in
/// `f` is released when this returns, or when `f` panics.
pub fn autoreleasepool<R>(f: impl FnOnce() -> R) -> R {
    struct Pool(*mut c_void);
    impl Drop for Pool {
        fn drop(&mut self) {
            // SAFETY: pools are popped in the order of the stack, on the thread that pushed them.
            unsafe { objc_autoreleasePoolPop(self.0) };
        }
    }
    // SAFETY: the pool is popped by `Pool`, in this call.
    let _pool = Pool(unsafe { objc_autoreleasePoolPush() });
    f()
}

/// Runs the Rust side of a call that the system makes: of a method, a block or
/// the work of a queue. Each of them is an `extern "C-unwind"` function with its
/// whole body in here.
///
/// An exception of the system passes through, so what the system does with one
/// stays as it is in any application: the caller may catch it, and when no one
/// does, the process ends with the exception's name and reason. What Rust holds
/// on the way is dropped. A panic does not pass: it ends the process here.
#[inline(always)]
pub fn called_by_system<R>(work: impl FnOnce() -> R) -> R {
    /// Dropped only when something unwinds through this call.
    struct Border;
    impl Drop for Border {
        fn drop(&mut self) {
            // An exception is no panic, and does not count as one.
            if std::thread::panicking() {
                eprintln!("organza: a panic does not unwind into the system, so the process ends");
                std::process::abort();
            }
        }
    }
    let border = Border;
    let answer = work();
    std::mem::forget(border);
    answer
}

/// Proof that this is the main thread. AppKit's windows, views and menus are
/// made only with one. It cannot go to another thread.
#[derive(Clone, Copy, Debug)]
pub struct MainThreadMarker(PhantomData<*mut ()>);

impl MainThreadMarker {
    /// The marker, or `None` on another thread.
    pub fn new() -> Option<MainThreadMarker> {
        // SAFETY: the function only reads which thread this is.
        (unsafe { pthread_main_np() } != 0).then_some(MainThreadMarker(PhantomData))
    }

    /// The marker without the check.
    ///
    /// # Safety
    ///
    /// This is the main thread, or nothing made with the marker needs it to be.
    pub unsafe fn new_unchecked() -> MainThreadMarker {
        MainThreadMarker(PhantomData)
    }
}
