//! Buttons: a label or an icon in a box that is clicked by a press, Enter or Space.

use organza::{Color, Cursor, El, IconId, Role, div, icon, text};

use crate::Theme;
use crate::theme::DISABLED;

/// The space beside the words of a button, in logical pixels.
const WORDS: f32 = 14.;
/// The border's width, in logical pixels.
const BORDER: f32 = 1.;
/// The side of the icon in an icon button.
pub(crate) const ICON: f32 = 18.;

impl Theme {
    /// A button with `label`, centred when the button is wider than the label.
    /// Give it an `on_click`: a press, Enter or Space calls it while the button
    /// has the focus.
    pub fn button(&self, label: &str) -> El {
        self.button_with(label, self.surface, self.text, self.hover, self.pressed, self.border)
    }

    /// A button in the accent colour, for the main action of a view.
    pub fn primary_button(&self, label: &str) -> El {
        self.button_with(
            label,
            self.accent,
            self.on_accent,
            self.accent.opacity(0.85),
            self.accent.opacity(0.7),
            self.accent,
        )
    }

    /// A button in the danger colour, for what cannot be taken back, such as
    /// Delete. Its words are light or dark, whichever is easier to read on it.
    pub fn danger_button(&self, label: &str) -> El {
        let ink = ink_on(self.danger, [self.on_accent, self.text]);
        self.button_with(label, self.danger, ink, self.danger.opacity(0.85), self.danger.opacity(0.7), self.danger)
    }

    /// A square button with an icon and no words, as high as a button with a
    /// label. It has no fill and no border until the pointer is over it; chain
    /// `bg` and `border_color` for one that stands out. `name` is what a screen
    /// reader says, such as "Close". For people who see it, wrap it in a
    /// [`Theme::tooltip`]. The icon has the text colour, and `text_color` changes it.
    pub fn icon_button(&self, picture: IconId, name: &str) -> El {
        self.pressable(Color::TRANSPARENT, self.hover, self.pressed, Color::TRANSPARENT)
            .access_label(name)
            .flex_shrink_0()
            .size(self.control_height())
            .text_color(self.text)
            .child(icon(picture).size(ICON))
    }

    /// The box of the buttons with a label, filled and inked as given.
    fn button_with(&self, label: &str, fill: Color, ink: Color, hover: Color, pressed: Color, edge: Color) -> El {
        self.wordy(self.pressable(fill, hover, pressed, edge)).child(self.button_words(label).text_color(ink))
    }

    /// The words on a button: one line, which is cut only where the app gives the button less room than it needs.
    pub(crate) fn button_words(&self, label: &str) -> El {
        text(label).truncate().min_w_0().text_size(self.text_size)
    }

    /// The box of a button with words, as high as the other controls. In a row that has no room for all it keeps its
    /// width, for a label in two lines or without its end says nothing.
    pub(crate) fn wordy(&self, face: El) -> El {
        face.px(WORDS).h(self.control_height()).flex_shrink_0()
    }

    /// What all buttons share: the states, the edge and the ring of the focus.
    pub(crate) fn pressable(&self, fill: Color, hover: Color, pressed: Color, edge: Color) -> El {
        div()
            .role(Role::Button)
            .focusable()
            .cursor(Cursor::Pointer)
            .flex()
            .items_center()
            .justify_center()
            .rounded(self.radius)
            .bg(fill)
            .border(BORDER)
            .border_color(edge)
            .hover_bg(hover)
            .active_bg(pressed)
            .focus_ring(self.focus, 2., 0.)
            .disabled_opacity(DISABLED)
    }
}

/// How much light a colour gives, from 0 for black to 1 for white.
pub(crate) fn light(color: Color) -> f32 {
    let linear = |v: f32| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// The one of two inks that stands out more from `fill`.
pub(crate) fn ink_on(fill: Color, inks: [Color; 2]) -> Color {
    let contrast = |ink: Color| {
        let (a, b) = (light(fill) + 0.05, light(ink) + 0.05);
        a.max(b) / a.min(b)
    };
    let [first, second] = inks;
    if contrast(first) >= contrast(second) { first } else { second }
}

/// The ink of a sign on `fill`: white while that stands out as much as a sign has to, 3 to 1, and black on what is lighter.
pub(crate) fn sign_on(fill: Color) -> Color {
    if light(fill) <= 0.3 { Color::WHITE } else { Color::BLACK }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use organza::{Color, Role, div};

    use crate::Theme;
    use crate::test_support::*;

    #[test]
    fn a_press_enter_and_space_each_click_the_button() {
        let clicks = Rc::new(Cell::new(0));
        let c = clicks.clone();
        let mut ui = ui_with(Theme::light().button("Save").on_click(move |_, _| c.set(c.get() + 1)));
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(widget(&ui)), "the button takes the focus from Tab");
        key(&mut ui, "enter");
        key(&mut ui, "space");
        let t = widget(&ui);
        click_on(&mut ui, t);
        assert_eq!(clicks.get(), 3);
    }

    #[test]
    fn a_button_wider_than_its_label_shows_the_label_in_the_centre() {
        let ui = ui_with(Theme::light().button("Save").w(200.));
        let (b, t) =
            (ui.bounds(widget(&ui)).expect("laid out"), ui.bounds(child(&ui, widget(&ui), 0)).expect("laid out"));
        assert!((t.x + t.w / 2. - (b.x + b.w / 2.)).abs() < 0.5, "centred across: {t:?} in {b:?}");
    }

    #[test]
    fn a_danger_button_has_words_that_stand_out_from_its_fill() {
        for (theme, ink) in [(Theme::light(), Color::WHITE), (Theme::dark(), organza::rgb(0x0f172a))] {
            assert_eq!(super::ink_on(theme.danger, [theme.on_accent, theme.text]), ink);
            let ui = ui_with(theme.danger_button("Delete"));
            assert!(filled_with(&ui, widget(&ui), theme.danger));
        }
    }

    #[test]
    fn a_disabled_button_is_faded_once() {
        let theme = Theme::light();
        let ui = ui_with(theme.primary_button("Save").disabled(true));
        assert!(filled_with(&ui, widget(&ui), theme.accent.opacity(0.5)));
        let ui = ui_with(theme.primary_button("Save").disabled(true).opacity(0.5));
        assert!(filled_with(&ui, widget(&ui), theme.accent.opacity(0.5)), "the app may have faded it too");
    }

    #[test]
    fn an_icon_button_is_as_high_as_a_button_and_square_also_in_a_row_with_no_room() {
        let theme = Theme::light();
        for room in [300., 20.] {
            let row = div().w(room).flex_row().items_start();
            let ui = ui_with(row.child(theme.button("Save")).child(theme.icon_button(an_icon(), "Close")));
            let size = |index| ui.layout_size(child(&ui, widget(&ui), index)).expect("laid out");
            assert_eq!((size(1).w, size(1).h), (size(0).h, size(0).h));
            let (button, icon) = (child(&ui, widget(&ui), 1), child(&ui, child(&ui, widget(&ui), 1), 0));
            let (outer, inner) = (centre(&ui, button), centre(&ui, icon));
            assert!((outer.x - inner.x).abs() < 0.5 && (outer.y - inner.y).abs() < 0.5, "{outer:?} {inner:?}");
        }
    }

    #[test]
    fn an_icon_button_has_a_name_and_is_clicked_from_the_keyboard_and_by_a_press() {
        let (theme, log) = (Theme::light(), Log::default());
        let mut click = logging(&log);
        let mut ui = ui_with(theme.icon_button(an_icon(), "Close").on_click(move |ui, _| click(ui, ())));
        let node = &ui.access_tree()[0];
        assert_eq!((node.role, node.label.as_str(), node.can_press), (Role::Button, "Close", true));
        tab(&mut ui);
        assert!(ring_is(&ui, widget(&ui), theme.focus));
        key(&mut ui, "enter");
        key(&mut ui, "space");
        let b = widget(&ui);
        click_on(&mut ui, b);
        assert_eq!(log.borrow().len(), 3);
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn a_caller_slot_gets_the_button_and_a_second_on_click_runs_with_the_first() {
        let (clicks, extra) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (c, e) = (clicks.clone(), extra.clone());
        let slot = organza::Slot::default();
        let mut ui = ui_with(
            Theme::light()
                .button("Save")
                .slot(&slot)
                .on_click(move |_, _| c.set(c.get() + 1))
                .on_click(move |_, _| e.set(e.get() + 1)),
        );
        assert_eq!(slot.get(), Some(widget(&ui)));
        let b = widget(&ui);
        click_on(&mut ui, b);
        assert_eq!((clicks.get(), extra.get()), (1, 1));
    }

    #[test]
    fn a_focused_plain_or_primary_button_shows_a_2_px_ring_around_its_box() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.button("Save"));
        tab(&mut ui);
        assert!(ring_is(&ui, widget(&ui), theme.focus));
        let mut ui = ui_with(theme.primary_button("Save"));
        tab(&mut ui);
        assert!(ring_is(&ui, widget(&ui), theme.focus), "the ring is as clear on the primary button");
        assert_eq!(ui.paint(widget(&ui)).map(|p| p.bg), Some(theme.accent));
        assert_ne!(theme.accent, Color::TRANSPARENT);
    }
}
