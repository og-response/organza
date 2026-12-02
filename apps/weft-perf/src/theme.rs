//! The showcase's colours, the same values as `gpui_perf`'s theme.
//!
//! Derived from `gpui_perf` (Apache-2.0) and changed. See NOTICE.

use weft::{Color, hsla, rgb};

pub struct Theme {
    pub background: Color,
    pub foreground: Color,
    pub muted: Color,
    pub muted_foreground: Color,
    pub border: Color,
    pub input: Color,
    pub sidebar: Color,
    pub sidebar_accent: Color,
    pub accent: Color,
    pub secondary: Color,
    pub secondary_hover: Color,
    pub primary: Color,
    pub primary_foreground: Color,
    pub stripe: Color,
    pub success: Color,
    pub danger: Color,
    pub success_foreground: Color,
    pub danger_foreground: Color,
    /// A chart's series, such as its moving averages, in order.
    pub series: [Color; 3],
    pub avatar_foreground: Color,
    pub build: Color,
    pub build_foreground: Color,
    pub radius_sm: f32,
    pub radius: f32,
    pub radius_lg: f32,
}

impl Theme {
    pub fn light() -> Theme {
        Theme {
            background: rgb(0xffffff),
            foreground: rgb(0x0a0a0a),
            muted: rgb(0xf4f4f5),
            muted_foreground: rgb(0x71717a),
            border: rgb(0xe4e4e7),
            input: rgb(0xd4d4d8),
            sidebar: rgb(0xfafafa),
            sidebar_accent: rgb(0xececee),
            accent: rgb(0xf4f4f5),
            secondary: rgb(0xf4f4f5),
            secondary_hover: rgb(0xe4e4e7),
            primary: rgb(0x18181b),
            primary_foreground: rgb(0xfafafa),
            stripe: hsla(0., 0., 0.5, 0.03),
            success: rgb(0x15803d),
            danger: rgb(0xdc2626),
            success_foreground: rgb(0xffffff),
            danger_foreground: rgb(0xffffff),
            series: [rgb(0xca8a04), rgb(0x9333ea), rgb(0x0284c7)],
            avatar_foreground: rgb(0xffffff),
            build: rgb(0x2563eb),
            build_foreground: rgb(0xffffff),
            radius_sm: 4.,
            radius: 6.,
            radius_lg: 8.,
        }
    }

    pub fn dark() -> Theme {
        Theme {
            background: rgb(0x0a0a0a),
            foreground: rgb(0xfafafa),
            muted: rgb(0x1c1c1f),
            muted_foreground: rgb(0xa1a1aa),
            border: rgb(0x27272a),
            input: rgb(0x3f3f46),
            sidebar: rgb(0x111113),
            sidebar_accent: rgb(0x232326),
            accent: rgb(0x1c1c1f),
            secondary: rgb(0x27272a),
            secondary_hover: rgb(0x3f3f46),
            primary: rgb(0xfafafa),
            primary_foreground: rgb(0x18181b),
            stripe: hsla(0., 0., 0.5, 0.05),
            success: rgb(0x4ade80),
            danger: rgb(0xf87171),
            success_foreground: rgb(0x0a0a0a),
            danger_foreground: rgb(0x0a0a0a),
            series: [rgb(0xfacc15), rgb(0xc084fc), rgb(0x38bdf8)],
            avatar_foreground: rgb(0xffffff),
            build: rgb(0x2563eb),
            build_foreground: rgb(0xffffff),
            radius_sm: 4.,
            radius: 6.,
            radius_lg: 8.,
        }
    }
}
