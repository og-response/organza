//! The `cmap` table: the glyph of each character.

use super::read::{Data, Read, Work, fail};

/// The subtables of `cmap` that map Unicode. A font may have more than one,
/// and the system may read any of them, so a character counts only where they
/// all agree on its glyph.
pub(super) struct Cmap<'a> {
    subtables: Vec<Data<'a>>,
}

impl<'a> Cmap<'a> {
    pub fn read(table: &'a [u8], work: &Work) -> Read<Cmap<'a>> {
        let data = Data::new(table);
        let count = data.u16(2)? as usize;
        data.records(4, count, 8, work)?;
        let mut subtables = Vec::new();
        for i in 0..count {
            let at = 4 + 8 * i;
            let (platform, encoding) = (data.u16(at)?, data.u16(at + 2)?);
            let unicode = match platform {
                // Encoding 5 is the variation sequences, which only a selector after a character uses.
                0 => encoding != 5,
                3 => match encoding {
                    1 | 10 => true,
                    // A symbol font: the system maps its characters by rules of its own.
                    0 => return Err(fail("a symbol font")),
                    _ => false,
                },
                _ => false,
            };
            if unicode {
                let subtable = data.offset32(at + 4)?;
                check(subtable, work)?;
                subtables.push(subtable);
            }
        }
        Ok(Cmap { subtables })
    }

    /// The glyph of `c`, or 0 when the font has none or its subtables disagree.
    /// Each subtable read is work: a hostile font can point many records at one.
    pub fn glyph(&self, c: char, work: &Work) -> Read<u16> {
        work.spend(self.subtables.len())?;
        let mut found = None;
        for &subtable in &self.subtables {
            let glyph = glyph(subtable, c as u32)?;
            if found.is_some_and(|f| f != glyph) {
                return Ok(0);
            }
            found = Some(glyph);
        }
        Ok(found.unwrap_or(0))
    }
}

/// Checks the parts of a subtable that a lookup trusts: that its segments are in
/// order, as the system finds them by halving.
fn check(data: Data, work: &Work) -> Read<()> {
    match data.u16(0)? {
        0 => data.slice(6, 256).map(|_| ()),
        4 => {
            let segments = data.u16(6)? as usize / 2;
            data.records(14, segments, 8, work)?;
            let mut prev = None;
            for i in 0..segments {
                let (start, end) = (data.u16(16 + 2 * segments + 2 * i)?, data.u16(14 + 2 * i)?);
                if start > end || prev.is_some_and(|p| p >= start) {
                    return Err(fail("cmap segments out of order"));
                }
                prev = Some(end);
            }
            Ok(())
        }
        6 => data.records(10, data.u16(8)? as usize, 2, work),
        12 | 13 => {
            let groups = data.u32(12)? as usize;
            data.records(16, groups, 12, work)?;
            let mut prev = None;
            for i in 0..groups {
                let (start, end) = (data.u32(16 + 12 * i)?, data.u32(20 + 12 * i)?);
                if start > end || prev.is_some_and(|p| p >= start) {
                    return Err(fail("cmap groups out of order"));
                }
                prev = Some(end);
            }
            Ok(())
        }
        _ => Err(fail("a cmap subtable of an unknown format")),
    }
}

/// The glyph of `c` in one checked subtable.
fn glyph(data: Data, c: u32) -> Read<u16> {
    match data.u16(0)? {
        0 => Ok(if c < 256 { data.u8(6 + c as usize)? as u16 } else { 0 }),
        4 => {
            let segments = data.u16(6)? as usize / 2;
            // The first segment that ends at `c` or after.
            let i = first_where(segments, |i| Ok(data.u16(14 + 2 * i)? as u32 >= c))?;
            if i < segments {
                let start_at = 16 + 2 * segments + 2 * i;
                let start = data.u16(start_at)? as u32;
                if c < start {
                    return Ok(0);
                }
                let delta = data.u16(start_at + 2 * segments)?;
                let range_at = start_at + 4 * segments;
                let range = data.u16(range_at)? as usize;
                if range == 0 {
                    return Ok((c as u16).wrapping_add(delta));
                }
                let at = range_at + range + 2 * (c - start) as usize;
                let glyph = data.u16(at)?;
                return Ok(if glyph == 0 { 0 } else { glyph.wrapping_add(delta) });
            }
            Ok(0)
        }
        6 => {
            let (first, count) = (data.u16(6)? as u32, data.u16(8)? as u32);
            if c < first || c - first >= count { Ok(0) } else { data.u16(10 + 2 * (c - first) as usize) }
        }
        format @ (12 | 13) => {
            let groups = data.u32(12)? as usize;
            let i = first_where(groups, |i| Ok(data.u32(20 + 12 * i)? >= c))?;
            if i < groups {
                let at = 16 + 12 * i;
                if c < data.u32(at)? {
                    return Ok(0);
                }
                let first = data.u32(at + 8)?;
                let glyph = if format == 12 { first.checked_add(c - data.u32(at)?) } else { Some(first) };
                return glyph.and_then(|g| u16::try_from(g).ok()).ok_or(fail("a cmap glyph past 65535"));
            }
            Ok(0)
        }
        _ => Err(fail("a cmap subtable of an unknown format")),
    }
}

/// The first of `0..count` for which `at` holds, where it holds for all after
/// the first: the subtables are checked to be in order.
fn first_where(count: usize, at: impl Fn(usize) -> Read<bool>) -> Read<usize> {
    let (mut low, mut high) = (0, count);
    while low < high {
        let mid = low + (high - low) / 2;
        if at(mid)? { high = mid } else { low = mid + 1 }
    }
    Ok(low)
}
