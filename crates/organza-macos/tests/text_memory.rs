//! A text never seen before allocates nothing in Organza once the page is warm: its shape, its key in the shape
//! cache, its glyphs and the text of the node all use memory that an earlier text gave back. The test counts every
//! allocation of its thread, so it needs a global allocator. That takes `unsafe`, which the core crate forbids, so
//! the test is here. With Core Text, only Rust's allocations are counted: those of the system's frameworks go to
//! `malloc` directly.

#![cfg(target_os = "macos")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use organza::text::{FakeText, TextBackend};
use organza::{El, NodeId, Slot, Ui, VirtualList, div, size, text};
use organza_macos::{CoreText, Renderer};

thread_local! {
    /// Blocks made or made larger.
    static TAKEN: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

fn count() {
    let _ = TAKEN.try_with(|c| c.set(c.get() + 1));
}

// SAFETY: each call goes to the system allocator unchanged. The count is a plain cell of the thread and allocates
// nothing.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller keeps the rules of `alloc`.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller keeps the rules of `alloc_zeroed`.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if size > layout.size() {
            count();
        }
        // SAFETY: the caller keeps the rules of `realloc`.
        unsafe { System.realloc(at, layout, size) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        // SAFETY: the caller keeps the rules of `dealloc`.
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn taken() -> usize {
    TAKEN.get()
}

/// Frames before the page counts as warm. The shape cache must have filled up to its limit of 8192 entries and
/// given some back: at 7 new texts a frame that takes some 1200 frames.
const WARM: usize = 1500;
/// Frames measured after the warm ones. At 7 new texts a frame, the cache fills up to its limit once more in them,
/// so misses that take spares and misses that drop an old entry are both measured.
const MEASURED: usize = 1200;

fn ui(backend: Box<dyn TextBackend>, root: El) -> Ui {
    Ui::new(backend, size(800., 600.), 1., root)
}

/// Prices of 5 to 9 characters.
fn price(n: usize) -> String {
    format!("{:.3}", n as f64 * 0.017 + 1.)
}

/// Words in other scripts, with emoji: Core Text draws them with fallback fonts. The number has 6 digits all
/// through the test, so each word keeps its length. A text that moves to a larger room, as "مرحبا 99999" does when
/// it becomes "مرحبا 100000", makes a few misses grow their spare until the spares of the larger room come back.
fn greeting(n: usize) -> String {
    let words = ["Привет", "世界", "مرحبا", "שלום", "नमस्ते", "👋🏽", "café"];
    format!("{} {}", words[n % words.len()], 100_000 + n)
}

/// The blocks taken in each measured frame by `labels` labels, each set to a text never seen before in every frame.
fn labels_set_to_new_texts(backend: Box<dyn TextBackend>, labels: usize) -> Vec<usize> {
    labels_set_to(backend, labels, price, El::whitespace_nowrap)
}

/// The blocks taken in each measured frame by `labels` labels of the style that `look` gives, each set to `make(n)`
/// for an `n` never used before.
fn labels_set_to(
    backend: Box<dyn TextBackend>,
    labels: usize,
    make: fn(usize) -> String,
    look: fn(El) -> El,
) -> Vec<usize> {
    let slots: Vec<Slot> = (0..labels).map(|_| Slot::default()).collect();
    let rows: Vec<El> = slots
        .chunks(8)
        .map(|row| {
            let cell = |s: &Slot| look(div().w(90.).overflow_hidden()).child(text(make(0)).slot(s));
            div().flex_row().h(20.).children(row.iter().map(cell))
        })
        .collect();
    let mut ui = ui(backend, div().flex_col().children(rows));
    ui.prepare();
    let ids: Vec<NodeId> = slots.iter().map(|s| s.get().unwrap()).collect();
    let mut frames = Vec::new();
    for frame in 0..WARM + MEASURED {
        let texts: Vec<String> = (0..labels).map(|i| make(frame * labels + i)).collect();
        let before = taken();
        for (&id, t) in ids.iter().zip(&texts) {
            ui.set_text(id, t);
        }
        ui.prepare();
        if frame >= WARM {
            frames.push(taken() - before);
        }
    }
    frames
}

/// The blocks Organza took in each measured frame of a virtual list of rows with 8 texts each, `wide` px wide and of
/// the style that `look` gives, scrolled by one row a frame. One row is mounted and one removed in each frame, and
/// almost every text in the new row is new. The blocks the app takes to build its rows are left out.
fn rows_with_new_texts(backend: Box<dyn TextBackend>, wide: f32, look: fn(El) -> El) -> Vec<usize> {
    const ROW: f32 = 32.;
    let body = Slot::default();
    let mut ui = ui(backend, div().size_full().child(div().h(600.).overflow_y_scroll().slot(&body)));
    let body = body.get().unwrap();
    let mut list = VirtualList::new(&mut ui, body, 100_000, ROW);
    let in_app = Cell::new(0);
    let mut build = |_: &mut Ui, i: usize| {
        let before = taken();
        let texts = [
            (i + 1).to_string(),
            format!("S{i:04}"),
            format!("Company {i}"),
            format!("{:.2}", 10. + i as f64 * 0.37),
            format!("{:+.2}%", (i % 21) as f64 / 10. - 1.),
            format!("{},{:03}", i / 7 + 1, i % 1000),
            format!("{:.2}", 11. + i as f64 * 0.37),
            format!("{:.2}", 9. + i as f64 * 0.37),
        ];
        let cell = |t: String| look(div().w(wide).px(12.).overflow_hidden()).child(t);
        let row = div().flex_row().w_full().h(ROW).layer().children(texts.into_iter().map(cell));
        in_app.set(in_app.get() + taken() - before);
        row
    };
    list.update(&mut ui, &mut build);
    ui.prepare();
    let mut frames = Vec::new();
    for frame in 1..=WARM + MEASURED {
        let before = (taken(), in_app.get());
        ui.scroll_to(body, frame as f32 * ROW);
        list.update(&mut ui, &mut build);
        ui.prepare();
        if frame > WARM {
            frames.push((taken() - before.0) - (in_app.get() - before.1));
        }
    }
    frames
}

fn assert_nothing_taken(what: &str, frames: &[usize]) {
    let total: usize = frames.iter().sum();
    eprintln!(
        "{what}: {total} blocks in {} warm frames, {:.2} a frame",
        frames.len(),
        total as f64 / frames.len() as f64
    );
    assert_eq!(total, 0, "{what}: blocks taken in each warm frame: {frames:?}");
}

#[test]
fn labels_set_to_new_texts_take_nothing_once_warm() {
    for labels in [8, 40] {
        let frames = labels_set_to_new_texts(Box::new(FakeText::default()), labels);
        assert_nothing_taken(&format!("{labels} labels"), &frames);
    }
}

#[test]
fn new_texts_cut_at_their_end_or_in_their_middle_take_nothing_once_warm() {
    // An item of a row is asked first how wide it is when it is not cut.
    let in_a_row = |el: El| el.flex_row().truncate_middle();
    for look in [El::truncate as fn(El) -> El, El::truncate_middle, in_a_row] {
        let long = |n| format!("{} is too long for its box", price(n));
        let frames = labels_set_to(Box::new(FakeText::default()), 8, long, look);
        assert_nothing_taken("8 cut labels", &frames);
    }
}

#[test]
fn rows_of_new_texts_that_scroll_in_and_out_take_nothing_once_warm() {
    let frames = rows_with_new_texts(Box::new(FakeText::default()), 90., El::whitespace_nowrap);
    assert_nothing_taken("rows", &frames);
    let frames = rows_with_new_texts(Box::new(FakeText::default()), 40., El::truncate_middle);
    assert_nothing_taken("rows of texts cut in their middle", &frames);
}

#[test]
fn core_text_shapes_new_texts_with_no_rust_allocation_once_warm() {
    let renderer = Renderer::new().unwrap();
    let frames = labels_set_to_new_texts(Box::new(CoreText::new(&renderer)), 40);
    assert_nothing_taken("Core Text, 40 labels", &frames);
    let frames = rows_with_new_texts(Box::new(CoreText::new(&renderer)), 90., El::whitespace_nowrap);
    assert_nothing_taken("Core Text, rows", &frames);
    let frames = labels_set_to(Box::new(CoreText::new(&renderer)), 40, greeting, El::whitespace_nowrap);
    assert_nothing_taken("Core Text, 40 labels in other scripts", &frames);
}
