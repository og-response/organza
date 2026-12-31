//! A card that opens to a page from where it stands.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::style::{Dimension, Display, LengthPercentageAuto, Position, Style};
use organza::{
    Color, Cursor, Curve, El, Handler, Lasting, Local, NodeId, Overlay, Rect, Role, Slot, Timing, Ui, div, point,
};

use crate::callback::Callback;
use crate::effects::{CARD_RADIUS, fill_card, part};
use crate::outline::focus_first;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// How the card opens and closes, and how long it takes to rise a little under the pointer.
const OPEN: Timing = Timing::Spring { response: Duration::from_millis(480), bounce: 0.12 };
const CLOSE: Timing = Timing::Ease { duration: Duration::from_millis(280), curve: Curve::InOut };
const LIFT: Duration = Duration::from_millis(140);
/// The width of a page that has the room, and what stays free of the window around it.
const WIDTH: f32 = 640.;
const FREE: f32 = 24.;
/// How dark what is behind the page gets.
const SHADE: f32 = 0.45;

/// What the app draws, made anew each time that the card opens.
type Content = Box<dyn Fn() -> El>;

/// The page over the window.
#[derive(Clone, Default)]
struct Sheet {
    shade: Slot,
    panel: Slot,
    /// The card once more, and the page itself, which lie on each other while it opens.
    face: Slot,
    page: Slot,
    /// How far it is open.
    share: Rc<Cell<f32>>,
}

struct Opening {
    this: Weak<Opening>,
    theme: Given<Theme>,
    name: Given<String>,
    face: Given<Content>,
    page: Given<Content>,
    /// The card, and what is in it.
    card: Slot,
    inner: Slot,
    open: Value<bool>,
    sheet: RefCell<Option<(NodeId, Sheet)>>,
    on_change: Callback<bool>,
}

/// Lays out the panel in the middle of the window, as large as its page.
fn rests(s: &mut Style) {
    s.position = Position::Relative;
    (s.inset.left, s.inset.top) = (LengthPercentageAuto::Auto, LengthPercentageAuto::Auto);
    (s.size.width, s.size.height) = (Dimension::Length(WIDTH), Dimension::Auto);
    s.max_size.width = LengthPercentageAuto::Percent(1.);
    s.max_size.height = LengthPercentageAuto::Percent(1.);
}

/// Lays out the panel in the box `r` of the window.
fn lies(s: &mut Style, r: Rect) {
    s.position = Position::Absolute;
    (s.inset.left, s.inset.top) = (LengthPercentageAuto::Length(r.x), LengthPercentageAuto::Length(r.y));
    (s.size.width, s.size.height) = (Dimension::Length(r.w.max(0.)), Dimension::Length(r.h.max(0.)));
    (s.max_size.width, s.max_size.height) = (LengthPercentageAuto::Auto, LengthPercentageAuto::Auto);
}

/// Has the page fill the panel at rest, or keep the size that it has there while the panel gets larger.
fn page_size(s: &mut Style, r: Option<Rect>) {
    let length = |v: Option<f32>| v.map_or(Dimension::Auto, Dimension::Length);
    (s.size.width, s.size.height) = (length(r.map(|r| r.w)), length(r.map(|r| r.h)));
    s.flex_shrink = if r.is_some() { 0. } else { 1. };
}

fn between(a: Rect, b: Rect, t: f32) -> Rect {
    let at = |a: f32, b: f32| a + (b - a) * t;
    Rect::new(at(a.x, b.x), at(a.y, b.y), at(a.w, b.w), at(a.h, b.h))
}

impl Sheet {
    /// Shows the page open by `share`, from the card at `card` to its own place at `whole`.
    fn put(&self, ui: &mut Ui, card: Rect, whole: Rect, share: f32) {
        self.share.set(share);
        let now = between(card, whole, share);
        if let Some(panel) = self.panel.get() {
            ui.set_style(panel, |s| lies(s, now));
        }
        // The card is laid out as large as the panel. The page keeps its layout, or its lines would break anew on the way,
        // and is as wide as the panel by a scale from its upper left corner.
        if let Some(face) = self.face.get() {
            ui.set_opacity(face, 1. - part(share, 0.05, 0.45));
        }
        if let Some(page) = self.page.get() {
            let scale = if whole.w > 0. { now.w / whole.w } else { 1. };
            ui.set_paint(page, |p| {
                p.opacity = part(share, 0.2, 0.7);
                p.transform.scale = scale;
                p.transform.translate = point((scale - 1.) * whole.w / 2., (scale - 1.) * whole.h / 2.);
            });
        }
        if let Some(shade) = self.shade.get() {
            ui.set_opacity(shade, share.clamp(0., 1.));
        }
    }

    /// Shows the page alone, laid out by the window.
    fn rest(&self, ui: &mut Ui) {
        self.share.set(1.);
        if let (Some(shade), Some(panel), Some(face), Some(page)) =
            (self.shade.get(), self.panel.get(), self.face.get(), self.page.get())
        {
            ui.set_opacity(shade, 1.);
            ui.set_style(panel, rests);
            ui.set_style(face, |s| s.display = Display::None);
            ui.set_style(page, |s| page_size(s, None));
            ui.set_paint(page, |p| {
                p.opacity = 1.;
                (p.transform.scale, p.transform.translate) = (1., point(0., 0.));
            });
        }
    }

    /// Finds out where the page is when it is open, and has both lie on each other in the panel. Without a layout it is at
    /// `card`.
    fn begin(&self, ui: &mut Ui, card: Rect) -> Rect {
        self.rest(ui);
        ui.layout();
        let whole = self.panel.get().and_then(|panel| ui.bounds(panel)).unwrap_or(card);
        if let (Some(face), Some(page)) = (self.face.get(), self.page.get()) {
            ui.set_style(face, |s| s.display = Display::Flex);
            ui.set_style(page, |s| page_size(s, Some(whole)));
        }
        whole
    }
}

impl Opening {
    /// Opens or closes it for the user.
    fn turn(&self, ui: &mut Ui, open: bool) {
        if self.open.put(open) {
            self.show(ui, open);
            self.open.tell(ui, &self.on_change, open);
        }
    }

    fn hide_card(&self, ui: &mut Ui, hidden: bool) {
        if let Some(inner) = self.inner.get() {
            ui.set_opacity(inner, if hidden { 0. } else { 1. });
        }
    }

    /// Opens the page over the window, from where the card is.
    fn open(self: &Rc<Self>, ui: &mut Ui) {
        let Some(card) = self.card.get() else { return };
        let from = ui.drawn_bounds(card).unwrap_or_default();
        let running = self.sheet.borrow().clone().filter(|(id, _)| ui.is_live(*id));
        let sheet = running.map_or_else(|| self.lay(ui, card, from), |(_, sheet)| sheet);
        let Some(panel) = sheet.panel.get() else { return };
        self.hide_card(ui, true);
        if ui.reduced_motion() {
            ui.stop_own_animation(panel);
            return sheet.rest(ui);
        }
        let (first, whole) = (sheet.share.get(), Cell::new(None::<Rect>));
        ui.animate_own(panel, OPEN, move |ui, _, done| {
            if done == 1. {
                return sheet.rest(ui);
            }
            let to = whole.get().unwrap_or_else(|| sheet.begin(ui, from));
            whole.set(Some(to));
            sheet.put(ui, from, to, first + (1. - first) * done);
        });
    }

    /// Closes the page to where the card is now.
    fn close(self: &Rc<Self>, ui: &mut Ui) {
        let Some((overlay, sheet)) = self.sheet.borrow().clone() else { return };
        let Some(panel) = sheet.panel.get().filter(|_| !ui.reduced_motion()) else { return self.gone(ui, overlay) };
        let (first, whole, opening) = (sheet.share.get(), Cell::new(None::<Rect>), self.clone());
        ui.animate_own(panel, CLOSE, move |ui, _, done| {
            if done == 1. {
                return opening.gone(ui, overlay);
            }
            let card = opening.card.get().and_then(|card| ui.drawn_bounds(card)).unwrap_or_default();
            let from = whole.get().unwrap_or_else(|| sheet.begin(ui, card));
            whole.set(Some(from));
            sheet.put(ui, card, from, first * (1. - done));
        });
    }

    /// Takes the page away, and shows the card again.
    fn gone(&self, ui: &mut Ui, overlay: NodeId) {
        self.sheet.replace(None);
        self.hide_card(ui, false);
        ui.close_overlay(overlay);
    }

    /// Puts the page over the window, where the card is and as large.
    fn lay(self: &Rc<Self>, ui: &mut Ui, card: NodeId, from: Rect) -> Sheet {
        let (sheet, theme) = (Sheet::default(), self.theme.get());
        let edges = |el: El| el.absolute().left(0.).top(0.);
        let shade = edges(div()).slot(&sheet.shade).size_full().bg(Color::BLACK.opacity(SHADE)).opacity(0.);
        let face = edges(div()).slot(&sheet.face).size_full().ignore_pointer().access_hidden();
        let page = div()
            .slot(&sheet.page)
            .flex_col()
            .min_h_0()
            .min_w_0()
            .opacity(0.)
            .child(theme.scroll_over((self.page.get())()).min_h_0());
        let panel = div()
            .slot(&sheet.panel)
            .role(Role::Dialog)
            .access_label(self.name.get().as_str())
            .flex_col()
            .overflow_hidden()
            .rounded(CARD_RADIUS)
            .bg(theme.surface)
            .shadow(Color::BLACK.opacity(0.3), point(0., 10.), 32., 0.)
            .text_size(theme.text_size)
            .text_color(theme.text)
            .style(|s| lies(s, from))
            .on_click(|_, _| {})
            .child(page)
            .child(face.child(fill_card((self.face.get())())));
        let (press, dismiss) = (self.clone(), self.clone());
        let backdrop = div()
            .size_full()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .p(FREE)
            .overflow_hidden()
            .on_click(move |ui, _| press.turn(ui, false))
            .child(shade)
            .child(panel);
        let on_dismiss: Handler = Box::new(move |ui: &mut Ui, _: NodeId| dismiss.turn(ui, false));
        let overlay = Overlay { modal: true, on_dismiss: Some(on_dismiss), owner: Some(card), ..Default::default() };
        let id = ui.open_overlay(backdrop, overlay);
        self.sheet.replace(Some((id, sheet.clone())));
        focus_first(ui, id);
        sheet
    }
}

impl Lasting for Opening {
    fn fits(&self, next: &Self) -> bool {
        self.open.fits(&next.open)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        // An open page stays as it is. The next one is made anew.
        self.theme.take(&next.theme);
        self.name.take(&next.name);
        self.face.take(&next.face);
        self.page.take(&next.page);
        self.on_change.go_on(&next.on_change);
        self.open.go_on(ui, self, &next.open, false);
    }

    fn leave(&self, ui: &mut Ui) {
        let open = self.sheet.borrow().as_ref().map(|(overlay, _)| *overlay);
        if let Some(overlay) = open {
            self.gone(ui, overlay);
        }
    }
}

impl Show<bool> for Opening {
    fn show(&self, ui: &mut Ui, open: bool) {
        if let Some(card) = self.card.get() {
            ui.set_access(card, |a| a.expanded = Some(open));
        }
        if let Some(opening) = self.this.upgrade() {
            if open { opening.open(ui) } else { opening.close(ui) }
        }
    }
}

impl Theme {
    /// A card that opens to a page from where it stands, and closes to it again: a story, a photo or a product in a list,
    /// with all about it. `name` is what a screen reader says for both. `card` makes what is on the card, which fills it, and
    /// `page` what is on the page. Both are called each time that it opens, and while the page grows out of the card the one
    /// fades into the other. So have them begin alike, with the same picture say. The corners are
    /// round by 16 px, and a picture that lies in one is to have it round too. The page is up to 640 px wide, keeps 24 px
    /// from the edges of the window, and scrolls when it is higher. A press, Enter or Space opens the card. Escape or a press
    /// beside the page closes it, and the focus goes back to the card. Then `on_change` is called with whether it is open.
    /// Give the card a size, and a [`Value`] with which a button on the page can close it.
    ///
    /// ```
    /// use organza::{div, rgb, text};
    /// use organza_widgets::{Theme, Value};
    ///
    /// let (theme, open) = (Theme::light(), Value::new(false));
    /// let cover = || div().h(180.).bg(rgb(0x3b82f6));
    /// let page = {
    ///     let (theme, open) = (theme.clone(), open.clone());
    ///     move || {
    ///         let open = open.clone();
    ///         let done = theme.button("Done").on_click(move |ui, _| open.set(ui, false));
    ///         div().flex_col().child(cover()).child(text("All about it")).child(done)
    ///     }
    /// };
    /// let story = theme.opening_card("The sea", cover, page, &open, |_, _| {}).w(240.).h(180.);
    /// # let _ = story;
    /// ```
    pub fn opening_card(
        &self,
        name: &str,
        card: impl Fn() -> El + 'static,
        page: impl Fn() -> El + 'static,
        open: impl Into<Value<bool>>,
        on_change: impl FnMut(&mut Ui, bool) + 'static,
    ) -> El {
        let held = open.into();
        let face = card();
        let opening = Rc::new_cyclic(|this| Opening {
            this: this.clone(),
            theme: Given::new(self.clone()),
            name: Given::new(name.to_string()),
            face: Given::new(Box::new(card)),
            page: Given::new(Box::new(page)),
            card: Slot::default(),
            inner: Slot::default(),
            open: held.clone(),
            sheet: RefCell::default(),
            on_change: Callback::new(on_change),
        });
        held.shown_by(&opening);
        let slots = (opening.card.clone(), opening.inner.clone());
        let opening = Local::of(&opening);
        let started = opening.clone();
        let inner = div().slot(&slots.1).size_full().flex_col().child(fill_card(face));
        // One that is open from the start opens in its first frame, as there is no window before. A closed one has the
        // animation too: a view takes the node away whose own animation comes or goes.
        let inner = inner.animate_own(Duration::ZERO, move |ui, _, _| {
            let opening = started.get();
            if opening.open.get() && opening.sheet.borrow().is_none() {
                opening.show(ui, true);
            }
        });
        div()
            .local(&opening)
            .slot(&slots.0)
            .role(Role::Button)
            .access_label(name)
            .access_expanded(held.get())
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_col()
            .rounded(CARD_RADIUS)
            .hover_scale(1.015)
            .active_scale(0.985)
            .transition(LIFT)
            .focus_ring(self.focus, 3., 3.)
            .disabled_opacity(DISABLED)
            .child(inner)
            .on_click(move |ui, _| opening.get().turn(ui, true))
    }
}
