//! Shapes that share an upright edge, as the renderer of the system draws them with no window.

use organza::{WindowOptions, canvas, div, point, rgb};
use organza_desktop::Headless;

const WIDE: usize = 600;

/// How many pixels in the middle row of a band have another colour than most: those that no piece fills, and those that two
/// pieces fill. The pieces are `step` wide from `left` on, and a pixel of the page is `scale` pixels of the screen.
fn seams(left: f32, step: f32, scale: f64) -> usize {
    let options = WindowOptions { width: WIDE as f64, height: 20., ..Default::default() };
    let mut app = Headless::new(&options, scale, |ui| {
        ui.set_bg(ui.root(), rgb(0xffffff));
        let band = canvas(move |c| {
            let mut x = 0.;
            while x + step < WIDE as f32 {
                // The edges at the top and at the bottom slope, as those of a ribbon.
                let next = x + step;
                c.quad([point(x, 1.), point(next, 2.), point(next, 18.), point(x, 17.)], rgb(0x000000).opacity(0.5));
                x = next;
            }
        });
        ui.append(ui.root(), div().absolute().left(left).top(0.).size_full().child(band.size_full()));
        Box::new(())
    })
    .expect("a headless app");
    let pixels = app.pixels().expect("pixels");
    let wide = (WIDE as f64 * scale).round() as usize;
    let row = (10. * scale) as usize;
    let last = ((WIDE as f32 - step - 1.) * scale as f32) as usize;
    let middle = (((left + 1.) * scale as f32).ceil() as usize..last).map(|x| pixels[(row * wide + x) * 4]);
    middle.filter(|shade| shade.abs_diff(128) > 2).count()
}

#[test]
fn pieces_that_share_an_upright_edge_have_no_seam_wherever_it_is() {
    for scale in [1., 1.25, 1.5, 1.75, 2., 3.] {
        for left in [0., 0.5, 1. / 3., 10.3] {
            for step in [2.5, 4.3, 5.1, 7. / 3.] {
                assert_eq!(seams(left, step, scale), 0, "from {left} by {step} at {scale}");
            }
        }
    }
}
