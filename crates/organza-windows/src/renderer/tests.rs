//! What the renderer draws, uploads and keeps.

mod blur;
mod fill;
pub(crate) mod lost;
pub(crate) mod window;

use std::cell::Cell;

use organza::text::FakeText;
use organza::{El, Glass, Icon, Image, Slot, div, icon, img, point, rgb, size, text};
use organza_shell::partial::How;

use super::layers::INSTANCE_SIZE;
use super::painter::Shortcuts;
use super::*;
use crate::sys::d3d::CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
use crate::text::Text;

thread_local! {
    /// What a renderer made on this thread takes for its settings.
    pub static SETTINGS: Cell<(bool, Redraw)> = const { Cell::new((false, Redraw::Whole)) };
}

/// The ways to draw what changed. The pages are small, so that most changes cover more than a small share of them.
const WAYS: [Redraw; 2] = [Redraw::Changes(Some((How::Pieces, 0.6))), Redraw::Changes(Some((How::Around, 0.9)))];

/// A renderer on the software rasterizer or a GPU, that draws what changed or all.
fn renderer_on(software: bool, redraw: Redraw) -> Renderer {
    SETTINGS.set((software, redraw));
    let renderer = Renderer::new().unwrap();
    SETTINGS.set((false, Redraw::Whole));
    renderer
}

/// What a renderer draws with, once it is there.
fn painter(renderer: &mut Renderer) -> &mut Painter {
    renderer.painter.get().unwrap()
}

#[test]
fn a_renderer_says_that_the_processor_draws_when_it_was_asked_to_or_there_is_no_gpu() {
    assert!(renderer_on(true, Redraw::Whole).is_software());
    assert_eq!(renderer_on(false, Redraw::Whole).is_software(), Gpu::new(false).unwrap().software);
}

#[test]
fn a_clip_cuts_a_box_and_a_box_without_a_clip_or_border_keeps_its_colour_and_its_soft_edge() {
    let root = div()
        .size_full()
        .child(div().absolute().left(2.).top(2.).w(40.).h(40.).rounded(10.).bg(rgb(0xff0000)))
        .child(
            div()
                .absolute()
                .left(50.)
                .top(0.)
                .w(20.)
                .h(40.)
                .overflow_hidden()
                .child(div().absolute().left(-30.).top(0.).w(100.).h(40.).bg(rgb(0x0000ff))),
        )
        .child(
            div().absolute().left(0.).top(50.).w(30.).h(30.).border(4.).border_color(rgb(0x00ff00)).bg(rgb(0xff0000)),
        );
    let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., root);
    ui.prepare();
    let mut renderer = Renderer::new().unwrap();
    let bytes = renderer.capture(&ui, 100, 100).unwrap();
    assert_eq!(pixel(&bytes, 100, 22, 22), [0x00, 0x00, 0xff, 0xff], "well inside the rounded box");
    assert_eq!(pixel(&bytes, 100, 2, 2), [255, 255, 255, 255], "the cut corner shows the page");
    let edge = pixel(&bytes, 100, 5, 4);
    assert!(
        edge != [255, 255, 255, 255] && edge != [0x00, 0x00, 0xff, 0xff],
        "a soft pixel on the corner curve: {edge:?}"
    );
    assert_eq!(pixel(&bytes, 100, 60, 20), [0xff, 0x00, 0x00, 0xff], "inside the clip");
    assert_eq!(pixel(&bytes, 100, 45, 20), [255, 255, 255, 255], "left of the clip");
    assert_eq!(pixel(&bytes, 100, 75, 20), [255, 255, 255, 255], "right of the clip");
    assert_eq!(pixel(&bytes, 100, 2, 65), [0x00, 0xff, 0x00, 0xff], "the border");
    assert_eq!(pixel(&bytes, 100, 15, 65), [0x00, 0x00, 0xff, 0xff], "inside the border");
}

/// A page like an app's: a background over the whole window, cards with
/// a border and no fill, filled cards with borders, at whole and
/// fractional places, in a clip, under a backdrop that is not opaque, at
/// three scales.
fn shortcut_page(backdrop: u32, alpha: f32) -> El {
    let mut root = div().size_full().bg(rgb(backdrop).opacity(alpha));
    for (n, (x, y)) in [(4., 4.), (60.5, 7.25), (10.3, 70.6), (90., 90.)].into_iter().enumerate() {
        let w = 40. + n as f32 * 7.5;
        root = root
            .child(
                div()
                    .absolute()
                    .left(x)
                    .top(y)
                    .w(w)
                    .h(36.5)
                    .rounded(2. + n as f32 * 3.)
                    .border(1. + n as f32 * 0.5)
                    .border_color(rgb(0x3060c0)),
            )
            .child(
                div()
                    .absolute()
                    .left(x + 3.)
                    .top(y + 45.)
                    .w(w - 6.)
                    .h(20.)
                    .rounded(4.)
                    .border(1.)
                    .border_color(rgb(0x202020).opacity(0.4))
                    .bg(rgb(0xf0e0d0)),
            );
    }
    root.child(
        div().absolute().left(120.).top(10.).w(30.).h(50.).overflow_hidden().child(
            div().absolute().left(-10.).top(-5.).w(60.).h(70.).rounded(6.).border(2.).border_color(rgb(0x00a000)),
        ),
    )
}

#[test]
fn the_shortcuts_change_no_pixel() {
    // Only the rasterizer has narrow shaders.
    let devices = [false, true].into_iter();
    let pages = [(0xfafafa, 1.), (0xfafafa, 0.5), (0x101418, 1.)];
    for (software, (backdrop, alpha)) in devices.flat_map(|software| pages.map(|page| (software, page))) {
        for scale in [1., 1.5, 2.] {
            let (w, h) = (160., 140.);
            let (pw, ph) = ((w * scale) as usize, (h * scale) as usize);
            let draw = |shortcuts: Shortcuts| {
                let mut renderer = renderer_on(software, Redraw::Whole);
                painter(&mut renderer).shortcuts = shortcuts;
                let mut ui = Ui::new(Box::new(FakeText::default()), size(w, h), scale, shortcut_page(backdrop, alpha));
                ui.prepare();
                renderer.capture(&ui, pw, ph).unwrap()
            };
            let none = Shortcuts { backdrop: false, shader: false, floor: false };
            let without = draw(none);
            for shortcuts in [
                Shortcuts { backdrop: true, ..none },
                Shortcuts { shader: true, ..none },
                Shortcuts { floor: true, ..none },
                Shortcuts::default(),
            ] {
                let with = draw(shortcuts);
                // Inside the window every byte is the same. A GPU may compute
                // the coverage of the background's outermost pixels a hair
                // under 1, so that the clear showed through by up to 1/255
                // there; drawn by the clear they are the background exactly.
                let mut inside = Vec::new();
                for (at, (a, b)) in with.chunks(4).zip(without.chunks(4)).enumerate() {
                    let (x, y) = (at % pw, at / pw);
                    let on_edge = x == 0 || y == 0 || x == pw - 1 || y == ph - 1;
                    let off_by_one = a.iter().zip(b).all(|(p, q)| p.abs_diff(*q) <= 1);
                    if a != b && !(on_edge && off_by_one) {
                        inside.push((x, y, a.to_vec(), b.to_vec()));
                    }
                }
                assert!(
                    inside.is_empty(),
                    "software {software}, {shortcuts:?}, backdrop {backdrop:06x} alpha {alpha} scale {scale}: {} pixels differ, \
                     the first (x, y, with, without): {:?}",
                    inside.len(),
                    &inside[..inside.len().min(8)]
                );
            }
        }
    }
}

/// Cards over a page of two colours, with shadows and what lies in them and over them.
fn cards_page() -> El {
    let card = |left: f32, w: f32| {
        div()
            .absolute()
            .left(left)
            .top(10.3)
            .w(w)
            .h(200.)
            .rounded(14.)
            .border(1.)
            .border_color(rgb(0xffffff).opacity(0.3))
            .bg(rgb(0x203040))
            .shadow(rgb(0).opacity(0.5), point(0., 3.), 14., 0.)
    };
    let inner = div().absolute().left(20.).top(30.).w(160.).h(140.).bg(rgb(0xf0e0d0));
    let across = div().absolute().left(140.).top(90.).w(120.).h(60.).bg(rgb(0x3060c0).opacity(0.5));
    div()
        .size_full()
        .bg_gradient(120., rgb(0x7030a0), rgb(0x3060c0))
        .child(card(10., 200.).child(inner))
        .child(card(219.5, 150.))
        .child(across)
}

#[test]
fn a_frame_without_what_lies_under_a_card_has_the_same_pixels() {
    for scale in [1.5, 2., 3.] {
        let (w, h) = (380., 220.);
        let draw = |floor: bool| {
            let mut renderer = renderer_on(true, Redraw::Whole);
            painter(&mut renderer).shortcuts = Shortcuts { floor, ..Shortcuts::default() };
            let mut ui = Ui::new(Box::new(FakeText::default()), size(w, h), scale, cards_page());
            ui.prepare();
            renderer.capture(&ui, (w * scale) as usize, (h * scale) as usize).unwrap()
        };
        let (with, without) = (draw(true), draw(false));
        let differ = with.iter().zip(&without).filter(|(a, b)| a.abs_diff(**b) > 1).count();
        assert_eq!(differ, 0, "scale {scale}");
        let exact = with.iter().zip(&without).filter(|(a, b)| a != b).count();
        assert!(exact * 1000 < with.len(), "{exact} bytes are off by one");
    }
}

/// The distance outside of a box around the centre, with `half` its size and `r` its corners.
fn outside_box(at: [f32; 2], half: [f32; 2], r: f32) -> f32 {
    let [x, y] = [at[0].abs() - half[0] + r, at[1].abs() - half[1] + r];
    x.max(0.).hypot(y.max(0.)) + x.max(y).min(0.) - r
}

#[test]
fn a_box_has_its_fill_its_border_and_its_corners_where_the_distance_says() {
    // Each box is in the middle of a cell.
    const CELL: [f32; 2] = [60., 40.];
    const HALF: [f32; 2] = [25., 15.];
    let boxes = |column: usize, row: usize| ([0., 3., 12.][column], [0., 1., 6.][row]);
    for scale in [1., 2., 3.] {
        let mut page = div().size_full();
        for (column, row) in (0..9).map(|n| (n % 3, n / 3)) {
            let (radius, border) = boxes(column, row);
            page = page.child(
                div()
                    .absolute()
                    .left(column as f32 * CELL[0] + CELL[0] / 2. - HALF[0])
                    .top(row as f32 * CELL[1] + CELL[1] / 2. - HALF[1])
                    .w(HALF[0] * 2.)
                    .h(HALF[1] * 2.)
                    .rounded(radius)
                    .border(border)
                    .border_color(rgb(0x0000ff))
                    .bg(rgb(0xff0000)),
            );
        }
        let whole = CELL.map(|side| side * 3.);
        let mut ui = Ui::new(Box::new(FakeText::default()), size(whole[0], whole[1]), scale, page);
        ui.prepare();
        let [w, h] = whole.map(|side| (side * scale) as usize);
        let bytes = Renderer::new().unwrap().capture(&ui, w, h).unwrap();
        for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
            let at = [(x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale];
            let (radius, border) = boxes((at[0] / CELL[0]) as usize, (at[1] / CELL[1]) as usize);
            let at = [at[0] % CELL[0] - CELL[0] / 2., at[1] % CELL[1] - CELL[1] / 2.];
            let covered = (0.5 - outside_box(at, HALF, radius) * scale).clamp(0., 1.);
            let inner = outside_box(at, HALF.map(|side| side - border), (radius - border).max(0.));
            let edge = if border > 0. { (0.5 + inner * scale).clamp(0., 1.) } else { 0. };
            // Blue, green and red over the white page.
            let expect = [edge, 0., 1. - edge].map(|c| (c * covered + 1. - covered) * 255.);
            let got = pixel(&bytes, w, x, y);
            assert!(
                expect.iter().zip(got).all(|(e, g)| (e - f32::from(g)).abs() <= 1.),
                "scale {scale}, radius {radius}, border {border}, at {x}, {y}: {got:?} and not {expect:?}"
            );
        }
    }
}

/// A page with a scrolled list of rows, cards with shadows and borders,
/// text and a small square that a spinner would be.
fn damage_page(list: &Slot, card: &Slot, square: &Slot, row: &Slot, label: &Slot) -> El {
    let mut rows = div().absolute().left(8.).top(8.).w(90.).h(110.).overflow_y_scroll().slot(list);
    for n in 0..30 {
        let mut item =
            div().h(9.5).bg(rgb(0x204060 + n * 0x030507)).rounded(2.).border(0.5).border_color(rgb(0x808080));
        if n == 3 {
            item = item.slot(row);
        }
        rows = rows.child(item);
    }
    div()
        .size_full()
        .bg(rgb(0xf4f2ee))
        .child(rows)
        .child(
            div()
                .absolute()
                .left(110.)
                .top(14.)
                .w(70.)
                .h(40.)
                .rounded(6.)
                .bg(rgb(0xffffff))
                .shadow(rgb(0x000000).opacity(0.3), point(0., 2.), 6., 0.)
                .slot(card)
                .child(text("Price 101.25").slot(label)),
        )
        .child(div().absolute().left(130.).top(90.).w(12.).h(12.).rounded(6.).bg(rgb(0x3060c0)).slot(square))
}

/// A page of what a node draws, each turned: a filled and bordered box, a
/// gradient, a shadow, an image, a text, and a box that cuts its child.
fn turned_page(ui: &mut Ui, degrees: f32) {
    let pixels: Vec<u8> =
        (0..64u32).flat_map(|i| [(i * 4) as u8, 255 - (i * 3) as u8, (i % 8 * 30) as u8, 255]).collect();
    let picture = ui.add_image(Image::new(8, 8, pixels).unwrap());
    let at = |x: f32, y: f32| div().absolute().left(x).top(y).w(40.).h(24.).rotate(degrees);
    let page = div()
        .size_full()
        .bg(rgb(0xf4f2ee))
        .child(at(12., 20.).rounded(5.).border(2.).border_color(rgb(0x3060c0)).bg(rgb(0xf0e0d0)))
        .child(at(76., 20.).bg_gradient(90., rgb(0xff0000), rgb(0x0000ff)))
        .child(at(140., 20.).bg(rgb(0xffffff)).shadow(rgb(0x000000).opacity(0.4), point(0., 2.), 6., 0.))
        .child(img(picture).absolute().left(12.).top(84.).w(40.).h(24.).rounded(4.).rotate(degrees))
        .child(at(76., 84.).child(text("Turn")))
        .child(
            at(140., 84.).overflow_hidden().child(div().absolute().left(-10.).top(6.).w(90.).h(60.).bg(rgb(0x30a060))),
        );
    ui.append(ui.root(), page);
}

fn turned_ui(scale: f32, degrees: f32) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 130.), scale, div().size_full());
    turned_page(&mut ui, degrees);
    ui.prepare();
    ui
}

/// Every pixel `a` has more than `off` away from `b`.
fn far(a: &[u8], b: &[u8], width: usize, off: u8) -> Vec<(usize, usize)> {
    let pixels = a.chunks(4).zip(b.chunks(4)).enumerate();
    pixels
        .filter(|(_, (a, b))| a.iter().zip(*b).any(|(p, q)| p.abs_diff(*q) > off))
        .map(|(at, _)| (at % width, at / width))
        .collect()
}

#[test]
fn a_half_turn_draws_each_box_upside_down_pixel_for_pixel() {
    for scale in [1., 2.] {
        let (w, h) = ((200. * scale) as usize, (130. * scale) as usize);
        let mut renderer = Renderer::new().unwrap();
        let upright = renderer.capture(&turned_ui(scale, 0.), w, h).unwrap();
        let turned = renderer.capture(&turned_ui(scale, 180.), w, h).unwrap();
        for (x, y) in [(12, 20), (76, 20), (12, 84), (140, 84)] {
            let s = scale as usize;
            let (x, y, bw, bh) = (x * s, y * s, 40 * s, 24 * s);
            for i in 0..bw {
                for j in 0..bh {
                    let a = pixel(&upright, w, x + i, y + j);
                    let b = pixel(&turned, w, x + bw - 1 - i, y + bh - 1 - j);
                    let same = a.iter().zip(&b).all(|(p, q)| p.abs_diff(*q) <= 2);
                    assert!(same, "scale {scale}, box at {x}, {y}, pixel {i}, {j}: {a:?} and {b:?}");
                }
            }
        }
    }
}

#[test]
fn a_software_adapter_draws_turned_nodes_as_the_gpu_path_does() {
    if Gpu::new(false).unwrap().software {
        eprintln!("not tested: this computer has no GPU to compare with");
        return;
    }
    for scale in [1., 1.5, 2.] {
        let (w, h) = ((200. * scale) as usize, (130. * scale) as usize);
        for degrees in [17., 45., 90., 251.] {
            let ui = turned_ui(scale, degrees);
            let draw = |software: bool| {
                let mut renderer = renderer_on(software, Redraw::Whole);
                renderer.capture(&ui, w, h).unwrap()
            };
            // The two round the place between two texels of the turned image each in its own way.
            let differ = far(&draw(true), &draw(false), w, 2);
            assert!(differ.is_empty(), "scale {scale}, {degrees} degrees: {:?}", &differ[..differ.len().min(8)]);
        }
    }
}

#[test]
fn a_box_of_no_width_in_a_turned_one_cuts_away_all_it_holds() {
    for (w, h) in [(0., 40.), (40., 0.), (0., 0.)] {
        for degrees in [17., 45., 90.] {
            let cut = div().absolute().left(20.).top(10.).w(w).h(h).overflow_hidden();
            let held = div().absolute().left(-20.).top(-20.).w(80.).h(80.).bg(rgb(0x000000));
            let turned = div().absolute().left(20.).top(20.).size(60.).rotate(degrees).child(cut.child(held));
            let page = div().size_full().bg(rgb(0xffffff)).child(turned);
            let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., page);
            ui.prepare();
            for software in [false, true] {
                let mut renderer = renderer_on(software, Redraw::Whole);
                let bytes = renderer.capture(&ui, 100, 100).unwrap();
                let least = bytes.iter().min().unwrap();
                assert_eq!(*least, 255, "{w} by {h}, {degrees} degrees, software {software}");
            }
        }
    }
}

/// The pixels `renderer` holds after it drew a frame offscreen.
fn last_frame(renderer: &mut Renderer) -> Vec<u8> {
    let texture = &renderer.offscreen.as_ref().unwrap().texture;
    renderer.painter.get().unwrap().gpu.read(texture, [0, 0, texture.width, texture.height]).unwrap()
}

#[test]
fn a_thin_cut_in_a_turned_box_leaves_no_more_than_its_width() {
    for (w, h) in [(0.05, 40.), (40., 0.05), (0.05, 0.05)] {
        for degrees in [17., 45., 90.] {
            let cut = div().absolute().left(20.).top(10.).w(w).h(h).overflow_hidden();
            let held = div().absolute().left(-20.).top(-20.).w(80.).h(80.).bg(rgb(0x000000));
            let turned = div().absolute().left(20.).top(20.).size(60.).rotate(degrees).child(cut.child(held));
            let page = div().size_full().bg(rgb(0xffffff)).child(turned);
            let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., page);
            ui.prepare();
            for software in [false, true] {
                let mut renderer = renderer_on(software, Redraw::Whole);
                let bytes = renderer.capture(&ui, 100, 100).unwrap();
                let least = *bytes.iter().min().unwrap();
                // A twentieth of a pixel, and one step of rounding.
                assert!(least >= 241, "{w} by {h}, {degrees} degrees, software {software}: {least}");
            }
        }
    }
}

#[test]
fn what_fades_into_its_clip_from_outside_of_it_leaves_no_trail() {
    WAYS.into_iter().for_each(what_fades_into_its_clip_from_outside_of_it_leaves_no_trail_in);
}

fn what_fades_into_its_clip_from_outside_of_it_leaves_no_trail_in(way: Redraw) {
    let square = r#"<svg viewBox="0 0 8 8"><rect width="8" height="8"/></svg>"#;
    for mask in [true, false] {
        for degrees in [45., 90., 200.] {
            let page = |renderer: &Renderer, color: u32| {
                let text = Box::new(Text::new(renderer));
                let mut ui = Ui::new(text, size(200., 200.), 1., div().size_full().bg(rgb(0xffffff)));
                let id = ui.add_icon(Icon::from_svg(square).unwrap());
                // Its right edge is the left edge of the clip.
                let ink = if mask {
                    icon(id).size(8.).left(-40.).top(36.).scale(9.).text_color(rgb(color))
                } else {
                    div().size(72.).left(-72.).top(4.).bg(rgb(color))
                };
                let clip = div().absolute().left(100.).top(0.).w(90.).h(80.).overflow_hidden();
                let turned = div().absolute().left(10.).top(60.).w(190.).h(80.).rotate(degrees);
                ui.append(ui.root(), turned.child(clip.child(ink.absolute())));
                ui.prepare();
                ui
            };
            let mut renderer = renderer_on(true, way);
            let mut ui = page(&renderer, 0x000000);
            let clip = ui.children(ui.children(ui.root())[0])[0];
            let ink = ui.children(clip)[0];
            for color in [0x000000, 0xd02020, 0x2020d0] {
                ui.set_paint(ink, |p| {
                    if mask {
                        p.text_color = Some(rgb(color));
                    } else {
                        p.bg = rgb(color);
                    }
                });
                ui.prepare();
                renderer.draw_offscreen(&ui, 200, 200).unwrap();
                let mut fresh = renderer_on(true, Redraw::Whole);
                let whole = page(&fresh, color);
                let whole = fresh.capture(&whole, 200, 200).unwrap();
                // At 90 degrees the edge of a box is on the pixel grid.
                let fades = mask || degrees != 90.;
                assert_eq!(whole.iter().any(|&v| v != 255), fades, "mask {mask}, {degrees} degrees");
                let differ = far(&last_frame(&mut renderer), &whole, 200, 0);
                assert!(differ.is_empty(), "mask {mask}, {degrees} degrees, {color:x}: {} pixels", differ.len());
            }
            assert_eq!(painter(&mut renderer).partial_frames, 2, "mask {mask}, {degrees} degrees");
        }
    }
}

#[test]
fn an_enlarged_icon_that_turns_leaves_no_trail() {
    WAYS.into_iter().for_each(an_enlarged_icon_that_turns_leaves_no_trail_in);
}

fn an_enlarged_icon_that_turns_leaves_no_trail_in(way: Redraw) {
    let square = r#"<svg viewBox="0 0 8 8"><rect width="8" height="8"/></svg>"#;
    // The icon is enlarged by its own transform, or by that of the box around it.
    for own in [true, false] {
        for zoom in [5., 9.] {
            let page = |renderer: &Renderer, degrees: f32| {
                let text = Box::new(Text::new(renderer));
                let mut ui = Ui::new(text, size(200., 200.), 1., div().size_full().bg(rgb(0xffffff)));
                let id = ui.add_icon(Icon::from_svg(square).unwrap());
                let picture = icon(id).size(8.).text_color(rgb(0x202020));
                let place = |el: El| el.absolute().left(96.).top(96.).scale(zoom);
                let el = if own {
                    place(picture).rotate(degrees)
                } else {
                    place(div().w(8.).h(8.)).child(picture.rotate(degrees))
                };
                ui.append(ui.root(), el);
                ui.prepare();
                ui
            };
            let mut renderer = renderer_on(true, way);
            let mut ui = page(&renderer, 1.);
            let outer = ui.children(ui.root())[0];
            let turning = if own { outer } else { ui.children(outer)[0] };
            for degrees in [1., 46., 91., 20., 60., 5.] {
                ui.set_paint(turning, |p| p.transform.rotate = degrees);
                ui.prepare();
                renderer.draw_offscreen(&ui, 200, 200).unwrap();
                let mut fresh = renderer_on(true, Redraw::Whole);
                let whole = page(&fresh, degrees);
                let whole = fresh.capture(&whole, 200, 200).unwrap();
                let differ = far(&last_frame(&mut renderer), &whole, 200, 0);
                assert!(differ.is_empty(), "own {own}, zoom {zoom}, {degrees} degrees: {} pixels", differ.len());
            }
            assert_eq!(painter(&mut renderer).partial_frames, 5);
        }
    }
}

#[test]
fn turning_nodes_leave_no_trail_and_repaint_only_around_them() {
    WAYS.into_iter().for_each(turning_nodes_leave_no_trail_and_repaint_only_around_them_in);
}

fn turning_nodes_leave_no_trail_and_repaint_only_around_them_in(way: Redraw) {
    for scale in [1., 1.5] {
        let (w, h) = ((200. * scale) as usize, (130. * scale) as usize);
        let mut ui = turned_ui(scale, 0.);
        let nodes = ui.children(ui.children(ui.root())[0]);
        let mut renderer = renderer_on(true, way);
        for step in 0..30 {
            let turning = nodes[step % nodes.len()];
            // In the end each node goes back to 0, away from it, and back.
            let degrees = if step < 12 { step as f32 * 37. } else { (step / 6 % 2) as f32 * 90. };
            ui.set_paint(turning, |p| p.transform.rotate = degrees);
            ui.prepare();
            renderer.draw_offscreen(&ui, w, h).unwrap();
            let whole = renderer_on(true, Redraw::Whole).capture(&ui, w, h).unwrap();
            let differ = far(&last_frame(&mut renderer), &whole, w, 0);
            assert!(differ.is_empty(), "scale {scale} step {step}: {:?}", &differ[..differ.len().min(8)]);
        }
        // The first frame is whole, and so is the first that turns each of
        // the six nodes, as its paint gets draw calls of its own.
        assert_eq!(painter(&mut renderer).partial_frames, 30 - 1 - 6);
    }
}

#[test]
fn frames_drawn_over_the_damage_equal_whole_frames() {
    WAYS.into_iter().for_each(frames_drawn_over_the_damage_equal_whole_frames_in);
}

fn frames_drawn_over_the_damage_equal_whole_frames_in(way: Redraw) {
    for scale in [1., 1.5] {
        let (w, h) = (200., 130.);
        let (pw, ph) = ((w * scale) as usize, (h * scale) as usize);
        let slots: Vec<Slot> = (0..5).map(|_| Slot::default()).collect();
        let mut ui = Ui::new(
            Box::new(FakeText::default()),
            size(w, h),
            scale,
            damage_page(&slots[0], &slots[1], &slots[2], &slots[3], &slots[4]),
        );
        let mut renderer = renderer_on(true, way);
        let [list, card, square, row, label] = [0, 1, 2, 3, 4].map(|k| slots[k].get().unwrap());
        for step in 0..14 {
            match step {
                1 => ui.set_bg(row, rgb(0xc03020)),
                2 => ui.scroll_to(list, 13.5),
                3 => ui.scroll_to(list, 40.),
                4 => ui.set_paint(square, |p| p.bg = rgb(0x30c060)),
                5 => ui.set_text(label, "Price 99.5"),
                6 => ui.set_paint(card, |p| p.opacity = 0.5),
                7 => ui.set_style(square, |s| s.inset.left = organza::style::LengthPercentageAuto::Length(150.)),
                8 => ui.set_paint(card, |p| p.shadows = Default::default()),
                9 => ui.set_style(card, |s| s.size.width = organza::style::Dimension::Length(60.)),
                10 => ui.set_style(square, |s| s.display = organza::style::Display::None),
                12 => ui.scroll_to(list, 0.),
                _ => {}
            }
            ui.prepare();
            renderer.draw_offscreen(&ui, pw, ph).unwrap();
            let drawn = last_frame(&mut renderer);
            let whole = renderer_on(true, Redraw::Whole).capture(&ui, pw, ph).unwrap();
            let differ = far(&drawn, &whole, pw, 0);
            assert!(
                differ.is_empty(),
                "scale {scale} step {step}: {} pixels differ, first {:?}",
                differ.len(),
                &differ[..differ.len().min(8)]
            );
        }
        assert!(
            painter(&mut renderer).partial_frames >= 8,
            "only {} frames were partial",
            painter(&mut renderer).partial_frames
        );
    }
}

/// Numbers that look random, the same in every run: each is below what it is asked with.
fn numbers(mut x: u64) -> impl FnMut(u32) -> u32 {
    move |below| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % u64::from(below)) as u32
    }
}

/// A node with a look and a place that `next` picks.
fn any_box(next: &mut impl FnMut(u32) -> u32) -> El {
    let el = div().absolute().left(next(180) as f32).top(next(110) as f32).w(4. + next(50) as f32);
    let el = el.h(4. + next(30) as f32).rounded(next(9) as f32).bg(rgb(next(0x100_0000)).opacity(0.3 + next(3) as f32));
    match next(6) {
        0 => el.border(1. + next(3) as f32).border_color(rgb(next(0x100_0000))),
        1 => el.shadow(rgb(0).opacity(0.4), point(0., 2.), next(8) as f32, 0.),
        2 => el.rotate(next(360) as f32),
        3 => el.overflow_hidden().child(div().size(30.).left(next(20) as f32).bg(rgb(next(0x100_0000)))),
        4 => el.child(text(format!("{}", next(10_000)))),
        _ => el,
    }
}

/// Changes up to three things of a page whose first child is a list that scrolls.
fn change(ui: &mut Ui, next: &mut impl FnMut(u32) -> u32) {
    let nodes = ui.children(ui.root());
    for _ in 0..next(4) {
        let list = nodes[0];
        let rows = ui.children(list);
        let row = rows[next(rows.len() as u32) as usize];
        let node = nodes[next(nodes.len() as u32) as usize];
        match next(12) {
            0..=2 => ui.scroll_to(list, next(400) as f32 / 2.),
            // As in a virtual list: rows go at one end and come at the other while it scrolls.
            9 | 10 => {
                let by = 1 + next(3);
                for _ in 0..by {
                    ui.remove(ui.children(list)[0]);
                    let any = list_row(next(1000), next);
                    ui.append(list, any);
                }
                ui.scroll_to(list, next(400) as f32 / 2.);
            }
            11 => {
                ui.remove(row);
                let any = list_row(next(1000), next);
                ui.insert(list, next(rows.len() as u32) as usize, any);
            }
            3 => ui.set_bg(row, rgb(next(0x100_0000))),
            4 if node != list => ui.set_paint(node, |p| p.transform.rotate = next(4) as f32 * 30.),
            5 if node != list => ui.set_paint(node, |p| p.opacity = next(5) as f32 / 4.),
            6 if node != list => ui.set_bg(node, rgb(next(0x100_0000))),
            7 if node != list && ui.children(ui.root()).contains(&node) => ui.remove(node),
            _ => {
                let any = any_box(next);
                ui.append(ui.root(), any);
            }
        }
    }
}

/// The row `n` of a list. Most rows are layers of their own.
fn list_row(n: u32, next: &mut impl FnMut(u32) -> u32) -> El {
    let row = div().h(9.5).bg(rgb(0x204060 + n * 0x030507)).rounded(2.);
    let row = if n.is_multiple_of(3) { row.child(text(format!("Row {n}"))) } else { row };
    if next(4) > 0 { row.layer() } else { row }
}

/// A page that [`change`] changes, `scale` device pixels to a logical one.
fn any_page(scale: f32, next: &mut impl FnMut(u32) -> u32) -> Ui {
    let rows: Vec<El> = (0..40).map(|n| list_row(n, next)).collect();
    let list = div().absolute().left(8.).top(8.).w(120.).h(100.).overflow_y_scroll().children(rows);
    let page = div().size_full().bg(rgb(0xf4f2ee)).child(list).children((0..5).map(|_| any_box(next)));
    Ui::new(Box::new(FakeText::default()), size(200., 130.), scale, page)
}

#[test]
fn whatever_changes_a_frame_over_the_last_one_equals_a_whole_frame() {
    // Between two texels of a blurred picture a place may round another way in a texture of another size.
    for (blurred, off) in [(false, 0), (true, 1)] {
        whatever_changes_a_frame_over_the_last_one_equals_a_whole_frame_in(blurred, off);
    }
}

fn whatever_changes_a_frame_over_the_last_one_equals_a_whole_frame_in(blurred: bool, off: u8) {
    let mut fresh = renderer_on(true, Redraw::Whole);
    for (seed, way) in (1..=12).flat_map(|seed| WAYS.map(|way| (seed, way))) {
        let mut next = numbers(0x9E37_79B9_7F4A_7C15 ^ seed);
        let scale = [1., 1.25, 1.5][seed as usize % 3];
        let (w, h) = ((200. * scale) as usize, (130. * scale) as usize);
        let mut ui = any_page(scale, &mut next);
        if blurred {
            let glass = |left: f32, top: f32| div().absolute().left(left).top(top).w(50.).h(40.).backdrop_blur(3.);
            ui.append(ui.root(), glass(20., 15.).rounded(9.).bg(rgb(0xffffff).opacity(0.2)));
            ui.append(ui.root(), glass(55., 40.));
        }
        let mut renderer = renderer_on(true, way);
        for step in 0..25 {
            change(&mut ui, &mut next);
            ui.prepare();
            renderer.draw_offscreen(&ui, w, h).unwrap();
            let differ = far(&last_frame(&mut renderer), &fresh.capture(&ui, w, h).unwrap(), w, off);
            assert!(
                differ.is_empty(),
                "{way:?}, blurred {blurred}, seed {seed}, step {step}: {:?}",
                &differ[..differ.len().min(8)]
            );
        }
        assert!(painter(&mut renderer).partial_frames > 5, "{way:?}, seed {seed}: too few frames were partial");
    }
}

#[test]
fn an_opaque_background_over_the_whole_window_becomes_the_clear() {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(50., 40.), 2., shortcut_page(0x204060, 1.));
    ui.prepare();
    assert_eq!(ui.backdrop(100, 80), Some(0xff60_4020), "the page's background");
    assert_eq!(ui.backdrop(102, 80), None, "a target wider than the quad");
    let mut ui = Ui::new(Box::new(FakeText::default()), size(50., 40.), 2., shortcut_page(0x204060, 0.5));
    ui.prepare();
    assert_eq!(ui.backdrop(100, 80), None, "a background that is not opaque");
}

#[test]
fn images_added_and_removed_every_frame_are_drawn_and_given_back() {
    let mut renderer = Renderer::new().unwrap();
    let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 2.), 1., div());
    let mut live = std::collections::VecDeque::new();
    for frame in 0..40u8 {
        let id = ui.add_image(Image::new(1, 1, vec![frame, 0, 0, 255]).unwrap());
        ui.append(ui.root(), img(id).w(1.).h(1.).absolute().left(f32::from(frame % 10)).top(0.));
        live.push_back(id);
        if live.len() > 3 {
            ui.remove_image(live.pop_front().unwrap());
        }
        ui.prepare();
        let bytes = renderer.capture(&ui, 10, 2).unwrap();
        assert!(painter(&mut renderer).images.len() <= 3, "frame {frame}: the images on the page and no others");
        if frame > 0 {
            assert_eq!(
                pixel(&bytes, 10, usize::from(frame - 1) % 10, 0),
                [0, 0, frame - 1, 255],
                "frame {frame}: the newest image but one"
            );
        }
    }
}

#[test]
fn an_atlas_change_uploads_no_image_and_the_images_and_letters_still_draw() {
    let mut renderer = Renderer::new().unwrap();
    let mut ui = Ui::new(Box::new(Text::new(&renderer)), size(40., 30.), 1., div().size_full());
    ui.append(ui.root(), text("M\u{1f600}").absolute().left(2.).top(4.).text_color(rgb(0x000000)));
    for n in 0..5u8 {
        let id = ui.add_image(Image::new(1, 1, vec![n * 40, 10, 200, 255]).unwrap());
        ui.append(ui.root(), img(id).w(1.).h(1.).absolute().left(f32::from(n)).top(0.));
    }
    let draw = |renderer: &mut Renderer, ui: &mut Ui| {
        ui.prepare();
        renderer.capture(ui, 40, 30).unwrap()
    };
    let first = draw(&mut renderer, &mut ui);
    assert_eq!(pixel(&first, 40, 3, 0), [200, 10, 120, 255]);
    let below = || first[40 * 4 * 2..].chunks(4);
    assert!(below().any(|p| p[..3].iter().all(|&c| c < 90)), "the letter is black");
    assert!(below().any(|p| p[2] > 200 && p[0] < 120), "the emoji is yellow");
    assert_eq!(painter(&mut renderer).images.uploads, 5);
    let (mask, colour) = renderer.atlases();
    let after = |renderer: &mut Renderer, ui: &mut Ui| {
        assert_eq!(draw(renderer, ui), first);
        assert_eq!(painter(renderer).images.uploads, 5, "no image is uploaded again");
    };
    mask.borrow_mut().allocate(10, 10);
    after(&mut renderer, &mut ui);
    after(&mut renderer, &mut ui);
    colour.borrow_mut().allocate(10, 10);
    after(&mut renderer, &mut ui);
    for atlas in [&mask, &colour] {
        let before = atlas.borrow().size();
        atlas.borrow_mut().allocate(600, 600);
        assert!(atlas.borrow().size() > before, "it is another texture");
        after(&mut renderer, &mut ui);
    }
}

#[test]
fn sixteen_thousand_images_alive_at_once_draw_right_with_no_error() {
    const SIDE: usize = 128;
    const COUNT: usize = 16_000;
    let mut renderer = Renderer::new().unwrap();
    let colour = |n: usize| [(n % 251) as u8, (n / 251 % 251) as u8, 77, 255];
    let mut ui = Ui::new(Box::new(FakeText::default()), size(SIDE as f32, SIDE as f32), 1., div());
    for n in 0..COUNT {
        let id = ui.add_image(Image::new(1, 1, colour(n).to_vec()).unwrap());
        let (x, y) = ((n % SIDE) as f32, (n / SIDE) as f32);
        ui.append(ui.root(), img(id).w(1.).h(1.).absolute().left(x).top(y));
    }
    ui.prepare();
    let bytes = renderer.capture(&ui, SIDE, SIDE).unwrap();
    assert_eq!(painter(&mut renderer).images.len(), COUNT);
    for n in [0, 1, 127, 128, 5_000, COUNT - 1] {
        let [r, g, b, a] = colour(n);
        assert_eq!(pixel(&bytes, SIDE, n % SIDE, n / SIDE), [b, g, r, a], "image {n}");
    }
    assert_eq!(pixel(&bytes, SIDE, 0, COUNT / SIDE + 1), [255, 255, 255, 255], "below the last row");
}

/// A UI whose root holds one cached layer of `quads` red quads, and the
/// slots of the quads and of the layer. The UI is prepared once.
fn layered(quads: usize) -> (Ui, Vec<Slot>, Slot) {
    let quad_slots: Vec<Slot> = (0..quads).map(|_| Slot::default()).collect();
    let layer_slot = Slot::default();
    let mut layer = div().layer().slot(&layer_slot);
    for slot in &quad_slots {
        layer = layer.child(div().h(2.).bg(rgb(0xff0000)).slot(slot));
    }
    let root = div().size_full().child(layer);
    let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., root);
    ui.prepare();
    (ui, quad_slots, layer_slot)
}

/// The first live layer that is not the root.
fn cached_layer(ui: &Ui) -> u32 {
    (1..ui.layer_slots() as u32).find(|&l| ui.layer_live(l)).expect("a cached layer")
}

/// The bytes of a layer's buffer, if it has one.
fn capacity(renderer: &mut Renderer, layer: u32) -> Option<usize> {
    painter(renderer).layers.get(layer).buffer.as_ref().map(|b| b.size)
}

/// Prepares and captures `frames` frames, each one after the last.
fn run(renderer: &mut Renderer, ui: &mut Ui, frames: usize) {
    for _ in 0..frames {
        ui.prepare();
        renderer.capture(ui, 100, 100).unwrap();
    }
}

/// The BGRA bytes of the pixel at (x, y) of a `width` pixel wide capture.
fn pixel(bytes: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    let at = (y * width + x) * 4;
    [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
}

#[test]
fn renderers_made_on_several_threads_at_once_each_capture_a_page() {
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    let mut renderer = Renderer::new().unwrap();
                    let (ui, _, _) = layered(3);
                    let bytes = renderer.capture(&ui, 100, 100).unwrap();
                    assert_eq!(bytes.len(), 100 * 100 * 4);
                    assert_eq!(pixel(&bytes, 100, 50, 0), [0x00, 0x00, 0xff, 0xff], "the red quad");
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
    });
}

#[test]
fn a_layer_that_does_not_change_is_uploaded_once() {
    let mut renderer = Renderer::new().unwrap();
    let (mut ui, _, _) = layered(3);
    run(&mut renderer, &mut ui, 1);
    let uploads = painter(&mut renderer).layers.uploads;
    run(&mut renderer, &mut ui, 8);
    assert_eq!(painter(&mut renderer).layers.uploads, uploads);
}

#[test]
fn a_new_buffer_gets_every_instance() {
    let mut renderer = Renderer::new().unwrap();
    let (mut ui, _, _) = layered(3);
    run(&mut renderer, &mut ui, 1);
    assert_eq!(painter(&mut renderer).layers.written_bytes, 3 * INSTANCE_SIZE);
}

#[test]
fn a_patch_writes_only_the_bytes_of_its_instance() {
    let mut renderer = Renderer::new().unwrap();
    let (mut ui, quads, _) = layered(4000);
    run(&mut renderer, &mut ui, 1);
    painter(&mut renderer).layers.written_bytes = 0;
    ui.set_bg(quads[1].get().unwrap(), rgb(0x00ff00));
    run(&mut renderer, &mut ui, 1);
    assert_eq!(painter(&mut renderer).layers.written_bytes, INSTANCE_SIZE);
}

#[test]
fn pictures_after_partial_copies_equal_a_new_renderers_picture() {
    let mut renderer = Renderer::new().unwrap();
    let (mut ui, quads, _) = layered(4);
    for step in 0..12u32 {
        ui.set_bg(quads[step as usize % 4].get().unwrap(), rgb(step * 0x111111));
        if step % 3 == 2 {
            continue;
        }
        ui.prepare();
        let partial = renderer.capture(&ui, 100, 100).unwrap();
        let whole = Renderer::new().unwrap().capture(&ui, 100, 100).unwrap();
        assert!(partial == whole, "step {step}");
    }
}

#[test]
fn a_layer_that_changes_keeps_one_buffer_that_fits_it() {
    let mut renderer = Renderer::new().unwrap();
    let (mut ui, quads, _) = layered(3);
    for step in 0..12u32 {
        ui.set_bg(quads[0].get().unwrap(), rgb(step * 0x0a0a0a));
        run(&mut renderer, &mut ui, 1);
    }
    assert_eq!(capacity(&mut renderer, cached_layer(&ui)), Some((3 * INSTANCE_SIZE).next_power_of_two()));
}

#[test]
fn a_layer_that_grew_gets_a_larger_buffer() {
    let mut renderer = Renderer::new().unwrap();
    let (mut ui, _, layer_slot) = layered(3);
    run(&mut renderer, &mut ui, 1);
    let layer = cached_layer(&ui);
    let before = capacity(&mut renderer, layer);
    let parent = layer_slot.get().unwrap();
    for _ in 0..40 {
        ui.append(parent, div().h(2.).bg(rgb(0x00ff00)));
    }
    run(&mut renderer, &mut ui, 1);
    assert!(capacity(&mut renderer, layer) > before);
    assert_eq!(capacity(&mut renderer, layer), Some((43 * INSTANCE_SIZE).next_power_of_two()));
}

#[test]
fn a_window_at_rest_holds_no_layer_buffer_and_the_next_frame_is_the_same() {
    let mut renderer = Renderer::new().unwrap();
    let (mut ui, quads, _) = layered(4000);
    run(&mut renderer, &mut ui, 2);
    ui.trim_memory(Trim::Idle);
    renderer.trim(Trim::Idle);
    assert_eq!(painter(&mut renderer).layers.held(), (0, 0));
    ui.set_bg(quads[1].get().unwrap(), rgb(0x00ff00));
    ui.prepare();
    let after = renderer.capture(&ui, 100, 100).unwrap();
    let new = Renderer::new().unwrap().capture(&ui, 100, 100).unwrap();
    assert!(after == new, "a change after the rest is drawn");
}

#[test]
fn a_removed_layer_releases_its_buffer() {
    let mut renderer = Renderer::new().unwrap();
    let (mut ui, _, layer_slot) = layered(3);
    run(&mut renderer, &mut ui, 2);
    let layer = cached_layer(&ui);
    assert!(capacity(&mut renderer, layer).is_some());
    ui.remove(layer_slot.get().unwrap());
    run(&mut renderer, &mut ui, 1);
    assert!(!ui.layer_live(layer));
    assert!(capacity(&mut renderer, layer).is_none());
}

#[test]
fn a_layer_that_became_much_smaller_gets_a_smaller_buffer() {
    let mut renderer = Renderer::new().unwrap();
    let (mut ui, quads, _) = layered(40);
    run(&mut renderer, &mut ui, 1);
    for slot in &quads[1..] {
        ui.remove(slot.get().unwrap());
    }
    run(&mut renderer, &mut ui, 1);
    let layer = cached_layer(&ui);
    let bytes = std::mem::size_of_val(ui.layer_instances(layer).0);
    assert_eq!(capacity(&mut renderer, layer), Some(bytes.max(64).next_power_of_two()));
}

#[test]
fn capture_of_an_empty_size_is_empty_and_not_an_error() {
    let mut renderer = Renderer::new().unwrap();
    let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
    ui.prepare();
    assert!(renderer.capture(&ui, 0, 10).unwrap().is_empty());
    assert!(renderer.capture(&ui, 10, 0).unwrap().is_empty());
}

#[test]
fn capture_above_the_largest_texture_is_invalid_input() {
    let mut renderer = Renderer::new().unwrap();
    let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
    ui.prepare();
    let largest = painter(&mut renderer).gpu.largest;
    let Err(err) = renderer.capture(&ui, largest + 1, 1) else { panic!("an error") };
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn a_red_quad_is_captured_red_in_bgra() {
    let mut renderer = Renderer::new().unwrap();
    let root = div().size_full().child(div().w(10.).h(10.).bg(rgb(0xff0000)));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(20., 20.), 1., root);
    ui.prepare();
    let bytes = renderer.capture(&ui, 20, 20).unwrap();
    assert_eq!(pixel(&bytes, 20, 5, 5), [0, 0, 255, 255]);
    assert_eq!(pixel(&bytes, 20, 15, 15), [255, 255, 255, 255]);
}

#[test]
fn an_image_is_uploaded_once_and_dropped_when_removed() {
    let mut renderer = Renderer::new().unwrap();
    let image = Image::new(2, 2, vec![255; 16]).unwrap();
    let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
    let id = ui.add_image(image);
    ui.append(ui.root(), img(id).w(10.).h(10.));
    for _ in 0..3 {
        ui.prepare();
        renderer.capture(&ui, 10, 10).unwrap();
    }
    assert_eq!(painter(&mut renderer).images.uploads, 1);
    assert_eq!(painter(&mut renderer).images.len(), 1);
    ui.remove_image(id);
    ui.prepare();
    renderer.capture(&ui, 10, 10).unwrap();
    assert_eq!(painter(&mut renderer).images.len(), 0);
}

#[test]
fn only_a_gpu_is_kept_from_starting_threads() {
    for asked in [true, false] {
        let gpu = Gpu::new(asked).unwrap();
        // SAFETY: the call takes nothing.
        let flags = unsafe { gpu.device.GetCreationFlags() };
        let kept = flags & CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS != 0;
        assert_eq!(kept, !gpu.software, "the rasterizer was asked for: {asked}");
    }
}

#[test]
fn a_picture_leaves_neither_its_target_nor_its_images_bound() {
    let mut renderer = Renderer::new().unwrap();
    let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
    let id = ui.add_image(Image::new(2, 2, vec![255; 16]).unwrap());
    ui.append(ui.root(), img(id).w(10.).h(10.));
    ui.prepare();
    renderer.capture(&ui, 10, 10).unwrap();
    let (mut target, mut image) = (std::ptr::null_mut(), std::ptr::null_mut());
    let context = &painter(&mut renderer).gpu.context;
    // SAFETY: each call writes one pointer, or null.
    unsafe {
        context.OMGetRenderTargets(1, &mut target, std::ptr::null_mut());
        context.PSGetShaderResources(2, 1, &mut image);
    }
    assert!(target.is_null(), "the target");
    assert!(image.is_null(), "the image");
}

#[test]
fn a_glyph_kind_draws_nothing_and_causes_no_error() {
    let mut renderer = Renderer::new().unwrap();
    let mut ui = Ui::new(Box::new(FakeText::default()), size(20., 20.), 1., div());
    ui.prepare();
    let bytes = renderer.capture(&ui, 20, 20).unwrap();
    assert!(bytes.iter().all(|&b| b == 0 || b == 255));
}

// 65aeb3d: a draw call asked for more instances than the layer had uploaded.
#[test]
fn a_draw_range_is_the_part_of_it_that_was_uploaded() {
    let mut next = numbers(0x2545_F491_4F6C_DD1D);
    for _ in 0..2000 {
        let (start, len, count) = (next(50), next(50), next(50));
        let want = (start < count && len > 0).then(|| (start, len.min(count - start)));
        assert_eq!(organza_shell::calls::clamp_range(start, len, count), want, "range {start}+{len} of {count}");
    }
}
