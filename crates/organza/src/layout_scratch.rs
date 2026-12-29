//! The working memory of the layout. It belongs to the [`Ui`](crate::Ui) and is used again by every pass, so a pass
//! over a page that was laid out before allocates nothing.
//!
//! The layout of a box runs inside the layout of the box around it. Each pushes its items on top of the stacks,
//! names them by their index, and cuts the stacks back to where they were before it returns.

use std::ops::{Deref, DerefMut};

use crate::block_layout::BlockItem;
use crate::flex_layout::{FlexItem, FlexLine};
use crate::grid_layout::GridLists;
use crate::layout_types::Candidate;

/// Passes in a row that must need a quarter of the room or less before the rest is given back.
const QUIET_PASSES: u8 = 64;
/// Room for this many entries is never given back for being too much.
const SMALL: usize = 8;
/// Above this many bytes, the room a pass took is given back at once, unless one of the last passes took as much.
const ONCE_BYTES: usize = 64 << 10;

/// Decides when a list that is used by every pass gives room back.
#[derive(Clone, Copy, Default)]
pub(crate) struct Keeper {
    /// The most entries since the passes began to need little of the room.
    recent: usize,
    quiet: u8,
    /// The passes left in which a need for much room counts as coming again.
    again: u8,
}

impl Keeper {
    /// Called once after each pass, with the most entries the pass had and the room of the list for entries of `bytes`.
    /// Returns the room to keep, if the list must give some back.
    pub fn settle(&mut self, used: usize, room: usize, bytes: usize) -> Option<usize> {
        let again = self.again > 0;
        self.again = self.again.saturating_sub(1);
        if room > SMALL.max(used.saturating_mul(4)) {
            self.recent = self.recent.max(used);
            self.quiet += 1;
            if self.quiet < QUIET_PASSES {
                return None;
            }
            let keep = self.recent.next_multiple_of(SMALL);
            (self.quiet, self.recent) = (0, 0);
            return Some(keep);
        }
        (self.quiet, self.recent) = (0, 0);
        if room * bytes <= ONCE_BYTES {
            return None;
        }
        self.again = QUIET_PASSES;
        if again { None } else { Some(SMALL) }
    }
}

/// A list that keeps its room between the passes, as long as the passes need it.
pub(crate) struct Stack<T> {
    list: Vec<T>,
    /// The most entries of this pass, as far as the list was cut back or had room made for them.
    peak: usize,
    keeper: Keeper,
}

impl<T> Default for Stack<T> {
    fn default() -> Self {
        Self { list: Vec::new(), peak: 0, keeper: Keeper::default() }
    }
}

impl<T> Deref for Stack<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.list
    }
}

impl<T> DerefMut for Stack<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        &mut self.list
    }
}

impl<T> Stack<T> {
    /// Removes the entries from `len` on, and notes how many there were.
    pub fn cut(&mut self, len: usize) {
        self.peak = self.peak.max(self.list.len());
        self.list.truncate(len);
    }

    /// Removes all the entries, and notes how many there were. It stands in for `Vec::clear`, which would not.
    pub fn clear(&mut self) {
        self.cut(0);
    }

    /// Makes room for `more` entries. The room counts as needed in this pass, also where fewer entries come.
    pub fn reserve(&mut self, more: usize) {
        self.peak = self.peak.max(self.list.len() + more);
        self.list.reserve(more);
    }

    /// The bytes of the room.
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.list.capacity() * size_of::<T>()
    }

    /// Gives back the room the last passes did not need. Called once after each pass.
    pub fn settle(&mut self) {
        let used = self.peak.max(self.list.len());
        self.peak = 0;
        if let Some(keep) = self.keeper.settle(used, self.list.capacity(), size_of::<T>()) {
            self.list.shrink_to(keep);
        }
    }
}

/// The sets of lists for the grids, one for each grid inside another. Each list of a set is in use at the same time
/// as the others, so a grid takes a whole set out and puts it back.
#[derive(Default)]
pub(crate) struct GridPool {
    /// The sets nobody uses, that of the outermost grid last. A set is on the heap, so that a grid, whose layout runs
    /// inside that of another one, does not carry it on the call stack.
    free: Vec<GridLists>,
    /// The sets in use, and the most there were in this pass.
    taken: usize,
    peak: usize,
    keeper: Keeper,
}

impl GridPool {
    pub fn take(&mut self) -> GridLists {
        self.taken += 1;
        self.peak = self.peak.max(self.taken);
        self.free.pop().unwrap_or_default()
    }

    /// Takes a set back. Its lists are emptied, so that they note how many entries this grid had.
    pub fn put(&mut self, mut lists: GridLists) {
        lists.clear();
        self.taken -= 1;
        self.free.push(lists);
    }

    fn settle(&mut self) {
        self.free.iter_mut().for_each(GridLists::settle);
        // No grid is being laid out between two passes. A layout that a panic ended did not put its sets back.
        self.taken = 0;
        let used = std::mem::take(&mut self.peak);
        if let Some(keep) = self.keeper.settle(used, self.free.len(), GridLists::BYTES) {
            // The sets of the deepest grids come first, and they are the ones not needed.
            self.free.drain(..self.free.len().saturating_sub(keep));
            self.free.shrink_to(keep);
        }
    }

    /// The bytes of the sets and their lists.
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.free.capacity() * size_of::<GridLists>() + self.free.iter().map(GridLists::bytes).sum::<usize>()
    }

    /// How many sets are kept.
    #[cfg(test)]
    pub fn sets(&self) -> usize {
        self.free.len()
    }
}

/// The working memory of all the layouts of a pass.
#[derive(Default)]
pub(crate) struct Scratch {
    pub flex_items: Stack<FlexItem>,
    pub flex_lines: Stack<FlexLine>,
    pub block_items: Stack<BlockItem>,
    /// The boxes out of the flow that look for the box that places them. A node that answers leaves its own
    /// on top, as many as its answer says. Whoever asked takes them over or cuts them off.
    pub candidates: Stack<Candidate>,
    /// The boxes out of the flow that the node being laid out places.
    pub placed: Stack<Candidate>,
    /// The boxes that the answers kept by a node handed up, while the node is asked again.
    pub asked: Stack<Candidate>,
    pub grids: GridPool,
    /// Whether the answer being worked out may be another one when an open height is the other one: `MinContent`
    /// where it is `MaxContent`, or the other way round.
    pub tells_open: bool,
    /// Keeps each question whole, so that no two different ones share an answer. The tests compare with it.
    #[cfg(test)]
    pub whole_questions: bool,
    /// Texts give no baseline, as in the pages recorded from Taffy, where the bottom of a text stood for it.
    #[cfg(test)]
    pub texts_without_baseline: bool,
}

impl Scratch {
    pub fn settle(&mut self) {
        self.flex_items.settle();
        self.flex_lines.settle();
        self.block_items.settle();
        self.candidates.settle();
        self.placed.settle();
        self.asked.settle();
        self.grids.settle();
    }
}
