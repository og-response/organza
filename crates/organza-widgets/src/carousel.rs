//! A carousel: pages side by side, of which one shows.

use std::time::Duration;

use organza::style::Dimension;
use organza::{Color, Cursor, El, Local, NodeId, Role, Slot, Ui, div};

use crate::choice::Choice;
use crate::pagination::show_spent;
use crate::{Theme, Value};

/// How long the pages take to slide.
const SLIDE: Duration = Duration::from_millis(280);
/// How long they rest before they go on to a whole page.
const REST: Duration = Duration::from_millis(120);
/// How much of a page has to be turned, as a share of it, for the next one to come.
const ENOUGH: f32 = 0.2;
/// The side of a dot, the width of the chosen one, and the height of the place to press.
const DOT: f32 = 8.;
const LONG: f32 = 20.;
const PLACE: f32 = 24.;

/// The page to stop at when the pages are let go. `at` counts in pages from the first one, and `now` showed before.
fn landing(now: usize, at: f32, count: usize) -> usize {
    let turned = at - now as f32;
    let pages = if turned > 0. { (turned - ENOUGH).ceil() } else { (turned + ENOUGH).floor() };
    (now as f32 + pages).clamp(0., count.saturating_sub(1) as f32) as usize
}

/// The nodes of a carousel.
#[derive(Clone)]
struct Strip {
    count: usize,
    view: Slot,
    dots: Vec<Slot>,
    /// The marks of the arrows to the page before and the one after.
    arrows: [Slot; 2],
    /// The width of a page, which is that of the view. It is 0 before the first layout.
    width: Local<f32>,
}

impl Strip {
    /// Slides the page `page` into view.
    fn slide(&self, ui: &mut Ui, page: usize) {
        let Some(view) = self.view.get() else { return };
        let (from, to) = (ui.scroll_x(view).unwrap_or(0.), page as f32 * self.width.get());
        ui.stop_timer(view);
        ui.stop_animation(view);
        if from == to {
            return;
        }
        ui.animate(view, SLIDE, move |ui, view, done| ui.scroll_to_x(view, from + (to - from) * done));
    }

    /// Goes on to a whole page once the pages rest, after the user scrolled them.
    fn settle<D: Fn(&mut Ui, usize, bool) + 'static>(self, ui: &mut Ui, view: NodeId, choice: Choice<D>) {
        ui.stop_animation(view);
        ui.after(view, REST, move |ui, view| {
            if ui.pointer_is_finger() && ui.pointer().is_some() {
                // The finger still holds them.
                return self.settle(ui, view, choice);
            }
            let (now, width) = (choice.now(), self.width.get());
            if width > 0. {
                let page = landing(now, ui.scroll_x(view).unwrap_or(0.) / width, self.count);
                self.turn_to(ui, &choice, page);
            }
        });
    }

    /// Shows the page `page` for the user, or slides back to it.
    fn turn_to<D: Fn(&mut Ui, usize, bool) + 'static>(&self, ui: &mut Ui, choice: &Choice<D>, page: usize) {
        if page == choice.now() {
            self.slide(ui, page);
        } else {
            choice.choose(ui, page);
        }
    }
}

impl Theme {
    /// Pages side by side, of which one shows, with dots under them and an
    /// arrow at each end of the dots. `pages` are the names of the pages, which
    /// screen readers say, with the pages. A finger or a wheel that goes
    /// sideways turns them, and they stop at a whole page. A press on a dot or
    /// an arrow slides to a page too. Then `on_change` is called with the index
    /// of the page. Tab stops at the chosen dot, where the arrow keys, Home and
    /// End show another page, and a page shows when the focus goes into it.
    /// Pages never turn by themselves. A page is as wide as the carousel, and
    /// all are as high as the highest, or fill the height that the app gives.
    /// With a `chosen` past the end the last page shows. Give it an `access_label`,
    /// and a [`Value`] to read and set the page from outside.
    ///
    /// ```
    /// use organza::div;
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::light();
    /// let pages = [("Welcome", div().h(200.)), ("Your files", div().h(200.)), ("Ready", div().h(200.))];
    /// let tour = theme.carousel(pages, 0, |_, page| println!("page {page}")).access_label("Tour").w(400.);
    /// # let _ = tour;
    /// ```
    pub fn carousel<'a>(
        &self,
        pages: impl IntoIterator<Item = (&'a str, El)>,
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let (names, pages): (Vec<&str>, Vec<El>) = pages.into_iter().unzip();
        let (held, count) = (chosen.into(), names.len());
        let chosen = held.get().min(count.saturating_sub(1));
        let strip = Strip {
            count,
            view: Slot::default(),
            dots: names.iter().map(|_| Slot::default()).collect(),
            arrows: Default::default(),
            width: Local::new(0.),
        };
        let look = [(self.muted.opacity(0.6), DOT), (self.accent, LONG)];
        let draw = {
            let strip = strip.clone();
            move |ui: &mut Ui, index: usize, on: bool| {
                let (color, width) = look[usize::from(on)];
                if let Some(dot) = strip.dots[index].get() {
                    ui.set_bg(dot, color);
                    ui.set_style(dot, |s| s.size.width = Dimension::Length(width));
                }
                if on {
                    show_spent(ui, &strip.arrows, [index == 0, index + 1 == strip.count]);
                    strip.slide(ui, index);
                }
            }
        };
        let choice = Choice::new(self, count, held, draw, on_change).always_one();
        let pages = pages.into_iter().enumerate().map(|(index, page)| {
            let (strip, choice) = (strip.clone(), choice.clone());
            div()
                .role(Role::Group)
                .access_label(names[index])
                .flex_col()
                .flex_shrink_0()
                .w_full()
                .min_w_0()
                .child(page)
                .on_focus_visible(move |ui, _, shows| {
                    if shows {
                        strip.turn_to(ui, &choice, index);
                    }
                })
        });
        let (fitted, turned) = ((strip.clone(), choice.clone()), (strip.clone(), choice.clone()));
        let view = div()
            .slot(&strip.view)
            .flex_row()
            .flex_1()
            .min_h_0()
            .overflow_x_scroll()
            .children(pages)
            .on_scroll_metrics(move |ui, view, metrics| {
                let (strip, choice) = &fitted;
                if strip.width.get() != metrics.view.w {
                    strip.width.set(metrics.view.w);
                    ui.stop_animation(view);
                    ui.scroll_to_x(view, choice.now() as f32 * metrics.view.w);
                }
            })
            .on_wheel(move |ui, view, delta| {
                if delta.x != 0. {
                    turned.0.clone().settle(ui, view, turned.1.clone());
                }
                false
            });
        let dots = names.iter().enumerate().map(|(index, name)| {
            let (color, width): (Color, f32) = look[usize::from(index == chosen)];
            let dot = div().slot(&strip.dots[index]).w(width).h(DOT).rounded_full().bg(color);
            let place = div()
                .access_label(*name)
                .cursor(Cursor::Pointer)
                .flex_row()
                .items_center()
                .h(PLACE)
                .px(5.)
                .rounded(self.radius)
                .hover_bg(self.hover)
                .focus_ring(self.focus, 2., -2.)
                .child(dot);
            choice.item(index, Role::Tab, place)
        });
        let dots =
            choice.row(div().role(Role::TabList).flex_row().flex_wrap().justify_center().min_w_0().children(dots));
        let arrow = |forward: bool| {
            let (choice, spent) = (choice.clone(), if forward { chosen + 1 == count } else { chosen == 0 });
            self.turn_arrow(&strip.arrows[usize::from(forward)], forward, spent).on_click(move |ui, _| {
                let now = choice.now();
                let to = if forward { now.saturating_add(1) } else { now.saturating_sub(1) };
                choice.choose(ui, to.min(count - 1));
            })
        };
        let bar = (count > 1).then(|| {
            let bar = div().flex_row().flex_shrink_0().items_center().justify_center().gap(4.).pt(8.);
            bar.child(arrow(false)).child(dots).child(arrow(true))
        });
        let root = div().local(&strip.width).role(Role::Group).flex_col().min_w_0().child(view).children(bar);
        choice.root(root)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use organza::{AccessValue, Event, View, point, size};

    use super::*;
    use crate::test_support::*;

    fn pages(theme: &Theme) -> [(&'static str, El); 3] {
        ["One", "Two", "Three"].map(|name| (name, div().h(100.).child(theme.button(name))))
    }

    fn carousel(log: &Log<usize>, chosen: impl Into<Value<usize>>) -> Ui {
        let theme = Theme::light();
        ui_with(theme.carousel(pages(&theme), chosen, logging(log)).w(200.))
    }

    fn view(ui: &Ui) -> NodeId {
        child(ui, widget(ui), 0)
    }

    /// The arrow back, the dots and the arrow forward.
    fn bar(ui: &Ui) -> [NodeId; 3] {
        let bar = child(ui, widget(ui), 1);
        [0, 1, 2].map(|index| child(ui, bar, index))
    }

    fn at(ui: &Ui) -> f32 {
        ui.scroll_x(view(ui)).unwrap()
    }

    fn turn(ui: &mut Ui, by: f32) {
        let pos = centre(ui, view(ui));
        ui.dispatch(Event::Scroll { pos, delta: point(by, 0.) });
        ui.prepare();
    }

    /// Runs frames from `now` on, until the pages were at rest and have slid to one.
    fn come_to_rest(ui: &mut Ui, now: &mut Instant) {
        for _ in 0..8 {
            *now += REST;
            ui.advance_to(*now);
            ui.prepare();
        }
    }

    #[test]
    fn a_page_turned_by_a_fifth_goes_on_and_one_turned_less_goes_back() {
        let landings = [0.9, 1.1, 1.3, 2.1, 0.7, -0.4, 5.].map(|at| landing(1, at, 3));
        assert_eq!(landings, [1, 1, 2, 2, 0, 0, 2]);
        assert_eq!(landing(0, 0., 0), 0);
    }

    #[test]
    fn a_press_on_a_dot_or_an_arrow_slides_to_the_page_and_tells_of_it_once() {
        let now = &mut Instant::now();
        let log = Log::default();
        let mut ui = carousel(&log, 0);
        let [back, dots, forward] = bar(&ui);
        let third = child(&ui, dots, 2);
        click_on(&mut ui, third);
        come_to_rest(&mut ui, now);
        assert_eq!(at(&ui), 400.);
        click_on(&mut ui, forward);
        assert_eq!(*log.borrow(), [2], "there is no page after the last one");
        click_on(&mut ui, back);
        come_to_rest(&mut ui, now);
        assert_eq!((at(&ui), log.borrow().as_slice()), (200., &[2, 1][..]));
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn a_wheel_or_a_finger_turns_the_pages_and_they_stop_at_a_whole_one() {
        let now = &mut Instant::now();
        let log = Log::default();
        let mut ui = carousel(&log, 0);
        turn(&mut ui, 60.);
        assert_eq!((at(&ui), log.borrow().len()), (60., 0));
        come_to_rest(&mut ui, now);
        assert_eq!((at(&ui), log.borrow().as_slice()), (200., &[1][..]));
        turn(&mut ui, 30.);
        come_to_rest(&mut ui, now);
        assert_eq!((at(&ui), log.borrow().len()), (200., 1), "too little, so it goes back");
        assert_eq!(ui.next_wake(), None);
        // As long as a finger is on them, they stay below it.
        ui.set_pointer_is_finger(true);
        turn(&mut ui, 60.);
        come_to_rest(&mut ui, now);
        assert_eq!(at(&ui), 260.);
        ui.dispatch(Event::MouseExit);
        come_to_rest(&mut ui, now);
        come_to_rest(&mut ui, now);
        assert_eq!((at(&ui), ui.next_wake()), (400., None));
    }

    #[test]
    fn a_wheel_that_goes_down_scrolls_what_is_around_and_leaves_the_pages() {
        let theme = Theme::light();
        let carousel = theme.carousel(pages(&theme), 1, |_, _| {}).w(200.).flex_shrink_0();
        let mut ui = ui_with(div().h(120.).w(200.).overflow_y_scroll().child(carousel).child(div().h(400.)));
        let pos = point(100., 50.);
        ui.dispatch(Event::Scroll { pos, delta: point(0., 40.) });
        assert_eq!((ui.scroll_y(widget(&ui)), ui.next_wake()), (Some(40.), None));
    }

    #[test]
    fn the_first_page_to_show_is_there_at_once_and_stays_when_the_width_changes() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.carousel(pages(&theme), 2, |_, _| {}).w_full());
        assert_eq!((at(&ui), ui.wants_frame()), (800., false));
        ui.set_viewport(size(300., 300.), 1.);
        ui.prepare();
        assert_eq!((at(&ui), ui.wants_frame()), (600., false));
    }

    #[test]
    fn tab_goes_through_the_pages_and_the_one_with_the_focus_shows() {
        let now = &mut Instant::now();
        let log = Log::default();
        let mut ui = carousel(&log, 0);
        tab(&mut ui);
        assert!(log.borrow().is_empty());
        tab(&mut ui);
        come_to_rest(&mut ui, now);
        assert_eq!((at(&ui), log.borrow().as_slice()), (200., &[1][..]));
        tab(&mut ui);
        tab(&mut ui);
        let dots = bar(&ui)[1];
        assert_eq!(ui.focused(), Some(child(&ui, dots, 2)), "one stop for all the dots");
        assert!(key(&mut ui, "home"));
        come_to_rest(&mut ui, now);
        assert_eq!((at(&ui), ui.focused()), (0., Some(child(&ui, dots, 0))));
    }

    #[test]
    fn a_screen_reader_hears_the_pages_and_which_one_shows() {
        let chosen = Value::new(0);
        let mut ui = carousel(&Log::default(), &chosen);
        chosen.set(&mut ui, 1);
        ui.prepare();
        let tree = ui.access_tree();
        let names = |role| tree.iter().filter(|n| n.role == role).map(|n| n.label.as_str()).collect::<Vec<_>>();
        assert_eq!(names(Role::Tab), ["One", "Two", "Three"]);
        assert_eq!(names(Role::Group)[1..], ["One", "Two", "Three"]);
        let on: Vec<_> = tree.iter().filter(|n| n.role == Role::Tab).map(|n| n.value.clone()).collect();
        assert_eq!(on, [false, true, false].map(AccessValue::Toggled));
    }

    #[test]
    fn with_reduced_motion_a_page_is_there_in_the_next_frame() {
        let mut ui = carousel(&Log::default(), 0);
        ui.set_reduced_motion(true);
        let forward = bar(&ui)[2];
        click_on(&mut ui, forward);
        ui.prepare();
        assert_eq!(at(&ui), 200.);
    }

    #[test]
    fn pages_may_come_and_go_and_one_or_none_has_no_dots() {
        let now = &mut Instant::now();
        let draw = |count: &usize, _: &View<usize>| {
            let theme = Theme::light();
            theme.carousel(pages(&theme).into_iter().take(*count), 0, |_, _| {}).w(200.)
        };
        let view = View::new(3, draw);
        let mut ui = ui_with(view.el());
        let last = {
            let dots = bar(&ui)[1];
            child(&ui, dots, 2)
        };
        click_on(&mut ui, last);
        come_to_rest(&mut ui, now);
        view.update(&mut ui, |count| *count = 2);
        come_to_rest(&mut ui, now);
        assert_eq!(at(&ui), 200., "the last page that is left");
        for count in [1, 0] {
            view.update(&mut ui, |now| *now = count);
            come_to_rest(&mut ui, now);
            assert_eq!((ui.children(widget(&ui)).len(), at(&ui)), (1, 0.));
        }
        view.update(&mut ui, |now| *now = 3);
        come_to_rest(&mut ui, now);
        assert_eq!(ui.children(bar(&ui)[1]).len(), 3);
    }
}
