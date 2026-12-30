//! A hover card: a panel with more about an element, for while the pointer is on it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::{Anchor, AnchorAlign, Color, El, Key, Lasting, Local, NodeId, Overlay, Role, Ui, div, point};

use crate::Theme;
use crate::outline::{focus_first, move_focus};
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
    /// Whether the focus goes back to the element from a card that Escape closed, which does not open it again.
    goes_back: Cell<bool>,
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
        let goes_back = self.goes_back.take();
        self.turn(ui, element, on && !goes_back);
    }

    /// Opens the card soon when someone `came` to the element, or closes it soon when nobody holds it.
    fn turn(self: &Rc<Self>, ui: &mut Ui, element: NodeId, came: bool) {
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
        // One who stays after a press has closed the card does not open it again.
        if !came || self.waits.get().is_some_and(|waits| ui.is_live(waits)) {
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
        let (theme, held, focused, keys) = (self.theme.get(), self.clone(), self.clone(), self.clone());
        let card = div()
            .role(Role::Group)
            .max_w(MAX_WIDTH)
            .overflow_y_scroll()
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
                held.turn(ui, element, false);
            })
            .on_focus_visible(move |ui, _, on| {
                focused.on_card[By::Focus as usize].set(on);
                focused.turn(ui, element, false);
            })
            .on_key(move |ui, _, key| {
                let is_closed = keys.escape(ui, key);
                if is_closed {
                    move_focus(ui, element);
                    keys.goes_back.set(ui.focused() == Some(element) || focus_first(ui, element));
                }
                is_closed
            })
            .child((self.content.get())());
        let anchor = Anchor { node: element, gap: GAP, align: AnchorAlign::Start, match_width: false };
        // Without `on_dismiss`, which would keep a press on the element, or anywhere else, from what it is for.
        let overlay = Overlay { owner: Some(element), anchor: Some(anchor), ..Default::default() };
        self.open.set(Some(ui.open_overlay(card, overlay)));
        ui.layout();
    }

    /// Closes an open card when `key` is Escape. Returns whether it did.
    fn escape(&self, ui: &mut Ui, key: &Key) -> bool {
        let closes = key.name == "escape" && key.modifiers() == Default::default() && self.is_open(ui);
        if closes {
            self.close(ui);
        }
        closes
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
    /// while the pointer or the focus is on `el` or on the panel itself, so what is
    /// in it can be pressed. A press on `el` closes it and does what it does without
    /// a panel. Escape closes it while the focus is on `el` or in the panel, and so
    /// does removing `el`. It is at most 320 px wide, and scrolls when it is higher
    /// than the room. `content` is called each time that it opens. A finger does not
    /// open it, so keep nothing in it alone. For a few words use [`Theme::tooltip`],
    /// and for a panel that opens by a press [`Theme::open_popover`].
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
            goes_back: Cell::new(false),
        });
        let card = Local::of(&card);
        let (focus, press, keys) = (card.clone(), card.clone(), card.clone());
        el.local(&card)
            .on_hover(move |ui, id, entered| {
                let on = entered && !ui.pointer_is_finger();
                card.get().element(ui, id, By::Pointer, on);
            })
            .on_focus_visible(move |ui, id, on| {
                // A text input shows its focus after a press too.
                let on = on && ui.used_keyboard();
                focus.get().element(ui, id, By::Focus, on);
            })
            .on_key(move |ui, _, key| keys.get().escape(ui, key))
            // Not `on_drag`, with which a finger on `el` could not scroll.
            .on_any_press(move |ui, _, _| press.get().close(ui))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use organza::{Point, View, div, size, text, text::FakeText};

    use super::*;
    use crate::TimeOptions;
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

    /// A page with `el`, which has a card with a button, and a button that writes down its clicks.
    fn page_with(el: impl FnOnce(&Theme) -> El, log: &Log<()>) -> (Ui, Instant) {
        let (theme, log) = (Theme::light(), log.clone());
        let inside = theme.clone();
        let el = theme.hover_card(el(&theme), move || inside.button("Follow"));
        let other = theme.button("Other").on_click(move |_, _| log.borrow_mut().push(()));
        let start = Instant::now();
        let mut ui = ui_with(div().flex_col().items_start().gap(200.).child(el).child(other));
        ui.advance_to(start);
        (ui, start)
    }

    #[test]
    fn a_press_does_what_it_is_for_and_one_on_the_element_closes_the_card_until_the_pointer_comes_again() {
        let log = Log::default();
        let clicks = log.clone();
        let (mut ui, start) =
            page_with(|theme| theme.button("Ada").on_click(move |_, _| clicks.borrow_mut().push(())), &log);
        let [name, other] = [0, 1].map(|index| child(&ui, widget(&ui), index));
        let on = centre(&ui, name);
        move_to(&mut ui, on);
        at(&mut ui, start, 600);
        assert!(card(&ui).is_some());
        click(&mut ui, on);
        assert_eq!((log.borrow().len(), card(&ui)), (1, None));
        at(&mut ui, start, 3000);
        assert_eq!(card(&ui), None);
        move_to(&mut ui, OFF);
        move_to(&mut ui, on);
        at(&mut ui, start, 3600);
        assert!(card(&ui).is_some());
        click_on_after_move(&mut ui, other);
        assert_eq!(log.borrow().len(), 2, "the open card takes no press from the page");
        at(&mut ui, start, 3900);
        assert_eq!(card(&ui), None);
    }

    #[test]
    fn a_press_on_a_text_field_does_not_open_the_card_again() {
        for by_key in [false, true] {
            let (mut ui, start) = page_with(|theme| theme.text_field(""), &Log::default());
            let on = centre(&ui, child(&ui, widget(&ui), 0));
            if by_key {
                key(&mut ui, "tab");
            }
            move_to(&mut ui, on);
            at(&mut ui, start, 600);
            assert!(card(&ui).is_some());
            click(&mut ui, on);
            at(&mut ui, start, 3000);
            assert!(ui.focused_input().is_some() && card(&ui).is_none(), "{by_key}");
        }
    }

    #[test]
    fn a_press_that_the_element_uses_closes_the_card_or_keeps_it_from_opening() {
        let fields: [fn(&Theme) -> El; 2] = [
            |theme| theme.time_field(None, &TimeOptions::default(), |_, _| {}),
            |theme| theme.code_field("0000", "", |_, _| {}),
        ];
        for field in fields {
            for rests in [100, 600] {
                let (mut ui, start) = page_with(field, &Log::default());
                let on = centre(&ui, child(&ui, widget(&ui), 0));
                move_to(&mut ui, on);
                at(&mut ui, start, rests);
                assert_eq!(card(&ui).is_some(), rests == 600);
                click(&mut ui, on);
                at(&mut ui, start, 3000);
                assert_eq!(card(&ui), None, "after {rests} ms");
            }
        }
    }

    #[test]
    fn escape_closes_the_card_and_leaves_the_focus_at_the_element() {
        for in_card in [false, true] {
            let (mut ui, start) = page_with(|theme| div().child(theme.button("Ada")), &Log::default());
            let name = child(&ui, child(&ui, widget(&ui), 0), 0);
            key(&mut ui, "tab");
            at(&mut ui, start, 600);
            let open = card(&ui).expect("open");
            if in_card {
                ui.focus_visible(child(&ui, open, 0));
                ui.prepare();
            }
            assert!(key(&mut ui, "escape"));
            assert_eq!((card(&ui), ui.focused()), (None, Some(name)), "{in_card}");
            at(&mut ui, start, 3000);
            assert_eq!(card(&ui), None, "{in_card}: the focus that came back does not open it");
            key(&mut ui, "tab");
            key(&mut ui, "tab");
            at(&mut ui, start, 3600);
            assert!(card(&ui).is_some(), "{in_card}: the next time it does");
        }
    }

    #[test]
    fn a_finger_scrolls_from_the_element_and_does_not_open_the_card() {
        let (mut ui, start) = page(&Log::default());
        assert!(!ui.drags_at(ON));
        ui.set_pointer_is_finger(true);
        move_to(&mut ui, ON);
        at(&mut ui, start, 1000);
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn a_card_higher_than_the_room_scrolls() {
        let start = Instant::now();
        let name = Theme::light().hover_card(div().w(100.).h(20.), || div().w(50.).h(400.));
        let mut ui = ui_with(div().flex_col().items_start().child(name));
        ui.advance_to(start);
        move_to(&mut ui, ON);
        at(&mut ui, start, 600);
        let open = card(&ui).expect("open");
        let bounds = ui.bounds(open).expect("laid out");
        assert!(bounds.bottom() <= 300. && ui.max_scroll(open).is_some_and(|most| most > 100.), "{bounds:?}");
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
