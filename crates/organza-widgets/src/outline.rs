//! What the menus and dialogs share of the keyboard focus: how a focus that a
//! widget moves shows, and the outline of a menu option.

use organza::{Color, El, NodeId, Ui};

/// The width of the outline, in logical pixels.
const WIDTH: f32 = 2.;

/// Gives the focus to `id`, which something that opens does with a part of it.
/// It shows when a key opened that, and not after a click.
pub(crate) fn move_focus(ui: &mut Ui, id: NodeId) {
    if ui.used_keyboard() { ui.focus_visible(id) } else { ui.focus(id) }
}

/// Gives the focus to the first focusable node under `id` in tree order.
/// Returns whether there was one.
pub(crate) fn focus_first(ui: &mut Ui, id: NodeId) -> bool {
    for child in ui.children(id) {
        move_focus(ui, child);
        if ui.focused() == Some(child) || focus_first(ui, child) {
            return true;
        }
    }
    false
}

/// Gives `el` the inner outline, a ring of 2 px in the focus colour inside its
/// own box, so that a menu never cuts it off: a border of [`WIDTH`] that is clear until the
/// keyboard focuses `el`, then takes the colour `focus`. Children of `el` are
/// laid out inside the border, so they do not move when the outline shows.
pub(crate) fn outlined(el: El, focus: Color) -> El {
    el.border(WIDTH).border_color(Color::TRANSPARENT).focus_border_color(focus)
}
