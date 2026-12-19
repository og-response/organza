//! The system's glass behind the page: one AppKit view for each glass node,
//! under the Metal view, moved as the node moves.

use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSGlassEffectView, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectView, NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use organza::{Glass, GlassPanel};

/// A glass node's view, and the panel it shows.
struct Pane {
    panel: GlassPanel,
    view: Retained<NSView>,
}

/// The glass views of a window.
#[derive(Default)]
pub(crate) struct Panes(Vec<Pane>);

impl Panes {
    /// Makes, moves and drops views until there is one for each of `panels`,
    /// all under `page`, in that order from the back. A panel that did not change touches no view. `dark`
    /// is the look of a new one.
    pub(crate) fn sync(&mut self, page: &NSView, panels: &[GlassPanel], dark: bool) {
        self.0.retain(|pane| {
            let stays = panels.iter().any(|p| p.id == pane.panel.id && p.glass == pane.panel.glass);
            if !stays {
                pane.view.removeFromSuperview();
            }
            stays
        });
        let mut made = false;
        for panel in panels {
            match self.0.iter_mut().find(|pane| pane.panel.id == panel.id) {
                Some(pane) if pane.panel == *panel => {}
                Some(pane) => {
                    place(&pane.view, page, panel);
                    pane.panel = *panel;
                }
                None => {
                    let mtm = page.mtm();
                    let view = material(mtm, panel.glass, dark);
                    place(&view, page, panel);
                    made = true;
                    self.0.push(Pane { panel: *panel, view });
                }
            }
        }
        if !made {
            return;
        }
        // SAFETY: `page` is in its superview, which is where the glass goes.
        let Some(parent) = (unsafe { page.superview() }) else { return };
        // Each goes right under the page, over the one before it.
        for panel in panels {
            if let Some(pane) = self.0.iter().find(|pane| pane.panel.id == panel.id) {
                parent.addSubview_positioned_relativeTo(&pane.view, NSWindowOrderingMode::Below, Some(page));
            }
        }
    }
}

/// Whether the system has Liquid Glass: macOS 26 and newer.
fn has_liquid_glass() -> bool {
    AnyClass::get(c"NSGlassEffectView").is_some()
}

/// A new view of the material, with no place yet.
fn material(mtm: MainThreadMarker, glass: Glass, dark: bool) -> Retained<NSView> {
    let view: Retained<NSView> = if glass == Glass::Panel && has_liquid_glass() {
        Retained::into_super(NSGlassEffectView::new(mtm))
    } else {
        let view = NSVisualEffectView::new(mtm);
        view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        view.setMaterial(match glass {
            Glass::Panel => NSVisualEffectMaterial::Sidebar,
            Glass::Window => NSVisualEffectMaterial::UnderWindowBackground,
        });
        view.setWantsLayer(true);
        Retained::into_super(view)
    };
    // SAFETY: both names are constants of AppKit.
    let name = unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
    view.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    view
}

/// Puts `view` where `panel` is drawn in `page`, with its corners.
fn place(view: &NSView, page: &NSView, panel: &GlassPanel) {
    let r = panel.rect;
    let rect = NSRect::new(NSPoint::new(r.x.into(), r.y.into()), NSSize::new(r.w.max(0.).into(), r.h.max(0.).into()));
    // SAFETY: `page` is in its superview.
    let parent = unsafe { page.superview() };
    view.setFrame(page.convertRect_toView(rect, parent.as_deref()));
    let c = panel.radius;
    let radius = f64::from(c.tl.max(c.tr).max(c.br).max(c.bl));
    if has_liquid_glass()
        && let Some(glass) = view.downcast_ref::<NSGlassEffectView>()
    {
        glass.setCornerRadius(radius);
    } else if let Some(layer) = view.layer() {
        layer.setCornerRadius(radius);
        layer.setMasksToBounds(true);
    }
}
