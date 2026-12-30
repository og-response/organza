---
name: organza
description: Write native desktop apps in Rust with Organza, the GPU UI framework (crates organza, organza-desktop, organza-widgets). Has the way an app is built, every public name with its signature, tested recipes, a starter project, and how to look at your own window as a picture. Use when a project depends on organza, or when someone wants a native Rust app, window or widget made with Organza.
---

# Organza

A native UI framework for macOS, Windows and Linux, and new, for a browser, iOS and Android. You build a tree of nodes **once**. After that you change single nodes with
setters, and only those are drawn again. There is no view function that runs again, no diff, no macro and no signal.

In this folder, or under the same address if you read this on the web:

- `references/api.md`: every public name with its signature and one sentence. **If it is not there, it does not exist.**
  Search it, do not read it whole: `grep -n "scroll" references/api.md`.
- `references/recipes.md`: 26 whole pieces that compile: panes, form, dialog, menu, list with search, long list, table, tree,
  number, date and combobox, command palette, thread, loading a file, timer, chart, tabs, toasts, popover and drawer, a card
  with people and what to show when there is none.
- `assets/starter/`: a small finished app with a model, a page, tests and `--shot`. Copy it to begin a new one. Its `Cargo.toml`
  takes Organza from GitHub; if the project already names the crates another way, keep that.

## How to work

1. New app: copy `assets/starter`, rename it, and replace the model first, then the page. In an app that exists, find its
   `sync` or its slots first.
2. Look for the piece in `recipes.md`. For each other method you want, `grep` its name in `api.md` before you write it. Names
   are near those of Tailwind and GPUI, but not all of them exist.
3. `cargo check` after each part, not at the end.
4. **Look at the window.** `cargo run -- --shot out.png` draws the page without a window; open the picture and look at it. Do
   it again with `--dark`, and with the longest and the emptiest content.
5. Test what happens on a click with `FakeText` (last recipe): no window, no GPU, a few milliseconds.

## The shape of an app

```rust
use std::cell::RefCell;
use std::rc::Rc;

use organza::{Slot, Ui, div, text};
use organza_desktop::WindowOptions;
use organza_widgets::Theme;

#[derive(Clone)]
struct Page {
    count: Rc<RefCell<i32>>, // the data
    theme: Theme,
    label: Slot, // a node that changes later
}

impl Page {
    fn mount(&self, ui: &mut Ui) {
        let (t, page) = (&self.theme, self.clone());
        let add = t.primary_button("Add one").on_click(move |ui, _| {
            *page.count.borrow_mut() += 1;
            page.sync(ui);
        });
        let label = text("").text_size(32.).text_color(t.text).slot(&self.label);
        let body = div().size_full().bg(t.background).flex_col().items_center().justify_center().gap(16.);
        ui.append(ui.root(), body.child(label).child(add));
        self.sync(ui);
    }

    /// Makes the page show the data.
    fn sync(&self, ui: &mut Ui) {
        if let Some(id) = self.label.get() {
            ui.set_text(id, &self.count.borrow().to_string());
        }
    }
}

fn main() {
    let theme = if organza_desktop::dark_appearance() { Theme::dark() } else { Theme::light() };
    let options = WindowOptions { title: "Counter".into(), width: 320., height: 200., clear: theme.background, ..Default::default() };
    organza_desktop::run(options, move |ui| {
        Page { count: Rc::default(), theme, label: Slot::default() }.mount(ui);
        Box::new(()) // or your own `impl App`, for keys that no node took and work before each frame
    });
}
```

- **Data** lives in `Rc<RefCell<…>>` in a `Page` that you clone into each handler. Keep the model in a file of its own that
  knows nothing of windows.
- **A `Slot`** gets the id of a node when it is mounted. Give one to each node that changes: `.slot(&self.label)`, then
  `self.label.get()`.
- **Change the data, then call `sync`.** Nothing on the screen changes by itself.
- **A list** of up to 200 rows: `ui.clear_children(list)`, then `ui.append` for each row. Longer: `VirtualGrid`. A part of the
  page that looks quite different for other data, such as a form for the chosen thing, is built again the same way.
- **To show or hide** a node that stays: `ui.set_style(id, |s| s.display = Display::None)`, and `Display::Flex` or `Block` again
  (`organza::style::Display`).
- **Icons** are added to the `Ui` once: `let star = ui.add_icon(…)` in `mount`, before the page is built. Keep the `IconId`.
- **Handlers** get `&mut Ui` and the id of the node: `|ui, id|`.

## What goes wrong most often

| You see | Why | Do |
| --- | --- | --- |
| `expected f32, found integer` | lengths are `f32` | `.gap(8.)`, not `.gap(8)` |
| The data changed, the window did not | no setter was called | end each change with `sync(ui)` |
| A `VirtualGrid` shows old data | it fills a cell only when it moves | `grid.set_count(count)` after each change, also to the same count |
| `already borrowed` panic | a `borrow_mut()` lives while `sync` borrows again | end the borrow first: `let ok = self.data.borrow_mut().add(x);`, then `sync` |
| `closure may outlive` or a moved value | a handler is `'static` | `let page = self.clone();` before it, and `move` |
| Children lie under each other, `gap` does nothing | `div()` is a block, as in CSS | `.flex_col()` or `.flex_row()` first |
| A list does not scroll, or pushes the rest out | its height is not limited | `.flex_1().min_h_0()` on the scroll area, in a `flex_col` of a fixed height |
| Long text pushes its neighbours out | a flex child is at least as wide as its content | `.flex_1().min_w_0().truncate()` |
| Black text on a dark page | `text()` takes no colour from the theme | `.text_color(t.text)` on each text, or once on the node around them |
| Text is too large or too small | a text is 16 points unless it says so | `.text_size(t.text_size)` |
| A text field stays narrow | widgets have a width of their own | `.w_full()` or `.flex_1()` after it |
| `.text_color(…)` on a button does nothing | its label has a colour of its own | `Theme { text: t.danger, ..t.clone() }.button(…)` |
| The chosen row loses its colour under the pointer | `hover_bg` covers it | no `hover_bg` on the chosen row |
| A disabled button looks as before | `disabled` changes what it does, not its look | `.disabled(true).opacity(0.5)` |
| The keyboard focus is lost after a click in a list | the row was built again | `ui.focus_visible(new_row)` if `ui.used_keyboard()` |
| A new `Theme` changes nothing | a widget keeps the colours it was made with | build the page again |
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
none: a later child lies on top, and what is above the whole page is `ui.open_overlay`.

There is **no method for margins**: use `gap` and padding. A colour is `rgb(0x2743d6)`, with alpha `rgba(0x2743d680)` or
`c.opacity(0.5)`.

## Widgets

All are methods of `Theme` and give an `El`, so size, place and handlers chain on them. Their colours come from the theme only:
`button` `primary_button` `icon_button` `text_field` `text_area` `number_field` `checkbox` `switch` `radio_group` `segmented`
`slider` `select` `combobox` `date_picker` `calendar` `tabs` `accordion` `disclosure` `split_row` `split_column` `card` `group_box`
`divider` `avatar` `badge` `key_cap` `callout` `progress` `meter` `spinner` `skeleton` `empty_state` `tooltip` `scroll_area`.
`table` and `tree` give a handle: put its `.el()` on the page **with a height**, and keep the handle to `select` or `refresh`.
These open over the page, from a handler: `open_dialog(ui, el)` `open_menu(ui, at, menu)` `open_palette(ui, menu, hint)`
`open_popover(ui, owner, el)` `open_drawer(ui, DrawerSide::Left, el)`, and `theme.toasts()`, which you make once and clone: `toasts.show(ui, "Saved")`.

Those that hold a state (a checkbox, a slider, tabs, a progress bar) take a plain value, or a `Value` that the app reads and
sets later. A `Value`
outlives its widget: the next one built from it shows the same. `Value::set` and `ui.set_input_text` do not call `on_change`:
that tells only of what the user did.

Not there: time fields, a colour picker, cells of a table that are widgets or that are edited, selecting several rows, dragging
the items of a tree, charts, a code editor, submenus, a second window, a web, iOS or Android version.
Nor does the system say when light turns to dark while the app runs: read
`dark_appearance()` at the start. Say so when someone asks for one of these.

## A page that looks right

- Take every colour from the `Theme`: `background`, `surface`, `border`, `text`, `muted`, `accent`, `on_accent`, `danger`, `warning`,
  `success`.
- One `primary_button` in a view. Space in steps of 4: 8 between things that belong together, 16 to 24 between groups and at the
  edge.
- Give `min_size` in `WindowOptions`, and look at a picture of that size too.
- An empty list says what to do: `empty_state`. `.disabled(true).opacity(0.5)` for what cannot be pressed now.
- What looks like a button and is a `div` needs `.role(Role::Button)`, `.access_label(…)`, `.focusable()` and
  `.focus_ring(t.focus, 2., 0.)`. The widgets have them.

## Before you say it is done

`cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`, and pictures in light and dark that you looked at.
