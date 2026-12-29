//! A text never seen before allocates nothing in Organza once the page is warm: its shape, its key in the shape
//! cache, its glyphs and the text of the node all use memory that an earlier text gave back. The test counts every
//! allocation that Rust makes on its thread. HarfBuzz has a heap of its own, which only a text that the fast path
//! does not take asks for anything.

#![cfg(target_os = "linux")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::backtrace::Backtrace;
use std::cell::{Cell, RefCell};

use organza::text::TextBackend;
use organza::{El, NodeId, Slot, Ui, VirtualList, div, size, text};
use organza_linux::{Renderer, Text};

thread_local! {
    /// Blocks made or made larger.
    static TAKEN: Cell<usize> = const { Cell::new(0) };
    /// Whether the next block says where it was taken.
    static IS_WATCHED: Cell<bool> = const { Cell::new(false) };
    /// Where the first blocks of the warm frames were taken.
    static PLACES: RefCell<Vec<Backtrace>> = const { RefCell::new(Vec::new()) };
}

/// How many blocks say where they were taken.
const MOST_PLACES: usize = 4;

struct Counting;

fn count() {
    let taken = TAKEN.try_with(|c| c.replace(c.get() + 1));
    // What is taken meanwhile is taken for the answer.
    if let (Ok(taken), Ok(true)) = (taken, IS_WATCHED.try_with(|is| is.replace(false))) {
        let place = Backtrace::force_capture();
        PLACES.with_borrow_mut(|places| places.push(place));
        TAKEN.set(taken + 1);
        IS_WATCHED.set(has_room());
    }
}

fn has_room() -> bool {
    PLACES.with_borrow(|places| places.len() < MOST_PLACES)
}

/// Runs a part of a frame, whose blocks say where they were taken if the frame is warm.
fn watched(is_warm: bool, work: impl FnOnce()) {
    IS_WATCHED.set(is_warm && has_room());
    work();
    IS_WATCHED.set(false);
}

// SAFETY: each call goes to the system allocator unchanged. The count is a plain cell of the thread and allocates
// nothing. The place of a block is kept in other blocks, which are not asked for theirs.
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

/// Words in several scripts, some with emoji. The number has 6 digits all through the test, so each word keeps its
/// length: a text that moves to a larger room makes a few misses grow their spare until those of that room come back.
fn greeting(n: usize) -> String {
    let words = [
        "\u{41f}\u{440}\u{438}\u{432}\u{435}\u{442}",
        "\u{4e16}\u{754c}",
        "\u{645}\u{631}\u{62d}\u{628}\u{627}",
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd}",
        "\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}",
        "\u{1f44b}\u{1f3fd}",
        "caf\u{e9}",
    ];
    format!("{} {}", words[n % words.len()], 100_000 + n)
}

/// The blocks taken in each measured frame by `labels` labels, each set to `make(n)` for an `n` never used before.
fn labels_set_to(backend: Box<dyn TextBackend>, labels: usize, make: fn(usize) -> String) -> Vec<usize> {
    let slots: Vec<Slot> = (0..labels).map(|_| Slot::default()).collect();
    let rows: Vec<El> = slots
        .chunks(8)
        .map(|row| {
            let cell = |s: &Slot| div().w(90.).overflow_hidden().whitespace_nowrap().child(text("0.000").slot(s));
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
        watched(frame >= WARM, || {
            for (&id, t) in ids.iter().zip(&texts) {
                ui.set_text(id, t);
            }
            ui.prepare();
        });
        if frame >= WARM {
            frames.push(taken() - before);
        }
    }
    frames
}

/// The blocks Organza took in each measured frame of a virtual list of rows with 8 texts each, scrolled by one row
/// a frame. One row is mounted and one removed in each frame, and almost every text in the new row is new. The
/// blocks the app takes to build its rows are left out.
fn rows_with_new_texts(backend: Box<dyn TextBackend>) -> Vec<usize> {
    const ROW: f32 = 32.;
    let body = Slot::default();
    let mut ui = ui(backend, div().size_full().child(div().h(600.).overflow_y_scroll().slot(&body)));
    let body = body.get().unwrap();
    let mut list = VirtualList::new(&mut ui, body, 100_000, ROW);
    let in_app = Cell::new(0);
    let mut build = |_: &mut Ui, i: usize| {
        let before = taken();
        let is_watched = IS_WATCHED.replace(false);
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
        let cell = |t: String| div().w(90.).px(12.).overflow_hidden().whitespace_nowrap().child(t);
        let row = div().flex_row().w_full().h(ROW).layer().children(texts.into_iter().map(cell));
        in_app.set(in_app.get() + taken() - before);
        IS_WATCHED.set(is_watched);
        row
    };
    list.update(&mut ui, &mut build);
    ui.prepare();
    let mut frames = Vec::new();
    for frame in 1..=WARM + MEASURED {
        let before = (taken(), in_app.get());
        watched(frame > WARM, || {
            ui.scroll_to(body, frame as f32 * ROW);
            list.update(&mut ui, &mut build);
            ui.prepare();
        });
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
    let which: Vec<usize> = (0..frames.len()).filter(|&frame| frames[frame] > 0).collect();
    let places = PLACES.with_borrow(|places| places.iter().map(|place| format!("{place}\n")).collect::<String>());
    assert_eq!(total, 0, "{what}: blocks were taken in the warm frames {which:?}, the first of them at\n{places}");
}

fn system_text() -> Box<dyn TextBackend> {
    Box::new(Text::new(&Renderer::new().unwrap()))
}

#[test]
fn labels_set_to_new_simple_texts_take_nothing_once_warm() {
    for labels in [8, 40] {
        let frames = labels_set_to(system_text(), labels, price);
        assert_nothing_taken(&format!("{labels} labels"), &frames);
    }
}

#[test]
fn rows_of_new_texts_that_scroll_in_and_out_take_nothing_once_warm() {
    assert_nothing_taken("rows", &rows_with_new_texts(system_text()));
}

#[test]
fn labels_set_to_new_texts_in_other_scripts_take_nothing_once_warm() {
    assert_nothing_taken("40 labels in other scripts", &labels_set_to(system_text(), 40, greeting));
}
