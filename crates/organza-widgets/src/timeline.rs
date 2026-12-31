//! Timelines: what happened under each other, from the first to the last, and how far it has come.

use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::text::TextStyle;
use organza::{
    Canvas, Color, Corners, Curve, El, FONT_SEMIBOLD, Lasting, Local, Rect, Role, Slot, Timing, Ui, canvas, div, point,
    text,
};

use crate::effects::{ease_out, part};
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The width of the column with the line, and that of the line.
const RAIL: f32 = 24.;
const LINE: f32 = 2.;
/// The radius of a dot, and that of the light around the one where it is now.
const DOT: f32 = 7.;
const LIGHT: f32 = 11.;
/// The room under an item.
const APART: f32 = 22.;
/// How long the line takes from one dot to the next, and the longest that it takes at all.
const STEP: f32 = 0.45;
const LONGEST: f32 = 1.2;

/// Something that happened, or is to happen, in a [`Theme::timeline`].
pub struct TimelineItem {
    title: String,
    time: String,
    words: String,
    more: Option<El>,
}

impl TimelineItem {
    /// An item with this title.
    pub fn new(title: impl Into<String>) -> TimelineItem {
        TimelineItem { title: title.into(), time: String::new(), words: String::new(), more: None }
    }

    /// When it is, such as "14:20" or "Yesterday". It stands at the right of the title.
    pub fn time(mut self, time: impl Into<String>) -> TimelineItem {
        self.time = time.into();
        self
    }

    /// A few words under the title.
    pub fn words(mut self, words: impl Into<String>) -> TimelineItem {
        self.words = words.into();
        self
    }

    /// What stands under the words, such as a picture or a button.
    pub fn child(mut self, child: impl Into<El>) -> TimelineItem {
        self.more = Some(child.into());
        self
    }
}

/// The nodes of an item.
#[derive(Default)]
struct Row {
    item: Slot,
    title: Slot,
    rail: Slot,
}

struct State {
    theme: Given<Theme>,
    now: Value<usize>,
    /// How far the line is drawn, counted in items.
    drawn: Cell<f32>,
    root: Slot,
    rows: Vec<Row>,
    /// Itself, for the animation.
    me: Weak<State>,
}

impl State {
    /// The item where it is now, or how many there are when all is done.
    fn now(&self) -> usize {
        self.now.get().min(self.rows.len())
    }

    fn draw(&self, ui: &mut Ui, drawn: f32) {
        let before = self.drawn.replace(drawn);
        let (from, to) = (before.min(drawn) - 1., before.max(drawn) + 1.);
        for (i, row) in self.rows.iter().enumerate() {
            if (from..=to).contains(&(i as f32)) {
                row.rail.get().into_iter().for_each(|id| ui.repaint(id));
            }
        }
    }

    /// Draws the line and the dot of the item `i`.
    fn paint(&self, c: &mut Canvas, i: usize) {
        let theme = self.theme.get();
        let (x, y, bottom) = (c.size.w / 2., line_height(&theme) / 2., c.size.h);
        // From 0, not there yet, over 1, which is now, to 2, done.
        let at = self.drawn.get() - i as f32 + 1.;
        let (come, done) = (part(at, 0.75, 1.), part(at, 1., 1.4));
        let mut line = |from: f32, to: f32, color: Color| {
            c.rect(Rect::new(x - LINE / 2., from, LINE, (to - from).max(0.)), color);
        };
        if i > 0 {
            line(0., y - DOT, theme.border.lerp(theme.accent, part(at, 0.9, 1.)));
        }
        if i + 1 < self.rows.len() {
            let top = y + DOT;
            let full = top + (bottom - top) * part(at, 1., 1.95);
            line(full, bottom, theme.border);
            line(top, full, theme.accent);
        }
        let mut dot = |radius: f32, color: Color| {
            if radius > 0. {
                c.rounded_rect(
                    Rect::new(x - radius, y - radius, 2. * radius, 2. * radius),
                    Corners::all(radius),
                    color,
                );
            }
        };
        if done < 1. {
            dot(DOT + (LIGHT - DOT) * come * (1. - done), theme.accent.opacity(0.18 * come));
        }
        let edge = theme.border.lerp(theme.accent, come);
        dot(DOT, edge);
        dot((DOT - LINE) * (1. - done), theme.surface);
        dot((DOT - LINE - 2.) * come * (1. - done), theme.accent);
        if done > 0. {
            let spot = |dx: f32, dy: f32| point(x + dx * DOT * done, y + dy * DOT * done);
            c.polyline(&[spot(-0.42, 0.03), spot(-0.1, 0.34), spot(0.44, -0.3)], 1.75, theme.on_accent);
        }
    }

    fn ink(&self, i: usize) -> Color {
        let theme = self.theme.get();
        if i <= self.now() { theme.text } else { theme.muted }
    }
}

/// The height of a line of the title. The dot stands in the middle of the first one.
fn line_height(theme: &Theme) -> f32 {
    TextStyle { size: theme.text_size, ..Default::default() }.line_height_px()
}

impl Lasting for State {
    fn fits(&self, next: &Self) -> bool {
        self.now.fits(&next.now) && self.rows.len() == next.rows.len()
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        let anew = self.theme.go_on(&next.theme);
        self.now.go_on(ui, self, &next.now, anew);
    }
}

impl Show<usize> for State {
    fn show(&self, ui: &mut Ui, _: usize) {
        let now = self.now();
        for (i, row) in self.rows.iter().enumerate() {
            row.title.get().into_iter().for_each(|id| ui.set_text_color(id, self.ink(i)));
            row.item.get().into_iter().for_each(|id| ui.set_access(id, |a| a.selected = i == now));
        }
        let Some(root) = self.root.get() else { return self.drawn.set(now as f32) };
        let (from, to) = (self.drawn.get(), now as f32);
        ui.stop_own_animation(root);
        if ui.reduced_motion() || from == to {
            return self.draw(ui, to);
        }
        let Some(this) = self.me.upgrade() else { return };
        let run = Duration::from_secs_f32(((to - from).abs() * STEP).min(LONGEST));
        ui.animate_own(root, Timing::ease(run, Curve::Linear), move |ui, _, t| {
            this.draw(ui, if t < 1. { from + (to - from) * ease_out(t) } else { to });
        });
    }
}

impl Theme {
    /// A list of `items` in the order of time, on a line that is drawn as far as the item `now`: an order on its way, the
    /// steps of a release, a history. Those before `now` are done and have a check mark, the one at `now` has a light
    /// around it, and later ones are pale. With `now` past the last one all are done, as in a history. Give it a
    /// [`Value`] and set that: the line runs on to the next dot. It asks for no frame when it is there, and with reduced
    /// motion it is there at once. It is as wide as its parent.
    ///
    /// ```
    /// use organza_widgets::{Theme, TimelineItem, Value};
    ///
    /// let now = Value::new(1);
    /// let order = [
    ///     TimelineItem::new("Ordered").time("Monday"),
    ///     TimelineItem::new("On its way").time("Today").words("It left Hamburg at 8:40."),
    ///     TimelineItem::new("At your door"),
    /// ];
    /// let timeline = Theme::light().timeline(order, &now);
    /// # let _ = timeline;
    /// ```
    pub fn timeline(&self, items: impl IntoIterator<Item = TimelineItem>, now: impl Into<Value<usize>>) -> El {
        let items: Vec<TimelineItem> = items.into_iter().collect();
        let now = now.into();
        let state = Rc::new_cyclic(|me| State {
            theme: Given::new(self.clone()),
            drawn: Cell::new(now.get().min(items.len()) as f32),
            now,
            root: Slot::default(),
            rows: items.iter().map(|_| Row::default()).collect(),
            me: me.clone(),
        });
        state.now.shown_by(&state);
        let shared = Local::of(&state);
        let (last, now) = (items.len().saturating_sub(1), state.now());
        let small = self.text_size * 0.87;
        let rows = items.into_iter().enumerate().map(|(i, item)| {
            let (row, drawn) = (&state.rows[i], shared.clone());
            let rail = canvas(move |c: &mut Canvas| drawn.get().paint(c, i)).slot(&row.rail).access_hidden();
            let title = text(item.title)
                .slot(&row.title)
                .flex_1()
                .min_w_0()
                .font_weight(FONT_SEMIBOLD)
                .text_color(state.ink(i));
            let time = text(&*item.time).flex_shrink_0().whitespace_nowrap().tabular_numbers().text_size(small);
            let head = div().flex_row().items_baseline().gap(12.).child(title);
            let head = head.child(time.text_color(self.muted).when(item.time.is_empty(), El::hidden));
            let words = text(&*item.words).text_size(small).text_color(self.muted);
            let more = item.more.map(|more| div().pt(8.).flex_col().items_start().child(more));
            let said = div()
                .flex_1()
                .min_w_0()
                .flex_col()
                .gap(2.)
                .pb(if i < last { APART } else { 0. })
                .child(head)
                .child(words.when(item.words.is_empty(), El::hidden))
                .children(more);
            div()
                .slot(&row.item)
                .role(Role::ListItem)
                .access_selected(i == now)
                .flex_row()
                .gap(10.)
                .child(rail.flex_shrink_0().w(RAIL))
                .child(said)
        });
        div()
            .local(&shared)
            .slot(&state.root)
            .role(Role::List)
            .w_full()
            .min_w_0()
            .flex_col()
            .text_size(self.text_size)
            .disabled_opacity(DISABLED)
            .children(rows.collect::<Vec<_>>())
    }
}

#[cfg(test)]
mod tests {
    use organza::{El, Role, Ui, div};

    use super::TimelineItem;
    use crate::test_support::*;
    use crate::{Theme, Value};

    fn order(now: impl Into<Value<usize>>) -> El {
        let items = [
            TimelineItem::new("Ordered").time("Mon").words("Thank you"),
            TimelineItem::new("Packed"),
            TimelineItem::new("Sent").child(div().size(30.)),
            TimelineItem::new("Here"),
        ];
        Theme::light().timeline(items, now)
    }

    fn rail(ui: &Ui, i: usize) -> organza::Rect {
        ui.bounds(child(ui, child(ui, widget(ui), i), 0)).unwrap()
    }

    /// How long the line is that is drawn in the accent colour.
    fn line(film: &Film) -> f32 {
        let accent = Theme::light().accent.pack_premul();
        film.drawn(|i| i.color == accent && i.rect[2] == 2.).iter().map(|i| i.rect[3]).sum()
    }

    fn at(ui: &Ui) -> Vec<bool> {
        ui.access_tree().into_iter().filter(|n| n.role == Role::ListItem).map(|n| n.selected).collect()
    }

    #[test]
    fn the_rails_of_the_items_join_to_one_line() {
        let ui = ui_with(order(1));
        for i in 0..3 {
            let (this, next) = (rail(&ui, i), rail(&ui, i + 1));
            assert_eq!((this.w, this.y + this.h), (24., next.y));
        }
        assert!(rail(&ui, 2).h >= 30. + 22.);
        assert_eq!(at(&ui), [false, true, false, false]);
    }

    #[test]
    fn the_line_runs_on_to_where_it_is_now_and_rests() {
        let now = Value::new(0);
        let mut film = Film::of(order(&now));
        assert_eq!((film.rest(), line(&film)), (0, 0.));
        now.set(&mut film.ui, 2);
        film.go(0.2);
        let half = line(&film);
        let frames = film.rest();
        assert!((30..70).contains(&frames), "{frames} frames");
        let full = line(&film);
        assert!(half > 0. && half < full, "{half} of {full}");
        assert_eq!(at(&film.ui), [false, false, true, false]);
        now.set(&mut film.ui, 0);
        film.rest();
        assert_eq!(line(&film), 0.);
    }

    #[test]
    fn past_the_last_item_all_are_done() {
        let now = Value::new(9);
        let film = Film::of(order(&now));
        let theme = Theme::light();
        let drawn = |color: organza::Color| film.drawn(|i| i.color == color.pack_premul()).len();
        assert_eq!(drawn(theme.accent.opacity(0.18)), 0);
        assert_eq!(drawn(theme.on_accent), 4 * 2, "each has a check mark of two strokes, and no hole");
        assert_eq!((at(&film.ui), now.get()), (vec![false; 4], 9));
    }

    #[test]
    fn with_reduced_motion_the_line_is_there_at_once() {
        let now = Value::new(0);
        let mut film = Film::with_motion(order(&now), true);
        now.set(&mut film.ui, 3);
        film.go(0.);
        assert!(!film.ui.wants_frame());
        assert!(line(&film) > 60.);
    }
}
