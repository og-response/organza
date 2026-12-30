//! A block: a Rust closure that the system calls. The layout is the one of
//! clang's "Block Implementation Specification", which every framework reads.

use std::ffi::{c_int, c_void};
use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::ptr::NonNull;

use super::message::{Argument, Encode};
use super::rc::{Counted, Retained};
use super::runtime::{Object, called_by_system};
use super::subclass::Received;

// The block runtime is in libSystem, which every program links.
unsafe extern "C-unwind" {
    static _NSConcreteStackBlock: [*const c_void; 32];
    fn _Block_copy(block: *const c_void) -> *mut c_void;
    fn _Block_release(block: *const c_void);
}

/// The block has helpers that copy and dispose of what it captured.
const HAS_COPY_DISPOSE: c_int = 1 << 25;

/// `struct Block_literal`, with the closure as the one captured variable. `invoke` is a function of the block and of
/// what the system passes to it.
#[repr(C)]
struct Literal<F: 'static> {
    isa: *const c_void,
    flags: c_int,
    reserved: c_int,
    invoke: *const c_void,
    descriptor: &'static Descriptor<F>,
    closure: ManuallyDrop<F>,
}

/// `struct Block_descriptor` with the two helpers.
#[repr(C)]
struct Descriptor<F: 'static> {
    reserved: usize,
    size: usize,
    copy: extern "C-unwind" fn(*mut Literal<F>, *const Literal<F>),
    dispose: unsafe extern "C-unwind" fn(*mut Literal<F>),
}

/// A block on the heap that takes one argument, or a pair of them, and answers nothing. It is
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
        extern "C-unwind" fn invoke<A: 'static, F: Fn(A) + 'static>(block: NonNull<Literal<F>>, argument: A) {
            // SAFETY: the system calls the block while it holds a reference to it.
            let block = unsafe { block.as_ref() };
            called_by_system(|| (block.closure)(argument));
        }
        // SAFETY: the function takes the block and the argument that the type names.
        unsafe { heap(closure, invoke::<A, F> as *const c_void) }
    }
}

impl<A: Encode + 'static, B: Encode + 'static> Block<(A, B)> {
    /// The same for a block that takes two arguments.
    pub fn new_pair<F: Fn(A, B) + Send + Sync + 'static>(closure: F) -> Retained<Block<(A, B)>> {
        extern "C-unwind" fn invoke<A: 'static, B: 'static, F: Fn(A, B) + 'static>(
            block: NonNull<Literal<F>>,
            first: A,
            second: B,
        ) {
            // SAFETY: the system calls the block while it holds a reference to it.
            let block = unsafe { block.as_ref() };
            called_by_system(|| (block.closure)(first, second));
        }
        // SAFETY: the function takes the block and the two arguments that the type names.
        unsafe { heap(closure, invoke::<A, B, F> as *const c_void) }
    }
}

/// A block on the heap with `closure`, which `invoke` runs.
///
/// # Safety
///
/// `invoke` is an `extern "C-unwind"` function of a `Literal<F>` and of the arguments of a `Block<A>`.
unsafe fn heap<A, F: 'static>(closure: F, invoke: *const c_void) -> Retained<Block<A>> {
    // The runtime moved the bytes of the block to the heap, the closure among them.
    extern "C-unwind" fn copy<F: 'static>(_to: *mut Literal<F>, _from: *const Literal<F>) {}
    unsafe extern "C-unwind" fn dispose<F: 'static>(block: *mut Literal<F>) {
        // SAFETY: the runtime calls this once, when the last reference is gone.
        called_by_system(|| unsafe { ManuallyDrop::drop(&mut (*block).closure) });
    }
    struct Described<F>(PhantomData<F>);
    impl<F: 'static> Described<F> {
        const DESCRIPTOR: Descriptor<F> =
            Descriptor { reserved: 0, size: size_of::<Literal<F>>(), copy: copy::<F>, dispose: dispose::<F> };
    }
    // `_Block_copy` gives memory aligned to 16 bytes.
    const { assert!(align_of::<F>() <= 16, "a closure in a block is aligned to 16 bytes at most") };
    let literal = Literal {
        isa: (&raw const _NSConcreteStackBlock).cast(),
        flags: HAS_COPY_DISPOSE,
        reserved: 0,
        invoke,
        descriptor: &Described::<F>::DESCRIPTOR,
        closure: ManuallyDrop::new(closure),
    };
    // SAFETY: the literal is a block as the specification has it. It is copied once, and the
    // closure belongs to the copy from here: the one on the stack does not drop it.
    let block = unsafe { Retained::from_owned(_Block_copy((&raw const literal).cast()).cast()) };
    block.expect("no memory for a block")
}

// SAFETY: a block is a pointer, and `BlockPointer` is only made from a live one.
unsafe impl<A> Argument for &Block<A> {
    type Raw = BlockPointer;
    fn raw(self) -> BlockPointer {
        BlockPointer(std::ptr::from_ref(self).cast())
    }
}

// SAFETY: as above, with nil for `None`.
unsafe impl<A> Argument for Option<&Block<A>> {
    type Raw = BlockPointer;
    fn raw(self) -> BlockPointer {
        self.map_or(BlockPointer(std::ptr::null()), Argument::raw)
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

// SAFETY: the pointer is only good for the call, and using it is unsafe.
unsafe impl Received for BlockPointer {
    type Raw = BlockPointer;
    unsafe fn receive(raw: BlockPointer) -> BlockPointer {
        raw
    }
}

impl BlockPointer {
    /// The function of the block.
    ///
    /// # Safety
    ///
    /// The block is live.
    unsafe fn function(self) -> *const c_void {
        // SAFETY: every block begins as a `Literal` does, whatever it captured.
        unsafe { (*self.0.cast::<Literal<()>>()).invoke }
    }

    /// Runs a block of the system that takes nothing.
    ///
    /// # Safety
    ///
    /// The block is live, takes nothing and answers nothing.
    pub unsafe fn run(self) {
        // SAFETY: the caller's promise.
        unsafe { std::mem::transmute::<*const c_void, extern "C-unwind" fn(BlockPointer)>(self.function())(self) }
    }

    /// Runs a block of the system that takes `argument`.
    ///
    /// # Safety
    ///
    /// The block is live, takes one argument of this type and answers nothing.
    pub unsafe fn run_with<A: Encode>(self, argument: A) {
        // SAFETY: the caller's promise.
        unsafe {
            std::mem::transmute::<*const c_void, extern "C-unwind" fn(BlockPointer, A)>(self.function())(self, argument)
        }
    }
}
