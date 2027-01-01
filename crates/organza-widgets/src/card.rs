//! What parts a page: cards, boxes with a title, and lines between things.

use organza::style::AlignItems;
use organza::{El, FONT_SEMIBOLD, Role, div, text};

use crate::Theme;

/// The width of a divider.
const LINE: f32 = 1.;

impl Theme {
    /// A box with a border on the surface colour, which holds what belongs
    /// together. Chain what is in it with `child`: the children stand under each
    /// other, 12 px apart. A screen reader reads them as parts of the page. Give
    /// it an `access_label` and they are a group with that name, or an `on_click`
    /// and it is a button. For one with a title use [`Theme::group_box`].
    pub fn card(&self) -> El {
        div()
            .flex_col()
            .min_w_0()
            .gap(12.)
            .p(16.)
            .rounded(self.card_radius())
            .bg(self.surface)
            .border(1.)
            .border_color(self.edge())
            .shadows(self.lift())
    }

    /// A card with `title` at its top, such as the settings of one kind. Chain
    /// what is in it with `child`. A screen reader says the title when it enters
    /// the group.
    pub fn group_box(&self, title: &str) -> El {
        let words = text(title).text_size(self.text_size).font_weight(FONT_SEMIBOLD).text_color(self.text);
        self.card().role(Role::Group).access_label(title).child(words.role(Role::Heading))
    }

    /// A line of 1 px between two things. It lies across a column and stands
    /// up in a row, from edge to edge of what it is in. A screen reader does not
    /// mention it.
    pub fn divider(&self) -> El {
        div()
            .flex_shrink_0()
            .min_w(LINE)
            .min_h(LINE)
            .bg(self.border)
            .style(|s| s.align_self = Some(AlignItems::STRETCH))
    }
}

#[cfg(test)]
mod tests {
    use organza::{Role, div};

    use crate::Theme;
    use crate::test_support::*;

    #[test]
    fn a_card_puts_its_children_under_each_other_within_its_edge() {
        let theme = Theme::light();
        let ui = ui_with(theme.card().w(200.).child(div().h(20.)).child(div().h(30.)));
        let card = widget(&ui);
        let bounds = |index| ui.bounds(child(&ui, card, index)).unwrap();
        assert_eq!((bounds(0).x, bounds(0).y, bounds(0).w), (17., 17., 166.));
        assert_eq!((bounds(1).y, ui.bounds(card).unwrap().h), (49., 96.));
        assert!(border_is(&ui, card, theme.border));
    }

    #[test]
    fn a_group_box_is_named_by_its_title_and_a_card_by_the_app_alone() {
        let theme = Theme::light();
        let tree = |el| ui_with(el).access_tree();
        let shown = tree(theme.group_box("Shipping").child(theme.button("Change")));
        let found: Vec<_> = shown.iter().map(|n| (n.role, n.label.as_str(), n.parent == Some(shown[0].id))).collect();
        let wanted =
            [(Role::Group, "Shipping", false), (Role::Heading, "Shipping", true), (Role::Button, "Change", true)];
        assert_eq!(found, wanted);
        assert!(tree(theme.card()).is_empty());
        assert_eq!(tree(theme.card().access_label("Order 7"))[0].role, Role::Group);
        assert_eq!(tree(theme.card().child("Order 7").on_click(|_, _| {}))[0].role, Role::Button);
    }

    #[test]
    fn a_divider_lies_across_a_column_and_stands_up_in_a_row_however_that_aligns() {
        let theme = Theme::light();
        let thing = || div().size(40.).flex_shrink_0();
        for (page, wanted) in [
            (div().w(200.).flex_col(), (200., 1.)),
            (div().w(200.).flex_col().items_center(), (200., 1.)),
            (div().w(200.).h(60.).flex_col(), (200., 1.)),
            (div().w(200.), (200., 1.)),
            (div().w(200.).flex_row(), (1., 40.)),
            (div().w(200.).flex_row().items_center(), (1., 40.)),
            (div().w(60.).h(90.).flex_row().items_start(), (1., 90.)),
        ] {
            let ui = ui_with(
                div().flex_col().items_start().child(page.child(thing()).child(theme.divider()).child(thing())),
            );
            let line = child(&ui, child(&ui, widget(&ui), 0), 1);
            let size = ui.layout_size(line).unwrap();
            assert_eq!((size.w, size.h), wanted);
            assert!(filled_with(&ui, line, theme.border));
            assert!(ui.access_tree().is_empty());
        }
    }
}
