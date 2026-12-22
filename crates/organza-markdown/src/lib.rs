//! Markdown drawn with Organza: headings, paragraphs, code with colours, lists,
//! quotes and tables, as text that can be selected and copied.
//!
//! [`markdown`] builds a page part from a source that stays. [`MarkdownView`]
//! keeps one that grows, such as an answer that streams in: a change of the
//! source touches only the blocks that changed, so a selection in the blocks
//! above stays.
//!
//! ```
//! use organza::{Ui, div, size, text::FakeText};
//! use organza_markdown::{MarkdownStyle, MarkdownView};
//! use organza_widgets::Theme;
//!
//! let mut view = MarkdownView::new(MarkdownStyle::new(&Theme::light()));
//! let page = div().size_full().child(view.build("# Hello"));
//! let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
//! view.set(&mut ui, "# Hello\n\nSome **bold** text.");
//! ui.prepare();
//! ```
#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod blocks;
mod chars;
mod highlight;
mod inline;
mod links;
mod model;
mod scan;
mod view;
mod work;

pub use highlight::{CodeColors, highlight};
pub use view::{MarkdownStyle, MarkdownView, markdown};

#[cfg(test)]
mod record_tests;
#[cfg(test)]
mod stream_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod work_tests;
