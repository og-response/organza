---
title: Images
group: Elements
order: 24
about: A picture from a file or from bytes, cut or fitted to its box.
alt: The same picture of cloth as a circle and as a wide box with round corners
guide: images-and-icons
---
- The system decodes the file, and the picture goes to the GPU once.
- `object_fit` takes `Fit::Fill`, `Fit::Contain` or `Fit::Cover`.
- Decode large pictures on another thread, and at the size you show them, with `load_image_within`.
