//! Round buttons that stay pressed: one that plays and pauses, and one with an icon.

use std::time::Duration;

use organza::{AccessValue, Canvas, Color, El, IconId, Role, Slot, Timing, Ui, canvas, icon, point};

use super::moving::{GLIDE, Moving};
use crate::toggle::Toggle;
use crate::{Theme, Value};

/// The sides of the two buttons and of the icon.
const PLAY: f32 = 44.;
const ROUND: f32 = 52.;
const ICON: f32 = 20.;
/// How long the fill takes to change.
const FILL: Duration = Duration::from_millis(160);

/// Draws the mark of a player: at 0 the triangle, at 1 the two bars, and between them what is on its way.
fn mark(c: &mut Canvas, t: f32, ink: Color) {
    let (w, h) = (c.size.w, c.size.h);
    // The corners of the left half and of the right one, as shares of the canvas.
    const TRIANGLE: [[(f32, f32); 4]; 2] =
        [[(0.36, 0.3), (0.53, 0.4), (0.53, 0.6), (0.36, 0.7)], [(0.52, 0.394), (0.7, 0.5), (0.7, 0.5), (0.52, 0.606)]];
    const BARS: [[(f32, f32); 4]; 2] = [
        [(0.35, 0.32), (0.45, 0.32), (0.45, 0.68), (0.35, 0.68)],
        [(0.55, 0.32), (0.65, 0.32), (0.65, 0.68), (0.55, 0.68)],
    ];
    for (from, to) in TRIANGLE.iter().zip(&BARS) {
        let at = |i: usize| {
            let ((ax, ay), (bx, by)) = (from[i], to[i]);
            point((ax + (bx - ax) * t) * w, (ay + (by - ay) * t) * h)
        };
        c.quad([at(0), at(1), at(2), at(3)], ink);
    }
}

impl Theme {
    /// A round button in the accent colour that starts and stops something, such as a sound or a download: a triangle
    /// while it is off, and two bars while it is `on`, that is while it plays. The one turns into the other. A press,
    /// Enter or Space flips it and calls `on_change`. Give it a [`Value`] to stop it at the end. It is 44 px wide. `name`
    /// is what a screen reader says, such as "Play".
    pub fn play_button(
        &self,
        name: &str,
        on: impl Into<Value<bool>>,
        on_change: impl FnMut(&mut Ui, bool) + 'static,
    ) -> El {
        let value = on.into();
        let on = value.get();
        let (moving, face, ink) = (Moving::new(vec![f32::from(u8::from(on))]), Slot::default(), self.on_accent);
        let show = {
            let (moving, face) = (moving.clone(), face.clone());
            move |ui: &mut Ui, on: bool, moves: bool| {
                if moves {
                    moving.get().go(ui, &face, vec![f32::from(u8::from(on))], GLIDE / 2);
                }
            }
        };
        let toggle = Toggle::new(self, value, show, on_change);
        let drawn = moving.clone();
        let sign = canvas(move |c: &mut Canvas| mark(c, drawn.get().first(), ink)).slot(&face).size_full();
        let accent = self.accent;
        self.pressable(accent, accent.opacity(0.85), accent.opacity(0.7), accent)
            .local(&moving)
            .local(&toggle)
            .slot(&toggle.get().root)
            .role(Role::CheckBox)
            .access_label(name)
            .access_value(AccessValue::Toggled(on))
            .flex_shrink_0()
            .size(PLAY)
            .rounded_full()
            .child(sign)
            .on_click(move |ui, _| toggle.get().flip(ui))
    }

    /// A round button with an icon that stays pressed, for something that is on or off, such as the network or the dark
    /// look: in the accent colour while it is `on`, and pale while it is not. The icon springs when it changes. A press,
    /// Enter or Space flips it and calls `on_change`. Give it a [`Value`] to read and set it from outside. It is 52 px
    /// wide; chain `size` for another. `name` is what a screen reader says. For a square one that lies in a toolbar use
    /// [`Theme::icon_toggle`].
    pub fn round_toggle(
        &self,
        picture: IconId,
        name: &str,
        on: impl Into<Value<bool>>,
        on_change: impl FnMut(&mut Ui, bool) + 'static,
    ) -> El {
        let value = on.into();
        let on = value.get();
        let (button, sign) = (Slot::default(), Slot::default());
        let off = [self.pressed, self.border, self.border];
        let lit = [self.accent, self.accent.opacity(0.85), self.accent.opacity(0.7)];
        let looks = [(off, self.text), (lit, self.on_accent)];
        let show = {
            let (button, sign) = (button.clone(), sign.clone());
            move |ui: &mut Ui, on: bool, moves: bool| {
                let (Some(button), Some(sign)) = (button.get(), sign.get()) else { return };
                let ([fill, hover, held], ink) = looks[usize::from(on)];
                let from = looks[usize::from(!on)].0[0];
                ui.set_paint(button, |p| (p.bg, p.border_color) = (fill, Color::TRANSPARENT));
                ui.set_hover(button, |r| r.bg = Some(hover));
                ui.set_active(button, |r| r.bg = Some(held));
                ui.set_text_color(sign, ink);
                if !moves {
                    // One on its way would end in the colours of the theme before.
                    ui.stop_animation(sign);
                    return ui.set_paint(sign, |p| p.transform.scale = 1.);
                }
                // Not a transition of the button, which would ease the ring of its focus too.
                let spring = Timing::spring(FILL * 2, 0.55);
                ui.animate(sign, spring, move |ui, sign, t| {
                    ui.set_paint(sign, |p| p.transform.scale = if t == 1. { 1. } else { 0.7 + 0.3 * t });
                    ui.set_bg(button, from.lerp(fill, t.clamp(0., 1.)));
                });
            }
        };
        let toggle = Toggle::new(self, value, show, on_change);
        let ([fill, hover, held], ink) = looks[usize::from(on)];
        self.pressable(fill, hover, held, Color::TRANSPARENT)
            .local(&toggle)
            .slot(&toggle.get().root)
            .slot(&button)
            .role(Role::CheckBox)
            .access_label(name)
            .access_value(AccessValue::Toggled(on))
            .flex_shrink_0()
            .size(ROUND)
            .rounded_full()
            .child(icon(picture).slot(&sign).size(ICON).text_color(ink))
            .on_click(move |ui, _| toggle.get().flip(ui))
    }
}
