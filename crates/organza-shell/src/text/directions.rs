//! The direction of each character of a paragraph: Unicode's bidirectional algorithm (UAX #9), for the systems that
//! do not have it at hand.

use std::ops::Range;

use organza::order::sort_by_key;

mod data;

#[cfg(test)]
mod tests;

/// The classes of the algorithm, in the order of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(clippy::upper_case_acronyms, reason = "the names that Unicode has")]
enum Class {
    /// Letters to the right, to the left, and to the left with the numbers of Arabic.
    L,
    R,
    AL,
    /// European numbers, and what separates and ends them.
    EN,
    ES,
    ET,
    /// Arabic numbers, and what separates numbers of either kind.
    AN,
    CS,
    /// Marks on the character before them, and characters that show nothing.
    NSM,
    BN,
    /// The ends of paragraphs and of fields, spaces, and the other neutral characters.
    B,
    S,
    WS,
    ON,
    /// The marks that open a part of another direction, and the one that closes it.
    LRE,
    LRO,
    RLE,
    RLO,
    PDF,
    /// The marks that set a part apart from the text around it, and the one that ends it.
    LRI,
    RLI,
    FSI,
    PDI,
}

use Class::{AL, AN, B, BN, CS, EN, ES, ET, FSI, L, LRE, LRI, LRO, NSM, ON, PDF, PDI, R, RLE, RLI, RLO, S, WS};

/// The classes, each at the place that the table names it by.
const EVERY: [Class; 23] =
    [L, R, AL, EN, ES, ET, AN, CS, NSM, BN, B, S, WS, ON, LRE, LRO, RLE, RLO, PDF, LRI, RLI, FSI, PDI];

/// The most levels that parts lie in each other, and the most brackets that are open at once.
const MAX_LEVEL: u8 = 125;
const MAX_OPEN: usize = 63;

impl Class {
    fn of(code: u32) -> Class {
        let after = data::CLASSES.partition_point(|&change| change >> 5 <= code);
        EVERY[(data::CLASSES[after - 1] & 0x1F) as usize]
    }

    /// Whether it is a mark that sets a part apart.
    fn sets_apart(self) -> bool {
        matches!(self, LRI | RLI | FSI)
    }

    /// Whether the algorithm works as if the character were not there.
    fn is_left_out(self) -> bool {
        matches!(self, BN | LRE | LRO | RLE | RLO | PDF)
    }

    /// Whether it takes the direction of what is around it.
    fn is_neutral(self) -> bool {
        matches!(self, B | S | WS | ON | LRI | RLI | FSI | PDI)
    }

    /// The direction it stands for between neutral characters, where numbers run to the left.
    fn strong(self) -> Option<Class> {
        match self {
            L => Some(L),
            R | AL | EN | AN => Some(R),
            _ => None,
        }
    }
}

/// The direction of a level.
fn direction(level: u8) -> Class {
    if level % 2 == 1 { R } else { L }
}

/// The least level above `level` that runs to the left, or that runs to the right.
fn above(level: u8, leftward: bool) -> u8 {
    if (level % 2 == 1) == leftward { level + 2 } else { level + 1 }
}

/// The memory that the levels are found in.
#[derive(Default)]
pub struct Directions {
    levels: Vec<u8>,
    /// The class of each character, and what the rules make of it.
    own: Vec<Class>,
    classes: Vec<Class>,
    /// The places of the characters that are not left out.
    kept: Vec<usize>,
    runs: Vec<Run>,
    /// The runs that end with a mark which sets a part apart, until that part ends.
    waiting: Vec<usize>,
    /// The places of the part that the rules work on.
    places: Vec<usize>,
    marks: Vec<Open>,
    /// The bracket that closes each open one, and the pairs, as places in the part.
    open: Vec<(u32, usize)>,
    pairs: Vec<(usize, usize)>,
}

impl Directions {
    /// The level of each character of `codes`, a paragraph that runs to the left if `rtl` says so: an even one runs to
    /// the right and an odd one to the left. A character that shows nothing has the level of the one before it.
    pub fn levels(&mut self, codes: &[u32], rtl: bool) -> &[u8] {
        let base = u8::from(rtl);
        self.own.clear();
        self.own.extend(codes.iter().map(|&code| Class::of(code)));
        self.classes.clone_from(&self.own);
        self.levels.clear();
        self.levels.resize(codes.len(), base);
        explicit(&self.own, base, &mut self.classes, &mut self.levels, &mut self.marks);
        self.find_runs();
        for first in 0..self.runs.len() {
            if !self.runs[first].starts {
                continue;
            }
            let (start, end) = self.gather(first, base);
            let Directions { levels, own, classes, places, open, pairs, .. } = self;
            weak(places, start, classes);
            find_pairs(codes, places, classes, open, pairs);
            brackets(own, places, start, pairs, levels, classes);
            neutral(places, start, end, levels, classes);
        }
        let Directions { levels, own, classes, kept, .. } = self;
        for &i in kept.iter() {
            levels[i] += match (levels[i] % 2, classes[i]) {
                (0, R) | (1, L | EN | AN) => 1,
                (0, EN | AN) => 2,
                _ => 0,
            };
        }
        // Spaces at the end of the paragraph or before the end of a field are in the direction of the paragraph.
        let mut ends = true;
        for (class, level) in own.iter().zip(levels.iter_mut()).rev() {
            ends = matches!(class, B | S)
                || ends && (*class == WS || class.sets_apart() || *class == PDI || class.is_left_out());
            if ends {
                *level = base;
            }
        }
        let mut before = base;
        for (class, level) in own.iter().zip(levels.iter_mut()) {
            if class.is_left_out() {
                *level = before;
            }
            before = *level;
        }
        levels
    }

    /// The rule X10: the parts that the other rules work on, each a chain of runs.
    fn find_runs(&mut self) {
        let Directions { levels, own, kept, runs, waiting, .. } = self;
        kept.clear();
        kept.extend((0..own.len()).filter(|&i| !own[i].is_left_out()));
        runs.clear();
        waiting.clear();
        let mut start = 0;
        for run in kept.chunk_by(|&a, &b| levels[a] == levels[b]) {
            let goes_on = (own[run[0]] == PDI).then(|| waiting.pop()).flatten();
            if let Some(before) = goes_on {
                runs[before].next = Some(runs.len());
            }
            if own[run[run.len() - 1]].sets_apart() {
                waiting.push(runs.len());
            }
            runs.push(Run { range: start..start + run.len(), next: None, starts: goes_on.is_none() });
            start += run.len();
        }
    }

    /// Lists the places of the part that starts with the run `first`, and gives the directions of what is before it
    /// and after it. After a part that ends with a mark which sets another one apart is nothing.
    fn gather(&mut self, first: usize, base: u8) -> (Class, Class) {
        let Directions { levels, own, kept, runs, places, .. } = self;
        places.clear();
        let mut last = first;
        places.extend_from_slice(&kept[runs[first].range.clone()]);
        while let Some(next) = runs[last].next {
            places.extend_from_slice(&kept[runs[next].range.clone()]);
            last = next;
        }
        let level = levels[places[0]];
        let before = runs[first].range.start.checked_sub(1).map(|at| kept[at]);
        let after = kept.get(runs[last].range.end).copied();
        let after = after.filter(|_| !own[places[places.len() - 1]].sets_apart());
        let side = |other: Option<usize>| direction(level.max(other.map_or(base, |i| levels[i])));
        (side(before), side(after))
    }
}

/// Characters of one level that follow one another once those that are left out are not there.
struct Run {
    /// Where they are in the list of those that are kept.
    range: Range<usize>,
    /// The run that goes on after what is set apart at the end of this one.
    next: Option<usize>,
    /// Whether it is the first of its part.
    starts: bool,
}

/// Whether the first letter of `classes` runs to the left. What is set apart in it does not count, and what comes
/// after the end of the part it is in does not either.
fn starts_left(classes: &[Class]) -> bool {
    let mut depth = 0usize;
    for &class in classes {
        match class {
            LRI | RLI | FSI => depth += 1,
            PDI if depth == 0 => return false,
            PDI => depth -= 1,
            L if depth == 0 => return false,
            R | AL if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

/// A part that a mark has opened.
struct Open {
    level: u8,
    /// The direction that every character in it takes.
    forced: Option<Class>,
    apart: bool,
}

/// The rules X1 to X8: the levels that the marks of direction give, and the classes that they force.
fn explicit(own: &[Class], base: u8, classes: &mut [Class], levels: &mut [u8], open: &mut Vec<Open>) {
    open.clear();
    open.push(Open { level: base, forced: None, apart: false });
    // The marks that found no level any more, and the parts set apart that did.
    let (mut lost_apart, mut lost, mut apart) = (0usize, 0usize, 0usize);
    for i in 0..own.len() {
        let class = own[i];
        if class == PDI {
            if lost_apart > 0 {
                lost_apart -= 1;
            } else if apart > 0 {
                lost = 0;
                while open.pop().is_some_and(|last| !last.apart) {}
                apart -= 1;
            }
        }
        // The first part is never closed.
        let &Open { level, forced, apart: is_apart } = open.last().expect("the paragraph");
        levels[i] = level;
        if !class.is_left_out() && class != B {
            classes[i] = forced.unwrap_or(class);
        }
        match class {
            LRE | LRO | RLE | RLO => {
                let next = above(level, matches!(class, RLE | RLO));
                if next <= MAX_LEVEL && lost_apart == 0 && lost == 0 {
                    let forced = match class {
                        LRO => Some(L),
                        RLO => Some(R),
                        _ => None,
                    };
                    open.push(Open { level: next, forced, apart: false });
                } else if lost_apart == 0 {
                    lost += 1;
                }
            }
            LRI | RLI | FSI => {
                let next = above(level, class == RLI || class == FSI && starts_left(&own[i + 1..]));
                if next <= MAX_LEVEL && lost_apart == 0 && lost == 0 {
                    apart += 1;
                    open.push(Open { level: next, forced: None, apart: true });
                } else {
                    lost_apart += 1;
                }
            }
            PDF if lost_apart > 0 => {}
            PDF if lost > 0 => lost -= 1,
            PDF if !is_apart && open.len() > 1 => drop(open.pop()),
            B => levels[i] = base,
            _ => {}
        }
    }
}

/// The rules W1 to W7: marks, numbers and what separates them.
fn weak(places: &[usize], start: Class, classes: &mut [Class]) {
    // The class before a mark, and the last letter.
    let (mut before, mut letter) = (start, start);
    for &i in places {
        let class = match classes[i] {
            NSM if before.sets_apart() || before == PDI => ON,
            NSM => before,
            class => class,
        };
        before = class;
        if matches!(class, L | R | AL) {
            letter = class;
        }
        classes[i] = match class {
            EN if letter == AL => AN,
            AL => R,
            class => class,
        };
    }
    for at in 1..places.len().saturating_sub(1) {
        let [a, b, c] = [0, 1, 2].map(|k| classes[places[at - 1 + k]]);
        if a == c && (matches!((a, b), (EN, ES | CS)) || (a, b) == (AN, CS)) {
            classes[places[at]] = a;
        }
    }
    let mut at = 0;
    while at < places.len() {
        let end = places[at..].iter().position(|&i| classes[i] != ET).map_or(places.len(), |length| at + length);
        let number = |at: Option<usize>| at.and_then(|at| places.get(at)).is_some_and(|&i| classes[i] == EN);
        if end > at && (number(at.checked_sub(1)) || number(Some(end))) {
            places[at..end].iter().for_each(|&i| classes[i] = EN);
        }
        at = end + 1;
    }
    let mut letter = start;
    for &i in places {
        match classes[i] {
            ES | ET | CS => classes[i] = ON,
            EN if letter == L => classes[i] = L,
            L | R => letter = classes[i],
            _ => {}
        }
    }
}

/// One of two forms of the same bracket.
fn canonical(code: u32) -> u32 {
    match code {
        0x2329 => 0x3008,
        0x232A => 0x3009,
        code => code,
    }
}

/// The first half of the rule N0: the brackets that belong together, as places in `places`, in their order.
fn find_pairs(
    codes: &[u32],
    places: &[usize],
    classes: &[Class],
    open: &mut Vec<(u32, usize)>,
    pairs: &mut Vec<(usize, usize)>,
) {
    open.clear();
    pairs.clear();
    for (at, &i) in places.iter().enumerate() {
        if classes[i] != ON {
            continue;
        }
        let code = codes[i];
        if let Ok(found) = data::BRACKETS.binary_search_by_key(&code, |pair| pair.0) {
            if open.len() == MAX_OPEN {
                break;
            }
            open.push((canonical(data::BRACKETS[found].1), at));
        } else if let Some(depth) = open.iter().rposition(|&(closing, _)| closing == canonical(code)) {
            pairs.push((open[depth].1, at));
            open.truncate(depth);
        }
    }
    sort_by_key(pairs, |&(open, _)| open as u64);
}

/// The second half: brackets take the direction of what is in them.
fn brackets(
    own: &[Class],
    places: &[usize],
    start: Class,
    pairs: &[(usize, usize)],
    levels: &[u8],
    classes: &mut [Class],
) {
    for &(first, last) in pairs {
        let around = direction(levels[places[first]]);
        let mut found = None;
        for &i in &places[first + 1..last] {
            match classes[i].strong() {
                Some(class) if class == around => {
                    found = Some(around);
                    break;
                }
                Some(class) => found = Some(class),
                None => {}
            }
        }
        let Some(inside) = found else { continue };
        let class = if inside == around {
            around
        } else {
            // What is in them runs the other way. So do they if what is before them does.
            let before = places[..first].iter().rev().find_map(|&i| classes[i].strong()).unwrap_or(start);
            if before == inside { inside } else { around }
        };
        for bracket in [first, last] {
            classes[places[bracket]] = class;
            // The marks on a bracket go with it.
            let marks = places[bracket + 1..].iter().take_while(|&&i| own[i] == NSM);
            marks.for_each(|&i| classes[i] = class);
        }
    }
}

/// The rules N1 and N2: neutral characters take the direction that is on both sides of them, or that of their level.
fn neutral(places: &[usize], start: Class, end: Class, levels: &[u8], classes: &mut [Class]) {
    let mut before = start;
    let mut at = 0;
    while at < places.len() {
        let i = places[at];
        if !classes[i].is_neutral() {
            before = classes[i].strong().unwrap_or(before);
            at += 1;
            continue;
        }
        let stop =
            places[at..].iter().position(|&i| !classes[i].is_neutral()).map_or(places.len(), |length| at + length);
        let after = places.get(stop).map_or(end, |&i| classes[i].strong().unwrap_or(end));
        let class = if before == after { before } else { direction(levels[i]) };
        places[at..stop].iter().for_each(|&i| classes[i] = class);
        at = stop;
    }
}
