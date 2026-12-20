//! The shadows of a node: the values, the list a paint holds and how
//! a list moves to another one.

use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use crate::color::Color;
use crate::el::finite_or;
use crate::geom::Point;
use crate::tree::mix;

/// A soft shadow, as CSS `box-shadow`: the box moved by `offset` and grown by
/// `spread` on every side, blurred by `blur`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Shadow {
    /// The colour of the shadow.
    pub color: Color,
    /// How far the shadow moves, in logical pixels.
    pub offset: Point,
    /// The blur radius, in logical pixels.
    pub blur: f32,
    /// How far the shadow grows on each side, in logical pixels. A negative value shrinks it.
    pub spread: f32,
}

impl Shadow {
    /// A shadow, with the numbers in the order of CSS.
    pub const fn new(color: Color, offset: Point, blur: f32, spread: f32) -> Shadow {
        Shadow { color, offset, blur, spread }
    }

    fn lerp(self, to: Shadow, t: f32) -> Shadow {
        Shadow {
            color: self.color.lerp(to.color, t),
            offset: Point { x: mix(self.offset.x, to.offset.x, t), y: mix(self.offset.y, to.offset.y, t) },
            blur: mix(self.blur, to.blur, t),
            spread: mix(self.spread, to.spread, t),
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
pub struct Shadows(Option<Rc<Vec<Shadow>>>);

impl Deref for Shadows {
    type Target = [Shadow];
    fn deref(&self) -> &[Shadow] {
        self.0.as_ref().map_or(&[], |list| list)
    }
}

impl DerefMut for Shadows {
    fn deref_mut(&mut self) -> &mut [Shadow] {
        self.0.as_mut().map_or(&mut [], |list| Rc::<Vec<Shadow>>::make_mut(list).as_mut_slice())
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
        Shadows((!list.is_empty()).then(|| Rc::new(list)))
    }
}

impl Shadows {
    /// The shadow number `k`, or one that shows nothing.
    pub(crate) fn at(&self, k: usize) -> Shadow {
        self.get(k).copied().unwrap_or_default()
    }

    /// How many instances a node keeps for the list: one for each place, up to the last visible shadow.
    pub(crate) fn slots(&self) -> usize {
        self.iter().rposition(|s| s.color.is_visible()).map_or(0, |last| last + 1)
    }

    /// The list a fraction `t` of the way to `to`. Each shadow moves to the one
    /// at its place. A shadow with no partner fades from or to a transparent one.
    pub(crate) fn lerp(&self, to: &Shadows, t: f32) -> Shadows {
        if self.is_empty() && to.is_empty() {
            return Shadows::default();
        }
        let pair = |k| {
            let (a, b) = (self.get(k).copied(), to.get(k).copied());
            let a_or = a.or(b.map(Shadow::clear)).unwrap_or_default();
            a_or.lerp(b.unwrap_or(a_or.clear()), t)
        };
        (0..self.len().max(to.len())).map(pair).collect::<Vec<_>>().into()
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
