//! One rectangle around all that differs from the last frame, for a GPU.
//!
//! A GPU shades a pixel in no time, so which pixels changed matters little. What matters is the
//! time the CPU takes to find out. This keeps no more than a box for each instance of the last
//! frame, looks only at those that [`Ui::layer_changes`] names, and adds them up before it asks
//! where they are in the window. The answer may hold pixels that are what they were, but none
//! that changed lies outside of it.

use organza::Ui;
use organza::scene::DrawItem;

use crate::damage::{Px, bounds, cut, held_by, is_empty, share_of, window};

/// How far the edge of a shape may be smoothed, in logical pixels, by a call that turns it.
const EDGE: f32 = 1.;
const NOTHING: [f32; 4] = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];

/// What the last frame had of one layer.
#[derive(Default)]
struct Seen {
    version: u64,
    /// Around each of its instances, in the layer's coordinates.
    boxes: Vec<[f32; 4]>,
}

/// Follows the frames that a renderer draws.
#[derive(Default)]
pub struct Around {
    plan: Vec<DrawItem>,
    layers: Vec<Seen>,
    /// What changes every pixel when it changes: the target, the scale, the atlases and the colour below.
    key: Option<[u64; 4]>,
}

impl Around {
    /// The pixels of the next frame of `ui`, on a target of `size` device pixels, that may differ from the
    /// last one: a rectangle, which is empty when none does. `None`: all may. `state` sums up the atlases
    /// and the colour below the page.
    pub fn next(&mut self, ui: &Ui, size: (usize, usize), state: [u64; 2]) -> Option<Px> {
        let scale = ui.scale();
        let key = [size.0 as u64, size.1 as u64 | (u64::from(scale.to_bits()) << 32), state[0], state[1]];
        let plan = ui.plan();
        let is_new = self.key.replace(key) != Some(key) || plan.is_empty();
        let mut around = NOTHING;
        // Calls that are not what the last frame had at their place: all that they are cut to, or
        // when one of the two is turned, where they drew and where they draw.
        let calls = self.plan.len().max(plan.len());
        let differ = (0..calls).map(|index| (self.plan.get(index), plan.get(index))).filter(|(old, new)| old != new);
        let turned =
            |(old, new): &(Option<&DrawItem>, Option<&DrawItem>)| old.iter().chain(new).any(|item| item.is_turned());
        let mut turns = Vec::new();
        for (old, new) in differ {
            if turned(&(old, new)) {
                around = old.map_or(around, |item| both(around, place(item, self.boxes_of(item), scale, size)));
                turns.extend(new);
            } else {
                around = old.into_iter().chain(new).fold(around, |all, item| both(all, whole(item, scale, size)));
            }
        }
        self.layers.resize_with(ui.layer_slots(), Seen::default);
        for (layer, seen) in self.layers.iter_mut().enumerate() {
            if !ui.layer_live(layer as u32) {
                *seen = Seen::default();
                continue;
            }
            let changed = seen.follow(ui, layer as u32);
            if !is_empty(changed) {
                let calls = plan.iter().filter(|item| item.layer as usize == layer);
                around = calls.fold(around, |all, item| both(all, place(item, changed, scale, size)));
            }
        }
        for item in turns {
            around = both(around, place(item, self.boxes_of(item), scale, size));
        }
        self.plan.clear();
        self.plan.extend_from_slice(plan);
        if is_new {
            return None;
        }
        if is_empty(around) {
            return Some((0, 0, 0, 0));
        }
        let [x0, y0] = [around[0], around[1]].map(|v| v.floor() as u32);
        let [x1, y1] = [around[2], around[3]].map(|v| v.ceil() as u32);
        Some((x0, y0, x1 - x0, y1 - y0))
    }

    /// The box around the instances that `item` draws, as they were last seen.
    fn boxes_of(&self, item: &DrawItem) -> [f32; 4] {
        let boxes = self.layers.get(item.layer as usize).map_or(&[][..], |seen| &seen.boxes);
        held_by(item, boxes).iter().copied().fold(NOTHING, both)
    }
}

impl Seen {
    /// Takes the instances that `layer` has now. The answer is the box around those that
    /// changed, where they were and where they are.
    fn follow(&mut self, ui: &Ui, layer: u32) -> [f32; 4] {
        let (instances, version) = ui.layer_instances(layer);
        if self.version == version {
            return NOTHING;
        }
        let ranges = if self.version == 0 { None } else { ui.layer_changes(layer, self.version) };
        self.version = version;
        // The ranges do not name the instances that are gone.
        let mut around = self.boxes.drain(instances.len().min(self.boxes.len())..).fold(NOTHING, both);
        self.boxes.resize(instances.len(), NOTHING);
        let all = 0..instances.len() as u32;
        for range in ranges.as_deref().unwrap_or(std::slice::from_ref(&all)) {
            let range = range.start as usize..range.end as usize;
            for (seen, instance) in self.boxes[range.clone()].iter_mut().zip(&instances[range]) {
                let drawn = bounds(instance).drawn(true, EDGE);
                let now = if is_empty(drawn) { NOTHING } else { drawn };
                around = both(both(around, *seen), now);
                *seen = now;
            }
        }
        around
    }
}

/// The device pixels that `item` may colour with what lies in the box `b` of its layer.
fn place(item: &DrawItem, b: [f32; 4], scale: f32, size: (usize, usize)) -> [f32; 4] {
    if is_empty(b) {
        return NOTHING;
    }
    // The smoothed edge of a turned shape is a device pixel wide, which may be more than the box allows for.
    if item.is_turned() && scale * item.zoom * EDGE < 1. {
        return whole(item, scale, size);
    }
    let place = share_of(window(item, b, scale), cut(item, scale, size));
    if is_empty(place) { NOTHING } else { place }
}

/// The device pixels that `item` is cut to.
fn whole(item: &DrawItem, scale: f32, size: (usize, usize)) -> [f32; 4] {
    let cut = cut(item, scale, size);
    if is_empty(cut) { NOTHING } else { cut }
}

/// The box around two.
fn both(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}
