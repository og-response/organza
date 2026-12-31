//! A few people as round pictures that lie over each other.

use std::time::Duration;

use organza::style::LengthPercentageAuto;
use organza::{El, FONT_SEMIBOLD, ImageId, Role, div, text};

use crate::Theme;

/// The side of a picture with its ring, the width of the ring, and how much of a picture the next one covers.
const SIDE: f32 = 40.;
const RING: f32 = 2.;
const OVER: f32 = 10.;
/// How far a picture under the pointer rises, and how long it takes.
const RISE: f32 = 4.;
const TIME: Duration = Duration::from_millis(160);

impl Theme {
    /// The `people`, each with a name and perhaps a picture, as round pictures that lie over each other. The first
    /// `most` show, and what is left is a number at the end, such as `+3`. One under the pointer rises a little. A ring in
    /// the surface colour parts them, so put them on a card. A screen reader reads the names as a list, also those that do
    /// not show. For one person use [`Theme::avatar`].
    pub fn avatar_group(&self, people: &[(&str, Option<ImageId>)], most: usize) -> El {
        let (shown, left) = people.split_at(most.min(people.len()));
        let round = |i: usize, el: El| {
            div()
                .flex_shrink_0()
                .size(SIDE)
                .p(RING)
                .rounded_full()
                .bg(self.surface)
                .style(|s| s.margin.left = LengthPercentageAuto::Length(if i > 0 { -OVER } else { 0. }))
                .transition(TIME)
                .hover_translate(0., -RISE)
                .child(el)
        };
        let faces = shown.iter().enumerate().map(|(i, &(name, picture))| {
            let face = self.avatar(name, picture).access_hidden().size_full();
            round(i, face).role(Role::ListItem).access_label(name)
        });
        let rest = (!left.is_empty()).then(|| {
            let names: Vec<&str> = left.iter().map(|person| person.0).collect();
            let count = text(format!("+{}", left.len()))
                .access_hidden()
                .whitespace_nowrap()
                .text_size(self.text_size * 0.8)
                .font_weight(FONT_SEMIBOLD)
                .text_color(self.muted);
            let face = div().size_full().rounded_full().bg(self.hover).flex_row().items_center().justify_center();
            round(shown.len(), face.child(count)).role(Role::ListItem).access_label(names.join(", "))
        });
        div().role(Role::List).flex_row().flex_shrink_0().children(faces).children(rest)
    }
}
