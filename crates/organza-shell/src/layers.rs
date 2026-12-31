//! The instances of the layers, all in one buffer of the GPU.
//!
//! A layer has a part of the buffer, and a draw call names its instances by
//! their place there. So no call binds a buffer of its own.

use std::ops::Range;

use organza::Ui;
use organza::scene::{Instance, KIND_SHADER, KIND_SHADER_MORE, LAST_KIND, buffer_room};

use crate::ranges::Ranges;

/// Memory of the GPU that holds instances.
pub trait Buffer {
    /// Writes `instances` in the place of those from number `first` on. There is room for them.
    fn write(&self, first: usize, instances: &[Instance]);
}

/// The bytes of an instance.
pub const INSTANCE_SIZE: usize = size_of::<Instance>();
/// The fewest instances that the buffer has room for.
const SMALLEST: u64 = 1024;
/// The fewest instances that a layer gets room for.
const FEWEST: usize = 4;

/// The part of the buffer that one layer has, and the version of the layer that it holds.
#[derive(Clone, Copy, Default)]
pub struct Layer {
    /// The first instance.
    pub start: u32,
    /// How many there is room for. None: the layer has no part.
    pub room: u32,
    version: u64,
    /// The kinds of the instances that the part has held since it was last written whole.
    pub kinds: u32,
}

/// The buffer with the instances of every layer of a [`Ui`].
pub struct Layers<B> {
    buffer: Option<(B, Ranges)>,
    slots: Vec<Layer>,
    /// The ranges that a layer changed in, kept for their memory.
    ranges: Vec<Range<u32>>,
    /// How many times a layer was written, for tests.
    pub uploads: usize,
    /// How many instances were written, for tests.
    pub written: usize,
}

impl<B> Default for Layers<B> {
    fn default() -> Layers<B> {
        Layers { buffer: None, slots: Vec::new(), ranges: Vec::new(), uploads: 0, written: 0 }
    }
}

/// The bit of a kind, or every bit for one that this crate does not know. None for the box of a shader, which
/// that shader draws and no other.
pub fn kind_bit(kind: u32) -> u32 {
    match kind {
        KIND_SHADER | KIND_SHADER_MORE => 0,
        kind if kind <= LAST_KIND => 1 << kind,
        _ => u32::MAX,
    }
}

/// How many instances a layer of `count` gets room for.
pub fn room_for(count: usize) -> u32 {
    (buffer_room(count.max(FEWEST) * INSTANCE_SIZE) / INSTANCE_SIZE) as u32
}

impl<B: Buffer> Layers<B> {
    /// The layer in `slot`, which [`Layers::upload`] has given its part.
    pub fn get(&self, slot: u32) -> Layer {
        self.slots[slot as usize]
    }

    /// The buffer, once there is something to draw.
    pub fn buffer(&self) -> Option<&B> {
        self.buffer.as_ref().map(|(buffer, _)| buffer)
    }

    /// Gives all of it back.
    pub fn clear(&mut self) {
        (self.buffer, self.slots) = (None, Vec::new());
    }

    /// Writes what the plan of `ui` draws, unless the buffer holds it already. `make` makes a buffer with room for so
    /// many instances.
    pub fn upload<E>(&mut self, ui: &Ui, make: impl FnOnce(usize) -> Result<B, E>) -> Result<(), E> {
        self.sweep(ui);
        if ui.plan().iter().all(|item| self.write(ui, item.layer)) {
            return Ok(());
        }
        // All layers move to a buffer with room for twice as many instances as they need now.
        self.slots.fill(Layer::default());
        let mut needed = 0;
        for item in ui.plan() {
            let slot = &mut self.slots[item.layer as usize];
            if slot.room == 0 {
                slot.room = room_for(ui.layer_instances(item.layer).0.len());
                needed += u64::from(slot.room);
            }
        }
        self.slots.fill(Layer::default());
        let size = (2 * needed).next_power_of_two().max(SMALLEST);
        // The old buffer goes first, so that there are never two.
        self.buffer = None;
        self.buffer = Some((make(size as usize)?, Ranges::new(size)));
        let all = ui.plan().iter().all(|item| self.write(ui, item.layer));
        assert!(all, "a new buffer has room for every layer");
        Ok(())
    }

    /// Takes the parts of removed layers back.
    fn sweep(&mut self, ui: &Ui) {
        self.slots.resize_with(ui.layer_slots(), Default::default);
        let Some((_, ranges)) = &mut self.buffer else { return };
        for (slot, layer) in self.slots.iter_mut().enumerate() {
            if layer.room > 0 && !ui.layer_live(slot as u32) {
                ranges.give(layer.start.into(), layer.room.into());
                *layer = Layer::default();
            }
        }
    }

    /// Writes the instances of `layer` to its part, unless that holds this version. False when the
    /// buffer has no room for them. A part gets more room when the layer outgrew it, and less when
    /// the layer has shrunk by four times. An old part gets what changed since its version, and a
    /// new one every instance.
    fn write(&mut self, ui: &Ui, layer: u32) -> bool {
        let (instances, version) = ui.layer_instances(layer);
        let slot = &mut self.slots[layer as usize];
        if slot.room > 0 && slot.version == version {
            return true;
        }
        let Some((buffer, ranges)) = &mut self.buffer else { return false };
        let (room, mut since) = (room_for(instances.len()), slot.version);
        if slot.room < instances.len() as u32 || slot.room > room.saturating_mul(4) || slot.room == 0 {
            ranges.give(slot.start.into(), slot.room.into());
            *slot = Layer::default();
            let Some(start) = ranges.take(room.into(), 1) else { return false };
            (slot.start, slot.room) = (start as u32, room);
            // No version of a new part is kept by the layer, so 0 has no answer: every instance is written.
            since = 0;
        }
        if !ui.layer_changes_into(layer, since, &mut self.ranges) {
            self.ranges.push(0..instances.len() as u32);
            slot.kinds = 0;
        }
        for range in &self.ranges {
            let part = &instances[range.start as usize..range.end as usize];
            slot.kinds |= part.iter().fold(0, |kinds, i| kinds | kind_bit(i.kind));
            buffer.write((slot.start + range.start) as usize, part);
            self.written += part.len();
        }
        slot.version = version;
        self.uploads += 1;
        true
    }

    /// How many layers have a part, and how many instances they have room for.
    pub fn held(&self) -> (usize, usize) {
        let parts = || self.slots.iter().filter(|layer| layer.room > 0);
        (parts().count(), parts().map(|layer| layer.room as usize).sum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instance_is_64_bytes_in_the_order_of_the_vertex_input() {
        use std::mem::offset_of;
        assert_eq!(INSTANCE_SIZE, 64);
        assert_eq!([offset_of!(Instance, rect), offset_of!(Instance, data), offset_of!(Instance, clip)], [0, 16, 32]);
        assert_eq!([offset_of!(Instance, color), offset_of!(Instance, border_color)], [48, 52]);
        assert_eq!([offset_of!(Instance, border), offset_of!(Instance, kind)], [56, 60]);
    }

    #[test]
    fn a_layer_gets_room_for_some_more_than_it_has() {
        assert_eq!([0, 1, 4, 5, 1000, 1025].map(room_for), [4, 4, 4, 8, 1024, 1152]);
    }
}
