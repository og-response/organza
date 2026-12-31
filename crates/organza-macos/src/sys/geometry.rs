//! The plain structs that go through the system by value, as
//! `CGGeometry.h`, `NSRange.h` and `MTLTypes.h` lay them out.

use super::message::plain;

/// A coordinate or a length: `CGFloat` is a double on every Mac.
pub type CGFloat = f64;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGPoint {
    pub x: CGFloat,
    pub y: CGFloat,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGSize {
    pub width: CGFloat,
    pub height: CGFloat,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}

impl CGRect {
    pub const ZERO: CGRect = CGRect::new(0., 0., 0., 0.);

    pub const fn new(x: CGFloat, y: CGFloat, width: CGFloat, height: CGFloat) -> CGRect {
        CGRect { origin: CGPoint { x, y }, size: CGSize { width, height } }
    }
}

/// `NSRange`: a place and a length, in UTF-16 units for text.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NSRange {
    pub location: usize,
    pub length: usize,
}

/// `NSNotFound`, the location of no range.
pub const NOT_FOUND: usize = isize::MAX as usize;

/// `CAFrameRateRange`: the frame rates a display link may run at.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CAFrameRateRange {
    pub minimum: f32,
    pub maximum: f32,
    pub preferred: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MTLOrigin {
    pub x: usize,
    pub y: usize,
    pub z: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MTLSize {
    pub width: usize,
    pub height: usize,
    pub depth: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MTLRegion {
    pub origin: MTLOrigin,
    pub size: MTLSize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MTLScissorRect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MTLClearColor {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

plain! {
    CGPoint = "{CGPoint=dd}",
    CGSize = "{CGSize=dd}",
    CGRect = "{CGRect={CGPoint=dd}{CGSize=dd}}",
    NSRange = "{_NSRange=QQ}",
    *mut NSRange = "^{_NSRange=QQ}",
    CAFrameRateRange = "{CAFrameRateRange=fff}",
    MTLOrigin = "{?=QQQ}",
    MTLSize = "{?=QQQ}",
    MTLRegion = "{?={?=QQQ}{?=QQQ}}",
    MTLScissorRect = "{?=QQQQ}",
    MTLClearColor = "{?=dddd}",
}

/// Declares a C enumeration: a struct of its number, so that any number the
/// system gives has a place. The constants have the names of the header without
/// the name of the type, and a test compares them with the numbers there.
macro_rules! constants {
    (
        $(#[$list_doc:meta])* const $list:ident;
        $( $(#[$doc:meta])* $name:ident($raw:ident = $code:literal) $prefix:literal { $($constant:ident = $value:expr),* $(,)? } )*
    ) => {
        $(
            $(#[$doc])*
            #[repr(transparent)]
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub struct $name(pub $raw);

            #[allow(non_upper_case_globals, reason = "the names of the header")]
            impl $name { $( pub const $constant: $name = $name($value); )* }

            $crate::sys::message::plain! { $name = $code }
        )*

        $(#[$list_doc])*
        #[cfg(test)]
        pub(crate) const $list: &[(&str, i128)] =
            &[$( $( (concat!($prefix, stringify!($constant)), $name::$constant.0 as i128) ),* ),*];
    };
}
pub(crate) use constants;

/// Gives a type of [`constants!`] the operations of a set of bits.
macro_rules! bits {
    ($($name:ident),*) => { $(
        impl $name {
            pub const EMPTY: $name = $name(0);

            /// Whether every bit of `other` is in this set.
            pub const fn contains(self, other: $name) -> bool {
                self.0 & other.0 == other.0
            }
        }

        impl std::ops::BitOr for $name {
            type Output = $name;

            fn bitor(self, other: $name) -> $name {
                $name(self.0 | other.0)
            }
        }
    )* };
}
pub(crate) use bits;
