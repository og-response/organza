//! What is behind a box, blurred: the two textures that the steps of [`organza_shell::blur`] read and write in turn.
//!
//! The textures of a window are only drawn into, so that the display can take them as they are. A page with a blur is
//! therefore drawn into a texture of its own, which can be read, and the last pass copies that to the window. A page
//! without one has none of these textures, and no pass more than it had.

use std::io;

use organza_shell::blur::{Blur, Sizes, Step, StepNumbers, fits, room};

use crate::sys::Retained;
use crate::sys::foundation::NSString;
use crate::sys::geometry::{MTLOrigin, MTLScissorRect, MTLSize};
use crate::sys::metal::{
    MTLCommandBuffer, MTLDevice, MTLLibrary, MTLLoadAction, MTLPixelFormat, MTLPrimitiveType, MTLRenderPassDescriptor,
    MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLStorageMode, MTLStoreAction, MTLTexture,
    MTLTextureDescriptor, MTLTextureUsage,
};

/// What blurs. It holds nothing before the first page with a blur, and gives its textures back after the last.
#[derive(Default)]
pub(crate) struct Blurs {
    /// The pipeline of a step.
    step: Option<Retained<MTLRenderPipelineState>>,
    held: Option<Held>,
}

struct Held {
    /// What the page is drawn into.
    page: Retained<MTLTexture>,
    pair: [Retained<MTLTexture>; 2],
}

/// A texture for the GPU alone, to draw into and to read.
fn texture(device: &MTLDevice, width: usize, height: usize) -> Option<Retained<MTLTexture>> {
    let desc = MTLTextureDescriptor::flat(MTLPixelFormat::BGRA8Unorm, width, height, false);
    desc.set_usage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
    desc.set_storage_mode(MTLStorageMode::Private);
    device.new_texture(&desc)
}

fn size(texture: &MTLTexture) -> (usize, usize) {
    (texture.width(), texture.height())
}

impl Blurs {
    /// Makes the textures for blurs of `least` on a page of `target` pixels, or drops them when there is no blur.
    /// Without the memory for them nothing is blurred, as an image without memory is not drawn.
    pub(crate) fn fit(
        &mut self,
        device: &MTLDevice,
        library: &MTLLibrary,
        least: Option<Sizes>,
        target: (usize, usize),
    ) -> io::Result<()> {
        let Some(least) = least else {
            self.held = None;
            return Ok(());
        };
        let holds = |held: &Held| {
            let pair = held.pair.iter().map(|texture| size(texture)).zip(least);
            size(&held.page) == target && pair.into_iter().all(|((w, h), least)| fits((w as u32, h as u32), least))
        };
        if self.held.as_ref().is_some_and(holds) {
            return Ok(());
        }
        self.held = None;
        if self.step.is_none() {
            self.step = Some(pipeline(device, library)?);
        }
        let make = |least| {
            let (width, height) = room(least, target);
            texture(device, width as usize, height as usize)
        };
        self.held =
            (|| Some(Held { page: texture(device, target.0, target.1)?, pair: [make(least[0])?, make(least[1])?] }))();
        Ok(())
    }

    /// Drops the textures.
    pub(crate) fn clear(&mut self) {
        self.held = None;
    }

    /// What a page with a blur is drawn into. `None`: the page has none.
    pub(crate) fn page(&self) -> Option<&Retained<MTLTexture>> {
        self.held.as_ref().map(|held| &held.page)
    }

    /// The blurred picture of `blur`.
    pub(crate) fn picture(&self, blur: &Blur) -> Option<&Retained<MTLTexture>> {
        self.held.as_ref().map(|held| &held.pair[blur.result()])
    }

    /// Blurs the region of `blur` in the page, between two passes. `None` when Metal gives no encoder.
    pub(crate) fn run(&self, commands: &MTLCommandBuffer, blur: &Blur) -> Option<()> {
        let (held, pipeline) = (self.held.as_ref()?, self.step.as_ref()?);
        let [x, y, width, height] = [blur.region.0, blur.region.1, blur.region.2, blur.region.3].map(|v| v as usize);
        let copy = commands.blit_encoder()?;
        // SAFETY: the region lies in the page, and `fit` made the texture as large. Both have one format.
        unsafe {
            let (from, to) = (MTLOrigin { x, y, z: 0 }, MTLOrigin { x: 0, y: 0, z: 0 });
            copy.copy(&held.page, 0, 0, from, MTLSize { width, height, depth: 1 }, &held.pair[0], 0, 0, to);
        }
        copy.end();
        for (index, step) in blur.steps().iter().enumerate() {
            run_step(commands, pipeline, &held.pair[index % 2], &held.pair[(index + 1) % 2], step)?;
        }
        Some(())
    }

    /// Copies the page to `target`, which is as large. `None` when Metal gives no encoder.
    pub(crate) fn show(&self, commands: &MTLCommandBuffer, target: &MTLTexture) -> Option<()> {
        let (held, pipeline) = (self.held.as_ref()?, self.step.as_ref()?);
        run_step(commands, pipeline, &held.page, target, &Step::copy((target.width() as u32, target.height() as u32)))
    }
}

fn run_step(
    commands: &MTLCommandBuffer,
    pipeline: &MTLRenderPipelineState,
    from: &MTLTexture,
    to: &MTLTexture,
    step: &Step,
) -> Option<()> {
    let pass = MTLRenderPassDescriptor::new();
    let color = pass.color_attachments().at(0);
    color.set_texture(Some(to));
    color.set_load_action(MTLLoadAction::DontCare);
    color.set_store_action(MTLStoreAction::Store);
    let encoder = commands.render_encoder(&pass)?;
    encoder.set_pipeline(pipeline);
    // SAFETY: the shader reads the numbers at 0 and a flat texture at 0, and makes the corners from their numbers.
    // The textures are at least as large as what each step fills.
    unsafe {
        encoder.set_scissor(MTLScissorRect { x: 0, y: 0, width: step.to.0 as usize, height: step.to.1 as usize });
        encoder.set_fragment_texture(Some(from), 0);
        encoder.set_fragment_bytes((&raw const step.numbers).cast(), size_of::<StepNumbers>(), 0);
        encoder.draw(MTLPrimitiveType::TriangleStrip, 0, 3, 1);
    }
    encoder.end();
    Some(())
}

/// The pipeline of a step, which replaces the pixels of its target.
fn pipeline(device: &MTLDevice, library: &MTLLibrary) -> io::Result<Retained<MTLRenderPipelineState>> {
    let function = |name: &str| {
        let found = library.function(&NSString::from_text(name));
        found.ok_or_else(|| io::Error::other(format!("no shader function {name}")))
    };
    let desc = MTLRenderPipelineDescriptor::new();
    desc.set_vertex_function(Some(&*function("vs_step")?));
    desc.set_fragment_function(Some(&*function("fs_step")?));
    desc.color_attachments().at(0).set_pixel_format(MTLPixelFormat::BGRA8Unorm);
    device.pipeline(&desc).map_err(|error| crate::renderer::metal_error("no pipeline for a blur", &error))
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{El, Slot, Ui, div, rgb, size, text};

    use crate::coretext::CoreText;
    use crate::renderer::Renderer;

    /// The pixel at `x`, `y` of a picture `width` pixels wide: blue, green, red and alpha.
    fn pixel(bytes: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        bytes.as_chunks::<4>().0[y * width + x]
    }

    /// What a Gaussian of `sigma` pixels makes of `row`, which goes on past its edges as in a mirror.
    fn blurred(row: &[f32], sigma: f32) -> Vec<f32> {
        let (reach, len) = ((4. * sigma).ceil() as i32, row.len() as i32);
        let weight = |x: i32| (-((x * x) as f32) / (2. * sigma * sigma)).exp();
        let sum: f32 = (-reach..=reach).map(weight).sum();
        let at = |x: i32| {
            let x = x.rem_euclid(2 * len);
            row[(if x < len { x } else { 2 * len - 1 - x }) as usize]
        };
        (0..len).map(|x| (-reach..=reach).map(|by| at(x + by) * weight(by)).sum::<f32>() / sum).collect()
    }

    /// Black bars on white, `wide` each, and what lies over them.
    fn bars(wide: f32) -> El {
        let bar = |n: u32| div().absolute().left(n as f32 * 2. * wide).top(0.).w(wide).h_full().bg(rgb(0x000000));
        (0..12).fold(div().size_full().bg(rgb(0xffffff)), |page, n| page.child(bar(n)))
    }

    fn glass(left: f32, top: f32, w: f32, h: f32, radius: f32) -> El {
        div().absolute().left(left).top(top).w(w).h(h).backdrop_blur(radius)
    }

    fn ui(page: El, w: f32, h: f32, scale: f32) -> Ui {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(w, h), scale, page);
        ui.prepare();
        ui
    }

    #[test]
    fn what_is_behind_a_box_is_blurred_by_its_radius_at_every_scale_and_nothing_around_it() {
        for (scale, radius) in [(1., 2.), (1., 6.), (1., 20.), (1.5, 4.), (2., 4.), (3., 12.)] {
            let ui = ui(bars(12.).child(glass(30., 10., 80., 40., radius)), 160., 60., scale);
            let px = |v: f32| (v * scale) as usize;
            let mut renderer = Renderer::new().unwrap();
            let bytes = renderer.capture(&ui, px(160.), px(60.)).unwrap();
            let row = |y: f32| -> Vec<f32> {
                (0..px(160.)).map(|x| f32::from(pixel(&bytes, px(160.), x, px(y))[1])).collect()
            };
            let (sharp, inside) = (row(5.), row(30.));
            let expected = blurred(&sharp[px(30.)..px(110.)], radius * scale);
            for (x, (got, sharp)) in inside.iter().zip(&sharp).enumerate() {
                let is_in = (px(30.)..px(110.)).contains(&x);
                let (expected, most) = if is_in { (expected[x - px(30.)], 7.) } else { (*sharp, 0.) };
                assert!(
                    (got - expected).abs() <= most,
                    "scale {scale}, radius {radius}, at {x}: {got} and not {expected}"
                );
            }
        }
    }

    #[test]
    fn a_blur_follows_the_corners_the_clip_and_the_opacity_and_lies_under_the_own_colour() {
        let half = || div().size_full().bg(rgb(0xffffff)).child(div().absolute().w(50.).h_full().bg(rgb(0x000000)));
        let draw = |page: El| {
            let ui = ui(page, 100., 60., 1.);
            let bytes = Renderer::new().unwrap().capture(&ui, 100, 60).unwrap();
            move |x: usize, y: usize| pixel(&bytes, 100, x, y)[1]
        };
        // The middle of the edge is black on the left and white on the right, and grey where it is blurred.
        let grey = |value: u8| (60..200).contains(&value);
        let round = draw(half().child(glass(20., 0., 60., 60., 10.).rounded(30.)));
        assert!(grey(round(48, 30)) && grey(round(52, 30)), "in the middle");
        assert_eq!((round(24, 3), round(75, 3)), (0, 255), "outside of the corners");
        let cut = div().absolute().left(0.).top(0.).w(100.).h(30.).overflow_hidden();
        let cut = draw(half().child(cut.child(glass(20., 0., 60., 60., 10.))));
        assert!(grey(cut(48, 15)));
        assert_eq!((cut(48, 45), cut(52, 45)), (0, 255), "below the clip");
        let faded = draw(half().child(glass(20., 0., 60., 60., 10.).opacity(0.5)));
        let full = draw(half().child(glass(20., 0., 60., 60., 10.)));
        assert!((i32::from(faded(48, 30)) - i32::from(full(48, 30)) / 2).abs() <= 1, "half of it over the black");
        let tinted = draw(half().child(glass(20., 0., 60., 60., 10.).bg(rgb(0xffffff).opacity(0.5))));
        assert!(
            (i32::from(tinted(48, 30)) - (i32::from(full(48, 30)) + 255) / 2).abs() <= 1,
            "its own colour is over it"
        );
        let covered = draw(half().child(glass(20., 0., 60., 60., 10.).child(div().size(60.).bg(rgb(0x808080)))));
        assert_eq!(covered(48, 30), 0x80, "a child is sharp");
    }

    #[test]
    fn a_turned_blur_shows_what_is_behind_it_where_that_lies() {
        let page = |degrees| ui(bars(12.).child(glass(30., 10., 80., 40., 4.).rotate(degrees)), 160., 60., 1.);
        let draw = |degrees| Renderer::new().unwrap().capture(&page(degrees), 160, 60).unwrap();
        let (upright, turned) = (draw(0.), draw(180.));
        for x in 45..95 {
            // The region of a turned box is a pixel larger on each side, so it is halved at other pixels.
            let [a, b] = [&upright, &turned].map(|bytes| pixel(bytes, 160, x, 30)[1]);
            assert!(a.abs_diff(b) <= 7, "at {x}: {a} and {b}");
        }
    }

    #[test]
    fn a_blur_over_a_blur_blurs_what_the_first_one_shows() {
        let page = || bars(8.).child(glass(10., 10., 80., 40., 4.).bg(rgb(0x2060ff).opacity(0.3)));
        let one = ui(page(), 120., 60., 1.);
        let two = ui(page().child(glass(40., 0., 60., 60., 6.)), 120., 60., 1.);
        let [below, bytes] = [one, two].map(|ui| Renderer::new().unwrap().capture(&ui, 120, 60).unwrap());
        let row = |bytes: &[u8]| -> Vec<f32> { (40..100).map(|x| f32::from(pixel(bytes, 120, x, 30)[2])).collect() };
        for (x, (got, expected)) in row(&bytes).into_iter().zip(blurred(&row(&below), 6.)).enumerate() {
            assert!((got - expected).abs() <= 8., "at {x}: {got} and not {expected}");
        }
    }

    #[test]
    fn only_a_page_with_a_blur_has_textures_for_it_and_its_frames_follow_the_window() {
        let slot = Slot::default();
        let mut ui = ui(bars(10.).child(glass(10., 10., 50., 30., 0.).slot(&slot)), 200., 100., 1.);
        let glass = slot.get().unwrap();
        let mut renderer = Renderer::new().unwrap();
        for (radius, opacity, shown) in
            [(0., 1., false), (8., 1., true), (8., 0., false), (8., 0.5, true), (0., 1., false)]
        {
            for (w, h, scale) in [(200., 100., 1.), (90., 60., 2.), (240., 120., 1.)] {
                ui.set_window(size(w, h), scale);
                ui.set_paint(glass, |p| (p.backdrop_blur, p.opacity) = (radius, opacity));
                ui.prepare();
                let (w, h) = ((w * scale) as usize, (h * scale) as usize);
                let drawn = renderer.capture(&ui, w, h).unwrap();
                assert_eq!(renderer.blurred.page().is_some(), shown, "radius {radius}, opacity {opacity}");
                let new = Renderer::new().unwrap().capture(&ui, w, h).unwrap();
                // The textures of the two have other sizes, so that a place between two texels may round another way.
                assert!(drawn.iter().zip(&new).all(|(a, b)| a.abs_diff(*b) <= 1), "radius {radius}, {w} by {h}");
            }
        }
    }

    #[test]
    fn a_text_has_the_colours_of_its_gradient_from_one_side_of_its_box_to_the_other() {
        let colours = (rgb(0xff0000), rgb(0x0000ff));
        let mut renderer = Renderer::new().unwrap();
        let page = div().size_full().bg(rgb(0xffffff));
        let mut ui = Ui::new(Box::new(CoreText::new(&renderer)), size(220., 70.), 1., page);
        let words = text("HHH\u{1f600}").absolute().left(10.).top(5.).w(200.).text_size(40.);
        ui.append(ui.root(), words.text_gradient(90., colours.0, colours.1));
        ui.prepare();
        let bytes = renderer.capture(&ui, 220, 70).unwrap();
        // The middle of each letter, which its atlas covers whole.
        let solid = |x: usize| (0..70).map(|y| pixel(&bytes, 220, x, y)).find(|p| p[1] == 0);
        let found: Vec<(usize, [u8; 4])> = (0..110).filter_map(|x| Some((x, solid(x)?))).collect();
        assert!(found.len() > 20, "{found:?}");
        for (x, [blue, _, red, _]) in found {
            let along = (x as f32 + 0.5 - 10.) / 200. * 255.;
            assert!((f32::from(blue) - along).abs() < 4. && (f32::from(red) + along - 255.).abs() < 4., "at {x}");
        }
        assert!(bytes.chunks(4).any(|p| p[2] > 200 && p[1] > 120 && p[0] < 120), "an emoji keeps its colours");
    }
}
