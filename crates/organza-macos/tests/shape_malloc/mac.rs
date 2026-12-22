//! Every `malloc` of the system that shaping a text takes, Core Text's own among them, counted through the system's
//! `malloc_logger` hook on the thread of the test. Once warm, a new text of simple characters takes none. Texts of
//! other scripts still take Core Text's, and the counts are printed.
//!
//! The test runs on its own main thread (`harness = false`): the hook is set before any other thread exists, and the
//! checks run one after the other, so no other check is counted with one.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use organza::text::{FontSpec, ShapedRun, TextBackend};
use organza_macos::{CoreText, Renderer};

/// What the system calls for each block: the kind of call, its zone, its arguments, its answer and the frames to skip.
type Logger = unsafe extern "C" fn(u32, usize, usize, usize, usize, u32);

unsafe extern "C" {
    /// `malloc_logger` of `libsystem_malloc`: when set, every allocation and free of every thread calls it.
    static mut malloc_logger: Option<Logger>;
    fn pthread_self() -> usize;
}

/// The kind bit of a call that makes a block. A `realloc` has it too.
const ALLOCATES: u32 = 2;

/// Blocks made on the counted thread.
static MADE: AtomicUsize = AtomicUsize::new(0);
/// The thread counted, 0 when none.
static COUNTED: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn log(kind: u32, _zone: usize, _a: usize, _b: usize, _answer: usize, _skip: u32) {
    // SAFETY: `pthread_self` only reads the thread's own pointer, and allocates nothing.
    if kind & ALLOCATES != 0 && COUNTED.load(Ordering::Relaxed) == unsafe { pthread_self() } as u64 {
        MADE.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn main() {
    // SAFETY: no other thread exists yet to read the hook while it is written. It stays set: a plain function that
    // only touches atomics.
    unsafe { malloc_logger = Some(log) };
    a_new_simple_text_takes_no_malloc_once_warm();
    texts_of_other_scripts_take_core_texts_mallocs();
}

/// The blocks that `f` makes on this thread.
fn mallocs(f: impl FnOnce()) -> usize {
    MADE.store(0, Ordering::Relaxed);
    // SAFETY: `pthread_self` only reads the thread's own pointer.
    COUNTED.store(unsafe { pthread_self() } as u64, Ordering::Relaxed);
    f();
    COUNTED.store(0, Ordering::Relaxed);
    MADE.load(Ordering::Relaxed)
}

/// A tiny xorshift generator, so that a failing text can be made again from its seed.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Texts of the kinds a table of quotes shows: prices, changes, volumes, times, codes and names.
fn quote(rng: &mut Rng) -> String {
    let names = ["Pacific Bank", "Golden Energy", "Northern Motors", "Atlas Holdings", "Orion Networks", "Офис"];
    match rng.below(7) {
        0 => format!("{}.{:02}", rng.below(10_000), rng.below(100)),
        1 => format!("{:+}.{:02}%", rng.below(20) as i64 - 10, rng.below(100)),
        2 => format!("{},{:03}", 1 + rng.below(999), rng.below(1000)),
        3 => format!("{:02}:{:02}", rng.below(24), rng.below(60)),
        4 => format!("S{:04}", rng.below(10_000)),
        5 => format!("{} {}", names[rng.below(names.len())], rng.below(1000)),
        _ => format!("{}.{}M shares", rng.below(1000), rng.below(100)),
    }
}

/// A run with room for any text of the test, as a spare of the shape cache has.
fn spare() -> ShapedRun {
    ShapedRun { glyphs: Vec::with_capacity(256), ..ShapedRun::default() }
}

fn a_new_simple_text_takes_no_malloc_once_warm() {
    let renderer = Renderer::new().unwrap();
    let mut t = CoreText::new(&renderer);
    let faces = [
        t.font(&FontSpec::default()),
        t.font(&FontSpec { weight: 600, ..FontSpec::default() }),
        t.font(&FontSpec { tabular: true, ..FontSpec::default() }),
        t.font(&FontSpec { family: Some("Menlo".into()), ..FontSpec::default() }),
    ];
    let mut run = spare();
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    for _ in 0..12_000 {
        let text = quote(&mut rng);
        for &face in &faces {
            for size in [12., 14.] {
                t.shape_into(face, size, &text, &mut run);
            }
        }
    }
    let texts: Vec<String> = (0..500).map(|_| quote(&mut rng)).collect();
    let mut taken = Vec::new();
    for text in &texts {
        for &face in &faces {
            for size in [12., 14.] {
                let n = mallocs(|| t.shape_into(face, size, text, &mut run));
                if n > 0 {
                    taken.push((text.clone(), face, size, n));
                }
            }
        }
    }
    eprintln!("{} new texts in {} faces at 2 sizes: {} took a malloc", texts.len(), faces.len(), taken.len());
    assert!(taken.is_empty(), "{:?}", &taken[..taken.len().min(12)]);
}

/// The mallocs of texts that go to Core Text, each new: a base with a number no text had before.
fn texts_of_other_scripts_take_core_texts_mallocs() {
    let renderer = Renderer::new().unwrap();
    let mut t = CoreText::new(&renderer);
    let face = t.font(&FontSpec::default());
    let mut run = spare();
    let bases =
        ["Hi \u{1F44B}\u{1F3FD} team \u{1F389}", "مرحبا بالعالم", "नमस्ते दुनिया", "שלום עולם", "Hello 世界", "12:30"];
    for (i, base) in bases.iter().enumerate() {
        for k in 0..50 {
            t.shape_into(face, 13., &format!("{base} {}", 1000 * i + k), &mut run);
        }
    }
    for (i, base) in bases.iter().enumerate() {
        let mut counts: Vec<usize> = (0..9)
            .map(|k| {
                let text = format!("{base} {}", 1000 * i + 500 + k);
                mallocs(|| t.shape_into(face, 13., &text, &mut run))
            })
            .collect();
        counts.sort_unstable();
        eprintln!("{base:?}: {} mallocs (median of 9 new texts; least {}, most {})", counts[4], counts[0], counts[8]);
    }
}
