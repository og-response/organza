//! Bars across a window: a toolbar at its top and a status bar at its bottom.

use organza::{El, Key, NodeId, Role, Ui, div};

use crate::Theme;
use crate::theme::DISABLED;

/// The size of the words in a status bar, as a share of the theme's.
const SMALL: f32 = 0.85;

impl Theme {
    /// A bar of controls, such as [`Theme::icon_button`], [`Theme::icon_toggle`]
    /// and [`Theme::select`]. Chain them with `child`, a [`Theme::divider`]
    /// between groups of them, and `div().flex_1()` to move the rest to the
    /// right. Left and Right move the focus from one control to the next, Home
    /// and End to the first and the last, when the control does not use the key
    /// itself. Give it an `access_label` with what it is for.
    ///
    /// ```
    /// use organza::div;
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::light();
    /// let bar = theme
    ///     .toolbar()
    ///     .access_label("Text")
    ///     .child(theme.toggle_group(&["Bold", "Italic"], vec![], |_, on| println!("{on:?}")))
    ///     .child(theme.divider())
    ///     .child(theme.button("Link"))
    ///     .child(div().flex_1())
    ///     .child(theme.button("Share"));
    /// # let _ = bar;
    /// ```
    pub fn toolbar(&self) -> El {
        div()
            .role(Role::Group)
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .min_w_0()
            .gap(6.)
            .px(8.)
            .py(6.)
            .bg(self.bar_fill())
            .border_b(1.)
            .border_color(self.edge())
            .text_size(self.text_size)
            .text_color(self.text)
            .disabled_opacity(DISABLED)
            .on_key(step)
    }

    /// A thin bar for the state of what a window shows, such as "Saved" or the
    /// place of the caret. Chain `text` and controls with `child`, and
    /// `div().flex_1()` to move the rest to the right. The words in it are small
    /// and in the muted colour. A screen reader reads them where they are; give one a
    /// [`Role::Status`](organza::Role::Status) to have it said when it changes.
    pub fn status_bar(&self) -> El {
        div()
            .role(Role::Group)
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .min_w_0()
            .gap(14.)
            .px(12.)
            .py(4.)
            .bg(self.bar_fill())
            .border_t(1.)
            .border_color(self.edge())
            .text_size(self.text_size * SMALL)
            .text_color(self.muted)
            .disabled_opacity(DISABLED)
    }
}

/// Moves the focus to another control of `bar`. At an end it stays.
fn step(ui: &mut Ui, bar: NodeId, key: &Key) -> bool {
    let Some(focused) = ui.focused().filter(|_| key.modifiers() == Default::default()) else { return false };
    let mut nodes = Vec::new();
    collect(ui, bar, &mut nodes);
    let Some(at) = nodes.iter().position(|&id| id == focused) else { return false };
    match key.name.as_str() {
        "left" => focus_one(ui, nodes[..at].iter().rev()),
        "right" => focus_one(ui, nodes[at + 1..].iter()),
        "home" => focus_one(ui, nodes.iter()),
        "end" => focus_one(ui, nodes.iter().rev()),
        _ => return false,
    }
    true
}

/// The nodes under `id` in their order.
fn collect(ui: &Ui, id: NodeId, into: &mut Vec<NodeId>) {
    for child in ui.children(id) {
        into.push(child);
        collect(ui, child, into);
    }
}

/// Gives the focus to the first of `nodes` that Tab stops at.
fn focus_one<'a>(ui: &mut Ui, nodes: impl Iterator<Item = &'a NodeId>) {
    for &id in nodes {
        if ui.tab_index(id).is_some_and(|index| index >= 0) {
            ui.focus_visible(id);
            if ui.focused() == Some(id) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use organza::{Role, div, text};

    use crate::Theme;
    use crate::test_support::*;

    #[test]
    fn left_and_right_go_from_control_to_control_and_stop_at_the_ends() {
        let t = Theme::light();
        let bar = t
            .toolbar()
            .child(t.button("One"))
            .child(t.divider())
            .child(t.button("Off").disabled(true))
            .child(div().child(t.button("Two")))
            .child(t.text_field("Three"));
        let mut ui = ui_with(bar);
        let bar = widget(&ui);
        let (one, two, three) = (child(&ui, bar, 0), child(&ui, child(&ui, bar, 3), 0), child(&ui, bar, 4));
        tab(&mut ui);
        for (name, at) in
            [("left", one), ("right", two), ("right", three), ("home", one), ("end", three), ("left", two)]
        {
            assert!(key(&mut ui, name), "{name}");
            assert_eq!(ui.focused(), Some(at), "{name}");
        }
        assert!(!key(&mut ui, "down"));
    }

    #[test]
    fn a_control_that_uses_the_arrows_itself_keeps_them() {
        let (t, log) = (Theme::light(), Log::default());
        let bar = t.toolbar().child(t.segmented(&["A", "B"], 0, logging(&log))).child(t.button("Last"));
        let mut ui = ui_with(bar);
        tab(&mut ui);
        key(&mut ui, "right");
        assert_eq!(*log.borrow(), [1]);
    }

    #[test]
    fn a_status_bar_gives_its_words_the_muted_colour_and_reads_them_in_place() {
        let theme = Theme::light();
        let ui = ui_with(theme.status_bar().child(text("Saved")).child(div().flex_1()).child(text("UTF-8")));
        assert!(focus_drawn(&ui, theme.muted) && !focus_drawn(&ui, theme.text));
        let heard: Vec<_> = ui.access_tree().into_iter().map(|n| (n.role, n.label)).collect();
        assert_eq!(heard[1..], [(Role::Text, "Saved".to_string()), (Role::Text, "UTF-8".to_string())]);
    }
}
