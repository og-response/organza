//! What nodes have in common. Most nodes of a page look like another one: the cells of a column, the texts of a list.
//! They hold one [`Shared`] style and one paint, which a [`Pool`] finds for a new node. What says nothing takes no
//! memory at all. A node that changes gets a value of its own, and changes that one in place from then on.

use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use crate::color::Color;
use crate::geom::Corners;
use crate::image::{Hole, ImageFill};
use crate::pose::Pose;
use crate::style::{
    AlignContent, AlignItems, Dimension, Display, LengthPercentage, LengthPercentageAuto, Position, Rect, Size, Style,
};
use crate::tree::{Gradient, Paint, Ring, Transform};

/// A value that several elements and nodes may hold. It is one pointer, and none for the value that an element begins
/// with. Reading is as for the value itself. Writing makes it the holder's own first.
pub(crate) struct Shared<T>(Option<Rc<T>>);

/// What a [`Shared`] can hold.
pub(crate) trait Look: Clone + PartialEq + 'static {
    /// The value that an element begins with.
    fn base() -> &'static Self;
    /// A number made of all the bits of the value.
    fn print(&self) -> u64;
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Look> Deref for Shared<T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        match &self.0 {
            Some(value) => value,
            None => T::base(),
        }
    }
}

impl<T: Look> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Rc::make_mut(self.0.get_or_insert_with(|| Rc::new(T::base().clone())))
    }
}

impl<T: Look> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        self.is(other) || **self == **other
    }
}

impl<T> Shared<T> {
    /// Changes the value for this holder alone. A value that nobody else holds is written over in place.
    pub fn set(&mut self, value: T) {
        match self.0.as_mut().and_then(Rc::get_mut) {
            Some(own) => *own = value,
            None => self.0 = Some(Rc::new(value)),
        }
    }

    /// Whether both are one value in memory.
    pub fn is(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}

/// How many values a pool finds again. A power of two.
const PLACES: usize = 64;

/// The values that were given to nodes last, to be found again for the next node with the same one. The print of a
/// value gives the pair of places it may be in, the one that came last in the first of them.
pub(crate) struct Pool<T>(Vec<[(u64, Shared<T>); 2]>);

impl<T> Default for Pool<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T: Look> Pool<T> {
    /// `value`, or the same one as a node before holds it.
    pub fn share(&mut self, value: Shared<T>) -> Shared<T> {
        if value.0.is_none() {
            return value;
        }
        if self.0.is_empty() {
            self.0.resize_with(PLACES / 2, Default::default);
        }
        let print = value.print();
        let pair = &mut self.0[print as usize % (PLACES / 2)];
        // The print is made of the bits, so that 0 and -0, which are equal, stay apart.
        if let Some((_, kept)) = pair.iter().find(|(p, kept)| *p == print && **kept == *value) {
            return kept.clone();
        }
        pair.swap(0, 1);
        pair[0] = (print, value.clone());
        value
    }

    /// Forgets the values. The nodes keep theirs.
    pub fn clear(&mut self) {
        self.0 = Vec::new();
    }

    /// How many values can be found again.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.iter().flatten().filter(|(_, value)| value.0.is_some()).count()
    }
}

/// Takes the words of a value into one number: a sum, so that no word waits for the one before.
#[derive(Default)]
struct Print {
    sum: u64,
    /// Another number for each word, so that it counts where a word stands.
    place: u64,
}

impl Print {
    /// The product is folded in half, so that each bit of the word reaches the low bits.
    #[inline(always)]
    fn word(&mut self, word: u64) {
        const STEP: u64 = 0x9e37_79b9_7f4a_7c15;
        self.place = self.place.wrapping_add(STEP);
        let product = u128::from(self.place ^ word) * u128::from(STEP);
        self.sum = self.sum.wrapping_add(product as u64 ^ (product >> 64) as u64);
    }

    #[inline(always)]
    fn floats(&mut self, a: f32, b: f32) {
        self.word(u64::from(a.to_bits()) << 32 | u64::from(b.to_bits()));
    }

    fn color(&mut self, c: Color) {
        self.floats(c.r, c.g);
        self.floats(c.b, c.a);
    }

    /// Two lengths. Their kinds go in only when one is not plain pixels, as most are.
    #[inline(always)]
    fn lengths(&mut self, a: (u64, f32), b: (u64, f32)) {
        self.floats(a.1, b.1);
        if a.0 | b.0 != 0 {
            self.word(a.0 << 8 | b.0);
        }
    }

    #[inline(always)]
    fn sides<T: Copy>(&mut self, r: &Rect<T>, kind: impl Fn(T) -> (u64, f32)) {
        self.lengths(kind(r.left), kind(r.right));
        self.lengths(kind(r.top), kind(r.bottom));
    }

    #[inline(always)]
    fn size<T: Copy>(&mut self, s: &Size<T>, kind: impl Fn(T) -> (u64, f32)) {
        self.lengths(kind(s.width), kind(s.height));
    }

    /// Up to eight small numbers in one word.
    #[inline(always)]
    fn bytes(&mut self, bytes: [u8; 8]) {
        self.word(u64::from_le_bytes(bytes));
    }
}

fn length(v: LengthPercentage) -> (u64, f32) {
    match v {
        LengthPercentage::Length(v) => (0, v),
        LengthPercentage::Percent(v) => (1, v),
    }
}

fn auto(v: LengthPercentageAuto) -> (u64, f32) {
    match v {
        LengthPercentageAuto::Length(v) => (0, v),
        LengthPercentageAuto::Percent(v) => (1, v),
        LengthPercentageAuto::Auto => (2, 0.),
    }
}

fn dimension(v: Dimension) -> (u64, f32) {
    match v {
        Dimension::Length(v) => (0, v),
        Dimension::Percent(v) => (1, v),
        Dimension::Auto => (2, 0.),
        Dimension::MinContent => (3, 0.),
        Dimension::MaxContent => (4, 0.),
        Dimension::FitContent => (5, 0.),
        Dimension::FitContentPx(v) => (6, v),
        Dimension::FitContentPercent(v) => (7, v),
        Dimension::Stretch => (8, 0.),
        Dimension::Content => (9, 0.),
    }
}

fn items(v: AlignItems) -> u8 {
    v.keyword as u8 | (v.safety as u8) << 4
}

fn own_items(v: Option<AlignItems>) -> u8 {
    v.map_or(u8::MAX, items)
}

fn content(v: AlignContent) -> u8 {
    v.keyword as u8 | (v.safety as u8) << 4
}

impl Look for Style {
    fn base() -> &'static Style {
        static BASE: Style = Style { display: Display::Block, position: Position::Relative, ..Style::DEFAULT };
        &BASE
    }

    fn print(&self) -> u64 {
        // Taken apart by name, so that a new field cannot be left out.
        let Style {
            display,
            item_is_table,
            item_is_replaced,
            item_is_compressible_replaced,
            box_sizing,
            direction,
            overflow,
            scrollbar_width,
            contain,
            position,
            inset,
            size,
            min_size,
            max_size,
            aspect_ratio,
            margin,
            padding,
            border,
            align_items,
            align_self,
            justify_items,
            justify_self,
            align_content,
            justify_content,
            gap,
            text_align,
            flex_direction,
            flex_wrap,
            flex_basis,
            flex_grow,
            flex_shrink,
        } = self;
        let mut print = Print::default();
        let flags =
            u8::from(*item_is_table) | u8::from(*item_is_replaced) << 1 | u8::from(*item_is_compressible_replaced) << 2;
        print.bytes([
            *display as u8,
            flags,
            *box_sizing as u8,
            *direction as u8,
            overflow.x as u8,
            overflow.y as u8,
            contain.bits(),
            *position as u8,
        ]);
        print.bytes([
            items(*align_items),
            own_items(*align_self),
            items(*justify_items),
            own_items(*justify_self),
            content(*align_content),
            content(*justify_content),
            *text_align as u8,
            *flex_direction as u8 | (*flex_wrap as u8) << 4,
        ]);
        print.sides(inset, auto);
        print.size(size, dimension);
        print.size(min_size, auto);
        print.size(max_size, auto);
        print.sides(margin, auto);
        print.sides(padding, length);
        print.sides(border, length);
        print.size(gap, length);
        print.lengths(dimension(*flex_basis), (0, *flex_grow));
        print.floats(*flex_shrink, *scrollbar_width);
        if let Some(ratio) = aspect_ratio {
            print.floats(1., *ratio);
        }
        print.sum
    }
}

impl Look for Paint {
    fn base() -> &'static Paint {
        static BASE: Paint = Paint::NOTHING;
        &BASE
    }

    fn print(&self) -> u64 {
        let Paint { bg, border_color, radius, shadows, ring, gradient, image, .. } = self;
        let Paint { shader, text_color, text_gradient, backdrop_blur, opacity, transform, pose, .. } = self;
        let mut print = Print::default();
        print.color(*bg);
        print.color(*border_color);
        let Corners { tl, tr, br, bl } = *radius;
        print.floats(tl, tr);
        print.floats(br, bl);
        for shadow in shadows.iter() {
            print.color(shadow.color);
            print.floats(shadow.offset.x, shadow.offset.y);
            print.floats(shadow.blur, shadow.spread);
            print.word(1 + u64::from(shadow.inset));
        }
        // Each part that a node may be without begins with a number of its own.
        if let Some(Ring { color, width, gap }) = ring {
            print.word(3);
            print.color(*color);
            print.floats(*width, *gap);
        }
        if let Some(Gradient { angle, from, to }) = gradient {
            print.floats(4., *angle);
            print.color(*from);
            print.color(*to);
        }
        if let Some(ImageFill { id, fit, hole }) = image {
            print.word(5 + *fit as u64);
            print.word(u64::from(id.idx) << 32 | u64::from(id.generation));
            if let Some(Hole { centre, radius }) = hole {
                print.floats(centre.x, centre.y);
                print.floats(*radius, 13.);
            }
        }
        if let Some(color) = text_color {
            print.word(9);
            print.color(*color);
        }
        if let Some(Gradient { angle, from, to }) = text_gradient {
            print.floats(10., *angle);
            print.color(*from);
            print.color(*to);
        }
        if *backdrop_blur != 0. {
            print.floats(11., *backdrop_blur);
        }
        if let Some(fill) = shader {
            print.word(12);
            print.word(std::ptr::from_ref(fill.shader) as u64);
            fill.colors.iter().for_each(|&c| print.color(c));
            let [a, b, c, d] = fill.params;
            print.floats(a, b);
            print.floats(c, d);
            print.floats(fill.speed, fill.start);
        }
        let Transform { scale, translate, rotate } = *transform;
        print.floats(*opacity, scale);
        print.floats(translate.x, translate.y);
        print.floats(rotate, 0.);
        if *pose != Pose::FLAT {
            print.word(10);
            print.floats(pose.turn_x, pose.turn_y);
            print.floats(pose.z, pose.eye);
        }
        print.sum
    }
}
