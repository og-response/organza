//! Classes that Organza defines: a subclass of a system class with Rust methods
//! and a Rust value as its state, which lives inside the object.

use std::cell::{Cell, UnsafeCell};
use std::ffi::{CStr, CString, c_char, c_void};
use std::mem::MaybeUninit;
use std::ptr::NonNull;

use super::message::{Encode, Super, super_entry};
use super::rc::{Counted, Retained};
use super::runtime::{Bool, Class, ClassType, Object, ObjectType, Sel, called_by_system};

#[link(name = "objc", kind = "dylib")]
unsafe extern "C-unwind" {
    fn objc_allocateClassPair(superclass: *const Class, name: *const c_char, extra: usize) -> *mut Class;
    fn objc_registerClassPair(class: *mut Class);
    pub(super) fn objc_getProtocol(name: *const c_char) -> *const Protocol;
    fn objc_opt_class(object: *const Class) -> *const Class;
    fn class_addMethod(class: *mut Class, name: Sel, implementation: *const c_void, types: *const c_char) -> Bool;
    fn class_addProtocol(class: *mut Class, protocol: *const Protocol) -> Bool;
    fn class_addIvar(class: *mut Class, name: *const c_char, size: usize, align: u8, types: *const c_char) -> Bool;
    fn class_getInstanceVariable(class: *const Class, name: *const c_char) -> *const c_void;
    fn ivar_getOffset(ivar: *const c_void) -> isize;
}

/// `Protocol`, which only the runtime looks into.
#[repr(C)]
pub(super) struct Protocol(Object);

/// A type that a method of ours takes as one argument.
///
/// # Safety
///
/// `receive` keeps no pointer for longer than the call.
pub unsafe trait Received {
    type Raw: Encode;

    /// # Safety
    ///
    /// `raw` is what the system passed for an argument of this type.
    unsafe fn receive(raw: Self::Raw) -> Self;
}

/// A type that a method of ours answers with.
pub trait Answer {
    type Raw: Encode;
    fn answer(self) -> Self::Raw;
}

// SAFETY: the object is live for the call, as every argument is.
unsafe impl<T: ObjectType> Received for Option<&T> {
    type Raw = *const Object;
    unsafe fn receive(raw: *const Object) -> Self {
        // SAFETY: the system passed nil or a live object of the declared class.
        unsafe { raw.cast::<T>().as_ref() }
    }
}

// SAFETY: as above.
unsafe impl<T: ObjectType> Received for &T {
    type Raw = *const Object;
    unsafe fn receive(raw: *const Object) -> Self {
        // SAFETY: the caller's promise is the same.
        unsafe { <Option<&T>>::receive(raw) }.expect("the system passes an object here")
    }
}

// SAFETY: a `BOOL` is a value.
unsafe impl Received for bool {
    type Raw = Bool;
    unsafe fn receive(raw: Bool) -> bool {
        raw != Bool::from(false)
    }
}

impl Answer for bool {
    type Raw = Bool;
    fn answer(self) -> Bool {
        Bool::from(self)
    }
}

impl<T: ObjectType> Answer for Option<Retained<T>> {
    type Raw = *const Object;
    /// Autoreleased, as the callers of a method expect its answer, or nil.
    fn answer(self) -> *const Object {
        self.map_or(std::ptr::null(), |object| Retained::autorelease_return(object).cast_const().cast())
    }
}

/// An object answered without a reference for the caller, as a getter answers
/// one that the receiver keeps: the caller retains it to keep it longer. Or nil.
/// Nothing goes to the autorelease pool.
pub struct Lent(*const Object);

impl Lent {
    /// Lends `object`, which the receiver keeps alive after the method returns.
    /// Whatever the system counts references of is an object, Core Foundation's too.
    pub fn of<T: Counted>(object: Option<&T>) -> Lent {
        Lent(object.map_or(std::ptr::null(), |object| std::ptr::from_ref(object).cast()))
    }
}

impl Answer for Lent {
    type Raw = *const Object;
    fn answer(self) -> *const Object {
        self.0
    }
}

/// An object answered with a reference for the caller, as the methods of the
/// copy, new and init families answer.
pub struct Given<T: ObjectType>(pub Retained<T>);

impl<T: ObjectType> Answer for Given<T> {
    type Raw = *const Object;
    fn answer(self) -> *const Object {
        Retained::into_ptr(self.0).cast_const().cast()
    }
}

/// The state inside an object. The runtime gives zeroed memory, so the state
/// counts as not there until it is written.
#[repr(C)]
struct Slot<S> {
    present: Cell<bool>,
    state: UnsafeCell<MaybeUninit<S>>,
}

/// A class made with [`subclass!`](crate::subclass).
///
/// # Safety
///
/// `class` gives a class that a [`ClassBuilder`] made with `with_state` for
/// `State`, and `state_offset` is the offset that gave.
pub unsafe trait Subclass: ClassType {
    type State: 'static;
    fn superclass() -> &'static Class;
    fn state_offset() -> isize;

    /// The state of this object. A panic in an object made without it, by
    /// `alloc` from outside, or after its end.
    fn state(&self) -> &Self::State
    where
        Self: Sized,
    {
        // SAFETY: the class has a slot for `State` at this offset in each instance.
        let slot = unsafe { &*slot::<Self>(std::ptr::from_ref(self).cast()) };
        assert!(slot.present.get(), "an object of {:?} has no state", Self::OWNER);
        // SAFETY: the state is written, and is only lent out shared.
        unsafe { (*slot.state.get()).assume_init_ref() }
    }
}

/// The slot of the state in `object`.
///
/// # Safety
///
/// `object` is an instance of `T`'s class.
unsafe fn slot<T: Subclass>(object: *const Object) -> *const Slot<T::State> {
    // SAFETY: the offset is inside the instance.
    unsafe { object.byte_offset(T::state_offset()).cast() }
}

/// A new instance with `state`, for an init method of the superclass to take.
pub fn allocate<T: Subclass>(state: T::State) -> *const Object {
    // SAFETY: the instance is new and goes to an init method. Its slot is its own,
    // and is written before any method can look for the state.
    unsafe {
        let object = super::runtime::allocate(T::class());
        assert!(!object.is_null(), "no memory for an object");
        let slot = &*slot::<T>(object);
        (*slot.state.get()).write(state);
        slot.present.set(true);
        object
    }
}

/// The `dealloc` of every class of ours: drops the state, then runs the superclass's.
unsafe extern "C-unwind" fn dealloc<T: Subclass>(this: NonNull<Object>, selector: Sel) {
    // SAFETY: the runtime calls this once, with an instance of the class that no
    // one refers to. A state that was never written is not dropped.
    called_by_system(|| unsafe {
        let slot = &*slot::<T>(this.as_ptr());
        if slot.present.replace(false) {
            (*slot.state.get()).assume_init_drop();
        }
        let target = Super { receiver: this.as_ptr(), class: T::superclass() };
        let entry = std::mem::transmute::<super::message::Entry, unsafe extern "C-unwind" fn(*const Super, Sel)>(
            super_entry::<()>(),
        );
        entry(&target, selector);
    });
}

/// A class of ours as the runtime has it: itself, and where its state is.
#[derive(Clone, Copy)]
pub struct Registered {
    pub class: &'static Class,
    pub state_offset: isize,
}

/// Makes one class. Nothing sees the class before [`ClassBuilder::register`].
pub struct ClassBuilder(NonNull<Class>);

const STATE: &CStr = c"organza_state";

impl ClassBuilder {
    /// A class `name` under the superclass of `T`. A panic when the process has
    /// a class of that name.
    pub fn new<T: Subclass>(name: &CStr) -> ClassBuilder {
        let slot = size_of::<Slot<T::State>>();
        const { assert!(align_of::<Slot<T::State>>() <= 16, "an object is aligned to 16 bytes") };
        let align = align_of::<Slot<T::State>>().trailing_zeros() as u8;
        // SAFETY: the superclass is live, and the message to it makes the runtime
        // set it up, which a new subclass needs. The names end in NUL. The class is
        // new, and takes the slot before it is registered.
        unsafe {
            let superclass = objc_opt_class(T::superclass());
            let class = objc_allocateClassPair(superclass, name.as_ptr(), 0);
            let class = NonNull::new(class).unwrap_or_else(|| panic!("a class is named {name:?} already"));
            let added = class_addIvar(class.as_ptr(), STATE.as_ptr(), slot, align, c"?".as_ptr());
            assert!(added != Bool::from(false), "the state has its place");
            let mut builder = ClassBuilder(class);
            builder.method(Sel::register(c"dealloc"), dealloc::<T> as *const c_void, "v", &[]);
            builder
        }
    }

    /// Says that the class follows the protocol, when the process knows it.
    pub fn protocol(&mut self, name: &CStr) {
        // SAFETY: the name ends in NUL, and the class is not registered yet.
        unsafe {
            let protocol = objc_getProtocol(name.as_ptr());
            if !protocol.is_null() {
                class_addProtocol(self.0.as_ptr(), protocol);
            }
        }
    }

    /// Adds a method.
    ///
    /// # Safety
    ///
    /// `implementation` is an `extern "C-unwind"` function of the receiver, the selector
    /// and arguments of the codes in `arguments`, with an answer of the code `reply`.
    pub unsafe fn method(&mut self, sel: Sel, implementation: *const c_void, reply: &str, arguments: &[&str]) {
        let types = CString::new(format!("{reply}@:{}", arguments.concat())).expect("the codes have no NUL");
        // SAFETY: the class is not registered yet. The runtime copies the types.
        let added = unsafe { class_addMethod(self.0.as_ptr(), sel, implementation, types.as_ptr()) };
        assert!(added != Bool::from(false), "{sel:?} is defined twice");
    }

    /// Makes the class known to the process, for good.
    pub fn register(self) -> Registered {
        // SAFETY: the class is complete, is registered once and is never removed.
        unsafe {
            objc_registerClassPair(self.0.as_ptr());
            let class: &'static Class = self.0.as_ref();
            let ivar = class_getInstanceVariable(class, STATE.as_ptr());
            Registered { class, state_offset: ivar_getOffset(ivar) }
        }
    }
}

/// One method of a class of ours, for the test that asks the runtime about it.
#[derive(Clone, Copy, Debug)]
pub struct Defined {
    pub selector: &'static str,
    pub reply: &'static str,
    pub arguments: &'static [&'static str],
    /// Whether the superclass or a protocol says that the method exists. Else it
    /// is Organza's own, or an action that a menu item or a timer names.
    pub system: bool,
}

/// Defines a class: a Rust type, the class of the runtime behind it, and the
/// methods the system calls, which are plain Rust methods of the type too.
///
/// ```text
/// subclass! {
///     /// What it is.
///     pub struct Target: NSObject, state: Cell<usize>, protocols: ["NSWindowDelegate"];
///     const METHODS;
///
///     override "windowWillClose:" fn window_will_close(&self, _notification: &NSNotification) { … }
///     own "chosen:" fn chosen(&self, item: &NSMenuItem) { … }
/// }
/// ```
///
/// An `override` is a method that the superclass or a protocol declares. An
/// `own` method is not: a target's action, for one. The test of the list
/// compares the first kind with the runtime.
///
/// A panic in a method ends the process, and an exception of the system passes
/// through it: see [`called_by_system`].
#[doc(hidden)]
#[macro_export]
macro_rules! subclass {
    (
        $(#[$doc:meta])*
        $vis:vis struct $class:ident: $super:ty, state: $state:ty, protocols: [$($protocol:literal),* $(,)?];
        $(#[$list_doc:meta])* const $list:ident;
        $( $(#[$method_doc:meta])* $kind:ident $sel:literal
            fn $name:ident(&$this:ident $(, $arg:ident: $ty:ty)* $(,)?) $(-> $ret:ty)? $body:block )*
    ) => {
        $(#[$doc])*
        #[repr(C)]
        $vis struct $class($super);

        // SAFETY: the type holds its superclass alone, down to `Object`, which has no bytes.
        unsafe impl $crate::sys::runtime::ObjectType for $class {
            const OWNER: $crate::sys::runtime::Owner = $crate::sys::runtime::Owner::Class(stringify!($class));
        }

        impl std::ops::Deref for $class {
            type Target = $super;

            fn deref(&self) -> &$super {
                &self.0
            }
        }

        impl $class {
            fn registered() -> $crate::sys::subclass::Registered {
                static REGISTERED: std::sync::OnceLock<$crate::sys::subclass::Registered> = std::sync::OnceLock::new();
                *REGISTERED.get_or_init(|| {
                    let name = const {
                        match std::ffi::CStr::from_bytes_with_nul(concat!(stringify!($class), "\0").as_bytes()) {
                            Ok(name) => name,
                            Err(_) => panic!("a class name has no NUL"),
                        }
                    };
                    #[allow(unused_mut, reason = "a class may have neither protocols nor methods")]
                    let mut builder = $crate::sys::subclass::ClassBuilder::new::<$class>(name);
                    $( builder.protocol(const {
                        match std::ffi::CStr::from_bytes_with_nul(concat!($protocol, "\0").as_bytes()) {
                            Ok(name) => name,
                            Err(_) => panic!("a protocol name has no NUL"),
                        }
                    }); )*
                    $( {
                        use $crate::sys::subclass::Answer;
                        extern "C-unwind" fn implementation(
                            this: std::ptr::NonNull<$class>,
                            _selector: $crate::sys::Sel
                            $(, $arg: <$ty as $crate::sys::subclass::Received>::Raw)*
                        ) -> <$crate::subclass!(@type $($ret)?) as Answer>::Raw {
                            $crate::sys::runtime::called_by_system(|| {
                                // SAFETY: the runtime calls this with a live instance of the class
                                // and with the arguments of the method's signature.
                                let (this, $($arg,)*) = unsafe { (this.as_ref(), $(<$ty as $crate::sys::subclass::Received>::receive($arg),)*) };
                                Answer::answer(this.$name($($arg),*))
                            })
                        }
                        const {
                            let given: &[&str] = &[$(stringify!($arg)),*];
                            assert!($crate::sys::message::arguments($sel) == given.len(), "one argument for each colon");
                        }
                        // SAFETY: the codes are those of the function's own types.
                        unsafe {
                            builder.method(
                                $crate::selector!($sel),
                                implementation as *const std::ffi::c_void,
                                $crate::subclass!(@code Answer $crate::subclass!(@type $($ret)?)),
                                &[$( $crate::subclass!(@code Received $ty) ),*],
                            );
                        }
                    } )*
                    builder.register()
                })
            }

            $( $(#[$method_doc])* fn $name(&$this $(, $arg: $ty)*) $(-> $ret)? $body )*
        }

        // SAFETY: the class is the one made above.
        unsafe impl $crate::sys::runtime::ClassType for $class {
            fn class() -> &'static $crate::sys::runtime::Class {
                Self::registered().class
            }
        }

        // SAFETY: the builder made the slot of the state, and gave its offset.
        unsafe impl $crate::sys::subclass::Subclass for $class {
            type State = $state;

            fn superclass() -> &'static $crate::sys::runtime::Class {
                <$super as $crate::sys::runtime::ClassType>::class()
            }

            fn state_offset() -> isize {
                Self::registered().state_offset
            }
        }

        $(#[$list_doc])*
        #[cfg(test)]
        pub(crate) const $list: &[$crate::sys::subclass::Defined] = &[$(
            $crate::sys::subclass::Defined {
                selector: $sel,
                reply: $crate::subclass!(@code Answer $crate::subclass!(@type $($ret)?)),
                arguments: &[$( $crate::subclass!(@code Received $ty) ),*],
                system: $crate::subclass!(@system $kind),
            },
        )*];
    };
    (@type) => { () };
    (@type $ty:ty) => { $ty };
    (@code $role:ident $ty:ty) => {
        <<$ty as $crate::sys::subclass::$role>::Raw as $crate::sys::message::Encode>::CODE
    };
    (@system override) => { true };
    (@system own) => { false };
}
