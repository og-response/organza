---
title: Markdown
group: Elements
order: 22
fills: yes
about: Markdown as text that can be selected, also while it streams in.
alt: A heading, a code block with colours and a table, drawn from Markdown
guide: markdown
home: 8
---
It is in its own crate, `organza-markdown`.

- `MarkdownView::set` takes the longer text and changes only the blocks that are new or different.
- Code blocks have colours and a Copy button.
- Links call the function you give to `MarkdownStyle::on_link`.
