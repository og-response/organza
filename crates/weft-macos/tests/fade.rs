//! A fade group faded after it was built draws the same picture as the same
//! page built with that opacity: quads, borders, gradients, shadows, text,
//! an emoji, a picture and a stroke must match within 3 of 255 in every
//! channel of every pixel.

include!("fade_support/page.rs");
use weft_macos::{CoreText, Renderer};

#[test]
fn a_faded_group_matches_the_same_page_built_with_its_opacity() {
    let mut renderer = Renderer::new().expect("a Metal renderer");
    for scale in [1., 2.] {
        let (width, height) = ((WIDTH * scale) as usize, (HEIGHT * scale) as usize);
        let mut built = Ui::new(Box::new(CoreText::new(&renderer)), size(WIDTH, HEIGHT), scale, div().size_full());
        page(&mut built, 0.5);
        built.prepare();
        let reference = renderer.capture(&built, width, height);

        let mut faded = Ui::new(Box::new(CoreText::new(&renderer)), size(WIDTH, HEIGHT), scale, div().size_full());
        let group = page(&mut faded, 1.);
        faded.prepare();
        faded.set_opacity(group, 0.4);
        faded.prepare();
        faded.set_opacity(group, 0.5);
        faded.prepare();
        assert_eq!(faded.stats().layers_encoded, 0, "a later fade is not an encode");
        assert!(faded.plan().iter().any(|d| d.opacity == 0.5), "the group is drawn at 0.5");
        let picture = renderer.capture(&faded, width, height);

        let diff = largest_difference(&reference, &picture);
        assert!(diff <= LIMIT, "scale {scale}: the faded group differs by {diff} of 255");
    }
}
