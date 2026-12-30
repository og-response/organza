//! The walk through GSUB and GPOS: which glyphs a lookup may change or move,
//! and which of its changes the plan can make itself.

use super::context::{self, Part};
use super::layout::{Gdef, Layout, Lookup, MARK};
use super::read::{Coverage, Data, GlyphSet, Glyphs, Read, Work, fail};
use super::{Ctx1, Ligature, Rule};
use crate::order::{pack, sort_by_key};

/// What is known while the tables are read.
pub(super) struct State {
    pub work: Work,
    pub gdef: Gdef,
    /// The glyphs of the fast characters, before any lookup.
    pub cmap: Glyphs,
    /// Every glyph that a string of fast characters may hold at the lookup being read.
    pub reach: Glyphs,
    /// Glyphs that a string must not hold: their characters are not fast.
    pub bad: Glyphs,
    /// (from, to): a substitution of the plan that turns `from` into `to`.
    edges: Vec<(u16, u16)>,
    pub steps: Vec<Ctx1>,
    pub ligatures: Vec<Ligature>,
    /// How many more glyphs the parts of `ligatures` may hold.
    room: usize,
}

/// The most glyphs that the parts of all sequences of a plan hold.
pub(super) const MAX_PARTS: usize = 1 << 13;

impl State {
    pub fn new(work: Work, gdef: Gdef, cmap: Glyphs) -> State {
        State {
            work,
            gdef,
            reach: cmap.clone(),
            cmap,
            bad: Glyphs::default(),
            edges: Vec::new(),
            steps: Vec::new(),
            ligatures: Vec::new(),
            room: MAX_PARTS,
        }
    }

    /// The glyphs a string that the plan takes may hold now.
    pub fn live(&self) -> Read<Glyphs> {
        let mut live = Glyphs::default();
        let mut count = 0;
        for glyph in self.reach.iter().filter(|&g| !self.bad.contains(g)) {
            live.insert(glyph);
            count += 1;
        }
        self.work.spend(64 + count)?;
        Ok(live)
    }

    /// Makes `glyph` one that no string may hold, and with it every glyph that
    /// a substitution of the plan turns into it.
    pub fn refuse(&mut self, glyph: u16) -> Read<()> {
        let mut stack = vec![glyph];
        while let Some(glyph) = stack.pop() {
            if self.bad.insert(glyph) {
                self.work.spend(self.edges.len())?;
                stack.extend(self.edges.iter().filter(|e| e.1 == glyph).map(|e| e.0));
            }
        }
        Ok(())
    }

    /// The glyphs of fast characters that the substitutions made so far may turn
    /// into one of `glyphs`, those among them that are of such characters too. Sorted.
    fn sources(&self, glyphs: &[u16]) -> Read<Box<[u16]>> {
        self.work.spend(glyphs.len())?;
        let (mut seen, mut stack) = (Glyphs::default(), glyphs.to_vec());
        for &glyph in glyphs {
            seen.insert(glyph);
        }
        while let Some(glyph) = stack.pop().filter(|_| !self.edges.is_empty()) {
            self.work.spend(self.edges.len())?;
            stack.extend(self.edges.iter().filter(|e| e.1 == glyph).map(|e| e.0).filter(|&from| seen.insert(from)));
        }
        Ok(seen.iter().filter(|&g| self.cmap.contains(g) && !self.bad.contains(g)).collect())
    }

    /// Whether a lookup with `flag` would skip a glyph that a string may hold, so
    /// that its context is not the glyphs next to each other.
    fn skips(&self, flag: u16, live: &Glyphs) -> Read<bool> {
        if flag & 0xFF1E == 0 {
            return Ok(false);
        }
        let mut count = 0;
        let skips = live.iter().any(|g| {
            count += 1;
            self.gdef.skips(flag, g)
        });
        self.work.spend(64 + count)?;
        Ok(skips)
    }

    /// Refuses what `lookup` may do something to: the sequences of glyphs that
    /// match one of its rules, and the glyphs that it takes whatever is near them.
    /// A rule that needs a glyph no string holds, such as a mark after the letter,
    /// does nothing.
    fn refuse_lookup(&mut self, lookup: &Lookup, gpos: bool) -> Read<()> {
        let live = self.live()?;
        let (context, chain) = if gpos { (7, 8) } else { (5, 6) };
        // The highest format of each type but the context ones, which `rules` checks.
        let formats = match (gpos, lookup.kind) {
            (_, 1) | (true, 2) => 2,
            (false, 2..=4 | 8) | (true, 3..=6) => 1,
            (false, 5 | 6) | (true, 7 | 8) => 3,
            _ => return Err(fail("a lookup of an unknown type")),
        };
        let mut caught = Caught::new(self.skips(lookup.flag, &live)?);
        for &subtable in &lookup.subtables {
            if subtable.u16(0)? > formats {
                return Err(fail("a subtable of an unknown format"));
            }
            if lookup.kind == context || lookup.kind == chain {
                context::rules(subtable, lookup.kind == chain, &live, &self.work, |rule| {
                    if may_match(&rule, &live, &self.work)? { caught.rule(&rule, &live, &self.work) } else { Ok(()) }
                })?;
            } else if !gpos && lookup.kind == 4 {
                each_ligature(subtable, &live, &self.work, |first, rest| {
                    caught.ligature(first, rest, &live);
                    Ok(())
                })?;
            } else {
                for (glyph, _) in context::first_glyphs(subtable, &self.work)?.live(&live, &self.work)? {
                    caught.glyphs.insert(glyph);
                }
            }
        }
        self.refuse_caught(caught)
    }

    /// Refuses the glyphs of `caught`, and keeps its sequences for the plan to
    /// refuse. When the sequences take too much room, their glyphs are refused.
    fn refuse_caught(&mut self, caught: Caught) -> Read<()> {
        for glyph in caught.glyphs.iter() {
            self.refuse(glyph)?;
        }
        for Sequence { at, parts } in caught.sequences {
            let size: usize = parts.iter().map(Vec::len).sum();
            if size > self.room {
                for &glyph in &parts[at] {
                    self.refuse(glyph)?;
                }
                continue;
            }
            self.room -= size;
            let parts = parts.iter().map(|p| self.sources(p)).collect::<Read<Vec<_>>>()?;
            if parts.iter().all(|p| !p.is_empty()) {
                self.ligatures.push(Ligature { parts: parts.into_boxed_slice() });
            }
        }
        Ok(())
    }
}

/// What a lookup may do something to that the plan does not do.
struct Caught {
    /// Whether the lookup skips glyphs of a string, so that the glyphs of a rule
    /// need not be next to each other.
    skips: bool,
    /// Glyphs that it takes whatever is near them.
    glyphs: Glyphs,
    sequences: Vec<Sequence>,
}

/// Glyphs next to each other that a rule matches: those of each position, and
/// the position that the rule starts at.
struct Sequence {
    at: usize,
    parts: Vec<Vec<u16>>,
}

impl Caught {
    fn new(skips: bool) -> Caught {
        Caught { skips, glyphs: Glyphs::default(), sequences: Vec::new() }
    }

    fn rule(&mut self, rule: &context::Rule, live: &Glyphs, work: &Work) -> Read<()> {
        if self.skips || (rule.input.is_empty() && rule.backtrack.is_empty() && rule.lookahead.is_empty()) {
            for &glyph in rule.first {
                self.glyphs.insert(glyph);
            }
            return Ok(());
        }
        let parts = |parts: &mut dyn Iterator<Item = &Part>| -> Read<Vec<Vec<u16>>> {
            parts.map(|p| p.live(live, work)).collect()
        };
        let mut all = parts(&mut rule.backtrack.iter().rev())?;
        all.push(rule.first.to_vec());
        all.extend(parts(&mut rule.input.iter().chain(&rule.lookahead))?);
        self.sequences.push(Sequence { at: rule.backtrack.len(), parts: all });
        Ok(())
    }

    /// The ligature of `first` and `rest`, if a string of the glyphs `live` may form it.
    fn ligature(&mut self, first: u16, rest: &[u16], live: &Glyphs) {
        if !rest.iter().all(|&g| live.contains(g)) {
            return;
        }
        // A ligature of one glyph is a single substitution, which the plan does not make here.
        if self.skips || rest.is_empty() {
            self.glyphs.insert(first);
            return;
        }
        self.sequences.push(Sequence { at: 0, parts: std::iter::once(&first).chain(rest).map(|&g| vec![g]).collect() });
    }
}

/// Whether some string of the glyphs `live` matches the positions of `rule` after its first.
fn may_match(rule: &context::Rule, live: &Glyphs, work: &Work) -> Read<bool> {
    // The first glyphs count too: every rule of a class set starts at all of them.
    work.spend(1 + rule.first.len() + rule.input.len() + rule.backtrack.len() + rule.lookahead.len())?;
    for part in rule.input.iter().chain(&rule.backtrack).chain(&rule.lookahead) {
        if !part.alive(live, work)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Reads GSUB. With `trusted` false, as when the font has a morx table that the
/// system may shape with in its place, every lookup is only refused.
pub(super) fn gsub(table: &[u8], state: &mut State, trusted: bool) -> Read<()> {
    let layout = Layout::read(table, false)?;
    let selection = layout.select(&state.work)?;
    for index in 0..layout.lookup_count()? {
        if !selection.active[index] {
            continue;
        }
        let lookup = layout.lookup(index, &state.work)?;
        if !(trusted && selection.certain[index]) {
            state.refuse_lookup(&lookup, false)?;
            continue;
        }
        // A change that one glyph makes is the context of the next, so the lookup
        // is read again for as long as it adds glyphs or changes.
        loop {
            let before = (state.reach.count(), state.edges.len());
            let (rules, caught) = substitutions(&layout, &lookup, state)?;
            if (state.reach.count(), state.edges.len()) == before {
                if !rules.is_empty() {
                    state.steps.push(Ctx1::new(index as u16, rules));
                }
                state.refuse_caught(caught)?;
                break;
            }
        }
    }
    Ok(())
}

/// The rules of a lookup that every text meets, and what it does that the plan
/// cannot. The glyphs that this takes are refused already.
fn substitutions(layout: &Layout, lookup: &Lookup, state: &mut State) -> Read<(Vec<Rule>, Caught)> {
    let live = state.live()?;
    let skips = state.skips(lookup.flag, &live)?;
    let (mut rules, mut caught) = (Vec::new(), Caught::new(skips));
    if skips {
        state.refuse_lookup(lookup, false)?;
        return Ok((rules, caught));
    }
    match lookup.kind {
        1 => {
            let (mut pairs, mut seen) = (Vec::new(), Glyphs::default());
            for &subtable in &lookup.subtables {
                let coverage = Coverage::read(subtable.offset16(2)?, &state.work)?;
                for (glyph, index) in coverage.live(&live, &state.work)? {
                    state.work.spend(1)?;
                    // The first subtable that covers a glyph is the one that changes it.
                    if seen.insert(glyph) {
                        pairs.push((glyph, single(subtable, glyph, index)?));
                    }
                }
            }
            if let Some(rule) = rule(pairs, None, None, state)? {
                rules.push(rule);
            }
        }
        2 | 3 | 8 => state.refuse_lookup(lookup, false)?,
        4 => {
            for &subtable in &lookup.subtables {
                each_ligature(subtable, &live, &state.work, |first, rest| {
                    caught.ligature(first, rest, &live);
                    Ok(())
                })?;
            }
        }
        5 | 6 => {
            for &subtable in &lookup.subtables {
                let mut simple = Vec::new();
                context::rules(subtable, lookup.kind == 6, &live, &state.work, |r| {
                    match context_rule(layout, &r, &live, state)? {
                        Outcome::Dead => {}
                        Outcome::Refuse => caught.rule(&r, &live, &state.work)?,
                        Outcome::Simple(pairs, prev, next) => simple.push((pairs, prev, next)),
                    }
                    Ok(())
                })?;
                for glyph in caught.glyphs.iter() {
                    state.refuse(glyph)?;
                }
                for (pairs, prev, next) in simple {
                    rules.extend(rule(pairs, prev, next, state)?);
                }
            }
        }
        _ => return Err(fail("a lookup of an unknown type")),
    }
    Ok((rules, caught))
}

/// What a context rule means for the plan.
enum Outcome {
    /// No string the plan takes matches it.
    Dead,
    /// It does what the plan cannot: what it matches is refused.
    Refuse,
    /// One glyph changed by the glyph before and the one after.
    Simple(Vec<(u16, u16)>, Option<GlyphSet>, Option<GlyphSet>),
}

fn context_rule(layout: &Layout, rule: &context::Rule, live: &Glyphs, state: &State) -> Read<Outcome> {
    if !may_match(rule, live, &state.work)? {
        return Ok(Outcome::Dead);
    }
    let simple = rule.input.is_empty()
        && rule.backtrack.len() <= 1
        && rule.lookahead.len() <= 1
        && rule.records.iter().all(|r| r.0 == 0);
    if !simple {
        return Ok(Outcome::Refuse);
    }
    let mut pairs = Vec::with_capacity(rule.first.len());
    for &glyph in rule.first {
        let mut out = glyph;
        for &(_, index) in &rule.records {
            let nested = layout.lookup(index as usize, &state.work)?;
            if nested.kind != 1 || state.gdef.skips(nested.flag, out) {
                return Ok(Outcome::Refuse);
            }
            out = single_lookup(&nested, out, &state.work)?.unwrap_or(out);
        }
        pairs.push((glyph, out));
    }
    let set = |parts: &[Part]| parts.first().map(|p| p.set(&state.work)).transpose();
    Ok(Outcome::Simple(pairs, set(&rule.backtrack)?, set(&rule.lookahead)?))
}

/// A rule of the plan from `pairs`, after refusing the glyphs it would turn
/// into marks or into glyphs that are already refused. Later lookups do not see
/// a refused glyph, so a change into one is refused here or never.
fn rule(
    mut pairs: Vec<(u16, u16)>,
    prev: Option<GlyphSet>,
    next: Option<GlyphSet>,
    state: &mut State,
) -> Read<Option<Rule>> {
    // The edges come first, so that refusing a glyph also refuses what this rule
    // turns into it.
    for &(from, to) in &pairs {
        state.work.spend(state.edges.len())?;
        if from != to && state.gdef.class(to) != MARK && !state.edges.contains(&(from, to)) {
            state.edges.push((from, to));
            state.reach.insert(to);
        }
    }
    for &(from, to) in &pairs {
        if from != to && (state.gdef.class(to) == MARK || state.bad.contains(to)) {
            state.refuse(from)?;
        }
    }
    pairs.retain(|&(from, _)| !state.bad.contains(from));
    if pairs.is_empty() {
        return Ok(None);
    }
    sort_by_key(&mut pairs, |&(from, to)| pack(&[from, to]));
    pairs.dedup_by_key(|p| p.0);
    Ok(Some(Rule { pairs: pairs.into_boxed_slice(), prev, next }))
}

/// What single substitution `lookup` makes of `glyph`, if it covers it.
fn single_lookup(lookup: &Lookup, glyph: u16, work: &Work) -> Read<Option<u16>> {
    for &subtable in &lookup.subtables {
        work.spend(1)?;
        if let Some(index) = Coverage::read(subtable.offset16(2)?, work)?.index(glyph) {
            return single(subtable, glyph, index).map(Some);
        }
    }
    Ok(None)
}

/// What a single substitution subtable makes of `glyph`, at `index` in its coverage.
fn single(subtable: Data, glyph: u16, index: u16) -> Read<u16> {
    match subtable.u16(0)? {
        1 => Ok(glyph.wrapping_add(subtable.i16(4)? as u16)),
        2 => {
            if index >= subtable.u16(4)? {
                return Err(fail("a coverage index past the substitutes"));
            }
            subtable.u16(6 + 2 * index as usize)
        }
        _ => Err(fail("a single substitution of an unknown format")),
    }
}

/// Gives each ligature of a subtable that starts at a glyph of `live`: that
/// glyph, and the glyphs after it.
fn each_ligature(
    subtable: Data,
    live: &Glyphs,
    work: &Work,
    mut each: impl FnMut(u16, &[u16]) -> Read<()>,
) -> Read<()> {
    if subtable.u16(0)? != 1 {
        return Err(fail("a ligature substitution of an unknown format"));
    }
    let coverage = Coverage::read(subtable.offset16(2)?, work)?;
    let sets = subtable.u16(4)? as usize;
    subtable.records(6, sets, 2, work)?;
    for (glyph, index) in coverage.live(live, work)? {
        let index = index as usize;
        if index >= sets {
            continue;
        }
        let set = subtable.offset16(6 + 2 * index)?;
        let count = set.u16(0)? as usize;
        set.records(2, count, 2, work)?;
        for i in 0..count {
            let ligature = set.offset16(2 + 2 * i)?;
            let components = ligature.u16(2)? as usize;
            if components == 0 {
                return Err(fail("a ligature of no glyphs"));
            }
            ligature.records(4, components - 1, 2, work)?;
            let rest: Vec<u16> = (1..components).map(|k| ligature.u16(2 + 2 * k)).collect::<Read<_>>()?;
            each(glyph, &rest)?;
        }
    }
    Ok(())
}

/// Reads GPOS: every lookup that may apply must be pairs that change only the
/// advance of the first glyph, which the backend learns from the system.
pub(super) fn gpos(table: &[u8], state: &mut State) -> Read<()> {
    let layout = Layout::read(table, true)?;
    let selection = layout.select(&state.work)?;
    for (index, _) in selection.active.iter().enumerate().filter(|a| *a.1) {
        let lookup = layout.lookup(index, &state.work)?;
        let live = state.live()?;
        let mut pairs = lookup.kind == 2 && !state.skips(lookup.flag, &live)?;
        for &subtable in lookup.subtables.iter().take(if pairs { usize::MAX } else { 0 }) {
            let format = subtable.u16(0)?;
            let (first, second) = (subtable.u16(4)?, subtable.u16(6)?);
            // XAdvance, and its device or variation table.
            pairs &= (format == 1 || format == 2) && first & !0x0044 == 0 && second == 0;
        }
        if !pairs {
            state.refuse_lookup(&lookup, true)?;
        }
    }
    Ok(())
}
