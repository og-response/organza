//! The look of Rolyn: a quiet neutral page, white cards without a border, controls with round ends, a black main button,
//! and one strong colour for what is chosen and measured.

use organza::{Color, rgb};

use crate::Theme;

/// The look of the finance app [Rolyn](https://github.com/og-response/Rolyn), in one of its six colours. Cards have no
/// border and lie on a soft shadow, controls have round ends and a neutral fill, and the main button is black on a light
/// page and white on a dark one. The colour is for what is chosen, measured or linked, and not for buttons.
///
/// ```
/// use organza_widgets::Rolyn;
///
/// let (day, night) = (Rolyn::Sapphire.light(), Rolyn::Sapphire.dark());
/// assert_eq!(day.main_button.map(|(fill, _)| fill), Some(day.text));
/// assert!(!night.has_borders);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Rolyn {
    /// Clear blue.
    #[default]
    Sapphire,
    /// Sea teal.
    Lagoon,
    /// Fresh green.
    Meadow,
    /// Soft violet.
    Heather,
    /// Warm amber.
    Saffron,
    /// Grey, for a page without a strong colour.
    Graphite,
}

impl Rolyn {
    /// All six, for a list to choose from.
    pub const ALL: [Rolyn; 6] =
        [Rolyn::Sapphire, Rolyn::Lagoon, Rolyn::Meadow, Rolyn::Heather, Rolyn::Saffron, Rolyn::Graphite];

    /// The name of the colour, such as "Sapphire".
    pub fn name(self) -> &'static str {
        match self {
            Rolyn::Sapphire => "Sapphire",
            Rolyn::Lagoon => "Lagoon",
            Rolyn::Meadow => "Meadow",
            Rolyn::Heather => "Heather",
            Rolyn::Saffron => "Saffron",
            Rolyn::Graphite => "Graphite",
        }
    }

    /// The look by day: white cards on a light grey page.
    pub fn light(self) -> Theme {
        let (accent, focus) = match self {
            Rolyn::Sapphire => (0x2467f0, 0x1f62ee),
            Rolyn::Lagoon => (0x0c8fb0, 0x0b6e88),
            Rolyn::Meadow => (0x2f9e44, 0x22752f),
            Rolyn::Heather => (0x7446ea, 0x6438dc),
            Rolyn::Saffron => (0xd96400, 0x9a4b00),
            Rolyn::Graphite => (0x6c6c78, 0x3c3c42),
        };
        Theme {
            background: rgb(0xf2f2f6),
            surface: rgb(0xffffff),
            border: rgb(0xe4e4ea),
            text: rgb(0x0b0b0f),
            muted: rgb(0x5c5c64),
            accent: rgb(accent),
            on_accent: Color::WHITE,
            danger: rgb(0xb23b12),
            warning: rgb(0xc06f0e),
            success: rgb(0x0b7446),
            hover: rgb(0xefeff3),
            pressed: rgb(0xe7e7ec),
            focus: rgb(focus),
            main_button: Some((rgb(0x0b0b0f), Color::WHITE)),
            ..SHAPE
        }
    }

    /// The look by night: near-black cards on black.
    pub fn dark(self) -> Theme {
        let (accent, focus) = match self {
            Rolyn::Sapphire => (0x5c9dff, 0x5c9dff),
            Rolyn::Lagoon => (0x3fc3da, 0x5fd8ea),
            Rolyn::Meadow => (0x5fcb58, 0x8fe388),
            Rolyn::Heather => (0x9c7bff, 0xb9a2ff),
            Rolyn::Saffron => (0xff9f2e, 0xffb84d),
            Rolyn::Graphite => (0xb4b4be, 0xd4d4da),
        };
        Theme {
            background: rgb(0x000000),
            surface: rgb(0x161618),
            border: rgb(0x2c2c31),
            text: Color::WHITE,
            muted: rgb(0xb4b4bc),
            accent: rgb(accent),
            on_accent: rgb(0x0b0b0f),
            danger: rgb(0xff9d73),
            warning: rgb(0xf0a548),
            success: rgb(0x4ade94),
            hover: rgb(0x1f1f22),
            pressed: rgb(0x29292d),
            focus: rgb(focus),
            main_button: Some((Color::WHITE, rgb(0x0b0b0f))),
            ..SHAPE
        }
    }
}

/// What the looks by day and by night share: the sizes and the corners.
const SHAPE: Theme = Theme {
    background: Color::TRANSPARENT,
    surface: Color::TRANSPARENT,
    border: Color::TRANSPARENT,
    text: Color::TRANSPARENT,
    muted: Color::TRANSPARENT,
    accent: Color::TRANSPARENT,
    on_accent: Color::TRANSPARENT,
    danger: Color::TRANSPARENT,
    warning: Color::TRANSPARENT,
    success: Color::TRANSPARENT,
    hover: Color::TRANSPARENT,
    pressed: Color::TRANSPARENT,
    focus: Color::TRANSPARENT,
    radius: 14.,
    text_size: 15.,
    control: 40.,
    control_radius: Some(20.),
    main_button: None,
    has_borders: false,
    control_fill: None,
};

#[cfg(test)]
mod tests {
    use organza::{Color, MenuItem, Role, div};

    use super::Rolyn;
    use crate::button::light;
    use crate::test_support::*;
    use crate::{
        ChatMessage, Column, DockLayout, DockOptions, DockPanel, Setting, SettingsOptions, SettingsPage, SidebarItem,
        StripOptions, Theme, Tool,
    };

    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (light(a) + 0.05, light(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn words_can_be_read_in_every_colour_by_day_and_by_night() {
        for color in Rolyn::ALL {
            for t in [color.light(), color.dark()] {
                let (fill, ink) = t.main_button.unwrap();
                let words = [(t.text, t.surface), (t.muted, t.background), (t.muted, t.pressed), (ink, fill)];
                for (ink, ground) in words.into_iter().chain([(t.focus, t.surface), (t.danger, t.surface)]) {
                    assert!(contrast(ink, ground) >= 4.5, "{}: {ink:?} on {ground:?}", color.name());
                }
                assert!(contrast(t.accent, t.surface) >= 3., "{}: a bar on a card", color.name());
                assert!(contrast(t.on_accent, t.accent) >= 3., "{}: a check mark", color.name());
            }
        }
    }

    #[test]
    fn a_card_has_a_shadow_by_day_alone_and_no_border() {
        for (theme, shadows) in [(Rolyn::Lagoon.light(), 1), (Rolyn::Lagoon.dark(), 0), (Theme::light(), 0)] {
            let ui = ui_with(theme.card());
            let paint = ui.paint(widget(&ui)).unwrap();
            assert_eq!(paint.shadows.len(), shadows);
            assert_eq!(paint.border_color == Color::TRANSPARENT, !theme.has_borders);
        }
    }

    #[test]
    fn the_main_button_is_not_in_the_accent_colour_and_what_is_chosen_is() {
        let theme = Rolyn::Meadow.light();
        let page = div().flex_col().child(theme.primary_button("Save")).child(theme.radio_group(&["A"], 0, |_, _| {}));
        let ui = ui_with(page.child(theme.button("Cancel")));
        let fill = |index| ui.paint(child(&ui, widget(&ui), index)).unwrap().bg;
        assert_eq!((fill(0), fill(2)), (theme.text, theme.pressed));
        assert!(all_fills(&ui).contains(&theme.accent.pack_premul()));
    }

    #[test]
    fn nothing_that_lies_on_the_page_has_a_border() {
        let t = Rolyn::default().light();
        let tools = || ["Scan", "Share"].map(|name| Tool::new(MenuItem::new(name, |_| {})));
        let panels = || [DockPanel::new("a", "A", div()), DockPanel::new("b", "B", div())];
        let layout = || DockLayout::row([(0.5, DockLayout::tabs(["a"])), (0.5, DockLayout::tabs(["b"]))]);
        let pages = [SettingsPage::new("A").group("", [Setting::new("B", t.button("C"))])];
        let widgets = [
            ("toolbar", t.toolbar().child(t.tool_row(tools(), "More"))),
            ("status bar", t.status_bar().child("Saved")),
            ("tab strip", t.tab_strip(["A", "B"], 0, &StripOptions::default(), |_, _| {})),
            ("tabs", t.tabs([("A", div()), ("B", div())], 0, |_, _| {})),
            ("sidebar", t.sidebar(["A", "B"].map(SidebarItem::new), 0, |_, _| {})),
            ("chat", t.chat([ChatMessage::own("A"), ChatMessage::by("B", "C")]).el().h(200.)),
            ("code", t.code_editor("let a;", "rust").el().h(100.)),
            ("dock", t.dock(panels(), layout(), &DockOptions::default(), |_, _| {}).h(100.)),
            ("settings", t.settings(pages, 0, &SettingsOptions::default(), |_, _| {}).h(200.)),
        ];
        for (name, widget) in widgets {
            let ui = ui_with(div().w(700.).flex_col().child(widget));
            let edges = (0..ui.layer_slots() as u32).flat_map(|l| ui.layer_instances(l).0).map(|i| i.border_color);
            assert_eq!(edges.filter(|&edge| edge == t.border.pack_premul()).count(), 0, "{name}");
        }
    }

    #[test]
    fn a_control_on_the_page_itself_is_as_white_as_a_card_and_nothing_changes_in_a_theme_with_borders() {
        let fill = |theme: Theme| {
            let ui = ui_with(theme.button("A"));
            ui.paint(widget(&ui)).unwrap().bg
        };
        let (plain, light) = (Theme::light(), Rolyn::default().light());
        assert_eq!((fill(light.clone()), fill(light.clone().on_page())), (light.pressed, light.surface));
        assert_eq!(fill(plain.clone().on_page()), fill(plain));
    }

    #[test]
    fn a_segmented_control_on_the_page_is_one_white_capsule_without_a_grey_one_under_it() {
        for theme in [Rolyn::default().light(), Rolyn::default().dark()] {
            assert_eq!(theme.clone().on_page().trough_and_pill(), (theme.surface, theme.pressed));
        }
        assert_eq!(Theme::light().on_page().trough_and_pill(), Theme::light().trough_and_pill());
    }

    #[test]
    fn the_places_of_a_dock_are_cards_with_the_page_between_them() {
        let gap = |theme: Theme| {
            let panels = [DockPanel::new("a", "A", div()), DockPanel::new("b", "B", div())];
            let layout = DockLayout::row([(0.5, DockLayout::tabs(["a"])), (0.5, DockLayout::tabs(["b"]))]);
            let dock = theme.dock(panels, layout, &DockOptions::default(), |_, _| {});
            let mut ui = ui_with(dock.w(300.).h(100.));
            ui.prepare();
            let places = ui.access_tree().into_iter().filter(|n| n.role == Role::Group).map(|n| n.bounds);
            let places: Vec<_> = places.collect();
            places[1].x - places[0].right()
        };
        assert_eq!((gap(Theme::light()), gap(Rolyn::default().light())), (1., 10.));
    }

    #[test]
    fn the_titles_of_a_table_end_where_its_rows_do() {
        let theme = Rolyn::default().light();
        let columns = [Column::new("Name", 100.), Column::new("Price", 80.).right()];
        let table = theme.table(columns, 3, |_, column| ["Lunch", "Price"][column].into());
        let ui = ui_with(table.el().w(300.).h(200.));
        let all = ui.access_tree();
        // A row and the title over its last column. The first title that is heard is that of the first column.
        let end = |label: &str| all.iter().find(|n| n.label == label).unwrap().bounds.right();
        assert_eq!(end("Price"), end("Lunch Price"));
    }

    fn all_fills(ui: &organza::Ui) -> Vec<u32> {
        (0..ui.layer_slots() as u32).flat_map(|l| ui.layer_instances(l).0).map(|i| i.color).collect()
    }
}
