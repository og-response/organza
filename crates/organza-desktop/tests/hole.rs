//! What a round hole in an image looks like, as the renderer of the system draws it with no window.

use organza::{Color, El, Hole, Image, Ui, WindowOptions, div, img, point, rgb};
use organza_desktop::Headless;

const SIDE: usize = 120;
const BEHIND: Color = rgb(0x00ff00);

/// The pixels of a page of 120 by 120 points at twice as many pixels.
fn picture(build: impl FnOnce(&mut Ui) -> El) -> impl Fn(f32, f32) -> [u8; 3] {
    let options = WindowOptions { width: SIDE as f64, height: SIDE as f64, ..Default::default() };
    let mut app = Headless::new(&options, 2., |ui| {
        ui.set_bg(ui.root(), BEHIND);
        let el = build(ui);
        ui.append(ui.root(), el);
        Box::new(())
    })
    .expect("a headless app");
    let pixels = app.pixels().expect("pixels");
    move |x, y| {
        let i = ((y * 2.) as usize * SIDE * 2 + (x * 2.) as usize) * 4;
        [pixels[i + 2], pixels[i + 1], pixels[i]]
    }
}

/// An image of 100 by 100 pixels, each of which says in red and blue where it is.
fn places(ui: &mut Ui) -> organza::ImageId {
    let pixels: Vec<u8> = (0..100 * 100).flat_map(|i| [(i % 100 * 2) as u8, 0, (i / 100 * 2) as u8, 255]).collect();
    ui.add_image(Image::new(100, 100, pixels).unwrap())
}

fn with_hole(ui: &mut Ui, x: f32, y: f32, radius: f32) -> El {
    let slot = organza::Slot::default();
    let el = img(places(ui)).slot(&slot).absolute().left(10.).top(10.).size(100.);
    let id = ui.append(ui.root(), el).unwrap();
    ui.set_paint(id, |p| p.image.as_mut().unwrap().hole = Some(Hole { centre: point(x, y), radius }));
    div()
}

#[test]
fn a_hole_shows_what_is_behind_and_the_image_stays_where_it_was() {
    let whole = picture(|ui| img(places(ui)).absolute().left(10.).top(10.).size(100.));
    for (x, y, radius) in [(50., 50., 30.), (20., 85., 40.), (0., 0., 25.), (-20., 40., 50.), (50., 50., 0.)] {
        let holed = picture(|ui| with_hole(ui, x, y, radius));
        let (mut open, mut kept) = (0, 0);
        for i in 0..SIDE * SIDE {
            let at = ((i % SIDE) as f32, (i / SIDE) as f32);
            // From the middle of the pixel to the middle of the hole.
            let far = (at.0 + 0.25 - 10. - x).hypot(at.1 + 0.25 - 10. - y);
            if far < radius - 1. {
                assert_eq!(holed(at.0, at.1), [0, 255, 0], "{at:?} in the hole at {x}, {y}");
                open += 1;
            } else if far > radius + 1. || radius == 0. {
                let (now, before) = (holed(at.0, at.1), whole(at.0, at.1));
                let is_same = now.iter().zip(before).all(|(a, b)| a.abs_diff(b) <= 1);
                assert!(is_same, "{at:?} beside the hole at {x}, {y}: {now:?}, {before:?}");
                kept += 1;
            }
        }
        assert!((radius == 0. || open > 400) && kept > 4000, "{open} {kept}");
    }
}
