//! What stands where content will be: skeletons while it loads, and an empty state when there is none.

use organza::{El, FONT_SEMIBOLD, Role, div, text};

use crate::Theme;

impl Theme {
    /// A plain grey bar in the place of something that is still loading, as
    /// high as a line of text and as wide as its parent. Chain `w`, `h` and
    /// `rounded` to give it the shape of what will come. It stands still, so
    /// that it costs nothing while the user waits. A screen reader does not
    /// mention it: give the box around several of them `role(Role::Progress)` and
    /// an `access_label` with what is loading.
    pub fn skeleton(&self) -> El {
        div().w_full().h(self.text_size).rounded(4.).bg(self.pressed)
    }

    /// What a list shows when there is nothing in it: a `title` that says so and
    /// `words` that say what to do, in the middle. Chain the action under them
    /// with `child`, such as a button, and `flex_1` or `size_full` to fill the
    /// place of the list. When a search finds nothing, chain `role(Role::Status)`
    /// and a screen reader says it.
    pub fn empty_state(&self, title: &str, words: &str) -> El {
        let title = text(title).text_size(self.text_size * 1.15).font_weight(FONT_SEMIBOLD).text_color(self.text);
        let words = text(words).text_size(self.text_size).text_color(self.muted).max_w(320.).pb(10.);
        div()
            .role(Role::Group)
            .flex_col()
            .items_center()
            .justify_center()
            .gap(6.)
            .p(24.)
            .min_w_0()
            .text_center()
            .child(title)
            .child(words)
    }
}

#[cfg(test)]
mod tests {
    use organza::{Role, div};

    use crate::Theme;
    use crate::test_support::*;

    #[test]
    fn a_skeleton_fills_its_parent_or_the_size_that_the_app_gives_and_stands_still() {
        let theme = Theme::light();
        let page = div().w(200.).flex_col().child(theme.skeleton()).child(theme.skeleton().w(90.).h(40.));
        let ui = ui_with(page);
        let size = |index| ui.layout_size(child(&ui, widget(&ui), index)).map(|s| (s.w, s.h));
        assert_eq!((size(0), size(1)), (Some((200., theme.text_size)), Some((90., 40.))));
        assert!(filled_with(&ui, child(&ui, widget(&ui), 0), theme.pressed));
        assert!(ui.access_tree().is_empty());
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn an_empty_state_stands_in_the_middle_and_its_action_works() {
        let (theme, log) = (Theme::light(), Log::default());
        let mut click = logging(&log);
        let action = theme.button("New note").on_click(move |ui, _| click(ui, ()));
        let mut ui = ui_with(theme.empty_state("No notes yet", "Write the first one.").size_full().child(action));
        let state = widget(&ui);
        let bounds = |index| ui.bounds(child(&ui, state, index)).unwrap();
        for index in 0..3 {
            assert!((bounds(index).center().x - 200.).abs() < 0.5);
        }
        assert!((bounds(0).y - (300. - bounds(2).bottom())).abs() < 0.5, "as much above as below");
        let roles: Vec<_> = ui.access_tree().iter().map(|n| (n.role, n.label.clone())).collect();
        let named = |role, label: &str| (role, label.to_string());
        let wanted = [
            named(Role::Group, ""),
            named(Role::Text, "No notes yet"),
            named(Role::Text, "Write the first one."),
            named(Role::Button, "New note"),
        ];
        assert_eq!(roles, wanted);
        tab(&mut ui);
        key(&mut ui, "enter");
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn as_a_status_it_is_said_in_one_sentence() {
        let ui = ui_with(Theme::light().empty_state("Nothing found", "Try another word.").role(Role::Status));
        let tree = ui.access_tree();
        assert_eq!((tree.len(), tree[0].label.as_str()), (1, "Nothing found Try another word."));
    }
}
