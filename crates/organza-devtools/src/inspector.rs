//! The inspector: a window with the tree of the page's nodes and what there is to know about one of them, which is
//! marked on the page.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::style::{Display, FlexDirection};
use organza::{
    App, Cursor, FrameInfo, Key, NodeId, Overlay, Point, Rect, Slot, Ui, WindowId, WindowOptions, div, rgba, text,
};
use organza_widgets::{Theme, Tree, TreeItem, Value};

use crate::page;

/// How often the inspector looks at the page while it is open.
const LOOK: Duration = Duration::from_millis(200);

/// What a node is, in the tree.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    id: NodeId,
    depth: usize,
    label: String,
}

/// What the page's window and the inspector's window both see.
struct Shared {
    page: WindowId,
    /// The window of the inspector while it is open.
    window: Cell<Option<WindowId>>,
    /// Whether the page is still there.
    has_page: Cell<bool>,
    selected: Cell<Option<NodeId>>,
    /// Whether the pointer chooses a node on the page.
    picks: Cell<bool>,
}

/// The inspector of one page. The page's side of it marks the node and tells the window what is there.
pub struct Inspector {
    shared: Rc<Shared>,
    view: Rc<View>,
    lines: Vec<Line>,
    details: Vec<(String, String)>,
    /// The mark on the page, and the node and box that it shows.
    mark: Option<(NodeId, Rect)>,
    /// What takes the pointer from the page while a node is chosen.
    cover: Option<NodeId>,
    look_at: Option<Instant>,
}

/// The parts of the inspector's window that change. They are nodes of that window, so only its own page sets them.
struct View {
    pick: Value<bool>,
    tree: RefCell<Option<Tree>>,
    details: Slot,
}

impl Default for View {
    fn default() -> View {
        View { pick: Value::new(false), tree: RefCell::default(), details: Slot::default() }
    }
}

impl Inspector {
    /// The inspector of the page of `ui`, which is not open yet.
    pub fn new(ui: &Ui) -> Inspector {
        let shared = Shared {
            page: ui.window_id(),
            window: Cell::new(None),
            has_page: Cell::new(true),
            selected: Cell::new(None),
            picks: Cell::new(false),
        };
        Inspector {
            shared: Rc::new(shared),
            view: Rc::default(),
            lines: Vec::new(),
            details: Vec::new(),
            mark: None,
            cover: None,
            look_at: None,
        }
    }

    /// Opens the window, or closes it.
    pub fn toggle(&mut self, ui: &mut Ui, theme: Theme) {
        if let Some(window) = self.shared.window.take() {
            ui.in_window(window, Ui::close_window);
            self.look_at = None;
            return;
        }
        let options = WindowOptions {
            title: "Inspector".into(),
            width: 760.,
            height: 620.,
            clear: theme.background,
            ..Default::default()
        };
        self.lines.clear();
        self.details.clear();
        self.view = Rc::default();
        let (shared, view) = (self.shared.clone(), self.view.clone());
        let window = ui.open_window(options, move |ui| {
            build(ui, &theme, &shared, &view);
            Box::new(Window(shared))
        });
        self.shared.window.set(Some(window));
        ui.request_frame();
    }

    /// Looks at the page when it is time to, at the start of a frame, and tells the window what is new.
    pub fn step(&mut self, ui: &mut Ui, now: Instant) {
        let Some(window) = self.shared.window.get() else {
            self.clear(ui);
            return;
        };
        self.pick(ui, window);
        self.mark(ui);
        if self.look_at.is_some_and(|at| now < at) {
            ui.wake_at(self.look_at.unwrap_or(now));
            return;
        }
        self.look_at = Some(now + LOOK);
        ui.wake_at(now + LOOK);
        let lines = lines(ui, &self.own());
        if lines != self.lines {
            self.lines.clone_from(&lines);
            let view = self.view.clone();
            ui.in_window(window, move |ui| {
                if let Some(tree) = &*view.tree.borrow() {
                    tree.set_items(ui, items(&lines));
                }
            });
        }
        let details = self.shared.selected.get().map(|node| page::describe(ui, node)).unwrap_or_default();
        if details != self.details {
            self.details.clone_from(&details);
            let view = self.view.clone();
            ui.in_window(window, move |ui| show(ui, &view, &details));
        }
    }

    /// The page closes, and the window with it.
    pub fn close(&self) {
        self.shared.has_page.set(false);
    }

    /// The nodes on the page that are the inspector's.
    fn own(&self) -> Vec<NodeId> {
        self.mark.iter().map(|(id, _)| *id).chain(self.cover).collect()
    }

    /// Chooses the node under the pointer, while the user wants to.
    fn pick(&mut self, ui: &mut Ui, window: WindowId) {
        if !self.shared.picks.get() {
            if let Some(cover) = self.cover.take() {
                ui.close_overlay(cover);
            }
            return;
        }
        if self.cover.is_none() {
            let (shared, view) = (self.shared.clone(), self.view.clone());
            let cover = div().absolute().left(0.).top(0.).size_full().access_hidden().cursor(Cursor::Crosshair);
            // When the button is let go: macOS puts the page's window before the inspector's for the press.
            let cover = cover.on_click(move |ui, _| {
                shared.picks.set(false);
                let view = view.clone();
                ui.in_window(window, move |ui| {
                    view.pick.set(ui, false);
                    ui.bring_window_to_front();
                });
            });
            self.cover = Some(ui.open_overlay(cover, Overlay::default()));
        }
        let under = ui.pointer().and_then(|at| at_point(ui, at, &self.own()));
        if under.is_some() && under != self.shared.selected.get() {
            self.shared.selected.set(under);
            self.look_at = None;
            let (view, page) = (self.view.clone(), under.map(number));
            ui.in_window(window, move |ui| {
                if let Some(tree) = &*view.tree.borrow() {
                    tree.select(ui, page);
                }
            });
        }
        ui.request_tick();
    }

    /// Marks the selected node on the page, where it is drawn now.
    fn mark(&mut self, ui: &mut Ui) {
        let at = self.shared.selected.get().and_then(|node| ui.drawn_bounds(node));
        if at == self.mark.map(|(_, at)| at) {
            return;
        }
        if let Some((mark, _)) = self.mark.take() {
            ui.close_overlay(mark);
        }
        if let Some(at) = at {
            let mark = div()
                .absolute()
                .left(at.x)
                .top(at.y)
                .w(at.w)
                .h(at.h)
                .bg(rgba(0x3b82f640))
                .border(1.)
                .border_color(rgba(0x2563ebff))
                .ignore_pointer()
                .access_hidden();
            self.mark = Some((ui.open_overlay(mark, Overlay::default()), at));
        }
    }

    fn clear(&mut self, ui: &mut Ui) {
        for id in self.own() {
            ui.close_overlay(id);
        }
        (self.mark, self.cover) = (None, None);
        self.shared.selected.set(None);
    }
}

/// The nodes of the page in the order they are drawn in, each under the one that holds it, without those in `own`.
fn lines(ui: &Ui, own: &[NodeId]) -> Vec<Line> {
    let named: HashMap<NodeId, String> = ui
        .access_tree()
        .into_iter()
        .map(|node| (node.id, format!("{} {:?}", page::role_name(node.role), node.label)))
        .collect();
    let mut out = Vec::new();
    // The last one is next.
    let mut rest: Vec<(NodeId, usize)> = ui.overlays().into_iter().rev().map(|id| (id, 0)).collect();
    rest.push((ui.root(), 0));
    while let Some((id, depth)) = rest.pop() {
        if own.contains(&id) {
            continue;
        }
        let label = match (named.get(&id), ui.text(id)) {
            (Some(name), _) => name.trim_end_matches(" \"\"").to_string(),
            (None, Some(text)) => format!("text {text:?}"),
            (None, None) => shape(ui, id).into(),
        };
        out.push(Line { id, depth, label });
        rest.extend(ui.children(id).into_iter().rev().map(|child| (child, depth + 1)));
    }
    out
}

/// What a node that only holds others is, by how it lays them out.
fn shape(ui: &Ui, id: NodeId) -> &'static str {
    match ui.style(id) {
        Some(style) if style.display == Display::Flex => match style.flex_direction {
            FlexDirection::Column | FlexDirection::ColumnReverse => "column",
            _ => "row",
        },
        _ => "box",
    }
}

/// The deepest node that is seen at `at`, and of those beside each other the one that is drawn last.
fn at_point(ui: &Ui, at: Point, own: &[NodeId]) -> Option<NodeId> {
    let is_at = |line: &&Line| ui.seen_bounds(line.id).is_some_and(|seen| seen.contains(at));
    lines(ui, own).iter().rfind(is_at).map(|line| line.id)
}

/// The number of a node in the tree.
fn number(id: NodeId) -> usize {
    id.to_bits() as usize
}

/// The items of the tree, all of them open.
fn items(lines: &[Line]) -> Vec<TreeItem> {
    // The items that are open to take another one: how deep each is, and what it holds so far.
    let mut open: Vec<(usize, TreeItem)> = Vec::new();
    let mut out = Vec::new();
    let mut close = |open: &mut Vec<(usize, TreeItem)>, depth: usize| {
        while open.last().is_some_and(|(at, _)| *at >= depth) {
            let Some((_, item)) = open.pop() else { return };
            match open.pop() {
                Some((at, holder)) => open.push((at, holder.child(item))),
                None => out.push(item),
            }
        }
    };
    for line in lines {
        close(&mut open, line.depth);
        open.push((line.depth, TreeItem::new(number(line.id), line.label.clone()).open()));
    }
    close(&mut open, 0);
    out
}

/// Whether the key opens and closes the inspector.
pub fn is_key(key: &Key) -> bool {
    key.name == "f12" || key.name.eq_ignore_ascii_case("i") && key.command && key.shift
}

/// The app of the inspector's window.
struct Window(Rc<Shared>);

impl App for Window {
    fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
        if self.0.has_page.get() {
            ui.wake_at(info.time + LOOK);
        } else {
            ui.close_window();
        }
    }

    /// The keys that open the inspector close it here too, as this window is in front after a node was chosen.
    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        let closes = is_key(key);
        if closes {
            ui.close_window();
        }
        closes
    }

    fn closing(&mut self, ui: &mut Ui) {
        self.0.window.set(None);
        self.0.picks.set(false);
        ui.in_window(self.0.page, Ui::request_frame);
    }
}

fn build(ui: &mut Ui, theme: &Theme, shared: &Rc<Shared>, view: &Rc<View>) {
    let mut theme = theme.clone();
    theme.text_size = 13.;
    let (picks, selects) = (shared.clone(), shared.clone());
    let pick = theme.toggle_button("Pick an element", &view.pick, move |ui, on| {
        picks.picks.set(on);
        ui.in_window(picks.page, |ui| {
            ui.request_frame();
            ui.bring_window_to_front();
        });
    });
    let tree = theme.tree([]).on_select(move |ui, chosen| {
        let page = selects.page;
        let shared = selects.clone();
        ui.in_window(page, move |ui| {
            let node = lines(ui, &[]).into_iter().map(|line| line.id).find(|id| number(*id) == chosen);
            shared.selected.set(node);
            ui.request_frame();
        });
    });
    let details = div().flex_col().p(12.).gap(8.).slot(&view.details).selectable();
    let parts =
        theme.split_row(tree.el().size_full(), theme.scroll_area(details).size_full(), 380., 160.0..=560., |_, _| {});
    let words = "Select an element in the tree, or pick one on the page.";
    let page = div()
        .size_full()
        .flex_col()
        .bg(theme.background)
        .text_size(theme.text_size)
        .text_color(theme.text)
        .child(theme.toolbar().access_label("Inspector").child(pick))
        .child(parts.flex_1().min_h_0())
        .child(theme.status_bar().child(text(words)));
    ui.append(ui.root(), page);
    *view.tree.borrow_mut() = Some(tree);
}

/// Shows what there is to know about the selected node.
fn show(ui: &mut Ui, view: &View, details: &[(String, String)]) {
    let Some(list) = view.details.get() else { return };
    ui.clear_children(list);
    for (name, value) in details {
        let name = text(name.clone()).opacity(0.65).w(120.).flex_shrink_0();
        ui.append(list, div().flex_row().gap(12.).child(name).child(text(value.clone()).flex_1().min_w_0()));
    }
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{El, Event, point, size};

    use super::*;

    /// The page of an app and its inspector's, whose windows are only told of each other here.
    struct Windows {
        page: Ui,
        inspector: Inspector,
        window: Option<(Ui, Box<dyn App>)>,
        now: Instant,
    }

    fn windows(el: El) -> Windows {
        let mut page = Ui::new(Box::new(FakeText::default()), size(200., 100.), 1., el);
        page.prepare();
        Windows { inspector: Inspector::new(&page), page, window: None, now: Instant::now() }
    }

    impl Windows {
        /// A few frames of both windows, which are longer apart than the inspector waits.
        fn run(&mut self) {
            for _ in 0..4 {
                self.now += LOOK;
                self.page.start_frame(self.now);
                self.inspector.step(&mut self.page, self.now);
                self.page.prepare();
                if let Some((ui, app)) = &mut self.window {
                    ui.start_frame(self.now);
                    app.frame(ui, &FrameInfo { frame: 1, time: self.now });
                    ui.prepare();
                }
                for new in self.page.take_new_windows() {
                    let mut ui = Ui::new(Box::new(FakeText::default()), size(700., 500.), 1., div().size_full());
                    ui.set_window_id(new.id);
                    let app = (new.build)(&mut ui);
                    self.window = Some((ui, app));
                }
                let mut tasks = self.page.take_window_tasks();
                tasks.extend(self.window.iter_mut().flat_map(|(ui, _)| ui.take_window_tasks()));
                for (id, task) in tasks {
                    match &mut self.window {
                        Some((ui, _)) if ui.window_id() == id => task(ui),
                        _ => task(&mut self.page),
                    }
                }
            }
        }

        /// What the inspector's window says.
        fn says(&self, words: &str) -> bool {
            let (ui, _) = self.window.as_ref().expect("a window");
            ui.access_tree().iter().any(|node| node.label.contains(words))
        }

        /// Presses what is called `label` in the inspector's window.
        fn press(&mut self, label: &str) {
            let (ui, _) = self.window.as_mut().expect("a window");
            let node = ui.access_tree().into_iter().find(|node| node.label.contains(label)).expect(label);
            let pos = node.bounds.center();
            ui.dispatch(Event::MouseMove { pos });
            ui.dispatch(Event::MouseDown { pos });
            ui.dispatch(Event::MouseUp { pos });
        }
    }

    fn small_page() -> El {
        div().size_full().flex_col().child(div().w(50.).h(20.).child(text("One"))).child(text("Two").h(30.))
    }

    #[test]
    fn the_window_shows_the_tree_and_what_the_selected_node_is_and_marks_it() {
        let mut windows = windows(small_page());
        windows.inspector.toggle(&mut windows.page, Theme::light());
        windows.run();
        assert!(windows.says("text \"One\"") && windows.says("text \"Two\""));
        assert!(windows.page.overlays().is_empty());

        windows.press("text \"Two\"");
        windows.run();
        assert!(windows.says("200 × 30 at 0, 20"), "where it is");
        let marks = windows.page.overlays();
        assert_eq!(marks.len(), 1);
        assert_eq!(windows.page.drawn_bounds(marks[0]), Some(Rect::new(0., 20., 200., 30.)));

        // The page changes, and the mark goes with the node and out of the way.
        let first = windows.page.children(windows.page.root())[0];
        windows.page.remove(first);
        windows.run();
        assert!(!windows.says("text \"One\""));
        assert_eq!(windows.page.drawn_bounds(windows.page.overlays()[0]), Some(Rect::new(0., 0., 200., 30.)));
        assert!(!windows.page.access_tree().iter().any(|node| node.id == windows.page.overlays()[0]));

        windows.inspector.toggle(&mut windows.page, Theme::light());
        windows.run();
        assert!(windows.page.overlays().is_empty());
        let (ui, _) = windows.window.as_mut().expect("a window");
        assert_eq!(ui.take_window_commands(), [organza::WindowCommand::Close]);
    }

    #[test]
    fn a_node_is_picked_with_the_pointer_and_the_page_does_not_feel_it() {
        let pressed = Rc::new(Cell::new(false));
        let press = pressed.clone();
        let mut windows = windows(small_page().on_click(move |_, _| press.set(true)));
        windows.inspector.toggle(&mut windows.page, Theme::light());
        windows.run();
        windows.press("Pick an element");
        windows.run();
        let pos = point(10., 30.);
        windows.page.dispatch(Event::MouseMove { pos });
        windows.run();
        assert!(windows.says("200 × 30 at 0, 20"), "what is under the pointer");
        windows.page.dispatch(Event::MouseDown { pos });
        windows.page.dispatch(Event::MouseUp { pos });
        windows.run();
        assert!(!pressed.get());
        let (ui, _) = windows.window.as_ref().expect("a window");
        let pick = ui.access_tree().into_iter().find(|node| node.label == "Pick an element").expect("the button");
        assert_eq!(pick.value, organza::AccessValue::Toggled(false));
        assert_eq!(windows.page.overlays().len(), 1, "the mark stays, and the cover goes");
        windows.page.dispatch(Event::MouseDown { pos });
        windows.page.dispatch(Event::MouseUp { pos });
        assert!(pressed.get());
    }

    #[test]
    fn the_window_goes_with_the_page_and_the_mark_with_the_window() {
        let mut windows = windows(small_page());
        windows.inspector.toggle(&mut windows.page, Theme::light());
        windows.run();
        windows.press("text \"Two\"");
        windows.run();
        let (ui, app) = windows.window.as_mut().expect("a window");
        app.closing(ui);
        windows.run();
        assert!(windows.page.overlays().is_empty());

        windows.inspector.toggle(&mut windows.page, Theme::light());
        windows.run();
        windows.inspector.close();
        windows.run();
        let (ui, _) = windows.window.as_mut().expect("a window");
        assert_eq!(ui.take_window_commands().first(), Some(&organza::WindowCommand::Close));
    }

    #[test]
    fn the_key_that_opens_the_window_closes_it_when_it_is_in_front() {
        let mut windows = windows(small_page());
        windows.inspector.toggle(&mut windows.page, Theme::light());
        windows.run();
        let (ui, app) = windows.window.as_mut().expect("a window");
        assert!(!app.key(ui, &"f11".parse().expect("a key")));
        assert_eq!(ui.take_window_commands(), []);
        for key in ["f12", "cmd-shift-i"] {
            assert!(app.key(ui, &key.parse().expect("a key")));
            assert_eq!(ui.take_window_commands(), [organza::WindowCommand::Close], "{key}");
        }
    }
}
