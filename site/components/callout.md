---
title: Callout
group: Widgets
order: 9.4
about: A note, a warning or an error that stays in the page.
alt: Four tinted boxes with a sign: a warning about a full disk with a button, a green one, a red one and a grey one
guide: widgets-and-themes
---
- The tone picks the colour and the sign. Each sign has a shape of its own, so the tone can be told without the colour.
- The words are in the text colour of the theme and can be read on every tint.
- A chained `child` stands at the right, like the button here.
- `access_label` says the kind in your language. For one that comes while the user works, add `role(Role::Status)`, and a screen reader says it at once.
- For a message that goes by itself, use a [toast](toast.html).
