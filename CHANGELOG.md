# Changelog

All notable changes to Organza are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## Unreleased

The first public release. What it has is in [README.md](README.md#what-it-has)
and [ROADMAP.md](ROADMAP.md#done).

- Text that is not in an input can be selected with the mouse and copied: `El::selectable`, `El::unselectable`,
  `Ui::selected_text`, `Ui::select_text`, `Ui::clear_text_selection`, `Ui::copy_text`.
- New crate `organza-markdown`: Markdown with code colours and tables, updated block by block while it streams in.
- `El::enter_submits`: Enter submits a multi-line input, and Shift-Enter inserts a newline (`EditCommand::LineBreak`).
- `VirtualList` keeps the view still when rows above it are not as high as estimated, and a jump builds only the
  rows in view.
