//! Where the panels of a dock are, and what a move makes of that.

use std::collections::HashSet;
use std::fmt::{self, Write};
use std::str::FromStr;

use organza::Rect;

/// The line between two places.
pub(super) const LINE: f32 = 1.;
/// The share of the room of a place that a panel gets at its side, and at the side of the whole dock.
const HALF: f32 = 0.5;
const QUARTER: f32 = 0.25;
/// How deep a layout that is read from a text may go.
const DEEPEST: usize = 32;

/// Where the panels of a [`Theme::dock`](crate::Theme::dock) are, by their ids:
/// one place with the panels behind each other as tabs, or places side by side
/// or under each other, each with its share of the room.
///
/// It is plain data. To save it write it as a text, which reads back as the same layout:
///
/// ```
/// use organza_widgets::DockLayout;
///
/// let layout = DockLayout::row([
///     (0.25, DockLayout::tabs(["files", "search"])),
///     (0.75, DockLayout::column([(0.7, DockLayout::tabs(["code"])), (0.3, DockLayout::tabs(["terminal"]))])),
/// ]);
/// let saved = layout.to_string();
/// assert_eq!(saved.parse(), Ok(layout));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub enum DockLayout {
    /// Panels in one place, of which the one with the index `shown` shows.
    Tabs {
        /// The ids of the panels, in the order of their tabs.
        panels: Vec<String>,
        /// The index of the panel that shows.
        shown: usize,
    },
    /// Places side by side, each with its share.
    Row(Vec<(f32, DockLayout)>),
    /// Places under each other, each with its share.
    Column(Vec<(f32, DockLayout)>),
}

/// A side of a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Right,
    Up,
    Down,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Up, Side::Down];

    fn is_beside(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }

    /// Whether it comes before what is there.
    fn is_before(self) -> bool {
        matches!(self, Side::Left | Side::Up)
    }

    /// The part of `r` at this side that is `share` of it.
    pub fn of(self, r: Rect, share: f32) -> Rect {
        let (w, h) = if self.is_beside() { (r.w * share, r.h) } else { (r.w, r.h * share) };
        match self {
            Side::Left | Side::Up => Rect::new(r.x, r.y, w, h),
            Side::Right => Rect::new(r.right() - w, r.y, w, h),
            Side::Down => Rect::new(r.x, r.bottom() - h, w, h),
        }
    }
}

/// Where a panel goes. A path is the index of the part at each level.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Target {
    /// Among the tabs of a place, before the one with the index.
    Tab(Vec<usize>, usize),
    /// Into a place of its own at a side of another one.
    Side(Vec<usize>, Side),
}

impl Target {
    /// The share of the room that the panel gets there.
    pub fn share(&self) -> f32 {
        if matches!(self, Target::Side(path, _) if path.is_empty()) { QUARTER } else { HALF }
    }
}

/// A place with its tabs.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Place {
    pub path: Vec<usize>,
    pub panels: Vec<String>,
    pub shown: usize,
    pub bar: Rect,
    pub body: Rect,
}

impl Place {
    pub fn whole(&self) -> Rect {
        self.bar.union(&self.body)
    }
}

/// The line between two parts of a row or a column.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Edge {
    pub path: Vec<usize>,
    /// The part before it.
    pub index: usize,
    /// Whether the parts stand side by side.
    pub is_row: bool,
    pub line: Rect,
    /// The length of all the parts together, and the shares of the two beside the line.
    pub room: f32,
    pub shares: [f32; 2],
}

impl DockLayout {
    /// One place with the panels `ids` as tabs, of which the first shows.
    pub fn tabs(ids: impl IntoIterator<Item = impl Into<String>>) -> DockLayout {
        DockLayout::Tabs { panels: ids.into_iter().map(Into::into).collect(), shown: 0 }
    }

    /// `parts` side by side, each with its share of the width, such as 0.25.
    pub fn row(parts: impl IntoIterator<Item = (f32, DockLayout)>) -> DockLayout {
        DockLayout::Row(parts.into_iter().collect())
    }

    /// `parts` under each other, each with its share of the height.
    pub fn column(parts: impl IntoIterator<Item = (f32, DockLayout)>) -> DockLayout {
        DockLayout::Column(parts.into_iter().collect())
    }

    /// Whether the panel `id` is somewhere, or else closed.
    pub fn holds(&self, id: &str) -> bool {
        match self {
            DockLayout::Tabs { panels, .. } => panels.iter().any(|panel| panel == id),
            DockLayout::Row(parts) | DockLayout::Column(parts) => parts.iter().any(|(_, part)| part.holds(id)),
        }
    }

    /// Shows the panel `id` where it is. One that is closed comes to the end of the first place.
    pub fn open(&mut self, id: &str) {
        let is_there = self.holds(id);
        let place = if is_there { self.place_of(id) } else { Some(self.first()) };
        if let Some(DockLayout::Tabs { panels, shown }) = place {
            if !is_there {
                panels.push(id.to_string());
            }
            *shown = panels.iter().position(|panel| panel == id).unwrap_or(0);
        }
    }

    /// Takes the panel `id` away, and its place when it was alone there.
    pub fn close(&mut self, id: &str) {
        self.blank(id);
        *self = std::mem::replace(self, DockLayout::nothing()).tidy();
    }

    fn nothing() -> DockLayout {
        DockLayout::Tabs { panels: Vec::new(), shown: 0 }
    }

    /// The place that holds the panel `id`.
    fn place_of(&mut self, id: &str) -> Option<&mut DockLayout> {
        match self {
            DockLayout::Tabs { panels, .. } if !panels.iter().any(|panel| panel == id) => None,
            DockLayout::Tabs { .. } => Some(self),
            DockLayout::Row(parts) | DockLayout::Column(parts) => {
                parts.iter_mut().find_map(|(_, part)| part.place_of(id))
            }
        }
    }

    /// The first place.
    fn first(&mut self) -> &mut DockLayout {
        if matches!(self, DockLayout::Row(parts) | DockLayout::Column(parts) if parts.is_empty()) {
            *self = DockLayout::nothing();
        }
        match self {
            DockLayout::Tabs { .. } => self,
            DockLayout::Row(parts) | DockLayout::Column(parts) => parts[0].1.first(),
        }
    }

    /// Leaves an empty id where the panel `id` was, so that the paths and the indices stay as they are.
    fn blank(&mut self, id: &str) {
        if let Some(DockLayout::Tabs { panels, .. }) = self.place_of(id) {
            panels.iter_mut().filter(|panel| *panel == id).for_each(String::clear);
        }
    }

    fn at(&mut self, path: &[usize]) -> Option<&mut DockLayout> {
        let Some((&first, rest)) = path.split_first() else { return Some(self) };
        match self {
            DockLayout::Tabs { .. } => None,
            DockLayout::Row(parts) | DockLayout::Column(parts) => parts.get_mut(first)?.1.at(rest),
        }
    }

    /// The layout after the panel `id` went to `to`.
    pub(super) fn moved(&self, id: &str, to: &Target) -> DockLayout {
        let mut next = self.clone();
        next.blank(id);
        match to {
            Target::Tab(path, index) => {
                if let Some(DockLayout::Tabs { panels, shown }) = next.at(path) {
                    *shown = (*index).min(panels.len());
                    panels.insert(*shown, id.to_string());
                }
            }
            Target::Side(path, side) => {
                if let Some(place) = next.at(path) {
                    let share = to.share();
                    let there = (1. - share, std::mem::replace(place, DockLayout::nothing()));
                    let new = (share, DockLayout::tabs([id]));
                    let parts = if side.is_before() { vec![new, there] } else { vec![there, new] };
                    *place = if side.is_beside() { DockLayout::Row(parts) } else { DockLayout::Column(parts) };
                }
            }
        }
        next.tidy()
    }

    /// The layout with the panels alone that `is_known` knows, each of them once.
    pub(super) fn cleaned(&self, is_known: impl Fn(&str) -> bool) -> DockLayout {
        fn blank(layout: &mut DockLayout, is_known: &dyn Fn(&str) -> bool, seen: &mut HashSet<String>) {
            match layout {
                DockLayout::Tabs { panels, .. } => {
                    for panel in panels {
                        if !is_known(panel) || !seen.insert(panel.clone()) {
                            panel.clear();
                        }
                    }
                }
                DockLayout::Row(parts) | DockLayout::Column(parts) => {
                    parts.iter_mut().for_each(|(_, part)| blank(part, is_known, seen));
                }
            }
        }
        let mut next = self.clone();
        blank(&mut next, &is_known, &mut HashSet::new());
        next.tidy()
    }

    /// The same without empty places, and without a row in a row. The shares of each row and column are 1 together.
    fn tidy(self) -> DockLayout {
        self.tidied().unwrap_or_else(DockLayout::nothing)
    }

    fn tidied(self) -> Option<DockLayout> {
        let (parts, is_row) = match self {
            DockLayout::Tabs { mut panels, shown } => {
                let before = panels.iter().take(shown).filter(|panel| !panel.is_empty()).count();
                panels.retain(|panel| !panel.is_empty());
                let last = panels.len().checked_sub(1)?;
                return Some(DockLayout::Tabs { panels, shown: before.min(last) });
            }
            DockLayout::Row(parts) => (parts, true),
            DockLayout::Column(parts) => (parts, false),
        };
        let even = 1. / parts.len() as f32;
        let mut out: Vec<(f32, DockLayout)> = Vec::with_capacity(parts.len());
        for (share, part) in parts {
            let share = if share.is_finite() && share > 0. { share } else { even };
            match (part.tidied(), is_row) {
                (None, _) => {}
                (Some(DockLayout::Row(inner)), true) | (Some(DockLayout::Column(inner)), false) => {
                    out.extend(inner.into_iter().map(|(part, layout)| (share * part, layout)));
                }
                (Some(part), _) => out.push((share, part)),
            }
        }
        if out.len() < 2 {
            return out.pop().map(|(_, part)| part);
        }
        let all: f32 = out.iter().map(|(share, _)| share).sum();
        out.iter_mut().for_each(|(share, _)| *share /= all);
        Some(if is_row { DockLayout::Row(out) } else { DockLayout::Column(out) })
    }

    /// The same with every first tab shown and no shares: two layouts with one shape have the same tabs and lines.
    pub(super) fn shape(&self) -> DockLayout {
        let bare = |parts: &[(f32, DockLayout)]| parts.iter().map(|(_, part)| (0., part.shape())).collect();
        match self {
            DockLayout::Tabs { panels, .. } => DockLayout::Tabs { panels: panels.clone(), shown: 0 },
            DockLayout::Row(parts) => DockLayout::Row(bare(parts)),
            DockLayout::Column(parts) => DockLayout::Column(bare(parts)),
        }
    }

    /// Gives the two parts beside a line the shares `shares`.
    pub(super) fn share_out(&mut self, path: &[usize], index: usize, shares: [f32; 2]) {
        if let Some(DockLayout::Row(parts) | DockLayout::Column(parts)) = self.at(path) {
            for (part, share) in parts.iter_mut().skip(index).zip(shares) {
                part.0 = share;
            }
        }
    }

    /// The places and the lines of a tidy layout in `r`, with tabs that are `bar` high.
    pub(super) fn arrange(&self, r: Rect, bar: f32, gap: f32) -> (Vec<Place>, Vec<Edge>) {
        let mut found = (Vec::new(), Vec::new());
        self.arrange_in(r, bar, gap, &mut Vec::new(), &mut found);
        found
    }

    fn arrange_in(&self, r: Rect, bar: f32, gap: f32, path: &mut Vec<usize>, found: &mut (Vec<Place>, Vec<Edge>)) {
        let (parts, is_row) = match self {
            DockLayout::Tabs { panels, .. } if panels.is_empty() => return,
            DockLayout::Tabs { panels, shown } => {
                let bar = bar.min(r.h);
                found.0.push(Place {
                    path: path.clone(),
                    panels: panels.clone(),
                    shown: *shown,
                    bar: Rect::new(r.x, r.y, r.w, bar),
                    body: Rect::new(r.x, r.y + bar, r.w, r.h - bar),
                });
                return;
            }
            DockLayout::Row(parts) => (parts, true),
            DockLayout::Column(parts) => (parts, false),
        };
        let lines = parts.len().saturating_sub(1) as f32 * gap;
        let room = (if is_row { r.w } else { r.h } - lines).max(0.);
        let (mut share, mut from) = (0., 0.);
        for (index, (part_share, part)) in parts.iter().enumerate() {
            // Whole pixels, so that no gap opens between two parts.
            let start = f32::round(share * room);
            share += part_share;
            let length = (share * room).round() - start;
            let of = |at: f32, length: f32| {
                if is_row { Rect::new(r.x + at, r.y, length, r.h) } else { Rect::new(r.x, r.y + at, r.w, length) }
            };
            path.push(index);
            part.arrange_in(of(from, length), bar, gap, path, found);
            path.pop();
            from += length;
            if let Some((next, _)) = parts.get(index + 1) {
                let line = of(from, gap);
                let shares = [*part_share, *next];
                found.1.push(Edge { path: path.clone(), index, is_row, line, room, shares });
                from += gap;
            }
        }
    }
}

/// The place that is next to `from` at `side`: of several the one that has the most of that side.
pub(super) fn neighbour(places: &[Place], from: usize, side: Side, gap: f32) -> Option<usize> {
    let r = places[from].whole();
    let shared = |a: (f32, f32), b: (f32, f32)| a.1.min(b.1) - a.0.max(b.0);
    let touches = |a: f32, b: f32| (a - b).abs() < gap + 0.5;
    let beside = places.iter().enumerate().filter_map(|(index, place)| {
        let p = place.whole();
        let (is_next, common) = match side {
            Side::Left => (touches(p.right(), r.x), shared((p.y, p.bottom()), (r.y, r.bottom()))),
            Side::Right => (touches(p.x, r.right()), shared((p.y, p.bottom()), (r.y, r.bottom()))),
            Side::Up => (touches(p.bottom(), r.y), shared((p.x, p.right()), (r.x, r.right()))),
            Side::Down => (touches(p.y, r.bottom()), shared((p.x, p.right()), (r.x, r.right()))),
        };
        (index != from && is_next && common > 0.).then_some((common, index))
    });
    // Of two with the same the first one, which is the last of the largest from behind.
    beside.rev().max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, index)| index)
}

/// Writes the layout as a text to save, such as `row(0.25 tabs("files"* "search") 0.75 tabs("code"*))`. The star is
/// at the panel that shows.
impl fmt::Display for DockLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (name, parts) = match self {
            DockLayout::Tabs { panels, shown } => {
                f.write_str("tabs(")?;
                for (index, id) in panels.iter().enumerate() {
                    f.write_str(if index == 0 { "\"" } else { " \"" })?;
                    for c in id.chars() {
                        if matches!(c, '"' | '\\') {
                            f.write_char('\\')?;
                        }
                        f.write_char(c)?;
                    }
                    f.write_str(if index == *shown { "\"*" } else { "\"" })?;
                }
                return f.write_str(")");
            }
            DockLayout::Row(parts) => ("row(", parts),
            DockLayout::Column(parts) => ("column(", parts),
        };
        f.write_str(name)?;
        for (index, (share, part)) in parts.iter().enumerate() {
            if index > 0 {
                f.write_str(" ")?;
            }
            write!(f, "{share} {part}")?;
        }
        f.write_str(")")
    }
}

/// A text that is no [`DockLayout`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoDockLayout {
    /// The byte at which it stops being one.
    pub at: usize,
}

impl fmt::Display for NoDockLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not the layout of a dock from byte {} on", self.at)
    }
}

impl std::error::Error for NoDockLayout {}

/// Reads what [`DockLayout`] writes as a text.
impl FromStr for DockLayout {
    type Err = NoDockLayout;

    fn from_str(words: &str) -> Result<DockLayout, NoDockLayout> {
        let mut rest = words;
        let read = read(&mut rest, 0).filter(|_| rest.trim().is_empty());
        read.ok_or(NoDockLayout { at: words.len() - rest.len() })
    }
}

/// Takes `word` from the start of `rest`, after white space.
fn takes(rest: &mut &str, word: &str) -> bool {
    let after = rest.trim_start().strip_prefix(word);
    *rest = after.unwrap_or(rest);
    after.is_some()
}

fn read(rest: &mut &str, depth: usize) -> Option<DockLayout> {
    if depth > DEEPEST {
        return None;
    }
    if takes(rest, "tabs(") {
        let (mut panels, mut shown) = (Vec::new(), 0);
        while !takes(rest, ")") {
            panels.push(read_id(rest)?);
            if rest.starts_with('*') && takes(rest, "*") {
                shown = panels.len() - 1;
            }
        }
        return Some(DockLayout::Tabs { panels, shown });
    }
    let is_row = takes(rest, "row(");
    if !is_row && !takes(rest, "column(") {
        return None;
    }
    let mut parts = Vec::new();
    while !takes(rest, ")") {
        let start = rest.trim_start();
        let end = start.find(|c: char| !matches!(c, '0'..='9' | '.' | 'e' | 'E' | '-' | '+'))?;
        let share: f32 = start[..end].parse().ok()?;
        *rest = &start[end..];
        parts.push((share, read(rest, depth + 1)?));
    }
    Some(if is_row { DockLayout::Row(parts) } else { DockLayout::Column(parts) })
}

fn read_id(rest: &mut &str) -> Option<String> {
    let start = rest.trim_start().strip_prefix('"')?;
    let mut id = String::new();
    let mut chars = start.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => {
                *rest = &start[at + 1..];
                return Some(id);
            }
            '\\' => id.push(chars.next()?.1),
            c => id.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(words: &str) -> DockLayout {
        words.parse().expect(words)
    }

    /// The layout after `id` went to `to`, as a text.
    fn moved(from: &str, id: &str, to: Target) -> String {
        layout(from).moved(id, &to).to_string()
    }

    const PAGE: &str = r#"row(0.25 tabs("a"* "b") 0.75 column(0.5 tabs("c"*) 0.5 tabs("d"*)))"#;

    #[test]
    fn a_panel_among_the_tabs_of_its_own_place_changes_its_order() {
        let tabs = r#"tabs("a"* "b" "c")"#;
        assert_eq!(moved(tabs, "a", Target::Tab(vec![], 3)), r#"tabs("b" "c" "a"*)"#);
        assert_eq!(moved(tabs, "c", Target::Tab(vec![], 0)), r#"tabs("c"* "a" "b")"#);
        assert_eq!(moved(tabs, "b", Target::Tab(vec![], 1)), r#"tabs("a" "b"* "c")"#);
    }

    #[test]
    fn a_place_that_loses_its_last_panel_goes_and_the_others_take_its_room() {
        let to = Target::Tab(vec![0], 1);
        assert_eq!(moved(PAGE, "c", to), r#"row(0.25 tabs("a" "c"* "b") 0.75 tabs("d"*))"#);
        let three = r#"row(0.5 tabs("a"*) 0.25 tabs("b"*) 0.25 tabs("c"*))"#;
        assert_eq!(moved(three, "a", Target::Tab(vec![1], 9)), r#"row(0.5 tabs("b" "a"*) 0.5 tabs("c"*))"#);
    }

    #[test]
    fn a_panel_at_a_side_gets_a_place_there_in_the_row_that_there_is() {
        let to = |path: &[usize], side| Target::Side(path.to_vec(), side);
        let row = moved(PAGE, "b", to(&[0], Side::Right));
        assert_eq!(row, r#"row(0.125 tabs("a"*) 0.125 tabs("b"*) 0.75 column(0.5 tabs("c"*) 0.5 tabs("d"*)))"#);
        let under = moved(PAGE, "b", to(&[0], Side::Down));
        assert!(under.starts_with(r#"row(0.25 column(0.5 tabs("a"*) 0.5 tabs("b"*)) 0.75"#), "{under}");
        let whole = moved(PAGE, "b", to(&[], Side::Up));
        assert!(whole.starts_with(r#"column(0.25 tabs("b"*) 0.75 row(0.25 tabs("a"*)"#), "{whole}");
        // A panel that is alone goes nowhere at its own side.
        assert_eq!(moved(r#"tabs("a"*)"#, "a", to(&[], Side::Left)), r#"tabs("a"*)"#);
    }

    #[test]
    fn panels_open_and_close() {
        let mut page = layout(PAGE);
        page.open("b");
        assert!(page.to_string().contains(r#"tabs("a" "b"*)"#));
        page.close("b");
        page.open("new");
        assert!(page.to_string().contains(r#"tabs("a" "new"*)"#) && !page.holds("b"));
        for id in ["a", "new", "c", "d"] {
            page.close(id);
        }
        assert_eq!(page.to_string(), "tabs()");
        page.close("d");
        page.open("d");
        assert_eq!(page.to_string(), r#"tabs("d"*)"#);
        let mut none = DockLayout::row([]);
        none.open("a");
        assert!(none.holds("a"));
    }

    #[test]
    fn a_layout_is_cleaned_of_panels_that_are_unknown_or_there_twice() {
        let odd = r#"row(-1 tabs("a" "gone"*) 3 tabs("a"*) NaN tabs())"#.replace("NaN", "0");
        assert_eq!(layout(&odd).cleaned(|id| id == "a").to_string(), r#"tabs("a"*)"#);
        let row = DockLayout::row([(f32::NAN, DockLayout::tabs(["a"])), (0.5, DockLayout::tabs(["b"]))]);
        assert_eq!(row.cleaned(|_| true).to_string(), r#"row(0.5 tabs("a"*) 0.5 tabs("b"*))"#);
    }

    #[test]
    fn a_layout_reads_back_as_it_was_written_and_anything_else_is_refused() {
        let ids = DockLayout::Tabs { panels: vec!["say \"hi\"".into(), "\\".into(), "ä) *".into()], shown: 2 };
        let page = DockLayout::column([(1. / 3., ids), (2. / 3., layout(PAGE))]);
        assert_eq!(page.to_string().parse(), Ok(page));
        for (words, at) in [("", 0), ("tabs(\"a\"", 8), ("tabs(\"a\") x", 9), ("row(x tabs())", 4), ("tabs(\"a", 5)] {
            assert_eq!(words.parse::<DockLayout>(), Err(NoDockLayout { at }), "{words}");
        }
        assert!("row(1 ".repeat(100_000).parse::<DockLayout>().is_err());
    }

    #[test]
    fn the_places_fill_the_room_without_a_gap() {
        let r = Rect::new(0., 0., 402., 301.);
        let (places, lines) = layout(PAGE).arrange(r, 30., LINE);
        let whole: Vec<Rect> = places.iter().map(Place::whole).collect();
        assert_eq!(
            whole,
            [Rect::new(0., 0., 100., 301.), Rect::new(101., 0., 301., 150.), Rect::new(101., 151., 301., 150.)]
        );
        assert_eq!(places[1].body, Rect::new(101., 30., 301., 120.));
        // The lines of the parts in a part come first.
        assert_eq!(
            lines.iter().map(|edge| edge.line).collect::<Vec<_>>(),
            [Rect::new(100., 0., 1., 301.), Rect::new(101., 150., 301., 1.),]
        );
        assert_eq!(
            (neighbour(&places, 0, Side::Right, LINE), neighbour(&places, 2, Side::Left, LINE)),
            (Some(1), Some(0))
        );
        assert_eq!((neighbour(&places, 1, Side::Down, LINE), neighbour(&places, 1, Side::Up, LINE)), (Some(2), None));
        assert!(DockLayout::nothing().arrange(r, 30., LINE).0.is_empty());
    }
}
