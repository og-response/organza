//! What outlives the nodes of a widget that the app has a handle to, such as a table: its data. So the app can take the
//! widget off the page and put it back, or show another one in its place.

use std::cell::{Cell, OnceCell, RefCell};
use std::ops::Deref;
use std::rc::{Rc, Weak};

use organza::{DrawRun, Slot, Ui, draw_run};

/// The data `S` of a widget: what the app gave to it, and what the user did with it. `W` is the state of the nodes that
/// show it, which are made anew for each page that the widget comes to.
pub(crate) struct Kept<S, W> {
    data: S,
    /// The states of the nodes that show it, the latest last. An element of it may be thrown away or be on no page yet.
    shown_by: RefCell<Vec<Weak<W>>>,
    made: Made,
    /// The widget that took over what the app gave to this one.
    became: OnceCell<Rc<Kept<S, W>>>,
}

impl<S, W> Kept<S, W> {
    /// Whether this widget goes on as `next`, which a view drew in its place: when `next` is the same one, or when the view
    /// makes the widget anew each time that it draws. Those that the app keeps have nodes of their own.
    pub fn fits(&self, next: &Kept<S, W>) -> bool {
        std::ptr::eq(self, next) || self.made.is_before(&next.made)
    }

    /// Notes that `page` shows it, and that it is the latest that does.
    fn show_in(&self, page: &Rc<W>) {
        let mut pages = self.shown_by.borrow_mut();
        pages.retain(|held| held.strong_count() > 0 && !std::ptr::eq(held.as_ptr(), Rc::as_ptr(page)));
        pages.push(Rc::downgrade(page));
    }

    /// Goes on in `page` after a view drew it again as `next`. The state that was made for that, `drawn`, has the same nodes
    /// and is no other place. Returns whether `next` is another one, and what the app gave to it is to be taken over.
    /// Handles to `next` are handles to this one from now on.
    pub fn go_on(self: &Rc<Self>, page: &Rc<W>, next: &Rc<Self>, drawn: &Rc<W>) -> bool {
        self.shown_by.borrow_mut().retain(|held| !std::ptr::eq(held.as_ptr(), Rc::as_ptr(drawn)));
        self.show_in(page);
        let is_other = !Rc::ptr_eq(self, next);
        if is_other {
            next.became.get_or_init(|| self.clone());
        }
        is_other
    }

    /// Runs `change` on the states of the nodes that show it beside `page`: at once on those in the page of `ui`, such as
    /// the ones in a dialog, and on those in other windows when this event or frame is over.
    pub fn elsewhere(&self, ui: &mut Ui, page: &W, change: impl Fn(&Rc<W>, &mut Ui) + Clone + 'static)
    where
        W: OnPage,
    {
        let pages: Vec<Rc<W>> = self.shown_by.borrow().iter().filter_map(Weak::upgrade).collect();
        for other in pages {
            if other.is_there(ui) {
                if other.view().get() != page.view().get() {
                    change(&other, ui);
                }
            } else if let Some(window) = other.view().window().filter(|&window| window != ui.window_id()) {
                let (other, change) = (Rc::downgrade(&other), change.clone());
                ui.in_window(window, move |ui| {
                    if let Some(other) = other.upgrade().filter(|other| other.is_there(ui)) {
                        change(&other, ui);
                    }
                });
            }
        }
    }
}

/// Which run of a view made a widget while it drew, if one did.
pub(crate) struct Made {
    by: Option<DrawRun>,
    /// Whether a later run of that view drew it again, so it is one that the app keeps. A handler or another view may show
    /// one that is made anew too, as in a dialog.
    is_drawn_again: Cell<bool>,
}

impl Made {
    pub fn now() -> Made {
        Made { by: draw_run(), is_drawn_again: Cell::new(false) }
    }

    /// Notes that an element of the widget is made now.
    pub fn note_drawn(&self) {
        if is_after(&draw_run(), &self.by) {
            self.is_drawn_again.set(true);
        }
    }

    /// Whether `next` is a later version of this one: a view makes the widget anew each time that it draws.
    pub fn is_before(&self, next: &Made) -> bool {
        is_after(&next.by, &self.by) && !self.is_drawn_again.get() && !next.is_drawn_again.get()
    }
}

/// Whether `run` is a later run of the view that `before` is one of.
fn is_after(run: &Option<DrawRun>, before: &Option<DrawRun>) -> bool {
    run.as_ref().zip(before.as_ref()).is_some_and(|(run, before)| run.is_after(before))
}

impl<S, W> Deref for Kept<S, W> {
    type Target = S;

    fn deref(&self) -> &S {
        &self.data
    }
}

/// A handle of the app to a widget. A clone is one to the same widget.
pub(crate) struct Handle<S, W>(Rc<Kept<S, W>>);

impl<S, W> Handle<S, W> {
    /// The first handle to a new widget.
    pub fn new(data: S) -> Handle<S, W> {
        Handle(Rc::new(Kept { data, shown_by: RefCell::default(), made: Made::now(), became: OnceCell::new() }))
    }

    /// Another handle to `kept`.
    pub fn to(kept: &Rc<Kept<S, W>>) -> Handle<S, W> {
        Handle(kept.clone())
    }

    /// The widget. When a view draws it in two places, one of them may have taken it over from the other.
    pub fn get(&self) -> &Rc<Kept<S, W>> {
        let mut kept = &self.0;
        while let Some(older) = kept.became.get() {
            kept = older;
        }
        kept
    }

    /// The state for new nodes, which `make` makes. They show the widget from now on.
    pub fn draw(&self, make: impl FnOnce(Rc<Kept<S, W>>) -> W) -> Rc<W> {
        let kept = self.get();
        kept.made.note_drawn();
        let page = Rc::new(make(kept.clone()));
        kept.show_in(&page);
        page
    }

    /// The state of the nodes in the page of `ui` that show the widget, for a change by the app. When it is not there,
    /// `make` makes one without nodes.
    pub fn page(&self, ui: &Ui, make: impl FnOnce(Rc<Kept<S, W>>) -> W) -> Rc<W>
    where
        W: OnPage,
    {
        let page = self.get().shown_by.borrow().iter().rev().filter_map(Weak::upgrade).find(|page| page.is_there(ui));
        page.unwrap_or_else(|| Rc::new(make(self.get().clone())))
    }
}

/// The state of nodes that show a widget.
pub(crate) trait OnPage: 'static {
    /// The slot of one of the nodes, which is there as long as the widget is on the page.
    fn view(&self) -> &Slot;

    /// Whether the nodes are in the page of `ui`. Those in another window may have the ids of others here.
    fn is_there(&self, ui: &Ui) -> bool {
        self.view().window() == Some(ui.window_id()) && self.view().get().is_some_and(|view| ui.is_live(view))
    }
}

impl<S, W> Clone for Handle<S, W> {
    fn clone(&self) -> Handle<S, W> {
        Handle::to(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use organza::{El, Ui, View, div, size};

    use crate::test_support::*;
    use crate::{Column, Theme, TreeItem};

    /// Gives an element of a widget each time that it is called.
    type Shows = Box<dyn Fn() -> El>;

    /// Makes an editor, a table or a tree with more rows than are in view.
    const WIDGETS: [fn(&Theme) -> Shows; 3] = [
        |theme| {
            let editor = theme.code_editor("rust", "let a = 1; // b\n".repeat(30));
            Box::new(move || editor.el())
        },
        |theme| {
            let table = theme.table([Column::new("Row", 80.), Column::new("Column", 80.)], 30, |row, column| {
                format!("{row} {column}")
            });
            let icon = an_icon();
            let table = table.icon(1, move |row| (row % 3 > 0).then_some(icon));
            Box::new(move || table.el())
        },
        |theme| {
            let icon = an_icon();
            let tree = theme.tree((0..30).map(|id| TreeItem::new(id, format!("item {id}")).icon(icon)));
            Box::new(move || tree.el())
        },
    ];

    fn page(el: El) -> El {
        div().size_full().flex_col().child(el.flex_1())
    }

    #[test]
    fn each_place_of_a_widget_is_whole_in_the_theme_that_it_was_last_drawn_in() {
        for make in WIDGETS {
            let last: Rc<RefCell<Option<Shows>>> = Rc::default();
            let (made, held) = (last.clone(), last.clone());
            let view = View::new(Theme::light(), move |theme: &Theme, _: &View<Theme>| {
                let widget = make(theme);
                let el = widget();
                made.replace(Some(widget));
                page(el)
            });
            let other = move || page(held.borrow().as_ref().expect("a widget")());
            let view_there = View::new((), {
                let other = other.clone();
                move |_: &(), _: &View<()>| other()
            });
            // One place is in the view that makes the widget, one is in another window that draws it, and one was put into a
            // third window by the app.
            let mut windows = [ui_with(view.el()), ui_with(view_there.el()), ui_with(other())];
            let looks = |windows: &mut [Ui; 3], themes: [Theme; 3], h: f32| {
                for ui in &mut *windows {
                    ui.set_viewport(size(400., h), 1.);
                    ui.prepare();
                }
                hear(windows);
                for (at, theme) in themes.iter().enumerate() {
                    let mut ui = ui_with(page(make(theme)()));
                    ui.set_viewport(size(400., h), 1.);
                    settle(&mut ui);
                    assert_eq!(all_drawn(&windows[at]), all_drawn(&ui), "window {at}");
                }
            };
            let (light, dark) = (Theme::light, Theme::dark);
            looks(&mut windows, [light(), light(), light()], 300.);
            view.update(&mut windows[0], |now| *now = dark());
            looks(&mut windows, [dark(), light(), light()], 300.);
            // Rows that come into view later have the look of those that are there.
            looks(&mut windows, [dark(), light(), light()], 450.);
            view_there.update(&mut windows[1], |_| ());
            looks(&mut windows, [dark(), dark(), light()], 450.);
            looks(&mut windows, [dark(), dark(), light()], 600.);
        }
    }

    #[test]
    fn two_places_in_one_page_may_have_two_themes() {
        for make in WIDGETS {
            let last: Rc<RefCell<Option<Shows>>> = Rc::default();
            let made = last.clone();
            let view = View::new(Theme::light(), move |theme: &Theme, _: &View<Theme>| {
                let widget = make(theme);
                let el = widget();
                made.replace(Some(widget));
                div().flex_col().child(el.h(140.))
            });
            let pair = |first: El, second: El| {
                let mut ui = ui_with(div().flex_col().child(first).child(second));
                settle(&mut ui);
                ui
            };
            let first = view.el();
            let mut ui = pair(first, div());
            let (root, second) = (child(&ui, ui.root(), 0), last.borrow().as_ref().expect("a widget")());
            ui.append(root, div().flex_col().child(second.h(140.)));
            view.update(&mut ui, |now| *now = Theme::dark());
            settle(&mut ui);
            let el = |theme: Theme| div().flex_col().child(make(&theme)().h(140.));
            assert_eq!(all_drawn(&ui), all_drawn(&pair(el(Theme::dark()), el(Theme::light()))));
        }
    }
}
