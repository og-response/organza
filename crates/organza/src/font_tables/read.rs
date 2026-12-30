//! Reading big-endian numbers out of a table, with every place checked, and the
//! sets of glyphs that the tables are made of.

use std::cell::Cell;
use std::fmt;

use crate::order::{pack, sort_by_key};

/// Why a font gets no fast characters: a table that could not be read, or was
/// read only in part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused {
    /// The tag of the table, such as `"GSUB"`.
    pub table: &'static str,
    /// What was wrong with it.
    pub reason: &'static str,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.table, self.reason)
    }
}

/// The answer of a read that can fail.
pub(super) type Read<T> = Result<T, Refused>;

/// A failure inside a table. The analysis names the table on its way out.
pub(super) const fn fail(reason: &'static str) -> Refused {
    Refused { table: "", reason }
}

pub(super) const PAST_END: &str = "an offset or a count points past the end of the table";

/// Names the table of a failure that has no table yet.
pub(super) fn within<T>(table: &'static str, read: Read<T>) -> Read<T> {
    read.map_err(|e| if e.table.is_empty() { Refused { table, ..e } } else { e })
}

/// How much more reading the analysis may do. A hostile font can point many
/// records at one large table, so the work is counted and not only the bytes.
pub(super) struct Work(Cell<u64>);

/// Enough for the system's fonts a hundred times over: a plan for SF takes about
/// 33,000. Running out takes a fraction of a second.
pub(super) const WORK: u64 = 1 << 22;

impl Work {
    pub fn new(units: u64) -> Work {
        Work(Cell::new(units))
    }

    /// Takes `units` from what is left, or fails when too little is left.
    pub fn spend(&self, units: usize) -> Read<()> {
        let left = self.0.get().checked_sub(units as u64).ok_or(fail("the tables take too long to read"))?;
        self.0.set(left);
        Ok(())
    }

    #[cfg(test)]
    pub fn left(&self) -> u64 {
        self.0.get()
    }
}

/// The bytes of a table from some place on. Every read checks that it stays inside.
#[derive(Clone, Copy)]
pub(super) struct Data<'a>(&'a [u8]);

impl<'a> Data<'a> {
    pub fn new(bytes: &'a [u8]) -> Data<'a> {
        Data(bytes)
    }

    pub fn len(self) -> usize {
        self.0.len()
    }

    fn bytes<const N: usize>(self, at: usize) -> Read<[u8; N]> {
        let end = at.checked_add(N).ok_or(fail(PAST_END))?;
        let slice = self.0.get(at..end).ok_or(fail(PAST_END))?;
        let mut out = [0; N];
        out.copy_from_slice(slice);
        Ok(out)
    }

    pub fn u8(self, at: usize) -> Read<u8> {
        self.0.get(at).copied().ok_or(fail(PAST_END))
    }

    pub fn u16(self, at: usize) -> Read<u16> {
        self.bytes(at).map(u16::from_be_bytes)
    }

    pub fn i16(self, at: usize) -> Read<i16> {
        self.bytes(at).map(i16::from_be_bytes)
    }

    pub fn u32(self, at: usize) -> Read<u32> {
        self.bytes(at).map(u32::from_be_bytes)
    }

    /// The bytes from `at` to the end.
    pub fn from(self, at: usize) -> Read<Data<'a>> {
        self.0.get(at..).map(Data).ok_or(fail(PAST_END))
    }

    /// The bytes from `at` for `len` bytes.
    pub fn slice(self, at: usize, len: usize) -> Read<Data<'a>> {
        let end = at.checked_add(len).ok_or(fail(PAST_END))?;
        self.0.get(at..end).map(Data).ok_or(fail(PAST_END))
    }

    /// The bytes at the 16-bit offset written at `at`.
    pub fn offset16(self, at: usize) -> Read<Data<'a>> {
        self.from(self.u16(at)? as usize)
    }

    /// As [`Data::offset16`], with `None` for an offset of zero.
    pub fn nullable16(self, at: usize) -> Read<Option<Data<'a>>> {
        match self.u16(at)? {
            0 => Ok(None),
            offset => self.from(offset as usize).map(Some),
        }
    }

    /// The bytes at the 32-bit offset written at `at`.
    pub fn offset32(self, at: usize) -> Read<Data<'a>> {
        self.from(self.u32(at)? as usize)
    }

    /// Checks that `count` records of `size` bytes from `at` are inside, and
    /// counts them as work.
    pub fn records(self, at: usize, count: usize, size: usize, work: &Work) -> Read<()> {
        work.spend(count)?;
        let len = count.checked_mul(size).ok_or(fail(PAST_END))?;
        self.slice(at, len).map(|_| ())
    }
}

/// A set of glyph ids as one bit each.
#[derive(Clone)]
pub(super) struct Glyphs(Box<[u64; 1024]>);

impl Default for Glyphs {
    fn default() -> Self {
        Glyphs(Box::new([0; 1024]))
    }
}

impl Glyphs {
    pub fn contains(&self, glyph: u16) -> bool {
        self.0[glyph as usize >> 6] & (1 << (glyph & 63)) != 0
    }

    /// Adds `glyph`, and says whether it is new.
    pub fn insert(&mut self, glyph: u16) -> bool {
        let word = &mut self.0[glyph as usize >> 6];
        let bit = 1 << (glyph & 63);
        let new = *word & bit == 0;
        *word |= bit;
        new
    }

    pub fn count(&self) -> usize {
        self.0.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// The glyphs of the set from `first` to `last`, in order.
    pub fn range(&self, first: u16, last: u16) -> impl Iterator<Item = u16> + '_ {
        let (first, last) = (first as usize, last as usize);
        // When `first` is past `last` the words are none, or one whose bits the masks clear.
        let words = first >> 6..=last >> 6;
        words.flat_map(move |w| {
            let mut bits = self.0[w];
            if w == first >> 6 {
                bits &= !0 << (first & 63);
            }
            if w == last >> 6 && last & 63 != 63 {
                bits &= (1 << ((last & 63) + 1)) - 1;
            }
            std::iter::from_fn(move || {
                (bits != 0).then(|| {
                    let bit = bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    (w << 6 | bit) as u16
                })
            })
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = u16> + '_ {
        self.range(0, u16::MAX)
    }
}

/// A set of glyphs as sorted ranges that do not touch, or all glyphs but those.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GlyphSet {
    ranges: Box<[(u16, u16)]>,
    outside: bool,
}

impl GlyphSet {
    /// The set of `ranges`, which may overlap and come in any order.
    pub fn new(mut ranges: Vec<(u16, u16)>, outside: bool) -> GlyphSet {
        sort_by_key(&mut ranges, |&(first, last)| pack(&[first, last]));
        let mut merged: Vec<(u16, u16)> = Vec::with_capacity(ranges.len());
        for (first, last) in ranges {
            match merged.last_mut() {
                Some(prev) if first as u32 <= prev.1 as u32 + 1 => prev.1 = prev.1.max(last),
                _ => merged.push((first, last)),
            }
        }
        GlyphSet { ranges: merged.into_boxed_slice(), outside }
    }

    pub fn one(glyph: u16) -> GlyphSet {
        GlyphSet { ranges: Box::new([(glyph, glyph)]), outside: false }
    }

    pub fn contains(&self, glyph: u16) -> bool {
        let at = self.ranges.partition_point(|&(first, _)| first <= glyph);
        let inside = at > 0 && glyph <= self.ranges[at - 1].1;
        inside != self.outside
    }
}

/// A coverage table: glyphs, each with its index among them.
pub(super) struct Coverage {
    /// First glyph, last glyph, index of the first. Sorted, and none overlap.
    ranges: Vec<(u16, u16, u16)>,
}

impl Coverage {
    pub fn read(data: Data, work: &Work) -> Read<Coverage> {
        let mut ranges: Vec<(u16, u16, u16)> = Vec::new();
        match data.u16(0)? {
            1 => {
                let count = data.u16(2)? as usize;
                data.records(4, count, 2, work)?;
                for index in 0..count {
                    let glyph = data.u16(4 + 2 * index)?;
                    match ranges.last_mut() {
                        Some(last) if last.1 as u32 + 1 == glyph as u32 => last.1 = glyph,
                        _ => ranges.push((glyph, glyph, index as u16)),
                    }
                }
            }
            2 => {
                let count = data.u16(2)? as usize;
                data.records(4, count, 6, work)?;
                for i in 0..count {
                    let at = 4 + 6 * i;
                    let (first, last, index) = (data.u16(at)?, data.u16(at + 2)?, data.u16(at + 4)?);
                    if first > last || index as u32 + (last - first) as u32 > u16::MAX as u32 {
                        return Err(fail("a coverage range is backwards"));
                    }
                    ranges.push((first, last, index));
                }
            }
            _ => return Err(fail("a coverage table of an unknown format")),
        }
        sort_by_key(&mut ranges, |&(first, last, value)| pack(&[first, last, value]));
        if ranges.windows(2).any(|w| w[0].1 >= w[1].0) {
            return Err(fail("a coverage table names a glyph twice"));
        }
        Ok(Coverage { ranges })
    }

    pub fn index(&self, glyph: u16) -> Option<u16> {
        let at = self.ranges.partition_point(|r| r.0 <= glyph);
        let &(first, last, index) = self.ranges.get(at.checked_sub(1)?)?;
        (glyph <= last).then(|| index + (glyph - first))
    }

    /// The glyphs of `live` that the table covers, with their indices.
    pub fn live<'s>(&'s self, live: &'s Glyphs, work: &Work) -> Read<impl Iterator<Item = (u16, u16)> + use<'s>> {
        work.spend(self.ranges.len())?;
        let ranges = self.ranges.iter();
        Ok(ranges.flat_map(move |&(first, last, index)| live.range(first, last).map(move |g| (g, index + (g - first)))))
    }

    pub fn set(&self, work: &Work) -> Read<GlyphSet> {
        work.spend(self.ranges.len())?;
        Ok(GlyphSet::new(self.ranges.iter().map(|r| (r.0, r.1)).collect(), false))
    }
}

/// A class definition table: a class for each glyph, 0 for those it does not name.
pub(super) struct ClassDef {
    /// First glyph, last glyph, class. Sorted, and none overlap.
    ranges: Vec<(u16, u16, u16)>,
}

impl ClassDef {
    pub fn read(data: Data, work: &Work) -> Read<ClassDef> {
        let mut ranges: Vec<(u16, u16, u16)> = Vec::new();
        match data.u16(0)? {
            1 => {
                let start = data.u16(2)?;
                let count = data.u16(4)? as usize;
                data.records(6, count, 2, work)?;
                if start as usize + count > 1 << 16 {
                    return Err(fail("a class table goes past the last glyph"));
                }
                for i in 0..count {
                    let (glyph, class) = ((start as usize + i) as u16, data.u16(6 + 2 * i)?);
                    match ranges.last_mut() {
                        Some(last) if last.2 == class && last.1 as u32 + 1 == glyph as u32 => last.1 = glyph,
                        _ => ranges.push((glyph, glyph, class)),
                    }
                }
            }
            2 => {
                let count = data.u16(2)? as usize;
                data.records(4, count, 6, work)?;
                for i in 0..count {
                    let at = 4 + 6 * i;
                    let (first, last, class) = (data.u16(at)?, data.u16(at + 2)?, data.u16(at + 4)?);
                    if first > last {
                        return Err(fail("a class range is backwards"));
                    }
                    ranges.push((first, last, class));
                }
                sort_by_key(&mut ranges, |&(first, last, value)| pack(&[first, last, value]));
                if ranges.windows(2).any(|w| w[0].1 >= w[1].0) {
                    return Err(fail("a class table names a glyph twice"));
                }
            }
            _ => return Err(fail("a class table of an unknown format")),
        }
        ranges.retain(|r| r.2 != 0);
        Ok(ClassDef { ranges })
    }

    /// A table that gives every glyph class 0.
    pub fn empty() -> ClassDef {
        ClassDef { ranges: Vec::new() }
    }

    pub fn class(&self, glyph: u16) -> u16 {
        let at = self.ranges.partition_point(|r| r.0 <= glyph);
        match at.checked_sub(1).map(|i| self.ranges[i]) {
            Some((_, last, class)) if glyph <= last => class,
            _ => 0,
        }
    }

    /// The glyphs of class `class`. Class 0 is every glyph the table does not name.
    pub fn set(&self, class: u16, work: &Work) -> Read<GlyphSet> {
        work.spend(self.ranges.len())?;
        Ok(if class == 0 {
            GlyphSet::new(self.ranges.iter().map(|r| (r.0, r.1)).collect(), true)
        } else {
            GlyphSet::new(self.ranges.iter().filter(|r| r.2 == class).map(|r| (r.0, r.1)).collect(), false)
        })
    }
}
