//! An allocator that gives large blocks back to the kernel at once.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::c_void;
use std::ptr::null_mut;

/// Blocks of this many bytes and more are mapped from the kernel.
const LARGE: usize = 1 << 20;

/// The smallest page of a Mac. A mapping is aligned to it at least.
const PAGE: usize = 4096;

const PROT_READ_WRITE: i32 = 0x1 | 0x2;
const MAP_PRIVATE_ANON: i32 = 0x0002 | 0x1000;

unsafe extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
}

/// The system's allocator, but a block of 1 MiB or more is mapped from the
/// kernel and unmapped when it is freed. The system's own keeps freed large
/// blocks for later, and they count as the app's memory for as long as it
/// runs: a closed page of 40 000 nodes can leave more than 70 MB there.
///
/// It is for the whole app, so the app turns it on:
///
/// ```
/// #[global_allocator]
/// static ALLOC: organza_macos::PageAlloc = organza_macos::PageAlloc;
/// # fn main() {}
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct PageAlloc;

/// Whether a block of `layout` is mapped. Only the layout decides, so that a
/// block is freed the way it was made.
fn is_mapped(layout: Layout) -> bool {
    layout.size() >= LARGE && layout.align() <= PAGE
}

/// A new mapping of `size` bytes, all zero, or null when there is no room.
fn map(size: usize) -> *mut u8 {
    // SAFETY: an anonymous mapping at an address the kernel picks touches no other memory.
    let at = unsafe { mmap(null_mut(), size, PROT_READ_WRITE, MAP_PRIVATE_ANON, -1, 0) };
    // `MAP_FAILED` is -1.
    if at.addr() == usize::MAX { null_mut() } else { at.cast() }
}

// SAFETY: a mapped block is `size` bytes of its own, aligned to a page, which is enough for its layout, and
// stays until `dealloc` gets the same layout. Every other block is the system allocator's. Nothing here unwinds.
unsafe impl GlobalAlloc for PageAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's promise is passed on.
        if is_mapped(layout) { map(layout.size()) } else { unsafe { System.alloc(layout) } }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's promise is passed on. A new mapping is zero.
        if is_mapped(layout) { map(layout.size()) } else { unsafe { System.alloc_zeroed(layout) } }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if is_mapped(layout) {
            // SAFETY: `ptr` is the start of a mapping of this size, and the caller gives it up.
            unsafe { munmap(ptr.cast(), layout.size()) };
        } else {
            // SAFETY: the block came from the system allocator with this layout.
            unsafe { System.dealloc(ptr, layout) };
        }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller promises that `new_size` fits a layout of this alignment.
        let new = unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) };
        if !is_mapped(layout) && !is_mapped(new) {
            // SAFETY: the block came from the system allocator, and stays there.
            return unsafe { System.realloc(ptr, layout, new_size) };
        }
        // SAFETY: `new_size` is not 0, by the caller's promise.
        let to = unsafe { self.alloc(new) };
        if !to.is_null() {
            // SAFETY: both blocks have this many bytes, and the new one is its own.
            unsafe {
                ptr.copy_to_nonoverlapping(to, layout.size().min(new_size));
                self.dealloc(ptr, layout);
            }
        }
        to
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(size: usize) -> Layout {
        Layout::from_size_align(size, 8).unwrap()
    }

    #[test]
    fn a_block_keeps_its_bytes_as_it_grows_and_shrinks_across_the_limit() {
        let sizes = [100, LARGE - 1, LARGE, 5 * LARGE + 3, LARGE + 1, LARGE - 8, 64];
        // SAFETY: each block is used within its size and freed with its layout.
        unsafe {
            let mut at = PageAlloc.alloc(layout(sizes[0]));
            let mut size = sizes[0];
            at.write_bytes(7, size);
            for next in sizes {
                at = PageAlloc.realloc(at, layout(size), next);
                assert!(!at.is_null());
                let kept = size.min(next);
                assert!(std::slice::from_raw_parts(at, kept).iter().all(|&b| b == 7), "{size} to {next}");
                at.write_bytes(7, next);
                size = next;
            }
            PageAlloc.dealloc(at, layout(size));
        }
    }

    #[test]
    fn zeroed_blocks_are_zero_and_aligned_ones_are_aligned() {
        for (size, align) in [(64, 8), (LARGE, 8), (2 * LARGE, PAGE), (2 * LARGE, 1 << 16)] {
            let layout = Layout::from_size_align(size, align).unwrap();
            // SAFETY: the block is read within its size and freed with its layout.
            unsafe {
                let at = PageAlloc.alloc_zeroed(layout);
                assert!(!at.is_null() && at.addr().is_multiple_of(align));
                assert!(std::slice::from_raw_parts(at, size).iter().all(|&b| b == 0));
                PageAlloc.dealloc(at, layout);
            }
        }
    }
}
