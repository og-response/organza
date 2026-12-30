//! The layout cache of one node. It keeps the questions the parent asked the
//! node and the answers the node gave. A size measurement is kept as its size
//! only, which is the whole answer a parent can use. Of the final layouts, the
//! last one is kept inline and answers the next question of its kind: its run
//! placed the children. Up to three older final layouts are kept too, so that a
//! pass can ask them again.

use crate::layout_types::{
    AvailableSpace, Candidate, LayoutInput, LayoutOutput, Line, RequestedAxis, RunMode, SizingMode,
};
use crate::style::Size;

const MEASURES: usize = 9;
/// Room for measurements is made two at a time: most nodes are asked one or two.
const MEASURE_STEP: usize = 2;
/// Final layouts kept: the last one and up to this many older ones.
const FINALS: usize = 4;

/// The bits of "no known size" in a known dimension. Like the two below, a NaN
/// that [`number_bits`] gives for no number.
const NONE_BITS: u32 = 0x7fff_fffd;
/// The bits of `AvailableSpace::MinContent`.
const MIN_CONTENT_BITS: u32 = 0x7fff_fffe;
/// The bits of `AvailableSpace::MaxContent`.
const MAX_CONTENT_BITS: u32 = 0x7fff_ffff;
/// The bits of an open height that made no difference: `MinContent` and `MaxContent` give the same answer.
const ANY_OPEN_BITS: u32 = 0x7fff_fffc;

/// A layout question in 32 bytes. Its floats are kept as bits, so that
/// [`Question::input`] gives back the exact [`LayoutInput`] it came from.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Question {
    known: [u32; 2],
    parent: [u32; 2],
    available: [u32; 2],
    definite: [bool; 2],
    margins: [bool; 2],
    axis: RequestedAxis,
    inherent: bool,
}

impl Question {
    fn new(input: &LayoutInput) -> Self {
        let (k, p, a) = (input.known_dimensions, input.parent_size, input.available_space);
        Self {
            known: [opt_bits(k.width), opt_bits(k.height)],
            parent: [opt_bits(p.width), opt_bits(p.height)],
            available: [avail_bits(a.width), avail_bits(a.height)],
            definite: [input.known_dimensions_are_definite.width, input.known_dimensions_are_definite.height],
            margins: [input.vertical_margins_are_collapsible.start, input.vertical_margins_are_collapsible.end],
            axis: input.axis,
            inherent: matches!(input.sizing_mode, SizingMode::InherentSize),
        }
    }

    fn input(&self, run_mode: RunMode) -> LayoutInput {
        LayoutInput {
            run_mode,
            sizing_mode: if self.inherent { SizingMode::InherentSize } else { SizingMode::ContentSize },
            axis: self.axis,
            known_dimensions: Size { width: opt_from(self.known[0]), height: opt_from(self.known[1]) },
            known_dimensions_are_definite: Size { width: self.definite[0], height: self.definite[1] },
            parent_size: Size { width: opt_from(self.parent[0]), height: opt_from(self.parent[1]) },
            available_space: Size { width: avail_from(self.available[0]), height: avail_from(self.available[1]) },
            vertical_margins_are_collapsible: Line { start: self.margins[0], end: self.margins[1] },
        }
    }

    /// Whether this kept question gives the same known size or available space on both axes as `asked`.
    fn same_space(&self, asked: &Self) -> bool {
        self.known == asked.known
            && (self.known[0] != NONE_BITS || self.available[0] == asked.available[0])
            && (self.known[1] != NONE_BITS
                || self.available[1] == asked.available[1]
                || (self.available[1] == ANY_OPEN_BITS && asked.offers_open_height()))
    }

    /// Whether the height is not known, and the room for it is `MinContent` or `MaxContent`.
    fn offers_open_height(&self) -> bool {
        self.known[1] == NONE_BITS && matches!(self.available[1], MIN_CONTENT_BITS | MAX_CONTENT_BITS)
    }

    /// Whether a known dimension counts as definite on an axis. An axis with no known size always does.
    fn definite_on(&self, i: usize) -> bool {
        self.definite[i] || self.known[i] == NONE_BITS
    }

    fn same_definite(&self, other: &Self) -> bool {
        (0..2).all(|i| self.definite_on(i) == other.definite_on(i))
    }
}

/// The bits of a number. A sum of huge sizes can be a NaN, with any of many bit
/// patterns. All of them are kept as one, so none is taken for a size that is not known.
fn number_bits(v: f32) -> u32 {
    if v.is_nan() { f32::NAN.to_bits() } else { v.to_bits() }
}

fn opt_bits(v: Option<f32>) -> u32 {
    v.map_or(NONE_BITS, number_bits)
}

fn opt_from(bits: u32) -> Option<f32> {
    (bits != NONE_BITS).then(|| f32::from_bits(bits))
}

fn avail_bits(a: AvailableSpace) -> u32 {
    match a {
        AvailableSpace::Definite(v) => number_bits(v),
        AvailableSpace::MinContent => MIN_CONTENT_BITS,
        AvailableSpace::MaxContent => MAX_CONTENT_BITS,
    }
}

fn avail_from(bits: u32) -> AvailableSpace {
    match bits {
        MIN_CONTENT_BITS => AvailableSpace::MinContent,
        MAX_CONTENT_BITS | ANY_OPEN_BITS => AvailableSpace::MaxContent,
        _ => AvailableSpace::Definite(f32::from_bits(bits)),
    }
}

/// The sizing mode and the collapsible margins. All entries of one cache share them.
fn mode_of(input: &LayoutInput) -> u8 {
    let m = input.vertical_margins_are_collapsible;
    u8::from(matches!(input.sizing_mode, SizingMode::InherentSize)) | u8::from(m.start) << 1 | u8::from(m.end) << 2
}

/// A layout question as the cache looks for it.
pub(crate) struct Key {
    question: Question,
    run_mode: RunMode,
    mode: u8,
}

impl Key {
    pub fn new(input: &LayoutInput) -> Self {
        Self { question: Question::new(input), run_mode: input.run_mode, mode: mode_of(input) }
    }
}

struct Measure {
    question: Question,
    size: Size<f32>,
    recent: bool,
}

struct Final {
    question: Question,
    output: LayoutOutput,
}

/// An answer the cache held, to be asked for again.
pub(crate) enum Answer {
    /// The size of a measurement. It is the whole answer: `LayoutOutput::from_outer_size` of it.
    Size(Size<f32>),
    /// A final layout, whole.
    Output(LayoutOutput),
}

/// A question the cache held, and the answer given to it.
pub(crate) struct Asked {
    pub input: LayoutInput,
    pub answer: Answer,
    /// Whether the answer was for both open heights, and `input` has one of them.
    pub any_open: bool,
}

impl Asked {
    fn new(question: &Question, run_mode: RunMode, answer: Answer) -> Self {
        Self { input: question.input(run_mode), answer, any_open: question.available[1] == ANY_OPEN_BITS }
    }
}

/// An answer from the cache.
#[derive(Debug, PartialEq)]
pub(crate) struct Kept {
    pub output: LayoutOutput,
    /// Whether the height was open and the answer is for the one that was asked only.
    pub tells_open: bool,
}

impl Kept {
    fn new(kept: &Question, asked: &Question, output: LayoutOutput) -> Self {
        Self { output, tells_open: kept.available[1] != ANY_OPEN_BITS && asked.offers_open_height() }
    }
}

/// The cache of one node. `forgot` is set when an answer was given that the
/// cache does not keep any more, so the parent cannot be checked against it.
pub(crate) struct LayoutCache {
    measures: Vec<Measure>,
    last: Option<Final>,
    more: Option<Box<More>>,
    next: u8,
    forgot: bool,
    mode: u8,
}

/// What the caches of few nodes hold. The box stays with the node, as the room of its lists does.
#[derive(Default)]
struct More {
    /// The final layouts before `last`, oldest first.
    older: Vec<Final>,
    /// The boxes out of the flow that the final layouts handed up: those of `older` in its order, then those of `last`.
    candidates: Vec<Candidate>,
}

impl More {
    fn remove_older(&mut self, i: usize) {
        let from: u32 = self.older[..i].iter().map(|f| f.output.candidates).sum();
        let removed = self.older.remove(i);
        self.candidates.drain(from as usize..(from + removed.output.candidates) as usize);
    }
}

impl Default for LayoutCache {
    fn default() -> Self {
        Self::new()
    }
}

impl LayoutCache {
    pub(crate) const fn new() -> Self {
        Self { measures: Vec::new(), last: None, more: None, next: 0, forgot: false, mode: 0 }
    }

    /// The answer kept for the question, if one is. Only the last final layout
    /// answers. A measurement answers any question it was made for on the axis
    /// asked, with the same parent size. When the node measures `both_axes` whatever it is asked, it answers on the
    /// other axis too, and is then kept as one the parent relies on for both. The boxes the answer hands up go on top
    /// of `candidates`.
    pub(crate) fn get(&mut self, key: &Key, both_axes: bool, candidates: &mut Vec<Candidate>) -> Option<Kept> {
        if self.mode != key.mode {
            return None;
        }
        let q = &key.question;
        match key.run_mode {
            RunMode::PerformLayout => {
                let last = self.last.as_ref()?;
                if !same_key(&last.question, q) {
                    return None;
                }
                if last.output.candidates > 0
                    && let Some(more) = &self.more
                {
                    let from = more.candidates.len() - last.output.candidates as usize;
                    candidates.extend_from_slice(&more.candidates[from..]);
                }
                Some(Kept::new(&last.question, q, last.output))
            }
            RunMode::ComputeSize => {
                let m = self.measures.iter_mut().find(|m| measure_hit(&m.question, q, both_axes))?;
                m.recent = true;
                if m.question.axis != q.axis {
                    m.question.axis = RequestedAxis::Both;
                }
                Some(Kept::new(&m.question, q, LayoutOutput::from_outer_size(m.size)))
            }
            RunMode::PerformHiddenLayout => None,
        }
    }

    /// Keeps the answer given to the question. `candidates` are the boxes it hands up. A measurement with margin-collapse
    /// data is not kept, because a hit gives back only the size. Unless the answer `tells_open` heights apart, it is
    /// kept for both of them. Returns whether it is kept for the one asked only.
    pub(crate) fn store(&mut self, key: Key, output: LayoutOutput, tells_open: bool, candidates: &[Candidate]) -> bool {
        debug_assert!(candidates.len() == output.candidates as usize);
        let Key { question: mut q, run_mode, mode } = key;
        if run_mode == RunMode::PerformHiddenLayout {
            return tells_open;
        }
        if self.mode != mode {
            if !self.is_empty() {
                self.forgot = true;
            }
            self.drop_entries();
            self.mode = mode;
        }
        let open = q.offers_open_height();
        if open && !tells_open {
            q.available[1] = ANY_OPEN_BITS;
        }
        match run_mode {
            RunMode::PerformLayout => self.store_final(Final { question: q, output }, candidates),
            RunMode::ComputeSize => self.store_measure(q, output),
            RunMode::PerformHiddenLayout => {}
        }
        open && tells_open
    }

    fn store_measure(&mut self, q: Question, output: LayoutOutput) {
        if output.has_margins() {
            self.forgot = true;
            return;
        }
        if let Some(m) = self.measures.iter_mut().find(|m| same_key(&m.question, &q)) {
            m.size = output.size;
            m.recent = true;
            return;
        }
        if self.measures.len() < MEASURES {
            push_in_steps(&mut self.measures, Measure { question: q, size: output.size, recent: true }, MEASURE_STEP);
            self.next = (self.measures.len() % MEASURES) as u8;
            return;
        }
        let slot = loop {
            let i = self.next as usize;
            if !self.measures[i].recent {
                break i;
            }
            self.measures[i].recent = false;
            self.next = ((i + 1) % MEASURES) as u8;
        };
        self.measures[slot] = Measure { question: q, size: output.size, recent: true };
        self.next = ((slot + 1) % MEASURES) as u8;
        self.forgot = true;
    }

    /// Makes `f` the last final layout. A final layout for the same question
    /// replaces the old one. The oldest is forgotten when the cache is full.
    fn store_final(&mut self, f: Final, candidates: &[Candidate]) {
        // The question of most nodes stays the same, and has no boxes to hand up.
        let replaced = self.last.take_if(|l| same_key(&l.question, &f.question));
        let previous = self.last.replace(f);
        if self.more.is_none() && previous.is_none() && candidates.is_empty() {
            return;
        }
        let more = self.more.get_or_insert_default();
        if let Some(last) = replaced {
            more.candidates.truncate(more.candidates.len() - last.output.candidates as usize);
        } else if let Some(last) = &self.last
            && let Some(i) = more.older.iter().position(|o| same_key(&o.question, &last.question))
        {
            more.remove_older(i);
        }
        if let Some(previous) = previous {
            push_in_steps(&mut more.older, previous, 1);
        }
        while more.older.len() >= FINALS {
            more.remove_older(0);
            self.forgot = true;
        }
        let room = more.candidates.capacity();
        let need = more.candidates.len() + candidates.len();
        if need > room {
            more.candidates.reserve_exact(candidates.len());
        } else if room > 16 * need.max(4) {
            more.candidates.shrink_to(4 * need);
        }
        more.candidates.extend_from_slice(candidates);
    }

    /// Stops the last final layout from answering: a later run moved what it
    /// placed. It is still asked again with the older ones.
    pub(crate) fn outdate_last(&mut self) {
        if let Some(last) = self.last.take() {
            push_in_steps(&mut self.more.get_or_insert_default().older, last, 1);
        }
    }

    /// Takes every question and answer out, in the order they were kept:
    /// measurements, then the final layouts, the last one last. The boxes the
    /// final layouts handed up go to `candidates`, in the same order. The cache is
    /// empty after this, and `forgot` is reset: the next answers start a new round.
    pub(crate) fn take(&mut self, out: &mut Vec<Asked>, candidates: &mut Vec<Candidate>) {
        for m in self.measures.drain(..) {
            out.push(Asked::new(&m.question, RunMode::ComputeSize, Answer::Size(m.size)));
        }
        if let Some(more) = self.more.as_deref_mut() {
            candidates.append(&mut more.candidates);
            for f in more.older.drain(..) {
                out.push(Asked::new(&f.question, RunMode::PerformLayout, Answer::Output(f.output)));
            }
        }
        if let Some(f) = self.last.take() {
            out.push(Asked::new(&f.question, RunMode::PerformLayout, Answer::Output(f.output)));
        }
        self.next = 0;
        self.forgot = false;
    }

    /// Makes the cache as a new one, for a new node in the slot of a freed one. The room of its lists stays.
    pub(crate) fn reset(&mut self) {
        let measures = std::mem::take(&mut self.measures);
        let more = self.more.take();
        *self = Self { measures, more, ..Self::new() };
        self.drop_entries();
    }

    /// Drops every entry. The answers it held are not asked for again.
    pub(crate) fn clear(&mut self) {
        self.drop_entries();
        self.forgot = false;
    }

    /// Drops the entries but keeps their room: a node that is cleared and asked again
    /// in the same pass needs no new allocation.
    fn drop_entries(&mut self) {
        self.measures.clear();
        if let Some(more) = self.more.as_deref_mut() {
            more.older.clear();
            more.candidates.clear();
        }
        self.last = None;
        self.next = 0;
    }

    /// Whether an answer was given that the cache does not keep any more.
    pub(crate) fn forgot(&self) -> bool {
        self.forgot
    }

    /// Whether a final layout is kept.
    pub(crate) fn has_final(&self) -> bool {
        self.last.is_some()
    }

    fn is_empty(&self) -> bool {
        self.measures.is_empty() && self.last.is_none() && self.more.as_ref().is_none_or(|m| m.older.is_empty())
    }

    /// Makes the cache forget that it lost an answer. For tests of the pass.
    #[cfg(test)]
    pub(crate) fn forget(&mut self) {
        self.forgot = true;
    }

    /// Bytes on the heap for the kept entries. Used to check the cache's size.
    #[cfg(test)]
    pub(crate) fn heap_bytes(&self) -> usize {
        let more = self.more.as_ref().map_or(0, |m| {
            size_of::<More>()
                + m.older.capacity() * size_of::<Final>()
                + m.candidates.capacity() * size_of::<Candidate>()
        });
        self.measures.capacity() * size_of::<Measure>() + more
    }
}

/// Whether two questions are the same for a final layout or for storing a measurement.
fn same_key(a: &Question, b: &Question) -> bool {
    a.axis == b.axis && a.parent == b.parent && a.same_space(b) && a.same_definite(b)
}

/// Whether a measurement made for `entry` answers `q`. An entry made for both
/// axes answers either axis, as does any entry of a node that measures `both_axes` each time.
fn measure_hit(entry: &Question, q: &Question, both_axes: bool) -> bool {
    entry.parent == q.parent
        && entry.same_space(q)
        && entry.same_definite(q)
        && (both_axes || entry.axis == RequestedAxis::Both || entry.axis == q.axis)
}

/// Pushes, and makes room for `step` entries at a time instead of doubling, so
/// that a node holds little spare room.
fn push_in_steps<T>(v: &mut Vec<T>, x: T, step: usize) {
    if v.len() == v.capacity() {
        v.reserve_exact(step);
    }
    v.push(x);
}
