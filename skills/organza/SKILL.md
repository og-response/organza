---
name: organza
description: Write native desktop apps in Rust with Organza, the GPU UI framework (crates organza, organza-desktop, organza-widgets). Has the way an app is built, every public name with its signature, tested recipes, a starter project, and how to look at your own window as a picture. Use when a project depends on organza, or when someone wants a native Rust app, window or widget made with Organza.
---

# Organza

A native UI framework for macOS, Windows and Linux, and new, for a browser, iOS and Android. Write a page as a function of its
state, in a `View`: handlers change the state, `draw` runs again, and only the nodes that differ are changed. Under it lies a
tree of nodes that stays, and setters such as `ui.set_text` change one of them directly. Use a setter where that is all there
is to do, as for a progress that comes from a thread. There is no signal and no language of its own.

In this folder, or under the same address if you read this on the web:

- `references/api.md`: every public name with its signature and one sentence. **If it is not there, it does not exist.**
  Search it, do not read it whole: `grep -n "scroll" references/api.md`.
- `references/recipes.md`: 33 whole pieces that compile: a page from its state, panes, form, errors in a form, dialog, menu, list with search, long list, table, tree,
  number, date and combobox, command palette, thread, loading a file, timer, chart, tabs, toasts, popover and drawer, a moving background, a card
  with people and what to show when there is none.
- `assets/starter/`: a small finished app with a model, a page, tests and `--shot`. Copy it to begin a new one. Its `Cargo.toml`
  takes Organza from crates.io; if the project already names the crates another way, keep that.

## How to work

1. New app: copy `assets/starter`, rename it, and replace the model first, then the state, then `draw`. In an app that exists,
   find its `draw`, or its `sync` and its slots, and go on in that way.
2. Look for the piece in `recipes.md`. For each other method you want, `grep` its name in `api.md` before you write it. Names
   are near those of Tailwind and GPUI, but not all of them exist.
3. `cargo check` after each part, not at the end.
4. **Look at the window.** `cargo run -- --shot out.png` draws the page without a window; open the picture and look at it. Do
   it again with `--dark`, and with the longest and the emptiest content.
5. **Use the app.** With the crate `organza-devtools` and `organza_devtools::run` in place of `organza_desktop::run`, a debug build
   can be used by you: `organza-mcp` is an MCP server with `start`, `page`, `click`, `type`, `key`, `picture` and `inspect`.
   When you have these tools, go through what you built as its user would; what you change in a `view!` is there at once. When not, tell the user how to add them:
   `cargo install organza-devtools`, then `claude mcp add organza -- organza-mcp`.
6. Test what happens on a click with `FakeText` (last recipe): no window, no GPU, a few milliseconds.

## The shape of an app

```rust
use organza::{El, View, div, text};
use organza_desktop::WindowOptions;
use organza_widgets::Theme;

struct State {
    count: i32,
    theme: Theme,
}

/// The page for a state.
fn draw(state: &State, view: &View<State>) -> El {
    let t = &state.theme;
    let add = t.primary_button("Add one").on_click(view.on(|s: &mut State| s.count += 1));
    let count = text(state.count.to_string()).text_size(32.).text_color(t.text);
    div().size_full().bg(t.background).flex_col().items_center().justify_center().gap(16.).child(count).child(add)
}

fn main() {
    let theme = if organza_desktop::dark_appearance() { Theme::dark() } else { Theme::light() };
    let options = WindowOptions { title: "Counter".into(), width: 320., height: 200., clear: theme.background, ..Default::default() };
    organza_desktop::run(options, move |ui| {
        let page = organza_reload::view!(ui, State { count: 0, theme }, draw); // `View::new(state, draw)` that takes new code
        ui.append(ui.root(), page.el());
        Box::new(()) // or your own `impl App`, for keys that no node took and work before each frame
    });
}
```

- **`organza_reload::view!`** is `View::new(state, draw)` for the page of a window. While the app runs from `cargo run`, a saved
  change of the code is on the page in half a second, and the state stays. So leave the app open for the user while you
  work, and do not start it again: it does that by itself when a type changed. Its terminal shows the errors. Name each
  `draw` in one `view!` only. Tests, pictures and views inside a page use `View::new`.
- **The state** holds all that the page shows. Keep the model in a file of its own that knows nothing of windows.
- **Handlers** come from the view: `view.on(|s| …)` for `on_click`, `view.on_value(|s, value| …)` for the `on_change` of a widget,
  `view.on_text(|s, text| …)` for `on_change` and `on_submit` of a text input. Write the type, `|s: &mut State|`. From a timer,
  `on_main` or a dialog: `let view = view.clone();`, then `view.update(ui, |s| …)`.
- **A handler that needs the `Ui`** too, to open a dialog or a menu, is a plain closure: `move |ui, id| …`.
- **Give each row of a list a key**: `div().key(item.id)`. Then the same item keeps its node, its focus and its place when
  others come or go. Longer than 200 rows: `Theme::table`, `Theme::tree` or `VirtualGrid`.
- **Show and hide** with `Option`: `.children(open.then(|| details(…)))`.
- **A widget keeps what the user did** until the state says another value. When its `on_change` changes the state, the state has
  the last word, so a value that `on_change` does not store jumps back.
- **Outside of the state**: `theme.toasts()` is made once and cloned into `draw`. Icons are added to the `Ui` once,
  `let star = ui.add_icon(…)`, before the page is built; put the `IconId` into the state.
- **A `Slot`** gets the id of a node when it is mounted: `.slot(&s.field)`, then `s.field.get()`, for `ui.focus` and setters.

## What goes wrong most often

| You see | Why | Do |
| --- | --- | --- |
| `expected f32, found integer` | lengths are `f32` | `.gap(8.)`, not `.gap(8)` |
| The data changed, the window did not | it was changed outside of the state | change it with `view.on…` or `view.update` |
| `type annotations needed` in a handler | the closure does not say what it gets | `view.on(\|s: &mut State\| …)` |
| A widget jumps back to its old value | its `on_change` changed the state, but not the field that `draw` reads | store the value: `s.volume = v` |
| A `VirtualGrid` shows old data | it fills a cell only when it moves | `grid.set_count(count)` after each change, also to the same count |
| `already borrowed` panic | `view.update` or `view.read` inside another one of the same view | end the first one, then begin the next |
| `closure may outlive` or a moved value | a handler is `'static` | copy or clone what it needs before it, and `move` |
| Children lie under each other, `gap` does nothing | `div()` is a block, as in CSS | `.flex_col()` or `.flex_row()` first |
| A list does not scroll, or pushes the rest out | its height is not limited | `.flex_1().min_h_0()` on the scroll area, in a `flex_col` of a fixed height |
| Long text pushes its neighbours out | a flex child is at least as wide as its content | `.flex_1().min_w_0().truncate()` |
| Black text on a dark page | `text()` takes no colour from the theme | `.text_color(t.text)` on each text, or once on the node around them |
| Text is too large or too small | a text is 16 points unless it says so | `.text_size(t.text_size)` |
| A text field stays narrow | widgets have a width of their own | `.w_full()` or `.flex_1()` after it |
| `.text_color(…)` on a button does nothing | its label has a colour of its own | `Theme { text: t.danger, ..t.clone() }.button(…)` |
| The chosen row loses its colour under the pointer | `hover_bg` covers it | no `hover_bg` on the chosen row |
| An element of your own looks as before when it is `disabled` | only the widgets are dimmed by themselves | `.disabled_opacity(0.5)` on it |
| The keyboard focus is lost, or stays on the wrong row, when a list changes | rows are matched in their order | `.key(item.id)` on each row |
| A new `Theme` changes nothing | a widget keeps the colours it was made with | keep the theme in the state |
| Size or colour on `view.el()` does nothing | it stands for what `draw` returns | style the element in `draw` |
| The window freezes | slow work in a handler | a thread, and `on_main` to come back |
| The processor is busy at rest | `request_frame` in every frame | `transition`, `animate`, or `ui.after(id, wait, f)` for a timer |

## From CSS

`flex-direction` `flex_col()` `flex_row()` · `flex: 1` `flex_1()` · `align-items` `items_center()` `items_start()`
`items_end()` `items_baseline()` · `justify-content` `justify_center()` `justify_between()` `justify_end()` · `gap` `gap(8.)` ·
`padding` `p` `px` `py` `pt` `pr` `pb` `pl` · `width: 100%` `w_full()` · `width: 50%` `w_frac(0.5)` · `border` `border(1.)`
`border_t(1.)` `border_r(1.)` `border_b(1.)` `border_l(1.)` with `border_color(c)` · `border-radius` `rounded(8.)` ·
`position` `relative()` `absolute()` with `top(0.)` ·
`overflow: hidden` `overflow_hidden()` · `overflow-y: auto` `overflow_y_scroll()` · `:hover` `hover_bg(c)` · `:active`
`active_bg(c)` · `:focus-visible` `focus_ring(c, 2., 0.)` · `transition` `transition(Duration::from_millis(120))` · `z-index`
`z_index(1)` among the children of one node (a later child lies on top without it), and what is above the whole page is `ui.open_overlay` ·
`rotateX` `rotateY` `perspective` `pose(Pose { turn_y: 20., eye: 800., ..Pose::FLAT })`.

There is **no method for margins**: use `gap` and padding. A colour is `rgb(0x2743d6)`, with alpha `rgba(0x2743d680)` or
`c.opacity(0.5)`.

## Widgets

All are methods of `Theme` and give an `El`, so size, place and handlers chain on them. Their colours come from the theme only:
`button` `primary_button` `danger_button` `icon_button` `toggle_button` `icon_toggle` `toggle_group` `menu_button` `split_button` `text_field` `text_area` `number_field` `time_field` `code_field` `checkbox`
`switch` `radio_group` `segmented` `slider` `select` `combobox` `multi_select` `date_picker` `calendar` `color_picker` `color_panel` `shortcut_field` `rating` `tabs` `accordion`
`disclosure` `sidebar` `sidebar_rail` `toolbar` `tool_row` `search_field` `window_bar` `tab_strip` `status_bar` `breadcrumb` `pagination` `stepper` `carousel` `card_ring` `card_flow` `card_pile` `tilt_card` `flip_card` `raised_button` `loading_screen` `launch_bar` `opening_card` `island` `before_after` `wheel_picker` `work_button` `hold_button` `busy_card` `endless_row` `board` `sortable` `date_range_picker` `range_calendar` `range_slider` `file_drop` `file_row` `timeline` `activity_grid` `picture_grid` `dark_switch` `tiles` `week_schedule` `picture_crop` `flow_menu` `settings` `dock` `split_row` `split_column` `card` `group_box`
`divider` `avatar` `badge` `key_cap` `callout` `progress` `meter` `spinner` `skeleton` `empty_state` `description_list` `pie_chart` `tooltip` `hover_card` `scroll_area` `gloss_tile` `quiet_tile` `ambient_light` `floating_bar`.
For another look than `Theme::light()`, `Rolyn::Sapphire.light()` and `.dark()` give a theme with round controls and cards without borders, in six colours. Take the theme for controls that lie on the page and not on a card, such as in a header, from `theme.clone().on_page()`.
`field("Name", control)` puts a label over a control, with `.hint("…")` and `.error(Some("…"))` for the words under it: use it for every
control of a form, in place of a text and a border of your own.
For a card that says one thing, as on a dashboard: `soft_card` with `progress_ring` `pace_bar` `pace_ring` `forecast_line` `sparkline` `dot_columns` `journey` `route_map` `countdown` `avatar_group` to
show something, and `dial` `level` `waveform` `play_button` `round_toggle` `pick_bars` `day_strip` to set it. `pulse_line(count, range)` and `eyes()` are handles with an `.el()`.
`table`, `tree`, `code_editor("rust", code)`, `chart(names, series)`, `diff("rust", before, after)` and `chat(messages)` give a handle: put its
`.el()` on the page **with a height**, and keep the handle to `select` or `refresh`, to read the `text()` of the editor, to `set` other values
of a chart or a diff, and to `push` a message. So does `Terminal::run(&theme, shell())` of the crate
`organza-terminal`, which runs the shell of the user, or any `Command`.

For an app that one talks to: `voice_bead(names, &voice, &level)` is a ball that moves with a voice, and `prompt_box("Ask", on_send)` and
`thinking_steps("Thinking")` are handles with an `.el()`. `set_busy` the box while the answer comes, and `push` each step and `finish` them.

To plan on, with all carried by the pointer or the keys: `node_graph(nodes, layout, &GraphOptions::default(), on_change)` has nodes
with links, and `day_plan(first, days, tasks, spans, &CalendarOptions::default(), on_change)` is a plan by days. Each gives the new
places to the app, which stores them, and needs a size.

For data that changes while one looks: `globe(places).ways([(0, 1)])` with `send` for each thing that happens, and
`flow_ribbons([("Salary", "Home", 1200.)])` for how much goes from where to where. Both are handles with an `.el()`, and `set` gives new data. For
the days of a year there is `activity_grid`.

`picture_grid(pictures, &PictureOptions { wall: true, ..Default::default() })` is a wall of photos that open large, and without `wall` they
are squares. `notice_pile(on_press)` is a handle with an `.el()` to `push` a `Notice` on, for news that stay until the user takes them away.

A moving background, such as satin or northern lights, is `.bg_shader(organza_shaders::borealis())` on an element: one on a page, for a
first page, a cover or an empty place, and not under text to read.

These open over the page, from a handler: `open_confirm(ui, Confirm::new("Delete it?", "Delete", |ui| …).danger())` `open_dialog(ui, el)` `open_menu(ui, at, menu)` `open_menu_under(ui, button, menu)` `open_palette(ui, menu, hint)`
`open_popover(ui, owner, el)` `open_drawer(ui, DrawerSide::Left, el)`, and `theme.toasts()`, which you make once and clone: `toasts.show(ui, "Saved")`,
or `toasts.add(ui, Toast::new("Not sent").tone(Tone::Danger))`, and `toasts.task(ui, "Sending")` for what goes on. `open_pictures(ui, pictures, at, options)` shows
pictures large, and `open_tour(ui, steps, options, |ui, is_done| …)` goes through the page part by part.

Texts that move, for one or two places on a page: `reveal_text("Hello", Reveal::Focus)` `decode_text(value)` `stream_text(value)` for the
answer of a language model `shimmer_text("Thinking…")` `morph_text(value)` `morph_code("rust", value)` `lens_text("Hello")`. At the
pointer: `pointer_ring(page)` `pointer_trail(page)` `press_burst(page)` around a page, `lit_card(content)` and `leaning(button)`.
`confetti(page, bursts)` around a page flies each time that the number grows, for the end of something long.
An effect of your own is `text("…").letter_effect(|letter| …)`.

Those that hold a state (a checkbox, a slider, tabs, a progress bar) take a plain value, or a `Value` that the app reads and
sets later. A `Value`
outlives its widget: the next one built from it shows the same. `Value::set` and `ui.set_input_text` do not call `on_change`:
that tells only of what the user did.

A table and a tree also have several selected rows (`on_select_rows`, `on_select_items`), icons (`Table::icon`, `TreeItem::icon`)
and rows that the user drags (`on_move`). A menu has submenus (`Menu::submenu`) and check marks (`MenuItem::checked_when`).

Not there: cells of a table that are widgets or that are edited, and two axes or a zoom in a chart. Nor does the system say when light turns to dark while the app runs: read
`dark_appearance()` at the start. Say so when someone asks for one of these.

## A page that looks right

- Take every colour from the `Theme`: `background`, `surface`, `border`, `text`, `muted`, `accent`, `on_accent`, `danger`, `warning`,
  `success`.
- One `primary_button` in a view. Space in steps of 4: 8 between things that belong together, 16 to 24 between groups and at the
  edge.
- Give `min_size` in `WindowOptions`, and look at a picture of that size too.
- An empty list says what to do: `empty_state`. `.disabled(true)` for what cannot be pressed now.
- What looks like a button and is a `div` needs `.role(Role::Button)`, `.access_label(…)`, `.focusable()` and
  `.focus_ring(t.focus, 2., 0.)`. The widgets have them.

## Before you say it is done

`cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`, and pictures in light and dark that you looked at.
