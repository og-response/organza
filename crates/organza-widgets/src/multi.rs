//! A field that takes several of many options, and shows each as a tag.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::{Canvas, Cursor, El, Key, Lasting, Local, NodeId, PointerButton, Role, Slot, Ui};
use organza::{canvas, div, point, text, text_input};

use crate::callback::Callback;
use crate::find::{Found, Name};
use crate::select::chevron;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The width of a field the app does not size.
const WIDTH: f32 = 280.;
/// The height of a tag, and of the line that the user types in.
const TAG: f32 = 26.;
/// The space between two tags, and between them and the edge of the field.
const GAP: f32 = 4.;
/// The room for the arrow at the right.
const ARROW: f32 = 28.;
/// The least room for what the user types.
const TYPED: f32 = 60.;

struct Multi {
    /// Itself, for the crosses of its tags.
    me: Weak<Multi>,
    theme: Given<Theme>,
    options: Given<Rc<[Name]>>,
    chosen: Value<Vec<usize>>,
    root: Slot,
    /// The box of the tags, whose children are those of the options chosen.
    tags: Slot,
    field: Slot,
    /// The border that shows the focus.
    ring: Slot,
    /// The open list, and the box around it.
    open: RefCell<Option<(NodeId, Rc<Found>)>>,
    on_change: Callback<Vec<usize>>,
}

impl Multi {
    /// The options of `chosen` that there are, each once.
    fn fit(&self, chosen: &[usize]) -> Vec<usize> {
        let (count, mut fit) = (self.options.get().len(), Vec::with_capacity(chosen.len()));
        for &index in chosen {
            if index < count && !fit.contains(&index) {
                fit.push(index);
            }
        }
        fit
    }

    /// The open list, if there is one.
    fn list(&self, ui: &Ui) -> Option<(NodeId, Rc<Found>)> {
        self.open.borrow().clone().filter(|(panel, _)| ui.is_live(*panel))
    }

    /// Opens the list of all options under the field, unless it is open. Returns whether it is now.
    fn open(self: &Rc<Self>, ui: &mut Ui) -> bool {
        if self.list(ui).is_some() {
            return true;
        }
        let Some(root) = self.root.get().filter(|_| !self.options.get().is_empty()) else { return false };
        // The list must not keep the field, which keeps the list.
        let multi = Rc::downgrade(self);
        let names = (*self.options.get()).clone();
        let list = Found::with_marks(&self.theme.get(), names, Some(self.fit(&self.chosen.get())), move |ui, index| {
            if let Some(multi) = multi.upgrade() {
                multi.turn(ui, index);
            }
        });
        let back = self.clone();
        let panel = list.drop_under(ui, root, move |ui| {
            if let Some(field) = back.field.get().filter(|_| back.list(ui).is_some()) {
                ui.focus(field);
            }
        });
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
        true
    }

    /// Closes the list, and empties what was typed to find an option.
    fn close(&self, ui: &mut Ui) {
        if let Some((panel, _)) = self.open.borrow_mut().take() {
            ui.close_overlay(panel);
            self.expanded(ui, false);
        }
        self.forget(ui);
    }

    /// Empties the text field. Returns whether there was something in it.
    fn forget(&self, ui: &mut Ui) -> bool {
        let typed = self.field.get().filter(|&field| ui.input_text(field).is_some_and(|words| !words.is_empty()));
        if let Some(field) = typed {
            ui.set_input_text(field, "");
        }
        typed.is_some()
    }

    fn expanded(&self, ui: &mut Ui, open: bool) {
        if let Some(field) = self.field.get() {
            ui.set_access(field, |a| a.expanded = Some(open));
        }
    }

    /// Adds the option `index` for the user, or takes it away.
    fn turn(self: &Rc<Self>, ui: &mut Ui, index: usize) {
        let mut chosen = self.fit(&self.chosen.get());
        match chosen.iter().position(|&at| at == index) {
            Some(at) => _ = chosen.remove(at),
            None => chosen.push(index),
        }
        let found = self.forget(ui);
        if let Some((panel, list)) = self.list(ui).filter(|_| found) {
            list.find_in(ui, panel, "");
        }
        self.set(ui, chosen);
        if let Some((_, list)) = self.list(ui) {
            list.mark(ui, self.chosen.get(), Some(index));
        }
    }

    fn set(&self, ui: &mut Ui, chosen: Vec<usize>) {
        if self.chosen.put(chosen.clone()) {
            self.draw(ui, &chosen);
            self.chosen.tell(ui, &self.on_change, chosen);
        }
    }

    /// The user typed: finds what fits.
    fn typed(self: &Rc<Self>, ui: &mut Ui, field: NodeId) {
        let Some(query) = ui.input_text(field).map(str::to_string) else { return };
        self.open(ui);
        if let Some((panel, list)) = self.list(ui) {
            list.find_in(ui, panel, &query);
        }
    }

    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        if key.modifiers() != Default::default() {
            return false;
        }
        let empty = self.field.get().is_some_and(|field| ui.input_text(field) == Some(""));
        match (self.list(ui), key.name.as_str()) {
            (Some(_), "escape") => self.close(ui),
            (_, "backspace") if empty => {
                let mut chosen = self.fit(&self.chosen.get());
                if chosen.pop().is_some() {
                    self.set(ui, chosen);
                    if let Some((_, list)) = self.list(ui) {
                        list.mark(ui, self.chosen.get(), None);
                    }
                }
            }
            (Some((_, list)), _) => return list.key(ui, key),
            (None, "down" | "up") => return self.open(ui),
            _ => return false,
        }
        true
    }

    /// Shows the tags of `chosen`.
    fn draw(&self, ui: &mut Ui, chosen: &[usize]) {
        let Some(tags) = self.tags.get() else { return };
        ui.clear_children(tags);
        for &index in chosen {
            ui.append(tags, self.tag(index));
        }
        ui.set_style(tags, |s| {
            s.display = if chosen.is_empty() { organza::style::Display::None } else { organza::style::Display::Flex };
        });
    }

    /// The tag of the option `index`, with a cross that takes it away.
    fn tag(&self, index: usize) -> El {
        let (theme, options, multi) = (self.theme.get(), self.options.get(), self.me.clone());
        let (name, ink) = (options[index].text.as_str(), theme.muted);
        let cross = canvas(move |c: &mut Canvas| {
            let (w, h) = (c.size.w, c.size.h);
            c.line(point(0., 0.), point(w, h), 1.5, ink);
            c.line(point(w, 0.), point(0., h), 1.5, ink);
        });
        let remove = div()
            .flex_shrink_0()
            .size(theme.row_height(TAG) - 8.)
            .flex()
            .items_center()
            .justify_center()
            .rounded((theme.radius - 2.).max(0.))
            .cursor(Cursor::Pointer)
            .hover_bg(theme.pressed)
            .child(cross.size(8.))
            .on_press(move |ui, _, press| {
                if press.button == PointerButton::Primary
                    && let Some(multi) = multi.upgrade()
                {
                    if let Some(field) = multi.field.get() {
                        ui.focus(field);
                    }
                    if multi.chosen.get().contains(&index) {
                        multi.turn(ui, index);
                    }
                }
                true
            });
        div()
            .role(Role::ListItem)
            .access_label(name)
            .flex_row()
            .items_center()
            .gap(2.)
            .min_w_0()
            .h(theme.row_height(TAG))
            .pl(8.)
            .pr(4.)
            .rounded((theme.radius - 1.).max(0.))
            .bg(theme.hover)
            .child(text(name).truncate().min_w_0().text_size(theme.text_size - 1.).text_color(theme.text))
            .child(remove)
    }
}

impl Lasting for Multi {
    fn fits(&self, next: &Self) -> bool {
        self.chosen.fits(&next.chosen)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        let words = |options: Rc<Rc<[Name]>>| options.iter().map(|option| option.text.clone()).collect::<Vec<_>>();
        let options = words(self.options.get()) != words(next.options.get());
        self.options.take(&next.options);
        let look = self.theme.go_on(&next.theme);
        if options && self.open.borrow().is_some() {
            // The rows of the list are those of the old options.
            self.close(ui);
        }
        let before = self.chosen.get();
        self.chosen.go_on(ui, self, &next.chosen, false);
        if (look || options) && self.chosen.get() == before {
            self.show(ui, before);
        }
    }
}

impl Show<Vec<usize>> for Multi {
    fn show(&self, ui: &mut Ui, chosen: Vec<usize>) {
        // The value keeps an index without an option, which may come later.
        let chosen = self.fit(&chosen);
        self.draw(ui, &chosen);
        if let Some((_, list)) = self.list(ui) {
            list.mark(ui, chosen, None);
        }
    }
}

impl Theme {
    /// A field that takes several of many `options`, with those of `chosen`
    /// in it as tags, in the order they were chosen in. A press, Down or a
    /// letter opens the list of the options under it, with a check mark at each
    /// that is chosen, and what is typed finds options as in a
    /// [`Theme::combobox`]. A press or Enter adds the filled option or takes it
    /// away, and the list stays open. The cross of a tag takes it away too,
    /// and so does Backspace for the last one while nothing is typed. Escape
    /// and leaving the field close the list. The field grows with its tags.
    /// `on_change` gets the indices of all the options that are chosen now.
    /// Give it a [`Value`] to read and set them from outside.
    ///
    /// ```
    /// use organza::{Ui, div, size, text::FakeText};
    /// use organza_widgets::{Theme, Value};
    ///
    /// let maps = Value::new(vec![0]);
    /// let field = Theme::light().multi_select(&["Mirage", "Inferno", "Nuke"], &maps, |_, maps| println!("{maps:?}"));
    /// let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 100.), 1., div().child(field));
    /// maps.set(&mut ui, vec![1, 2]);
    /// ```
    pub fn multi_select(
        &self,
        options: &[&str],
        chosen: impl Into<Value<Vec<usize>>>,
        on_change: impl FnMut(&mut Ui, Vec<usize>) + 'static,
    ) -> El {
        let multi = Rc::new_cyclic(|me| Multi {
            me: me.clone(),
            theme: Given::new(self.clone()),
            options: Given::new(options.iter().map(|option| Name::new(option)).collect()),
            chosen: chosen.into(),
            root: Slot::default(),
            tags: Slot::default(),
            field: Slot::default(),
            ring: Slot::default(),
            open: RefCell::new(None),
            on_change: Callback::new(on_change),
        });
        let first = multi.fit(&multi.chosen.get());
        multi.chosen.shown_by(&multi);
        let tags = div()
            .slot(&multi.tags)
            .role(Role::List)
            .keep_children()
            .flex_row()
            .flex_wrap()
            .gap(GAP)
            .min_w_0()
            .when(first.is_empty(), El::hidden)
            .children(first.iter().map(|&index| multi.tag(index)));
        let (root, slot, ring) = (multi.root.clone(), multi.field.clone(), multi.ring.clone());
        let multi = Local::of(&multi);
        let (typed, keys, seen, pressed) = (multi.clone(), multi.clone(), multi.clone(), multi.clone());
        // One row of tags makes the field as high as the other controls.
        let tag = self.row_height(TAG);
        let around = (self.control_height() - tag) / 2. - 1.;
        let field = text_input("")
            .slot(&slot)
            .access_expanded(false)
            .flex_1()
            .min_w(TYPED)
            .h(tag)
            .px(5.)
            .py(((tag - self.line()) / 2.).max(0.))
            .text_size(self.text_size)
            .text_color(self.text)
            .selection_color(self.focus.opacity(0.3))
            .on_change(move |ui, field| typed.get().typed(ui, field))
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .on_focus_visible(move |ui, _, on| {
                let multi = seen.get();
                if let Some(ring) = multi.ring.get() {
                    ui.set_opacity(ring, if on { 1. } else { 0. });
                }
                if !on {
                    multi.close(ui);
                }
            });
        let ring = div()
            .slot(&ring)
            .absolute()
            .left(-1.)
            .right(-1.)
            .top(-1.)
            .bottom(-1.)
            .rounded(self.radius)
            .border(1.)
            .border_color(self.focus)
            .opacity(0.)
            .ignore_pointer();
        let ink = self.muted;
        let arrow = canvas(move |c: &mut Canvas| chevron(c, ink)).w(10.).h(6.);
        let arrow = div().absolute().right(10.).top(around).h(tag).flex().items_center().child(arrow);
        div()
            .local(&multi)
            .slot(&root)
            .relative()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(GAP)
            .w(WIDTH)
            .min_w_0()
            .p(around)
            .pr(ARROW)
            .cursor(Cursor::Text)
            .rounded(self.round())
            .bg(self.resting()[0])
            .border(1.)
            .border_color(self.edge())
            .hover_border_color(self.edge_over())
            .invalid_border_color(self.danger)
            .disabled_opacity(DISABLED)
            .child(tags)
            .child(field)
            .child(ring)
            .child(arrow)
            .on_press(move |ui, _, press| {
                let pressed = pressed.get();
                if press.button == PointerButton::Primary
                    && let Some(field) = pressed.field.get()
                {
                    ui.focus(field);
                    pressed.open(ui);
                }
                false
            })
    }
}

#[cfg(test)]
mod tests {
    use organza::{EditCommand, NodeId, Role, Ui, View, div, point};

    use crate::test_support::*;
    use crate::{Theme, Value};

    const MAPS: [&str; 5] = ["Mirage", "Inferno", "Nuke", "Ancient", "Dust II"];

    fn page(chosen: impl Into<Value<Vec<usize>>>, log: &Log<Vec<usize>>) -> Ui {
        let theme = Theme::light();
        let field = theme.multi_select(&MAPS, chosen, logging(log));
        ui_with(div().flex_col().items_start().child(field).child(theme.button("Next")))
    }

    fn part(ui: &Ui, index: usize) -> NodeId {
        child(ui, child(ui, widget(ui), 0), index)
    }

    fn typed(ui: &mut Ui, words: &str) {
        ui.edit(EditCommand::Insert(words.into()));
        ui.prepare();
    }

    /// The names of the tags.
    fn tags(ui: &Ui) -> Vec<String> {
        ui.children(part(ui, 0)).into_iter().map(|tag| ui.text(child(ui, tag, 0)).unwrap().to_string()).collect()
    }

    /// The names in the open list, with a `+` at a check mark and a `>` at the filled row.
    fn rows(ui: &Ui) -> Vec<String> {
        let field = child(ui, widget(ui), 0);
        let listed = ui.access_tree().into_iter().filter(|n| n.role == Role::ListItem);
        let mut rows: Vec<_> = listed.filter(|n| !ui.bounds(field).unwrap().contains(centre(ui, n.id))).collect();
        rows.sort_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y));
        let marked = |id| ui.paint(child(ui, id, 1)).is_some_and(|p| p.opacity > 0.);
        let name = |n: &organza::AccessNode| {
            format!("{}{}{}", if n.selected { ">" } else { "" }, if marked(n.id) { "+" } else { "" }, n.label)
        };
        rows.iter().map(name).collect()
    }

    #[test]
    fn enter_adds_the_option_that_was_found_and_the_list_stays_open() {
        let log = Log::default();
        let mut ui = page(vec![2], &log);
        tab(&mut ui);
        assert!(rows(&ui).is_empty(), "the focus alone opens nothing");
        typed(&mut ui, "du");
        assert_eq!(rows(&ui), [">Dust II"]);
        key(&mut ui, "enter");
        assert_eq!(
            (tags(&ui), log.borrow().last().cloned()),
            (vec!["Nuke".into(), "Dust II".into()], Some(vec![2, 4]))
        );
        assert_eq!(ui.input_text(part(&ui, 1)), Some(""), "what was typed has done its work");
        assert_eq!(rows(&ui), ["Mirage", "Inferno", "+Nuke", "Ancient", ">+Dust II"]);
        key(&mut ui, "enter");
        assert_eq!((tags(&ui), rows(&ui).last().unwrap().as_str()), (vec!["Nuke".to_string()], ">Dust II"));
        assert_eq!(ui.focused(), Some(part(&ui, 1)));
    }

    #[test]
    fn a_press_on_a_row_turns_it_and_escape_closes_the_list() {
        let log = Log::default();
        let mut ui = page(vec![], &log);
        let field = part(&ui, 1);
        click_on(&mut ui, field);
        for name in ["Inferno", "Mirage", "Inferno"] {
            let row = ui.access_tree().into_iter().find(|n| n.role == Role::ListItem && n.label == name);
            let row = row.unwrap().bounds;
            // The field has a tag of the same name above the list.
            let top = ui.bounds(child(&ui, widget(&ui), 0)).unwrap();
            let y =
                if top.contains(point(row.x, row.y)) { top.y + top.h + 4. + 1. + 4. + 32. + 16. } else { row.y + 16. };
            click(&mut ui, point(150., y));
        }
        assert_eq!(*log.borrow(), [vec![1], vec![1, 0], vec![0]]);
        key(&mut ui, "escape");
        assert_eq!((rows(&ui).len(), tags(&ui)), (0, vec!["Mirage".to_string()]));
        tab(&mut ui);
        settle(&mut ui);
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn a_cross_and_backspace_take_a_tag_away() {
        let log = Log::default();
        let mut ui = page(vec![0, 1, 3], &log);
        let cross = child(&ui, child(&ui, part(&ui, 0), 1), 1);
        click_on(&mut ui, cross);
        assert_eq!((tags(&ui), rows(&ui).len()), (vec!["Mirage".to_string(), "Ancient".into()], 0), "it opens nothing");
        typed(&mut ui, "x");
        assert!(!key(&mut ui, "backspace"), "the letter goes first");
        ui.edit(EditCommand::Delete(organza::Motion::Left));
        key(&mut ui, "backspace");
        key(&mut ui, "backspace");
        key(&mut ui, "backspace");
        assert_eq!(*log.borrow(), [vec![0, 3], vec![0], vec![]]);
        assert_eq!(ui.layout_size(child(&ui, widget(&ui), 0)).map(|s| s.h), Some(36.));
    }

    #[test]
    fn the_field_grows_with_its_tags_and_the_list_stays_under_it() {
        let mut ui = page(vec![], &Log::default());
        let root = child(&ui, widget(&ui), 0);
        let field = part(&ui, 1);
        click_on(&mut ui, field);
        for _ in 0..5 {
            key(&mut ui, "enter");
            key(&mut ui, "down");
        }
        let (field, list) = (ui.bounds(root).unwrap(), ui.bounds(ui.overlays()[0]).unwrap());
        assert!(field.h > 60., "{field:?}");
        assert_eq!((list.y, list.w), (field.y + field.h + 4., field.w));
        let last = *ui.children(part(&ui, 0)).last().unwrap();
        let last = ui.bounds(last).unwrap();
        assert!(last.x + last.w <= field.x + field.w && last.y + last.h <= field.y + field.h);
    }

    #[test]
    fn a_choice_set_from_outside_has_each_option_once_and_calls_nothing() {
        let (log, chosen) = (Log::default(), Value::new(vec![1, 9, 1, 0]));
        let mut ui = page(&chosen, &log);
        assert_eq!((tags(&ui), chosen.get()), (vec!["Inferno".to_string(), "Mirage".into()], vec![1, 9, 1, 0]));
        chosen.set(&mut ui, vec![4]);
        assert_eq!(tags(&ui), ["Dust II"]);
        assert!(log.borrow().is_empty());
        let label = ui.access_tree().into_iter().find(|n| n.role == Role::ListItem).map(|n| n.label);
        assert_eq!(label.as_deref(), Some("Dust II"));
    }

    #[test]
    fn a_view_draws_the_tags_of_its_state_in_its_colours() {
        let view = View::new((vec![0], false), |(chosen, dark): &(Vec<usize>, bool), view: &View<_>| {
            let theme = if *dark { Theme::dark() } else { Theme::light() };
            // At most two may be chosen.
            let set = view.on_value(|s: &mut (Vec<usize>, bool), now: Vec<usize>| {
                if now.len() <= 2 {
                    s.0 = now;
                }
            });
            div().flex_col().items_start().child(theme.multi_select(&MAPS, chosen, set))
        });
        let mut ui = ui_with(view.el());
        let field = part(&ui, 1);
        click_on(&mut ui, field);
        for name in ["nuke", "anc"] {
            typed(&mut ui, name);
            key(&mut ui, "enter");
        }
        assert_eq!(tags(&ui), ["Mirage", "Nuke"]);
        view.update(&mut ui, |s| *s = (vec![3], true));
        ui.prepare();
        assert_eq!(tags(&ui), ["Ancient"]);
        let tag = child(&ui, part(&ui, 0), 0);
        assert_eq!(ui.paint(tag).map(|p| p.bg), Some(Theme::dark().hover));
    }

    #[test]
    fn a_choice_waits_for_options_that_come_later() {
        let (log, chosen) = (Log::default(), Value::new(vec![2, 7]));
        let (maps, on_change) = (chosen.clone(), log.clone());
        let view = View::new(0, move |&count: &usize, _: &View<usize>| {
            let field = Theme::light().multi_select(&MAPS[..count], &maps, logging(&on_change));
            div().flex_col().items_start().child(field)
        });
        let mut ui = ui_with(view.el());
        assert_eq!((tags(&ui).len(), chosen.get()), (0, vec![2, 7]));
        view.update(&mut ui, |count| *count = 5);
        ui.prepare();
        assert_eq!((tags(&ui), chosen.get()), (vec!["Nuke".to_string()], vec![2, 7]));
        let field = part(&ui, 1);
        click_on(&mut ui, field);
        assert_eq!(rows(&ui), ["Mirage", "Inferno", ">+Nuke", "Ancient", "Dust II"]);
        key(&mut ui, "down");
        key(&mut ui, "enter");
        assert_eq!(*log.borrow(), [vec![2, 3]], "the user hears of options alone");
    }
}
