//! A frame of a page that was drawn before allocates nothing in the renderer:
//! neither when nothing changed, nor when a colour did.
#![cfg(target_os = "linux")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use organza::text::FakeText;
use organza::{Slot, Ui, div, rgb, size};
use organza_linux::Renderer;

/// Counts the allocations of the thread that turned it on.
struct Counting;

thread_local! {
    static COUNT: Cell<Option<usize>> = const { Cell::new(None) };
}

fn count() {
    let _ = COUNT.try_with(|count| count.set(count.get().map(|n| n + 1)));
}

// SAFETY: every call goes on to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: as above.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: as above.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        // SAFETY: as above.
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// What a frame changes on the page, by its number.
type Change<'a> = &'a dyn Fn(&mut Ui, u32);

#[test]
fn a_warm_frame_allocates_nothing() {
    // SAFETY: no other thread of the test looks at the environment. What changed is
    // found by code that allocates, and only a machine with no GPU looks for it.
    unsafe { std::env::set_var("ORGANZA_PARTIAL_REDRAW", "0") };
    let mut renderer = Renderer::new().expect("a renderer");
    let (square, faded) = (Slot::default(), Slot::default());
    let mut page = div().size_full().bg(rgb(0xffffff));
    for n in 0..500 {
        page = page.child(div().h(2.).bg(rgb(n * 0x010203)));
    }
    let card = div().w(30.).h(30.).bg(rgb(0x204060)).rounded(6.).slot(&square);
    page = page.child(div().layer().slot(&faded).child(card));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 200.), 1., page);
    let mut frame = |change: Change<'_>, n: u32| {
        change(&mut ui, n);
        ui.prepare();
        COUNT.set(Some(0));
        renderer.draw_offscreen(&ui, 200, 200).expect("a frame");
        COUNT.take().expect("the count")
    };
    let (square, faded) = (square.get().expect("a node"), faded.get().expect("a node"));
    let still = |_: &mut Ui, _: u32| {};
    let coloured = |ui: &mut Ui, n: u32| ui.set_bg(square, rgb(n * 0x050301));
    let moved = |ui: &mut Ui, n: u32| ui.set_paint(faded, |p| p.opacity = 1. - n as f32 / 100.);
    let changes: [(&str, Change<'_>); 3] = [("nothing", &still), ("a colour", &coloured), ("a call", &moved)];
    for (name, change) in changes {
        for n in 0..20 {
            let count = frame(change, n);
            assert!(n < 4 || count == 0, "{count} allocations in frame {n} that changes {name}");
        }
    }
}
