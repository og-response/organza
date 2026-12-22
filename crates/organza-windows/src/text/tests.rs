//! The parts of the text system that an app does not see.

use super::*;

fn text_system() -> (Renderer, Text) {
    let renderer = Renderer::new().expect("a renderer");
    let text = Text::new(&renderer);
    (renderer, text)
}

#[test]
fn an_icon_mask_is_in_the_atlas_and_one_whose_bytes_do_not_match_its_size_is_refused() {
    let (renderer, mut text) = text_system();
    assert_eq!(text.mask(2, 2, &[1, 2, 3]), None);
    assert_eq!(text.mask(0, 4, &[]), None);
    assert_eq!(text.mask(usize::MAX, 2, &[]), None, "the product overflows");
    let [x, y, w, h] = text.mask(2, 2, &[1, 2, 3, 4]).expect("room in an empty atlas").map(usize::from);
    assert_eq!((x, y), (0, 0), "nothing was allocated by the refused calls");
    assert_eq!(renderer.atlases().0.borrow().read(x, y, w, h), [1, 2, 3, 4]);
    text.release();
    assert!(renderer.atlases().0.borrow().read(x, y, w, h).is_empty());
}

#[test]
fn a_long_text_gives_its_memory_back() {
    let (_renderer, mut text) = text_system();
    let font = text.font(&FontSpec::default());
    text.shape(font, 14., &"word ".repeat(20_000));
    assert_eq!(text.shaper.kept(), 0);
    text.shape(font, 14., "a\nb");
    assert!(text.shaper.kept() > 0, "a short one keeps it");
    text.release();
    assert_eq!(text.shaper.kept(), 0);
}

#[test]
fn maps_use_the_hasher_of_the_workspace() {
    fn fast<K, V>(_: &FastMap<K, V>) {}
    let (_renderer, text) = text_system();
    fast(&text.by_spec);
}
