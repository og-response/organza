//! Track sizing of CSS grid, for one axis. A pixel track is `minmax(px, px)`,
//! a fraction track is `minmax(0, fr)` and an auto track is `minmax(auto, auto)`.
//! The steps are those of CSS grid: initialise the tracks, size them to the
//! children (spans of one track first, then spans in ascending order),
//! maximise them, expand the fractions, then stretch the auto tracks over
//! the room that is left. As in the grid algorithm, a gap
//! is a track of its own between two tracks, and the lines at the two ends
//! are tracks of no size: the lanes of an axis are gap, track, gap, ..., gap.

use std::ops::Range;

use crate::grid::Track;
use crate::layout_scratch::Stack;
use crate::layout_types::AvailableSpace;

/// A track of one axis while it is sized: the size it has, and the size it may grow to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lane {
    pub track: Track,
    pub base: f32,
    pub limit: f32,
    extra: f32,
    base_plan: f32,
    limit_plan: f32,
    /// A child of the batch takes this track: its growth limit is finite once the batch is done.
    affected: bool,
    /// The growth limit became finite in the last round, so the next round may grow it.
    growable: bool,
}

impl Lane {
    pub fn new(track: Track) -> Lane {
        let mut lane = Lane {
            track,
            base: 0.,
            limit: 0.,
            extra: 0.,
            base_plan: 0.,
            limit_plan: 0.,
            affected: false,
            growable: false,
        };
        lane.reset();
        lane
    }

    fn reset(&mut self) {
        (self.base, self.limit) = match self.track {
            Track::Px(px) => (px.max(0.), px.max(0.)),
            Track::Fr(_) | Track::Auto => (0., f32::INFINITY),
        };
        (self.extra, self.base_plan, self.limit_plan, self.affected, self.growable) = (0., 0., 0., false, false);
    }

    /// A gap, or an end line, as a lane of the given size.
    pub fn gap(size: f32) -> Lane {
        Lane::new(Track::Px(size))
    }

    pub fn is_auto(&self) -> bool {
        self.track == Track::Auto
    }

    pub fn is_fr(&self) -> bool {
        matches!(self.track, Track::Fr(_))
    }

    /// The share of a fraction track, 0 for any other.
    fn factor(&self) -> f32 {
        match self.track {
            Track::Fr(f) => f.max(0.),
            _ => 0.,
        }
    }

    fn limit_or_base(&self) -> f32 {
        if self.limit == f32::INFINITY { self.base } else { self.limit }
    }
}

/// The room and the limits of the axis that is sized.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Room {
    /// What the parent offers to the tracks, which can be a min-content or max-content constraint.
    pub available: AvailableSpace,
    /// The size the grid has on this axis when it is known, inside its padding.
    pub inner: Option<f32>,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub horizontal: bool,
    /// Whether the content is distributed as `normal` or `stretch`: the auto tracks then take the room that is left.
    pub stretch: bool,
}

/// What the children want of the tracks they take. `lanes` are the tracks of the axis as they are now.
pub(crate) trait Ask {
    /// The least a child can be, margins included.
    fn minimum(&mut self, item: usize, lanes: &[Lane]) -> f32;
    /// The size of a child at its min-content, margins included.
    fn min_content(&mut self, item: usize, lanes: &[Lane]) -> f32;
    /// The size of a child at its max-content, margins included.
    fn max_content(&mut self, item: usize, lanes: &[Lane]) -> f32;
    /// Whether the child scrolls on this axis, so that its automatic minimum size is 0.
    fn scrolls(&self, item: usize) -> bool;
}

/// The sum of `size` over the lanes, added in double precision so that a hundred thousand lanes do not drift.
pub(crate) fn sum(lanes: &[Lane], size: impl Fn(&Lane) -> f32) -> f32 {
    lanes.iter().map(|l| f64::from(size(l))).sum::<f64>() as f32
}

/// The size of the lanes in `range`, when every one of them is a pixel lane.
pub(crate) fn fixed_span(lanes: &[Lane], range: &Range<usize>) -> Option<f32> {
    let spanned = &lanes[range.clone()];
    spanned.iter().all(|l| matches!(l.track, Track::Px(_))).then(|| sum(spanned, |l| l.base))
}

/// Lists to work with while an axis is sized. What they held before does not count.
#[derive(Default)]
pub(crate) struct Work {
    batches: Stack<Batched>,
    open: Stack<(f32, usize)>,
}

impl Work {
    pub fn clear(&mut self) {
        self.batches.clear();
        self.open.clear();
    }

    pub fn settle(&mut self) {
        self.batches.settle();
        self.open.settle();
    }

    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.batches.bytes() + self.open.bytes()
    }
}

/// A child in the order the children are taken. The fields before `auto` make the order.
#[derive(Clone, Copy)]
struct Batched {
    /// Whether the child takes a fraction track.
    flex: bool,
    /// How many tracks the child takes, or 0 for one that takes a fraction track.
    tracks: usize,
    item: usize,
    /// Whether the child takes an auto track.
    auto: bool,
}

/// Sizes the tracks of one axis. `spans` are the lanes each child takes, from its first track to its last.
pub(crate) fn size_axis(lanes: &mut [Lane], spans: &[Range<usize>], room: &Room, ask: &mut impl Ask, work: &mut Work) {
    lanes.iter_mut().for_each(Lane::reset);
    if lanes.iter().all(|l| matches!(l.track, Track::Px(_))) {
        return;
    }
    resolve_intrinsic(lanes, spans, room, ask, work);
    maximise(lanes, room, &mut work.open);
    expand_fractions(lanes, spans, room, ask);
    if room.stretch {
        stretch_auto(lanes, room);
    }
}

/// How many tracks a span of lanes takes: the gaps between them are lanes too.
fn track_count(span: &Range<usize>) -> usize {
    span.len().div_ceil(2)
}

/// Puts the children in the order they are taken: those that take no fraction track go first, by the number of
/// tracks they take. The others come last, all together.
fn sort_batches(lanes: &[Lane], spans: &[Range<usize>], batches: &mut Stack<Batched>) {
    batches.clear();
    batches.extend(spans.iter().enumerate().map(|(item, span)| {
        let taken = &lanes[span.clone()];
        let flex = taken.iter().any(Lane::is_fr);
        let tracks = if flex { 0 } else { track_count(span) };
        Batched { flex, tracks, item, auto: taken.iter().any(Lane::is_auto) }
    }));
    batches.sort_unstable_by_key(|b| (b.flex, b.tracks, b.item));
}

/// The lanes from the start of the first span to the end of the last, for the children of one batch.
fn reach(spans: &[Range<usize>], items: impl Iterator<Item = usize> + Clone) -> Range<usize> {
    let start = items.clone().map(|i| spans[i].start).min().unwrap_or(0);
    let end = items.map(|i| spans[i].end).max().unwrap_or(0);
    start..end
}

fn resolve_intrinsic(lanes: &mut [Lane], spans: &[Range<usize>], room: &Room, ask: &mut impl Ask, work: &mut Work) {
    sort_batches(lanes, spans, &mut work.batches);
    for batch in work.batches.chunk_by(|a, b| (a.flex, a.tracks) == (b.flex, b.tracks)) {
        if batch[0].flex {
            flexible_tracks(lanes, batch, room, ask);
        } else if batch[0].tracks == 1 {
            single_track(lanes, spans, batch, room, ask);
        } else {
            several_tracks(lanes, spans, batch, room, ask, &mut work.open);
        }
    }
    for lane in lanes.iter_mut().filter(|l| l.limit == f32::INFINITY) {
        lane.limit = lane.base;
    }
}

/// Whether the room is a min-content or max-content constraint, where children give their min-content size.
fn constrained(room: &Room) -> bool {
    !matches!(room.available, AvailableSpace::Definite(_))
}

/// Children of one track: an auto track is as big as its biggest child, at least.
fn single_track(lanes: &mut [Lane], spans: &[Range<usize>], batch: &[Batched], room: &Room, ask: &mut impl Ask) {
    for i in autos(batch) {
        let at = spans[i].start;
        let minimum = ask.minimum(i, lanes);
        let min_content = ask.min_content(i, lanes);
        let space = if constrained(room) && !ask.scrolls(i) { min_content.max(minimum) } else { minimum };
        lanes[at].base = lanes[at].base.max(space);
        let max_content = ask.max_content(i, lanes);
        lanes[at].limit_plan = lanes[at].limit_plan.max(max_content);
        lanes[at].affected = true;
    }
    for lane in lanes.iter_mut() {
        if lane.affected {
            lane.limit = if lane.limit == f32::INFINITY { lane.limit_plan } else { lane.limit.max(lane.limit_plan) };
        }
        (lane.growable, lane.affected, lane.limit_plan) = (false, false, 0.);
        lane.limit = lane.limit.max(lane.base);
    }
}

/// The children of a batch that take an auto track. The others ask nothing of the tracks.
fn autos(batch: &[Batched]) -> impl Iterator<Item = usize> + Clone {
    batch.iter().filter(|b| b.auto).map(|b| b.item)
}

/// Children that take a fraction track. They add nothing to the tracks: a fraction track never grows with
/// its content, and the extra of the child is not given to the auto tracks next to it. The child still
/// notes its min-content size.
fn flexible_tracks(lanes: &[Lane], batch: &[Batched], room: &Room, ask: &mut impl Ask) {
    for i in autos(batch) {
        if constrained(room) && !ask.scrolls(i) {
            ask.min_content(i, lanes);
        }
    }
}

/// Children of several tracks, none of them a fraction track.
fn several_tracks(
    lanes: &mut [Lane],
    spans: &[Range<usize>],
    batch: &[Batched],
    room: &Room,
    ask: &mut impl Ask,
    open: &mut Stack<(f32, usize)>,
) {
    let reach = reach(spans, autos(batch));
    for i in autos(batch) {
        let range = spans[i].clone();
        let minimum = ask.minimum(i, lanes);
        let space = if constrained(room) && !ask.scrolls(i) {
            limited(lanes, &range, ask.min_content(i, lanes)).max(minimum)
        } else {
            minimum
        };
        grow_base(&mut lanes[range], space, Lane::is_auto, open);
    }
    flush_base(&mut lanes[reach.clone()]);
    if matches!(room.available, AvailableSpace::MaxContent) {
        for i in autos(batch) {
            let range = spans[i].clone();
            let space = limited(lanes, &range, ask.max_content(i, lanes));
            grow_base(&mut lanes[range], space, Lane::is_auto, open);
        }
        flush_base(&mut lanes[reach.clone()]);
    }
    for lane in &mut lanes[reach.clone()] {
        lane.limit = lane.limit.max(lane.base);
    }
    for max_content in [false, true] {
        for i in autos(batch) {
            let space = if max_content { ask.max_content(i, lanes) } else { ask.min_content(i, lanes) };
            grow_limit(&mut lanes[spans[i].clone()], space, open);
        }
        flush_limit(&mut lanes[reach.clone()], !max_content);
    }
}

/// A size kept to the size of the lanes in `range` when they are all of pixels.
fn limited(lanes: &[Lane], range: &Range<usize>, size: f32) -> f32 {
    size.min(fixed_span(lanes, range).unwrap_or(f32::INFINITY))
}

fn flush_base(lanes: &mut [Lane]) {
    for lane in lanes {
        lane.base += lane.base_plan;
        lane.base_plan = 0.;
    }
}

fn flush_limit(lanes: &mut [Lane], growable: bool) {
    for lane in lanes {
        lane.growable = false;
        if lane.affected {
            lane.growable = growable && lane.limit == f32::INFINITY;
            lane.limit = lane.limit_or_base() + lane.limit_plan;
        }
        (lane.affected, lane.limit_plan) = (false, 0.);
    }
}

/// Plans the part of `space` that the tracks the child takes do not have yet for the affected
/// tracks: equally, each up to its growth limit, then equally beyond the limits.
fn grow_base(lanes: &mut [Lane], space: f32, affected: fn(&Lane) -> bool, open: &mut Stack<(f32, usize)>) {
    if space <= 0. || !lanes.iter().any(affected) {
        return;
    }
    let have = sum(lanes, |l| l.base);
    let left = spread(lanes, (space - have).max(0.), affected, |l| l.base, |l| l.limit, open);
    if left > 0.000001 {
        spread(lanes, left, affected, |l| l.base, |_| f32::INFINITY, open);
    }
    for lane in lanes.iter_mut() {
        lane.base_plan = lane.base_plan.max(lane.extra);
        lane.extra = 0.;
    }
}

/// Plans the part of `space` that the growth limits of the tracks the child takes do not have
/// yet for the auto tracks: equally, to the tracks that may grow, else to all of them.
fn grow_limit(lanes: &mut [Lane], space: f32, open: &mut Stack<(f32, usize)>) {
    lanes.iter_mut().filter(|l| l.is_auto()).for_each(|l| l.affected = true);
    if space <= 0. {
        return;
    }
    let have = sum(lanes, Lane::limit_or_base);
    let left = spread(
        lanes,
        (space - have).max(0.),
        |l| l.is_auto() && (l.growable || l.limit == f32::INFINITY),
        Lane::limit_or_base,
        |_| f32::INFINITY,
        open,
    );
    if left > 0. {
        spread(lanes, left, Lane::is_auto, Lane::limit_or_base, |_| f32::INFINITY, open);
    }
    for lane in lanes.iter_mut() {
        lane.limit_plan = lane.limit_plan.max(lane.extra);
        lane.extra = 0.;
    }
}

/// Gives `space` in equal parts to the affected tracks, each only up to its limit, and returns what is left.
/// A part is added to `extra` of each track. The tracks with the least room are filled first,
/// so that each track is visited once.
fn spread(
    lanes: &mut [Lane],
    space: f32,
    affected: impl Fn(&Lane) -> bool,
    size: impl Fn(&Lane) -> f32,
    limit: impl Fn(&Lane) -> f32,
    open: &mut Stack<(f32, usize)>,
) -> f32 {
    let affected = lanes.iter().enumerate().filter(|(_, l)| affected(l));
    open.clear();
    open.extend(affected.map(|(i, l)| (limit(l) - size(l) - l.extra, i)).filter(|&(room, _)| room > 0.));
    open.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut left = space;
    for (k, &(room, i)) in open.iter().enumerate() {
        if left <= 0. {
            break;
        }
        let part = room.min(left / (open.len() - k) as f32);
        lanes[i].extra += part;
        left -= part;
    }
    left.max(0.)
}

/// Gives the free space to the tracks up to their growth limits. With a max-content
/// constraint the free space has no end, so each track takes its whole limit.
fn maximise(lanes: &mut [Lane], room: &Room, open: &mut Stack<(f32, usize)>) {
    let used = sum(lanes, |l| l.base);
    let free = match room.available {
        AvailableSpace::Definite(space) => space - used,
        AvailableSpace::MaxContent => f32::INFINITY,
        AvailableSpace::MinContent => 0.,
    };
    if free == f32::INFINITY {
        lanes.iter_mut().for_each(|l| l.base = l.limit);
    } else if free > 0. {
        spread(lanes, free, |_| true, |l| l.base, |l| l.limit, open);
        for lane in lanes.iter_mut() {
            lane.base += lane.extra;
            lane.extra = 0.;
        }
    }
}

/// Sizes the fraction tracks with the biggest fraction that fits the room.
fn expand_fractions(lanes: &mut [Lane], spans: &[Range<usize>], room: &Room, ask: &mut impl Ask) {
    let fraction = match (room.inner, room.available) {
        (Some(space), _) if space - sum(lanes, |l| l.base) <= 0. => 0.,
        (Some(space), _) => fraction_of(lanes, space),
        (None, AvailableSpace::MinContent) if room.horizontal => 0.,
        (None, _) => {
            let by_tracks = lanes.iter().filter(|l| l.is_fr()).map(|l| l.base / l.factor().max(1.)).fold(0., f32::max);
            let mut by_items = 0f32;
            for (i, range) in spans.iter().enumerate().filter(|(_, r)| lanes[(*r).clone()].iter().any(Lane::is_fr)) {
                let wanted = ask.max_content(i, lanes);
                by_items = by_items.max(fraction_of(&lanes[range.clone()], wanted));
            }
            let fraction = by_tracks.max(by_items);
            let hypothetical = sum(lanes, |l| if l.is_fr() { l.base.max(l.factor() * fraction) } else { l.base });
            match (room.min, room.max) {
                (Some(min), _) if hypothetical < min => fraction_of(lanes, min),
                (_, Some(max)) if hypothetical > max => fraction_of(lanes, max),
                _ => fraction,
            }
        }
    };
    for lane in lanes.iter_mut().filter(|l| l.is_fr()) {
        lane.base = lane.base.max(lane.factor() * fraction);
    }
}

/// Gives the room that is left to the auto tracks, in equal parts. A container
/// that has no size yet takes its minimum size as its room.
fn stretch_auto(lanes: &mut [Lane], room: &Room) {
    let Some(space) = room.inner.or(room.min) else { return };
    let autos = lanes.iter().filter(|l| l.is_auto()).count();
    let free = f64::from(space) - lanes.iter().map(|l| f64::from(l.base)).sum::<f64>();
    if autos == 0 || free.is_nan() || free <= 0. {
        return;
    }
    let part = (free / autos as f64) as f32;
    lanes.iter_mut().filter(|l| l.is_auto()).for_each(|l| l.base += part);
}

/// The biggest size of one fraction that keeps the lanes inside `space`. A track that is
/// bigger than its share already counts as a pixel track.
fn fraction_of(lanes: &[Lane], space: f32) -> f32 {
    if space == 0. {
        return 0.;
    }
    let mut fraction = f32::INFINITY;
    for _ in 0..=lanes.len() {
        let mut shares = 0.;
        let used = lanes.iter().fold(0., |used, lane| {
            if lane.is_fr() && lane.factor() * fraction >= lane.base {
                shares += lane.factor();
                used
            } else {
                used + lane.base
            }
        });
        let before = fraction;
        fraction = (space - used) / shares.max(1.);
        let settled =
            lanes.iter().all(|l| !l.is_fr() || l.factor() * fraction >= l.base || l.factor() * before < l.base);
        if settled {
            break;
        }
    }
    fraction
}
