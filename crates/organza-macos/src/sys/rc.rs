//! Ownership: one strong pointer for everything the system counts references
//! of, and a weak one for objects.

use std::cell::UnsafeCell;
use std::fmt;
use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::ops::Deref;
use std::ptr::NonNull;

use super::runtime::{Object, ObjectType};

#[link(name = "objc", kind = "dylib")]
unsafe extern "C-unwind" {
    fn objc_retainAutoreleasedReturnValue(object: *mut Object) -> *mut Object;
    fn objc_autoreleaseReturnValue(object: *mut Object) -> *mut Object;
    fn objc_initWeak(slot: *mut *mut Object, object: *mut Object) -> *mut Object;
    fn objc_loadWeakRetained(slot: *mut *mut Object) -> *mut Object;
    fn objc_destroyWeak(slot: *mut *mut Object);
}

/// Something with a reference count that the system keeps.
///
/// # Safety
///
/// `retain` adds a reference and `release` gives one up, and the thing lives as
/// long as it has one.
pub unsafe trait Counted {
    /// # Safety
    ///
    /// `this` is live.
    unsafe fn retain(this: NonNull<Self>);

    /// # Safety
    ///
    /// The caller owns a reference to `this`, and does not use it afterwards.
    unsafe fn release(this: NonNull<Self>);
}

/// One owned reference, given up when this is dropped. It is a pointer and
/// nothing else, so an `Option` of it is a pointer that may be null.
#[repr(transparent)]
pub struct Retained<T: Counted>(NonNull<T>, PhantomData<T>);

// SAFETY: the reference count is atomic, and the rest is as safe to share as `T`.
unsafe impl<T: Counted + Send + Sync> Send for Retained<T> {}
// SAFETY: as above.
unsafe impl<T: Counted + Send + Sync> Sync for Retained<T> {}

impl<T: Counted> Retained<T> {
    /// Takes over a reference the caller owns, as a function with Create or Copy
    /// in its name gives one. `None` for null.
    ///
    /// # Safety
    ///
    /// `pointer` is null, or a live `T` with a reference that the caller owns.
    #[inline]
    pub unsafe fn from_owned(pointer: *const T) -> Option<Retained<T>> {
        NonNull::new(pointer.cast_mut()).map(|pointer| Retained(pointer, PhantomData))
    }

    /// Adds a reference to something another owns, as a function with Get in its
    /// name gives it. `None` for null.
    ///
    /// # Safety
    ///
    /// `pointer` is null or a live `T`.
    #[inline]
    pub unsafe fn from_borrowed(pointer: *const T) -> Option<Retained<T>> {
        let pointer = NonNull::new(pointer.cast_mut())?;
        // SAFETY: the caller has a live `T`.
        unsafe { T::retain(pointer) };
        Some(Retained(pointer, PhantomData))
    }

    /// The pointer, which stays owned by `this`.
    #[inline]
    pub fn as_ptr(this: &Retained<T>) -> *const T {
        this.0.as_ptr()
    }

    /// The pointer with its reference, which the caller now owns.
    #[inline]
    pub fn into_ptr(this: Retained<T>) -> *mut T {
        ManuallyDrop::new(this).0.as_ptr()
    }

    /// The same reference as one to a `U`.
    ///
    /// # Safety
    ///
    /// It is a `U` too, and `U` counts its references as `T` does.
    #[inline]
    pub unsafe fn cast<U: Counted>(self) -> Retained<U> {
        Retained(ManuallyDrop::new(self).0.cast(), PhantomData)
    }
}

impl<T: ObjectType> Retained<T> {
    /// Owns what a method gave back autoreleased. When the method and this call
    /// meet, the object never enters the autorelease pool. `None` for nil.
    ///
    /// # Safety
    ///
    /// `pointer` is nil or a live `T`.
    #[inline(always)]
    pub unsafe fn from_autoreleased(pointer: *const T) -> Option<Retained<T>> {
        // The runtime looks at the instruction after the call of the method: this
        // one, which does nothing, says that the caller takes the object at once.
        // On x86_64 it looks at the call below instead.
        // SAFETY: the instruction moves a register to itself.
        #[cfg(target_arch = "aarch64")]
        unsafe {
            std::arch::asm!("mov x29, x29", in("x0") pointer, options(readonly, preserves_flags, nostack));
        }
        // SAFETY: the caller has nil or a live object.
        let owned = unsafe { objc_retainAutoreleasedReturnValue(pointer.cast_mut().cast()) };
        // Something after the call, so that it stays a call: the runtime reads its return address.
        // SAFETY: the instruction does nothing.
        unsafe { std::arch::asm!("nop", options(nomem, preserves_flags, nostack)) };
        // SAFETY: the call above added the reference.
        unsafe { Retained::from_owned(owned.cast()) }
    }

    /// Gives the object to the autorelease pool, or straight to the caller of
    /// the method that returns the pointer.
    #[inline]
    pub fn autorelease_return(this: Retained<T>) -> *mut T {
        // SAFETY: the reference is owned, and goes to the pool.
        unsafe { objc_autoreleaseReturnValue(Retained::into_ptr(this).cast()).cast() }
    }
}

impl<T: Counted> Deref for Retained<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        // SAFETY: the reference this owns keeps the thing alive.
        unsafe { self.0.as_ref() }
    }
}

impl<T: Counted> Clone for Retained<T> {
    #[inline]
    fn clone(&self) -> Self {
        // SAFETY: the thing is live.
        unsafe { T::retain(self.0) };
        Retained(self.0, PhantomData)
    }
}

impl<T: Counted> From<&T> for Retained<T> {
    /// Another reference to something that is live.
    fn from(this: &T) -> Retained<T> {
        let pointer = NonNull::from(this);
        // SAFETY: the thing is live.
        unsafe { T::retain(pointer) };
        Retained(pointer, PhantomData)
    }
}

impl<T: Counted> Drop for Retained<T> {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: this owns one reference, and is gone after.
        unsafe { T::release(self.0) };
    }
}

impl<T: Counted + PartialEq> PartialEq for Retained<T> {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl<T: Counted + fmt::Display> fmt::Display for Retained<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(f)
    }
}

impl<T: Counted + fmt::Debug> fmt::Debug for Retained<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(f)
    }
}

/// A reference that does not keep its object alive, and turns to nothing when
/// the object goes. The runtime writes to the slot, so the slot has one place
/// in memory for its whole life.
pub struct Weak<T: ObjectType>(Box<UnsafeCell<*mut Object>>, PhantomData<T>);

impl<T: ObjectType> Weak<T> {
    pub fn new(object: &T) -> Weak<T> {
        let slot = Box::new(UnsafeCell::new(std::ptr::null_mut()));
        // SAFETY: the slot is new, and stays in its box until `objc_destroyWeak`.
        unsafe { objc_initWeak(slot.get(), std::ptr::from_ref(object).cast_mut().cast()) };
        Weak(slot, PhantomData)
    }

    /// The object, if it is still there.
    pub fn load(&self) -> Option<Retained<T>> {
        // SAFETY: the slot is registered with the runtime, which gives nil or an owned reference.
        unsafe { Retained::from_owned(objc_loadWeakRetained(self.0.get()).cast()) }
    }
}

impl<T: ObjectType> Drop for Weak<T> {
    fn drop(&mut self) {
        // SAFETY: the slot is registered, and is not used after.
        unsafe { objc_destroyWeak(self.0.get()) };
    }
}
