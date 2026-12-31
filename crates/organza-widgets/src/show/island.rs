//! A pill that grows to show more.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::style::LengthPercentageAuto::{Length, Percent};
use organza::style::{AlignItems, Dimension, Display, Position, Style};
use organza::{Color, Cursor, El, Lasting, Local, NodeId, Role, Size, Slot, Timing, Ui, div, point};

use crate::callback::Callback;
use crate::effects::part;
use crate::outline::move_focus;
use crate::theme::DISABLED;
use crate::value::Show;
use crate::{Theme, Value};

/// How the pill grows and shrinks.
const GROW: Timing = Timing::Spring { response: Duration::from_millis(460), bounce: 0.22 };
/// The corner radius of the pill, which is round at its ends while it is low.
const RADIUS: f32 = 24.;
/// How small what comes is at first.
const SMALL: f32 = 0.9;

#[derive(Clone, Default)]
struct Parts {
    pill: Slot,
    /// What shows in the closed pill, and in the open one.
    faces: [Slot; 2],
}

struct Island {
    parts: Parts,
    open: Value<bool>,
    on_change: Callback<bool>,
}

/// Lays out a face that is alone in the pill, which is as large as this one, or one that is not there.
fn rests(s: &mut Style, shows: bool) {
    s.display = if shows { Display::Flex } else { Display::None };
    s.position = Position::Relative;
    (s.inset.left, s.margin.left) = (Length(0.), Length(0.));
    (s.size.width, s.size.height) = (Dimension::Auto, Dimension::Auto);
}

/// Lays out a face of the size `size` in the middle of a pill that grows, which cuts it.
fn floats(s: &mut Style, size: Size) {
    s.display = Display::Flex;
    s.position = Position::Absolute;
    (s.inset.left, s.margin.left) = (Percent(0.5), Length(-size.w / 2.));
    (s.size.width, s.size.height) = (Dimension::Length(size.w), Dimension::Length(size.h));
}

fn sized(s: &mut Style, size: Option<Size>) {
    let length = |v: Option<f32>| v.map_or(Dimension::Auto, Dimension::Length);
    (s.size.width, s.size.height) = (length(size.map(|s| s.w)), length(size.map(|s| s.h)));
}

impl Parts {
    /// Shows one of the faces alone, at rest.
    fn rest(&self, ui: &mut Ui, open: bool) {
        for (face, shows) in self.faces.iter().zip([!open, open]) {
            if let Some(face) = face.get() {
                ui.set_style(face, |s| rests(s, shows));
                ui.set_paint(face, |p| (p.opacity, p.transform.scale) = (1., 1.));
            }
        }
        if let Some(pill) = self.pill.get() {
            ui.set_style(pill, |s| sized(s, None));
        }
    }

    /// Grows or shrinks from what the user sees now.
    fn turn(&self, ui: &mut Ui, open: bool) {
        let (Some(pill), [Some(face), Some(more)]) = (self.pill.get(), self.faces.each_ref().map(Slot::get)) else {
            return;
        };
        if ui.reduced_motion() {
            ui.stop_own_animation(pill);
            return self.rest(ui, open);
        }
        let (comes, goes) = if open { (more, face) } else { (face, more) };
        let (Some(from), Some(left)) = (ui.layout_size(pill), ui.layout_size(goes)) else {
            return self.rest(ui, open);
        };
        let opacity = |id: NodeId| ui.paint(id).map_or(1., |p| p.opacity);
        let is_there = |id: NodeId| ui.style(id).is_some_and(|s| s.display != Display::None);
        let seen = [if is_there(comes) { opacity(comes) } else { 0. }, opacity(goes)];
        // A view may have drawn it at its end already: until the next frame it is as the user saw it.
        ui.set_style(pill, |s| sized(s, Some(from)));
        ui.set_style(goes, |s| floats(s, left));
        ui.set_paint(comes, |p| p.opacity = seen[0]);
        let (parts, end) = (self.clone(), Cell::new(None::<Size>));
        ui.animate_own(pill, GROW, move |ui, pill, done| {
            if done == 1. {
                return parts.rest(ui, open);
            }
            let to = end.get().unwrap_or_else(|| {
                // It is laid out as it will be, to know its size.
                ui.set_style(pill, |s| sized(s, None));
                ui.set_style(comes, |s| rests(s, true));
                ui.set_style(goes, |s| rests(s, false));
                ui.layout();
                let (to, size) = (ui.layout_size(pill).unwrap_or(from), ui.layout_size(comes).unwrap_or(from));
                ui.set_style(comes, |s| floats(s, size));
                ui.set_style(goes, |s| floats(s, left));
                end.set(Some(to));
                to
            });
            let now = |from: f32, to: f32| (from + (to - from) * done).max(0.);
            ui.set_style(pill, |s| sized(s, Some(Size { w: now(from.w, to.w), h: now(from.h, to.h) })));
            let (come, go) = (part(done, 0.25, 0.8), part(done, 0., 0.4));
            ui.set_paint(comes, |p| {
                p.opacity = seen[0] + (1. - seen[0]) * come;
                p.transform.scale = SMALL + (1. - SMALL) * come;
            });
            ui.set_paint(goes, |p| p.opacity = seen[1] * (1. - go));
        });
    }
}

/// Whether the click that `pill` gets now was a press on something in it that takes the focus, such as a slider.
fn on_control(ui: &Ui, pill: NodeId) -> bool {
    let Some(focused) = ui.focused().filter(|&id| id != pill) else { return false };
    let mut at = ui.pointer().and_then(|p| ui.hit_test(p));
    while let Some(id) = at.filter(|&id| id != pill) {
        if id == focused {
            return true;
        }
        at = ui.parent(id);
    }
    false
}

impl Island {
    /// Opens or closes it for the user.
    fn flip(&self, ui: &mut Ui) {
        let open = !self.open.get();
        self.open.put(open);
        self.show(ui, open);
        self.open.tell(ui, &self.on_change, open);
    }
}

impl Lasting for Island {
    fn fits(&self, next: &Self) -> bool {
        self.open.fits(&next.open)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.open.go_on(ui, self, &next.open, false);
    }
}

impl Show<bool> for Island {
    fn show(&self, ui: &mut Ui, open: bool) {
        if let Some(pill) = self.parts.pill.get() {
            ui.set_access(pill, |a| a.expanded = Some(open));
        }
        self.parts.turn(ui, open);
    }
}

impl Theme {
    /// A pill that shows `face`, a word or two about what goes on, and grows to show `more` at a press, Enter or Space: the
    /// song that plays and its buttons, a call, or a download. A press on what is no control in the open one closes it, and
    /// so does Escape while the focus is in it. Then `on_change` is called with whether it is open. It is as large as what it
    /// shows, and stands in the middle of a column. What is beside it moves as it grows, so put it in an `absolute` box when
    /// it is to lie over the page. Give it an `access_label`, and a [`Value`] to read and set it from outside.
    ///
    /// ```
    /// use organza::{div, text};
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::light();
    /// let more = div().w(300.).p(16.).child(text("Clair de lune")).child(theme.button("Pause"));
    /// let island = theme.island(text("Clair de lune"), more, false, |_, open| println!("{open}"));
    /// # let _ = island.access_label("Music");
    /// ```
    pub fn island(
        &self,
        face: impl Into<El>,
        more: impl Into<El>,
        open: impl Into<Value<bool>>,
        on_change: impl FnMut(&mut Ui, bool) + 'static,
    ) -> El {
        let held = open.into();
        let open = held.get();
        let parts = Parts::default();
        let island = Rc::new(Island { parts: parts.clone(), open: held.clone(), on_change: Callback::new(on_change) });
        held.shown_by(&island);
        let island = Local::of(&island);
        let face = div().px(16.).py(9.).child(face);
        let part = |index: usize, el: El, shows: bool| {
            div().slot(&parts.faces[index]).flex_col().flex_shrink_0().style(|s| rests(s, shows)).child(el)
        };
        let keys = island.clone();
        div()
            .slot(&parts.pill)
            .local(&island)
            .role(Role::Group)
            .access_expanded(open)
            .focusable()
            .cursor(Cursor::Pointer)
            .relative()
            .flex_col()
            .flex_shrink_0()
            .style(|s| s.align_self = Some(AlignItems::CENTER))
            .overflow_hidden()
            .rounded(RADIUS)
            .bg(self.surface)
            .border(1.)
            .border_color(self.border)
            .shadow(Color::BLACK.opacity(0.18), point(0., 4.), 18., 0.)
            .text_size(self.text_size)
            .text_color(self.text)
            .focus_ring(self.focus, 2., 2.)
            .disabled_opacity(DISABLED)
            .child(part(0, face, !open))
            .child(part(1, more.into(), open))
            .on_click(move |ui, pill| {
                if !on_control(ui, pill) {
                    island.get().flip(ui);
                }
            })
            .on_key(move |ui, pill, key| {
                let island = keys.get();
                let closes = key.name == "escape" && key.modifiers() == Default::default() && island.open.get();
                if closes {
                    move_focus(ui, pill);
                    island.flip(ui);
                }
                closes
            })
    }
}
