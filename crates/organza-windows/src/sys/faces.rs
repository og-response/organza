//! A COM object of Organza's own that has several interfaces: one count of
//! references and one state, and a pointer to a table for each interface. Such a
//! pointer is what the system holds, so a method finds the object by its place.

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicU32, Ordering, fence};

use super::com::{Com, Guid, HResult, IUnknown, IUnknownVtable, Interface};

/// One interface of an object: its id and its table.
pub struct Face {
    id: Guid,
    table: *const c_void,
}

impl Face {
    /// The interface `I` with its `table`.
    pub const fn new<I: Interface>(table: &'static I::Vtable) -> Face {
        Face { id: I::IID, table: ptr::from_ref(table).cast() }
    }
}

/// The state of an object with `N` interfaces. The system may let go of the
/// object on any thread, so the state can be dropped on any.
///
/// # Safety
///
/// The `base` of the table at place `n` is `Faced::<Self, N>::unknown::<n>()`, and
/// the methods of that table read the state with `Faced::<Self, N>::state::<n>`.
pub unsafe trait Faces<const N: usize>: Send + Sync + Sized + 'static {
    /// The interfaces, in the order of their places.
    const FACES: [Face; N];

    /// Whether this object has the interface at `place`.
    fn has(&self, _place: usize) -> bool {
        true
    }
}

/// The object.
#[repr(C)]
pub struct Faced<T, const N: usize> {
    tables: [*const c_void; N],
    count: AtomicU32,
    state: T,
}

impl<T: Faces<N>, const N: usize> Faced<T, N> {
    /// An object with `state`, as its interface `I`. `None` when it has no such interface.
    pub fn make<I: Interface>(state: T) -> Option<Com<I>> {
        let place = Self::place_of(&state, &I::IID)?;
        let object = Box::new(Self { tables: T::FACES.map(|face| face.table), count: AtomicU32::new(1), state });
        // SAFETY: the pointer at `place` is an `I`, whose one reference goes to the Com.
        unsafe { Com::from_raw((&raw mut (*Box::into_raw(object)).tables[place]).cast()) }
    }

    /// The first three methods of the table at `PLACE`: its field `base`.
    pub const fn unknown<const PLACE: usize>() -> IUnknownVtable {
        IUnknownVtable { query: Self::query::<PLACE>, retain: Self::retain::<PLACE>, release: Self::release::<PLACE> }
    }

    /// The state of the object that a method of the table at `PLACE` was called on.
    ///
    /// # Safety
    ///
    /// `this` is the interface at `PLACE` of an object of this very type, alive for `'a`.
    pub unsafe fn state<'a, const PLACE: usize>(this: *const c_void) -> &'a T {
        // SAFETY: the caller says so.
        unsafe { &(*Self::object::<PLACE>(this)).state }
    }

    /// The place of the interface `id`, when an object with `state` has it.
    fn place_of(state: &T, id: &Guid) -> Option<usize> {
        let place = T::FACES.iter().position(|face| face.id == *id)?;
        state.has(place).then_some(place)
    }

    /// The object whose pointer at `PLACE` is `this`.
    fn object<const PLACE: usize>(this: *const c_void) -> *mut Self {
        this.cast::<*const c_void>().wrapping_sub(PLACE).cast::<Self>().cast_mut()
    }

    unsafe extern "system" fn query<const PLACE: usize>(
        this: *const IUnknown,
        id: *const Guid,
        out: *mut *mut c_void,
    ) -> HResult {
        let object = Self::object::<PLACE>(this.cast());
        // SAFETY: the system gives an id and a place for the answer, and the table
        // with this method is only in objects of this type.
        unsafe {
            // Every question for IUnknown has the same answer: that is how two pointers are compared.
            let found = if *id == IUnknown::IID { Some(0) } else { Self::place_of(&(*object).state, &*id) };
            let Some(place) = found else {
                *out = ptr::null_mut();
                return HResult::NO_INTERFACE;
            };
            Self::retain::<PLACE>(this);
            *out = NonNull::from(&mut (*object).tables[place]).as_ptr().cast();
        }
        HResult::OK
    }

    unsafe extern "system" fn retain<const PLACE: usize>(this: *const IUnknown) -> u32 {
        // SAFETY: the table with this method is only in objects of this type.
        unsafe { (*Self::object::<PLACE>(this.cast())).count.fetch_add(1, Ordering::Relaxed) + 1 }
    }

    unsafe extern "system" fn release<const PLACE: usize>(this: *const IUnknown) -> u32 {
        let object = Self::object::<PLACE>(this.cast());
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
    use std::sync::Arc;

    use super::*;
    use crate::sys::com::interface;

    interface! {
        /// The first interface of the test.
        IFirst, IFirstVtable: IUnknown, 0x01010101_0101_0101_0101_010101010101 {
            fn first() -> u32;
        }
    }
    interface! {
        /// The second.
        ISecond, ISecondVtable: IUnknown, 0x02020202_0202_0202_0202_020202020202 {
            fn second() -> u32;
        }
    }

    struct Pair {
        value: Arc<u32>,
        second: bool,
    }

    type PairObject = Faced<Pair, 2>;

    unsafe extern "system" fn first(this: *const IFirst) -> u32 {
        // SAFETY: the table with this method is at place 0.
        *unsafe { PairObject::state::<0>(this.cast()) }.value
    }

    unsafe extern "system" fn second(this: *const ISecond) -> u32 {
        // SAFETY: the table with this method is at place 1.
        *unsafe { PairObject::state::<1>(this.cast()) }.value * 2
    }

    static FIRST: IFirstVtable = IFirstVtable { base: PairObject::unknown::<0>(), first };
    static SECOND: ISecondVtable = ISecondVtable { base: PairObject::unknown::<1>(), second };

    // SAFETY: each table is made for its place.
    unsafe impl Faces<2> for Pair {
        const FACES: [Face; 2] = [Face::new::<IFirst>(&FIRST), Face::new::<ISecond>(&SECOND)];

        fn has(&self, place: usize) -> bool {
            place == 0 || self.second
        }
    }

    #[test]
    fn an_object_answers_through_each_interface_and_is_dropped_with_the_last_reference_to_any() {
        let value = Arc::new(21);
        let one = PairObject::make::<IFirst>(Pair { value: value.clone(), second: true }).expect("it has the first");
        let two = one.cast::<ISecond>().expect("and the second");
        // SAFETY: the methods take nothing.
        assert_eq!(unsafe { (one.first(), two.second()) }, (21, 42));
        let same = [one.cast::<IUnknown>(), two.cast::<IUnknown>()].map(|u| u.expect("an IUnknown").as_ptr());
        assert_eq!(same[0], same[1], "one object, however it is reached");
        drop(one);
        let back = two.cast::<IFirst>().expect("the first again");
        drop(two);
        assert_eq!((Arc::strong_count(&value), unsafe { back.first() }), (2, 21));
        drop(back);
        assert_eq!(Arc::strong_count(&value), 1);
    }

    #[test]
    fn an_interface_that_the_state_does_not_have_is_refused() {
        let value = Arc::new(1);
        let one = PairObject::make::<IFirst>(Pair { value: value.clone(), second: false }).expect("the first");
        assert_eq!(one.cast::<ISecond>().expect_err("no second").code, HResult::NO_INTERFACE);
        assert!(PairObject::make::<ISecond>(Pair { value: value.clone(), second: false }).is_none());
        drop(one);
        assert_eq!(Arc::strong_count(&value), 1, "a refusal keeps no reference");
    }
}
