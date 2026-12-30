//! The textures that the shaders read: the two atlases and the images.

use organza::hash::FastMap;
use organza::{ImageId, Ui};
use organza_shell::atlas::{Atlas, Kind};

use super::gpu::{Buffer, Commands, Format, Gpu, State, Texture, Use};
use super::pipeline::Pipelines;
use crate::sys::vulkan::{DescriptorSet, Failed};

/// A staging buffer larger than this is given back by the next frame.
const KEPT: usize = 64 << 10;

/// The texture of an atlas.
struct Held {
    texture: Texture,
    /// Whether nothing was written to it yet.
    is_new: bool,
    /// The smaller one whose pixels go into a new one. It stays until the GPU has copied them.
    before: Option<Texture>,
}

/// An image, and what binds it.
struct Picture {
    texture: Texture,
    set: DescriptorSet,
}

/// What the shaders read.
pub struct Pictures {
    /// Stands in for an atlas without pixels, and for the image of a call that draws none.
    nothing: Picture,
    is_nothing_clear: bool,
    atlases: [Option<Held>; 2],
    atlas_set: DescriptorSet,
    /// `None` for an image that the GPU has no memory for: it is not drawn.
    images: FastMap<ImageId, Option<Picture>>,
    /// The images that came since the last frame, and where their pixels lie in `staging`.
    arrived: Vec<(ImageId, usize)>,
    /// What the CPU writes for the GPU to copy.
    staging: Option<Buffer>,
    /// Where the pixels of each atlas lie in it.
    atlas_at: [usize; 2],
    #[cfg(test)]
    pub uploads: usize,
}

impl Pictures {
    pub fn new(gpu: &Gpu, pipelines: &mut Pipelines) -> Result<Pictures, Failed> {
        let texture = gpu.texture(1, 1, Format::Rgba, Use::Read)?;
        let (atlas_set, set) = (pipelines.atlases.take()?, pipelines.images.take()?);
        for binding in [0, 1] {
            pipelines.atlases.point(atlas_set, binding, &texture);
        }
        pipelines.images.point(set, 0, &texture);
        Ok(Pictures {
            nothing: Picture { texture, set },
            is_nothing_clear: false,
            atlases: [None, None],
            atlas_set,
            images: FastMap::default(),
            arrived: Vec::new(),
            staging: None,
            atlas_at: [0; 2],
            #[cfg(test)]
            uploads: 0,
        })
    }

    /// What binds both atlases, and what binds no image.
    pub fn sets(&self) -> [DescriptorSet; 2] {
        [self.atlas_set, self.nothing.set]
    }

    /// What binds an image. `None`: it is not drawn.
    pub fn image(&self, id: ImageId) -> Option<DescriptorSet> {
        Some(self.images.get(&id)?.as_ref()?.set)
    }

    /// Makes a texture for whatever the plan of `ui` draws and `atlases` have, writes the pixels where the
    /// GPU can copy them from, and drops what is not needed any more. The GPU has to be done with the last frame.
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        pipelines: &mut Pipelines,
        ui: &Ui,
        atlases: [&Atlas; 2],
    ) -> Result<(), Failed> {
        self.staging.take_if(|buffer| buffer.size > KEPT);
        for (index, atlas) in atlases.into_iter().enumerate() {
            self.fit(gpu, pipelines, index, atlas)?;
        }
        self.images.retain(|id, picture| {
            let is_there = ui.image(*id).is_some();
            if let (false, Some(picture)) = (is_there, picture) {
                pipelines.images.give(picture.set);
            }
            is_there
        });

        let mut size = 0;
        let mut room = |bytes: usize| {
            let at = size;
            size += bytes.next_multiple_of(4);
            at
        };
        self.atlas_at = atlases.map(|atlas| room(atlas.writes().bytes.len()));
        self.arrived.clear();
        for id in ui.plan().iter().filter_map(|item| item.image) {
            let Some(image) = ui.image(id).filter(|_| !self.images.contains_key(&id)) else { continue };
            let texture = gpu.texture(image.width as usize, image.height as usize, Format::Rgba, Use::Read);
            let picture = match texture {
                Ok(texture) => {
                    let set = pipelines.images.take()?;
                    pipelines.images.point(set, 0, &texture);
                    self.arrived.push((id, room(image.pixels.len())));
                    Some(Picture { texture, set })
                }
                Err(_) => None,
            };
            self.images.insert(id, picture);
            #[cfg(test)]
            {
                self.uploads += 1;
            }
        }
        if size == 0 {
            return Ok(());
        }
        if self.staging.as_ref().is_none_or(|buffer| buffer.size < size) {
            self.staging = None;
            self.staging = Some(gpu.staging(size.next_power_of_two().max(4096))?);
        }
        let staging = self.staging.as_ref().expect("it was made above");
        for (atlas, at) in atlases.into_iter().zip(self.atlas_at) {
            staging.write(at, &atlas.writes().bytes);
        }
        for (id, at) in &self.arrived {
            staging.write(*at, &ui.image(*id).expect("an image of the plan").pixels);
        }
        Ok(())
    }

    /// Gives the atlas `index` a texture of its size, or none.
    fn fit(&mut self, gpu: &Gpu, pipelines: &Pipelines, index: usize, atlas: &Atlas) -> Result<(), Failed> {
        let held = &mut self.atlases[index];
        if let Some(held) = held.as_mut().filter(|held| !held.is_new) {
            held.before = None;
        }
        if !atlas.is_used() {
            if held.is_some() {
                pipelines.atlases.point(self.atlas_set, index as u32, &self.nothing.texture);
                *held = None;
            }
        } else if held.as_ref().is_none_or(|held| held.texture.width != atlas.size()) {
            let format = if atlas.kind() == Kind::Mask { Format::Mask } else { Format::Rgba };
            let texture = gpu.texture(atlas.size(), atlas.size(), format, Use::Read)?;
            pipelines.atlases.point(self.atlas_set, index as u32, &texture);
            // One that nothing was written to has the pixels of none.
            let before = held.take().and_then(|held| if held.is_new { held.before } else { Some(held.texture) });
            *held = Some(Held { texture, is_new: true, before });
        }
        Ok(())
    }

    /// Tells the GPU to copy what [`Pictures::prepare`] wrote.
    pub fn copy(&mut self, commands: &Commands<'_>, atlases: [&Atlas; 2]) {
        if !std::mem::replace(&mut self.is_nothing_clear, true) {
            commands.change(&self.nothing.texture, State::New, State::Written);
            commands.clear(&self.nothing.texture);
            commands.change(&self.nothing.texture, State::Written, State::Read);
        }
        for ((held, atlas), at) in self.atlases.iter_mut().zip(atlases).zip(self.atlas_at) {
            let Some(held) = held else { continue };
            let writes = atlas.writes();
            let is_new = std::mem::take(&mut held.is_new);
            if !is_new && !atlas.is_emptied() && writes.list.is_empty() {
                continue;
            }
            let texture = &held.texture;
            commands.change(texture, if is_new { State::New } else { State::Read }, State::Written);
            if is_new || atlas.is_emptied() {
                commands.clear(texture);
                commands.change(texture, State::Written, State::Written);
            }
            if let Some(before) = held.before.as_ref().filter(|_| !atlas.is_emptied()) {
                commands.change(before, State::Read, State::Source);
                commands.copy(before, texture);
                commands.change(texture, State::Written, State::Written);
            }
            if let Some(staging) = &self.staging {
                for write in &writes.list {
                    commands.copy_in(staging, at + write.at, texture, write.rect);
                }
            }
            commands.change(texture, State::Written, State::Read);
        }
        for (id, at) in &self.arrived {
            let (Some(Some(picture)), Some(staging)) = (self.images.get(id), &self.staging) else { continue };
            let texture = &picture.texture;
            commands.change(texture, State::New, State::Written);
            commands.copy_in(staging, *at, texture, [0, 0, texture.width, texture.height]);
            commands.change(texture, State::Written, State::Read);
        }
    }

    /// Gives back what the CPU writes into, and with `all` the images.
    pub fn trim(&mut self, pipelines: &mut Pipelines, all: bool) {
        self.staging = None;
        if all {
            for picture in std::mem::take(&mut self.images).into_values().flatten() {
                pipelines.images.give(picture.set);
            }
        }
    }

    /// How many images have a texture.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.images.values().flatten().count()
    }
}
