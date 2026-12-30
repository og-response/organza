//! Comboboxes: a text field that finds an option of a long list by a few of its letters.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use organza::{
    Anchor, AnchorAlign, Canvas, Color, El, Key, Lasting, Local, NodeId, Overlay, PointerButton, Slot, Ui, canvas, div,
    point,
};

use crate::callback::Callback;
use crate::find::{Found, Name, ROW};
use crate::select::chevron;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The width of a combobox the app does not size.
const WIDTH: f32 = 200.;
/// The room for the arrow at the right.
const ARROW: f32 = 30.;
/// The most options in view.
const MOST: f32 = 8.;

struct Combo {
    theme: Given<Theme>,
    options: Given<Rc<[Name]>>,
    chosen: Value<usize>,
    root: Slot,
    field: Slot,
    /// The open list, and the box around it.
    open: RefCell<Option<(NodeId, Rc<Found>)>>,
    on_change: Callback<usize>,
}

impl Combo {
    /// The open list, if there is one.
    fn list(&self, ui: &Ui) -> Option<(NodeId, Rc<Found>)> {
        self.open.borrow().clone().filter(|(panel, _)| ui.is_live(*panel))
    }

    /// Opens the list of all options under the field, or gives the open one.
    fn open(self: &Rc<Self>, ui: &mut Ui) -> Option<Rc<Found>> {
        if let Some((_, list)) = self.list(ui) {
            return Some(list);
        }
        let root = self.root.get().filter(|_| !self.options.get().is_empty())?;
        // The list must not keep the combobox, which keeps the list.
        let combo = Rc::downgrade(self);
        let list =
            Found::new(&self.theme.get(), (*self.options.get()).clone(), Some(self.chosen.get()), move |ui, index| {
                if let Some(combo) = combo.upgrade() {
                    combo.take(ui, index);
                }
            });
        let back = self.clone();
        let panel = div()
            .flex_col()
            .h(list.height().min(MOST * ROW))
            .bg(self.theme.get().surface)
            .border(1.)
            .border_color(self.theme.get().border)
            .rounded(self.theme.get().radius)
            .shadow(Color::BLACK.opacity(0.2), point(0., 4.), 16., 0.)
            // The field keeps the focus, whatever is pressed here.
            .on_press(move |ui, _, _| {
                if let Some(field) = back.field.get().filter(|_| back.list(ui).is_some()) {
                    ui.focus(field);
                }
                true
            })
            .child(list.el().flex_1().min_h_0());
        let anchor = Anchor { node: root, gap: 4., align: AnchorAlign::Start, match_width: true };
        let panel =
            ui.open_overlay(panel, Overlay { modal: false, on_dismiss: None, owner: Some(root), anchor: Some(anchor) });
        *self.open.borrow_mut() = Some((panel, list.clone()));
        self.expanded(ui, true);
        // A focus that comes and goes between two frames is not told to the field.
        let left = self.clone();
        ui.after(panel, Duration::ZERO, move |ui, _| {
            if left.field.get() != ui.focused() {
                left.close(ui);
            }
        });
        ui.layout();
        list.reveal(ui);
        Some(list)
    }

    /// Closes the list and shows the chosen option in the field again.
    fn close(&self, ui: &mut Ui) {
        if let Some((panel, _)) = self.open.borrow_mut().take() {
            ui.close_overlay(panel);
            self.expanded(ui, false);
        }
        self.show(ui, self.chosen.get());
    }

    fn expanded(&self, ui: &mut Ui, open: bool) {
        if let Some(field) = self.field.get() {
            ui.set_access(field, |a| a.expanded = Some(open));
        }
    }

    fn take(&self, ui: &mut Ui, index: usize) {
        let other = self.chosen.put(index);
        self.close(ui);
        if let Some(field) = self.field.get() {
            ui.focus(field);
        }
        if other {
            self.chosen.tell(ui, &self.on_change, index);
        }
    }

    /// The user typed: finds what fits.
    fn typed(self: &Rc<Self>, ui: &mut Ui, field: NodeId) {
        let Some(query) = ui.input_text(field).map(str::to_string) else { return };
        let Some(list) = self.open(ui) else { return };
        list.find(ui, &query);
        if let Some((panel, _)) = self.list(ui) {
            let height = list.height().min(MOST * ROW);
            ui.set_style(panel, |s| s.size.height = organza::style::Dimension::Length(height));
        }
    }

    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        let plain = key.modifiers() == Default::default();
        match (self.list(ui), key.name.as_str()) {
            (Some(_), "escape") => {
                self.close(ui);
                true
            }
            (Some((_, list)), _) => plain && list.key(ui, key),
            (None, "down" | "up") if plain => self.open(ui).is_some(),
            _ => false,
        }
    }
}

impl Lasting for Combo {
    fn fits(&self, next: &Self) -> bool {
        self.chosen.fits(&next.chosen)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.theme.take(&next.theme);
        let words = |options: Rc<Rc<[Name]>>| options.iter().map(|option| option.text.clone()).collect::<Vec<_>>();
        let anew = words(self.options.get()) != words(next.options.get());
        self.options.take(&next.options);
        if anew && self.open.borrow().is_some() {
            // The rows of the list are those of the old options.
            self.close(ui);
        }
        self.chosen.go_on(ui, self, &next.chosen, anew);
    }
}

impl Show<usize> for Combo {
    /// Shows option `index` in the field.
    fn show(&self, ui: &mut Ui, index: usize) {
        let options = self.options.get();
        let words = options.get(index).map_or("", |option| option.text.as_str());
        if let Some(field) = self.field.get()
            && ui.input_text(field) != Some(words)
        {
            ui.set_input_text(field, words);
        }
    }
}

impl Theme {
    /// A field that finds one of many `options` as the user types, with the
    /// option `chosen` in it. A press, Down or a letter opens the list under it.
    /// It holds the options with every word that was typed, the ones that
    /// start with it first. Down, Up, Page Down and Page Up go through them,
    /// and a press or Enter takes one, which calls `on_change` with its index
    /// when it is another one. Escape and leaving the field close the list and
    /// put the chosen option back. A `chosen` past the end leaves the field
    /// empty. Only the options in view are nodes, so it serves thousands. Give
    /// it a [`Value`] to read and set the choice from outside. For a few
    /// options use [`Theme::select`].
    pub fn combobox(
        &self,
        options: &[&str],
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let chosen = chosen.into();
        let shown = options.get(chosen.get()).copied().unwrap_or("");
        let combo = Rc::new(Combo {
            theme: Given::new(self.clone()),
            options: Given::new(options.iter().map(|option| Name::new(option)).collect()),
            chosen,
            root: Slot::default(),
            field: Slot::default(),
            open: RefCell::new(None),
            on_change: Callback::new(on_change),
        });
        combo.chosen.shown_by(&combo);
        let (root, slot) = (combo.root.clone(), combo.field.clone());
        let combo = Local::of(&combo);
        let (typed, keys, left, pressed) = (combo.clone(), combo.clone(), combo.clone(), combo.clone());
        let field = self
            .text_field(shown)
            .slot(&slot)
            .access_expanded(false)
            .w_full()
            .pr(ARROW)
            .on_change(move |ui, field| typed.get().typed(ui, field))
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .on_focus_visible(move |ui, _, on| {
                if !on {
                    left.get().close(ui);
                }
            });
        let ink = self.muted;
        let arrow = canvas(move |c: &mut Canvas| chevron(c, ink)).w(10.).h(6.);
        let arrow =
            div().absolute().right(1.).top(0.).bottom(0.).w(ARROW).flex().items_center().justify_center().child(arrow);
        div().local(&combo).slot(&root).relative().w(WIDTH).min_w_0().child(field).child(arrow).on_press(
            move |ui, _, press| {
                let pressed = pressed.get();
                if press.button == PointerButton::Primary
                    && let Some(field) = pressed.field.get()
                {
                    ui.focus(field);
                    pressed.open(ui);
                }
                false
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use organza::{Ui, div, point};

    use crate::test_support::*;
    use crate::{Theme, Value};

    const CITIES: [&str; 5] = ["Paris", "New York", "York", "Rome", "Prague"];

    fn typed(ui: &mut Ui, words: &str) {
        ui.edit(organza::EditCommand::Insert(words.into()));
        ui.prepare();
    }

    /// The names of the rows, from the top, with a `>` before the filled one.
    fn rows(ui: &Ui) -> Vec<String> {
        let mut rows: Vec<_> = ui.access_tree().into_iter().filter(|n| n.role == organza::Role::ListItem).collect();
        rows.sort_by_key(|n| n.index);
        rows.into_iter().map(|n| if n.selected { format!(">{}", n.label) } else { n.label }).collect()
    }

    fn page(chosen: impl Into<Value<usize>>, log: &Log<usize>) -> Ui {
        ui_with(div().items_start().flex().child(Theme::light().combobox(&CITIES, chosen, logging(log))))
    }

    fn field(ui: &Ui) -> organza::NodeId {
        child(ui, child(ui, widget(ui), 0), 0)
    }

    #[test]
    fn letters_find_options_and_enter_takes_the_filled_one() {
        let log = Log::default();
        let mut ui = page(usize::MAX, &log);
        tab(&mut ui);
        assert!(rows(&ui).is_empty(), "the focus alone opens nothing");
        typed(&mut ui, "yo");
        assert_eq!(rows(&ui), [">York", "New York"], "the one that starts with it comes first");
        key(&mut ui, "down");
        assert_eq!(rows(&ui), ["York", ">New York"]);
        key(&mut ui, "enter");
        assert_eq!((ui.input_text(field(&ui)), log.borrow().as_slice()), (Some("New York"), &[1][..]));
        assert!(rows(&ui).is_empty(), "the list closes");
        assert_eq!(ui.focused(), Some(field(&ui)), "the field keeps the focus");
    }

    #[test]
    fn a_press_opens_all_options_and_one_on_a_row_takes_it() {
        let log = Log::default();
        let mut ui = page(3, &log);
        let field = field(&ui);
        click_on(&mut ui, field);
        assert_eq!(rows(&ui), ["Paris", "New York", "York", ">Rome", "Prague"]);
        let row = ui.access_tree().into_iter().find(|n| n.label == "Prague").unwrap();
        click(&mut ui, point(row.bounds.x + 20., row.bounds.y + 10.));
        assert_eq!((ui.input_text(field), log.borrow().as_slice()), (Some("Prague"), &[4][..]));
        assert_eq!((rows(&ui).len(), ui.focused()), (0, Some(field)));
    }

    #[test]
    fn escape_and_leaving_the_field_put_the_chosen_option_back() {
        let log = Log::default();
        let page = div()
            .flex_col()
            .items_start()
            .child(Theme::light().combobox(&CITIES, 0, logging(&log)))
            .child(Theme::light().button("Next"));
        let mut ui = ui_with(page);
        let field = field(&ui);
        tab(&mut ui);
        ui.set_input_text(field, "");
        typed(&mut ui, "rom");
        assert_eq!(rows(&ui), [">Rome"]);
        key(&mut ui, "escape");
        assert_eq!((ui.input_text(field), rows(&ui).len()), (Some("Paris"), 0));
        typed(&mut ui, "x");
        assert!(rows(&ui).is_empty(), "nothing fits");
        assert!(!key(&mut ui, "enter"), "so Enter takes nothing");
        tab(&mut ui);
        settle(&mut ui);
        assert_eq!((ui.input_text(field), ui.focused() == Some(field)), (Some("Paris"), false));
        assert!(log.borrow().is_empty());
        assert!(!ui.wants_frame(), "it rests");
    }

    #[test]
    fn ten_thousand_options_make_only_the_rows_in_view() {
        let names: Vec<String> = (0..10_000).map(|i| format!("Option {i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let log = Log::default();
        let mut ui = ui_with(div().flex().items_start().child(Theme::light().combobox(&names, 9_000, logging(&log))));
        tab(&mut ui);
        let before = ui.node_count();
        key(&mut ui, "down");
        assert!(ui.node_count() - before < 80, "{} nodes", ui.node_count() - before);
        assert!(rows(&ui).contains(&">Option 9000".to_string()), "the chosen one is in view");
        key(&mut ui, "pagedown");
        key(&mut ui, "enter");
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn the_list_closes_when_the_focus_goes_before_a_frame_saw_it() {
        let log = Log::default();
        let mut ui = page(0, &log);
        let at = centre(&ui, child(&ui, widget(&ui), 0));
        ui.dispatch(organza::Event::MouseDown { pos: at });
        ui.dispatch(organza::Event::MouseUp { pos: at });
        assert_eq!(ui.overlays().len(), 1);
        ui.blur();
        ui.prepare();
        assert_eq!(ui.overlays().len(), 0);
    }

    #[test]
    fn a_value_set_from_outside_is_shown_and_not_told() {
        let (log, value) = (Log::default(), Value::new(0));
        let mut ui = page(&value, &log);
        value.set(&mut ui, 2);
        ui.prepare();
        assert_eq!((ui.input_text(field(&ui)), log.borrow().len()), (Some("York"), 0));
    }
}
