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
| Ready, of 65 kinds | 65 | 31 | 63 |

The order of the batches comes from this table. All five are done: 8 kinds that a form and a
page need, 8 that an app with data needs (number field, combobox, table, tree, split pane, calendar, date picker
and command palette), and 11 small ones, such as a card, a badge and an icon button. The rolling number came
with them, and the colour picker and the code editor after them. The fourth batch is what only gpui-component had: 3 kinds
for forms (the field with a label, a hint and an error, the one-time code field and the time field) and 12 more, such as a sidebar,
a toolbar and a button with a menu. The fifth batch is the 6 large ones: charts, a diff, a carousel, a settings page, chat
messages and a dock with panels to move. Organza has every kind in this table. It also has eleven effects, which are no controls and
are not counted: [texts that move](GUIDE.md#texts-that-move) and [effects at the pointer](GUIDE.md#effects-at-the-pointer).
Nor are the seventeen parts for the [cards of a dashboard](GUIDE.md#cards-that-say-one-thing), such as a progress ring, a dial and a sparkline:
the others were not read for them.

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
| Dock with panels to move | yes | no | yes |
| Carousel | yes | no | yes |
| Settings page | yes | no | yes |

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
| Chart | yes | no | yes |
| Diff | yes | no | yes |
| Markdown | yes, `organza-markdown` | no | yes |
| Chat messages | yes | no | yes |

## Telling the state

| Component | Organza | Blood `ui.kit` | gpui-component |
| --- | --- | --- | --- |
| Progress bar | yes | yes | yes |
| Meter with limits | yes | yes | no |
| Spinner | yes | yes | yes |
| Skeleton | yes | yes | yes |
| Callout | yes | yes | yes |
| Empty state | yes | yes | yes |

## Next to the table

These are there for how they look and move, so they are not counted above, and nobody looked for them in the other
two: cards on a ring, in a row and in a pile that stand in depth, a card that leans to the pointer, a card with two sides, a
raised button and a loading screen that opens like a blind. Nor are the ten [widgets that move for a
reason](GUIDE.md#widgets-that-move-for-a-reason) counted, such as a bar of icons that grow, a card that opens to a page and a
button to hold, nor the [widgets for every day](GUIDE.md#widgets-for-every-day): a board of cards, a list to put in order, a range of
days, a slider with two knobs, a place for files with a row for each, a timeline, a grid of activity, a grid of pictures or a
wall of photos with a viewer, a tour of the app and a switch from light to dark. Nor is a [pile of
notifications](GUIDE.md#a-pile-of-notifications), nor are the three [for an assistant](GUIDE.md#an-assistant): a ball that
moves with a voice, a box to ask in and the steps of its thoughts, the two [to plan on](GUIDE.md#nodes-with-links-and-a-plan-by-days):
nodes with links and a plan by days, the two for [data that lives](GUIDE.md#data-that-lives): a globe on which light flies between
places and ribbons that show how much goes from where to where, or the four [that are half an
app](GUIDE.md#widgets-that-are-half-an-app): tiles to arrange, a week of events, a frame to crop a picture with, and a menu whose
panel flows from name to name.
