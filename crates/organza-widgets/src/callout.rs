//! Callouts: a note, a warning or an error that stays in the page.

use std::f32::consts::TAU;

use organza::text::TextStyle;
use organza::{Canvas, Color, El, FONT_SEMIBOLD, Role, canvas, div, point, text};

use crate::Theme;

/// The side of the sign before the words.
pub(crate) const SIGN: f32 = 18.;
/// The width of its strokes.
const STROKE: f32 = 1.75;
/// The weight of words that are not bold.
const FONT_REGULAR: u16 = 400;

/// What a callout or a badge is about. It picks the colour, and the sign of a callout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Something to know, in the muted colour.
    #[default]
    Note,
    /// Something went well.
    Success,
    /// Something needs care.
    Warning,
    /// Something went wrong, or takes something away.
    Danger,
}

impl Theme {
    /// The colour of `tone`.
    pub(crate) fn ink(&self, tone: Tone) -> Color {
        match tone {
            Tone::Note => self.muted,
            Tone::Success => self.success,
            Tone::Warning => self.warning,
            Tone::Danger => self.danger,
        }
    }

    /// A tinted box in the page with a sign, a `title` and `words` under it,
    /// for a note, a warning or an error that stays. Leave the title or the words
    /// empty for one line. A chained `child`, such as a button, stands at the
    /// right. The sign has another shape for each [`Tone`], and a screen reader
    /// does not see it: say the kind with an `access_label`, such as "Warning".
    /// For one that comes while the user works, chain `role(Role::Status)`, and
    /// it is said when it comes. For a message that goes by itself use
    /// [`Theme::toasts`].
    pub fn callout(&self, tone: Tone, title: &str, words: &str) -> El {
        let ink = self.ink(tone);
        let line = TextStyle { size: self.text_size, ..Default::default() }.line_height_px();
        let lines = [(title, FONT_SEMIBOLD), (words, FONT_REGULAR)].into_iter().filter(|(words, _)| !words.is_empty());
        let lines = lines.map(|(words, weight)| text(words).font_weight(weight));
        // As high as a line, so that the sign is in the middle of the first one.
        let sign = canvas(move |c: &mut Canvas| sign(c, tone, ink)).flex_shrink_0().w(SIGN).h(line);
        let column = div().flex_1().min_w_0().flex_col().gap(2.).children(lines);
        let said = div().flex_1().min_w_0().flex_row().items_start().gap(10.).child(sign).child(column);
        div()
            .role(Role::Group)
            .flex_row()
            .items_center()
            .gap(12.)
            .min_w_0()
            .px(12.)
            .py(10.)
            .rounded(self.radius + 2.)
            .bg(ink.opacity(0.1))
            .border(1.)
            .border_color(if self.has_borders { ink.opacity(0.35) } else { Color::TRANSPARENT })
            .text_size(self.text_size)
            .text_color(self.text)
            .child(said)
    }
}

/// Draws the sign of `tone` in the middle of the canvas.
pub(crate) fn sign(c: &mut Canvas, tone: Tone, ink: Color) {
    let (x, y, r) = (c.size.w / 2., c.size.h / 2., SIGN / 2. - 1.);
    let mut stroke = |points: &[(f32, f32)]| {
        let points: Vec<_> = points.iter().map(|&(dx, dy)| point(x + dx * r, y + dy * r)).collect();
        c.polyline(&points, STROKE, ink);
    };
    match tone {
        Tone::Note => {
            stroke(&[(0., -0.06), (0., 0.55)]);
            stroke(&[(0., -0.6), (0., -0.38)]);
        }
        Tone::Success => stroke(&[(-0.42, 0.04), (-0.1, 0.36), (0.44, -0.32)]),
        Tone::Warning => {
            stroke(&[(0., -0.95), (1.05, 0.88), (-1.05, 0.88), (0., -0.95), (1.05, 0.88)]);
            stroke(&[(0., -0.34), (0., 0.16)]);
            stroke(&[(0., 0.44), (0., 0.66)]);
        }
        Tone::Danger => {
            stroke(&[(-0.34, -0.34), (0.34, 0.34)]);
            stroke(&[(0.34, -0.34), (-0.34, 0.34)]);
        }
    }
    if tone != Tone::Warning {
        c.arc(point(x, y), r - STROKE / 2., 0., TAU, STROKE, ink);
    }
}

#[cfg(test)]
mod tests {
    use organza::{NodeId, Role, Ui};

    use super::Tone;
    use crate::Theme;
    use crate::test_support::*;

    const TONES: [Tone; 4] = [Tone::Note, Tone::Success, Tone::Warning, Tone::Danger];

    fn words(ui: &Ui) -> Vec<NodeId> {
        ui.children(child(ui, child(ui, widget(ui), 0), 1))
    }

    #[test]
    fn each_tone_has_a_colour_and_a_sign_of_its_own() {
        for theme in [Theme::light(), Theme::dark()] {
            let drawn = TONES.map(|tone| {
                let mut ui = ui_with(theme.callout(tone, "Title", "Words").w(300.));
                let ink = theme.ink(tone);
                assert!(border_is(&ui, widget(&ui), ink.opacity(0.35)));
                assert!(!ui.wants_frame() && ui.next_wake().is_none());
                ui.prepare();
                let sign = |i: &&organza::scene::Instance| i.color == ink.pack_premul();
                let layers = (0..ui.layer_slots() as u32).filter(|&l| ui.layer_live(l));
                layers.flat_map(|l| ui.layer_instances(l).0.iter().filter(sign).map(|i| i.rect)).collect::<Vec<_>>()
            });
            for (i, one) in drawn.iter().enumerate() {
                assert!(!one.is_empty());
                assert!(drawn[..i].iter().all(|other| other != one), "the sign tells the tone without its colour");
            }
        }
    }

    #[test]
    fn an_empty_title_or_no_words_leave_one_line() {
        let theme = Theme::light();
        let shown = |title, line| {
            let ui = ui_with(theme.callout(Tone::Note, title, line));
            words(&ui).iter().map(|&id| ui.text(id).unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(shown("Saved", ""), ["Saved"]);
        assert_eq!(shown("", "Saved as a copy."), ["Saved as a copy."]);
        assert_eq!(shown("Saved", "As a copy."), ["Saved", "As a copy."]);
    }

    #[test]
    fn long_words_wrap_beside_the_sign_and_an_action_stands_at_the_right() {
        let (theme, log) = (Theme::light(), Log::default());
        let mut click = logging(&log);
        let action = theme.button("Free").flex_shrink_0().on_click(move |ui, _| click(ui, ()));
        let long = "The disk has 12 GB of its 500 GB left and the next copy needs 40 of them";
        let mut ui = ui_with(theme.callout(Tone::Warning, "Almost full", long).w(300.).child(action));
        let (all, said, action) = (widget(&ui), child(&ui, widget(&ui), 0), child(&ui, widget(&ui), 1));
        let b = |id| ui.bounds(id).unwrap();
        assert!(b(words(&ui)[1]).h > b(words(&ui)[0]).h * 1.5, "it wraps");
        assert!(b(said).right() < b(action).x && b(action).right() <= b(all).right() - 12.);
        assert!(b(words(&ui)[1]).bottom() < b(all).bottom());
        assert!((b(action).center().y - b(said).center().y).abs() < 0.5);
        click_on(&mut ui, action);
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn a_screen_reader_hears_the_name_that_the_app_gives_and_then_the_words() {
        let callout = || Theme::light().callout(Tone::Danger, "No network", "Nothing is saved.");
        let tree = ui_with(callout().access_label("Error")).access_tree();
        let found: Vec<_> = tree.iter().map(|n| (n.role, n.label.as_str())).collect();
        assert_eq!(found, [(Role::Group, "Error"), (Role::Text, "No network"), (Role::Text, "Nothing is saved.")]);
        let tree = ui_with(callout().role(Role::Status)).access_tree();
        assert_eq!((tree.len(), tree[0].label.as_str()), (1, "No network Nothing is saved."));
    }
}
