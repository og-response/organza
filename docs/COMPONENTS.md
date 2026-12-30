# Ready components: Organza, Blood and gpui-component

Which controls an app gets ready made, and what Organza makes next. Read from the sources on
29 December 2026:

- **Organza**: `organza-widgets` and `organza-markdown` of this repository.
- **Blood**: `pkg/ui/kit` of `anomalyco/blood`, v0.0.26, at a3b8b39.
- **gpui-component**: `crates/component` and its documents, `longbridge/gpui-component` 1.2.0, at
  66a90c0. GPUI and GPUI Fast have elements (div, text, img, svg, canvas, list) and no ready
  controls, so an app on them takes this library.

A row is one kind of control, whatever its looks. It counts as ready when it has the look, the
keyboard and the state in it. Parts that no user sees, such as a focus trap or the theme, have
no row. The programs were read, not run, so the table says what is there and not how well it works.

| | Organza | Blood `ui.kit` | gpui-component |
| --- | --- | --- | --- |
| Ready, of 65 kinds | 59 | 31 | 63 |

The order of the batches comes from this table. All four are done: 8 kinds that a form and a
page need, 8 that an app with data needs (number field, combobox, table, tree, split pane, calendar, date picker
and command palette), and 11 small ones, such as a card, a badge and an icon button. The rolling number came
with them, and the colour picker and the code editor after them. The fourth batch is what only gpui-component had: 3 kinds
for forms (the field with a label, a hint and an error, the one-time code field and the time field) and 12 more, such as a sidebar,
a toolbar and a button with a menu. Organza has every kind that Blood has.

**Later, 6 kinds**: the large ones, such as charts and a dock. Each is a project of its own. With the
first five of them Organza has more than gpui-component.

## Buttons and choices

| Component | Organza | Blood `ui.kit` | gpui-component |
| --- | --- | --- | --- |
| Button | yes | yes | yes |
| Icon button | yes | yes | yes, a button with an icon |
| Toggle button and group | yes | no | yes |
| Button with a menu | yes | no | yes |
| Checkbox | yes | yes | yes |
| Switch | yes | yes | yes |
| Radio group | yes | yes | yes |
| Segmented control | yes | yes | yes, a look of its tabs |
| Select | yes | yes | yes |
| Combobox with search | yes | no | yes |
| Slider | yes | yes | yes |
| Rating | yes | no | yes |

## Text and values

| Component | Organza | Blood `ui.kit` | gpui-component |
| --- | --- | --- | --- |
| Text field | yes | yes | yes |
| Text area | yes | partly: the editor, outside the kit | yes |
| Number field | yes | no | yes |
| One-time code field | yes | no | yes |
| Date picker | yes | no | yes |
| Calendar | yes | no | yes |
| Time field | yes | no | yes |
| Colour picker | yes | no | yes |
| Shortcut recorder | yes | no | yes |
| Field with a label, a hint and an error | yes | no | yes |
| Code editor | yes | partly: an editor without a language | yes |

## Pages and places

| Component | Organza | Blood `ui.kit` | gpui-component |
| --- | --- | --- | --- |
| Tabs | yes | yes | yes |
| Accordion | yes | yes | yes |
| Disclosure | yes | yes, one section of its accordion | yes |
| Split pane | yes | no | yes |
| Scroll area | yes | partly: a scrolling column without a thumb of the kit | yes |
| Card or group box | yes | yes | yes |
| Divider | yes | yes | yes |
| Sidebar | yes | no | yes |
| Toolbar | yes | no | yes |
| Status bar | yes | no | yes |
| Breadcrumb | yes | no | yes |
| Pagination | yes | no | yes |
| Stepper | yes | no | yes |
| Dock with panels to move | no, later | no | yes |
| Carousel | no, later | no | yes |
| Settings page | no, later | no | yes |

## Over the page

| Component | Organza | Blood `ui.kit` | gpui-component |
| --- | --- | --- | --- |
| Menu | yes | yes | yes |
| Dialog | yes | yes | yes |
| Popover | yes | yes | yes |
| Drawer | yes | yes | yes |
| Tooltip | yes | yes | yes |
| Hover card | yes | no | yes |
| Toast | yes | yes | yes |
| Command palette | yes | no | yes |

## Showing data

| Component | Organza | Blood `ui.kit` | gpui-component |
| --- | --- | --- | --- |
| Table with sorting and column widths | yes | no | yes |
| Tree | yes | no | yes |
| Virtual list | yes, in the core | yes, in `ui` | yes |
| Description list | yes | no | yes |
| Avatar | yes | yes | yes |
| Badge or tag | yes | yes | yes |
| Key cap | yes | yes | yes |
| Rolling number | yes | yes | no |
| Chart | no, later | no | yes |
| Diff | no, later | no | yes |
| Markdown | yes, `organza-markdown` | no | yes |
| Chat messages | no, later | no | yes |

## Telling the state

| Component | Organza | Blood `ui.kit` | gpui-component |
| --- | --- | --- | --- |
| Progress bar | yes | yes | yes |
| Meter with limits | yes | yes | no |
| Spinner | yes | yes | yes |
| Skeleton | yes | yes | yes |
| Callout | yes | yes | yes |
| Empty state | yes | yes | yes |

