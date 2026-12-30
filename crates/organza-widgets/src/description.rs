//! A description list: what is known about something, a name and a value in each row.

use organza::{El, Role, Track, div, text};

use crate::Theme;

impl Theme {
    /// What is known about a thing in two columns: `rows` are the names with
    /// their values, such as "Size" with `text("12 MB")`. The first column is as
    /// wide as the longest name, and a value that has no room in the second goes
    /// on under itself. A value is any element, such as a [`Theme::badge`]. A
    /// screen reader says the name with its value. For many things with the
    /// same names use a [`Theme::table`].
    ///
    /// ```
    /// use organza::text;
    /// use organza_widgets::{Theme, Tone};
    ///
    /// let theme = Theme::light();
    /// let order = theme.description_list([
    ///     ("Number", text("2041")),
    ///     ("State", theme.badge("Paid", Tone::Success)),
    /// ]);
    /// # let _ = order;
    /// ```
    pub fn description_list<'a>(&self, rows: impl IntoIterator<Item = (&'a str, El)>) -> El {
        let cells = rows.into_iter().flat_map(|(name, value)| {
            // The value has the name as its label. One that is lower than the name stands at its middle.
            let label = text(name).access_hidden().text_color(self.muted);
            let value = div()
                .role(Role::Group)
                .access_label(name)
                .flex_col()
                .items_start()
                .justify_center()
                .min_w_0()
                .child(value);
            [label, value]
        });
        div()
            .role(Role::List)
            .grid_columns([Track::Auto, Track::Fr(1.)])
            .min_w_0()
            .style(|s| {
                s.gap.width = organza::style::LengthPercentage::Length(24.);
                s.gap.height = organza::style::LengthPercentage::Length(10.);
            })
            .text_size(self.text_size)
            .text_color(self.text)
            .children(cells)
    }
}

#[cfg(test)]
mod tests {
    use organza::{Role, div, text};

    use crate::Theme;
    use crate::test_support::*;

    #[test]
    fn the_values_stand_under_each_other_right_of_the_longest_name() {
        let t = Theme::light();
        let list = t.description_list([("Id", text("7")), ("A longer name", t.button("Open")), ("Size", text("1 MB"))]);
        let ui = ui_with(div().w(300.).child(list));
        let list = child(&ui, widget(&ui), 0);
        let at = |index| ui.bounds(child(&ui, list, index)).expect("laid out");
        assert_eq!((at(1).x, at(3).x), (at(3).x, at(5).x));
        assert!(at(3).x >= at(2).x + at(2).w + 23.);
        assert!(at(1).y < at(3).y && at(3).y < at(5).y);
    }

    #[test]
    fn a_screen_reader_says_a_name_once_with_its_value() {
        let ui = ui_with(Theme::light().description_list([("Size", text("1 MB")), ("Kind", text("Image"))]));
        let heard: Vec<_> = ui.access_tree().into_iter().skip(1).map(|n| (n.role, n.label)).collect();
        let wanted = [(Role::Group, "Size"), (Role::Text, "1 MB"), (Role::Group, "Kind"), (Role::Text, "Image")];
        assert_eq!(heard, wanted.map(|(role, label)| (role, label.to_string())));
    }

    #[test]
    fn a_long_value_goes_on_under_itself() {
        let words = "one two three four five six seven eight nine ten eleven twelve";
        let ui = ui_with(div().w(200.).child(Theme::light().description_list([("Note", text(words))])));
        let value = ui.bounds(child(&ui, child(&ui, widget(&ui), 0), 1)).expect("laid out");
        assert!(value.x + value.w <= 200.5 && value.h > 30., "{value:?}");
    }
}
