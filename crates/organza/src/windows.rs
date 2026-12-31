//! More windows than one. A page asks for another window with [`Ui::open_window`], and says something to its page with
//! [`Ui::in_window`]. A platform takes both with [`Ui::take_new_windows`] and [`Ui::take_window_tasks`] after an event
//! or a frame.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::app::{App, WindowOptions};
use crate::tree::Ui;

/// The name of the next window.
static NEXT: AtomicU64 = AtomicU64::new(1);

/// Names a window of the program for as long as the program runs. No other window has it later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(u64);

impl WindowId {
    /// One that no window had yet.
    pub(crate) fn unused() -> WindowId {
        WindowId(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    /// Has the names after this start at `first`, if they are not past it. `organza-reload` calls it in a second copy of
    /// this code in the same program, whose windows must not have the names of the first.
    #[doc(hidden)]
    pub fn start_at(first: u64) {
        NEXT.fetch_max(first, Ordering::Relaxed);
    }
}

/// Makes the page of a window, as the closure of `run` does.
pub type BuildPage = Box<dyn FnOnce(&mut Ui) -> Box<dyn App>>;

/// Something to do on a page.
pub type PageTask = Box<dyn FnOnce(&mut Ui)>;

/// A window that a page asked for, which a platform crate makes. A headless test makes the page with it.
pub struct NewWindow {
    /// The name that [`Ui::open_window`] gave for it. Give it to the new page with [`Ui::set_window_id`].
    pub id: WindowId,
    /// How the window is made.
    pub options: WindowOptions,
    /// Makes the page.
    pub build: BuildPage,
}

/// What the page asked for about other windows.
#[derive(Default)]
pub(crate) struct Asked {
    windows: Vec<NewWindow>,
    tasks: Vec<(WindowId, PageTask)>,
}

impl Ui {
    /// Opens another window, with a page and an [`App`] of its own, once this event or frame is over.
    ///
    /// All windows run on one thread, so their pages may share what they show, in an `Rc<RefCell<…>>`. Tell another
    /// page with [`Ui::in_window`] that it changed. The program goes on until the last window is closed.
    pub fn open_window(
        &mut self,
        options: WindowOptions,
        build: impl FnOnce(&mut Ui) -> Box<dyn App> + 'static,
    ) -> WindowId {
        let id = WindowId::unused();
        self.asked().windows.push(NewWindow { id, options, build: Box::new(build) });
        id
    }

    /// Names the window that this page is in.
    pub fn window_id(&self) -> WindowId {
        self.window.id
    }

    /// Runs `f` on the page of another window, once this event or frame is over, and draws what it changed. Nothing
    /// runs when that window is closed by then.
    pub fn in_window(&mut self, window: WindowId, f: impl FnOnce(&mut Ui) + 'static) {
        self.asked().tasks.push((window, Box::new(f)));
    }

    fn asked(&mut self) -> &mut Asked {
        self.window.asked.get_or_insert_default()
    }
}

/// For a platform crate: the other side of it.
impl Ui {
    /// Gives the page the name that its window was opened with. Call it before the page is built.
    pub fn set_window_id(&mut self, id: WindowId) {
        self.window.id = id;
    }

    /// The windows that the page asked for since the last call, in order.
    pub fn take_new_windows(&mut self) -> Vec<NewWindow> {
        self.window.asked.as_deref_mut().map(|asked| std::mem::take(&mut asked.windows)).unwrap_or_default()
    }

    /// What is to be done on other pages since the last call, in order.
    pub fn take_window_tasks(&mut self) -> Vec<(WindowId, PageTask)> {
        self.window.asked.as_deref_mut().map(|asked| std::mem::take(&mut asked.tasks)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::text::FakeText;
    use crate::{Slot, View, div, size, text};

    fn page() -> Ui {
        Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div())
    }

    #[test]
    fn a_page_opens_a_window_and_tells_its_page_something() {
        let mut first = page();
        let words = Rc::new(RefCell::new(String::from("one")));
        let (shown, title) = (words.clone(), "Second".to_string());
        let id = first.open_window(WindowOptions { title, ..Default::default() }, move |ui| {
            ui.append(ui.root(), text(shown.borrow().as_str()));
            Box::new(())
        });
        assert_ne!(id, first.window_id());

        let new = first.take_new_windows().pop().expect("a window");
        assert!(first.take_new_windows().is_empty(), "it is taken once");
        assert_eq!((new.id, new.options.title.as_str()), (id, "Second"));
        let mut second = page();
        second.set_window_id(new.id);
        (new.build)(&mut second);
        assert_eq!(second.window_id(), id);
        let line = second.children(second.root())[0];
        assert_eq!(second.text(line), Some("one"));

        words.replace("two".into());
        first.in_window(id, move |ui| ui.set_text(line, words.borrow().as_str()));
        for (to, task) in first.take_window_tasks() {
            assert_eq!(to, id);
            task(&mut second);
        }
        assert_eq!(second.text(line), Some("two"));
        assert!(first.take_window_tasks().is_empty());
    }

    #[test]
    fn every_page_has_a_name_of_its_own() {
        assert_ne!(page().window_id(), page().window_id());
    }

    #[test]
    fn a_slot_knows_the_window_of_its_node() {
        let slot = Slot::default();
        assert_eq!(slot.window(), None);
        let (mut first, shown) = (page(), slot.clone());
        let view = View::new((), move |_: &(), _: &View<()>| div().slot(&shown));
        first.append(first.root(), view.el());
        assert_eq!(slot.window(), Some(first.window_id()));
        let mut second = page();
        second.append(second.root(), div().slot(&slot));
        assert_eq!(slot.window(), Some(second.window_id()));
        // Drawing it again gives the slot the node that is there still.
        view.update(&mut first, |_| ());
        first.prepare();
        assert_eq!(slot.window(), Some(first.window_id()));
    }
}
