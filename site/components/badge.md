---
title: Badge
group: Widgets
order: 11.6
about: A few words or a number on a small pill.
alt: Four pills: Draft in grey, Paid in green, Due today in amber and the number 3 in red
guide: widgets-and-themes
---
- The tone picks the tint. The words stay in the text colour, so they can be read on each of them.
- It is one text node: keep its `Slot` and call `Ui::set_text` when the count changes.
- A number alone tells a screen reader little, so give it an `access_label`.
