---
title: Color picker
group: Widgets
order: 7.03
about: A field that opens a panel for a colour.
alt: A colour field with its open panel, which has an area, two strips, a code and six ready colours
guide: widgets-and-themes
---
- The area is for the saturation and the brightness, and the strip under it for the hue. `ColorOptions` adds one for the opacity.
- The arrow keys go by a hundredth or a degree, and by ten with Shift. The field takes a code such as `#2f6fed` or `#26e`.
- Your function is called at each change, also during a drag. `color_panel` puts the same panel on the page.
