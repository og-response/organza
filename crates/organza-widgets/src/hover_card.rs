//! A hover card: a panel with more about an element, for while the pointer is on it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::{Anchor, AnchorAlign, Color, DragPhase, El, Lasting, Local, NodeId, Overlay, Role, Ui, div, point};

use crate::Theme;
use crate::value::Given;

/// The space between the element and the card.
const GAP: f32 = 6.;
/// The most width of a card.
const MAX_WIDTH: f32 = 320.;
/// How long the pointer is on the element until the card opens, and away from both until it closes. The second is the
/// time to get from the one to the other.
const OPEN: Duration = Duration::from_millis(500);
const CLOSE: Duration = Duration::from_millis(250);
/// How long the card takes to come.
const COME: Duration = Duration::from_millis(120);

/// What is in a card, made each time it opens.
type Content = Box<dyn Fn() -> El>;

struct Card {
    theme: Given<Theme>,
    content: Given<Content>,
    /// The open card.
    open: Cell<Option<NodeId>>,
    /// A node without a look that waits for the card to open, as the one timer of the element is the app's.
    waits: Cell<Option<NodeId>>,
    /// Whether the pointer or the keyboard's focus is on the element, and on the card.
    on_element: [Cell<bool>; 2],
    on_card: [Cell<bool>; 2],
}

/// Who holds a card open.
#[derive(Clone, Copy)]
enum By {
    Pointer,
    Focus,
}

impl Card {
    fn is_open(&self, ui: &Ui) -> bool {
        self.open.get().is_some_and(|card| ui.is_live(card))
    }

    /// The pointer or the focus came to the element, or left it.
    fn element(self: &Rc<Self>, ui: &mut Ui, element: NodeId, by: By, on: bool) {
        self.on_element[by as usize].set(on);
        self.turn(ui, element);
    }

    /// Opens the card soon, or closes it soon, as those who hold it say.
    fn turn(self: &Rc<Self>, ui: &mut Ui, element: NodeId) {
        let is_held = self.on_element.iter().chain(&self.on_card).any(Cell::get);
        if let Some(card) = self.open.get().filter(|_| self.is_open(ui)) {
            if is_held {
                return ui.stop_timer(card);
            }
            let state = self.clone();
            return ui.after(card, CLOSE, move |ui, _| state.close(ui));
        }
        if !is_held {
            return self.close(ui);
        }
        if self.waits.get().is_some_and(|waits| ui.is_live(waits)) {
            return;
        }
        let waits = ui.open_overlay(
            div().absolute().hidden().access_hidden(),
            Overlay { owner: Some(element), ..Default::default() },
        );
        self.waits.set(Some(waits));
        let state = self.clone();
        ui.after(waits, OPEN, move |ui, _| state.show(ui, element));
    }

    fn show(self: &Rc<Self>, ui: &mut Ui, element: NodeId) {
        self.close(ui);
        let (theme, held, focused) = (self.theme.get(), self.clone(), self.clone());
        let card = div()
            .role(Role::Group)
            .max_w(MAX_WIDTH)
            .flex_col()
            .p(14.)
            .bg(theme.surface)
            .border(1.)
            .border_color(theme.border)
            .rounded(theme.radius + 4.)
            .shadow(Color::BLACK.opacity(0.2), point(0., 4.), 16., 0.)
            .text_size(theme.text_size)
            .text_color(theme.text)
            .transition(COME)
            .enter_from(|p| p.opacity = 0.)
            .on_hover(move |ui, _, entered| {
                held.on_card[By::Pointer as usize].set(entered);
                held.turn(ui, element);
            })
            .on_focus_visible(move |ui, _, on| {
                focused.on_card[By::Focus as usize].set(on);
                focused.turn(ui, element);
            })
            .child((self.content.get())());
        let anchor = Anchor { node: element, gap: GAP, align: AnchorAlign::Start, match_width: false };
        // Escape closes it, and a press outside.
        let state = Rc::downgrade(self);
        let on_dismiss = Box::new(move |ui: &mut Ui, _: NodeId| {
            if let Some(state) = state.upgrade() {
                state.close(ui);
            }
        });
        let overlay =
            Overlay { owner: Some(element), anchor: Some(anchor), on_dismiss: Some(on_dismiss), ..Default::default() };
        self.open.set(Some(ui.open_overlay(card, overlay)));
        ui.layout();
    }

    /// Closes the card, or gives up waiting for it.
    fn close(&self, ui: &mut Ui) {
        self.on_card.iter().for_each(|on| on.set(false));
        for overlay in [self.open.take(), self.waits.take()].into_iter().flatten() {
            ui.close_overlay(overlay);
        }
    }
}

impl Lasting for Card {
    fn go_on(self: &Rc<Self>, _: &mut Ui, next: &Rc<Self>) {
        // An open card stays as it is. The next one is made anew.
        self.theme.take(&next.theme);
        self.content.take(&next.content);
    }

    fn leave(&self, ui: &mut Ui) {
        self.close(ui);
    }
}

impl Theme {
    /// Shows a panel with `content` under `el` when the pointer has been on it
    /// for half a second, or when `el` has the focus from the keyboard for as
    /// long: who is behind a name, say, or where a link goes. The panel stays
    /// while the pointer is on `el` or on the panel itself, so what is in it can be
    /// pressed. It is at most 320 px wide. A press on `el`, a press outside,
    /// Escape and removing `el` close it. `content` is called each time
    /// that it opens. On a phone there is no pointer to rest, so keep nothing in
    /// it alone. For a few words use [`Theme::tooltip`], and for a panel that
    /// opens by a press [`Theme::open_popover`].
    ///
    /// ```
    /// use organza::text;
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::light();
    /// let name = theme.hover_card(text("Ada"), || text("Ada Lovelace, London"));
    /// # let _ = name;
    /// ```
    pub fn hover_card(&self, el: El, content: impl Fn() -> El + 'static) -> El {
        let card = Rc::new(Card {
            theme: Given::new(self.clone()),
            content: Given::new(Box::new(content)),
            open: Cell::new(None),
            waits: Cell::new(None),
            on_element: Default::default(),
            on_card: Default::default(),
        });
        let card = Local::of(&card);
        let (focus, press) = (card.clone(), card.clone());
        el.local(&card)
            .on_hover(move |ui, id, entered| card.get().element(ui, id, By::Pointer, entered))
            .on_focus_visible(move |ui, id, on| {
                // A text input shows its focus after a press too.
                let on = on && ui.used_keyboard();
                focus.get().element(ui, id, By::Focus, on);
            })
            .on_drag(move |ui, _, e| {
                if e.phase == DragPhase::Start {
                    press.get().close(ui);
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use organza::{Event, Point, View, div, size, text, text::FakeText};

    use super::*;
    use crate::test_support::*;

    /// A page with a name that has a card with a button, and the time that it began.
    fn page(log: &Log<()>) -> (Ui, Instant) {
        let (theme, log) = (Theme::light(), log.clone());
        let inside = theme.clone();
        let name = theme.hover_card(div().w(100.).h(20.), move || {
            let log = log.clone();
            inside.button("Follow").on_click(move |_, _| log.borrow_mut().push(()))
        });
        let start = Instant::now();
        let mut ui = ui_with(div().flex_col().items_start().child(name));
        ui.advance_to(start);
        (ui, start)
    }

    /// Goes to `ms` after `start` and draws.
    fn at(ui: &mut Ui, start: Instant, ms: u64) {
        ui.advance_to(start + Duration::from_millis(ms));
        ui.prepare();
    }

    const ON: Point = Point { x: 50., y: 10. };
    const OFF: Point = Point { x: 390., y: 290. };

    /// The card, if it shows.
    fn card(ui: &Ui) -> Option<NodeId> {
        ui.overlays().into_iter().find(|&id| !ui.children(id).is_empty())
    }

    #[test]
    fn the_card_opens_after_a_while_under_the_pointer_and_not_for_one_that_passes() {
        let (mut ui, start) = page(&Log::default());
        move_to(&mut ui, ON);
        at(&mut ui, start, 400);
        assert_eq!(card(&ui), None);
        move_to(&mut ui, OFF);
        at(&mut ui, start, 1000);
        assert_eq!((card(&ui), ui.overlays().len(), ui.next_wake()), (None, 0, None), "nothing is left of it");
        move_to(&mut ui, ON);
        at(&mut ui, start, 1600);
        let bounds = ui.bounds(card(&ui).expect("open")).expect("laid out");
        assert_eq!((bounds.x, bounds.y), (8., 26.));
        at(&mut ui, start, 2000);
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None), "it rests while it is open");
    }

    #[test]
    fn the_pointer_can_go_to_the_card_and_press_what_is_in_it() {
        let log = Log::default();
        let (mut ui, start) = page(&log);
        move_to(&mut ui, ON);
        at(&mut ui, start, 600);
        let open = card(&ui).expect("open");
        // Over the gap between the two it is on neither.
        move_to(&mut ui, point(300., 23.));
        at(&mut ui, start, 700);
        let button = child(&ui, open, 0);
        click_on_after_move(&mut ui, button);
        at(&mut ui, start, 3000);
        assert_eq!((log.borrow().len(), card(&ui)), (1, Some(open)));
        move_to(&mut ui, OFF);
        at(&mut ui, start, 3100);
        assert_eq!(card(&ui), Some(open));
        at(&mut ui, start, 3400);
        assert_eq!((card(&ui), ui.overlays().len()), (None, 0));
    }

    fn click_on_after_move(ui: &mut Ui, id: NodeId) {
        let to = centre(ui, id);
        move_to(ui, to);
        click(ui, to);
    }

    #[test]
    fn a_press_on_the_element_a_press_outside_and_escape_close_it() {
        for close in [0, 1, 2] {
            let (mut ui, start) = page(&Log::default());
            move_to(&mut ui, ON);
            at(&mut ui, start, 600);
            assert!(card(&ui).is_some());
            match close {
                0 => click(&mut ui, ON),
                1 => {
                    ui.dispatch(Event::MouseDown { pos: OFF });
                    ui.dispatch(Event::MouseUp { pos: OFF });
                }
                _ => _ = key(&mut ui, "escape"),
            }
            ui.prepare();
            assert_eq!(card(&ui), None, "{close}");
        }
    }

    #[test]
    fn the_focus_from_the_keyboard_opens_it_and_goes_on_into_it() {
        let theme = Theme::light();
        let inside = theme.clone();
        let link = theme.hover_card(theme.button("Ada"), move || inside.button("Follow"));
        let start = Instant::now();
        let mut ui = ui_with(div().flex_col().items_start().child(link));
        ui.advance_to(start);
        key(&mut ui, "tab");
        at(&mut ui, start, 600);
        let open = card(&ui).expect("open");
        key(&mut ui, "tab");
        assert_eq!(ui.focused(), Some(child(&ui, open, 0)));
        at(&mut ui, start, 2000);
        assert_eq!(card(&ui), Some(open), "it stays while the focus is in it");
        key(&mut ui, "tab");
        at(&mut ui, start, 4000);
        assert_eq!(card(&ui), Some(open), "back at the element");
        ui.blur();
        ui.prepare();
        at(&mut ui, start, 6000);
        assert_eq!(card(&ui), None);
    }

    #[test]
    fn the_timer_of_the_element_stays_the_apps() {
        let (mut ui, start) = page(&Log::default());
        let (name, rang) = (child(&ui, widget(&ui), 0), Log::default());
        let bell = rang.clone();
        ui.after(name, Duration::from_millis(900), move |_, _| bell.borrow_mut().push(()));
        move_to(&mut ui, ON);
        at(&mut ui, start, 600);
        assert!(card(&ui).is_some());
        at(&mut ui, start, 1000);
        assert_eq!(rang.borrow().len(), 1);
    }

    #[test]
    fn a_view_that_draws_the_element_without_a_card_closes_it() {
        let draw = |has_card: &bool, _: &View<bool>| {
            let name = div().w(100.).h(20.);
            div().child(if *has_card { Theme::light().hover_card(name, || text("Ada")) } else { name })
        };
        let view = View::new(true, draw);
        let start = Instant::now();
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., view.el());
        ui.advance_to(start);
        ui.prepare();
        move_to(&mut ui, ON);
        at(&mut ui, start, 600);
        assert!(card(&ui).is_some());
        view.update(&mut ui, |has_card| *has_card = false);
        ui.prepare();
        assert!(ui.overlays().is_empty());
    }
}
