//! Small signs beside other words: badges, key caps and avatars.

use organza::{El, FONT_SEMIBOLD, Fit, ImageId, Key, Role, div, img, text};

use crate::{Theme, Tone};

/// The size of the words in a badge and on a key, as a share of the theme's.
const SMALL: f32 = 0.8;
/// The share of the tone's colour that fills a badge.
const TINT: f32 = 0.22;
/// The side of an avatar that the app does not size.
const AVATAR: f32 = 36.;

/// The first letters of the first and of the last word of `name`.
pub(crate) fn initials(name: &str) -> String {
    let mut firsts = name.split_whitespace().filter_map(|word| word.chars().find(|c| c.is_alphanumeric()));
    let (first, last) = (firsts.next(), firsts.next_back());
    first.into_iter().chain(last).flat_map(char::to_uppercase).collect()
}

impl Theme {
    /// A few words on a small tinted pill, such as "New", "Paid" or a count.
    /// The words are in the text colour, so that they can be read on every tint.
    /// It is one text node: `Ui::set_text` changes its words.
    pub fn badge(&self, words: &str, tone: Tone) -> El {
        self.sign(words).px(8.).rounded_full().bg(self.ink(tone).opacity(TINT)).text_color(self.text)
    }

    /// A key or a shortcut drawn as the cap of a key, with the words of
    /// [`Key::label`]: `⇧⌘N` on macOS and `Ctrl+Shift+N` elsewhere. Write the
    /// key as `&"cmd-shift-n".parse().expect("a key")`.
    pub fn key_cap(&self, key: &Key) -> El {
        self.sign(&key.label())
            .px(6.)
            .rounded(4.)
            .bg(self.surface)
            .border(1.)
            .border_color(self.border)
            .text_color(self.muted)
    }

    /// Words of a small size that keep to one line, in a box at least as wide as high.
    fn sign(&self, words: &str) -> El {
        let size = self.text_size * SMALL;
        text(words).text_size(size).whitespace_nowrap().text_center().flex_shrink_0().min_w(size * 1.618)
    }

    /// A round picture of someone, or the first letters of `name` while there
    /// is no picture. It is 36 px wide: chain `size` for another, and `text_size`
    /// for the letters. A screen reader says `name`; chain `access_hidden` when the
    /// name stands beside it.
    pub fn avatar(&self, name: &str, picture: Option<ImageId>) -> El {
        let round = match picture {
            Some(picture) => img(picture).object_fit(Fit::Cover),
            None => div()
                .flex_row()
                .items_center()
                .justify_center()
                .bg(self.pressed)
                .text_size(self.text_size * 0.9)
                .text_color(self.text)
                .child(text(initials(name)).font_weight(FONT_SEMIBOLD).whitespace_nowrap()),
        };
        round.role(Role::Image).access_label(name).flex_shrink_0().size(AVATAR).rounded_full()
    }
}

#[cfg(test)]
mod tests {
    use organza::{Image, Role, div};

    use super::{TINT, initials};
    use crate::test_support::*;
    use crate::{Theme, Tone};

    #[test]
    fn a_badge_is_a_text_in_a_pill_that_is_never_narrower_than_high() {
        let theme = Theme::light();
        let mut ui = ui_with(div().w(10.).flex_row().child(theme.badge("3", Tone::Danger)));
        let badge = child(&ui, widget(&ui), 0);
        let size = |ui: &organza::Ui| ui.layout_size(badge).unwrap();
        let before = size(&ui);
        assert!(before.w >= before.h - 0.5, "{before:?}");
        assert!(filled_with(&ui, badge, theme.danger.opacity(TINT)));
        ui.set_text(badge, "1024 new");
        ui.prepare();
        assert!(size(&ui).w > before.w && size(&ui).h == before.h, "it neither wraps nor shrinks");
        let node = &ui.access_tree()[0];
        assert_eq!((node.role, node.label.as_str()), (Role::Text, "1024 new"));
    }

    #[test]
    fn a_key_cap_shows_the_words_of_the_key() {
        let key: organza::Key = "cmd-shift-n".parse().unwrap();
        let ui = ui_with(div().flex_row().child(Theme::light().key_cap(&key)));
        let cap = child(&ui, widget(&ui), 0);
        assert_eq!(ui.text(cap), Some(key.label().as_str()));
        assert!(border_is(&ui, cap, Theme::light().border));
        assert_eq!(ui.access_tree()[0].label, key.label());
    }

    #[test]
    fn an_avatar_has_the_first_letters_of_the_name() {
        let names =
            ["Ada Lovelace", "ada", "Ada King of Lovelace", "  (Ada)  \"Lace\" ", "élodie ж", "王小明", "", "& -"];
        assert_eq!(names.map(initials), ["AL", "A", "AL", "AL", "ÉЖ", "王", "", ""]);
        let ui = ui_with(div().w(20.).flex_row().child(Theme::light().avatar("Ada Lovelace", None)));
        let round = child(&ui, widget(&ui), 0);
        assert_eq!(ui.layout_size(round).map(|s| (s.w, s.h)), Some((36., 36.)), "it keeps its size");
        assert_eq!(ui.text(child(&ui, round, 0)), Some("AL"));
        let node = &ui.access_tree()[0];
        assert_eq!((node.role, node.label.as_str(), ui.access_tree().len()), (Role::Image, "Ada Lovelace", 1));
    }

    #[test]
    fn an_avatar_with_a_picture_shows_that_and_no_letters() {
        let mut ui = ui_with(div());
        let picture = ui.add_image(Image::new(2, 1, vec![255; 8]).expect("two pixels"));
        let id = ui.append(ui.root(), Theme::light().avatar("Ada", Some(picture)).size(50.)).unwrap();
        ui.prepare();
        assert_eq!(ui.paint(id).and_then(|p| p.image.as_ref()).map(|i| i.id), Some(picture));
        assert!(ui.children(id).is_empty());
        assert_eq!(ui.layout_size(id).map(|s| (s.w, s.h)), Some((50., 50.)));
        assert_eq!(ui.access(id).and_then(|a| a.label.as_deref()), Some("Ada"));
    }
}
