//! Apple's tables: morx, whose state machines may change glyphs, and kern and
//! kerx, which must only kern pairs.

use super::analysis::State;
use super::read::{Data, Glyphs, Read, Work, fail};
use crate::hash::FastMap;
use crate::order::{pack, sort_by_key};

/// Reads morx. A subtable on by default must stay still for every string the
/// plan takes: the glyphs of the fewest classes that keep it still are refused.
pub(super) fn morx(table: &[u8], state: &mut State) -> Read<()> {
    let data = Data::new(table);
    if !matches!(data.u16(0)?, 2 | 3) {
        return Err(fail("a version that is not 2 or 3"));
    }
    let chains = data.u32(4)? as usize;
    let mut at = 8;
    for _ in 0..chains {
        state.work.spend(1)?;
        let length = data.u32(at + 4)? as usize;
        if length < 16 {
            return Err(fail("a chain shorter than its header"));
        }
        let chain = data.slice(at, length)?;
        let default = chain.u32(0)?;
        let (features, subtables) = (chain.u32(8)? as usize, chain.u32(12)? as usize);
        chain.records(16, features, 12, &state.work)?;
        let mut sub_at = 16 + 12 * features;
        for _ in 0..subtables {
            state.work.spend(1)?;
            let length = chain.u32(sub_at)? as usize;
            if length < 12 {
                return Err(fail("a subtable shorter than its header"));
            }
            let subtable = chain.slice(sub_at, length)?;
            sub_at += length;
            let (coverage, flags) = (subtable.u32(4)?, subtable.u32(8)?);
            let vertical_only = coverage & 0x8000_0000 != 0 && coverage & 0x2000_0000 == 0;
            if flags & default == 0 || vertical_only {
                continue;
            }
            let body = subtable.from(12)?;
            match coverage & 0xFF {
                4 => {
                    let lookup = AatLookup::read(body, &state.work)?;
                    for glyph in state.live()?.iter() {
                        if lookup.get(glyph, &state.work)?.is_some_and(|to| to != glyph) {
                            state.refuse(glyph)?;
                        }
                    }
                }
                kind @ (0 | 1 | 2 | 5) => machine(body, kind as u8, state)?,
                _ => return Err(fail("a subtable of an unknown type")),
            }
        }
        at += length;
    }
    Ok(())
}

/// The state machine of a rearrangement (0), contextual (1), ligature (2) or
/// insertion (5) subtable.
struct Machine<'a> {
    kind: u8,
    classes: usize,
    states: Data<'a>,
    entries: Data<'a>,
}

/// Classes every text has: end of text, deleted glyph, end of line. Class 1,
/// a glyph the table does not name, may be refused with its glyphs.
const ALWAYS: [u16; 3] = [0, 2, 3];

impl Machine<'_> {
    /// The state that `class` leads to from `state`, and whether the step does anything.
    fn step(&self, state: u16, class: u16) -> Read<(u16, bool)> {
        let cell = (state as usize).checked_mul(self.classes).and_then(|row| row.checked_add(class as usize));
        let index =
            self.states.u16(cell.and_then(|c| c.checked_mul(2)).ok_or(fail("a state past the table"))?)? as usize;
        let size = match self.kind {
            0 => 4,
            2 => 6,
            _ => 8,
        };
        let entry = self.entries.slice(index * size, size)?;
        let (next, flags) = (entry.u16(0)?, entry.u16(2)?);
        let acts = match self.kind {
            0 => flags & 0xF != 0,
            2 => flags & 0x2000 != 0,
            _ => entry.u16(4)? != 0xFFFF || entry.u16(6)? != 0xFFFF,
        };
        Ok((next, acts))
    }

    /// A step that does something and the way to it from the start, as
    /// (state, class) from the step back, or `None` when no text of `classes` gets there.
    fn find(&self, classes: &[u16], work: &Work) -> Read<Option<Vec<(u16, u16)>>> {
        let mut seen = Glyphs::default();
        let mut parent: FastMap<u16, (u16, u16)> = FastMap::default();
        let mut stack = vec![0, 1];
        seen.insert(0);
        seen.insert(1);
        while let Some(state) = stack.pop() {
            work.spend(classes.len())?;
            for &class in classes {
                let (next, acts) = self.step(state, class)?;
                if acts {
                    let mut path = vec![(state, class)];
                    let mut at = state;
                    while let Some(&(from, class)) = parent.get(&at) {
                        path.push((from, class));
                        at = from;
                    }
                    return Ok(Some(path));
                }
                if seen.insert(next) {
                    parent.insert(next, (state, class));
                    stack.push(next);
                }
            }
        }
        Ok(None)
    }
}

fn machine(body: Data, kind: u8, state: &mut State) -> Read<()> {
    let classes = body.u32(0)? as usize;
    let machine = Machine { kind, classes, states: body.offset32(8)?, entries: body.offset32(12)? };
    let lookup = AatLookup::read(body.offset32(4)?, &state.work)?;
    let mut glyphs = Vec::new();
    for glyph in state.live()?.iter() {
        let class = lookup.get(glyph, &state.work)?.unwrap_or(1);
        if class as usize >= classes {
            return Err(fail("a class past the state array"));
        }
        glyphs.push((glyph, class));
    }
    if ALWAYS.iter().any(|&c| c as usize >= classes) {
        return Err(fail("fewer than four classes"));
    }
    let mut live: Vec<u16> = ALWAYS.iter().copied().chain(glyphs.iter().map(|g| g.1)).collect();
    sort_by_key(&mut live, |&class| class as u64);
    live.dedup();
    let can_refuse = |class: u16| !ALWAYS.contains(&class);
    let mut refused: Vec<u16> = Vec::new();
    if machine.find(&live, &state.work)?.is_some() {
        // The one class with the fewest glyphs that stills the machine, if there is one.
        let mut counts: FastMap<u16, usize> = FastMap::default();
        for &(_, class) in &glyphs {
            *counts.entry(class).or_default() += 1;
        }
        let mut single: Vec<(usize, u16)> =
            live.iter().filter(|&&c| can_refuse(c)).map(|&c| (counts.get(&c).copied().unwrap_or(0), c)).collect();
        sort_by_key(&mut single, |&(count, class)| (count as u64) << 16 | class as u64);
        for (_, class) in single {
            state.work.spend(live.len())?;
            let rest: Vec<u16> = live.iter().copied().filter(|&c| c != class).collect();
            if machine.find(&rest, &state.work)?.is_none() {
                refused.push(class);
                break;
            }
        }
        // Else the class of each step that does something, or of a step on the way to it.
        if refused.is_empty() {
            while let Some(path) = machine.find(&live, &state.work)? {
                match path.iter().map(|p| p.1).find(|&c| can_refuse(c)) {
                    Some(class) => {
                        state.work.spend(live.len())?;
                        live.retain(|&c| c != class);
                        refused.push(class);
                    }
                    None => {
                        // Every text gets there: no glyph is safe.
                        refused.extend(live.iter().copied().filter(|&c| can_refuse(c)));
                        break;
                    }
                }
            }
        }
    }
    sort_by_key(&mut refused, |&class| class as u64);
    for (glyph, class) in glyphs {
        if refused.binary_search(&class).is_ok() {
            state.refuse(glyph)?;
        }
    }
    Ok(())
}

/// A lookup table of AAT: a value for some glyphs.
struct AatLookup<'a> {
    data: Data<'a>,
    /// First glyph, last glyph, and the value, or where the values are when the
    /// flag is set. Sorted, and none overlap.
    ranges: Vec<(u16, u16, u16, bool)>,
    /// Bytes a value takes in an array: 1 or 2.
    unit: usize,
}

impl<'a> AatLookup<'a> {
    fn read(data: Data<'a>, work: &Work) -> Read<AatLookup<'a>> {
        let mut ranges = Vec::new();
        let mut unit = 2;
        match data.u16(0)? {
            0 => {
                let count = (data.len() - 2) / 2;
                if count > 0 {
                    ranges.push((0, (count - 1).min(0xFFFF) as u16, 2, true));
                }
            }
            format @ (2 | 4 | 6) => {
                let (size, count) = (data.u16(2)? as usize, data.u16(4)? as usize);
                let needed = if format == 6 { 4 } else { 6 };
                if size < needed {
                    return Err(fail("a lookup unit too small"));
                }
                data.records(12, count, size, work)?;
                for i in 0..count {
                    let at = 12 + size * i;
                    let (a, b) = (data.u16(at)?, data.u16(at + 2)?);
                    match format {
                        6 if a != 0xFFFF => ranges.push((a, a, b, false)),
                        2 | 4 if a != 0xFFFF || b != 0xFFFF => {
                            let (first, last) = (b, a);
                            if first > last {
                                return Err(fail("a lookup segment is backwards"));
                            }
                            ranges.push((first, last, data.u16(at + 4)?, format == 4));
                        }
                        _ => {}
                    }
                }
            }
            format @ (8 | 10) => {
                let at = if format == 8 { 2 } else { 4 };
                if format == 10 {
                    unit = data.u16(2)? as usize;
                    if unit != 1 && unit != 2 {
                        return Err(fail("a lookup of values wider than two bytes"));
                    }
                }
                let (first, count) = (data.u16(at)?, data.u16(at + 2)? as usize);
                data.records(at + 4, count, unit, work)?;
                if count > 0 {
                    let last = (first as usize + count - 1).min(0xFFFF) as u16;
                    ranges.push((first, last, (at + 4) as u16, true));
                }
            }
            _ => return Err(fail("a lookup of an unknown format")),
        }
        work.spend(ranges.len())?;
        sort_by_key(&mut ranges, |&(first, last, at, many)| pack(&[first, last, at, many as u16]));
        if ranges.windows(2).any(|w| w[0].1 >= w[1].0) {
            return Err(fail("a lookup names a glyph twice"));
        }
        Ok(AatLookup { data, ranges, unit })
    }

    fn get(&self, glyph: u16, work: &Work) -> Read<Option<u16>> {
        work.spend(1)?;
        let at = self.ranges.partition_point(|r| r.0 <= glyph);
        let Some(&(first, last, value, array)) = at.checked_sub(1).map(|i| &self.ranges[i]) else { return Ok(None) };
        if glyph > last {
            return Ok(None);
        }
        if !array {
            return Ok(Some(value));
        }
        let at = value as usize + self.unit * (glyph - first) as usize;
        if self.unit == 1 { self.data.u8(at).map(|v| Some(v as u16)) } else { self.data.u16(at).map(Some) }
    }
}

/// Reads kern: every subtable that applies across must be pairs.
pub(super) fn kern(table: &[u8], work: &Work) -> Read<()> {
    let data = Data::new(table);
    match data.u16(0)? {
        0 => {
            let mut at = 4;
            for _ in 0..data.u16(2)? {
                work.spend(1)?;
                let (length, coverage) = (data.u16(at + 2)? as usize, data.u16(at + 4)?);
                let (format, horizontal, other) = (coverage >> 8, coverage & 1 != 0, coverage & 0x6 != 0);
                pairs(format as u32, horizontal, other)?;
                if length < 6 {
                    return Err(fail("a subtable shorter than its header"));
                }
                at += length;
            }
            Ok(())
        }
        1 => {
            let mut at = 8;
            for _ in 0..data.u32(4)? {
                work.spend(1)?;
                let (length, coverage) = (data.u32(at)? as usize, data.u16(at + 4)?);
                pairs((coverage & 0xFF) as u32, coverage & 0x8000 == 0, coverage & 0x4000 != 0)?;
                if length < 8 {
                    return Err(fail("a subtable shorter than its header"));
                }
                at += length;
            }
            Ok(())
        }
        _ => Err(fail("a version that is not 0 or 1")),
    }
}

/// Reads kerx, as [`kern`].
pub(super) fn kerx(table: &[u8], work: &Work) -> Read<()> {
    let data = Data::new(table);
    if !matches!(data.u16(0)?, 2..=4) {
        return Err(fail("a version that is not 2, 3 or 4"));
    }
    let mut at = 8;
    for _ in 0..data.u32(4)? {
        work.spend(1)?;
        let (length, coverage) = (data.u32(at)? as usize, data.u32(at + 4)?);
        pairs(coverage & 0xFF, coverage & 0x8000_0000 == 0, coverage & 0x4000_0000 != 0)?;
        if length < 12 {
            return Err(fail("a subtable shorter than its header"));
        }
        at += length;
    }
    Ok(())
}

/// Whether a kerning subtable is one the plan takes: plain pairs (format 0, or
/// 2 and 6 by class), or one for vertical text only. Cross-stream kerning and
/// minimum values move glyphs off the line, and formats 1 and 4 are state
/// machines and anchors.
fn pairs(format: u32, horizontal: bool, other: bool) -> Read<()> {
    if !horizontal {
        return Ok(());
    }
    if other {
        return Err(fail("cross-stream or minimum kerning"));
    }
    match format {
        0 | 2 | 6 => Ok(()),
        _ => Err(fail("kerning that is not pairs")),
    }
}
