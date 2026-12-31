//! Organza's platform-independent core: a retained tree of nodes, laid out as
//! in CSS and encoded into per-layer GPU instances that are patched in place
//! when paint changes.
//!
//! A page draws nothing by itself. A platform crate such as `organza-macos` opens
//! a window, passes its input to the [`Ui`] and draws the calls that
//! [`Ui::prepare`] plans. To use the core on its own, build a tree with
//! [`div`] and [`text()`], keep the id of a node you will change in a [`Slot`],
//! pass it events with [`Ui::dispatch`] and call [`Ui::prepare`] once a frame.
//!
//! ```
//! use std::cell::Cell;
//! use std::rc::Rc;
//!
//! use organza::text::FakeText;
//! use organza::{Event, Slot, Ui, div, rgb, size, text};
//!
//! let button = Slot::default();
//! let label = Slot::default();
//! let clicks = Rc::new(Cell::new(0));
//!
//! let page = div()
//!     .size_full()
//!     .flex_col()
//!     .gap(8.)
//!     .child(
//!         div()
//!             .slot(&button)
//!             .w(120.)
//!             .h(40.)
//!             .bg(rgb(0x2563eb))
//!             .rounded(8.)
//!             .on_click({
//!                 let (clicks, label) = (clicks.clone(), label.clone());
//!                 move |ui, _| {
//!                     clicks.set(clicks.get() + 1);
//!                     ui.set_text(label.get().unwrap(), &format!("clicks: {}", clicks.get()));
//!                 }
//!             }),
//!     )
//!     .child(text("clicks: 0").slot(&label));
//!
//! let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., page);
//! ui.prepare();
//!
//! let centre = ui.bounds(button.get().unwrap()).unwrap().center();
//! ui.dispatch(Event::MouseMove { pos: centre });
//! ui.dispatch(Event::MouseDown { pos: centre });
//! ui.dispatch(Event::MouseUp { pos: centre });
//! let plan = ui.prepare();
//! assert!(!plan.is_empty());
//!
//! assert_eq!(clicks.get(), 1);
//! assert_eq!(ui.text(label.get().unwrap()), Some("clicks: 1"));
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod absolute_layout;
mod access;
mod anchor;
mod app;
mod block_layout;
mod canvas;
mod changes;
mod color;
mod columns;
mod drop;
mod edit;
mod el;
mod file_dialog;
mod flex_layout;
mod focus;
pub mod font_tables;
mod geom;
mod glass;
mod glyph_memo;
mod grid;
mod grid_item;
mod grid_layout;
mod grid_tracks;
pub mod hash;
mod hash_slots;
mod history;
mod hit;
mod icon;
pub mod icons;
mod image;
mod input;
mod keymap;
mod layout;
mod layout_cache;
mod layout_math;
mod layout_scratch;
mod layout_types;
mod leaf_layout;
mod list;
pub mod menu;
mod notification;
#[doc(hidden)]
pub mod order;
mod overlay;
mod path;
mod picture;
mod pose;
mod raster;
mod rich;
mod root_layout;
pub mod scene;
mod scroll_metrics;
mod selection;
mod shader;
mod shadow;
mod shared;
mod shelves;
pub mod style;
pub mod text;
mod text_input;
mod timing;
mod tree;
mod trim;
mod view;
mod virtual_grid;
mod window;
mod windows;

pub use access::{Access, AccessNode, AccessValue, Role};
pub use anchor::{Anchor, AnchorAlign};
pub use app::{App, FrameInfo, WindowIcon, WindowOptions, press};
pub use canvas::{Canvas, Painter};
pub use color::{Color, NoColor, hsla, rgb, rgba};
pub use drop::{DropEvent, Files};
pub use edit::{Clipboard, EditCommand, MemoryClipboard, Motion};
pub use el::{
    El, FONT_BOLD, FONT_MEDIUM, FONT_SEMIBOLD, Handler, Refine, Slot, canvas, div, icon, img, text, text_input,
};
pub use file_dialog::{FileDialog, FileDialogId, FileDialogKind, FileFilter};
pub use focus::{KEY_NAMES, Key, is_key_name};
pub use geom::{Corners, Edges, Point, Rect, Size, point, size};
pub use glass::{Glass, GlassPanel};
pub use grid::Track;
pub use icon::{Icon, IconId, Shape};
pub use image::{Fit, Hole, Image, ImageFill, ImageId, MAX_IMAGE_SIDE};
pub use input::{Cursor, DragEvent, DragPhase, Event, KeyModifiers, PointerButton, PressEvent};
pub use keymap::{KeyParseError, Keymap};
pub use list::VirtualList;
pub use menu::{Menu, MenuItem};
pub use notification::{Notification, NotificationId};
pub use overlay::Overlay;
pub use path::{Path, Segment};
pub use pose::{Pose, Warp};
pub use raster::FillRule;
pub use rich::{Span, rich_text, span};
pub use scene::Letter;
pub use scroll_metrics::ScrollMetrics;
pub use shader::{Shader, ShaderFill};
pub use shadow::{Shadow, Shadows};
pub use shelves::{Room, Shelves};
pub use timing::{Curve, Timing};
pub use tree::{FrameStats, Gradient, LayerKind, NodeId, Paint, Ring, Transform, Ui};
pub use trim::Trim;
#[doc(hidden)]
pub use view::{DrawRun, WeakView, draw_run};
pub use view::{Lasting, Local, View};
pub use virtual_grid::{GridCell, GridShape, VirtualGrid};
pub use window::WindowCommand;
pub use windows::{BuildPage, NewWindow, PageTask, WindowId};

#[cfg(test)]
mod access_tests;
#[cfg(test)]
mod anchor_tests;
#[cfg(test)]
mod backdrop_tests;
#[cfg(test)]
mod disabled_tests;
#[cfg(test)]
mod drop_tests;
#[cfg(test)]
mod far_scroll_tests;
#[cfg(test)]
mod focus_tests;
#[cfg(test)]
mod grid_tests;
#[cfg(test)]
mod hit_tests;
#[cfg(test)]
mod input_tests;
#[cfg(test)]
mod invariants_tests;
#[cfg(test)]
mod keymap_tests;
#[cfg(test)]
mod layout_record_tests;
#[cfg(test)]
mod layout_scratch_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod letters_tests;
#[cfg(test)]
mod link_tests;
#[cfg(test)]
mod menu_tests;
#[cfg(test)]
mod overlay_tests;
#[cfg(test)]
mod pose_tests;
#[cfg(test)]
mod press_tests;
#[cfg(test)]
mod rich_tests;
#[cfg(test)]
mod rotate_tests;
#[cfg(test)]
mod scroll_metrics_tests;
#[cfg(test)]
mod selection_tests;
#[cfg(test)]
mod shader_tests;
#[cfg(test)]
mod shadow_tests;
#[cfg(test)]
mod shared_tests;
#[cfg(test)]
mod spare_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_color_tests;
#[cfg(test)]
mod text_style_tests;
#[cfg(test)]
mod timing_tests;
#[cfg(test)]
mod view_tests;
#[cfg(test)]
mod z_index_tests;
