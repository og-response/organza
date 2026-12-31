//! Draws the Ui's layers with WebGPU.
//!
//! The script `web/organza.js` has the device, and does what little a frame needs of it: it writes into buffers and
//! textures, and records one draw call for each item of the plan. What is written and drawn is worked out here, as the
//! other renderers do, and only what [`Ui::layer_changes`] says changed is written.
//!
//! The shader is that of `organza-linux`, with another place for the numbers of a call and y upwards.

use std::convert::Infallible;

use organza::hash::FastMap;
use organza::scene::Instance;
use organza::{Color, ImageId, Shader, Trim, Ui};
use organza_shell::atlas::{Atlas, Kind, SharedAtlas};
use organza_shell::blur::{self, Blur, Sizes, fits, room};
use organza_shell::calls::{below, clamp_range, device_clip, frame_numbers, numbers};
use organza_shell::layers::{self, INSTANCE_SIZE, Layers};

use crate::sys;

/// The shader, which the script asks for when it has a device.
pub const SHADER: &str = include_str!("shader.wgsl");
/// The vertex shaders of a box that a shader of its own fills.
const FILL: &str = include_str!("fill.wgsl");

/// The buffer of the instances, which the script has.
struct Buffer;

impl layers::Buffer for Buffer {
    fn write(&self, first: usize, instances: &[Instance]) {
        sys::write_instances(first * INSTANCE_SIZE, bytes_of(instances));
    }
}

/// The bytes of `instances`.
fn bytes_of(instances: &[Instance]) -> &[u8] {
    // SAFETY: an instance is sixteen numbers of four bytes, with nothing between them.
    unsafe { std::slice::from_raw_parts(instances.as_ptr().cast(), size_of_val(instances)) }
}

/// Draws a [`Ui`] into the canvas of the page.
pub struct Renderer {
    layers: Layers<Buffer>,
    /// The side of the texture of each atlas, 0 for none.
    sides: [usize; 2],
    /// The number that the script knows each image by.
    images: FastMap<ImageId, u32>,
    last_image: u32,
    /// The shaders that fill boxes, each of which the script knows by its place here.
    fills: Vec<&'static Shader>,
    /// The sizes of the two textures of blurs. `None`: the page has none.
    blurs: Option<Sizes>,
    /// The numbers of the calls of a frame, kept for their memory.
    numbers: Vec<sys::Numbers>,
    passes: Vec<sys::Pass>,
    atlases: [SharedAtlas; 2],
    clear: Color,
    size: (usize, usize),
}

impl Renderer {
    /// A renderer for the canvas, which has no size before [`Renderer::resize`].
    pub fn new(clear: Color) -> Renderer {
        Renderer {
            layers: Layers::default(),
            sides: [0; 2],
            images: FastMap::default(),
            last_image: 0,
            fills: Vec::new(),
            blurs: None,
            numbers: Vec::new(),
            passes: Vec::new(),
            atlases: [Kind::Mask, Kind::Colour].map(Atlas::shared),
            clear,
            size: (0, 0),
        }
    }

    /// The atlases of letters and of emoji, which the text system writes.
    pub fn atlases(&self) -> (SharedAtlas, SharedAtlas) {
        (self.atlases[0].clone(), self.atlases[1].clone())
    }

    /// The canvas has another size, in device pixels.
    pub fn resize(&mut self, width: usize, height: usize) {
        self.size = (width, height);
    }

    /// Gives back what can be made again, right after [`Ui::trim_memory`].
    pub fn trim(&mut self, how: Trim) {
        self.layers.clear();
        if self.blurs.take().is_some() {
            sys::blurs(None);
        }
        if how == Trim::Hidden {
            self.images.drain().for_each(|(_, number)| sys::drop_image(number));
        }
    }

    /// The device is gone, and all that was on it. The atlases say so, and the next [`Ui::prepare`] draws the letters
    /// again.
    pub fn lose(&mut self) {
        (self.layers, self.images, self.sides) = (Layers::default(), FastMap::default(), [0; 2]);
        self.blurs = None;
        self.fills.clear();
        self.atlases.iter().for_each(|atlas| atlas.borrow_mut().lose());
    }

    /// Draws the page.
    pub fn draw(&mut self, ui: &Ui) {
        let Ok(()) = self.layers.upload(ui, |count| {
            sys::instances(count * INSTANCE_SIZE);
            Ok::<_, Infallible>(Buffer)
        });
        self.write_atlases();
        self.write_images(ui);
        self.fit_blurs(ui);
        self.name_fills(ui);
        let below = self.record(ui);
        sys::draw(&self.numbers, &self.passes, below);
    }

    /// Writes what is new in the atlases.
    fn write_atlases(&mut self) {
        for (index, (atlas, side)) in self.atlases.iter().zip(&mut self.sides).enumerate() {
            let mut atlas = atlas.borrow_mut();
            let wanted = if atlas.is_used() { atlas.size() } else { 0 };
            if *side != wanted || atlas.is_emptied() && wanted != 0 {
                sys::atlas(index, wanted, !atlas.is_emptied());
                *side = wanted;
            }
            let writes = atlas.writes();
            for write in &writes.list {
                let [_, _, width, height] = write.rect;
                let size = width * height * atlas.kind().bytes();
                sys::write_atlas(index, write.rect, &writes.bytes[write.at..write.at + size]);
            }
            atlas.written();
        }
    }

    /// Makes textures for the images that the plan draws first now, and lets go of those that the page has no more.
    fn write_images(&mut self, ui: &Ui) {
        self.images.retain(|id, number| {
            let stays = ui.image(*id).is_some();
            if !stays {
                sys::drop_image(*number);
            }
            stays
        });
        for id in ui.plan().iter().filter_map(|item| item.image) {
            let Some(image) = ui.image(id).filter(|_| !self.images.contains_key(&id)) else { continue };
            self.last_image += 1;
            sys::image(self.last_image, (image.width, image.height), &image.pixels);
            self.images.insert(id, self.last_image);
        }
    }

    /// Gives the script the shaders that the plan draws first now. One without code draws nothing.
    fn name_fills(&mut self, ui: &Ui) {
        for shader in ui.plan().iter().filter_map(|item| item.shader) {
            if !shader.wgsl.is_empty() && !self.fills.contains(&shader) {
                sys::fill(self.fills.len() as u32, FILL, shader.wgsl);
                self.fills.push(shader);
            }
        }
    }

    /// Makes the textures that the blurs of the plan need, and lets go of them when it has none.
    fn fit_blurs(&mut self, ui: &Ui) {
        let least = blur::sizes(ui.plan(), ui.scale(), self.size);
        let is_right = match (&self.blurs, &least) {
            (Some(held), Some(least)) => held.iter().zip(least).all(|(held, least)| fits(*held, *least)),
            (held, least) => held.is_none() && least.is_none(),
        };
        if !is_right {
            self.blurs = least.map(|least| least.map(|least| room(least, self.size)));
            sys::blurs(self.blurs);
        }
    }

    /// Lists the passes that make `blur`.
    fn record_blur(&mut self, blur: &Blur) {
        let (x, y, w, h) = blur.region;
        self.numbers.push([[0.; 4]; 16]);
        self.passes.push([sys::COPY, 0, x, y, w, h, 0, 0]);
        for (index, step) in blur.steps().iter().enumerate() {
            let mut all = [[0.; 4]; 16];
            all[..step.numbers.len()].copy_from_slice(&step.numbers);
            self.numbers.push(all);
            self.passes.push([sys::STEP, sys::BLURRED[index % 2], 0, 0, step.to.0, step.to.1, 0, 3]);
        }
    }

    /// Lists the calls of the plan. Returns the colour below them.
    fn record(&mut self, ui: &Ui) -> [f32; 4] {
        self.numbers.clear();
        self.passes.clear();
        let (scale, size) = (ui.scale(), self.size);
        // The background of a page usually covers the whole canvas first: the clear takes its colour, and the box is
        // not drawn, so no pixel is shaded twice.
        let backdrop = ui.backdrop(size.0, size.1);
        let sides = self.sides.map(|side| 1. / side.max(1) as f32);
        let mut blurred = None;
        for (index, item) in ui.plan().iter().enumerate() {
            let Some(bounds) = device_clip(item.clip, scale, size) else { continue };
            if let Some(blur) = Blur::of(item, scale, size) {
                self.record_blur(&blur);
                blurred = Some(blur);
                continue;
            }
            // The call after that draws the picture.
            let blur = blurred.as_ref().filter(|_| item.blur.is_some());
            let count = ui.layer_instances(item.layer).0.len() as u32;
            let Some((mut start, mut len)) = clamp_range(item.start, item.len, count) else { continue };
            if index == 0 && backdrop.is_some() {
                (start, len) = (start + 1, len - 1);
            }
            let image = item.image.map(|id| self.images.get(&id).copied());
            let image = image.or_else(|| blur.map(|blur| Some(sys::BLURRED[blur.result()])));
            let fill = item.shader.and_then(|shader| self.fills.iter().position(|&fill| fill == shader));
            if len == 0 || image == Some(None) || item.shader.is_some() && fill.is_none() {
                continue;
            }
            let mut all = [[0.; 4]; 16];
            all[..5].copy_from_slice(&numbers(item, bounds));
            all[5..7].copy_from_slice(&frame_numbers(size, scale, sides, blur));
            self.numbers.push(all);
            // The vertex shader cuts what lies along the pixels to its call.
            let (x, y, w, h) = if item.is_turned() { bounds } else { (0, 0, size.0 as u32, size.1 as u32) };
            let first = self.layers.get(item.layer).start + start;
            if item.shader.is_some() {
                // The two halves of its box are one instance.
                let fill = fill.unwrap_or_default() as u32;
                self.passes.push([sys::FILL + u32::from(item.is_turned()), fill, x, y, w, h, first, 1]);
                continue;
            }
            self.passes.push([item.is_turned().into(), image.flatten().unwrap_or(0), x, y, w, h, first, len]);
        }
        below(self.clear, backdrop)
    }
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{Image, ShaderFill, div, img, rgb, size, text};

    use super::*;

    /// The shaders of `organza-linux` with the two changes that a browser needs.
    #[test]
    fn the_shaders_are_those_of_linux_with_a_buffer_for_their_numbers_and_y_upwards() {
        same_but_for_a_browser("shader", include_str!("../../organza-linux/src/shader.wgsl"), SHADER);
        same_but_for_a_browser("fill", include_str!("../../organza-linux/src/fill.wgsl"), FILL);
    }

    fn same_but_for_a_browser(name: &str, of_linux: &str, held: &str) {
        let mut expected = of_linux.replace("\r\n", "\n");
        for (from, to) in [
            ("var<immediate> call: Call;", "@group(2) @binding(0) var<uniform> call: Call;"),
            (
                "vec4<f32>(p / call.target_size.xy * 2.0 - 1.0, 0.0, 1.0)",
                "vec4<f32>((p / call.target_size.xy * 2.0 - 1.0) * vec2<f32>(1.0, -1.0), 0.0, 1.0)",
            ),
            (
                "// The clip space is that of Vulkan: y grows downwards.",
                "// The clip space is that of WebGPU: y grows upwards. A test makes this file from that of organza-linux.",
            ),
        ] {
            assert_eq!(expected.matches(from).count(), 1, "{from}");
            expected = expected.replace(from, to);
        }
        if std::env::var("ORGANZA_WRITE_SHADERS").is_ok_and(|set| set == "1") {
            std::fs::write(format!("{}/src/{name}.wgsl", env!("CARGO_MANIFEST_DIR")), &expected).unwrap();
        }
        assert!(held.replace("\r\n", "\n") == expected, "run the test with ORGANZA_WRITE_SHADERS=1");
        let module =
            naga::front::wgsl::parse_str(&expected).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&expected)));
        let mut validator =
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty());
        validator.validate(&module).unwrap();
    }

    #[test]
    fn a_frame_has_a_call_for_each_item_and_the_background_becomes_the_clear() {
        let backend = FakeText::default();
        let mut ui = Ui::new(Box::new(backend), size(100., 80.), 2., div().size_full());
        let image = ui.add_image(Image::new(1, 1, vec![9, 9, 9, 255]).unwrap());
        let (red, blue) = (rgb(0xff0000), rgb(0x0000ff));
        ui.append(ui.root(), div().size_full().bg(red).child(div().w(10.).h(10.).bg(blue)).child(text("a")));
        let mut renderer = Renderer::new(rgb(0xffffff));
        renderer.resize(200, 160);
        ui.prepare();
        renderer.draw(&ui);
        assert_eq!(renderer.record(&ui), [1., 0., 0., 1.], "the box that covers the page is not drawn");
        let drawn: u32 = renderer.passes.iter().map(|pass| pass[7]).sum();
        let held = ui.plan().iter().map(|item| item.len).sum::<u32>();
        assert_eq!(drawn, held - 1);
        assert_eq!(renderer.numbers[0][5], [200., 160., 2., 0.]);
        assert_eq!(renderer.images.len(), 0);

        ui.append(ui.root(), img(image).w(20.).h(20.));
        ui.prepare();
        renderer.draw(&ui);
        assert_eq!(renderer.passes.iter().filter(|pass| pass[1] == 1).count(), 1, "the image has a call of its own");
        let written = renderer.layers.written;
        renderer.draw(&ui);
        assert_eq!(renderer.layers.written, written, "a page that stands still is not written again");
        renderer.lose();
        renderer.draw(&ui);
        assert!(renderer.layers.written > 0, "another device has nothing, so all of it is written");
        assert_eq!(renderer.images.len(), 1);
    }

    #[test]
    fn a_blur_copies_the_canvas_steps_and_is_drawn_as_an_image() {
        let box_at = |left: f32| div().absolute().left(left).top(0.).w(40.).h(40.);
        let page = div().size_full().bg(rgb(0xffffff)).child(box_at(0.).backdrop_blur(8.)).child(box_at(60.));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 80.), 2., page);
        ui.prepare();
        let mut renderer = Renderer::new(rgb(0xffffff));
        renderer.resize(200, 160);
        renderer.draw(&ui);
        let kinds: Vec<u32> = renderer.passes.iter().map(|pass| pass[0]).collect();
        // Sixteen pixels are blurred at an eighth of the size: three times half as large, then along each axis.
        assert_eq!(kinds[..7], [&[sys::COPY][..], &[sys::STEP; 5], &[0]].concat());
        assert_eq!(renderer.passes[0][2..6], [0, 0, 80, 80]);
        assert_eq!(renderer.passes[6][1], sys::BLURRED[1], "five steps end in the other texture");
        assert_eq!(renderer.numbers[6][5], [200., 160., 2., 0.125]);
        assert_eq!(renderer.numbers.len(), renderer.passes.len());
        assert!(renderer.blurs.is_some());
        let glass = ui.children(ui.root())[0];
        ui.set_paint(glass, |p| p.backdrop_blur = 0.);
        ui.prepare();
        renderer.draw(&ui);
        assert!(renderer.blurs.is_none() && renderer.passes.iter().all(|pass| pass[0] < sys::COPY));
    }

    #[test]
    fn the_box_of_a_shader_is_one_instance_and_the_script_gets_its_code_once() {
        static WAVES: Shader = Shader { name: "waves", spirv: &[], dxbc: &[], metal: "", wgsl: "code" };
        static NONE: Shader = Shader { name: "none", spirv: &[], dxbc: &[], metal: "", wgsl: "" };
        let box_of = |shader| div().size(20.).bg_shader(ShaderFill::new(shader, [Color::BLACK; 4], [1.; 4]));
        let page = div().size_full().child(box_of(&NONE)).child(box_of(&WAVES)).child(box_of(&WAVES).rotate(9.));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 80.), 1., page);
        ui.prepare();
        let mut renderer = Renderer::new(rgb(0xffffff));
        renderer.resize(100, 80);
        renderer.draw(&ui);
        renderer.draw(&ui);
        assert_eq!(renderer.fills, [&WAVES]);
        let passes: Vec<_> = renderer.passes.iter().map(|pass| (pass[0], pass[1], pass[7])).collect();
        assert_eq!(passes, [(sys::FILL, 0, 1), (sys::FILL + 1, 0, 1)]);
        renderer.lose();
        assert!(renderer.fills.is_empty());
    }
}
