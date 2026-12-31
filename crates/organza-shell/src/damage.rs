//! Partial redraw: a frame that differs little from the last one is drawn over
//! it, only where something changed.
//!
//! On a GPU a whole frame is cheap, and what changed is drawn in one rectangle that is
//! found in another way ([`crate::partial::How::Around`]). On a software rasterizer (WARP on a
//! Windows machine without a GPU, lavapipe or llvmpipe on Linux) the cost of a
//! frame is the pixels it shades, and most frames change a few of them: a
//! spinner, a hovered row, a cell's price. The renderer keeps the last frame
//! in a canvas and redraws only the *damage*, the pixels where the new frame
//! may differ from it, scissored, then copies the canvas to the window.
//!
//! Organza knows what changed without comparing pixels or primitives: each
//! layer has a version and the ranges of its instances that changed since an
//! older one (`Ui::layer_changes`), and the plan says where each layer is
//! drawn. The damage is
//!
//! - where an instance that changed was and is, through each draw call that
//!   draws it (its bounds, cut by its own clip and by the call's, and a margin
//!   for the antialiased edge and rounding),
//! - the whole cut of a draw call that is not the call at the same place in
//!   the last plan (a layer scrolled, faded, came or went, or the calls moved).
//!   Of a call that is or was turned only the box around its instances, so that an
//!   icon that turns every frame costs its own place and not the window.
//!
//! A pixel outside the damage is covered by the same calls, in the same order,
//! drawing the same instances as in the last frame, so it keeps its value.
//! Anything the tracker cannot follow (the target's size or scale, an atlas
//! that changed, the backdrop) draws the frame whole, and so does damage over
//! more than a small share of the target, where one pass costs less than many.

use std::ops::Range;

use organza::hash::FastMap;
use organza::scene::{DrawItem, Instance, KIND_COLOR_GLYPH, KIND_GLYPH, KIND_GRADIENT_GLYPH};
use organza::{Point, Rect, Ui};

use crate::blur;
use crate::scroll::Scroll;

/// The side of a damage tile, in device pixels.
const TILE: u32 = 32;
/// More damage than this share of the target: the frame is drawn whole. On
/// WARP a redraw of a fifth of the window (a scrolled sidebar) already cost
/// more than a whole frame, and one of a hundredth (a spinner) a few times less.
pub const MAX_SHARE: f32 = 0.15;
/// The most rectangles a frame is redrawn in. Each one is a pass over the
/// plan's calls, so more rectangles cost more draw calls.
pub const MAX_RECTS: usize = 12;
/// Device pixels added around a changed instance: its antialiased edge
/// reaches half a pixel out, and rounding to pixels one more.
const MARGIN: f32 = 2.;

/// A rectangle of device pixels: x, y, width, height.
pub type Px = (u32, u32, u32, u32);

/// What to draw this frame.
#[derive(Debug, PartialEq)]
pub enum Frame {
    /// Everything, over a clear.
    Whole,
    /// Only inside these rectangles, over the last frame. Empty when nothing changed.
    Rects(Vec<Px>),
    /// As `Rects`, over the last frame whose scrolled pixels have moved.
    Scrolled(Scroll, Vec<Px>),
}

/// What the tracker knows of one layer: the version it saw and the bounds of
/// its instances then, in layer coordinates (x0, y0, x1, y1).
#[derive(Default)]
struct Seen {
    version: u64,
    bounds: Vec<Bounds>,
    /// The instances themselves, when scrolled pixels may be moved.
    drew: Vec<Instance>,
}

impl Seen {
    /// How many places further on each instance of `now` was. A table draws the ground of its
    /// rows in one layer: after a scroll by a row the first of them is gone, and each other one
    /// is the same, a place earlier. 0 when fewer than half of them are found again that way.
    fn shift(&self, now: &[Instance], changed: usize) -> isize {
        if changed * 2 < self.drew.len().min(now.len()) || now.is_empty() {
            return 0;
        }
        // One from the middle was most likely in view in both frames.
        let probe = now.len() / 2;
        let near = |at: &usize| at.abs_diff(probe);
        let found = (0..self.drew.len()).filter(|&at| self.drew[at] == now[probe]).min_by_key(near);
        let Some(shift) = found.map(|at| at as isize - probe as isize) else { return 0 };
        let same = (0..now.len()).filter(|&i| self.before(i, shift) == Some(&now[i])).count();
        if same * 2 >= now.len() { shift } else { 0 }
    }

    /// Holds `instances` as those of the last frame, which differ from the held ones in the `changed` places.
    fn keep(&mut self, instances: &[Instance], changed: &[Range<usize>]) {
        self.drew.resize(instances.len(), Instance::default());
        for range in changed {
            let range = range.start.min(instances.len())..range.end.min(instances.len());
            self.drew[range.clone()].copy_from_slice(&instances[range]);
        }
    }

    /// The instance of the last frame that is at `i` in this one, after a [`Seen::shift`].
    fn before(&self, i: usize, shift: isize) -> Option<&Instance> {
        self.drew.get(i.checked_add_signed(shift)?)
    }
}

/// Follows the frames a renderer draws and says what changed since the last.
pub struct Tracker {
    /// The damage above which a frame is drawn whole, as a share of the target.
    max_share: f32,
    /// Whether scrolled pixels may be moved.
    moves: bool,
    plan: Vec<DrawItem>,
    layers: Vec<Seen>,
    /// What draws the frame whole when it changes: the target, the scale,
    /// the atlases, the clear. `None` before the first frame.
    key: Option<[u64; 4]>,
}

impl Default for Tracker {
    fn default() -> Tracker {
        Tracker::new(MAX_SHARE, false)
    }
}

impl Tracker {
    /// A tracker that has seen no frame, and draws a frame whole when more
    /// than `max_share` of the target changed: [`MAX_SHARE`], but for a test
    /// that draws small pages. With `moves` a frame may be [`Frame::Scrolled`].
    pub fn new(max_share: f32, moves: bool) -> Tracker {
        Tracker { max_share, moves, plan: Vec::new(), layers: Vec::new(), key: None }
    }

    /// The next frame of `ui` on a target of `size` device pixels, whose
    /// atlases, clear and backdrop are summed up in `state`. The tracker then
    /// holds this frame as the last one.
    pub fn next(&mut self, ui: &Ui, size: (usize, usize), state: [u64; 2]) -> Frame {
        let scale = ui.scale();
        let key = [size.0 as u64, size.1 as u64 | (u64::from(scale.to_bits()) << 32), state[0], state[1]];
        let whole = self.key != Some(key) || ui.plan().is_empty();
        self.key = Some(key);
        let mut tiles = Tiles::new(size);
        let plan = ui.plan();

        // The pixels of a blur are not moved: they come from what lies behind it.
        let moves = self.moves && !whole && !blur::any(plan) && !blur::any(&self.plan);
        let shifts = if moves { self.shifts(ui) } else { FastMap::default() };
        let shift = |layer: u32| shifts.get(&layer).copied().unwrap_or(0);
        let scroll = if moves { Scroll::between(&self.plan, plan, shift, scale, size) } else { None };
        if let Some((scroll, pairs)) = &scroll {
            let seen = |layer: u32| self.layers.get(layer as usize).map_or(&[][..], |seen| &seen.bounds);
            scroll.marks(ui, &self.plan, pairs, seen, shift, size, |place| tiles.mark(place));
        }
        // Calls that are not the last plan's call at the same place: their whole
        // cut, or where their instances are when one of the two is turned.
        let calls = if scroll.is_some() { 0 } else { plan.len().max(self.plan.len()) };
        for index in 0..calls {
            let (old, new) = (self.plan.get(index), plan.get(index));
            if old != new {
                let turned = old.into_iter().chain(new).any(DrawItem::is_turned);
                if let Some(item) = old {
                    let seen = self.layers.get(item.layer as usize).map_or(&[][..], |seen| &seen.bounds);
                    let drawn = turned.then(|| held_by(item, seen).iter().copied());
                    tiles.mark(whole_call(item, drawn, scale, size));
                }
                if let Some(item) = new {
                    let instances = ui.layer_instances(item.layer).0;
                    let drawn = turned.then(|| held_by(item, instances).iter().map(bounds));
                    tiles.mark(whole_call(item, drawn, scale, size));
                }
            }
        }

        self.layers.resize_with(ui.layer_slots(), Seen::default);
        for (slot, seen) in self.layers.iter_mut().enumerate() {
            let layer = slot as u32;
            if !ui.layer_live(layer) {
                *seen = Seen::default();
                continue;
            }
            let (instances, version) = ui.layer_instances(layer);
            if seen.version == version {
                continue;
            }
            let ranges = if seen.version == 0 { None } else { ui.layer_changes(layer, seen.version) };
            let old_len = seen.bounds.len();
            let changed: Vec<Range<usize>> = match ranges {
                Some(ranges) => {
                    let mut changed: Vec<_> = ranges.iter().map(|r| r.start as usize..r.end as usize).collect();
                    // Instances past the new end are gone.
                    if old_len > instances.len() {
                        changed.push(instances.len()..old_len);
                    }
                    changed
                }
                // Unknown, or a layer the tracker has not seen: all it held and holds.
                None => std::iter::once(0..old_len.max(instances.len())).collect(),
            };
            let calls: Vec<&DrawItem> = plan.iter().filter(|item| item.layer == layer).collect();
            let shift = if scroll.is_some() { shift(layer) } else { 0 };
            if shift != 0 {
                // The calls whose places moved along are pairs of the scroll, which marked what
                // only one of them has. Left are those that a pair draws in both frames, changed.
                for (i, instance) in instances.iter().enumerate() {
                    if seen.before(i, shift).is_some_and(|before| before != instance) {
                        let was = seen.bounds[i.wrapping_add_signed(shift)];
                        mark_through(&mut tiles, &calls, i, was, scale, size);
                        mark_through(&mut tiles, &calls, i, bounds(instance), scale, size);
                    }
                }
                seen.bounds.clear();
                seen.bounds.extend(instances.iter().map(bounds));
                seen.drew.clear();
                seen.drew.extend_from_slice(instances);
                seen.version = version;
                continue;
            }
            for range in &changed {
                // Where they were.
                let end = range.end.min(old_len);
                for (i, b) in seen.bounds.iter().enumerate().take(end).skip(range.start) {
                    mark_through(&mut tiles, &calls, i, *b, scale, size);
                }
            }
            seen.bounds.resize(instances.len(), Bounds::default());
            for range in &changed {
                for (i, instance) in instances.iter().enumerate().take(range.end).skip(range.start) {
                    seen.bounds[i] = bounds(instance);
                    // Where they are.
                    mark_through(&mut tiles, &calls, i, seen.bounds[i], scale, size);
                }
            }
            if self.moves {
                seen.keep(instances, &changed);
            }
            seen.version = version;
        }
        self.plan.clear();
        self.plan.extend_from_slice(plan);
        if whole || tiles.share() > self.max_share {
            return Frame::Whole;
        }
        match scroll {
            Some((scroll, _)) => Frame::Scrolled(scroll, tiles.rects()),
            None => Frame::Rects(tiles.rects()),
        }
    }

    /// The layers whose instances are those of the last frame at other places, and by how many.
    fn shifts(&self, ui: &Ui) -> FastMap<u32, isize> {
        let mut shifts = FastMap::default();
        for (slot, seen) in self.layers.iter().enumerate().take(ui.layer_slots()) {
            let layer = slot as u32;
            if seen.version == 0 || !ui.layer_live(layer) {
                continue;
            }
            let (instances, version) = ui.layer_instances(layer);
            if seen.version == version {
                continue;
            }
            let ranges = ui.layer_changes(layer, seen.version);
            let changed = ranges.map_or(instances.len(), |ranges| ranges.iter().map(|r| r.len()).sum());
            let shift = seen.shift(instances, changed);
            if shift != 0 {
                shifts.insert(layer, shift);
            }
        }
        shifts
    }

    /// The positions from `range` of a call's buffer that reach into `rect`,
    /// as (first, end), or `None` when none does. `order` is the instance at
    /// each position of the layer's buffer, or empty when the buffer holds
    /// the instances in order. Draw order is kept: the positions run from the
    /// first that reaches in to the last.
    pub fn reach(&self, item: &DrawItem, scale: f32, rect: Px, range: (u32, u32), order: &[u32]) -> Option<(u32, u32)> {
        let seen = self.layers.get(item.layer as usize)?;
        let r = [rect.0 as f32, rect.1 as f32, (rect.0 + rect.2) as f32, (rect.1 + rect.3) as f32];
        let touches = |at: &u32| {
            let i = order.get(*at as usize).copied().unwrap_or(*at) as usize;
            let Some(&b) = seen.bounds.get(i) else { return false };
            let b = window(item, b.through(item, scale), scale);
            b[0] < r[2] && r[0] < b[2] && b[1] < r[3] && r[1] < b[3]
        };
        let first = (range.0..range.1).find(touches)?;
        let last = (first..range.1).rev().find(touches)?;
        Some((first, last + 1))
    }
}

/// The bounds of an instance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    shape: [f32; 4],
    clip: [f32; 4],
    /// Half a texel of a mask, which is any number of device pixels when it is
    /// drawn larger than it was made: a turned call reaches as much further.
    pad: f32,
}

impl Bounds {
    /// The bounds in a call that is `turned` or not, whose device pixel is `px`. A
    /// turned call smooths the edge of the shape and that of the clip, so a shape
    /// just outside of its clip shows in it. Empty bounds stay empty.
    pub fn drawn(&self, turned: bool, px: f32) -> [f32; 4] {
        if turned && !is_empty(self.shape) && !is_empty(self.clip) {
            share_of(grown(self.shape, self.pad.max(px)), grown(self.clip, px))
        } else {
            share_of(self.shape, self.clip)
        }
    }

    /// The bounds in the call `item`.
    pub(crate) fn through(&self, item: &DrawItem, scale: f32) -> [f32; 4] {
        self.drawn(item.is_turned(), 1. / (scale * item.zoom).max(1e-3))
    }
}

pub(crate) fn is_empty(b: [f32; 4]) -> bool {
    !(b[2] > b[0] && b[3] > b[1])
}

fn grown([x0, y0, x1, y1]: [f32; 4], by: f32) -> [f32; 4] {
    [x0 - by, y0 - by, x1 + by, y1 + by]
}

/// The bounds of what an instance may touch, in its layer's coordinates: the
/// shape of its kind, as the vertex shader places it, and its clip.
pub fn bounds(i: &Instance) -> Bounds {
    let [x, y, z, w] = i.rect;
    let shape = match i.kind {
        // A line from (x, y) to (z, w), data.x thick.
        3 => {
            let pad = i.data[0];
            [x.min(z) - pad, y.min(w) - pad, x.max(z) + pad, y.max(w) + pad]
        }
        // A quadrilateral of four corners.
        4 => {
            let d = i.data;
            [
                x.min(z).min(d[0]).min(d[2]),
                y.min(w).min(d[1]).min(d[3]),
                x.max(z).max(d[0]).max(d[2]),
                y.max(w).max(d[1]).max(d[3]),
            ]
        }
        // An arc around (x, y), of radius z and width w.
        5 => {
            let r = z + w;
            [x - r, y - r, x + r, y + r]
        }
        _ => [x, y, x + z, y + w],
    };
    let texel = match i.kind {
        KIND_GLYPH | KIND_COLOR_GLYPH | KIND_GRADIENT_GLYPH => (z / i.data[2].max(1.)).max(w / i.data[3].max(1.)),
        _ => 0.,
    };
    Bounds { shape, clip: i.clip, pad: 0.5 * texel }
}

/// Layer bounds in device pixels of the window, through `item`, with the margin.
pub(crate) fn window(item: &DrawItem, b: [f32; 4], scale: f32) -> [f32; 4] {
    if item.is_turned() {
        if item.warp.is_some_and(|warp| warp.around(Rect::new(b[0], b[1], b[2] - b[0], b[3] - b[1])).is_none()) {
            // Some of it is behind the eye, so it may reach anywhere.
            return [f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY];
        }
        let corners = [(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3])];
        let corners = corners.map(|(x, y)| item.to_window(Point { x, y }));
        let around = |pick: fn(f32, f32) -> f32, axis: fn(&Point) -> f32| {
            corners.iter().map(axis).reduce(pick).unwrap_or_default() * scale
        };
        return [
            around(f32::min, |p| p.x) - MARGIN,
            around(f32::min, |p| p.y) - MARGIN,
            around(f32::max, |p| p.x) + MARGIN,
            around(f32::max, |p| p.y) + MARGIN,
        ];
    }
    let at = |v: f32, o: f32| (o + v * item.zoom) * scale;
    [
        at(b[0], item.offset.x) - MARGIN,
        at(b[1], item.offset.y) - MARGIN,
        at(b[2], item.offset.x) + MARGIN,
        at(b[3], item.offset.y) + MARGIN,
    ]
}

/// What `of`, which has one entry for each instance of the layer of `item`, holds for those the call draws.
pub(crate) fn held_by<'a, T>(item: &DrawItem, of: &'a [T]) -> &'a [T] {
    let end = (item.start as usize).saturating_add(item.len as usize).min(of.len());
    &of[(item.start as usize).min(end)..end]
}

/// The device pixels a call may touch: its cut, and when `drawn` has the
/// bounds of its instances, only the box around them in it.
fn whole_call(
    item: &DrawItem,
    drawn: Option<impl Iterator<Item = Bounds>>,
    scale: f32,
    size: (usize, usize),
) -> [f32; 4] {
    let c = cut(item, scale, size);
    let Some(drawn) = drawn else { return c };
    let drawn = drawn.map(|b| b.through(item, scale)).filter(|b| !is_empty(*b));
    let Some(all) = drawn.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]) else {
        return [0.; 4];
    };
    share_of(window(item, all, scale), c)
}

/// What two boxes share, which is empty when an end comes before a start.
pub(crate) fn share_of(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

/// Marks instance `i` of bounds `b` through every call in `calls` that draws it.
fn mark_through(tiles: &mut Tiles, calls: &[&DrawItem], i: usize, b: Bounds, scale: f32, size: (usize, usize)) {
    for item in calls.iter().filter(|item| (item.start as usize..(item.start + item.len) as usize).contains(&i)) {
        let drawn = b.through(item, scale);
        if !is_empty(drawn) {
            tiles.mark(share_of(window(item, drawn, scale), cut(item, scale, size)));
        }
    }
}

/// The cut of a call in device pixels, within the target.
pub(crate) fn cut(item: &DrawItem, scale: f32, (tw, th): (usize, usize)) -> [f32; 4] {
    let c = item.clip;
    [
        (c.x * scale).floor().max(0.),
        (c.y * scale).floor().max(0.),
        ((c.x + c.w) * scale).ceil().min(tw as f32),
        ((c.y + c.h) * scale).ceil().min(th as f32),
    ]
}

/// The target cut in tiles of [`TILE`] pixels, and of each the box that is damaged.
struct Tiles {
    size: (u32, u32),
    cols: usize,
    rows: usize,
    /// The damaged box of each tile, from the tile's corner: x0, y0, x1, y1. [`CLEAN`] for none.
    marked: Vec<[u8; 4]>,
}

/// A tile without damage.
const CLEAN: [u8; 4] = [TILE as u8, TILE as u8, 0, 0];

impl Tiles {
    fn new((w, h): (usize, usize)) -> Tiles {
        let cols = (w as u32).div_ceil(TILE) as usize;
        let rows = (h as u32).div_ceil(TILE) as usize;
        Tiles { size: (w as u32, h as u32), cols, rows, marked: vec![CLEAN; cols * rows] }
    }

    /// Damages the pixels that `r` (x0, y0, x1, y1 in device pixels) touches.
    fn mark(&mut self, r: [f32; 4]) {
        if !(r[2] > r[0] && r[3] > r[1]) {
            return;
        }
        let start = |v: f32| v.max(0.).floor() as u32;
        let end = |v: f32, most: u32| (v.max(0.).ceil() as u32).min(most);
        let (x0, y0) = (start(r[0]), start(r[1]));
        let (x1, y1) = (end(r[2], self.size.0), end(r[3], self.size.1));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        // The part of a tile that starts at `tile` tiles, of what goes from `from` to `to`.
        let part = |tile: u32, from: u32, to: u32| {
            let at = tile * TILE;
            (from.saturating_sub(at) as u8, (to - at).min(TILE) as u8)
        };
        for row in y0 / TILE..y1.div_ceil(TILE) {
            let (top, bottom) = part(row, y0, y1);
            for col in x0 / TILE..x1.div_ceil(TILE) {
                let (left, right) = part(col, x0, x1);
                let tile = &mut self.marked[row as usize * self.cols + col as usize];
                *tile = [tile[0].min(left), tile[1].min(top), tile[2].max(right), tile[3].max(bottom)];
            }
        }
    }

    /// The damaged share of the target.
    fn share(&self) -> f32 {
        let area = |[x0, y0, x1, y1]: [u8; 4]| u32::from(x1 - x0) * u32::from(y1 - y0);
        let damaged: u32 = self.marked.iter().filter(|m| **m != CLEAN).map(|m| area(*m)).sum();
        damaged as f32 / (self.size.0 * self.size.1).max(1) as f32
    }

    /// The damage as at most [`MAX_RECTS`] rectangles of pixels within the
    /// target: runs of tiles along each row, joined with the same run in the row
    /// below. Past the cap each row's runs become one, and past it again the
    /// rectangles become their box. Each is then cut to the damage in it, since
    /// a strip of 32 pixels that lies across two rows of tiles would cost twice its pixels.
    fn rects(&self) -> Vec<Px> {
        let mut rects = self.join(false);
        if rects.len() > MAX_RECTS {
            rects = self.join(true);
        }
        if rects.len() > MAX_RECTS {
            let x0 = rects.iter().map(|r| r[0]).min().unwrap_or(0);
            let y0 = rects.iter().map(|r| r[1]).min().unwrap_or(0);
            let x1 = rects.iter().map(|r| r[2]).max().unwrap_or(0);
            let y1 = rects.iter().map(|r| r[3]).max().unwrap_or(0);
            rects = vec![[x0, y0, x1, y1]];
        }
        rects.into_iter().map(|tiles| self.damaged_in(tiles)).collect()
    }

    /// The box around the damage in the tiles x0, y0, x1, y1, one of which has some.
    fn damaged_in(&self, [x0, y0, x1, y1]: [usize; 4]) -> Px {
        let mut all = [u32::MAX, u32::MAX, 0, 0];
        for (row, col) in (y0..y1).flat_map(|row| (x0..x1).map(move |col| (row, col))) {
            let tile = self.marked[row * self.cols + col];
            if tile != CLEAN {
                let (x, y) = (col as u32 * TILE, row as u32 * TILE);
                let [left, top, right, bottom] = tile.map(u32::from);
                all = [all[0].min(x + left), all[1].min(y + top), all[2].max(x + right), all[3].max(y + bottom)];
            }
        }
        (all[0], all[1], all[2] - all[0], all[3] - all[1])
    }

    /// Rectangles of tiles (x0, y0, x1, y1), the runs of each row joined
    /// downwards. `span`: a row's runs are one run, first to last.
    fn join(&self, span: bool) -> Vec<[usize; 4]> {
        let mut done: Vec<[usize; 4]> = Vec::new();
        let mut open: Vec<[usize; 4]> = Vec::new();
        for row in 0..self.rows {
            let line = &self.marked[row * self.cols..(row + 1) * self.cols];
            let mut runs = Vec::new();
            let mut col = 0;
            while col < self.cols {
                if line[col] != CLEAN {
                    let start = col;
                    while col < self.cols && line[col] != CLEAN {
                        col += 1;
                    }
                    runs.push((start, col));
                } else {
                    col += 1;
                }
            }
            if span && !runs.is_empty() {
                runs = vec![(runs[0].0, runs[runs.len() - 1].1)];
            }
            let mut next = Vec::new();
            for (x0, x1) in runs {
                match open.iter().position(|r| r[0] == x0 && r[2] == x1) {
                    Some(at) => {
                        let mut r = open.swap_remove(at);
                        r[3] = row + 1;
                        next.push(r);
                    }
                    None => next.push([x0, row, x1, row + 1]),
                }
            }
            done.append(&mut open);
            open = next;
        }
        done.append(&mut open);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_far_spots_are_two_rectangles_of_just_their_pixels() {
        let mut tiles = Tiles::new((640, 480));
        tiles.mark([10., 10., 20., 20.]);
        tiles.mark([500., 400., 540., 470.]);
        assert_eq!(tiles.rects(), vec![(10, 10, 10, 10), (500, 400, 40, 70)]);
    }

    #[test]
    fn a_rectangle_at_the_edge_stays_inside_the_target() {
        let mut tiles = Tiles::new((100, 50));
        tiles.mark([90., 40., 200., 200.]);
        assert_eq!(tiles.rects(), vec![(90, 40, 10, 10)]);
    }

    #[test]
    fn a_strip_across_two_rows_of_tiles_is_no_higher_than_it_is() {
        let mut tiles = Tiles::new((1280, 820));
        tiles.mark([256., 735.4, 1280., 767.2]);
        assert_eq!(tiles.rects(), vec![(256, 735, 1024, 33)]);
        // What is damaged beside it makes the box larger, by no more than that.
        tiles.mark([300., 730., 310., 740.]);
        assert_eq!(tiles.rects(), vec![(256, 730, 1024, 38)]);
    }

    #[test]
    fn the_rectangles_hold_every_damaged_pixel_and_lie_apart() {
        // A small generator of numbers, the same in each run.
        let mut state = 7_u32;
        let mut next = |most: u32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) % most
        };
        for _ in 0..200 {
            let mut tiles = Tiles::new((300, 200));
            let marks: Vec<[u32; 4]> = (0..next(9) + 1)
                .map(|_| {
                    let (x, y) = (next(290), next(190));
                    [x, y, x + 1 + next(60), y + 1 + next(60)]
                })
                .collect();
            for mark in &marks {
                tiles.mark(mark.map(|v| v as f32));
            }
            let rects = tiles.rects();
            let held = |x: u32, y: u32| {
                rects.iter().filter(|r| r.0 <= x && x < r.0 + r.2 && r.1 <= y && y < r.1 + r.3).count()
            };
            for y in 0..200 {
                for x in 0..300 {
                    let marked = marks.iter().any(|m| m[0] <= x && x < m[2] && m[1] <= y && y < m[3]);
                    let held = held(x, y);
                    assert!(held <= 1 && (held == 1 || !marked), "{x}, {y} of {marks:?}: {rects:?}");
                }
            }
            assert!(rects.iter().all(|r| r.0 + r.2 <= 300 && r.1 + r.3 <= 200), "{rects:?}");
        }
    }

    #[test]
    fn an_empty_or_outside_rectangle_marks_nothing() {
        let mut tiles = Tiles::new((100, 100));
        tiles.mark([50., 50., 50., 60.]);
        tiles.mark([-30., -30., -10., -10.]);
        tiles.mark([200., 200., 300., 300.]);
        // Past the edge, in the tile that the edge cuts.
        tiles.mark([105., 20., 110., 30.]);
        tiles.mark([20., 100., 30., 101.]);
        assert!(tiles.rects().is_empty());
        assert_eq!(tiles.share(), 0.);
    }

    #[test]
    fn many_spots_are_joined_to_at_most_the_cap() {
        let mut tiles = Tiles::new((1280, 820));
        for k in 0..20 {
            tiles.mark([(k * 64) as f32 + 1., (k * 40) as f32 + 1., (k * 64) as f32 + 5., (k * 40) as f32 + 5.]);
        }
        let rects = tiles.rects();
        assert!(rects.len() <= MAX_RECTS, "{rects:?}");
        for k in 0..20u32 {
            let (x, y) = (k * 64 + 2, k * 40 + 2);
            assert!(rects.iter().any(|r| r.0 <= x && x < r.0 + r.2 && r.1 <= y && y < r.1 + r.3), "{k} not covered");
        }
    }

    #[test]
    fn the_bounds_of_a_line_and_an_arc_hold_their_thickness_and_are_cut_by_the_clip() {
        let line = Instance {
            rect: [10., 10., 30., 20.],
            data: [2., 0., 0., 0.],
            clip: organza::scene::NO_CLIP,
            kind: 3,
            ..Default::default()
        };
        assert_eq!(bounds(&line).drawn(true, 0.), [8., 8., 32., 22.]);
        let arc = Instance { rect: [50., 50., 10., 2.], clip: [0., 0., 55., 100.], kind: 5, ..Default::default() };
        assert_eq!(bounds(&arc).drawn(true, 0.), [38., 38., 55., 62.]);
    }

    #[test]
    fn the_bounds_of_a_mask_hold_half_a_texel_more_in_a_turned_call_only() {
        let mask = |rect: [f32; 4], kind| {
            let data = [0., 0., 8., 16.];
            bounds(&Instance { rect, data, clip: organza::scene::NO_CLIP, kind, ..Default::default() })
        };
        for kind in [KIND_GLYPH, KIND_COLOR_GLYPH] {
            assert_eq!(mask([10., 10., 80., 80.], kind).drawn(true, 0.), [5., 5., 95., 95.]);
            assert_eq!(mask([10., 10., 80., 80.], kind).drawn(false, 0.), [10., 10., 90., 90.]);
            assert_eq!(mask([10., 10., 0., 0.], kind).drawn(true, 0.), [10.; 4], "a spare draws nothing");
        }
    }

    #[test]
    fn a_shape_beside_its_clip_shows_in_it_in_a_turned_call_only() {
        let at = |kind, w| Instance { rect: [0., 0., w, 80.], data: [0., 0., 8., 8.], kind, ..Default::default() };
        let beside = |i: Instance| bounds(&Instance { clip: [80., 0., 200., 80.], ..i });
        // Half a texel is 5 here, and a device pixel 1.
        assert_eq!(beside(at(KIND_GLYPH, 80.)).drawn(true, 1.), [79., -1., 85., 81.]);
        assert_eq!(beside(at(0, 80.)).drawn(true, 1.), [79., -1., 81., 81.]);
        for kind in [0, KIND_GLYPH] {
            assert!(is_empty(beside(at(kind, 80.)).drawn(false, 1.)));
            assert!(is_empty(beside(at(kind, 60.)).drawn(true, 1.)), "too far from it");
            assert!(is_empty(beside(at(kind, 0.)).drawn(true, 1.)), "a spare draws nothing");
            let closed = Instance { clip: [40., 0., 40., 80.], ..at(kind, 80.) };
            assert!(is_empty(bounds(&closed).drawn(true, 1.)), "an empty clip leaves nothing");
        }
    }

    #[test]
    fn a_call_looks_only_at_its_own_instances() {
        let item = |start, len| DrawItem {
            layer: 0,
            start,
            len,
            offset: Point { x: 0., y: 0. },
            zoom: 1.,
            turn: [0., 1.],
            warp: None,
            clip: organza::Rect::new(0., 0., 100., 100.),
            cut: None,
            opacity: 1.,
            image: None,
            blur: None,
            shader: None,
        };
        let all = [0, 1, 2, 3, 4];
        assert_eq!(held_by(&item(1, 3), &all), [1, 2, 3]);
        assert_eq!(held_by(&item(3, 9), &all), [3, 4]);
        assert!(held_by(&item(7, 2), &all).is_empty());
    }
}
