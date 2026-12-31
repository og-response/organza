//! The bar at the top of a window that has no title bar of the system.

use std::rc::Rc;

use organza::style::{Dimension, Display};
use organza::{Canvas, Color, Corners, El, Lasting, Local, NodeId, Rect, Role, Slot, Ui, canvas, div, point, rgb};

use crate::Theme;
use crate::glance::on_width;
use crate::value::Given;

/// The space that the bar has over and under its controls together.
const ROOM: f32 = 12.;
/// The space between the buttons of macOS and the content.
const BESIDE: f32 = 12.;
/// The width of a button at the right, and the side of its picture.
const BUTTON: f32 = 46.;
const MARK: f32 = 10.;
/// The fill of the button that closes under the pointer, and while it is held down, as Windows has it.
const CLOSE: u32 = 0xe81123;
const CLOSE_PRESSED: u32 = 0xc50f1f;

/// The buttons and the words of a [`Theme::window_bar`]. The words are English by default.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowBarOptions {
    /// Whether the bar has buttons to minimize, maximize and close the window at its right. By default it has them on
    /// Windows and Linux. On macOS the system's own are kept with
    /// [`WindowOptions::window_buttons`](organza::WindowOptions::window_buttons).
    pub buttons: bool,
    /// What a screen reader calls the button that minimizes.
    pub minimize: String,
    /// What it calls the one that maximizes.
    pub maximize: String,
    /// What it calls that one while the window is maximized.
    pub restore: String,
    /// What it calls the one that closes.
    pub close: String,
}

impl Default for WindowBarOptions {
    fn default() -> WindowBarOptions {
        WindowBarOptions {
            buttons: cfg!(any(windows, target_os = "linux")),
            minimize: "Minimize".into(),
            maximize: "Maximize".into(),
            restore: "Restore".into(),
            close: "Close".into(),
        }
    }
}

/// What a bar changes by itself.
struct Bar {
    /// The place of the system's buttons.
    lead: Slot,
    maximize: Slot,
    /// What the button is called that maximizes, and what while the window is maximized.
    words: Given<[String; 2]>,
}

impl Bar {
    fn fit(&self, ui: &mut Ui) {
        if let Some(lead) = self.lead.get() {
            let left = ui.bounds(lead).map_or(0., |b| b.x);
            let room = ui.window_buttons().map_or(0., |b| (b.right() + BESIDE - left).max(0.));
            ui.set_style(lead, |s| s.size.width = Dimension::Length(room));
        }
        let Some(button) = self.maximize.get() else { return };
        let maximized = ui.window_maximized();
        if let [grow, shrink] = ui.children(button)[..] {
            show(ui, grow, !maximized);
            show(ui, shrink, maximized);
        }
        let name = self.words.get()[usize::from(maximized)].clone();
        ui.set_access(button, |a| a.label = Some(name));
    }
}

impl Lasting for Bar {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.words.take(&next.words);
        self.fit(ui);
    }
}

/// Shows `on` of two nodes that lie in one place.
fn show(ui: &mut Ui, id: NodeId, on: bool) {
    ui.set_style(id, |s| s.display = if on { Display::Block } else { Display::None });
}

/// A picture of 10 by 10, whose lines are drawn by `draw` in the middle of its button.
fn mark(ink: Color, draw: fn(&mut Canvas, Color)) -> El {
    canvas(move |c: &mut Canvas| draw(c, ink)).size(MARK).flex_shrink_0()
}

fn line(c: &mut Canvas, ink: Color) {
    c.rect(Rect::new(0., MARK / 2., MARK, 1.), ink);
}

fn square(c: &mut Canvas, ink: Color) {
    c.outline(Rect::new(0., 0., MARK, MARK), Corners::all(1.5), 1., ink);
}

fn squares(c: &mut Canvas, ink: Color) {
    c.outline(Rect::new(0., 2., 8., 8.), Corners::all(1.5), 1., ink);
    // Of the one behind only two sides show.
    c.rect(Rect::new(3., 0., 6., 1.), ink);
    c.rect(Rect::new(9., 1., 1., 6.), ink);
}

fn cross(c: &mut Canvas, ink: Color) {
    c.line(point(0.5, 0.5), point(MARK - 0.5, MARK - 0.5), 1.1, ink);
    c.line(point(MARK - 0.5, 0.5), point(0.5, MARK - 0.5), 1.1, ink);
}

impl Theme {
    /// The bar at the top of a window without `decorations`, with `content`
    /// in it: tabs, a search, buttons, or the name of the app. A press on a
    /// free place moves the window, and a double press maximizes it. On macOS the bar
    /// leaves the place of the system's buttons free, and elsewhere it has
    /// buttons of its own at the right, as Windows draws them. They are not reached by
    /// Tab: the system has keys for what they do. The bar is 12 px higher than
    /// the controls of the theme, and `content` lies in the middle of its
    /// height. Chain `h` for another height. A second row, such as a
    /// [`Theme::toolbar`], goes right under it.
    ///
    /// ```
    /// use organza::{WindowOptions, div, text};
    /// use organza_widgets::{Theme, WindowBarOptions};
    ///
    /// let theme = Theme::light().compact();
    /// let bar = theme.window_bar(text("My app").px(12.), &WindowBarOptions::default());
    /// let page = div().size_full().flex_col().child(bar);
    /// // The buttons of macOS are 14 high, so this has them in the middle of the bar.
    /// let options = WindowOptions { decorations: false, window_buttons: Some((14., 13.)), ..Default::default() };
    /// # let _ = (page, options);
    /// ```
    pub fn window_bar(&self, content: impl Into<El>, options: &WindowBarOptions) -> El {
        let bar = Rc::new(Bar {
            lead: Slot::default(),
            maximize: Slot::default(),
            words: Given::new([options.maximize.clone(), options.restore.clone()]),
        });
        let shared = Local::of(&bar);
        let button = |name: &str| {
            div()
                .role(Role::Button)
                .access_label(name)
                .w(BUTTON)
                .h_full()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .hover_bg(self.hover)
                .active_bg(self.pressed)
        };
        let ink = self.text;
        let buttons = || {
            div()
                .flex_row()
                .flex_shrink_0()
                .h_full()
                .child(button(&options.minimize).child(mark(ink, line)).on_click(|ui, _| ui.minimize_window()))
                .child(
                    button(&options.maximize)
                        .slot(&bar.maximize)
                        .window_maximize_button()
                        .child(mark(ink, square))
                        .child(mark(ink, squares).hidden())
                        .on_click(|ui, _| ui.toggle_maximize_window()),
                )
                .child(
                    button(&options.close)
                        .hover_bg(rgb(CLOSE))
                        .active_bg(rgb(CLOSE_PRESSED))
                        .child(mark(ink, cross))
                        .child(mark(Color::WHITE, cross).hidden())
                        .on_hover(|ui, button, over| {
                            if let [dark, white] = ui.children(button)[..] {
                                show(ui, dark, !over);
                                show(ui, white, over);
                            }
                        })
                        .on_click(|ui, _| ui.close_window()),
                )
        };
        let fits = shared.clone();
        div()
            .local(&shared)
            .role(Role::Group)
            .relative()
            .window_drag()
            .flex_row()
            .flex_shrink_0()
            .w_full()
            .h(self.control_height() + ROOM)
            .text_size(self.text_size)
            .text_color(self.text)
            .child(div().slot(&bar.lead).flex_shrink_0())
            .child(div().flex_1().min_w_0().h_full().flex_row().items_center().child(content))
            .when(options.buttons, |bar| bar.child(buttons()))
            // The place of the system's buttons and whether the window is maximized change only with the width.
            .child(on_width(move |ui, _| fits.get().fit(ui)))
    }
}

#[cfg(test)]
mod tests {
    use organza::WindowCommand;
    use organza::{Rect, Role, Slot, Ui, div, text};

    use super::{BESIDE, BUTTON, ROOM, WindowBarOptions};
    use crate::Theme;
    use crate::test_support::*;

    fn bar(buttons: bool) -> (Ui, Slot) {
        let (theme, tab) = (Theme::light(), Slot::default());
        let content = div().flex_row().child(theme.button("Tab").slot(&tab)).child(text("Free"));
        (ui_with(theme.window_bar(content, &WindowBarOptions { buttons, ..Default::default() })), tab)
    }

    fn named(ui: &Ui, name: &str) -> Option<organza::Point> {
        ui.access_tree().into_iter().find(|n| n.role == Role::Button && n.label == name).map(|n| n.bounds.center())
    }

    #[test]
    fn its_buttons_are_at_the_right_edge_and_do_what_they_say() {
        let (mut ui, _) = bar(true);
        let place = ui.bounds(widget(&ui)).unwrap();
        assert_eq!((place.w, place.h), (400., Theme::light().control + ROOM));
        for (nth, (name, command)) in [
            ("Close", WindowCommand::Close),
            ("Maximize", WindowCommand::ToggleMaximize),
            ("Minimize", WindowCommand::Minimize),
        ]
        .into_iter()
        .enumerate()
        {
            let at = named(&ui, name).expect(name);
            assert_eq!(at.x, 400. - BUTTON * (nth as f32 + 0.5), "{name}");
            click(&mut ui, at);
            assert_eq!(ui.take_window_commands(), [command], "{name}");
        }
        let (ui, _) = bar(false);
        assert_eq!(named(&ui, "Close"), None);
    }

    #[test]
    fn tab_goes_to_the_controls_in_it_and_past_the_buttons_of_the_window() {
        let (mut ui, first) = bar(true);
        tab(&mut ui);
        assert_eq!(ui.focused(), first.get());
        tab(&mut ui);
        assert_eq!(ui.focused(), first.get(), "there is no other stop");
    }

    #[test]
    fn a_maximized_window_offers_its_size_back() {
        let (mut ui, _) = bar(true);
        ui.set_window(organza::size(900., 600.), 1.);
        ui.set_window_maximized(true);
        ui.prepare();
        assert!(named(&ui, "Restore").is_some() && named(&ui, "Maximize").is_none());
        ui.set_window(organza::size(400., 300.), 1.);
        ui.set_window_maximized(false);
        ui.prepare();
        assert!(named(&ui, "Restore").is_none() && named(&ui, "Maximize").is_some());
    }

    #[test]
    fn the_place_of_the_buttons_of_macos_stays_free_and_is_used_in_full_screen() {
        let (mut ui, first) = bar(false);
        let left = |ui: &Ui| ui.bounds(first.get().unwrap()).unwrap().x;
        assert_eq!(left(&ui), 0.);
        ui.set_window_buttons(Some(Rect::new(14., 13., 54., 14.)));
        ui.set_window(organza::size(500., 300.), 1.);
        ui.prepare();
        assert_eq!(left(&ui), 68. + BESIDE);
        ui.set_window_buttons(None);
        ui.set_window(organza::size(900., 600.), 1.);
        ui.prepare();
        assert_eq!(left(&ui), 0.);
    }
}
