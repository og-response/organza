//! The shadows of a node: the values, the list a paint holds, how a list
//! moves to another one, and what an inset shadow is drawn with.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use crate::color::Color;
use crate::el::finite_or;
use crate::geom::{Corners, Point, Rect};
use crate::scene::{Instance, KIND_INSET_SHADOW};
use crate::tree::mix;

/// A shadow, as CSS `box-shadow`. An outer one is the box moved by `offset`
/// and grown by `spread` on every side, blurred by `blur`, under the box. An
/// inset one lies on the fill, inside the border: it darkens what is outside
/// the padding box moved by `offset` and shrunk by `spread`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Shadow {
    /// The colour of the shadow.
    pub color: Color,
    /// How far the shadow moves, in logical pixels.
    pub offset: Point,
    /// The blur radius, in logical pixels.
    pub blur: f32,
    /// How far the shadow grows on each side, in logical pixels: outwards, or
    /// inwards for an inset shadow. A negative value shrinks it.
    pub spread: f32,
    /// Whether the shadow is inside the box, as CSS `inset`.
    pub inset: bool,
}

impl Shadow {
    /// An outer shadow, with the numbers in the order of CSS.
    pub const fn new(color: Color, offset: Point, blur: f32, spread: f32) -> Shadow {
        Shadow { color, offset, blur, spread, inset: false }
    }

    /// The same shadow inside the box, as CSS `inset`. Without blur its edges
    /// are sharp at every display scale: its offset and its spread cover whole
    /// device pixels, rounded down but at least one, as CSS does for a border.
    pub const fn inset(mut self) -> Shadow {
        self.inset = true;
        self
    }

    fn lerp(self, to: Shadow, t: f32) -> Shadow {
        Shadow {
            color: self.color.lerp(to.color, t),
            offset: Point { x: mix(self.offset.x, to.offset.x, t), y: mix(self.offset.y, to.offset.y, t) },
            blur: mix(self.blur, to.blur, t),
            spread: mix(self.spread, to.spread, t),
            inset: to.inset,
        }
    }

    fn clear(self) -> Shadow {
        Shadow { color: Color::TRANSPARENT, ..self }
    }
}

/// The shadows of a node, in the order of CSS: the first is on top. It is
/// made from one [`Shadow`], an array or a `Vec`, and reads and writes as a
/// slice. It is one pointer: an empty list takes no memory of its own, and a
/// clone shares it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shadows(Option<Arc<Vec<Shadow>>>);

impl Shadows {
    pub(crate) const NONE: Self = Self(None);
}

impl Deref for Shadows {
    type Target = [Shadow];
    fn deref(&self) -> &[Shadow] {
        self.0.as_ref().map_or(&[], |list| list)
    }
}

impl DerefMut for Shadows {
    fn deref_mut(&mut self) -> &mut [Shadow] {
        self.0.as_mut().map_or(&mut [], |list| Arc::<Vec<Shadow>>::make_mut(list).as_mut_slice())
    }
}

impl From<Shadow> for Shadows {
    fn from(shadow: Shadow) -> Shadows {
        [shadow].into()
    }
}

impl<const N: usize> From<[Shadow; N]> for Shadows {
    fn from(list: [Shadow; N]) -> Shadows {
        Vec::from(list).into()
    }
}

impl From<Vec<Shadow>> for Shadows {
    fn from(list: Vec<Shadow>) -> Shadows {
        Shadows((!list.is_empty()).then(|| Arc::new(list)))
    }
}

/// How many instances a node keeps for its shadows: one for each place in the
/// lists of its states, up to the last visible shadow of each kind.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Slots {
    pub outer: usize,
    pub inset: usize,
}

impl Slots {
    pub fn max(self, other: Slots) -> Slots {
        Slots { outer: self.outer.max(other.outer), inset: self.inset.max(other.inset) }
    }
}

impl Shadows {
    /// The shadows of one kind, the first on top.
    fn of(&self, inset: bool) -> impl Iterator<Item = Shadow> + '_ {
        self.iter().copied().filter(move |s| s.inset == inset)
    }

    /// The shadow number `k` of its kind, or one that shows nothing.
    pub(crate) fn at(&self, inset: bool, k: usize) -> Shadow {
        self.of(inset).nth(k).unwrap_or(Shadow { inset, ..Shadow::default() })
    }

    pub(crate) fn slots(&self) -> Slots {
        let mut slots = Slots::default();
        let (mut outer, mut inset) = (0, 0);
        for s in self.iter() {
            let (seen, last) = if s.inset { (&mut inset, &mut slots.inset) } else { (&mut outer, &mut slots.outer) };
            *seen += 1;
            if s.color.is_visible() {
                *last = *seen;
            }
        }
        slots
    }

    /// The list a fraction `t` of the way to `to`. The first outer shadow
    /// moves to the first outer one, the second to the second, and inset ones
    /// the same among themselves: the two kinds are never drawn between each
    /// other. A shadow with no partner fades from or to a transparent one.
    pub(crate) fn lerp(&self, to: &Shadows, t: f32) -> Shadows {
        if self.is_empty() && to.is_empty() {
            return Shadows::default();
        }
        let mut list = Vec::with_capacity(self.len().max(to.len()));
        let mut paired = Slots::default();
        for &b in to.iter() {
            let k = if b.inset { &mut paired.inset } else { &mut paired.outer };
            let a = self.of(b.inset).nth(*k).unwrap_or(b.clear());
            *k += 1;
            list.push(a.lerp(b, t));
        }
        let left = self.of(false).skip(paired.outer).chain(self.of(true).skip(paired.inset));
        list.extend(left.map(|a| a.lerp(a.clear(), t)));
        list.into()
    }

    /// A number that is not finite when one in the list is not.
    pub(crate) fn sum(&self) -> f32 {
        self.iter().map(|s| s.offset.x + s.offset.y + s.blur + s.spread).sum()
    }

    /// Replaces every number that is not finite by 0.
    pub(crate) fn repair(&mut self) {
        for s in self.iter_mut() {
            for v in [&mut s.offset.x, &mut s.offset.y, &mut s.blur, &mut s.spread] {
                *v = finite_or(*v, 0.);
            }
        }
    }
}

/// A length past this many device pixels is not snapped: an `f32` has no finer step to snap.
const LARGEST_SNAPPED: f32 = 8_388_608.;

/// `v` logical pixels as whole device pixels, rounded towards 0 but at least
/// one when `v` is not 0: how CSS snaps the width of a border. The margin
/// keeps a product such as 10 x 1.1 from losing a pixel to rounding.
pub(crate) fn snap_width(v: f32, scale: f32) -> f32 {
    let device = v.abs() * scale;
    if device == 0. || device > LARGEST_SNAPPED {
        return v;
    }
    (device + 1e-3).floor().max(1.).copysign(v) / scale
}

/// The instance of the inset shadow `sh` on the padding box `rect` with the
/// corner `radii`, on a page drawn at `scale`.
pub(crate) fn inset_instance(
    rect: Rect,
    radii: Corners,
    sh: Shadow,
    clip: [f32; 4],
    alpha: f32,
    scale: f32,
) -> Instance {
    let snap = |v: f32| if sh.blur > 0. { v } else { snap_width(v, scale) };
    let half = rect.w.min(rect.h) * 0.5;
    let radii = [radii.tl, radii.tr, radii.br, radii.bl].map(|r| r.clamp(0., half));
    let largest = radii.into_iter().fold(0f32, f32::max);
    // Equal corners and square ones are exact: the shares are 1 and 0.
    let shares = radii.map(|r| if largest > 0. { (r / largest * 255.).round() as u8 } else { 0 });
    Instance {
        rect: [rect.x, rect.y, rect.w, rect.h],
        data: [snap(sh.offset.x), snap(sh.offset.y), snap(sh.spread), sh.blur.max(0.)],
        clip,
        color: sh.color.opacity(alpha).pack_premul(),
        border_color: u32::from_le_bytes(shares),
        border: largest,
        kind: KIND_INSET_SHADOW,
    }
}
