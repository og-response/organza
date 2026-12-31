//! The system's glass behind the page: one AppKit view for each glass node,
//! under the Metal view, moved as the node moves.

use organza::{Glass, GlassPanel};

use crate::sys::appkit::{
    self, NSAppearance, NSGlassEffectView, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSVisualEffectView, NSWindowOrderingMode,
};
use crate::sys::geometry::CGRect;
use crate::sys::{MainThreadMarker, Retained};

/// A glass node's view, and the panel it shows.
struct Pane {
    panel: GlassPanel,
    view: Retained<NSView>,
}

/// The glass views of a window.
#[derive(Default)]
pub(crate) struct Panes {
    panes: Vec<Pane>,
    /// The look of the views.
    dark: bool,
}

impl Panes {
    /// Makes, moves and drops views until there is one for each of `panels`,
    /// all under `page`, in that order from the back. A panel that did not change touches no view. `dark`
    /// is the look of all of them.
    pub(crate) fn sync(&mut self, mtm: MainThreadMarker, page: &NSView, panels: &[GlassPanel], dark: bool) {
        self.panes.retain(|pane| {
            let stays = panels.iter().any(|p| p.id == pane.panel.id && p.glass == pane.panel.glass);
            if !stays {
                pane.view.remove_from_superview();
            }
            stays
        });
        if std::mem::replace(&mut self.dark, dark) != dark {
            self.panes.iter().for_each(|pane| look(&pane.view, dark));
        }
        let mut made = false;
        for panel in panels {
            match self.panes.iter_mut().find(|pane| pane.panel.id == panel.id) {
                Some(pane) if pane.panel == *panel => {}
                Some(pane) => {
                    place(&pane.view, page, panel);
                    pane.panel = *panel;
                }
                None => {
                    let view = material(mtm, panel.glass, dark);
                    place(&view, page, panel);
                    made = true;
                    self.panes.push(Pane { panel: *panel, view });
                }
            }
        }
        if !made {
            return;
        }
        let Some(parent) = page.superview() else { return };
        // Each goes right under the page, over the one before it.
        for panel in panels {
            if let Some(pane) = self.panes.iter().find(|pane| pane.panel.id == panel.id) {
                parent.add_subview_at(&pane.view, NSWindowOrderingMode::Below, Some(page));
            }
        }
    }
}

/// A new view of the material, with no place yet.
fn material(mtm: MainThreadMarker, glass: Glass, dark: bool) -> Retained<NSView> {
    let view: Retained<NSView> = if glass == Glass::Panel && NSGlassEffectView::is_there() {
        Retained::from(&**NSGlassEffectView::new(mtm))
    } else {
        let view = NSVisualEffectView::new(mtm);
        view.set_blending_mode(NSVisualEffectBlendingMode::BehindWindow);
        view.set_material(match glass {
            Glass::Panel => NSVisualEffectMaterial::Sidebar,
            Glass::Window => NSVisualEffectMaterial::UnderWindowBackground,
        });
        view.set_wants_layer(true);
        Retained::from(&**view)
    };
    look(&view, dark);
    view
}

/// Makes the material dark or light.
fn look(view: &NSView, dark: bool) {
    let look = if dark { appkit::dark_look() } else { appkit::light_look() };
    view.set_appearance(NSAppearance::named(look).as_deref());
}

/// Puts `view` where `panel` is drawn in `page`, with its corners.
fn place(view: &NSView, page: &NSView, panel: &GlassPanel) {
    let r = panel.rect;
    let rect = CGRect::new(r.x.into(), r.y.into(), r.w.max(0.).into(), r.h.max(0.).into());
    view.set_frame(page.rect_to(rect, page.superview().as_deref()));
    let c = panel.radius;
    let radius = f64::from(c.tl.max(c.tr).max(c.br).max(c.bl));
    if NSGlassEffectView::is_there()
        && let Some(glass) = view.downcast_ref::<NSGlassEffectView>()
    {
        glass.set_corner_radius(radius);
    } else if let Some(layer) = view.layer() {
        layer.set_corner_radius(radius);
        layer.set_masks_to_bounds(true);
    }
}

#[cfg(test)]
mod tests {
    use organza::{Corners, Rect, Ui, div};

    use super::*;
    use crate::sys::runtime::ObjectType;

    #[test]
    fn each_panel_has_a_view_under_the_page_where_the_panel_is() {
        // SAFETY: the test makes views only to look at them, with no window and no event loop.
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let around = NSView::with_frame(mtm, CGRect::new(0., 0., 300., 200.));
        let page = NSView::with_frame(mtm, CGRect::new(0., 0., 300., 200.));
        around.add_subview(&page);
        let mut ui =
            Ui::new(Box::new(organza::text::FakeText::default()), organza::Size { w: 300., h: 200. }, 1., div());
        let ids = [Glass::Window, Glass::Panel]
            .map(|glass| ui.append(ui.root(), div().glass(glass)).expect("the root is there"));
        let panel =
            |i: usize, glass, rect, radius| GlassPanel { id: ids[i], glass, rect, radius: Corners::all(radius) };
        let back = panel(0, Glass::Window, Rect::new(0., 0., 300., 200.), 0.);
        let side = panel(1, Glass::Panel, Rect::new(10., 20., 80., 50.), 12.);

        let mut panes = Panes::default();
        panes.sync(mtm, &page, &[back, side], true);
        let [below, above] = &panes.panes[..] else { panic!("one view for each panel") };
        // The page counts from the bottom here: it is a plain view, not Organza's flipped one.
        assert_eq!(above.view.frame(), CGRect::new(10., 20., 80., 50.));
        assert!(below.view.downcast_ref::<NSVisualEffectView>().is_some());
        if NSGlassEffectView::is_there() {
            assert!(above.view.downcast_ref::<NSGlassEffectView>().is_some(), "a panel is Liquid Glass");
        }
        let order = |around: &NSView| around.subviews().iter().map(|view| Retained::as_ptr(&view)).collect::<Vec<_>>();
        let is = |view: &NSView| std::ptr::from_ref(view.as_object());
        assert_eq!(order(&around), [is(&below.view), is(&above.view), is(&page)], "the glass is under the page");

        let kept = is(&above.view);
        let moved = GlassPanel { rect: Rect::new(30., 20., 80., 50.), ..side };
        panes.sync(mtm, &page, &[moved], true);
        assert_eq!(order(&around), [kept, is(&page)], "the panel keeps its view, and the other one goes");
        assert_eq!(panes.panes[0].view.frame(), CGRect::new(30., 20., 80., 50.));
        let look = |view: &NSView| view.effective_appearance().name().to_string();
        assert!(look(&panes.panes[0].view).contains("Dark"));
        panes.sync(mtm, &page, &[moved], false);
        assert!(!look(&panes.panes[0].view).contains("Dark"), "the view that is there becomes light");
        panes.sync(mtm, &page, &[], true);
        assert_eq!(order(&around), [is(&page)]);
    }
}
