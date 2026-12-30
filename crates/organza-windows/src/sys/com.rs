//! COM: interfaces called through their tables, the pointer that owns one, the
//! error codes, and objects of Organza's own that the system calls.

use std::ffi::c_void;
use std::marker::PhantomData;
use std::ops::Deref;
use std::ptr::{self, NonNull};
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering, fence};
use std::{error, fmt, io};

/// The name of an interface or a class.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guid {
    a: u32,
    b: u16,
    c: u16,
    d: [u8; 8],
}

impl Guid {
    /// The id written `{00112233-4455-6677-8899-aabbccddeeff}`, as the number
    /// `0x00112233_4455_6677_8899_aabbccddeeff`.
    pub const fn new(id: u128) -> Guid {
        Guid { a: (id >> 96) as u32, b: (id >> 80) as u16, c: (id >> 64) as u16, d: (id as u64).to_be_bytes() }
    }
}

/// The answer of a call: an error when it is negative.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq)]
#[must_use]
pub struct HResult(pub i32);

impl HResult {
    /// Success.
    pub const OK: HResult = HResult(0);
    /// The object does not have the interface asked for.
    pub const NO_INTERFACE: HResult = HResult(0x8000_4002_u32 as i32);

    /// A call was given what it cannot use.
    pub const INVALID_ARGUMENT: HResult = HResult(0x8007_0057_u32 as i32);

    /// An error that names `what` failed, unless the call succeeded.
    pub fn ok(self, what: &'static str) -> Result<(), Failed> {
        if self.0 >= 0 { Ok(()) } else { Err(Failed { what, code: self }) }
    }
}

impl fmt::Debug for HResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HResult({:#010x})", self.0)
    }
}

/// A call that failed: what it was, and the system's code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failed {
    /// The call.
    pub what: &'static str,
    /// The system's code.
    pub code: HResult,
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The system has a sentence for its codes, which `io::Error` finds.
        write!(f, "{}: {} ({:#010x})", self.what, io::Error::from_raw_os_error(self.code.0), self.code.0)
    }
}

impl error::Error for Failed {}

impl From<Failed> for io::Error {
    fn from(failed: Failed) -> io::Error {
        io::Error::other(failed)
    }
}

/// A COM interface: a type that is only seen behind a reference, whose first
/// field is the pointer to its table.
///
/// # Safety
///
/// `Vtable` is the interface's table in the order of the system's header, it
/// starts with the table of [`IUnknown`], and `IID` is the interface's id.
pub unsafe trait Interface {
    /// The table of the methods.
    type Vtable: 'static;
    /// The interface's id.
    const IID: Guid;
}

/// The interface every other one starts with.
#[repr(C)]
pub struct IUnknown {
    vtable: *const IUnknownVtable,
}

/// The table of [`IUnknown`].
#[repr(C)]
pub struct IUnknownVtable {
    pub(super) query: unsafe extern "system" fn(*const IUnknown, *const Guid, *mut *mut c_void) -> HResult,
    pub(super) retain: unsafe extern "system" fn(*const IUnknown) -> u32,
    pub(super) release: unsafe extern "system" fn(*const IUnknown) -> u32,
}

// SAFETY: the three methods of IUnknown, in their order.
unsafe impl Interface for IUnknown {
    type Vtable = IUnknownVtable;
    const IID: Guid = Guid::new(0x00000000_0000_0000_c000_000000000046);
}

/// An owned interface pointer: it holds one reference and releases it once.
#[repr(transparent)]
pub struct Com<I: Interface>(NonNull<I>);

impl<I: Interface> Com<I> {
    /// The interface that a call of the system wrote to a pointer.
    ///
    /// # Safety
    ///
    /// `pointer` is null, or an `I` with a reference that is given to the `Com`.
    pub unsafe fn from_raw(pointer: *mut I) -> Option<Com<I>> {
        NonNull::new(pointer).map(Com)
    }

    /// Runs a call of the system that writes an interface to a pointer. `what`
    /// names the call in the error.
    ///
    /// # Safety
    ///
    /// When the call succeeds it has written null or an owned `I`.
    pub unsafe fn made(what: &'static str, call: impl FnOnce(*mut *mut I) -> HResult) -> Result<Com<I>, Failed> {
        let mut pointer = ptr::null_mut();
        call(&mut pointer).ok(what)?;
        // SAFETY: the call succeeded, and the caller says what it wrote.
        unsafe { Com::from_raw(pointer) }.ok_or(Failed { what, code: HResult::NO_INTERFACE })
    }

    /// The pointer, which the `Com` keeps owning.
    pub fn as_ptr(&self) -> *mut I {
        self.0.as_ptr()
    }

    /// The object as another interface of it.
    pub fn cast<J: Interface>(&self) -> Result<Com<J>, Failed> {
        let unknown = self.0.as_ptr().cast::<IUnknown>();
        // SAFETY: every interface starts with IUnknown, and a query that succeeds
        // writes an owned pointer of the interface asked for.
        unsafe {
            Com::made("QueryInterface", |out: *mut *mut J| ((*(*unknown).vtable).query)(unknown, &J::IID, out.cast()))
        }
    }
}

impl<I: Interface> Clone for Com<I> {
    fn clone(&self) -> Self {
        let unknown = self.0.as_ptr().cast::<IUnknown>();
        // SAFETY: the object lives as long as this reference to it.
        unsafe { ((*(*unknown).vtable).retain)(unknown) };
        Com(self.0)
    }
}

impl<I: Interface> Drop for Com<I> {
    fn drop(&mut self) {
        let unknown = self.0.as_ptr().cast::<IUnknown>();
        // SAFETY: the reference that this `Com` owns is given back once.
        unsafe { ((*(*unknown).vtable).release)(unknown) };
    }
}

impl<I: Interface> Deref for Com<I> {
    type Target = I;

    fn deref(&self) -> &I {
        // SAFETY: the object lives as long as this reference to it.
        unsafe { self.0.as_ref() }
    }
}

impl<I: Interface> fmt::Debug for Com<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Com({:p})", self.0)
    }
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoIncrementMTAUsage(cookie: *mut *mut c_void) -> HResult;
}

/// Lets a thread that is in no apartment use the parts of the system that need
/// one, from now on. It changes nothing for a thread that is in one.
pub fn allow_any_thread() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let mut cookie = ptr::null_mut();
        // SAFETY: there is a place for the cookie, which would only undo the call.
        // When it fails, what needs an apartment fails and says so.
        let _ = unsafe { CoIncrementMTAUsage(&mut cookie) };
    });
}

/// Declares an interface: its name, the name of its table, the interface it
/// extends, its id, and all its methods in the order of the system's header.
///
/// Every method becomes an `unsafe fn` of the same name: the caller vouches for
/// the arguments. The methods of the interface it extends are reached through it.
macro_rules! interface {
    ($(#[$meta:meta])* $name:ident, $vtable:ident: $parent:ty, $iid:literal {
        $($(#[$about:meta])* fn $method:ident($($arg:ident: $type:ty),* $(,)?) $(-> $answer:ty)?;)*
    }) => {
        $(#[$meta])*
        #[repr(C)]
        pub struct $name {
            vtable: *const $vtable,
        }

        #[doc = concat!("The table of [`", stringify!($name), "`].")]
        #[repr(C)]
        #[allow(non_snake_case, missing_docs)]
        pub struct $vtable {
            pub base: <$parent as $crate::sys::com::Interface>::Vtable,
            $(pub $method: unsafe extern "system" fn(*const $name $(, $type)*) $(-> $answer)?,)*
        }

        // SAFETY: the declaration names the system's own id and methods.
        unsafe impl $crate::sys::com::Interface for $name {
            type Vtable = $vtable;
            const IID: $crate::sys::com::Guid = $crate::sys::com::Guid::new($iid);
        }

        impl std::ops::Deref for $name {
            type Target = $parent;

            fn deref(&self) -> &$parent {
                // SAFETY: the table starts with the table of the interface it extends.
                unsafe { &*std::ptr::from_ref(self).cast() }
            }
        }

        #[allow(non_snake_case, clippy::too_many_arguments, clippy::missing_safety_doc, missing_docs, dead_code)]
        impl $name {
            $($(#[$about])* pub unsafe fn $method(&self $(, $arg: $type)*) $(-> $answer)? {
                // SAFETY: the caller vouches for the arguments, and the object is alive.
                unsafe { ((*self.vtable).$method)(self $(, $arg)*) }
            })*
        }
    };
}
pub(crate) use interface;

/// A COM object of Organza's own, that the system calls through interface `I`:
/// the table, the count of references, and the state the methods read. `I`
/// extends [`IUnknown`] itself.
#[repr(C)]
pub struct Object<I: Interface, T> {
    vtable: *const I::Vtable,
    count: AtomicU32,
    state: T,
    interface: PhantomData<I>,
}

impl<I: Interface, T: 'static> Object<I, T> {
    /// The first three methods of the object's table: its field `base`.
    pub const UNKNOWN: IUnknownVtable =
        IUnknownVtable { query: Self::query, retain: Self::retain, release: Self::release };

    /// An object with `state`.
    ///
    /// # Safety
    ///
    /// The `base` of `vtable` is [`Object::UNKNOWN`] of this very type, and the
    /// other methods take their object to be of this type.
    pub unsafe fn make(vtable: &'static I::Vtable, state: T) -> Com<I> {
        let object = Box::new(Self { vtable, count: AtomicU32::new(1), state, interface: PhantomData });
        // SAFETY: a box is not null, and its one reference goes to the Com.
        Com(unsafe { NonNull::new_unchecked(Box::into_raw(object).cast()) })
    }

    /// The state of the object that a method was called on.
    ///
    /// # Safety
    ///
    /// `this` came from [`Object::make`] of this very type and is alive for `'a`.
    pub unsafe fn state<'a>(this: *const I) -> &'a T {
        // SAFETY: the caller says so.
        unsafe { &(*this.cast::<Self>()).state }
    }

    /// The state of `this`, when it is an object that was made with `vtable`. The system gives
    /// back what it got, but any program can make an object with the same interface.
    ///
    /// # Safety
    ///
    /// `vtable` is one that [`Object::make`] of this very type was given. `this` is null, or an
    /// object with a table that is alive for `'a`.
    pub unsafe fn state_of_own<'a>(vtable: &'static I::Vtable, this: *const I) -> Option<&'a T> {
        // SAFETY: an object starts with the pointer to its table, and one with this table is of this type.
        unsafe { (!this.is_null() && ptr::eq(*this.cast::<*const I::Vtable>(), vtable)).then(|| Self::state(this)) }
    }

    unsafe extern "system" fn query(this: *const IUnknown, id: *const Guid, out: *mut *mut c_void) -> HResult {
        // SAFETY: the system gives an id and a place for the answer.
        unsafe {
            if *id != I::IID && *id != IUnknown::IID {
                *out = ptr::null_mut();
                return HResult::NO_INTERFACE;
            }
            Self::retain(this);
            *out = this.cast_mut().cast();
        }
        HResult::OK
    }

    unsafe extern "system" fn retain(this: *const IUnknown) -> u32 {
        // SAFETY: the table with this method is only in objects of this type.
        unsafe { (*this.cast::<Self>()).count.fetch_add(1, Ordering::Relaxed) + 1 }
    }

    unsafe extern "system" fn release(this: *const IUnknown) -> u32 {
        let object = this.cast::<Self>().cast_mut();
        // SAFETY: as above. The last reference takes the box back, after every
        // other thread's use of the object.
        unsafe {
            let left = (*object).count.fetch_sub(1, Ordering::Release) - 1;
            if left == 0 {
                fence(Ordering::Acquire);
                drop(Box::from_raw(object));
            }
            left
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    interface! {
        /// An interface that only this test has.
        ICounter, ICounterVtable: IUnknown, 0x0f0e0d0c_0b0a_0908_0706_050403020100 {
            fn add(by: u32) -> u32;
        }
    }

    struct State {
        sum: Cell<u32>,
        dropped: Rc<Cell<bool>>,
    }

    impl Drop for State {
        fn drop(&mut self) {
            self.dropped.set(true);
        }
    }

    unsafe extern "system" fn add(this: *const ICounter, by: u32) -> u32 {
        // SAFETY: the table below is only given to objects of this type.
        let state = unsafe { Object::<ICounter, State>::state(this) };
        state.sum.set(state.sum.get() + by);
        state.sum.get()
    }

    static TABLE: ICounterVtable = ICounterVtable { base: Object::<ICounter, State>::UNKNOWN, add };

    #[test]
    fn a_guid_has_the_bytes_the_system_reads() {
        let id = Guid::new(0x00112233_4455_6677_8899_aabbccddeeff);
        assert_eq!((id.a, id.b, id.c), (0x0011_2233, 0x4455, 0x6677));
        assert_eq!(id.d, [0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
    }

    #[test]
    fn an_object_is_called_through_its_table_and_dropped_with_its_last_reference() {
        let dropped = Rc::new(Cell::new(false));
        // SAFETY: the table is the one of this type.
        let counter =
            unsafe { Object::<ICounter, State>::make(&TABLE, State { sum: Cell::new(1), dropped: dropped.clone() }) };
        let other = counter.clone();
        let unknown = counter.cast::<IUnknown>().expect("every object is an IUnknown");
        // SAFETY: the method takes any number.
        assert_eq!(unsafe { (counter.add(2), other.add(3)) }, (3, 6));
        drop((counter, other));
        assert!(!dropped.get(), "the third reference keeps it");
        let again = unknown.cast::<ICounter>().expect("the same object");
        drop(unknown);
        // SAFETY: as above.
        assert_eq!(unsafe { again.add(0) }, 6);
        drop(again);
        assert!(dropped.get());
    }

    #[test]
    fn a_failed_call_says_what_it_was_and_the_systems_words() {
        let failed = HResult(0x8007_0005_u32 as i32).ok("OpenThing").expect_err("access denied is an error");
        let said = failed.to_string();
        assert!(said.starts_with("OpenThing: ") && said.ends_with("(0x80070005)"), "{said}");
        assert!(HResult(1).ok("S_FALSE is a success").is_ok());
    }
}
