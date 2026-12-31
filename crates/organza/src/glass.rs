//! Panels of the system's own glass: which nodes are one, and where they are.
//! The platform puts its material behind the page at these places.

use crate::color::Color;
use crate::el::El;
use crate::geom::{Corners, Rect};
use crate::shadow::Shadows;
use crate::tree::{NodeId, Paint, Ui};

/// The material of a glass node. See [`El::glass`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glass {
    /// A panel in the window, such as a sidebar or a toolbar: Liquid Glass on
    /// macOS 26 and newer, the sidebar material on an older one.
    Panel,
    /// The window's own back: what is behind the window shows through, blurred.
    Window,
}

/// Where a glass node is drawn. The platform's material goes there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassPanel {
    /// The node.
    pub id: NodeId,
    /// Its material.
    pub glass: Glass,
    /// Its box in the window, in logical pixels.
    pub rect: Rect,
    /// Its corner radii, in logical pixels.
    pub radius: Corners,
}

impl El {
    /// Puts the system's glass behind the node. The page is drawn over it, so
    /// nothing under the node may paint a background there: leave the page's
    /// own background to [`crate::WindowOptions::clear`]. The background,
    /// gradient, shadow and [`El::backdrop_blur`] of the node itself are for the platforms with no
    /// glass, and are not drawn where the system has it.
    ///
    /// On Windows the material lies behind the whole window as soon as one node has
    /// glass: what no node covers shows it too. On macOS each glass node is one view of the system,
    /// so use it for the few large panels of a window and not for rows or
    /// buttons. It is not cut by the scroll containers around it.
    pub fn glass(mut self, glass: Glass) -> Self {
        self.0.handlers.get_or_insert_default().glass = Some(glass);
        self
    }
}

impl Ui {
    /// Tells the page whether the platform puts glass behind it. A window
    /// that does calls this once, before the first frame.
    pub fn set_native_glass(&mut self, native: bool) {
        if self.native_glass != native {
            self.native_glass = native;
            self.mark_all_for_encode();
            self.request_frame();
        }
    }

    /// Whether the system puts glass behind this page: on macOS, and on Windows 11 from version 22H2 on.
    /// A page can look another way without it, or not offer it. See [`El::glass`].
    pub fn has_glass(&self) -> bool {
        self.native_glass
    }

    /// Makes the glass dark or light, to go with a page that has its own look. Without it the brightness
    /// of [`crate::WindowOptions::clear`] says which. Call it again when the page changes its look.
    ///
    /// A page that has no glass in its first frame, and may get it later, calls this before that frame: a window
    /// of Windows has to be made ready for glass, and shows [`crate::WindowOptions::clear`] in its place otherwise.
    pub fn set_dark_glass(&mut self, dark: bool) {
        if self.dark_glass.replace(dark) != Some(dark) && self.native_glass {
            self.request_frame();
        }
    }

    /// What [`Ui::set_dark_glass`] was told last. The platform asks before it shows a frame.
    pub fn dark_glass(&self) -> Option<bool> {
        self.dark_glass
    }

    /// The glass nodes that are shown, from the back to the front: the window's
    /// back first, and a panel before the ones inside it. Empty when the
    /// platform has no glass.
    pub fn glass_panels(&self) -> Vec<GlassPanel> {
        if !self.native_glass {
            return Vec::new();
        }
        let mut panels: Vec<_> = self.glass_nodes.iter().filter_map(|&id| self.glass_panel(id)).collect();
        panels.sort_by_key(|p| (p.glass != Glass::Window, self.depth_of(p.id.idx)));
        panels
    }

    fn glass_panel(&self, id: NodeId) -> Option<GlassPanel> {
        let n = self.resolve(id)?;
        let glass = self.glass_of(n)?;
        let rect = self.drawn_bounds(id).filter(|r| !r.is_empty())?;
        self.is_shown(n).then(|| GlassPanel { id, glass, rect, radius: self.nodes[n as usize].paint.radius })
    }

    pub(crate) fn glass_of(&self, n: u32) -> Option<Glass> {
        self.nodes[n as usize].rare.handlers.as_ref().and_then(|h| h.glass)
    }
}

/// `paint` without what the glass takes the place of.
pub(crate) fn over_glass(paint: &Paint) -> Paint {
    Paint { bg: Color::TRANSPARENT, gradient: None, shadows: Shadows::default(), backdrop_blur: 0., ..paint.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::FakeText;
    use crate::{Slot, div, rgb, size};

    fn page(slot: &Slot) -> Ui {
        let panel = div().slot(slot).w(120.).h(80.).rounded(12.).bg(rgb(0xff0000)).glass(Glass::Panel);
        let mut ui =
            Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., div().size_full().p(10.).child(panel));
        ui.prepare();
        ui
    }

    fn fills(ui: &Ui) -> usize {
        (0..ui.layer_slots() as u32).flat_map(|l| ui.layer_instances(l).0).filter(|i| i.color != 0).count()
    }

    #[test]
    fn without_system_glass_the_node_draws_its_own_background() {
        let ui = page(&Slot::default());
        assert_eq!(fills(&ui), 1);
        assert!(ui.glass_panels().is_empty());
    }

    #[test]
    fn with_system_glass_the_panel_is_reported_and_its_background_is_not_drawn() {
        let slot = Slot::default();
        let mut ui = page(&slot);
        ui.set_native_glass(true);
        ui.prepare();
        assert_eq!(fills(&ui), 0);
        let id = slot.get().unwrap();
        let panels = ui.glass_panels();
        assert_eq!(panels.len(), 1);
        assert_eq!((panels[0].id, panels[0].glass), (id, Glass::Panel));
        assert_eq!(panels[0].rect, Rect::new(10., 10., 120., 80.));
        assert_eq!(panels[0].radius.tl, 12.);
    }

    #[test]
    fn a_page_says_how_its_glass_looks_and_is_drawn_again_when_that_changes() {
        let mut ui = page(&Slot::default());
        assert_eq!((ui.has_glass(), ui.dark_glass()), (false, None));
        ui.set_native_glass(true);
        for (dark, again) in [(true, true), (true, false), (false, true)] {
            ui.prepare();
            ui.set_dark_glass(dark);
            assert_eq!((ui.has_glass(), ui.dark_glass()), (true, Some(dark)));
            assert_eq!(ui.wants_frame(), again);
        }
    }

    #[test]
    fn panels_come_from_the_back_to_the_front() {
        let [inner, outer, back] = [Slot::default(), Slot::default(), Slot::default()];
        let nested =
            div().slot(&outer).p(8.).glass(Glass::Panel).child(div().slot(&inner).size(20.).glass(Glass::Panel));
        let page = div().size_full().child(nested).child(div().slot(&back).size(50.).glass(Glass::Window));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., page);
        ui.set_native_glass(true);
        ui.prepare();
        let order: Vec<_> = ui.glass_panels().iter().map(|p| p.id).collect();
        assert_eq!(order, [&back, &outer, &inner].map(|s| s.get().unwrap()));
    }

    #[test]
    fn a_hidden_or_removed_panel_is_not_reported() {
        let slot = Slot::default();
        let mut ui = page(&slot);
        ui.set_native_glass(true);
        let id = slot.get().unwrap();
        ui.set_style(id, |s| s.display = crate::style::Display::None);
        ui.prepare();
        assert!(ui.glass_panels().is_empty());
        ui.set_style(id, |s| s.display = crate::style::Display::Block);
        ui.prepare();
        assert_eq!(ui.glass_panels().len(), 1);
        ui.remove(id);
        assert!(ui.glass_panels().is_empty() && ui.glass_nodes.is_empty());
    }
}
