//! The instances of the layers and the pixels of the images in the GPU's memory.

use std::io;
use std::ops::Range;

use organza::hash::FastMap;
use organza::scene::{Instance, buffer_room};
use organza::{ImageId, Ui};

use super::gpu::{Buffer, Format, Gpu};
use super::pipeline::kind_bit;
use crate::sys::com::Com;
use crate::sys::d3d::{BIND_VERTEX_BUFFER, ID3D11ShaderResourceView};

pub const INSTANCE_SIZE: usize = size_of::<Instance>();
/// The smallest buffer: a layer with no instances still gets one.
const MIN_BUFFER: usize = 64;
/// A write to a buffer costs about as much as copying this many more instances,
/// so closer changes share one write.
const WRITE_GAP: u32 = 256;

/// The buffer of one layer, and the version of the layer that it holds.
#[derive(Default)]
pub struct Layer {
    pub buffer: Option<Buffer>,
    version: u64,
    /// The kinds of the instances that the buffer has held since it was last written whole.
    pub kinds: u32,
}

/// The buffers of every layer of a [`Ui`].
#[derive(Default)]
pub struct Layers {
    slots: Vec<Layer>,
    /// The ranges that a layer changed in, kept for their memory.
    ranges: Vec<Range<u32>>,
    #[cfg(test)]
    pub uploads: usize,
    #[cfg(test)]
    pub written_bytes: usize,
}

impl Layers {
    /// The layer in `slot`, which [`Layers::upload`] has made.
    pub fn get(&self, slot: u32) -> &Layer {
        &self.slots[slot as usize]
    }

    /// Drops every buffer.
    pub fn clear(&mut self) {
        self.slots = Vec::new();
    }

    /// Drops the buffers of removed layers.
    pub fn sweep(&mut self, ui: &Ui) {
        self.slots.resize_with(ui.layer_slots(), Default::default);
        for (slot, layer) in self.slots.iter_mut().enumerate() {
            if layer.buffer.is_some() && !ui.layer_live(slot as u32) {
                *layer = Layer::default();
            }
        }
    }

    /// Writes the instances of `layer` to its buffer, unless it holds this version.
    /// The buffer grows to [`buffer_room`], and is made smaller when the layer has
    /// shrunk by four times. An old buffer gets what changed since its version, and
    /// a new one every instance.
    pub fn upload(&mut self, gpu: &Gpu, ui: &Ui, layer: u32) -> io::Result<()> {
        let (instances, version) = ui.layer_instances(layer);
        let slot = &mut self.slots[layer as usize];
        if slot.buffer.is_some() && slot.version == version {
            return Ok(());
        }
        let bytes = size_of_val(instances).max(MIN_BUFFER);
        let mut since = slot.version;
        let buffer = match slot.buffer.take().filter(|b| b.size >= bytes && b.size <= 4 * bytes) {
            Some(buffer) => buffer,
            None => {
                // No version of a new buffer is kept by the layer, so 0 has no answer: every instance is copied.
                since = 0;
                gpu.buffer(buffer_room(bytes), BIND_VERTEX_BUFFER)?
            }
        };
        if !ui.layer_changes_into(layer, since, &mut self.ranges) {
            self.ranges.push(0..instances.len() as u32);
            slot.kinds = 0;
        }
        join_close(&mut self.ranges);
        for range in &self.ranges {
            let part = &instances[range.start as usize..range.end as usize];
            slot.kinds |= part.iter().fold(0, |kinds, i| kinds | kind_bit(i.kind));
            gpu.write(&buffer, range.start as usize * INSTANCE_SIZE, part);
            #[cfg(test)]
            {
                self.written_bytes += size_of_val(part);
            }
        }
        slot.buffer = Some(buffer);
        slot.version = version;
        #[cfg(test)]
        {
            self.uploads += 1;
        }
        Ok(())
    }

    /// The number of buffers, and their bytes.
    #[cfg(test)]
    pub fn held(&self) -> (usize, usize) {
        let buffers = || self.slots.iter().filter_map(|l| l.buffer.as_ref());
        (buffers().count(), buffers().map(|b| b.size).sum())
    }
}

/// Joins sorted `ranges` with less than [`WRITE_GAP`] instances between them.
/// Copying what lies between is cheaper than one more write.
fn join_close(ranges: &mut Vec<Range<u32>>) {
    ranges.dedup_by(|next, last| {
        let close = next.start - last.end < WRITE_GAP;
        if close {
            last.end = next.end;
        }
        close
    });
}

/// The images that were drawn, as the shaders read them.
#[derive(Default)]
pub struct Images {
    /// `None` for an image of a size that no texture has: it is never drawn.
    views: FastMap<ImageId, Option<Com<ID3D11ShaderResourceView>>>,
    #[cfg(test)]
    pub uploads: usize,
}

impl Images {
    /// Drops every image.
    pub fn clear(&mut self) {
        self.views = FastMap::default();
    }

    /// Drops the images that were removed.
    pub fn sweep(&mut self, ui: &Ui) {
        self.views.retain(|id, _| ui.image(*id).is_some());
    }

    /// Makes the texture of an image the first time it is drawn. One that the GPU had no
    /// memory for is tried again with the next frame.
    pub fn upload(&mut self, gpu: &Gpu, ui: &Ui, id: ImageId) {
        if self.views.contains_key(&id) {
            return;
        }
        let Some(image) = ui.image(id) else { return };
        let (width, height) = (image.width as usize, image.height as usize);
        let texture = gpu.fixed_texture(width, height, Format::Rgba, &image.pixels);
        let view = texture.and_then(|texture| gpu.view(&texture)).ok();
        let possible = !image.pixels.is_empty() && gpu.check_size((width, height)).is_ok();
        if view.is_none() && possible {
            return;
        }
        self.views.insert(id, view);
        #[cfg(test)]
        {
            self.uploads += 1;
        }
    }

    /// An image as the shaders read it. `None`: it is not drawn.
    pub fn get(&self, id: ImageId) -> Option<&Com<ID3D11ShaderResourceView>> {
        self.views.get(&id)?.as_ref()
    }

    /// How many images have a texture.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.views.values().flatten().count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_changes_share_one_write_and_far_ones_do_not() {
        let joined = |mut ranges: Vec<Range<u32>>| {
            join_close(&mut ranges);
            ranges
        };
        assert_eq!(joined(vec![0..1, 10..12, 13..14]), vec![0..14; 1]);
        assert_eq!(joined(vec![0..1, 256..300, 556..557]), [0..300, 556..557]);
        assert_eq!(joined(vec![]), Vec::<Range<u32>>::new());
    }

    #[test]
    fn an_instance_is_64_bytes_in_the_order_of_the_input_layout() {
        use std::mem::offset_of;
        assert_eq!(INSTANCE_SIZE, 64);
        assert_eq!([offset_of!(Instance, rect), offset_of!(Instance, data), offset_of!(Instance, clip)], [0, 16, 32]);
        assert_eq!([offset_of!(Instance, color), offset_of!(Instance, border_color)], [48, 52]);
        assert_eq!([offset_of!(Instance, border), offset_of!(Instance, kind)], [56, 60]);
    }
}
