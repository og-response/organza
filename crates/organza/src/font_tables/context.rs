//! Context and chained context subtables (GSUB 5 and 6, GPOS 7 and 8) read as
//! one list of rules, and the glyphs that a subtable of any type starts at.

use super::read::{ClassDef, Coverage, Data, GlyphSet, Glyphs, Read, Work, fail};
use crate::order::{pack, sort_by_key};

/// What one position of a rule matches.
pub(super) enum Part<'s> {
    Glyph(u16),
    Class(&'s Classes, u16),
    Covered(Coverage),
}

/// A class table, with the classes that live glyphs have.
pub(super) struct Classes {
    def: ClassDef,
    present: Vec<u16>,
}

impl Classes {
    fn read(data: Option<Data>, live: &Glyphs, work: &Work) -> Read<Classes> {
        let def = match data {
            Some(data) => ClassDef::read(data, work)?,
            None => ClassDef::empty(),
        };
        let mut present: Vec<u16> = live.iter().map(|g| def.class(g)).collect();
        work.spend(present.len())?;
        sort_by_key(&mut present, |&class| class as u64);
        present.dedup();
        Ok(Classes { def, present })
    }
}

impl Part<'_> {
    /// Whether some live glyph matches.
    pub fn alive(&self, live: &Glyphs, work: &Work) -> Read<bool> {
        Ok(match self {
            Part::Glyph(glyph) => live.contains(*glyph),
            Part::Class(classes, class) => classes.present.binary_search(class).is_ok(),
            Part::Covered(coverage) => coverage.live(live, work)?.next().is_some(),
        })
    }

    /// The live glyphs that match.
    pub fn live(&self, live: &Glyphs, work: &Work) -> Read<Vec<u16>> {
        let found: Vec<u16> = match self {
            Part::Glyph(glyph) => std::iter::once(*glyph).filter(|&g| live.contains(g)).collect(),
            Part::Class(classes, class) => live.iter().filter(|&g| classes.def.class(g) == *class).collect(),
            Part::Covered(coverage) => coverage.live(live, work)?.map(|(glyph, _)| glyph).collect(),
        };
        // To find the glyphs of a class every live glyph is looked at.
        work.spend(1 + if matches!(self, Part::Class(..)) { live.count() } else { found.len() })?;
        Ok(found)
    }

    pub fn set(&self, work: &Work) -> Read<GlyphSet> {
        match self {
            Part::Glyph(glyph) => Ok(GlyphSet::one(*glyph)),
            Part::Class(classes, class) => classes.def.set(*class, work),
            Part::Covered(coverage) => coverage.set(work),
        }
    }
}

/// One rule: the live glyphs it may start at, what the other positions match,
/// and the nested lookups as (position, lookup index). The rules of a class set
/// share their first glyphs.
pub(super) struct Rule<'s> {
    pub first: &'s [u16],
    /// The input positions after the first.
    pub input: Vec<Part<'s>>,
    /// The glyphs before, nearest first.
    pub backtrack: Vec<Part<'s>>,
    pub lookahead: Vec<Part<'s>>,
    pub records: Vec<(u16, u16)>,
}

/// Gives each rule of a context (`chain` false) or chained context subtable
/// whose first position some live glyph matches, in the order they are tried.
pub(super) fn rules(
    data: Data,
    chain: bool,
    live: &Glyphs,
    work: &Work,
    mut each: impl FnMut(Rule) -> Read<()>,
) -> Read<()> {
    match data.u16(0)? {
        1 => {
            let coverage = Coverage::read(data.offset16(2)?, work)?;
            let sets = data.u16(4)? as usize;
            data.records(6, sets, 2, work)?;
            for (glyph, index) in coverage.live(live, work)? {
                let index = index as usize;
                // A glyph past the sets has no rules.
                let Some(set) = (if index < sets { data.nullable16(6 + 2 * index)? } else { None }) else { continue };
                each_rule(set, work, |rule| {
                    let lists = lists(rule, chain, work)?;
                    let parts = |values: Vec<u16>| values.into_iter().map(Part::Glyph).collect();
                    each(Rule {
                        first: std::slice::from_ref(&glyph),
                        input: parts(lists.input),
                        backtrack: parts(lists.backtrack),
                        lookahead: parts(lists.lookahead),
                        records: lists.records,
                    })
                })?;
            }
            Ok(())
        }
        2 => {
            let coverage = Coverage::read(data.offset16(2)?, work)?;
            let (backtrack_classes, input_classes, lookahead_classes, sets_at) = if chain {
                (
                    Classes::read(data.nullable16(4)?, live, work)?,
                    Classes::read(data.nullable16(6)?, live, work)?,
                    Classes::read(data.nullable16(8)?, live, work)?,
                    10,
                )
            } else {
                let classes = Classes::read(data.nullable16(4)?, live, work)?;
                (Classes::read(None, live, work)?, classes, Classes::read(None, live, work)?, 6)
            };
            let sets = data.u16(sets_at)? as usize;
            data.records(sets_at + 2, sets, 2, work)?;
            // The live glyphs of the coverage, by class.
            let mut by_class: Vec<(u16, u16)> =
                coverage.live(live, work)?.map(|(g, _)| (input_classes.def.class(g), g)).collect();
            work.spend(by_class.len())?;
            sort_by_key(&mut by_class, |&(class, glyph)| pack(&[class, glyph]));
            for class in 0..sets {
                let Some(set) = data.nullable16(sets_at + 2 + 2 * class)? else { continue };
                let at = by_class.partition_point(|&(c, _)| (c as usize) < class);
                let first: Vec<u16> =
                    by_class[at..].iter().take_while(|&&(c, _)| c as usize == class).map(|&(_, g)| g).collect();
                work.spend(1 + first.len())?;
                if first.is_empty() {
                    continue;
                }
                each_rule(set, work, |rule| {
                    let lists = lists(rule, chain, work)?;
                    let parts =
                        |values: Vec<u16>, classes| values.into_iter().map(|c| Part::Class(classes, c)).collect();
                    each(Rule {
                        first: &first,
                        input: parts(lists.input, &input_classes),
                        backtrack: parts(lists.backtrack, &backtrack_classes),
                        lookahead: parts(lists.lookahead, &lookahead_classes),
                        records: lists.records,
                    })
                })?;
            }
            Ok(())
        }
        3 => {
            let mut at = 2;
            let (backtrack, mut input, lookahead, records) = if chain {
                let backtrack = values(data, &mut at, None, work)?;
                let input = values(data, &mut at, None, work)?;
                let lookahead = values(data, &mut at, None, work)?;
                (backtrack, input, lookahead, records(data, &mut at, None, work)?)
            } else {
                let (count, records_count) = (data.u16(2)? as usize, data.u16(4)? as usize);
                at = 6;
                let input = values(data, &mut at, Some(count), work)?;
                (Vec::new(), input, Vec::new(), records(data, &mut at, Some(records_count), work)?)
            };
            if input.is_empty() {
                return Err(fail("a rule of no glyphs"));
            }
            let coverage = |offset: u16| Ok(Part::Covered(Coverage::read(data.from(offset as usize)?, work)?));
            let first = Coverage::read(data.from(input.remove(0) as usize)?, work)?;
            let first: Vec<u16> = first.live(live, work)?.map(|(g, _)| g).collect();
            work.spend(first.len())?;
            if first.is_empty() {
                return Ok(());
            }
            each(Rule {
                first: &first,
                input: input.into_iter().map(coverage).collect::<Read<_>>()?,
                backtrack: backtrack.into_iter().map(coverage).collect::<Read<_>>()?,
                lookahead: lookahead.into_iter().map(coverage).collect::<Read<_>>()?,
                records,
            })
        }
        _ => Err(fail("a context subtable of an unknown format")),
    }
}

/// The glyphs a subtable of any type but the context ones starts at: it does
/// nothing unless one of them is there.
pub(super) fn first_glyphs(data: Data, work: &Work) -> Read<Coverage> {
    match data.u16(0)? {
        1 | 2 => Coverage::read(data.offset16(2)?, work),
        _ => Err(fail("a subtable of an unknown format")),
    }
}

/// The values of one rule of format 1 or 2: glyph ids or classes.
struct Lists {
    backtrack: Vec<u16>,
    /// The input after its first position.
    input: Vec<u16>,
    lookahead: Vec<u16>,
    records: Vec<(u16, u16)>,
}

fn lists(rule: Data, chain: bool, work: &Work) -> Read<Lists> {
    let mut at = 0;
    if chain {
        let backtrack = values(rule, &mut at, None, work)?;
        let count = rule.u16(at)? as usize;
        at += 2;
        let input = values(rule, &mut at, Some(count.checked_sub(1).ok_or(fail("a rule of no glyphs"))?), work)?;
        let lookahead = values(rule, &mut at, None, work)?;
        Ok(Lists { backtrack, input, lookahead, records: records(rule, &mut at, None, work)? })
    } else {
        let (count, records_count) = (rule.u16(0)? as usize, rule.u16(2)? as usize);
        at = 4;
        let input = values(rule, &mut at, Some(count.checked_sub(1).ok_or(fail("a rule of no glyphs"))?), work)?;
        let records = records(rule, &mut at, Some(records_count), work)?;
        Ok(Lists { backtrack: Vec::new(), input, lookahead: Vec::new(), records })
    }
}

/// Calls `each` with every rule of a rule set.
fn each_rule(set: Data, work: &Work, mut each: impl FnMut(Data) -> Read<()>) -> Read<()> {
    let count = set.u16(0)? as usize;
    set.records(2, count, 2, work)?;
    (0..count).try_for_each(|i| each(set.offset16(2 + 2 * i)?))
}

/// `count` 16-bit values from `at`, or as many as the count at `at` says.
/// Leaves `at` after them.
fn values(data: Data, at: &mut usize, count: Option<usize>, work: &Work) -> Read<Vec<u16>> {
    let count = match count {
        Some(count) => count,
        None => {
            *at += 2;
            data.u16(*at - 2)? as usize
        }
    };
    data.records(*at, count, 2, work)?;
    let values = (0..count).map(|i| data.u16(*at + 2 * i)).collect();
    *at += 2 * count;
    values
}

/// As [`values`], for records of a position and a lookup index.
fn records(data: Data, at: &mut usize, count: Option<usize>, work: &Work) -> Read<Vec<(u16, u16)>> {
    let count = match count {
        Some(count) => count,
        None => {
            *at += 2;
            data.u16(*at - 2)? as usize
        }
    };
    let values = values(data, at, Some(2 * count), work)?;
    Ok(values.as_chunks::<2>().0.iter().map(|&[position, lookup]| (position, lookup)).collect())
}
