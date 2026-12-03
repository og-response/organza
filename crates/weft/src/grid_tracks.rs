//! Track sizing of CSS grid, for one axis. A pixel track is `minmax(px, px)`,
//! a fraction track is `minmax(0, fr)` and an auto track is `minmax(auto, auto)`.
//! The steps are those of CSS grid: initialise the tracks, size them to the
//! children (spans of one track first, then spans in ascending order),
//! maximise them, then expand the fractions. As in the grid algorithm, a gap
//! is a track of its own between two tracks, and the lines at the two ends
//! are tracks of no size: the lanes of an axis are gap, track, gap, ..., gap.
//! A gap takes its part of the equal shares like every other track, so it can
//! grow by a tiny amount. That keeps the sizes bit for bit those of the grid algorithm.

use std::ops::Range;

use taffy::AvailableSpace;

use crate::grid::Track;

/// A track of one axis while it is sized: the size it has, and the size it may grow to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lane {
    pub track: Track,
    pub base: f32,
    pub limit: f32,
    extra: f32,
    base_plan: f32,
    limit_plan: f32,
    growable: bool,
}

impl Lane {
    pub fn new(track: Track) -> Lane {
        let mut lane = Lane { track, base: 0., limit: 0., extra: 0., base_plan: 0., limit_plan: 0., growable: false };
        lane.reset();
        lane
    }

    fn reset(&mut self) {
        (self.base, self.limit) = match self.track {
            Track::Px(px) => (px.max(0.), px.max(0.)),
            Track::Fr(_) | Track::Auto => (0., f32::INFINITY),
        };
        (self.extra, self.base_plan, self.limit_plan, self.growable) = (0., 0., 0., false);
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

/// The sum of `size` over the lanes.
pub(crate) fn sum(lanes: &[Lane], size: impl Fn(&Lane) -> f32) -> f32 {
    lanes.iter().map(size).sum()
}

/// The size of the lanes in `range`, when every one of them is a pixel lane.
pub(crate) fn fixed_span(lanes: &[Lane], range: &Range<usize>) -> Option<f32> {
    let spanned = &lanes[range.clone()];
    spanned.iter().all(|l| matches!(l.track, Track::Px(_))).then(|| sum(spanned, |l| l.base))
}

/// Sizes the tracks of one axis. `spans` are the lanes each child takes, from its first track to its last.
pub(crate) fn size_axis(lanes: &mut [Lane], spans: &[Range<usize>], room: &Room, ask: &mut impl Ask) {
    lanes.iter_mut().for_each(Lane::reset);
    if lanes.iter().all(|l| matches!(l.track, Track::Px(_))) {
        return;
    }
    resolve_intrinsic(lanes, spans, room, ask);
    maximise(lanes, room);
    expand_fractions(lanes, spans, room, ask);
}

/// How many tracks a span of lanes takes: the gaps between them are lanes too.
fn track_count(span: &Range<usize>) -> usize {
    span.len().div_ceil(2)
}

/// The children that take no fraction track go first, by the number of tracks they take.
/// The others come last, all together.
fn batches(lanes: &[Lane], spans: &[Range<usize>]) -> Vec<(bool, Vec<usize>)> {
    let flexible = |i: usize| lanes[spans[i].clone()].iter().any(Lane::is_fr);
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by_key(|&i| if flexible(i) { (true, 0) } else { (false, track_count(&spans[i])) });
    let mut batches: Vec<(bool, Vec<usize>)> = Vec::new();
    for i in order {
        let key = (flexible(i), track_count(&spans[i]));
        match batches.last_mut() {
            Some((flex, items)) if *flex == key.0 && (*flex || track_count(&spans[items[0]]) == key.1) => items.push(i),
            _ => batches.push((key.0, vec![i])),
        }
    }
    batches
}

fn resolve_intrinsic(lanes: &mut [Lane], spans: &[Range<usize>], room: &Room, ask: &mut impl Ask) {
    for (flex, items) in batches(lanes, spans) {
        if !flex && track_count(&spans[items[0]]) == 1 {
            single_track(lanes, spans, &items, room, ask);
        } else {
            several_tracks(lanes, spans, &items, flex, room, ask);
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
fn single_track(lanes: &mut [Lane], spans: &[Range<usize>], items: &[usize], room: &Room, ask: &mut impl Ask) {
    for &i in items {
        let at = spans[i].start;
        if !lanes[at].is_auto() {
            continue;
        }
        let minimum = ask.minimum(i, lanes);
        let min_content = ask.min_content(i, lanes);
        let space = if constrained(room) && !ask.scrolls(i) { min_content.max(minimum) } else { minimum };
        lanes[at].base = lanes[at].base.max(space);
        let max_content = ask.max_content(i, lanes);
        lanes[at].limit_plan = lanes[at].limit_plan.max(max_content);
    }
    for lane in lanes.iter_mut() {
        if lane.limit_plan > 0. {
            lane.limit = if lane.limit == f32::INFINITY { lane.limit_plan } else { lane.limit.max(lane.limit_plan) };
        }
        (lane.growable, lane.limit_plan) = (false, 0.);
        lane.limit = lane.limit.max(lane.base);
    }
}

/// Children of several tracks. A child that takes a fraction track adds nothing to the
/// tracks: a fraction track never grows with its content, and the extra of the child is
/// not given to the auto tracks next to it. It still notes its min-content size.
fn several_tracks(lanes: &mut [Lane], spans: &[Range<usize>], items: &[usize], flex: bool, room: &Room, ask: &mut impl Ask) {
    let items: Vec<usize> = items.iter().copied().filter(|&i| lanes[spans[i].clone()].iter().any(Lane::is_auto)).collect();
    if flex {
        for &i in &items {
            if constrained(room) && !ask.scrolls(i) {
                ask.min_content(i, lanes);
            }
        }
        return;
    }
    for &i in &items {
        let range = spans[i].clone();
        let minimum = ask.minimum(i, lanes);
        let space = if constrained(room) && !ask.scrolls(i) { limited(lanes, &range, ask.min_content(i, lanes)).max(minimum) } else { minimum };
        grow_base(&mut lanes[range], space, Lane::is_auto);
    }
    flush_base(lanes);
    if matches!(room.available, AvailableSpace::MaxContent) {
        for &i in &items {
            let range = spans[i].clone();
            let space = limited(lanes, &range, ask.max_content(i, lanes));
            grow_base(&mut lanes[range], space, Lane::is_auto);
        }
        flush_base(lanes);
    }
    for lane in lanes.iter_mut() {
        lane.limit = lane.limit.max(lane.base);
    }
    for max_content in [false, true] {
        for &i in &items {
            let space = if max_content { ask.max_content(i, lanes) } else { ask.min_content(i, lanes) };
            grow_limit(&mut lanes[spans[i].clone()], space);
        }
        flush_limit(lanes, !max_content);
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
        if lane.limit_plan > 0. {
            lane.limit = if lane.limit == f32::INFINITY { lane.base + lane.limit_plan } else { lane.limit + lane.limit_plan };
            lane.growable = growable;
        } else {
            lane.growable = false;
        }
        lane.limit_plan = 0.;
    }
}

/// Plans the part of `space` that the tracks the child takes do not have yet for the affected
/// tracks: equally, each up to its growth limit, then equally beyond the limits.
fn grow_base(lanes: &mut [Lane], space: f32, affected: fn(&Lane) -> bool) {
    if space <= 0. || !lanes.iter().any(affected) {
        return;
    }
    let have = sum(lanes, |l| l.base);
    let left = spread(lanes, (space - have).max(0.), affected, |l| l.base, |l| l.limit);
    if left > 0.000001 {
        spread(lanes, left, affected, |l| l.base, |_| f32::INFINITY);
    }
    for lane in lanes.iter_mut() {
        lane.base_plan = lane.base_plan.max(lane.extra);
        lane.extra = 0.;
    }
}

/// Plans the part of `space` that the growth limits of the tracks the child takes do not have
/// yet for the auto tracks: equally, to the tracks that may grow, else to all of them.
fn grow_limit(lanes: &mut [Lane], space: f32) {
    if space <= 0. || !lanes.iter().any(Lane::is_auto) {
        return;
    }
    let have = sum(lanes, Lane::limit_or_base);
    let left = spread(lanes, (space - have).max(0.), |l| l.is_auto() && (l.growable || l.limit == f32::INFINITY), Lane::limit_or_base, |_| f32::INFINITY);
    if left > 0. {
        spread(lanes, left, Lane::is_auto, Lane::limit_or_base, |_| f32::INFINITY);
    }
    for lane in lanes.iter_mut() {
        lane.limit_plan = lane.limit_plan.max(lane.extra);
        lane.extra = 0.;
    }
}

/// Gives `space` in equal parts to the affected tracks, each only up to its limit, and returns what is left.
/// A part is added to `extra` of each track. The gaps are tracks too, and take their part when it
/// is within a hundredth of their size. The sums are made as a grid makes them, so that
/// tracks that end an ulp short of their limits do the same here.
fn spread(lanes: &mut [Lane], mut space: f32, affected: impl Fn(&Lane) -> bool, size: impl Fn(&Lane) -> f32, limit: impl Fn(&Lane) -> f32) -> f32 {
    const STOP: f32 = 0.01;
    for _ in 0..=lanes.len() {
        if space <= STOP {
            break;
        }
        let open = |l: &Lane| size(l) + l.extra < limit(l) && affected(l);
        let count = lanes.iter().filter(|l| open(l)).count();
        let Some(least) = lanes.iter().filter(|l| open(l)).map(|l| limit(l) - size(l) - l.extra).min_by(f32::total_cmp) else { break };
        let part = least.min(space / count as f32);
        for lane in lanes.iter_mut().filter(|l| affected(l)) {
            if part > 0. && size(lane) + lane.extra + part <= limit(lane) + STOP {
                lane.extra += part;
                space -= part;
            }
        }
    }
    space
}

/// Gives the free space to the tracks up to their growth limits. With a max-content
/// constraint the free space has no end, so each track takes its whole limit.
fn maximise(lanes: &mut [Lane], room: &Room) {
    let used = sum(lanes, |l| l.base);
    let free = match room.available {
        AvailableSpace::Definite(space) => space - used,
        AvailableSpace::MaxContent => f32::INFINITY,
        AvailableSpace::MinContent => 0.,
    };
    if free == f32::INFINITY {
        lanes.iter_mut().for_each(|l| l.base = l.limit);
    } else if free > 0. {
        spread(lanes, free, |_| true, |l| l.base, |l| l.limit);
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
        let settled = lanes.iter().all(|l| !l.is_fr() || l.factor() * fraction >= l.base || l.factor() * before < l.base);
        if settled {
            break;
        }
    }
    fraction
}
