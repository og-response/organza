---
title: Icons
group: Elements
order: 23
about: SVG shapes drawn in the colour of the text around them.
alt: Six icons: search, star, folder, mail, bolt and sparkle
guide: images-and-icons
---
- 20 icons are built in, and `organza::icons::ALL` lists them by name.
- `Icon::from_svg` reads your own. It takes shapes only: an SVG with a `transform` is an error.
- An icon stays sharp at each size, since it is drawn anew for the pixels it covers.
