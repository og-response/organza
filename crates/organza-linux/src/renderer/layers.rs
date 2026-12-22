//! The instances of the layers, all in one buffer of the GPU.
//!
//! A layer has a part of the buffer, and a draw call names its instances by
//! their place there. So no call binds a buffer of its own.

use std::ops::Range;

use organza::Ui;
use organza::scene::{Instance, KIND_INSET_SHADOW, buffer_room};

use super::gpu::{Buffer, Gpu};
use super::ranges::Ranges;
use crate::sys::vulkan::Failed;

pub const INSTANCE_SIZE: usize = size_of::<Instance>();
/// The fewest instances that the buffer has room for.
const SMALLEST: u64 = 1024;
/// The fewest instances that a layer gets room for.
const FEWEST: usize = 4;

/// The part of the buffer that one layer has, and the version of the layer that it holds.
#[derive(Clone, Copy, Default)]
pub struct Layer {
    /// The first instance and how many there is room for. No room: the layer has no part.
    pub start: u32,
    pub room: u32,
    version: u64,
    /// The kinds of the instances that the part has held since it was last written whole.
    pub kinds: u32,
}

/// The buffer with the instances of every layer of a [`Ui`].
#[derive(Default)]
pub struct Layers {
    buffer: Option<(Buffer, Ranges)>,
    slots: Vec<Layer>,
    /// The ranges that a layer changed in, kept for their memory.
    ranges: Vec<Range<u32>>,
    #[cfg(test)]
    pub uploads: usize,
    #[cfg(test)]
    pub written: usize,
}

/// The bit of a kind, or every bit for one that this crate does not know.
pub fn kind_bit(kind: u32) -> u32 {
    if kind <= KIND_INSET_SHADOW { 1 << kind } else { u32::MAX }
}

/// How many instances a layer of `count` gets room for.
pub fn room_for(count: usize) -> u32 {
    (buffer_room(count.max(FEWEST) * INSTANCE_SIZE) / INSTANCE_SIZE) as u32
}

impl Layers {
    /// The layer in `slot`, which [`Layers::upload`] has given its part.
    pub fn get(&self, slot: u32) -> Layer {
        self.slots[slot as usize]
    }

    pub fn buffer(&self) -> Option<&Buffer> {
        self.buffer.as_ref().map(|(buffer, _)| buffer)
    }

    /// Gives all of it back.
    pub fn clear(&mut self) {
        (self.buffer, self.slots) = (None, Vec::new());
    }

    /// Writes what the plan of `ui` draws, unless the buffer holds it already.
    pub fn upload(&mut self, gpu: &Gpu, ui: &Ui) -> Result<(), Failed> {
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
        self.buffer = Some((gpu.instances(size as usize * INSTANCE_SIZE)?, Ranges::new(size)));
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
            buffer.write((slot.start + range.start) as usize * INSTANCE_SIZE, part);
            #[cfg(test)]
            {
                self.written += part.len();
            }
        }
        slot.version = version;
        #[cfg(test)]
        {
            self.uploads += 1;
        }
        true
    }

    /// How many layers have a part, and how many instances they have room for.
    #[cfg(test)]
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
