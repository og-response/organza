// Included by the unit tests of the renderers of weft-macos and weft-desktop, where `FakeText`, `Slot`, `Ui`, `div`, `rgb` and `size` are in scope.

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

/// The layer the quads are in: the first live layer that is not the root.
fn cached_layer(ui: &Ui) -> usize {
    (1..ui.layer_slots() as u32).find(|&l| ui.layer_live(l)).expect("a cached layer") as usize
}
