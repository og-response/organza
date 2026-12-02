//! Weft's platform-independent core: a retained node tree laid out by Taffy,
//! encoded into per-layer GPU instances, patched in place on paint changes.
#![forbid(unsafe_code)]

mod canvas;
mod edit;
mod focus;
pub mod color;
pub mod el;
pub mod geom;
mod icon;
pub mod icons;
mod image;
mod input;
mod layout;
mod overlay;
pub mod list;
mod path;
mod raster;
pub mod scene;
mod scroll_metrics;
pub mod text;
mod text_input;
mod tree;

pub use canvas::{Canvas, Painter};
pub use color::{Color, hsla, rgb, rgba};
pub use edit::{Clipboard, EditCommand, MemoryClipboard, Motion};
pub use el::{El, FONT_BOLD, FONT_MEDIUM, FONT_SEMIBOLD, Handler, Refine, Slot, canvas, div, icon, img, text, text_input};
pub use geom::{Corners, Edges, Point, Rect, Size, point, size};
pub use icon::{Icon, IconId, Shape};
pub use image::{Fit, Image, ImageFill, ImageId, MAX_IMAGE_SIDE};
pub use focus::Key;
pub use input::{Cursor, DragEvent, DragPhase, Event};
pub use path::{Path, Segment};
pub use raster::FillRule;
pub use list::VirtualList;
pub use overlay::Overlay;
pub use scroll_metrics::ScrollMetrics;
pub use scene::{DrawItem, Instance, KIND_ARC, KIND_COLOR_GLYPH, KIND_GLYPH, KIND_GRADIENT, KIND_IMAGE, KIND_POLY4, KIND_QUAD, KIND_SEGMENT, KIND_SHADOW, NO_CLIP};
pub use tree::{FrameStats, Gradient, LayerKind, NodeId, Paint, Shadow, Transform, Ui};

pub use taffy;

#[cfg(test)]
mod input_tests;
#[cfg(test)]
mod overlay_tests;
#[cfg(test)]
mod scroll_metrics_tests;
#[cfg(test)]
mod tests;
