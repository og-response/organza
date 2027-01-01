//! Dialogs: modal panels over a dimmed backdrop.

use std::time::Duration;

use organza::style::LengthPercentageAuto;
use organza::{Color, Curve, El, Handler, NodeId, Overlay, Role, Timing, Ui, div, point};

use crate::Theme;
use crate::outline::focus_first;
use crate::scroll_area::TRACK;

/// The space between the content and the panel's edges, the scroll track included.
const PADDING: f32 = 24.;
/// The panel's corner radius, which the scroll thumb stays clear of.
const RADIUS: f32 = 12.;
/// How long a dialog takes to come, and how large it is at the start of that.
const COME: Timing = Timing::Ease { duration: Duration::from_millis(200), curve: Curve::Out };
const FROM: f32 = 0.97;

impl Theme {
    /// Opens a modal dialog that holds `content` in a centred panel of at most
    /// 480 px over a dimmed backdrop. The panel keeps 24 px from each window
    /// edge. Its content keeps 24 px from the panel's edges, beside the scroll
    /// thumb, and scrolls when it is taller than the panel. The wheel scrolls
    /// it from anywhere over the panel, the thumb's track and the strips above
    /// and below the content included. The track keeps 12 px from the panel's
    /// top and bottom edges.
    /// The first focusable widget gets the focus. It shows that when the dialog
    /// was opened with a key, and not after a click. A press on the backdrop or
    /// Escape closes the dialog; a press in the panel does not. It comes softly
    /// after a click, and at once when a key opened it.
    /// Returns the backdrop, which `Ui::close_overlay` closes from code.
    pub fn open_dialog(&self, ui: &mut Ui, content: El) -> NodeId {
        let id = self.open_panel(ui, self.dialog_panel(content), true);
        focus_first(ui, id);
        id
    }

    /// The panel of a dialog with `content`, which scrolls when it is too high.
    pub(crate) fn dialog_panel(&self, content: El) -> El {
        let radius = if self.has_borders { RADIUS } else { self.card_radius() };
        div()
            .role(Role::Dialog)
            .flex_col()
            .min_w_0()
            .max_w(480.)
            .style(|s| s.max_size.height = LengthPercentageAuto::Percent(1.))
            .rounded(radius)
            .bg(self.surface)
            .shadow(Color::BLACK.opacity(0.3), point(0., 8.), 24., 0.)
            .on_click(|_, _| {})
            .child(self.scroll_area(inset(content, radius)).py(radius).min_h_0())
    }

    /// Opens `panel` over a dimmed page, and returns the backdrop. Escape
    /// closes it, and so does a press on the backdrop when `beside` is true.
    pub(crate) fn open_panel(&self, ui: &mut Ui, panel: El, beside: bool) -> NodeId {
        // Who works with the keys does not wait for what they open.
        let is_soft = !ui.used_keyboard();
        let panel = panel.when(is_soft, |panel| panel.transition(COME).enter_from(|p| p.transform.scale = FROM));
        let backdrop = div()
            .when(is_soft, |backdrop| backdrop.transition(COME).enter_from(|p| p.opacity = 0.))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(24.)
            .bg(Color::BLACK.opacity(0.4))
            .when(beside, |backdrop| backdrop.on_click(|ui, id| ui.close_overlay(id)))
            .child(panel);
        let on_dismiss: Handler = Box::new(|ui: &mut Ui, id: NodeId| ui.close_overlay(id));
        ui.open_overlay(backdrop, Overlay { modal: true, on_dismiss: Some(on_dismiss), ..Default::default() })
    }
}

/// Pads `content` so it keeps [`PADDING`] from the panel's edges. The top and
/// bottom share is taken by the scroll area's row, and the track by the area.
fn inset(content: El, radius: f32) -> El {
    div().py((PADDING - radius).max(0.)).pl(PADDING).pr(PADDING - TRACK).child(content)
}

#[cfg(test)]
mod tests {
    use organza::{Ui, point, size};

    use crate::Theme;
    use crate::test_support::*;

    fn open(ui: &mut Ui) -> organza::NodeId {
        let content = organza::div().w(200.).h(100.);
        Theme::light().open_dialog(ui, content)
    }

    fn page() -> Ui {
        ui_with(organza::div().size_full())
    }

    #[test]
    fn a_dialog_is_modal_and_its_panel_is_centred_and_at_most_480_wide() {
        let mut ui = page();
        let backdrop = open(&mut ui);
        ui.prepare();
        assert_eq!(ui.overlays().last(), Some(&backdrop));
        assert_eq!(ui.hit_test(point(5., 5.)), Some(backdrop), "the backdrop covers the page");
        let panel = child(&ui, backdrop, 0);
        let b = ui.bounds(panel).unwrap();
        assert!((b.x + b.w / 2. - 200.).abs() < 1., "centred across: {b:?}");
        assert!((b.y + b.h / 2. - 150.).abs() < 1., "centred down: {b:?}");
        assert!(b.w <= 480.);
    }

    #[test]
    fn a_press_on_the_backdrop_closes_the_dialog_and_a_press_in_the_panel_does_not() {
        let mut ui = page();
        let backdrop = open(&mut ui);
        ui.prepare();
        let panel = child(&ui, backdrop, 0);
        let t = panel;
        click_on(&mut ui, t);
        assert!(ui.is_live(backdrop), "a press in the panel keeps it open");
        click(&mut ui, point(5., 5.));
        assert!(!ui.is_live(backdrop));
    }

    /// The panel of `backdrop`, its first child.
    fn panel_of(ui: &Ui, backdrop: organza::NodeId) -> organza::Rect {
        ui.bounds(child(ui, backdrop, 0)).expect("laid out")
    }

    /// Whether `b` keeps 24 px from each edge of a window of `w` by `h`.
    fn keeps_margin(b: organza::Rect, w: f32, h: f32) -> bool {
        b.x >= 24. - 0.01 && b.y >= 24. - 0.01 && b.x + b.w <= w - 24. + 0.01 && b.y + b.h <= h - 24. + 0.01
    }

    #[test]
    fn the_panel_keeps_24_px_from_every_window_edge_even_when_the_content_is_too_big() {
        let mut ui = page();
        let backdrop = Theme::light().open_dialog(&mut ui, organza::div().w(900.).h(900.));
        ui.prepare();
        assert!(keeps_margin(panel_of(&ui, backdrop), 400., 300.), "{:?}", panel_of(&ui, backdrop));
    }

    #[test]
    fn the_panel_keeps_the_margin_after_the_window_is_resized_while_it_is_open() {
        let mut ui = page();
        let backdrop = Theme::light().open_dialog(&mut ui, organza::div().w(300.).h(200.));
        ui.prepare();
        ui.set_viewport(size(160., 120.), 1.);
        ui.prepare();
        assert!(keeps_margin(panel_of(&ui, backdrop), 160., 120.), "{:?}", panel_of(&ui, backdrop));
    }

    /// The first node under `id` that scrolls its content.
    fn scroller(ui: &Ui, id: organza::NodeId) -> Option<organza::NodeId> {
        if ui.scroll_metrics(id).is_some_and(|m| m.content.h > m.view.h) {
            return Some(id);
        }
        ui.children(id).into_iter().find_map(|c| scroller(ui, c))
    }

    /// The content of the dialog `backdrop`: inside its scroll area's viewport, under the padding.
    fn dialog_content(ui: &Ui, backdrop: organza::NodeId) -> organza::NodeId {
        let viewport = child(ui, child(ui, child(ui, backdrop, 0), 0), 0);
        child(ui, child(ui, viewport, 0), 0)
    }

    #[test]
    fn content_taller_than_the_panel_scrolls_with_the_wheel_and_shows_a_thumb() {
        let mut ui = page();
        let backdrop = Theme::light().open_dialog(&mut ui, organza::div().w(200.).h(800.));
        ui.prepare();
        let viewport = scroller(&ui, backdrop).expect("the content scrolls");
        let track = child(&ui, ui.parent(viewport).expect("in the scroll area"), 1);
        assert_eq!(
            ui.style(child(&ui, track, 0)).map(|s| s.display),
            Some(organza::style::Display::Block),
            "the thumb shows"
        );
        let p = centre(&ui, viewport);
        ui.dispatch(organza::Event::Scroll { pos: p, delta: point(0., 50.) });
        ui.prepare();
        assert_eq!(ui.scroll_y(viewport), Some(50.));
    }

    #[test]
    fn tab_scrolls_the_focused_widget_of_a_tall_dialog_into_view() {
        let mut ui = page();
        let theme = Theme::light();
        let rows: Vec<organza::El> = (0..30).map(|i| theme.button(&format!("Row {i}")).h(40.)).collect();
        let backdrop = theme.open_dialog(&mut ui, organza::div().flex_col().gap(8.).children(rows));
        ui.prepare();
        let content = dialog_content(&ui, backdrop);
        let last = *ui.children(content).last().expect("rows");
        for _ in 0..29 {
            tab(&mut ui);
        }
        assert_eq!(ui.focused(), Some(last));
        let (b, p) = (ui.bounds(last).expect("laid out"), panel_of(&ui, backdrop));
        assert!(b.y >= p.y && b.y + b.h <= p.y + p.h, "the last row is in the panel: {b:?} in {p:?}");
    }

    #[test]
    fn the_content_keeps_24_px_from_each_panel_edge_with_the_scroll_track_beside_it() {
        let mut ui = page();
        let backdrop = Theme::light().open_dialog(&mut ui, organza::div().w(200.).h(100.));
        ui.prepare();
        let (panel, content) = (panel_of(&ui, backdrop), ui.bounds(dialog_content(&ui, backdrop)).expect("laid out"));
        assert_eq!(content.x - panel.x, 24.);
        assert_eq!(panel.x + panel.w - (content.x + content.w), 24.);
        assert_eq!(content.y - panel.y, 24.);
        assert_eq!(panel.y + panel.h - (content.y + content.h), 24.);
    }

    #[test]
    fn the_scroll_thumb_stays_clear_of_the_panels_rounded_corners() {
        let mut ui = page();
        let backdrop = Theme::light().open_dialog(&mut ui, organza::div().w(200.).h(800.));
        ui.prepare();
        let panel = panel_of(&ui, backdrop);
        let scroll_area = child(&ui, child(&ui, backdrop, 0), 0);
        let track = ui.bounds(child(&ui, scroll_area, 1)).expect("laid out");
        assert_eq!((track.y - panel.y, panel.y + panel.h - (track.y + track.h)), (12., 12.));
    }

    #[test]
    fn the_wheel_scrolls_over_the_padding_too() {
        let mut ui = page();
        let backdrop = Theme::light().open_dialog(&mut ui, organza::div().w(200.).h(800.));
        ui.prepare();
        let viewport = scroller(&ui, backdrop).expect("the content scrolls");
        let b = ui.bounds(viewport).expect("laid out");
        ui.dispatch(organza::Event::Scroll { pos: point(b.x + 3., b.y + 3.), delta: point(0., 50.) });
        ui.prepare();
        assert_eq!(ui.scroll_y(viewport), Some(50.));
    }

    #[test]
    fn opening_a_dialog_focuses_its_first_focusable_widget_without_the_focus_look() {
        let mut ui = page();
        let theme = Theme::light();
        let content = organza::div()
            .flex_col()
            .child(organza::text("Delete?"))
            .child(theme.button("Cancel"))
            .child(theme.button("OK"));
        let backdrop = theme.open_dialog(&mut ui, content);
        ui.prepare();
        let cancel = ui.children(dialog_content(&ui, backdrop))[1];
        assert_eq!(ui.focused(), Some(cancel));
        assert!(!border_is(&ui, cancel, theme.focus), "no focus look from code");
    }

    #[test]
    fn a_press_in_the_panel_padding_does_not_close_the_dialog() {
        let mut ui = page();
        let backdrop = open(&mut ui);
        ui.prepare();
        let p = panel_of(&ui, backdrop);
        click(&mut ui, point(p.x + 3., p.y + 3.));
        assert!(ui.is_live(backdrop), "a press in the padding keeps it open");
    }

    #[test]
    fn escape_closes_the_dialog_and_close_overlay_closes_it_from_code() {
        let mut ui = page();
        let backdrop = open(&mut ui);
        ui.prepare();
        assert!(key(&mut ui, "escape"));
        assert!(!ui.is_live(backdrop));
        let backdrop = open(&mut ui);
        ui.close_overlay(backdrop);
        assert!(!ui.is_live(backdrop));
    }

    #[test]
    fn the_wheel_over_the_strips_and_the_track_of_a_tall_dialog_scrolls_it() {
        let mut ui = page();
        let backdrop = Theme::light().open_dialog(&mut ui, organza::div().w(200.).h(800.));
        ui.prepare();
        let viewport = scroller(&ui, backdrop).expect("the content scrolls");
        let p = panel_of(&ui, backdrop);
        let track = ui.bounds(child(&ui, ui.parent(viewport).expect("in the scroll area"), 1)).expect("laid out");
        ui.dispatch(organza::Event::Scroll { pos: point(p.x + 100., p.y + 5.), delta: point(0., 50.) });
        ui.prepare();
        assert_eq!(ui.scroll_y(viewport), Some(50.), "the top strip");
        ui.dispatch(organza::Event::Scroll { pos: point(p.x + 100., p.y + p.h - 5.), delta: point(0., 20.) });
        ui.prepare();
        assert_eq!(ui.scroll_y(viewport), Some(70.), "the bottom strip");
        ui.dispatch(organza::Event::Scroll { pos: point(track.x + 1., track.y + 2.), delta: point(0., 10.) });
        ui.prepare();
        assert_eq!(ui.scroll_y(viewport), Some(80.), "the track");
    }

    #[test]
    fn a_dialog_that_a_key_opened_shows_the_focus_and_one_that_a_press_opened_does_not() {
        let theme = Theme::light();
        let inner = theme.clone();
        let mut ui = ui_with(theme.button("Open").on_click(move |ui, _| {
            let row = organza::div().flex_row().child(inner.button("Cancel")).child(inner.primary_button("Delete"));
            inner.open_dialog(ui, row);
        }));
        let opener = widget(&ui);
        let shows = |ui: &Ui| {
            let first = child(ui, dialog_content(ui, ui.overlays()[0]), 0);
            assert_eq!(ui.focused(), Some(first));
            focus_drawn(ui, theme.focus)
        };
        click_on(&mut ui, opener);
        assert!(!shows(&ui));
        key(&mut ui, "escape");
        key(&mut ui, "enter");
        assert!(shows(&ui), "though the press left the focus of the opener without its look");
        key(&mut ui, "escape");
        tab(&mut ui);
        key(&mut ui, "space");
        assert!(shows(&ui));
    }

    #[test]
    fn a_tall_dialog_opens_at_its_top_whatever_opened_it() {
        for by_key in [false, true] {
            let mut ui = page();
            let theme = Theme::light();
            if by_key {
                key(&mut ui, "f1");
            }
            let content =
                organza::div().flex_col().child(organza::div().h(900.).flex_shrink_0()).child(theme.button("OK"));
            let backdrop = theme.open_dialog(&mut ui, content);
            ui.prepare();
            let viewport = scroller(&ui, backdrop).expect("the content scrolls");
            assert_eq!((ui.scroll_y(viewport), ui.used_keyboard()), (Some(0.), by_key));
            assert!(ui.focused().is_some());
        }
    }

    #[test]
    fn a_dialog_comes_softly_after_a_click_and_at_once_after_a_key() {
        let theme = Theme::light();
        let page =
            theme.button("Open").on_click(move |ui, _| _ = Theme::light().open_dialog(ui, organza::div().h(50.)));
        let mut ui = ui_with(page);
        let button = widget(&ui);
        click_on(&mut ui, button);
        assert!(ui.wants_frame());
        key(&mut ui, "escape");
        ui.focus(button);
        key(&mut ui, "enter");
        assert_eq!((ui.overlays().len(), ui.wants_frame()), (1, false));
    }
}
