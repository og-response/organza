//! The addresses that are defined apart from the text of their links, as `[label]: address`.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use crate::chars::push_folded;
use crate::work;

/// A label that a link was looked up by, and the top block of the link.
struct Asked {
    /// The hash of the label. Two labels with one hash only make a block be read once more.
    label: u64,
    block: TopBlock,
}

/// The place of a top block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct TopBlock {
    /// How many blocks come before it.
    pub index: usize,
    /// Where it starts in the source.
    pub start: usize,
}

/// A label, its address, and the start of the top block that defines it.
type Definition = (Rc<str>, Rc<str>, usize);

#[derive(Default)]
pub(crate) struct Links {
    by_label: HashMap<Rc<str>, Rc<str>>,
    /// The definitions that count, in the order of the source.
    defined: Vec<Definition>,
    asked: Vec<Asked>,
    /// The label that was read last, with its letters in one case and its white space as one space.
    label: String,
}

impl Links {
    /// Defines `label`, unless a definition above does.
    pub fn define(&mut self, label: &str, address: Rc<str>, start: usize) {
        self.read_label(label);
        if !self.by_label.contains_key(self.label.as_str()) {
            let label: Rc<str> = self.label.as_str().into();
            self.by_label.insert(label.clone(), address.clone());
            self.defined.push((label, address, start));
        }
    }

    /// The address of `label`, for a link in `block`.
    pub fn address(&mut self, label: &str, block: TopBlock) -> Option<Rc<str>> {
        self.read_label(label);
        let hash = hash(&self.label);
        if self.asked.last().is_none_or(|a| a.label != hash || a.block != block) {
            self.asked.push(Asked { label: hash, block });
        }
        self.by_label.get(self.label.as_str()).cloned()
    }

    fn read_label(&mut self, label: &str) {
        work::add(label.len());
        self.label.clear();
        for word in label.split_ascii_whitespace() {
            if !self.label.is_empty() {
                self.label.push(' ');
            }
            push_folded(word, &mut self.label);
        }
    }

    /// Forgets what comes from `start` on. Returns the definitions among it.
    pub fn forget_from(&mut self, start: usize) -> Vec<Definition> {
        self.asked.truncate(self.asked.partition_point(|a| a.block.start < start));
        let gone = self.defined.split_off(self.defined.partition_point(|d| d.2 < start));
        work::add(gone.len());
        for (label, ..) in &gone {
            self.by_label.remove(label);
        }
        gone
    }

    /// The first block above `start` with a link that the definitions from `start` on can have changed. They were
    /// `before`.
    pub fn first_changed(&self, before: &[Definition], start: usize) -> Option<TopBlock> {
        let now = &self.defined[self.defined.partition_point(|d| d.2 < start)..];
        let same = before.iter().zip(now).take_while(|(a, b)| (&a.0, &a.1) == (&b.0, &b.1)).count();
        let mut changed: Vec<u64> = before[same..].iter().chain(&now[same..]).map(|d| hash(&d.0)).collect();
        if changed.is_empty() {
            return None;
        }
        changed.sort_unstable();
        work::add(changed.len() + self.asked.len());
        self.asked.iter().find(|a| changed.binary_search(&a.label).is_ok()).map(|a| a.block)
    }
}

fn hash(label: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    label.hash(&mut hasher);
    hasher.finish()
}
