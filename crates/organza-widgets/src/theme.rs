//! The colours and sizes that the widgets share.

use organza::{Color, rgb};

/// The colours, corner radius and text size that the widgets are drawn with.
/// A widget keeps the values it was made with, so changing a theme later does
/// not restyle widgets already made.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// The page behind the widgets.
    pub background: Color,
    /// The fill of fields, boxes, menus and dialogs.
    pub surface: Color,
    /// The border of fields, buttons and boxes.
    pub border: Color,
    /// Text.
    pub text: Color,
    /// Secondary text and the thumb of a scroll bar.
    pub muted: Color,
    /// The fill of a primary button, a checked box, a switch that is on and
    /// the part of a slider left of its knob.
    pub accent: Color,
    /// Text and marks drawn on the accent colour.
    pub on_accent: Color,
    /// The words of what takes something away, such as Delete in a menu, and
    /// the sign of an error.
    pub danger: Color,
    /// The sign of a warning, and a meter past one of its limits.
    pub warning: Color,
    /// The sign of what went well, and a meter within its limits.
    pub success: Color,
    /// The fill of a hovered button or menu option.
    pub hover: Color,
    /// The fill of a pressed button or menu option.
    pub pressed: Color,
    /// The ring of a widget that has the focus from the keyboard, and, at 30 %,
    /// the fill of selected text in a field.
    pub focus: Color,
    /// The corner radius of boxes, in logical pixels.
    pub radius: f32,
    /// The text size of labels, in logical pixels.
    pub text_size: f32,
}

/// The opacity of a widget that is disabled.
pub(crate) const DISABLED: f32 = 0.5;

impl Theme {
    /// A light theme: dark text on white.
    pub fn light() -> Theme {
        Theme {
            background: rgb(0xf8fafc),
            surface: rgb(0xffffff),
            border: rgb(0xcbd5e1),
            text: rgb(0x0f172a),
            muted: rgb(0x64748b),
            accent: rgb(0x0f172a),
            on_accent: rgb(0xffffff),
            danger: rgb(0xdc2626),
            warning: rgb(0xb45309),
            success: rgb(0x15803d),
            hover: rgb(0xf1f5f9),
            pressed: rgb(0xe2e8f0),
            focus: rgb(0x2563eb),
            radius: 6.,
            text_size: 15.,
        }
    }

    /// A dark theme: light text on near-black.
    pub fn dark() -> Theme {
        Theme {
            background: rgb(0x0b1120),
            surface: rgb(0x1e293b),
            border: rgb(0x475569),
            text: rgb(0xf1f5f9),
            muted: rgb(0x94a3b8),
            accent: rgb(0xe2e8f0),
            on_accent: rgb(0x0f172a),
            danger: rgb(0xf87171),
            warning: rgb(0xfbbf24),
            success: rgb(0x4ade80),
            hover: rgb(0x334155),
            pressed: rgb(0x475569),
            focus: rgb(0x60a5fa),
            radius: 6.,
            text_size: 15.,
        }
    }
}
