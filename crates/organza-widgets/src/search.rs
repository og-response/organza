//! A field to search with: a text field with a glass, which one press empties.

use std::f32::consts::TAU;
use std::rc::Rc;

use organza::style::Display;
use organza::{Canvas, Color, El, Key, Lasting, Local, Role, Slot, Ui, canvas, div, point};

use crate::callback::Callback;
use crate::shortcut::cross;
use crate::theme::DISABLED;
use crate::value::Show;
use crate::{Theme, Value};

/// The side of the glass, and its space to the edge and to the words.
const GLASS: f32 = 14.;
const EDGE: f32 = 10.;
const BESIDE: f32 = 7.;
/// The side of the box of the cross, and its space to the edge.
const CROSS: f32 = 20.;
const RIM: f32 = 5.;

/// The least width, which has room for the glass, the cross and a word.
const LEAST: f32 = 110.;

/// The words of a [`Theme::search_field`]. They are English by default.
#[derive(Clone, Debug)]
pub struct SearchOptions {
    /// What it says while it is empty, which is its name for a screen reader too: "Search".
    pub placeholder: String,
    /// What a screen reader calls the cross: "Clear".
    pub clear: String,
    /// The key that brings the user here. It shows at the right while the field is empty and without the focus. The app
    /// binds the key itself, with `Ui::focus` of what `field` holds.
    pub key: Option<Key>,
    /// The slot that gets the text input.
    pub field: Slot,
}

impl Default for SearchOptions {
    fn default() -> SearchOptions {
        SearchOptions { placeholder: "Search".into(), clear: "Clear".into(), key: None, field: Slot::default() }
    }
}

struct Search {
    words: Value<String>,
    field: Slot,
    clear: Slot,
    hint: Slot,
    on_change: Callback<String>,
}

impl Search {
    /// Shows the cross when there is something to clear, and else the key.
    fn fit(&self, ui: &mut Ui) {
        let is_empty = self.words.get().is_empty();
        let has_focus = self.field.get().is_some() && self.field.get() == ui.focused();
        for (slot, on) in [(&self.clear, !is_empty), (&self.hint, is_empty && !has_focus)] {
            if let Some(id) = slot.get() {
                ui.set_style(id, |s| s.display = if on { Display::Flex } else { Display::None });
            }
        }
    }

    /// Takes the `words` of the user.
    fn change(&self, ui: &mut Ui, words: String) {
        if self.words.put(words.clone()) {
            self.fit(ui);
            self.words.tell(ui, &self.on_change, words);
        }
    }

    fn typed(&self, ui: &mut Ui) {
        if let Some(words) = self.field.get().and_then(|id| ui.input_text(id)).map(str::to_string) {
            self.change(ui, words);
        }
    }

    /// Empties the field. Returns whether there was something in it.
    fn empty(&self, ui: &mut Ui) -> bool {
        let Some(field) = self.field.get().filter(|_| !self.words.get().is_empty()) else { return false };
        ui.set_input_text(field, "");
        self.change(ui, String::new());
        true
    }
}

impl Lasting for Search {
    fn fits(&self, next: &Self) -> bool {
        self.words.fits(&next.words)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.words.go_on(ui, self, &next.words, false);
        self.fit(ui);
    }
}

impl Show<String> for Search {
    fn show(&self, ui: &mut Ui, words: String) {
        if let Some(field) = self.field.get().filter(|&field| ui.input_text(field) != Some(&words)) {
            ui.set_input_text(field, &words);
        }
        self.fit(ui);
    }
}

/// A glass with a handle.
fn glass(ink: Color) -> El {
    let draw = move |c: &mut Canvas| {
        c.arc(point(6., 6.), 4.75, 0., TAU, 1.5, ink);
        c.line(point(9.6, 9.6), point(13., 13.), 1.5, ink);
    };
    canvas(draw).size(GLASS)
}

impl Theme {
    /// A field to search with: a [`Theme::text_field`] with a glass at its left
    /// and a cross at its right that empties it. `on_change` is called with the
    /// words on each change by the user. Escape empties it too, and in an empty
    /// field Escape is left to the app, which may close the search. It is 200 px wide unless the app sets a
    /// width, and may shrink in a narrow row. Give it a [`Value`] to read and set the words from
    /// outside. To choose one of some names use [`Theme::combobox`].
    ///
    /// ```
    /// use organza_widgets::{SearchOptions, Theme};
    ///
    /// let options = SearchOptions { key: "cmd-f".parse().ok(), ..Default::default() };
    /// let input = options.field.clone();
    /// let search = Theme::light().search_field(String::new(), &options, |_, words| println!("{words}"));
    /// // Later, when Command-F is pressed: ui.focus(input.get()?)
    /// # let _ = (search, input);
    /// ```
    pub fn search_field(
        &self,
        words: impl Into<Value<String>>,
        options: &SearchOptions,
        on_change: impl FnMut(&mut Ui, String) + 'static,
    ) -> El {
        let words = words.into();
        let now = words.get();
        let search = Rc::new(Search {
            words,
            field: options.field.clone(),
            clear: Slot::default(),
            hint: Slot::default(),
            on_change: Callback::new(on_change),
        });
        search.words.shown_by(&search);
        let shared = Local::of(&search);
        let (typed, keys, focused, pressed) = (shared.clone(), shared.clone(), shared.clone(), shared.clone());
        let field = self
            .text_field(&now)
            .slot(&search.field)
            .placeholder(&options.placeholder)
            .w_full()
            .pl(EDGE + GLASS + BESIDE)
            .pr(RIM + CROSS + RIM)
            .on_change(move |ui, _| typed.get().typed(ui))
            .on_key(move |ui, _, key| {
                key.name == "escape" && key.modifiers() == Default::default() && keys.get().empty(ui)
            })
            .on_focus_visible(move |ui, _, _| focused.get().fit(ui));
        // They lie over the middle of the height.
        let over = || div().absolute().top(0.).bottom(0.).flex_row().items_center();
        let clear = div()
            .role(Role::Button)
            .access_label(&*options.clear)
            .flex_row()
            .items_center()
            .justify_center()
            .size(CROSS)
            .rounded(4.)
            .hover_bg(self.hover)
            .child(cross(self.muted))
            .on_click(move |ui, _| {
                let search = pressed.get();
                search.empty(ui);
                if let Some(field) = search.field.get() {
                    ui.focus(field);
                }
            });
        let clear = over().right(RIM).slot(&search.clear).when(now.is_empty(), El::hidden).child(clear);
        let hint = options.key.as_ref().map(|key| {
            let hint = over().right(EDGE).slot(&search.hint).ignore_pointer().access_hidden();
            hint.when(!now.is_empty(), El::hidden).child(self.key_cap(key))
        });
        div()
            .local(&shared)
            .relative()
            .w(200.)
            .min_w(LEAST)
            .h(self.control_height())
            .disabled_opacity(DISABLED)
            .child(field)
            .child(over().left(EDGE).ignore_pointer().access_hidden().child(glass(self.muted)))
            .child(clear)
            .children(hint)
    }
}

#[cfg(test)]
mod tests {
    use organza::{EditCommand, NodeId, Role, Ui, View, div};

    use super::SearchOptions;
    use crate::test_support::*;
    use crate::{Theme, Value};

    /// A field with `words` in it that has the focus.
    fn search(words: impl Into<Value<String>>, log: &Log<String>) -> (Ui, NodeId) {
        let options = SearchOptions { key: "cmd-f".parse().ok(), ..Default::default() };
        let mut ui = ui_with(Theme::light().search_field(words, &options, logging(log)));
        tab(&mut ui);
        let field = options.field.get().unwrap();
        assert_eq!(ui.focused(), Some(field));
        (ui, field)
    }

    fn cross(ui: &Ui) -> Option<organza::Point> {
        ui.access_tree().into_iter().find(|n| n.role == Role::Button).map(|n| n.bounds.center())
    }

    #[test]
    fn typing_tells_the_app_and_the_cross_empties_the_field_and_keeps_the_focus() {
        let log = Log::default();
        let (mut ui, field) = search("", &log);
        assert_eq!(cross(&ui), None, "nothing to clear");
        ui.edit(EditCommand::Insert("ada".into()));
        ui.prepare();
        let at = cross(&ui).expect("a cross");
        click(&mut ui, at);
        assert_eq!((ui.input_text(field), cross(&ui), ui.focused()), (Some(""), None, Some(field)));
        assert_eq!(*log.borrow(), ["ada", ""]);
    }

    #[test]
    fn escape_empties_the_field_and_is_left_to_the_app_when_there_is_nothing_in_it() {
        let (log, left) = (Log::default(), Log::default());
        let mut leave = logging(&left);
        let field = Theme::light().search_field("ada", &SearchOptions::default(), logging(&log));
        let mut ui = ui_with(div().child(field).on_key(move |ui, _, key| {
            leave(ui, key.name.clone());
            true
        }));
        tab(&mut ui);
        key(&mut ui, "escape");
        assert_eq!((log.borrow().as_slice(), left.borrow().len()), (&[String::new()][..], 0));
        key(&mut ui, "escape");
        assert_eq!((log.borrow().len(), left.borrow().as_slice()), (1, &["escape".to_string()][..]));
    }

    #[test]
    fn the_app_sets_the_words_and_hears_nothing_of_that() {
        let (log, words) = (Log::default(), Value::new(String::new()));
        let (mut ui, field) = search(&words, &log);
        words.set(&mut ui, "ada".into());
        ui.prepare();
        assert_eq!((ui.input_text(field), cross(&ui).is_some(), log.borrow().len()), (Some("ada"), true, 0));
    }

    #[test]
    fn it_is_as_high_as_other_controls_and_shows_its_key_only_at_rest() {
        let options = SearchOptions { key: "cmd-f".parse().ok(), ..Default::default() };
        for theme in [Theme::light(), Theme::dark().compact()] {
            let mut ui = ui_with(theme.search_field("", &options, |_, _| {}));
            let hint = |ui: &Ui| ui.bounds(child(ui, widget(ui), 3)).is_some_and(|b| b.w > 0.);
            assert_eq!(ui.bounds(widget(&ui)).unwrap().h, theme.control);
            assert!(hint(&ui));
            tab(&mut ui);
            ui.prepare();
            assert!(!hint(&ui), "the user is here already");
        }
    }

    #[test]
    fn what_was_typed_stays_when_a_view_draws_the_page_again() {
        let options = SearchOptions::default();
        let field = options.field.clone();
        let view = View::new(String::new(), move |words: &String, view: &View<String>| {
            let search =
                Theme::light().search_field(words, &options, view.on_value(|words: &mut String, to| *words = to));
            div().flex_col().child(search).child(organza::text(words.clone()))
        });
        let mut ui = ui_with(view.el());
        tab(&mut ui);
        for letter in ["a", "d", "a"] {
            ui.edit(EditCommand::Insert(letter.into()));
            ui.prepare();
        }
        assert_eq!((ui.input_text(field.get().unwrap()), ui.focused()), (Some("ada"), field.get()));
        assert!(cross(&ui).is_some());
    }
}
