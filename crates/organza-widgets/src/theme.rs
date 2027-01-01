//! The colours and sizes that the widgets share.

use organza::{Color, Shadow, Shadows, point, rgb};

use crate::button::light;

/// The colours, corner radius and text size that the widgets are drawn with.
/// A widget keeps the values it was made with, so changing a theme later does
/// not restyle widgets already made.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// The page behind the widgets.
    pub background: Color,
    /// The fill of fields, boxes, menus and dialogs.
    pub surface: Color,
    /// The border of fields, buttons and boxes.
    pub border: Color,
    /// Text.
    pub text: Color,
    /// Secondary text and the thumb of a scroll bar.
    pub muted: Color,
    /// The fill of a primary button, a checked box, a switch that is on and
    /// the part of a slider left of its knob.
    pub accent: Color,
    /// Text and marks drawn on the accent colour.
    pub on_accent: Color,
    /// The words of what takes something away, such as Delete in a menu, and
    /// the sign of an error.
    pub danger: Color,
    /// The sign of a warning, and a meter past one of its limits.
    pub warning: Color,
    /// The sign of what went well, and a meter within its limits.
    pub success: Color,
    /// The fill of a hovered button or menu option.
    pub hover: Color,
    /// The fill of a pressed button or menu option.
    pub pressed: Color,
    /// The ring of a widget that has the focus from the keyboard, and, at 30 %,
    /// the fill of selected text in a field.
    pub focus: Color,
    /// The corner radius of boxes, in logical pixels.
    pub radius: f32,
    /// The text size of labels, in logical pixels.
    pub text_size: f32,
    /// The height of a control of one line, in logical pixels: of a button, a
    /// field, a select, a segmented control and all others that stand in a row
    /// with them, so that the row has one height. Rows of menus, lists, tables
    /// and sidebars go with it. A control is higher when its text needs it.
    pub control: f32,
    /// The corner radius of controls, where it is not [`Theme::radius`]: of buttons, fields of one line, selects and
    /// segmented controls. More than half of [`Theme::control`] gives them round ends.
    pub control_radius: Option<f32>,
    /// The fill of the main button of a view and the colour of its words, where they are not the accent colour and
    /// the one on it.
    pub main_button: Option<(Color, Color)>,
    /// Whether cards, buttons and fields have a border. Without one a card lies on a soft shadow and is rounder, and
    /// buttons and fields are filled with the `pressed` colour. Menus, dialogs and tables keep theirs.
    pub has_borders: bool,
    /// The fill of a button or a field at rest. None gives the one that goes with [`Theme::has_borders`]. See
    /// [`Theme::on_page`].
    pub control_fill: Option<Color>,
}

/// The height of a control in the built-in themes. The sizes of rows are given for it.
const CONTROL: f32 = 36.;
/// The least space above and below the text of a control, its border included.
const ROOM: f32 = 3.5;

/// The share of the accent colour in the fill of what is on, and in the edge of a button that is on.
pub(crate) const ON: f32 = 0.14;
pub(crate) const EDGE: f32 = 0.5;

/// The opacity of a widget that is disabled.
pub(crate) const DISABLED: f32 = 0.5;

impl Theme {
    /// A light theme: dark text on white.
    pub fn light() -> Theme {
        Theme {
            background: rgb(0xf8fafc),
            surface: rgb(0xffffff),
            border: rgb(0xcbd5e1),
            text: rgb(0x0f172a),
            muted: rgb(0x64748b),
            accent: rgb(0x0f172a),
            on_accent: rgb(0xffffff),
            danger: rgb(0xdc2626),
            warning: rgb(0xb45309),
            success: rgb(0x15803d),
            hover: rgb(0xf1f5f9),
            pressed: rgb(0xe2e8f0),
            focus: rgb(0x2563eb),
            radius: 6.,
            text_size: 15.,
            control: CONTROL,
            control_radius: None,
            main_button: None,
            has_borders: true,
            control_fill: None,
        }
    }

    /// A dark theme: light text on near-black.
    pub fn dark() -> Theme {
        Theme {
            background: rgb(0x0b1120),
            surface: rgb(0x1e293b),
            border: rgb(0x475569),
            text: rgb(0xf1f5f9),
            muted: rgb(0x94a3b8),
            accent: rgb(0xe2e8f0),
            on_accent: rgb(0x0f172a),
            danger: rgb(0xf87171),
            warning: rgb(0xfbbf24),
            success: rgb(0x4ade80),
            hover: rgb(0x334155),
            pressed: rgb(0x475569),
            focus: rgb(0x60a5fa),
            radius: 6.,
            text_size: 15.,
            control: CONTROL,
            control_radius: None,
            main_button: None,
            has_borders: true,
            control_fill: None,
        }
    }

    /// The same theme for a dense window, such as that of a file manager, an
    /// editor or a player: controls of 28 px in place of 36, with text of 13 px.
    ///
    /// ```
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::dark().compact();
    /// assert_eq!((theme.control, theme.text_size), (28., 13.));
    /// ```
    pub fn compact(self) -> Theme {
        Theme { control: 28., text_size: 13., ..self }
    }

    /// The same theme for the controls that lie on the page itself and not on a card, such as those of a header. In a
    /// theme without borders they are as white as a card there, as they would hardly show on a grey page else. In one
    /// with borders nothing changes.
    ///
    /// ```
    /// use organza_widgets::Rolyn;
    ///
    /// let theme = Rolyn::default().light();
    /// let header = theme.toolbar().child(theme.clone().on_page().button("Share"));
    /// # let _ = header;
    /// ```
    pub fn on_page(self) -> Theme {
        let fill = if self.has_borders { self.control_fill } else { Some(self.surface) };
        Theme { control_fill: fill, ..self }
    }

    /// The height of a control with one line of text, in whole pixels.
    pub(crate) fn control_height(&self) -> f32 {
        self.control.max(self.line() + 2. * ROOM).round()
    }

    /// The corner radius of controls.
    pub(crate) fn round(&self) -> f32 {
        self.control_radius.unwrap_or(self.radius)
    }

    /// The fill of the main button, and the colour of what is on it.
    pub(crate) fn main(&self) -> (Color, Color) {
        self.main_button.unwrap_or((self.accent, self.on_accent))
    }

    /// The fill of a button or a field at rest, under the pointer and while it is held down.
    pub(crate) fn resting(&self) -> [Color; 3] {
        if self.has_borders && self.control_fill.is_none() {
            return [self.surface, self.hover, self.pressed];
        }
        let fill = self.control_fill.unwrap_or(self.pressed);
        [0., 0.05, 0.1].map(|share| fill.lerp(self.text, share))
    }

    /// The border of a card, a button or a field: [`Theme::border`], or nothing in a theme without borders. What floats
    /// over the page, such as a menu, has a border in both.
    pub fn edge(&self) -> Color {
        if self.has_borders { self.border } else { Color::TRANSPARENT }
    }

    /// The space beside the words of a field: more where its ends are round.
    pub(crate) fn field_room(&self) -> f32 {
        if self.round() * 2. >= self.control { 16. } else { 10. }
    }

    /// The border of a field under the pointer.
    pub(crate) fn edge_over(&self) -> Color {
        if self.has_borders { self.muted } else { Color::TRANSPARENT }
    }

    /// The knob of a switch.
    pub(crate) fn knob(&self) -> Color {
        if self.has_borders { self.surface } else { Color::WHITE }
    }

    /// The corner radius of [`Theme::card`] and of a dialog.
    pub fn card_radius(&self) -> f32 {
        self.radius + if self.has_borders { 4. } else { 12. }
    }

    /// The corner radius of what has its own content to scroll, such as a table or a code editor.
    pub fn frame_radius(&self) -> f32 {
        self.radius + if self.has_borders { 0. } else { 6. }
    }

    /// The fill of a bar across the window. Without borders the page goes on under it.
    pub(crate) fn bar_fill(&self) -> Color {
        if self.has_borders { self.surface } else { Color::TRANSPARENT }
    }

    /// What lifts a card without a border from the page. On a dark page a shadow does not show, and the lighter fill
    /// of the card does it.
    pub(crate) fn lift(&self) -> Shadows {
        if self.has_borders || light(self.background) < 0.5 {
            return Shadows::default();
        }
        Shadow::new(rgb(0x141428).opacity(0.055), point(0., 6.), 24., 0.).into()
    }

    /// The fill of what is on or chosen among others: a tint of the accent colour. The full accent is for the main
    /// action of a view, which would not stand out beside it.
    pub(crate) fn on_fill(&self) -> Color {
        self.accent.opacity(ON)
    }

    /// The trough of a segmented control, and the pill on its chosen segment, which is the lighter one of the two. Of a
    /// control on the page itself the trough is the capsule, without a second one under a white pill.
    pub(crate) fn trough_and_pill(&self) -> (Color, Color) {
        if let (false, Some(fill)) = (self.has_borders, self.control_fill) {
            (fill, self.pressed)
        } else if light(self.surface) > light(self.pressed) {
            (self.pressed, self.surface)
        } else if !self.has_borders {
            (self.pressed, self.pressed.lerp(self.text, 0.15))
        } else {
            (self.hover, self.pressed)
        }
    }

    /// The space above and below a line of text in a field, without its border.
    pub(crate) fn field_padding(&self, border: f32) -> f32 {
        ((self.control_height() - self.line()) / 2. - border).max(0.)
    }

    /// The height of a row that is `usual` high beside controls of 36 px.
    pub(crate) fn row_height(&self, usual: f32) -> f32 {
        (self.control_height() / CONTROL * usual).round()
    }
}

#[cfg(test)]
mod tests {
    use organza::{El, Menu, Slot, div};

    use crate::test_support::*;
    use crate::{CalendarOptions, Rolyn, ShortcutOptions, Theme, TimeOptions, Work};

    /// The controls that people put beside each other, by name.
    fn controls(t: &Theme) -> Vec<(&'static str, El)> {
        vec![
            ("button", t.button("A")),
            ("primary button", t.primary_button("A")),
            ("icon button", t.icon_button(an_icon(), "A")),
            ("toggle button", t.toggle_button("A", true, |_, _| {})),
            ("icon toggle", t.icon_toggle(an_icon(), "A", true, |_, _| {})),
            ("toggle group", t.toggle_group(&["A", "B"], vec![1], |_, _| {})),
            ("segmented", t.segmented(&["A", "B"], 0, |_, _| {})),
            ("menu button", t.menu_button("A", Menu::default())),
            ("split button", t.split_button("A", Menu::default(), |_, _| {})),
            ("work button", t.work_button(["A", "B", "C", "D"], Work::Idle, |_, _| {})),
            ("hold button", t.hold_button("A", |_, _| {})),
            ("text field", t.text_field("A")),
            ("number field", t.number_field(1., 0. ..=9., 1., |_, _| {})),
            ("time field", t.time_field(None, &TimeOptions::default(), |_, _| {})),
            ("shortcut field", t.shortcut_field(None, &ShortcutOptions::default(), |_, _| {})),
            ("select", t.select(&["A", "B"], 0, |_, _| {})),
            ("combobox", t.combobox(&["A", "B"], 0, |_, _| {})),
            ("multi select", t.multi_select(&["A", "B"], vec![0], |_, _| {})),
            ("date picker", t.date_picker(None, &CalendarOptions::default(), |_, _| {})),
            ("pagination", t.pagination(0, 9, |_, _| {})),
        ]
    }

    #[test]
    fn controls_that_stand_in_a_row_have_one_height() {
        let large = Theme { text_size: 24., ..Theme::light() };
        let rolyn = Rolyn::default().light();
        let themes = [
            (Theme::light(), 36.),
            (Theme::light().compact(), 28.),
            (large, 46.),
            (rolyn.clone(), 40.),
            (rolyn.compact(), 28.),
        ];
        for (theme, height) in themes {
            for (name, control) in controls(&theme) {
                let slot = Slot::default();
                let ui = ui_with(div().flex_col().items_start().child(control.slot(&slot)));
                let size = ui.layout_size(slot.get().unwrap()).unwrap();
                assert!((size.h - height).abs() < 0.01, "{name}: {} and not {height}", size.h);
            }
        }
    }

    #[test]
    fn a_button_keeps_its_words_in_one_line_where_a_row_has_no_room_for_it() {
        let (theme, slot) = (Theme::light(), Slot::default());
        let (wide, narrow) = (Slot::default(), Slot::default());
        let row = |slot: &Slot| theme.button("Move to a folder").slot(slot);
        let page = div().flex_col().items_start().child(row(&wide));
        let ui = ui_with(page.child(div().w(60.).flex_row().child(row(&slot))).child(row(&narrow).w(60.)));
        let size = |slot: &Slot| ui.layout_size(slot.get().unwrap()).unwrap();
        assert_eq!(size(&slot), size(&wide));
        assert_eq!((size(&narrow).w, size(&narrow).h), (60., 36.), "the app may give it less");
    }

    #[test]
    fn the_pill_of_a_segmented_control_is_lighter_than_its_trough_in_every_theme() {
        for theme in [Theme::light(), Theme::dark(), Rolyn::default().light(), Rolyn::default().dark()] {
            let (trough, pill) = theme.trough_and_pill();
            assert!(super::light(pill) > super::light(trough));
            assert!(pill != theme.accent, "that is for the main button of a view");
        }
    }
}
