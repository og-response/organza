//! A block: a Rust closure that the system calls. The layout is the one of
//! clang's "Block Implementation Specification", which every framework reads.

use std::ffi::{c_int, c_void};
use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::ptr::NonNull;

use super::message::{Argument, Encode};
use super::rc::{Counted, Retained};
use super::runtime::{Object, called_by_system};

// The block runtime is in libSystem, which every program links.
unsafe extern "C-unwind" {
    static _NSConcreteStackBlock: [*const c_void; 32];
    fn _Block_copy(block: *const c_void) -> *mut c_void;
    fn _Block_release(block: *const c_void);
}

/// The block has helpers that copy and dispose of what it captured.
const HAS_COPY_DISPOSE: c_int = 1 << 25;

/// `struct Block_literal`, with the closure as the one captured variable.
#[repr(C)]
struct Literal<A: 'static, F: 'static> {
    isa: *const c_void,
    flags: c_int,
    reserved: c_int,
    invoke: extern "C-unwind" fn(NonNull<Literal<A, F>>, A),
    descriptor: &'static Descriptor<A, F>,
    closure: ManuallyDrop<F>,
}

/// `struct Block_descriptor` with the two helpers.
#[repr(C)]
struct Descriptor<A: 'static, F: 'static> {
    reserved: usize,
    size: usize,
    copy: extern "C-unwind" fn(*mut Literal<A, F>, *const Literal<A, F>),
    dispose: unsafe extern "C-unwind" fn(*mut Literal<A, F>),
}

/// A block on the heap that takes one argument and answers nothing. It is
/// counted: a copy that the system makes is one more reference.
#[repr(C)]
pub struct Block<A>(Object, PhantomData<fn(A)>);

// SAFETY: the two functions are the block runtime's own pair. A copy of a block on the
// heap adds a reference to it.
unsafe impl<A> Counted for Block<A> {
    unsafe fn retain(this: NonNull<Self>) {
        // SAFETY: the caller has a live block on the heap.
        unsafe { _Block_copy(this.as_ptr().cast()) };
    }

    unsafe fn release(this: NonNull<Self>) {
        // SAFETY: the caller gives up a reference it owns.
        unsafe { _Block_release(this.as_ptr().cast()) };
    }
}

impl<A: Encode + 'static> Block<A> {
    /// A block that runs `closure`. The system may call it from any thread,
    /// more than once and at once. A panic in it ends the process.
    pub fn new<F: Fn(A) + Send + Sync + 'static>(closure: F) -> Retained<Block<A>> {
        extern "C-unwind" fn invoke<A: 'static, F: Fn(A) + 'static>(block: NonNull<Literal<A, F>>, argument: A) {
            // SAFETY: the system calls the block while it holds a reference to it.
            let block = unsafe { block.as_ref() };
            called_by_system(|| (block.closure)(argument));
        }
        // The runtime moved the bytes of the block to the heap, the closure among them.
        extern "C-unwind" fn copy<A: 'static, F: 'static>(_to: *mut Literal<A, F>, _from: *const Literal<A, F>) {}
        unsafe extern "C-unwind" fn dispose<A: 'static, F: 'static>(block: *mut Literal<A, F>) {
            // SAFETY: the runtime calls this once, when the last reference is gone.
            called_by_system(|| unsafe { ManuallyDrop::drop(&mut (*block).closure) });
        }
        struct Described<A, F>(PhantomData<(A, F)>);
        impl<A: 'static, F: Fn(A) + 'static> Described<A, F> {
            const DESCRIPTOR: Descriptor<A, F> = Descriptor {
                reserved: 0,
                size: size_of::<Literal<A, F>>(),
                copy: copy::<A, F>,
                dispose: dispose::<A, F>,
            };
        }
        // `_Block_copy` gives memory aligned to 16 bytes.
        const { assert!(align_of::<F>() <= 16, "a closure in a block is aligned to 16 bytes at most") };
        let literal = Literal {
            isa: (&raw const _NSConcreteStackBlock).cast(),
            flags: HAS_COPY_DISPOSE,
            reserved: 0,
            invoke: invoke::<A, F>,
            descriptor: &Described::<A, F>::DESCRIPTOR,
            closure: ManuallyDrop::new(closure),
        };
        // SAFETY: the literal is a block as the specification has it. It is copied once, and the
        // closure belongs to the copy from here: the one on the stack does not drop it.
        let block = unsafe { Retained::from_owned(_Block_copy((&raw const literal).cast()).cast()) };
        block.expect("no memory for a block")
    }
}

// SAFETY: a block is a pointer, and `BlockPointer` is only made from a live one.
unsafe impl<A> Argument for &Block<A> {
    type Raw = BlockPointer;
    fn raw(self) -> BlockPointer {
        BlockPointer(std::ptr::from_ref(self).cast())
    }
}

/// A block as an argument.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct BlockPointer(*const c_void);

// SAFETY: a block is a pointer.
unsafe impl Encode for BlockPointer {
    const CODE: &'static str = "@?";
}
