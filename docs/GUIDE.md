# Organza guide

This guide makes a first app, then shows each feature with a short example.
Each example is a whole function or program that compiles against this
repository. Sizes are in logical pixels.

The examples use these crates:

- `organza`: nodes, styles, text, input, and the `Ui` that holds them.
- `organza-desktop`: the window that runs an `App` on Windows, Linux and macOS, and `Headless`.
  It is `organza-windows`, `organza-linux` or `organza-macos`, whichever is the system's. A few examples
  name `organza-macos`, for what `organza-desktop` does not pass on.
  The same program runs [in a browser](#in-a-browser), [on iOS](#on-ios) and [on Android](#on-android).
  On Linux it runs in CI with a software GPU and was not yet tried with a real one.
- `organza-widgets`: buttons, fields and other widgets, drawn from a `Theme`.
- `organza-markdown`: Markdown as selectable text, also while it streams in.
- `organza-files`: a folder of the disk as a sorted list, its changes, and changes to it.
- `organza-terminal`: [a terminal](#a-terminal), in which a program such as the shell of the user runs.
- `organza-reload`: shows [a change of the code in the running app](#change-the-code-while-the-app-runs).
- `organza-devtools`: [an inspector, and a way for an AI agent to use the running app](#tools-for-a-running-app).

## Your first app

### 1. Set up the project

```sh
cargo new hello
cd hello
cargo add organza organza-desktop organza-widgets
```

Organza needs Rust 1.90 or newer. What each system has to have is in the [README](../README.md#requirements).

### 2. Open an empty window

```rust
use organza::{Ui, div, rgb};
use organza_desktop::WindowOptions;

fn main() {
    let options = WindowOptions { title: "Hello".into(), width: 320., height: 200., ..Default::default() };
    organza_desktop::run(options, |ui: &mut Ui| {
        ui.append(ui.root(), div().size_full().bg(rgb(0xf8fafc)));
        Box::new(())
    });
}
```

`run` opens the window and calls the closure once, with the empty root. The
closure builds the page and returns the app. `run` never returns.

### 3. Add text

```rust
use organza::{Ui, div, rgb, text};
use organza_desktop::WindowOptions;

fn main() {
    let options = WindowOptions { title: "Hello".into(), width: 320., height: 200., ..Default::default() };
    organza_desktop::run(options, |ui: &mut Ui| {
        let page = div()
            .size_full()
            .flex_col()
            .items_center()
            .justify_center()
            .child(text("Hello, Organza").text_size(24.).text_color(rgb(0x0f172a)));
        ui.append(ui.root(), page);
        Box::new(())
    });
}
```

A node is a builder called `El`. `div()` makes a box, `text(...)` makes a text
leaf, and `.child(...)` adds a child. `append` mounts the tree under a parent
and returns the new node's `NodeId`.

### 4. Add a button

```rust
use organza::{Ui, div};
use organza_desktop::WindowOptions;
use organza_widgets::Theme;

fn main() {
    let theme = Theme::light();
    let options = WindowOptions { title: "Hello".into(), width: 320., height: 200., clear: theme.background, ..Default::default() };
    organza_desktop::run(options, move |ui: &mut Ui| {
        let page = div()
            .size_full()
            .flex_col()
            .items_center()
            .justify_center()
            .child(theme.primary_button("Say hi").on_click(|_, _| println!("hi")));
        ui.append(ui.root(), page);
        Box::new(())
    });
}
```

### 5. Keep state

A handler is a closure that receives the `Ui` and the node it ran on. It cannot
borrow the app, so it shares state through `Rc`, and it changes the tree by
the node's `Slot`. A `Slot` takes the `NodeId` of a node when it mounts.

```rust
use std::cell::Cell;
use std::rc::Rc;

use organza::{Slot, Ui, div, text};
use organza_desktop::WindowOptions;
use organza_widgets::Theme;

fn main() {
    let theme = Theme::light();
    let options = WindowOptions { title: "Counter".into(), width: 320., height: 200., clear: theme.background, ..Default::default() };
    organza_desktop::run(options, move |ui: &mut Ui| {
        let count = Rc::new(Cell::new(0));
        let label = Slot::default();
        let page = div()
            .size_full()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(16.)
            .child(text("0").text_size(32.).text_color(theme.text).slot(&label))
            .child(theme.button("Add one").on_click(move |ui, _| {
                count.set(count.get() + 1);
                if let Some(id) = label.get() {
                    ui.set_text(id, &count.get().to_string());
                }
            }));
        ui.append(ui.root(), page);
        Box::new(())
    });
}
```

A `Slot` is cheap to clone. It is `None` only until its node mounts. It is not
cleared when the node is removed, so an old id can stay in it. Setters ignore a
stale id, so a setter on a removed node does nothing.

A handler may remove its own node, or rebuild the list it is in. Organza takes the
handler out while it runs, and puts it back only if its node is still live. The
to-do example in `crates/organza-macos/examples/todo.rs` rebuilds its list from
inside the Delete and checkbox handlers.

A node may get more than one slot: each `slot` call adds one, and every slot
gets the id. A node may also get more than one handler of each kind. Calling
`on_click`, `on_press`, `on_any_press`, `on_scroll`, `on_scroll_metrics`, `on_hover`, `on_move`, `on_focus_visible`, `on_drag`,
`on_key` or `on_wheel` again adds a handler, and all of them run in the order they were added.
For `on_key` and `on_press`, the first handler that returns true stops the later ones. For
`on_wheel`, all of them run, and the wheel then goes on as described under
[Input and focus](#input-and-focus). A later handler does not run once an earlier
one has removed the node. `Ui::set_on_click` and `Ui::set_on_scroll` replace all
the handlers of their kind.

## A page that follows from its state

A counter that names its label and changes it is short. A page on which many parts depend on the same data is easier to get
right with a `View`: you describe the page for a state, handlers change the state, and Organza finds the nodes that differ.

```rust
use organza::{El, View, div, text};
use organza_desktop::WindowOptions;
use organza_widgets::Theme;

#[derive(Default)]
struct State {
    count: i32,
    twice: bool,
}

fn draw(state: &State, view: &View<State>) -> El {
    let theme = Theme::light();
    let add = view.on(|s: &mut State| s.count += if s.twice { 2 } else { 1 });
    div()
        .size_full()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(16.)
        .child(text(state.count.to_string()).text_size(32.).text_color(theme.text))
        .child(theme.button(if state.twice { "Add two" } else { "Add one" }).on_click(add))
        .child(theme.checkbox("Two at once", state.twice, view.on_value(|s: &mut State, on| s.twice = on)))
}

fn main() {
    let options = WindowOptions { title: "Counter".into(), width: 320., height: 200., ..Default::default() };
    organza_desktop::run(options, |ui| {
        ui.append(ui.root(), View::new(State::default(), draw).el());
        Box::new(())
    });
}
```

`View::el` is the element to put into a page. Handlers come from the view that `draw` gets:

| | For | Example |
| --- | --- | --- |
| `view.on(\|s\| …)` | `on_click` and what else says no more than that it happened | `.on_click(view.on(\|s: &mut State\| s.count += 1))` |
| `view.on_value(\|s, value\| …)` | the `on_change` of a widget | `theme.slider(s.volume, view.on_value(\|s: &mut State, v\| s.volume = v))` |
| `view.on_text(\|s, text\| …)` | `on_change` and `on_submit` of a text input | `.on_change(view.on_text(\|s: &mut State, t\| s.name = t.into()))` |
| `view.update(ui, \|s\| …)` | any other place, such as a timer or `on_main` | `view.update(ui, \|s\| s.files = files)` |

`View::read` reads the state. The changes are shown before the next frame or event, and many changes in a row draw the page
once. A page of 1000 nodes is described and compared in 0.1 to 0.15 ms on an M5 Max, and then only the nodes that differ
are laid out and painted.

What stays when the page is drawn again:

- **A node is the same node** as long as its kind and place among its siblings are the same. It keeps its focus, its
  scroll position and its running transitions. Give the rows of a list a `key`, so that they stay the same when rows come,
  go or move: `div().key(file.id)`.
- **What the user did to a widget** stays until the state says another value: the pages of `theme.tabs(…, 0, |_, _| {})` turn
  without a field in the state. If `on_change` changes the state, then the state has the last word: the widget shows what
  `draw` says, also if that is not what the user chose. The same holds for a text input, so a field that takes capitals only
  is `view.on_text(|s, t| s.code = t.to_uppercase())`. Its caret stays where it was.
- **What a handler changed by hand**, with `ui.set_bg` for example, stays until the description of that part changes.

Good to know:

- A `View` may be a part of a page, and may hold others: a change draws only the view whose state changed. That is the
  way to keep a part that changes often apart from a large page.
- Style the element that `draw` returns. `View::el` takes only a `slot` and a `key`.
- A view belongs to the page of one window. For two windows make two views that share their data in an `Rc`.
- Make a handle such as `theme.toasts()` once, outside of `draw`, and clone it in. A `theme.table` or `theme.tree` may be made
  in `draw`: it keeps the selection, the widths and its place, and shows the new rows. Make one that the app keeps, such as
  one for each tab, outside of `draw`: then each has its own.
- For 100,000 rows use a [list](#lists), a table or a tree. `draw` describes everything that it returns.

A widget of your own that remembers something, such as whether it is open, keeps it in a `Local`. The state of the page need
not know about it:

```rust
use organza::style::Display;
use organza::{El, Local, Slot, Ui, div, text};
use organza_widgets::Theme;

fn details(theme: &Theme, title: &str, body: &str) -> El {
    let (open, line) = (Local::new(false), Slot::default());
    let toggle = {
        let (open, line) = (open.clone(), line.clone());
        move |ui: &mut Ui, _| {
            open.set(!open.get());
            if let Some(line) = line.get() {
                ui.set_style(line, |s| s.display = if open.get() { Display::Block } else { Display::None });
            }
        }
    };
    let body = text(body).text_color(theme.muted).slot(&line).hidden();
    div().local(&open).flex_col().child(theme.button(title).on_click(toggle)).child(body)
}
```

`Local` goes on as long as it starts at the same value. A widget with more state implements `Lasting` and uses `Local::of`: it
is told of each new description, and may close what it has opened when it is gone.

### Change the code while the app runs

Make the page with `organza_reload::view!` where `View::new` would stand, and start the app with `cargo run`. Each time you save
a change of the code, the open window shows it a moment later. The state stays: the count is what it was, the open tab is still
open, and the text in a field is still there.

```rust
use organza::{El, View, div, text};
use organza_desktop::WindowOptions;
use organza_widgets::Theme;

#[derive(Default)]
struct State {
    count: i32,
}

fn draw(state: &State, view: &View<State>) -> El {
    let add = Theme::light().button("Add one").on_click(view.on(|s: &mut State| s.count += 1));
    div().p(24.).flex_col().gap(12.).child(text(format!("Clicks: {}", state.count))).child(add)
}

fn main() {
    organza_desktop::run(WindowOptions::default(), |ui| {
        let page = organza_reload::view!(ui, State::default(), draw);
        ui.append(ui.root(), page.el());
        Box::new(())
    });
}
```

`cargo run -p organza-reload --example counter` is such a page to try it with. What happens after a change:

| You change | What you see |
| --- | --- |
| What `draw` or a function that it calls describes, a colour, a size, a text, what a handler does | The page is drawn by the new code. Only the nodes that differ are changed |
| A `struct`, an `enum`, a `trait`, a macro, or a constant in one of them | The app starts again by itself: the state in the memory has the shape of the old type, which the new code could not read |
| `Cargo.toml` or `Cargo.lock` | The app starts again by itself |
| Something that does not compile | The error in the terminal, as from `cargo run`. The page stays |
| Something that makes `draw` panic | The message in place of the page, until you repair it |
| `main`, or what your `App` did at the start | Nothing until you start the app again: that code ran already |

A small app takes 0.4 seconds from the saved file to the page on an M5 Max, most of it in the compiler and the linker.

Good to know:

- Cargo builds the changed app as a library, in `target/organza-reload`, and the running program loads it. That folder is
  filled when the app starts, which takes as long as a first build and needs as much of the disk.
- Name each `draw` function in one `view!` only. Several windows may show the page of that one place.
- What started before goes on with the old code: a thread, a timer, a dialog that is open. The handlers of the page are new.
- A `static` of your app starts anew in the new code. The old code keeps its own.
- An app with a [global allocator of its own](#an-allocator-on-windows) starts again after each change.
- For `cargo run --features glass`, also set `ORGANZA_RELOAD_ARGS="--features glass"`. `ORGANZA_RELOAD=0` turns all of it off.
- On Windows the prompt of the terminal is back when the app started again, because the program that Cargo had started has
  ended. The app goes on writing there.
- A release build, a test, a phone and a browser get `View::new` and nothing else.

## Layout

A node lays out its children as a block by default. `flex`, `flex_row` and
`flex_col` make it a flex container, and then `gap` and the alignment builders
apply to its children.

`El::style` and `Ui::set_style` give the whole `organza::style::Style`, with a
field for each CSS property that Organza knows. Use them for what has no
builder, such as a percent or an automatic margin:

```rust
use organza::style::{Dimension, LengthPercentageAuto};
use organza::{El, div};

fn half_at_the_right() -> El {
    div().h(20.).style(|s| {
        s.size.width = Dimension::Percent(0.5);
        s.margin.left = LengthPercentageAuto::Auto;
    })
}
```

```rust
use organza::{FONT_SEMIBOLD, Ui, div, rgb, text};

fn card(ui: &mut Ui) {
    let card = div()
        .w(320.)
        .p(16.)
        .gap(8.)
        .flex_col()
        .rounded(12.)
        .bg(rgb(0xffffff))
        .border(1.)
        .border_color(rgb(0xe2e8f0))
        .child(text("Inbox").text_size(18.).font_weight(FONT_SEMIBOLD))
        .child(div().flex_row().justify_between().items_center().child(text("3 unread")).child(text("Now")));
    ui.append(ui.root(), div().size_full().flex_col().items_center().justify_center().child(card));
}
```

Use `size_full` to fill the parent, `w_full` or `h(...)` for one side, `flex_1`
to share the free space, `absolute` with `left`, `top` and the rest to place a
node outside the flow, and `overflow_hidden` to clip the content. Use
`overflow_y_scroll`, `overflow_x_scroll` or `overflow_scroll` (both ways) to
scroll it.

### Grid

`grid_cols(n)` and `grid_columns(tracks)` make a node a grid, with columns
of a `Track`: `Px` for pixels, `Fr` for a share of the free space, and `Auto`
for the width of its content. `grid_rows` sets the first rows, and the rows
after them are `Auto`. A child takes one cell. `col_span` and `row_span` let it
take more (a `row_span` is at most 1000), and `col_start` puts it in a column, counted from 1. Children fill
their cells in order, left to right, then to the next row.

```rust
use organza::{Track, Ui, div, rgb, text};

fn dashboard(ui: &mut Ui) {
    let page = div()
        .size_full()
        .gap(12.)
        .grid_columns([Track::Px(200.), Track::Fr(1.), Track::Fr(1.)])
        .grid_rows([Track::Px(80.)])
        .child(div().row_span(3).bg(rgb(0xf1f5f9)).child(text("Menu")))
        .child(div().col_span(2).bg(rgb(0xe2e8f0)).child(text("Totals")))
        .child(div().bg(rgb(0xdbeafe)).child(text("Sales")))
        .child(div().bg(rgb(0xdcfce7)).child(text("Stock")))
        .child(div().col_span(2).bg(rgb(0xfef3c7)).child(text("Orders")));
    ui.append(ui.root(), page);
}
```

A narrow window can change the columns with `Ui::set_grid_columns`. In
`Ui::set_style`, `Display::Flex` turns a grid into a flex container,
`Display::Block` makes it a grid again, and `Display::None` hides it. A child
stretches to its cell unless it has a size or an alignment: `items_start`,
`items_center` and `items_end` align the children in height, and the
`justify_items` and `justify_self` of the style (`El::style`) in width. Margins take room in the cell, and
auto margins take the room that is left. Gaps, padding, borders, sizes with
their minimum and maximum, and aspect ratios work as they do in CSS. An
absolute child takes no cell. Its place with no insets is the start of the
content box. A grid may scroll. Its first baseline is that of the first child
of the first row, and `items_baseline` acts as `items_start`.

By default the auto tracks share the room that is left in the grid, in equal
parts, as CSS does with `justify-content: normal`. A grid of 800 by 600 with
one auto column and empty children has a column of 800, and its auto rows share
the 600. This happens where the grid has a size, or a minimum size, on that
axis, and where no fraction track takes the room (a fraction below 1 leaves
some). A grid of no size takes the size of its content, so its auto tracks do
not grow. The `justify_content` of the style (`El::style`) places the
columns, and its `align_content` the rows: `START`, `END`, `CENTER`,
`SPACE_BETWEEN`, `SPACE_AROUND` and `SPACE_EVENLY` leave the auto tracks at
the size of their content and share the room as CSS does, and `STRETCH` acts
as the default. `justify_center`, `justify_end` and `justify_between` set the
columns. When the tracks are wider than the grid, `END` and `CENTER` let them overflow
at the start as CSS does, unless the alignment is `Safe`. The other values
start the tracks at the start.
A `Px` or `Fr` track that is NaN or infinite counts as 0.

Layout differs from WebKit in some rare mixes: a child with `aspect_ratio` and
`min`/`max` sizes or `align_self` stretch, a percent height in an auto row, a
child with a stated size in a grid narrower than its content, and a fraction
track below 1 in a grid of no height (WebKit gives such a track a smaller size
than the CSS text, by its fraction again).

## Text

`text(s)` is a leaf. Its style sets the size, weight, colour, line height,
alignment, italic, rules and wrapping. Weights are `FONT_MEDIUM`, `FONT_SEMIBOLD`
and `FONT_BOLD`, or any `u16`. On macOS a named family uses the face nearest to
the weight.

```rust
use organza::{FONT_BOLD, Ui, div, rgb, text};

fn samples(ui: &mut Ui) {
    let column = div()
        .flex_col()
        .gap(6.)
        .p(16.)
        .child(text("Plain text, 15 px").text_color(rgb(0x0f172a)))
        .child(text("Bold, 20 px").text_size(20.).font_weight(FONT_BOLD))
        .child(text("Numbers 1,234.00 line up").tabular_numbers())
        .child(text("A long line that wraps onto as many lines as the box needs.").w(240.).line_height(20.))
        .child(text("One line, cut at the edge").whitespace_nowrap().w(160.).overflow_hidden())
        .child(text("Two lines at most, then an ellipsis when text is left out").w(160.).line_clamp(2))
        .child(text("One line, ending in an ellipsis").truncate().w(160.))
        .child(text("Quarterly report, third draft.pdf").truncate_middle().w(160.))
        .child(text("Projects/2026/Reports/Spring").truncate_start().w(160.))
        .child(text("Centred in its box").text_center().w(240.))
        .child(text("Right, in italic").text_right().italic().w(240.))
        .child(text("Underlined and struck through").underline().line_through())
        .child(text("SPACED HEADING").text_size(11.).letter_spacing(11. * 0.08));
    ui.append(ui.root(), column);
}
```

`line_clamp(n)` limits a text to `n` lines. When text is left out, the last line
ends in `…`. `truncate()` is `line_clamp(1)`. The limit is a text style, so the texts
under an element inherit it, as they inherit `whitespace_nowrap`, and a nearer
setting wins. A text input ignores it. `line_clamp(0)` takes the limit away.

`truncate_middle()` keeps a text on one line and puts the `…` in its middle, so its
start and its end are both in view. Use it for texts that differ at their end: a path,
a number, a name with an ending. The two parts are about as wide as each other. A
selection or a copy that spans the `…` holds the text it stands for. A text with a
newline in it is cut at its end.

`text_left()`, `text_center()` and `text_right()` place each line in the text's
box: a centred or right-aligned line moves inside the box, and the box keeps its
size. `italic()` uses the italic face of the font. A family with no italic face
is drawn upright. `underline()` and `line_through()` put a rule under or through
each line, in the text's colour. These are text styles too: the texts under an
element inherit them, and a nearer alignment wins. A text input ignores the
alignment and the rules, and takes the italic.

`letter_spacing(px)` adds space after each character. It is in logical pixels,
as every number of an element is. A design that gives it in `em` multiplies by
the text size: `0.08em` at 11 px is `11. * 0.08`. The texts under an element
inherit the length, as in CSS, so a larger text inside gets the same pixels and
not a larger share. `letter_spacing(0.)` takes it away, and a negative value sets
the characters closer, until they meet. The space counts in the width of the
text, after its last character too, so wrapping, the ellipsis, the caret and
the selection follow it. Spaced text has no ligatures. Do not space a script
whose letters join, such as Arabic: the joins would break.

The shaping of a string is cached. Glyphs live in an atlas that grows as it
fills, and starts over when it is full at its largest size. A text change on a
single line whose width stays the same costs no layout (see
[What costs what](#what-costs-what)). Digits that change in a counter keep their
width with `tabular_numbers()`.

### Text in the colours of a gradient

`text_gradient(degrees, from, to)` fills the letters of a text with a linear gradient, as CSS
does with `background-clip: text`. It fills an icon in the same way. The angle is that of
`bg_gradient`: 90 runs to the right.

```rust
use organza::{El, div, rgb, text};

fn heading() -> El {
    let words = text("Hello").text_size(40.).font_weight(700).text_gradient(90., rgb(0x5b2be0), rgb(0xe0457b));
    div().flex_col().items_start().child(words)
}
```

The gradient runs over the box of the text. In a column a text is as wide as the column, so the
letters may show only the first part of the gradient: `items_start` on the parent makes
the box as wide as the words. Emoji and spans with a colour of their own keep their colours. An
element that is not a text or an icon passes nothing on: set the gradient on the text itself.

### Letters that move

`letter_effect` draws a text letter by letter, each as a closure says: moved, scaled, faded, blurred, in one colour or two, or
as another letter. The text stays one node, which is wrapped, selected and read as any other, and its layout does not change.
The closure runs when the text is drawn: call `Ui::repaint` when what it reads has changed, as an animation does.

```rust
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::{Curve, El, Timing, text};

/// The letters roll as a wave, one after the other.
fn wave() -> El {
    let turn = Rc::new(Cell::new(0.));
    let now = turn.clone();
    text("Hello")
        .text_size(40.)
        .letter_effect(move |letter| {
            let behind = letter.index as f32 / letter.count as f32;
            letter.translate.y = ((now.get() - behind) * std::f32::consts::TAU).sin() * 4.;
        })
        .animate_loop(Timing::ease(Duration::from_secs(2), Curve::Linear), move |ui, id, t| {
            turn.set(t);
            ui.repaint(id);
        })
}
```

A `Letter` says its number, its offset in the text, its line and its place in the box of the text. A letter with an accent, or
several that the font draws as one, are one `Letter`. A text without an effect is drawn as before. One with an effect is
drawn anew as a whole at each repaint, which suits a title and not a page of text, and a letter that is blurred costs as much as
twenty. [Ready effects](#texts-that-move) are in `organza-widgets`.

## Rich text

`rich_text(spans)` is one text leaf whose parts have their own styles. Each
span is a string, and sets only what it names: `font_weight`, `italic`,
`font_family`, `tabular_numbers`, `text_color`, `bg`, `underline` and
`line_through`. What a span does not set comes from the text's style, so a
colour set on the leaf reaches every span without its own. A span has no size:
the paragraph has one size and one line height.

```rust
use organza::{FONT_BOLD, Ui, div, rgb, rich_text, span, text};

fn paragraph(ui: &mut Ui) {
    let line = rich_text([
        span("Plain, "),
        span("bold").font_weight(FONT_BOLD),
        span(", "),
        span("red").text_color(rgb(0xdc2626)),
        span(" and "),
        span("highlighted").bg(rgb(0xfde68a)),
        span(" words."),
    ])
    .text_size(16.)
    .w(240.);
    let code = rich_text(["Call ", "set_text"]).font_family("Menlo");
    ui.append(ui.root(), div().flex_col().gap(8.).child(line).child(text("Plain text is still text.")).child(code));
}
```

The text is the spans joined in order. It wraps, aligns and takes a line
limit like any text. A rich text whose spans set nothing is drawn exactly as
the same string in `text()`. A background covers the glyphs of its span on each
line, and the spaces that hang at the end of a wrapped line are not covered.
`Ui::set_rich_text(id, spans)` replaces the text and the styles, and
`Ui::set_text` makes a rich text plain again.

`Span::link()` makes a span clickable, and `on_span_click(f)` on the text gets
the click: `f(ui, id, i)` runs with the index `i` of the span in the list given
to `rich_text` or `set_rich_text`. A click is a press and a release over the
same link. A link covers its glyphs on each line, over the full height of the
line, so it is right for wrapped, aligned, clamped and scaled text. The gap
after the last glyph of a line, the cut part of a clamped text and its ellipsis
are not links. A link changes no style: add `underline()` and a colour to show
it. The pointer is a hand over a link, and the text's own cursor elsewhere. A
click on a link calls `on_span_click` instead of `on_click` of the text and its
ancestors. A press whose spans changed before the release, also only in colour, does
not call `on_span_click`. Then, and when the release is on another link,
`on_click` runs as for any other press. Links are for the mouse: the keyboard does not reach them yet.

```rust
use organza::{Ui, rich_text, span};

fn terms() -> organza::El {
    rich_text([span("I accept the "), span("terms").link().underline()]).on_span_click(|ui: &mut Ui, id, i| {
        assert_eq!(i, 1);
        ui.set_text(id, "Accepted.");
    })
}
```

## Selecting text

`El::selectable` lets the user select the text in an element with the mouse and
copy it. A drag runs across all the texts in it, in tree order. A double press
selects a word, a triple press a paragraph. Copied texts are joined with a
newline, or with a tab where they stand side by side. Labels of nodes that take
clicks and text inputs are left out, and so is what `El::unselectable` marks.

```rust
use organza::{El, div, text};

fn answer() -> El {
    div()
        .flex_col()
        .selectable()
        .child(div().unselectable().child(text("rust")))
        .child(text("fn main() {}"))
        .child(text("The program does nothing."))
}
```

Once some of it is selected and no text input has the focus, Command-C copies it
and Command-A selects the rest, or Control-C (also Control-Insert) and Control-A off macOS. `Ui::selected_text` reads the selection,
`Ui::select_text` selects all the text of a node, and
`Ui::clear_text_selection` ends it. `Ui::copy_text` puts any text on the
clipboard. The selection ends when a node that holds one of its ends is removed,
so in a `VirtualList` make each row selectable, not the list.

`El::selection_color` sets the fill behind the selected text of an element and
of what is in it, inputs included. Without one it is a blue at 30 %. The text is
drawn over it in its own colour, so give it a low alpha. A `Theme::text_field`
has the focus colour of its theme there.

## Markdown

`organza-markdown` draws Markdown: headings, paragraphs, lists, tasks, quotes,
tables, and code with colours and a copy button. `markdown` is for a source that
stays. `MarkdownView` is for one that grows, such as an answer that streams in:
`set` touches only the blocks that changed, so a selection above them stays.

```rust
use organza::{El, Ui};
use organza_markdown::{MarkdownStyle, MarkdownView};
use organza_widgets::Theme;

fn answer(theme: &Theme) -> (MarkdownView, El) {
    let style = MarkdownStyle::new(theme).on_link(|_, url| println!("open {url}"));
    let mut view = MarkdownView::new(style);
    let el = view.build("# Hello");
    (view, el)
}

fn more(view: &mut MarkdownView, ui: &mut Ui) {
    view.set(ui, "# Hello\n\nSome **bold** text.");
}
```

`on_link` gets the address as it is in the source. Check it before you open it:
a link can name a file or a program. HTML is shown as text, and an image as a link.

## State paints and transitions

A node has a base paint. Each state changes a few of its fields: hover changes
the background, border colour, text colour, scale, translation and shadows;
pressed changes the background, text colour, scale, translation and shadows;
focus changes the background, border colour, text colour, shadows and ring. `transition` eases the change over a duration, or springs with a
`Timing`.

```rust
use std::time::Duration;

use organza::{Ui, NodeId, div, rgb, text};

fn chip(label: &str) -> organza::El {
    div()
        .px(14.)
        .py(8.)
        .rounded(8.)
        .bg(rgb(0xe2e8f0))
        .border(2.)
        .border_color(rgb(0xe2e8f0))
        .hover_bg(rgb(0xcbd5e1))
        .active_bg(rgb(0x94a3b8))
        .active_scale(0.97)
        .focus_border_color(rgb(0x2563eb))
        .transition(Duration::from_millis(120))
        .child(text(label))
}

fn fade(ui: &mut Ui, id: NodeId) {
    ui.set_opacity(id, 0.5);
}
```

Use `hover_bg`, `hover_bg_gradient`, `hover_border_color`, `hover_text_color`, `hover_scale`,
`hover_translate`, `hover_shadow` and `hover_shadows` for hover, `active_bg`, `active_bg_gradient`,
`active_border_color`, `active_text_color`, `active_scale`, `active_translate` and `active_shadows` for
pressed, and `focus_bg`, `focus_border_color`, `focus_text_color`,
`focus_shadow`, `focus_shadows` and `focus_ring` for focus. From code, `Ui::set_hover` changes the hover
refinement, `Ui::set_active` the pressed one, and `Ui::set_paint` changes any field of the base paint.

Two more say how a node looks while it cannot be used, `disabled_opacity`, and while what is in it is wrong,
`invalid_border_color`. See [Controls that are off](#controls-that-are-off) and [Forms](#forms).

### Text colour of a state

`hover_text_color`, `active_text_color` and `focus_text_color` are set on an
element, and the texts and icons inside inherit them, as they inherit
`text_color`. One with a colour of its own, or inside an element with one, keeps
that colour, and so does a text given one with `Ui::set_text_color`. The colour
eases with the `transition` of the element that sets it.

```rust
use std::time::Duration;

use organza::{El, IconId, div, icon, rgb, text};

fn menu_row(glyph: IconId, label: &str, shortcut: &str) -> El {
    div()
        .flex_row()
        .gap(8.)
        .text_color(rgb(0x94a3b8))
        .hover_text_color(rgb(0xffffff))
        .transition(Duration::from_millis(120))
        .child(icon(glyph).w(16.).h(16.))
        .child(text(label))
        .child(text(shortcut).text_color(rgb(0x64748b)))
}
```

Here the icon and the label turn white, and the shortcut keeps its grey.

### Shadows

`shadow(color, offset, blur, spread)` gives an element one shadow.
`shadows(list)` gives it several, in the order of CSS `box-shadow`: the first is
on top. `Shadow::new` takes the same four values, and `.inset()` puts the shadow
inside the box, on its fill and within its border.

```rust
use organza::{Color, El, Shadow, div, point, rgb};

fn card() -> El {
    div()
        .rounded(12.)
        .bg(rgb(0x1c1f26))
        .shadows([
            Shadow::new(Color::WHITE.opacity(0.035), point(0., 1.), 0., 0.).inset(),
            Shadow::new(Color::BLACK.opacity(0.3), point(0., 1.), 2., 0.),
            Shadow::new(Color::BLACK.opacity(0.25), point(0., 8.), 24., -4.),
        ])
        .hover_shadows([Shadow::new(Color::BLACK.opacity(0.5), point(0., 12.), 32., -4.)])
}
```

An inset shadow with no blur is sharp at every display scale: its offset and its
spread cover whole device pixels, rounded down but at least one, as a CSS border
does. One logical pixel is one device pixel at 100%, 125% and 150%, and two at
200%. It follows rounded corners. The border of an element with an inset shadow
is drawn at whole device pixels by the same rule, so that the shadow starts where
the border ends. The layout keeps the width that was set.

A state's list replaces the whole list of the element, and `hover_shadows([])`
takes the shadows away. In a transition the first outer shadow moves to the
first outer one and the second to the second, and the inset ones do the same
among themselves. One with no partner fades in or out.

Each shadow is one instance for the GPU, and a blurred one costs the most to
fill, so prefer two or three to ten on a large box.

### Frosted glass

`backdrop_blur(radius)` blurs what the page draws behind an element, in its box and its
rounded corners, as CSS `backdrop-filter: blur()` does. The element's own fill is drawn over
the blurred picture, so give it one that lets some of that through. Its children are sharp.

```rust
use organza::{El, div, rgba};

fn header(title: El) -> El {
    div()
        .absolute()
        .top(0.)
        .left(0.)
        .w_full()
        .h(56.)
        .backdrop_blur(16.)
        .bg(rgba(0xffffffb0))
        .child(title)
}
```

Put it after what lies under it: a header over a list comes after the list. Two that
overlap work, and the upper one blurs what the lower one shows. The radius is in logical
pixels, and it eases with a `transition` as other paint does. From code it is
`ui.set_paint(id, |p| p.backdrop_blur = 16.)`.

- The blur sees only what is inside the box. Nothing beside it bleeds in.
- It does not see what is behind the window. For that there is [`Glass::Window`](#system-glass).
- A frame with a blur costs the GPU a few passes more over the box, and nothing on the CPU
  worth a measure. When something moves behind the box, the whole box is drawn again. A page at rest
  draws no frames, with a blur or without one, and one without a blur holds no memory for it.
- Without a GPU, a blur over a whole window of 1280 by 800 took about 10 ms a frame on four cores. A radius
  from 8 device pixels up costs less than a smaller one, as it is blurred at a quarter of the size or less.

`cargo run -p organza-desktop --example glass` shows a list that scrolls under a header and a card.

### Moving backgrounds

`bg_shader(fill)` fills an element with what a shader draws, and that moves with the time. The crate `organza-shaders`
has twelve that are ready: `satin`, `borealis`, `bloom`, `pond`, `skylight`, `drift`, `mercury`, `terrain`, `strings`, `dune`,
`lagoon` and `mosaic`.

```rust
use organza::{El, div, rgb};
use organza_shaders::{borealis, bloom};

fn welcome(words: El) -> El {
    div().size_full().bg_shader(borealis().speed(0.6)).child(words)
}

fn cover() -> El {
    let warm = [rgb(0xff6a3d), rgb(0xffc371), rgb(0xe0457b), rgb(0x4a2be0)];
    div().w(320.).h(180.).rounded(16.).bg_shader(bloom().colors(warm).grain(0.3).max_fps(30.))
}
```

It lies over the background of the element and under its border and children, and is cut to the rounded corners. Opacity,
transforms and clips count for it as for any other paint. What can be changed:

| Method | What it does |
| --- | --- |
| `colors` | Four colours. The doc of each background says what they are for |
| `scale` | How large the shapes are |
| `strength` | How strong the effect is |
| `grain` | How much film grain lies over it, from 0 to 1 |
| `detail` | A number that each has a use of its own for |
| `speed` | How fast it goes. At 0 it stands still |
| `start` | The second it begins at, so that two of a kind differ |
| `follow_pointer` | Whether it answers to the pointer |
| `max_fps` | The most frames in a second |

With a `transition`, new colours and numbers of the same shader ease:
`ui.set_paint(id, |p| p.shader = Some(Box::new(borealis().strength(1.4))))`.

- A frame is drawn as long as any part of it is seen. Hidden, clear, scrolled out of view or in a window that nobody sees, it
  draws none, and goes on from where it was.
- It stands still with [reduced motion](#motion), at the time that `start` gives it.
- The GPU works out each pixel of the box in each frame, and no other pixel. A slow background looks the same at
  `max_fps(30.)`, for half the work or less. An app that saves the battery sets its `speed` to 0 when it is not in use.
- Without a GPU the processor does that work: a background over a whole window is then too much for it.
- Words on it need a colour that is far from all of its colours, or a [frosted glass](#frosted-glass) between.

The README of `organza-shaders` says how to write one of your own.
`cargo run -p organza-desktop --example backgrounds` shows all twelve.

## Motion

`transition` takes a duration, which eases with `Curve::Out`, or a `Timing`. A
`Timing::ease` takes a duration and a `Curve`: `Linear`, `In`, `Out`, `InOut`,
or `Bezier(x1, y1, x2, y2)` as a CSS `cubic-bezier`. A `Timing::spring` takes
the period of the spring and its bounce, from 0 (no overshoot) to 0.9. A spring
has no duration: it ends when it has settled, and it keeps its speed when a new
change replaces it.

```rust
use std::time::Duration;

use organza::{Curve, Timing, div, rgb};

fn card() -> organza::El {
    div()
        .w(120.)
        .h(40.)
        .bg(rgb(0x2563eb))
        .hover_scale(1.1)
        .transition(Timing::spring(Duration::from_millis(300), 0.3))
}

fn sheet() -> organza::El {
    div()
        .w(120.)
        .h(40.)
        .bg(rgb(0x0f172a))
        .transition(Timing::ease(Duration::from_millis(200), Curve::Bezier(0.2, 0., 0., 1.)))
}
```

A node that has a `transition` and `enter_from` starts from the paint that
`enter_from` makes, and moves to its own paint with the transition. The clock
starts at the first frame that draws the node, so a node built long before it
shows still enters. A node is drawn when neither it nor an ancestor is hidden,
and no ancestor shows opacity 0 or a scale of 0. Its own opacity and scale do
not count. A node scrolled out of view is drawn, so it enters while off screen.
A change of paint before that first frame keeps the enter waiting. The enter
does not change the image.

```rust
use std::time::Duration;

use organza::{Timing, div, point, rgb, text};

fn toast(message: &str) -> organza::El {
    div()
        .px(14.)
        .py(8.)
        .rounded(8.)
        .bg(rgb(0x0f172a))
        .transition(Timing::spring(Duration::from_millis(250), 0.2))
        .enter_from(|p| {
            p.opacity = 0.;
            p.transform.translate = point(0., 12.);
        })
        .child(text(message))
}
```

`Ui::animate` calls a function once a frame with the position of a timing, from
0 on the first frame to exactly 1 on the last. The call comes before layout, so
what it changes shows in that frame. `Ui::animate_loop` starts over at the end
of each round and goes on until `stop_animation`. A node has one timed animation,
and a new one replaces it. Removing the node ends it too. A hidden node's loop
goes on and keeps asking for frames, so stop it with `stop_animation`.
`El::animate` and `El::animate_loop` start one when the node is built. A widget of your own that moves something in the element it
gives to an app takes `El::animate_own` or `Ui::animate_own`: that runs beside the one of the app.

```rust
use std::time::Duration;

use organza::{Curve, NodeId, Timing, Ui};

fn fade_in(ui: &mut Ui, banner: NodeId) {
    ui.animate(banner, Duration::from_millis(300), |ui, id, t| ui.set_opacity(id, t));
}

fn start_pulse(ui: &mut Ui, dot: NodeId) {
    ui.animate_loop(dot, Timing::ease(Duration::from_millis(1800), Curve::Linear), |ui, id, t| {
        let there_and_back = 1. - (2. * t - 1.).abs();
        ui.set_opacity(id, 1. - 0.5 * there_and_back);
    });
}

fn stop_pulse(ui: &mut Ui, dot: NodeId) {
    ui.stop_animation(dot);
}
```

`rotate` turns a node about the centre of its box, in degrees clockwise, and
`Paint::transform` changes the angle later. A loading icon turns with a loop. The
curve is `Linear`, so that it does not slow down at the end of each round:

```rust
use std::time::Duration;

use organza::{Curve, El, IconId, Timing, icon};

fn loading(id: IconId) -> El {
    let round = Timing::ease(Duration::from_millis(900), Curve::Linear);
    icon(id).size(16.).animate_loop(round, |ui, id, t| ui.set_paint(id, |p| p.transform.rotate = 360. * t))
}

fn chevron(id: IconId, open: bool) -> El {
    icon(id).size(12.).rotate(if open { 90. } else { 0. }).transition(Duration::from_millis(150))
}
```

What a rotation does:

- Everything the node draws turns, and so do its children: fills, borders,
  shadows, gradients, images, icons, texts and canvases. Layout does not change,
  so a turned box can cover its neighbours. `Ui::drawn_bounds` is the upright box
  around it.
- The order is that of CSS's `translate`, `rotate` and `scale`: scaled and turned
  about the centre, then moved. An angle that is not finite counts as 0.
- An ease goes through the angles between: from 350 to 370 it turns by 20 degrees,
  and from 350 to 10 it turns back by 340.
- The pointer hits the node where it is drawn. `DragEvent::local` is in the
  node's own, unturned box.
- A node that clips or scrolls turns whole, with its cut. The wheel still scrolls it
  along its own axes: a list turned by 90 degrees moves sideways for a wheel turned down.
- What clips the node from outside stays as it is. One case is not exact: when a
  clipping node lies askew, and a node in it is turned once more by an angle that
  is not a quarter turn, the inner node is cut to the upright box, in its own
  frame, around that cut. It can show past the edge, and nothing that should show is cut.
- Turned text is smoothed as a picture, so at rest text reads best upright.
- The system's glass and the area of a text input that the system knows, such as the
  place of the candidate window, are the upright box around the node.
- It is not for the root, as `scale` is not.

### Depth

`pose` turns a node out of the page, and an eye in front of the page sees it: the far edge is
shorter than the near one. `hover_pose` and `active_pose` do it in a state, and `transition` eases it.

```rust
use std::time::Duration;

use organza::{El, Pose, Timing, div, rgb};

fn door() -> El {
    let open = Pose { turn_y: -50., eye: 800., ..Pose::FLAT };
    let door = div().w(160.).h(240.).rounded(12.).bg(rgb(0x2743d6));
    door.hover_pose(open).transition(Timing::spring(Duration::from_millis(500), 0.2))
}
```

- `turn_x` and `turn_y` are the angles of CSS's `rotateX` and `rotateY`, in degrees, `z` moves the node
  towards the eye, and `eye` is how far the eye is, as `perspective`. A near eye sees more of a change.
- `scale` and `rotate` come first, then the pose, then `translate`. Nodes with their centres at one place that
  `translate` moves apart are seen by one eye, as the cards of a ring.
- Everything in the node goes with it. Text and edges are drawn for each pixel, so they stay sharp and
  smooth, and a new pose draws no text again.
- The pointer finds the node where it is drawn, and `DragEvent::local` is in the node's own box.
- A node with a pose in a node with a pose is drawn onto the plane of the outer one, as on a sheet of paper.
- A node that is turned away is drawn mirrored. Hide it, or show another one, once it is past 90 degrees.
- It is not for the root.

Nodes in depth are drawn in tree order, however far away they are. `z_index` changes which of the children of a
node is on top, and the pointer finds that one. `Ui::set_z_index` changes it later, also in each frame of
an animation. Layout, Tab and screen readers keep tree order.

`on_move` hears each move of the pointer over a node, with the point in its box, for what follows the pointer.

Reduced motion shows changes at once. On macOS the window reads the system
setting when it opens and again when the setting changes. A headless `Ui` keeps
it off. An app can set it with `Ui::set_reduced_motion`. While it is on, each
timed animation ends at the next frame, after one call with 1. A loop makes one
call with 0 and rests.

```rust
use organza::Ui;

fn follow_the_user(ui: &mut Ui, reduce: bool) {
    ui.set_reduced_motion(reduce);
}
```

## Input and focus

A node takes clicks with `on_click`. A click fires on release, when the press
and the release hit the same node. A node takes the keyboard with `focusable`.
Tab and Shift-Tab move the focus through the focusable nodes in tab order: lowest
`tab_index` first, then tree order among equal indexes. A negative index leaves
Tab, but a click and `Ui::focus` still take the focus. The index sorts within
each focus root only.
`Ui::focus_visible(id)` gives the focus to a node the way Tab does: it shows the
focus paint and scrolls the node into view, so arrow keys need no loop of
`focus_next`. `Ui::reveal(id)` only scrolls the scroll containers around a node
until it is inside them. A node with a focus ring is revealed with room for the
ring: the ring's width and gap stay free between the node and the top and bottom
edge of each container, as far as the content's ends allow. A hidden node, or one
that cannot take the focus, is left alone.

Code that moves the focus, for a panel that opens say, asks `Ui::used_keyboard()`
whether the last press was of a key: then it calls `Ui::focus_visible`, and after
a click `Ui::focus`. `El::on_focus_visible` tells a node when the focus begins to
show in it or in a node below it, and when that ends, as `on_hover` does for the
pointer. What shows under the pointer can show for the keyboard with it too.

A handler reads the modifier keys that are held with `Ui::modifiers`, as for a
Shift-click that selects a range of a list:

```rust
use std::cell::Cell;
use std::rc::Rc;

use organza::{El, div, text};

fn row(index: usize, anchor: Rc<Cell<usize>>) -> El {
    div().h(24.).child(text(&format!("Row {index}"))).on_click(move |ui, _| {
        if ui.modifiers().shift {
            let (from, to) = (anchor.get().min(index), anchor.get().max(index));
            println!("rows {from} to {to}");
        } else {
            anchor.set(index);
        }
    })
}
```

They are the keys held at the event the handler runs for: a click runs at the
release, so it sees a Shift that went down after the press, and not one that was let
go before the release, as on the web. A click made with Enter or Space has the
modifiers of that key press, and one made by a screen reader has none. On Windows and Linux Control is `command`, as in `Key`.
A window that loses the keyboard lets go of them all. A test sets them with
`Ui::set_modifiers` before it dispatches the click.

### Controls that are off

`El::disabled(true)` turns a node and all it holds off, and `Ui::set_disabled` changes it
later: Back with nowhere to go, or Save with nothing to save. The pointer finds the node above
it in its place, so it takes no click, hover or press, Tab passes it by, and a screen reader
says that it is disabled. A widget is dimmed by half while it is off. An element of your own
says how it looks then with `disabled_opacity`:

```rust
use organza::{El, NodeId, Role, Ui, div, text};

fn save_button(can: bool) -> El {
    let button = div().role(Role::Button).focusable().p(8.).child(text("Save"));
    button.disabled(!can).disabled_opacity(0.5).on_click(|_, _| println!("saved"))
}

fn show_can_save(ui: &mut Ui, save: NodeId, can: bool) {
    ui.set_disabled(save, !can);
}
```

`disabled_opacity` counts for the node that is itself turned off, so that nothing is dimmed twice: a box
that you turn off with all it holds needs one of its own. Changing it lays nothing out. A tooltip that
says why goes on a node around the control. `Ui::disabled` tells whether a node is off, by itself or by one
around it: ask it before you do something a while after the press that began it.

### Buttons, double presses and context menus

`on_press` gets each press of a pointer button, when the button goes down. Its `PressEvent`
has the `button` (`Primary`, `Secondary`, `Middle`, `Back` or `Forward`), the `count` of
presses in a row (2 is a double press), the `modifiers`, and the point in the window (`pos`)
and in the node (`local`). A file list needs all of them:

```rust
use organza::{El, PointerButton, PressEvent, Ui, div, text};

fn file(name: &'static str) -> El {
    div().h(24.).child(text(name)).on_press(move |_: &mut Ui, _, press: PressEvent| {
        match (press.button, press.count) {
            (PointerButton::Secondary, _) => println!("menu for {name} at {:?}", press.pos),
            (PointerButton::Primary, 2) => println!("open {name}"),
            (PointerButton::Primary, 1) if press.modifiers.command => println!("add {name}"),
            (PointerButton::Primary, 1) => println!("select {name}"),
            _ => return false,
        }
        true
    })
}
```

The press goes from the node under the pointer up through its ancestors, as a key does, until
a handler returns true. A press outside an overlay that dismisses it goes to no handler. On
macOS a Control-click is a press of the secondary button.

`on_press` changes nothing else: the primary button still clicks, drags, selects text and
moves the focus, and the other buttons do none of these. The focus has moved when it runs, so
one that it sets stays, and a click comes only at the release. Use it for what must answer at
once, as a selection does, and `on_click` for what a button does: a click can be taken back by
letting go elsewhere, and Enter and Space click too. A screen reader clicks, and a control or a
list item that has only an `on_press` gets a single press of the primary button in its middle.
`on_any_press` hears of a press before that, also of one that an `on_press` below uses. It takes nothing, and a
screen reader does not offer it: it is for what any press puts away, as a tooltip is.
`on_move` gets the place of the pointer in the border box of the node with each move over it, for what follows the pointer,
such as the values of a chart. `on_hover` tells when the pointer has left.
A test sends a press with `Ui::dispatch(Event::ButtonDown { pos, button })`. A release of the
other buttons, and the pointer's moves on macOS while one of them is held, are not sent to the
page yet.

`El::cursor` sets the pointer shape over a node: `Default`, `Pointer`, `Text`, `Grab`, `NotAllowed`,
`ResizeX`, `ResizeNwse`, `Copy`, `ZoomIn`, `Wait`, `Hidden` for no pointer, and more. `Cursor::ALL` has
all 28. A system that lacks one shows the nearest it has: macOS has no sign of work, and Windows no
magnifying glass.

A node takes the wheel with `on_wheel`, which gets the wheel's delta in logical
pixels and returns true when it takes the wheel. The wheel goes from the node under
the pointer up through its ancestors. At each one its `on_wheel` handlers run, then
its own scrolling, a scroll box or a multi-line input. The first node that takes
the wheel ends the walk. A wheel with a delta that is not finite reaches no handler.

```rust
use organza::{Ui, div, rgb, text};

fn choices(ui: &mut Ui) {
    let first = div()
        .focusable()
        .w(200.)
        .h(40.)
        .bg(rgb(0xffffff))
        .hover_bg(rgb(0xf1f5f9))
        .focus_border_color(rgb(0x2563eb))
        .border(1.)
        .border_color(rgb(0xcbd5e1))
        .on_click(|_, _| println!("first"))
        .child(text("First"));
    let second = div()
        .focusable()
        .w(200.)
        .h(40.)
        .bg(rgb(0xffffff))
        .border(1.)
        .border_color(rgb(0xcbd5e1))
        .child(text("Second"));
    let column = div().flex_col().gap(8.).child(first).child(second);
    ui.append(ui.root(), column);
    if let Some(id) = ui.children(ui.root()).first().copied() {
        ui.focus(id);
    }
}
```

`Ui::focus` gives the focus from code, and `Ui::blur` removes it. `Ui::focused`
returns the focused node. A focus from code shows no focus paint, except on a
text input; Tab shows it. The focus paint is `focus_bg`, `focus_border_color`, `focus_shadow` and
`focus_ring` of the node. A focus ring is drawn `gap` px outside the box, changes
no layout and no hit, and is cut by clipping ancestors but not by its own overflow. A focused node that becomes hidden loses the focus,
and showing it again does not give the focus back.

## Keys

A focused node and its ancestors see each key first, through `on_key`, from the
focused node up. A handler returns `true` when it used the key, and the key goes
no further. Keys that no node used reach `App::key`.

```rust
use organza::{Key, Ui, div, rgb};
use organza_desktop::App;

struct Shortcuts;

impl App for Shortcuts {
    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        if key.command && key.name == "k" {
            ui.blur();
            return true;
        }
        false
    }
}

fn panel(ui: &mut Ui) {
    let panel = div()
        .focusable()
        .w(200.)
        .h(40.)
        .bg(rgb(0xffffff))
        .on_key(|ui, _, key: &Key| {
            if key.name == "escape" {
                ui.blur();
                return true;
            }
            false
        });
    ui.append(ui.root(), panel);
}
```

Key names are `tab`, `enter`, `space`, `escape`, `left`, `right`, `up`,
`down`, `backspace`, `delete`, `insert`, `home`, `end`, `pageup`, `pagedown`, and `f1` to
`f12`. Any other key is named by its character. `Key` also has `shift`,
`control`, `option` and `command` flags. The function keys type nothing, so the
app hears them while an input has the focus too, but not in the middle of a
composition, such as of Japanese, which has uses for them. macOS keeps some of
them for itself (brightness, volume) unless the user holds Fn or turns that off
in System Settings.

Insert alone does nothing in a text input, and `App::key` hears it. The shortcut of a menu item or a `Keymap` does not run for
it while the input has the focus, as for any key without Command or Control. On Windows and Linux Control-Insert copies there and
Shift-Insert pastes, as Control-C and Control-V do. On macOS they go to the app, as Insert alone does.

macOS gives Insert the code and the character of Help. So a key at that place is `insert` on a keyboard that Apple did not
make, also on one for a Mac that says Help there, and stays Help on one of Apple. It goes by the type that macOS has for the
keyboard, which its Keyboard Setup Assistant sets. A press that a program makes, such as screen sharing, may have another type
and stays Help. Keyboards of Apple have no Insert, so give what it does another key too.

### Key bindings

A `Keymap` lists key sequences and the actions they run, so an app does not
test `key.command && key.name == "k"` by hand. `"cmd-shift-p".parse::<Key>()`
reads a key: the modifiers `cmd`, `ctrl`, `alt` and `shift` in any order and
case, then one key name or character. On Windows and Linux, `cmd` is the Ctrl
key. A binding is one key, or a chord of keys separated by white space, such as
`cmd-k cmd-s`.

```rust
use organza::{KeyParseError, Keymap, Ui, div};

fn editor(ui: &mut Ui) -> Result<(), KeyParseError> {
    let keymap = Keymap::new()
        .bind("cmd-s", |_ui: &mut Ui| println!("save"))?
        .bind("cmd-k cmd-b", |ui: &mut Ui| ui.blur())?;
    ui.append(ui.root(), div().focusable().w(200.).h(40.).keymap(keymap));
    Ok(())
}
```

`El::keymap` gives a node the keymap as one of its key handlers: it sees the
keys while the node, or a node under it, has the focus, and an inner node wins.
An app can also call `keymap.press(ui, key)` from `App::key`. Keys match as menu
shortcuts do, and the last binding for a sequence wins. A chord waits for its
next key for one second of Ui time (`Ui::advance_to`); a key that does not
continue it cancels it, and Escape cancels it. While a text input has the
focus, keys without Cmd or Ctrl are typed and run nothing.

### Enter in a multi-line input

Enter inserts a newline in a multi-line input, such as `Theme::text_area`. With `El::enter_submits` it calls
`on_submit` instead, as in a chat, and Shift-Enter inserts the newline. On macOS
Option-Enter does too.

### Passwords

`El::password` makes a text input one for a password, also `Theme::text_field`. It shows a dot for each `char` of
its text. The caret, the selection, paste, undo and `Ui::input_text` work as in any input. Copy and cut do nothing,
moving and deleting by words go to the start or the end of the text, a double click selects all of it, and a space
starts no new step of undo: nothing tells where a word ends. It is always one line.

`Ui::set_password_shown` draws the text itself, for a button with an eye. Only what is drawn changes, and it stays shown
until the app hides it, also when the button takes the focus:

```rust
use std::cell::Cell;

use organza::{El, Slot, div};
use organza_widgets::Theme;

fn password_row(theme: &Theme) -> El {
    let field = Slot::default();
    let (input, shown) = (field.clone(), Cell::new(false));
    let eye = theme.button("Show").on_click(move |ui, _| {
        shown.set(!shown.get());
        if let Some(input) = input.get() {
            ui.set_password_shown(input, shown.get());
        }
    });
    div().flex_row().gap(8.).child(theme.text_field("").password().placeholder("Password").slot(&field)).child(eye)
}
```

A screen reader finds a `Role::PasswordField` without a value, whatever role or value the app sets. On Windows the input method is off
while a password has the focus, on macOS only Roman input sources type it, and on Wayland the input method is told that the
text is a password. The text is in memory like any other, also in the steps of undo.

### Undo and redo in text inputs

Each text input keeps its own steps. `EditCommand::Undo` takes the last change
back, and `EditCommand::Redo` makes it again. `Ui::edit` returns whether
something changed, and `on_change` is called once for a change of text.
`Ui::can_undo` and `Ui::can_redo` tell whether a step is there. On macOS,
Command-Z and Command-Shift-Z do this while an input has focus, and the Edit
menu starts with Undo and Redo.

Typing joins one step until a move, a selection or a lost focus ends it. A
letter after a space starts a new step, so undo takes back one word, with the
spaces after it, at a time, except in a password. Deletes join the same way. A paste, a cut, a
newline and a composition each make a step of their own. A copy makes none.
An input keeps the last 100 steps, and `set_input_text` forgets them all.

### Edits and keys that the app takes itself

A code editor and a terminal need the typing of a text input, with its input methods, clipboard and caret, but not its
text. `El::on_edit` gives them each `EditCommand` before the input makes it. Return true when the edit is used, and the
input leaves it. `El::keys_first` gives the keys to the input's `on_key` before they type: Tab, the arrows, Control-C.
A key for which the handler returns false goes the usual way, and may come to it once more there. While an input method
composes text it has the keys alone.

```rust
use organza::{EditCommand, Ui, text_input};

/// A field that takes digits only, and in which the arrows count.
fn number() -> organza::El {
    text_input("0")
        .on_edit(|_, _, edit| matches!(edit, EditCommand::Insert(text) if !text.chars().all(|c| c.is_ascii_digit())))
        .keys_first()
        .on_key(|ui: &mut Ui, id, key| {
            let step = match key.name.as_str() {
                "up" => 1,
                "down" => -1,
                _ => return false,
            };
            let now: i64 = ui.input_text(id).and_then(|t| t.parse().ok()).unwrap_or(0);
            ui.set_input_text(id, &(now + step).max(0).to_string());
            true
        })
}
```

`El::caret_color` gives the caret a colour of its own, `Ui::copied_text` reads the clipboard, and `Ui::set_input_steps`
tells the Edit menu what can be undone when the app keeps the steps. `Ui::text_offset_at` finds the byte of any text at a
point of the window, as a press on it would, and `Ui::text_width` says how wide a text is without a node for it.

## Menus

`WindowOptions.menus` adds menus to the app. On macOS they stand between Edit
and Window, with their items, separators, titles and shortcuts. Each item runs
its handler once with the window's `Ui`, and the changes show in the next frame.

```rust
use organza::{Key, Menu, MenuItem, Ui, WindowOptions};

fn options() -> WindowOptions {
    let save = Key { name: "s".into(), command: true, ..Default::default() };
    let file = Menu::new("File")
        .item(MenuItem::new("Save", |ui: &mut Ui| ui.request_frame()).shortcut(save))
        .separator()
        .item(MenuItem::new("Close", |_: &mut Ui| {}).enabled_when(|ui: &Ui| ui.focused().is_some()));
    WindowOptions { menus: vec![file], ..Default::default() }
}
```

`enabled_when` is asked each time the menu opens or its shortcut is pressed. A
disabled item's shortcut does nothing, and the key goes on to the page. A key
name that Organza does not have (`organza::KEY_NAMES`, or one character) gives the item
no shortcut.

`checked_when` puts a check mark before an item that is on, and is asked at the same times. `Menu::submenu` puts a menu
into a menu, as an item with its title. Both are in the menu bar and in the menus of `Theme`, and the command palette
lists the items of a submenu as "Sort by: Name". `MenuItem::submenu` makes such an item for `enabled_when`, and while it is
off the shortcuts in it are off too.

```rust
use std::cell::Cell;
use std::rc::Rc;

use organza::{Menu, MenuItem, Ui};

fn view_menu(hidden: Rc<Cell<bool>>) -> Menu {
    let shows = hidden.clone();
    let turn = MenuItem::new("Show hidden files", move |_: &mut Ui| hidden.set(!hidden.get()));
    let sort = Menu::new("Sort by")
        .item(MenuItem::new("Name", |_: &mut Ui| println!("by name")))
        .item(MenuItem::new("Size", |_: &mut Ui| println!("by size")));
    Menu::new("View").item(turn.checked_when(move |_| shows.get())).submenu(sort)
}
```

A key press is given in this order: the focused text input, which types it or
edits with it, then the page (`Ui::key`), then `App::key`, then the enabled menu
item whose shortcut it is. While a text input has focus, a key without Command or
Control types, and Command-C, -V, -X, -A, -Z and -Shift-Z, and Control-Insert on Windows and Linux, edit the input, so no
item runs for them. On macOS the menu bar's keys are handled through the same order.
An app item is never run by the bar itself, unless it is chosen with the mouse. The
bar's own items come last: Command-W closes the window only when neither the page
nor the app used it, so an app with tabs can close one with it. `Headless::key`
follows the same order, but types nothing: a key that a focused input would take
goes on to the app.

## A window with its own title bar

`WindowOptions` says how a window is made.

| Field | Default | What it does |
| --- | --- | --- |
| `decorations` | `true` | `false` leaves out the system's title bar and borders |
| `window_buttons` | none | keeps the buttons of macOS over a page without `decorations`, see below |
| `min_size` | none | the least width and height the user can give the window |
| `icon` | none | a `WindowIcon` of straight RGBA pixels, for the title bar and the taskbar of Windows and X11 |
| `maximized` | `false` | opens the window maximized |
| `fit_screen` | `false` | opens the window maximized when the main screen has no room for its size |
| `fonts` | none | font files the app ships, see below |

`El::window_drag` makes a node move the window: a press on it that moves drags the
window, and a double press maximizes it or gives it its size back. A child that takes
the press itself, such as a button or an input, keeps it. `Ui::minimize_window`,
`Ui::toggle_maximize_window` and `Ui::close_window` work from any handler, and
closing runs `App::closing` first. A frame runs when the window is maximized or is no
longer, so `App::frame` can read `Ui::window_maximized` and change the button's picture.

```rust
use organza::{El, Ui, WindowOptions, div, rgb, text};

fn title_bar() -> El {
    let button = |label: &str| div().px(12.).h_full().hover_bg(rgb(0xe2e8f0)).child(text(label));
    div()
        .window_drag()
        .w_full()
        .h(32.)
        .flex_row()
        .child(text("My app").flex_1())
        .child(button("_").on_click(|ui: &mut Ui, _| ui.minimize_window()))
        .child(button("[]").on_click(|ui: &mut Ui, _| ui.toggle_maximize_window()))
        .child(button("x").on_click(|ui: &mut Ui, _| ui.close_window()))
}

fn options() -> WindowOptions {
    WindowOptions { decorations: false, min_size: Some((420., 240.)), ..Default::default() }
}
```

A window without decorations is resized from inside the page: by the outer 5 pixels of
each side, and by the corners 14 pixels along. The page does not see the pointer
there. A maximized window has no such edges. On Windows the window keeps its shadow.
On macOS it keeps its shadow and its round corners, and the system resizes it by its edges.

A Mac app keeps the system's red, yellow and green buttons, with their menu and their
look when the window rests. `window_buttons: Some((18., 17.))` leaves them over the page,
with the upper left corner of the first one there. `Ui::window_buttons` says which place
they take, for the page to leave free. It is `None` in full screen, where the system
hides them, and on Windows and Linux, so a page that asks it needs no other check:

```rust
use organza::{El, Ui, div};

fn title_bar(ui: &Ui) -> El {
    let room = ui.window_buttons().map_or(0., |buttons| buttons.right() + 12.);
    div().window_drag().w_full().h(48.).flex_row().items_center().pl(room)
}
```

`Theme::window_bar` is such a bar ready made, with the room at its left and the buttons at its right: see
[The header of a window](#the-header-of-a-window).

`El::window_maximize_button` tells the system which button of the page maximizes the window. Windows 11 then shows its
snap layouts while the pointer rests there, as over a button of its own. The click stays the page's:

```rust
use organza::{El, Ui, div};

fn maximize() -> El {
    let button = div().w(46.).h_full().access_label("Maximize").window_maximize_button();
    button.on_click(|ui: &mut Ui, _| ui.toggle_maximize_window())
}
```

On Windows the menu of the window opens by Alt with the space bar, and by a press of the right button on a place that moves
the window, unless an `on_press` there takes it.

On Windows, a maximized window without decorations fills the screen except the taskbar.
When the taskbar hides itself, that is the whole screen, so the page also covers the edge
that brings the taskbar back by mouse. The Windows key still shows it.

### Zoom

`Ui::set_zoom(0.875)` draws the whole page at seven eighths of its size, on top of the
display's scale. The window keeps its size, so the page gets more logical pixels: layout,
text, the pointer, pixel scrolling and the input method follow. `WindowOptions` and the
edges above are not zoomed. A new zoom lays the page out and encodes every layer again,
as a new display scale does. A zoom from 0.25 to 5 is taken.

### Fonts the app ships

Put the files in `WindowOptions::fonts`, as `include_bytes!("Inter.ttf").into()`, and name
the family with `font_family` on the page. The bytes are not copied. The family hides an
installed one of the same name, so a page looks the same everywhere. What the fonts have
no glyph for, such as Chinese, is drawn with the system's fonts. A weight they do not have
is drawn with the nearest one they have.

The fallback needs the list of the system's fonts, which every window reads at its start.
Measured on 20 December 2026 on one Windows PC, seven runs of a release build each:

| Text | Made in | First run of text |
| --- | --- | --- |
| the system's fonts (`Text::new`) | 22–35 ms | 7–12 ms |
| and a font of the app, 0.9 MB (`Text::with_app_fonts`) | 21–25 ms | 7–9 ms |
| only the font of the app (`Text::with_fonts`) | under 0.1 ms | 0.2–0.3 ms |

So a font of the app adds nothing that shows, and the fallback costs about 30 ms at the
start. `Text::with_fonts` saves them in an app that draws with `Headless::with_text`.

`cargo run -p organza-desktop --example chrome` shows all of this.

## Drag

`on_drag` gets the steps of a drag that starts on the node or on a descendant
without its own handler. `DragPhase::Start` is the press, `Move` each move, and
`End` the release. `local` is the pointer in the node's border box.

```rust
use organza::{DragPhase, Slot, div, rgb, text};

fn drag_pad(readout: Slot) -> organza::El {
    let shown = readout.clone();
    div()
        .size(160.)
        .bg(rgb(0xe2e8f0))
        .on_drag(move |ui, _, drag| {
            if drag.phase == DragPhase::End {
                return;
            }
            if let Some(id) = shown.get() {
                ui.set_text(id, &format!("{:.0}, {:.0}", drag.local.x, drag.local.y));
            }
        })
        .child(text("0, 0").slot(&readout))
}
```

A node with both `on_click` and `on_drag` gets the click too when the pointer comes back over it. `Ui::cancel_click`, called at a
move, makes the press a drag alone.

A value can be carried from one node to another. `drag_value` gives the node
a value. A press on it, or on a node under it that has no value of its own,
carries the value once the pointer moves more than 4 logical pixels. `on_drop`
on another node, for the value's type, takes it on release, and `on_drop_over`
says when the value comes over the node and when it leaves. Escape ends the
drag without a drop, and so does the pointer leaving the window, unless the
value can go on outside of it.

```rust
use organza::{DropEvent, Slot, div, rgb};

#[derive(Clone)]
struct Card(u32);

fn card(id: u32) -> organza::El {
    div().size(80.).bg(rgb(0xe2e8f0)).drag_value(Card(id))
}

fn column(lane: Slot) -> organza::El {
    div()
        .size(160.)
        .bg(rgb(0xf8fafc))
        .on_drop(|_, _, card: &Card, _: DropEvent| println!("moved card {}", card.0))
        .on_drop_over(move |ui, id, entered| {
            ui.set_bg(id, if entered { rgb(0xdbeafe) } else { rgb(0xf8fafc) });
        })
        .slot(&lane)
}
```

Files from the system take the same route: `on_drop::<Files>` takes the
paths that are dropped on the node, in the order the system gives them, and
`on_drop_over` reports them held over it. Drag preview pictures are not drawn yet.

A value can stand for files, and go on outside of the window as a drag of the
system. `on_drag_out` runs each time the drag leaves the window, or comes over
another window that covers it. There `drag_files_out` says which files these
are: at once, or some frames later when they have to be looked up first.

```rust
use std::path::PathBuf;

use organza::{div, rgb};

fn file(path: PathBuf) -> organza::El {
    let out = path.clone();
    div().size(80.).bg(rgb(0xe2e8f0)).drag_value(path).on_drag_out(move |ui, _| {
        ui.drag_files_out(vec![out.clone()]);
    })
}
```

The other application may copy the files or link to them. On macOS it may only
copy them, as the Finder would else make aliases. It is never offered to
move them, and Organza does nothing to them, whatever the other one says that it
did. A file that is gone by then is left out. Back over the window the files are
the value again, so the page's own `on_drop` for its type gets them, and not the
one for `Files`. Escape ends the drag anywhere.

This works on macOS, Windows, X11 and Wayland. On Wayland a program is not told
that another window covers its own, so there the drag goes out only past the edge
of the window. On a phone and in a browser `on_drag_out` never runs, and the drag
ends as it leaves.

## Overlays and dialogs

An overlay is a node drawn above the page and hit before it. It hangs from the
overlay host, a second root the size of the window, so padding and flex on the
page do not move it. `Overlay::modal` makes it take the pointer and the keyboard
until it closes. `on_dismiss` runs for a press outside it, and the handler
decides whether to close it.

```rust
use organza::{Color, NodeId, Overlay, Ui, div, rgb, text};

fn saved_notice(ui: &mut Ui) -> NodeId {
    let panel = div()
        .w(280.)
        .p(20.)
        .bg(rgb(0xffffff))
        .rounded(10.)
        .child(text("Saved").text_color(rgb(0x0f172a)));
    let backdrop = div()
        .size_full()
        .bg(Color::BLACK.opacity(0.4))
        .backdrop_blur(8.)
        .flex()
        .items_center()
        .justify_center()
        .child(panel);
    let overlay = Overlay { modal: true, on_dismiss: Some(Box::new(|ui, id| ui.close_overlay(id))), owner: None, anchor: None };
    ui.open_overlay(backdrop, overlay)
}
```

The `backdrop_blur` puts the page behind the dialog out of focus. Leave it out for a page that is only darker.

`close_overlay` removes it. An overlay with an `owner` closes by itself when
its owner is removed. `Ui::dismiss_on_resize` has `on_dismiss` run when the window
changes its size too, for an overlay that stands at a point, such as a context menu.
A press outside runs `on_dismiss` and ends there. After `Ui::let_press_through` it goes on
to what it lands on: for a panel that has come by itself under the pointer.
`Ui::overlay_owner` says which node an open one belongs to. One that closes when the
pointer leaves it asks `Ui::is_button_down` first: a hand that pulls a slider on it may
be anywhere.

An overlay can hang from a node with an `Anchor`. It sits `gap` px below the
anchor's border box, or above it when there is no room below, and follows the
anchor when the anchor moves, resizes or scrolls. `align` decides where it sits
across the anchor: `Start` puts its left edge on the anchor's left edge,
`Center` puts its centre on the anchor's centre, and `End` its right edge on the
anchor's right edge. `match_width` makes it at
least as wide as the anchor. It keeps 8 px from the window's edges, and it is
never wider than the window less 16 px, unless its own padding and border need
more. Each edge of an anchor outside the window is held to the window, so only the
part inside counts. If it
fits neither below nor above, it takes the side with more room, and its height is
cut to that room, so a scrolling overlay scrolls. If it fits neither side and either it
ignores the pointer (`ignore_pointer`) or the anchor leaves less than 32 px on either side,
it lies over the anchor instead, 8 px inside the window and at most the window less
16 px tall. So a menu on an element as large as the window is visible. An overlay
anchored inside another is in place after one `Ui::layout`, and a third level after `Ui::prepare`.

```rust
use organza::{Anchor, AnchorAlign, NodeId, Overlay, Ui, div, rgb, text};

fn menu_under(ui: &mut Ui, button: NodeId) -> NodeId {
    let menu = div().w(160.).h(120.).bg(rgb(0xffffff)).rounded(8.).child(text("Copy"));
    let anchor = Anchor { node: button, gap: 4., align: AnchorAlign::Start, match_width: true };
    ui.open_overlay(menu, Overlay { anchor: Some(anchor), ..Default::default() })
}
```

## File dialogs

`Ui::choose_files` shows a dialog of the system and runs a closure with what the
user chose: one path, or more with `open_many`, or none when the dialog was
cancelled. The page goes on under the dialog. The window takes no input until it closes.

```rust
use organza::{El, FileDialog, Ui, text};

fn add_pictures() -> El {
    text("Add pictures").on_click(|ui: &mut Ui, _| {
        let dialog = FileDialog::open_many().title("Add pictures").filter("Pictures", &["png", "jpg"]);
        ui.choose_files(dialog, |_, files| {
            for file in files {
                println!("{}", file.display());
            }
        });
    })
}
```

| Made with | Chooses |
| --- | --- |
| `FileDialog::open()` | a file that exists |
| `FileDialog::open_many()` | one or more files that exist |
| `FileDialog::folder()` | a folder |
| `FileDialog::save("notes.txt")` | where to write a file; the system asks before one that exists is taken |

`start_in` sets the folder the dialog opens in, and `button` the word on the button that
chooses. One dialog is open at a time, and the
next one comes after it. On Linux the dialog is the one of the desktop portal, so a
desktop without a portal shows none, and the closure gets no files. In a headless test,
`Ui::take_file_dialog` gives the dialog that was asked for, and `Ui::answer_file_dialog`
answers it.

## Notifications

`Ui::notify` has the system show a message outside of the window, and keep it in its list.
`Ui::notify_with` also runs a closure when the user clicks on it. The window is in front by then,
also when it was minimized.

```rust
use organza::{Notification, Ui};

fn copied(ui: &mut Ui, done: usize, all: usize) {
    let news = Notification::new(format!("{done} of {all} files copied")).tag("copy");
    ui.notify_with(news, |_| println!("the user wants to see the files"));
}
```

A new notification takes the place of the last one with the same `tag`, so news about one thing
stays one line in the list. `text` is a line or two under the title.

The user decides whether the system shows any, so say nothing in a notification alone.

| System | What it takes |
| --- | --- |
| macOS | A program in an app bundle, with a `CFBundleIdentifier` and a signature. The system asks the user at the first notification. For a program that `cargo run` starts, Organza prints one line and shows none |
| Windows | Nothing. An icon stands beside the clock while the notification shows, as Windows wants one for it. At most five show at once |
| Linux | A desktop with a service of notifications (`org.freedesktop.Notifications`), as all the usual ones have. It takes the icon and the name from the program's `.desktop` file, when that is named like the program |

`Ui::bring_window_to_front` shows the window by itself. In a headless test, `Ui::take_notification`
gives what was asked for, and `Ui::click_notification` clicks on it. The example `notify` of
`organza-desktop` shows all of this in a window.

## Widgets and themes

`organza-widgets` draws its widgets from a `Theme`. `Theme::light()` and
`Theme::dark()` are the two built-in themes, and `organza_desktop::dark_appearance()`
tells which one the system shows. A widget keeps the colours it was made with,
so a new theme does not restyle the widgets already on screen.

```rust
use organza::{Ui, div};
use organza_desktop::dark_appearance;
use organza_widgets::Theme;

fn settings(ui: &mut Ui) {
    let theme = if dark_appearance() { Theme::dark() } else { Theme::light() };
    let form = div()
        .flex_col()
        .gap(12.)
        .p(20.)
        .child(theme.text_field("Ada").placeholder("Name").on_submit(|_, _| println!("submitted")))
        .child(theme.checkbox("Notify me", true, |_, on| println!("notify: {on}")))
        .child(theme.switch(false, |_, _| {}))
        .child(theme.slider(0.4, |_, value| println!("volume: {value}")))
        .child(theme.select(&["Small", "Medium", "Large"], 1, |_, _| {}))
        .child(div().flex_row().gap(8.).child(theme.button("Cancel")).child(theme.primary_button("Save").on_click(|_, _| {})))
        .child(theme.tooltip(theme.button("Hover me"), "Copies the link"));
    ui.append(ui.root(), form);
}
```

A checkbox, a switch, a slider and a select take a plain value, as above, or a
`Value`. With a `Value` the app reads the widget and changes it, for a Reset
button say. `Value::set` shows the new value and does not call `on_change`,
which tells only of changes by the user:

```rust
use organza::{El, div};
use organza_widgets::{Theme, Value};

fn volume(theme: &Theme) -> El {
    let volume = Value::new(0.4);
    let slider = theme.slider(&volume, |_, _| {});
    let reset = theme.button("Reset").on_click(move |ui, _| volume.set(ui, 0.4));
    div().flex_col().gap(12.).child(slider).child(reset)
}
```

The controls of a theme that stand in one line are of one height, `Theme::control`: buttons, fields, selects, segments,
toggles and dates. It is 36 pixels. `Theme::compact` makes them 28 pixels high with words of 13, and the rows of lists,
menus and trees lower too, for an app that shows many things at once, such as one for files or mail:

```rust
use organza::{El, div};
use organza_widgets::Theme;

fn tools() -> El {
    let theme = Theme::light().compact();
    let view = theme.segmented(&["Grid", "List"], 0, |_, _| {});
    div().flex_row().gap(6.).child(theme.text_field("").placeholder("Search").w(200.)).child(view).child(theme.button("New"))
}
```

The filled accent is for what a page is for, its `primary_button`. What is merely chosen or on, such as a segment, a toggle
button or the number of a page, is quieter: it is raised, or has a tint of the accent.

A select's menu is anchored to its field with `Anchor`: it sits under the field,
or above it when there is no room, is at least as wide as the field and up to
the window less 16 px for a long option, and follows the field when the window
is resized or the page scrolls. The chosen option has a check mark, and the
hover colour is on the option under the pointer only. A tooltip shows when the
pointer has rested on its element for 400 ms, so that a pointer on its way elsewhere
opens none. Once one has shown, that of a neighbour opens at once. It also shows
while the element or a widget in it has the focus from the keyboard, without a wait. It is anchored centred under the element,
6 px away. It is at most 280 px wide, longer text wraps, and empty text shows
nothing. A press or Escape closes it. Handlers add up: an `on_click` or `on_hover` set on a widget or an
element with a tooltip runs next to the widget's own.

`Theme::open_menu(ui, at, menu)` opens a context menu at a point of the window, or as
near as it fits. It takes the `Menu` that the [menu bar](#menus) takes, so one function
can make the items of both:

```rust
use organza::{El, Key, Menu, MenuItem, PointerButton, PressEvent, Ui, div, text};
use organza_widgets::Theme;

fn note(theme: Theme, title: &'static str) -> El {
    div().h(28.).child(text(title)).on_press(move |ui: &mut Ui, _, press: PressEvent| {
        if press.button != PointerButton::Secondary {
            return false;
        }
        let copy = Key { name: "c".into(), command: true, ..Default::default() };
        let menu = Menu::new(title)
            .item(MenuItem::new("Open", move |_: &mut Ui| println!("open {title}")))
            .item(MenuItem::new("Copy", move |_: &mut Ui| println!("copy {title}")).shortcut(copy))
            .separator()
            .item(MenuItem::new("Delete", move |_: &mut Ui| println!("delete {title}")).danger());
        theme.open_menu(ui, press.pos, menu);
        true
    })
}
```

A click, Enter, Space or the item's own key closes the menu, gives the focus back and
runs the item. The arrows, Home, End and the first letter move the highlight, and the
pointer moves the same one. `Key::label` is the text of a key in it: `⇧⌘N` on macOS and
`Ctrl+Shift+N` elsewhere.

A [submenu](#menus) opens beside its item when the pointer rests there, and by a click, Enter or Right. Left and
Escape close that one alone. It goes to the left where the window has no room at the right. When an item of the menu
can have a check mark, all titles make room for one.

`Theme::open_dialog(ui, content)` puts `content` in a centred panel over a
dimmed modal backdrop, and a press on the backdrop or Escape closes it. The
panel keeps 24 px from each window edge. Its content keeps 24 px from the
panel's edges, beside the scroll thumb, and scrolls when it is taller than the
panel. The wheel scrolls it from anywhere over the panel: the thumb's track and the
12 px strips above and below the content included. The track keeps 12 px from the
panel's top and bottom edges. The first focusable widget in it gets the focus, and
shows it when a key opened the dialog, not after a click. The same holds for the
options of a select. A tooltip adds its `on_hover`, `on_focus_visible` and `on_any_press`
to those of the element it wraps, so both run.

A dialog that a click opened comes in within 200 ms. One that a key opened is there at once, as is a popover, because
who works by keys does it often and doesn't wait.

`Theme::open_confirm` is a ready dialog with a question and two buttons. The words on the button say what
will be done, and only that button runs the closure:

```rust
use organza::El;
use organza_widgets::{Confirm, Theme};

fn delete_button(theme: &Theme, count: usize) -> El {
    let ask = theme.clone();
    theme.danger_button("Delete").on_click(move |ui, _| {
        let question = Confirm::new(&format!("Delete {count} files?"), "Delete", |_| println!("deleted"));
        ask.open_confirm(ui, question.words("They cannot be brought back.").danger());
    })
}
```

Escape cancels, and a press beside the panel does nothing. After `danger` the button has the danger colour,
and Cancel has the focus, so that Enter loses nothing. `cancel` gives that button other words, for an app in
another language.

### The look of Rolyn

`Rolyn` is a second look for an app, after a finance app of that name: quiet grounds with one colour, cards that stand out by their
shade in place of a border, round buttons and fields, and a main button in the colour of the words. It is a `Theme` like the
other two, so every widget works in it. There are six colours, each by day and by night:

```rust
use organza_desktop::dark_appearance;
use organza_widgets::{Rolyn, Theme};

fn theme(color: Rolyn) -> Theme {
    if dark_appearance() { color.dark() } else { color.light() }
}

/// The names for a select in the settings: Sapphire, Lagoon, Meadow, Heather, Saffron, Graphite.
fn names() -> Vec<&'static str> {
    Rolyn::ALL.iter().map(|color| color.name()).collect()
}
```

Four fields of `Theme` make this shape, and any theme may set them. `control_radius` is the radius of the corners of controls where
it is not that of cards, `main_button` has the fill and the words of the `primary_button` where they are not the accent, and with
`has_borders` off, cards and controls are told from the page by their fill alone. `control_fill` is the fill of controls where it is
not that of the theme.

Without borders the larger widgets change their shape too. What is chosen in `tabs`, a `tab_strip` and a `sidebar` lies on a pill of
its own, a `toolbar` and a `status_bar` have no ground, the icons of a `tool_row` share one capsule, the rows of a `table` and of
`settings` are parted by lines that do not reach the edge, and the places of a `dock` are cards with the page between them.

Controls on a card are grey. Those that lie on the page itself, such as in a header, are white as a card when the theme for them
comes from `on_page`. In a theme with borders `on_page` changes nothing, so an app can have both looks:

```rust
use organza::El;
use organza_widgets::Theme;

fn header(t: &Theme) -> El {
    let page = t.clone().on_page();
    t.toolbar().child(page.segmented(&["Month", "Year"], 0, |_, _| {})).child(page.button("Share"))
}
```

For a panel that an app draws itself, `edge` is the colour of its border, and `card_radius` and `frame_radius` are the radius of a
card and of a box whose content scrolls.

These came with the look, and work in every theme:

| | |
| --- | --- |
| `gloss_tile`, `quiet_tile` | a picture on a small tile, in a colour that is lit from above or in the grey of the controls |
| `ambient_light` | a soft light in one colour at the top of a page, under what is on it |
| `floating_bar` | a bar that floats over the foot of a page, for where to go and the one thing to do |
| `pace_bar`, `pace_ring`, `forecast_line` | [how a plan goes](#cards-that-say-one-thing) |

```rust
use organza::{El, IconId, div};
use organza_widgets::{PaceOptions, Rolyn, Value};

fn budget(cup: IconId) -> El {
    let theme = Rolyn::Lagoon.light();
    // Two thirds of the money is gone, and half of the month.
    let pace = PaceOptions { pace: Some(0.5), ..Default::default() };
    let bar = theme.pace_bar(&Value::new(0.66), pace).w_full().access_label("Cafés");
    let card = theme.card().flex_col().gap(12.).child(theme.gloss_tile(cup, theme.accent, 44.)).child(bar);
    div().relative().size_full().bg(theme.background).p(24.).child(theme.ambient_light(theme.accent)).child(card)
}
```

`cargo run --release -p organza-desktop --example rolyn` shows two pages in it, `-- dark` the same at night and `-- heather` in another
colour.

### Choices and pages

A radio group, a segmented control and tabs show which one of a few is chosen. All
three take the index of that one, or a `Value<usize>`, and call `on_change` with the
new index when the user chooses another. Tab stops once, at the chosen one, and the
arrow keys, Home and End choose another.

```rust
use organza::{El, div, text};
use organza_widgets::{Theme, Value};

fn settings(theme: &Theme) -> El {
    let page = Value::new(0);
    let general = div()
        .flex_col()
        .gap(16.)
        .p(16.)
        .child(theme.segmented(&["Day", "Week", "Month"], 1, |_, chosen| println!("option {chosen}")))
        .child(theme.radio_group(&["Every day", "Every week", "Never"], 0, |_, _| {}).access_label("Remind me"));
    let about = div().p(16.).child(text("Version 1.0").text_color(theme.text));
    theme.tabs([("General", general), ("About", about)], &page, |_, page| println!("page {page}")).size_full()
}
```

`Theme::tabs` makes all its pages at once. Those that do not show are neither laid out
nor drawn, and keep what the user typed in them. Titles that have no room scroll sideways, by the wheel of a mouse too, and
the chosen one is always brought into view.

`Theme::accordion` puts sections under each other, of which at most one is open, and
`Theme::disclosure` is one such section alone. The first tells of the open one as an
`Option<usize>`, the second as a `bool`. What is closed takes no space, costs no layout
and is not reached by Tab.

`Theme::rating(stars, most, on_change)` is a row of stars. A press on one fills it and those before it, and a
press on the last filled one empties them all, so 0 is an answer too. For a screen reader it is a slider.

### Ways through an app

| Call | What it is |
| --- | --- |
| `theme.sidebar(items, chosen, on_change)` | the places of an app under each other |
| `theme.sidebar_rail(items, chosen, on_change)` | the same in 56 px, with the icons alone |
| `theme.toolbar()` | a bar of controls at the top, which you chain with `child` |
| `theme.tool_row(tools, more)` | tools for that bar, of which those without room are in a menu |
| `theme.status_bar()` | a thin bar of small words at the bottom |
| `theme.breadcrumb(path, on_open)` | the way to a page, such as Home › Projects › Organza |
| `theme.pagination(page, count, on_change)` | the numbers of the pages of a long list |
| `theme.stepper(steps, at, on_change)` | the steps of something that takes several pages |

A `SidebarItem` has a title, and may have an `icon`, a `badge` at its right and a `section`, which is a title over
it for a new part. The sidebar takes and gives the index of a place, and shows no pages itself: the app does that in
`on_change`. In the rail the title is a tooltip, a badge is a dot and a place without an icon has its first
letters.

```rust
use organza::{El, View, div, text};
use organza_widgets::{SidebarItem, Theme};

fn mail(theme: &Theme) -> El {
    let theme = theme.clone();
    let draw = move |place: &usize, view: &View<usize>| {
        let places = [
            SidebarItem::new("Inbox").badge("12"),
            SidebarItem::new("Sent"),
            SidebarItem::new("Work").section("Labels"),
        ];
        let sidebar = theme.sidebar(places, *place, view.on_value(|place: &mut usize, to| *place = to));
        let tools = theme.toolbar().access_label("Message").child(theme.button("Reply")).child(theme.button("Archive"));
        let page = div().flex_1().p(16.).child(text(format!("Place {place}")).text_color(theme.text));
        let state = theme.status_bar().child(text("Up to date")).child(div().flex_1()).child(text("3 new"));
        let main = div().flex_1().min_w_0().flex_col().child(tools).child(page).child(state);
        div().size_full().flex_row().child(sidebar.access_label("Places")).child(main)
    };
    View::new(0, draw).el()
}
```

In a toolbar Left and Right go from one control to the next, Home and End to the first and the last. A control that uses
these keys itself, such as a text field, keeps them. Tab stops at each control as everywhere.

Of a path with more than five places the breadcrumb shows the first and the last three. The others are in a menu behind
`…`. `on_open` gets the index in the whole path. The last place is the page itself and cannot be pressed.

`pagination` counts its pages from 0 and writes them from 1. Of more than seven it shows the first, the last and those beside the
one that shows, and its numbers keep their places while the user goes through the pages. Tab stops once, and Left, Right, Home
and End go to another page.

In a stepper the steps before `at` have a check mark, and `at` past the end says that all are done. The user can only go
back to a step that is done. To go on is for a button of the page, which knows whether the step is filled in and sets the `Value`.
For a screen reader it is a list, in which the step `at` is the chosen one.

`theme.carousel(pages, page, on_change)` shows one of several pages that lie side by side, such as a tour of the app. A finger or
a sideways wheel turns them, and they stop at a whole page. Dots and arrows under them do the same, and the keyboard too.
Pages never turn by themselves, so nobody has to read faster.

### The header of a window

| Call | What it is |
| --- | --- |
| `theme.window_bar(content, options)` | the bar at the top of a window without the system's title bar |
| `theme.tab_strip(tabs, chosen, options, on_act)` | the tabs of what is open, which the user closes, adds and moves |
| `theme.search_field(words, options, on_change)` | a field with a glass and a cross that empties it |
| `theme.tool_row(tools, more)` | tools that fold into a menu when they have no room |

```sh
cargo run -p organza-desktop --example files
```

`window_bar` needs `decorations: false`, see [A window with its own title bar](#a-window-with-its-own-title-bar). A press on a free place in it moves the
window. On macOS give `window_buttons` too: the bar leaves their place free, and takes it back in full screen. On Windows and
Linux it has its own buttons at the right. It is 12 px higher than the controls, so tabs in it and a toolbar
right under it make a header without an empty gap.

```rust
use organza::{El, MenuItem, View, div};
use organza_widgets::{SearchOptions, StripOptions, StripTab, TabAct, Theme, WindowBarOptions};

struct Files {
    open: Vec<String>,
    chosen: usize,
    query: String,
}

fn header(files: &Files, view: &View<Files>) -> El {
    let theme = Theme::light().compact();
    let tabs = files.open.iter().map(|name| StripTab::new(name.as_str()).hint(format!("/Users/ada/{name}")));
    let act = view.on_value(|files: &mut Files, act| match act {
        TabAct::Add => files.open.push("Home".into()),
        act => act.apply(&mut files.open, &mut files.chosen),
    });
    let tabs = theme.tab_strip(tabs, files.chosen, &StripOptions::default(), act);
    let bar = theme.window_bar(div().px(6.).min_w_0().flex_row().child(tabs), &WindowBarOptions::default());

    let tools = ["Share", "Compress", "Move to folder"].map(|name| MenuItem::new(name, move |_| println!("{name}")));
    let search = view.on_value(|files: &mut Files, words| files.query = words);
    let search = theme.search_field(&files.query, &SearchOptions::default(), search);
    let tools = theme.toolbar().child(theme.tool_row(tools, "More")).child(search).child(theme.primary_button("New"));
    div().flex_col().child(bar).child(tools)
}
```

`tab_strip` shows no pages. It tells the app what the user did as a `TabAct`, and `TabAct::apply` does that to the app's list and
to the place of the chosen tab. A tab closes by its cross, the middle button of the mouse or Delete, and moves by a pull or by Shift with
Left and Right. Escape puts one back that is in the hand. `StripTab::changed` puts a dot in the place of the cross until the pointer comes, and
`pinned` keeps a tab open and before the others. `TabAct::Menu` comes with the place of the pointer, for `Theme::open_menu`.
Many tabs get narrower and then scroll.

A `Tool` is an item of a menu, so one function makes the menu bar, the context menu and the tools. With `Tool::icon` it is a picture
with its title and key in a tooltip. One with `checked_when` stays pressed while it is on. The first tools stay longest. What must
always show, such as the main button, stands beside the row.

In a `search_field` Escape empties the field, and in an empty one it goes to the app. `SearchOptions::key` shows the key that leads there. The app
binds that key itself and gives the focus to `SearchOptions::field`.

### A settings page

`Theme::settings` puts the settings of an app on pages with a list of these at the left and a search over all of them. Each
`Setting` is a title with a control, which may have a `hint` under the title, `keywords` that the search finds it by, and a control
under the words with `wide`:

```rust
use organza::El;
use organza_widgets::{Setting, SettingsOptions, SettingsPage, Theme};

fn settings(theme: &Theme) -> El {
    let start = Setting::new("Open at login", theme.switch(true, |_, on| println!("login: {on}")));
    let size = Setting::new("Text size", theme.segmented(&["Small", "Large"], 0, |_, _| {})).keywords("font zoom");
    let export = Setting::new("Your data", theme.button("Export")).hint("All notes in one file");
    let pages = [
        SettingsPage::new("General").group("Startup", [start]).group("Data", [export]),
        SettingsPage::new("Appearance").group("Text", [size]),
    ];
    theme.settings(pages, 0, &SettingsOptions::default(), |_, page| println!("page {page}")).size_full()
}
```

A search shows the settings of every page that have each of the words, and Escape ends it. A control keeps its state while it is
hidden. In a window narrower than 560 px a menu at the top stands for the list. The title and the hint of a setting name
its control for a screen reader.

### A dock with panels to move

`Theme::dock` is the page of an editor: panels in places side by side, which the user moves. A drag of a tab puts its panel
between other tabs, into another place, or into a place of its own at a side of one or of the whole dock, and the part that it
will get is shown on the way. The lines between the places move too.

```rust
use organza::{El, div};
use organza_widgets::{DockLayout, DockOptions, DockPanel, Theme, Value};

fn editor(theme: &Theme, saved: &str) -> El {
    let panels = [
        DockPanel::new("files", "Files", div().flex_1()),
        DockPanel::new("code", "main.rs", div().flex_1()),
        DockPanel::new("terminal", "Terminal", div().flex_1()).closable(),
    ];
    let first = DockLayout::row([
        (0.25, DockLayout::tabs(["files"])),
        (0.75, DockLayout::column([(0.7, DockLayout::tabs(["code"])), (0.3, DockLayout::tabs(["terminal"]))])),
    ]);
    let layout = Value::new(saved.parse().unwrap_or(first));
    let dock = theme.dock(panels, &layout, &DockOptions::default(), |_, layout| println!("save {layout}"));
    let open = theme.button("Terminal").on_click(move |ui, _| {
        let mut next = layout.get();
        next.open("terminal");
        layout.set(ui, next);
    });
    div().size_full().flex_col().child(theme.toolbar().child(open)).child(dock.flex_1())
}
```

A `DockLayout` is plain data: tabs, or a row or a column of parts with their shares. It writes itself as a text and reads that
again, so an app saves it in a line. A panel that is not in the layout is closed, and one that the app no longer has is
left out. A panel is one node all the time, so a field in it keeps its text and a list its place wherever the panel goes.

Tab stops once in each place, and Left and Right show another panel there. Delete closes one that can be closed. Shift with an
arrow key moves the panel: out of a place that it shares, or into the next one. A press with the second button on a tab opens a
menu that does the same.

### Progress

`Theme::progress(value)` is a bar filled from 0 to 1. Give it a `Value` and set that as
the work goes on. `Theme::spinner()` turns while nobody knows how long it takes. It
turns in twelve steps a second and the platform sleeps between them. It stands still
while it is hidden and with reduced motion. Remove it, or hide it, when the work is done.

```rust
use organza::{El, div};
use organza_widgets::{Theme, Value};

fn copying(theme: &Theme) -> (El, Value<f32>) {
    let done = Value::new(0.);
    let bar = theme.progress(&done).w(240.).access_label("Copying");
    (div().flex_row().items_center().gap(12.).child(theme.spinner()).child(bar), done) // later: done.set(ui, 0.5)
}
```

`Theme::meter(value, range, good)` shows where a value is in its range, such as the space used on a
disk. `good` is the part of the range that is as it should be: the bar has the theme's `success`
colour in it and its `warning` colour outside, and a cut marks each limit. A disk of 500 GB may be
good in `0. ..=450.`, and a battery in `20. ..=100.`.

`Theme::rolling_number(value, format)` is a number whose digits roll to their next value, for a price or a
counter that the user watches change. They roll up when the number grows and down when it falls. `format` says
how it is written, as in `theme.rolling_number(&price, |v| format!("€{v:.2}"))`. Set the `Value` to change it.

### Cards in depth

Some widgets are there to be looked at: use one or two in an app, for what the page is about.

| Widget | What it is |
| --- | --- |
| `card_ring(cards, size, chosen, on_change)` | Cards on a ring that turns, for 5 to 12 pictures or products |
| `card_flow(cards, size, chosen, on_change)` | A row, of which the chosen card stands in front and the others lean away |
| `card_pile(cards, size, chosen, on_change)` | A pile, of which the upper card is thrown aside and goes under the others |
| `tilt_card(content)` | A card that leans to the pointer and catches the light |
| `flip_card(front, back, turned, on_change)` | A card with two sides that turns over at a press |
| `raised_button(label)` | A button that goes down under the finger like a key |
| `loading_screen(label, share, on_open)` | A cover with a sign and a bar, which opens like a blind when `share` is 1 |

```rust
use organza::{El, ImageId, img, size};
use organza_widgets::{Theme, Value};

fn covers(theme: &Theme, albums: &[(String, ImageId)], playing: &Value<usize>) -> El {
    let cards = albums.iter().map(|(name, cover)| (name.as_str(), img(*cover)));
    theme.card_flow(cards, size(240., 240.), playing, |_, album| println!("play {album}")).access_label("Albums")
}
```

The ring, the row and the pile are used alike: a drag, a wheel that goes sideways, a press on a card, the arrow keys, Home
and End bring a card to the front, and `on_change` hears its index. They have one stop for Tab. The cards have the size that you
say and round corners of 16 px. All of these rest when nobody uses them, but the loading screen, which asks for frames as
long as it covers the page. With reduced motion the cards are at their new places at once, and nothing leans.
`cargo run -p organza-desktop --example depth` shows all of them.

### Widgets that move for a reason

In these the motion says something: where a page came from, how far the finger has to hold, or that the work goes on.

| Widget | What it is |
| --- | --- |
| `launch_bar(items, on_launch)` | Icons that grow under the pointer, for the few places that are used all the time |
| `opening_card(name, card, page, open, on_change)` | A card that opens to a page from where it stands |
| `island(face, more, open, on_change)` | A pill with a word or two that grows to show more, as for the song that plays |
| `before_after(before, after, at, on_change)` | Two pictures on each other with a line between them to drag |
| `wheel_picker(options, chosen, on_change)` | A drum that is turned to an option, for a small window |
| `work_button(labels, work, on_press)` | A button that shows whether its work goes on, is done or has failed |
| `hold_button(label, on_confirm)` | A button to hold for what cannot be taken back |
| `busy_card(content, busy)` | A card with a light that runs round its border while something goes on |
| `endless_row(items, speed)` | Items that go by without an end, such as the names of customers |
| `confetti(page, bursts)` | A page over which confetti flies when something long is done |

```rust
use organza::{El, div};
use organza_widgets::{Theme, Value, Work};

fn publish(theme: &Theme, work: &Value<Work>, done: &Value<usize>) -> El {
    let begins = work.clone();
    let send = theme.work_button(["Publish", "Publishing", "Published", "Try again"], work, move |ui, _| {
        // Send it from here, and set `Work::Done` or `Work::Failed` when the answer is there.
        begins.set(ui, Work::Busy);
    });
    let discard = theme.hold_button("Hold to discard", |_, _| println!("discarded"));
    theme.confetti(div().size_full().flex_row().items_start().gap(12.).p(24.).child(send).child(discard), done)
}
```

The bar, the drum and the line have one stop for Tab, and the arrow keys, Home and End move them. The card and the island open by
Enter or Space and close by Escape, and then have the focus again. Who cannot hold a key presses the button to hold twice. All
rest when nobody uses them, but three: `work_button` and `busy_card` ask for frames while the work goes on, and `endless_row` for as
long as it is in view and nobody is on it, so have one on a page at most. With reduced motion everything is at its new place at once,
and there is no confetti: say in words too what has been done.
`cargo run --release -p organza-desktop --example motion` shows all of them.

### Widgets for every day

Parts that many apps have and that take long to do well.

| Call | What it is |
| --- | --- |
| `board(columns, cards, layout, options, on_change)` | Cards in columns, such as what is to do, in work and done, that the user moves from one to another |
| `sortable(items, order, options, on_change)` | A list that the user puts in order |
| `date_range_picker(days, options, on_change)` | A field that opens a calendar for all days from one to another. `range_calendar` is that calendar on the page |
| `range_slider(range, options, words, on_change)` | A slider with two knobs, for a price from one to another, with bars over it that say how much there is |
| `file_drop(options, on_files)` | A place to drop files on, or to press and choose them |
| `file_row(name, bytes, state, options, on_act)` | A file that is sent, is there or has failed, with a button to try again |
| `timeline(items, now)` | What happened and what is to come, on a line that runs as far as it is now |
| `activity_grid(first, counts, options, words)` | A year in small squares, the stronger the more was done on a day |
| `picture_grid(pictures, options)` | Small pictures that open a viewer, in which they are zoomed, turned and closed by hand |
| `dark_switch(name, is_dark, on_change)` | A sun or a moon that turns the page from light to dark in a circle that grows from it |

Two more open over the page: `open_pictures(ui, pictures, at, options)` is the viewer alone, and `open_tour(ui, steps, options,
on_end)` goes through the page part by part for who is new in the app.

```rust
use organza::{El, Slot, div, text};
use organza_widgets::{BoardCard, BoardOptions, Theme, TourOptions, TourStep, Value};

fn plan(theme: &Theme, layout: &Value<Vec<Vec<usize>>>) -> El {
    let tasks = ["Draw the icon", "Write to Ada", "Order the paper"];
    let cards = tasks.map(|task| BoardCard::new(task, text(task)));
    let board = theme.board(["To do", "In work", "Done"], cards, layout, &BoardOptions::default(), |_, layout| {
        // One list for each column, with the places of its cards in `tasks`: keep it.
        println!("{layout:?}");
    });
    let (plan, guide) = (Slot::default(), theme.clone());
    let at = plan.clone();
    let help = theme.button("Show me around").on_click(move |ui, _| {
        let steps = [
            TourStep::new("Welcome").words("One thing to know before you begin."),
            TourStep::new("The plan").words("Pull a card to another column.").at(&at),
        ];
        guide.open_tour(ui, steps, &TourOptions::default(), |_, is_done| println!("{is_done}"));
    });
    div().flex_col().items_start().gap(12.).child(help).child(board.slot(&plan))
}
```

**Boards and lists.** A card is known by its name, so give each one of its own. It is one stop for Tab: the arrow keys go from card
to card, Space lifts one, the arrow keys move it then, Space puts it down and Escape puts it back. A list is moved in the same way,
and by the dots at the left of a row. A screen reader says how, in the words of `BoardOptions`, which the app gives in the language of its user.
`BoardColumn::new("In work").most(3)` says how many cards a column should have: the number beside its name is "2/3" then, and warns when
there are more.

**Files.** `FileDropOptions::extensions` says which files are taken; the first three others are named in the place as refused. The app sends them
from another thread and sets the state of each row: `Waiting`, `Sending` with how much of it is there, `Done` or `Failed` with why.
In a browser no files come.

**Pictures.** The wheel zooms at the pointer, a double press zooms in and out, a drag turns to the next picture or, up and down,
closes the viewer. The arrow keys, Home, End, `+`, `-`, `0` and Escape do the same. For large photos give `Picture::small` a copy that
was [decoded small](#images-and-icons), or the grid draws all of their pixels. `Picture::at` says where on a page of your own a
picture grows from.

`PictureOptions::wall` hangs the pictures of a grid as photos on a wall: in columns, each as high as its shape makes it. They come one
after the other, and glide to their new places when a wider window has room for one more column or a view draws the wall with other
photos. The grid is one stop for Tab, and the arrow keys go over it. An open photo is not on the page too: it flies out of its place, and
back when it closes.

**Tours.** `TourStep::at` takes the `Slot` of a part, which is scrolled into view, lit and pointed at; a step without one stands in the
middle. Next, Back, the arrow keys and a press on the lit part go on and back, and Skip or Escape ends it. `on_end` tells whether the user
saw the last step: keep that, so that the tour comes once.

**From light to dark.** `dark_switch` calls `on_change`, which draws the page in the other theme, and lets the new page grow in a
circle over a picture of the old one. `theme_wave(ui, from, change)` does the same for any other change of the look. The page is new
at once, and takes clicks and keys. In a browser, on iOS and on Android it changes without the circle. Call `Toasts::set_theme` too, for the
messages to come.

None of them asks for a frame at rest, and with reduced motion everything is at its new place at once.
`cargo run --release -p organza-desktop --example everyday` shows all of them but the sortable list on one page.

### Widgets that are half an app

Four larger ones, each with its own keys, gestures and state. For nodes with links between them see the
[`node_graph`](#nodes-with-links-and-a-plan-by-days), and for a globe [data that lives](#data-that-lives).

| Call | What it is |
| --- | --- |
| `tiles(tiles, places, options, on_change)` | The parts of a dashboard on a grid, which the user moves and makes larger or smaller |
| `week_schedule(first, events, options, on_act)` | The days of a week with their hours, and events that are pulled to another time |
| `picture_crop(image, area, options, on_change)` | A picture with a frame around the part to keep. `crop_image` makes a picture of the part |
| `flow_menu(items, open)` | Names in a row that open one panel, which flows from name to name |

```rust
use organza::{El, div, text};
use organza_widgets::{
    Date, ScheduleAct, ScheduleEvent, ScheduleOptions, Theme, Tile, TileOptions, TilePlace, Tone,
};

fn desk(theme: &Theme, monday: Date, events: Vec<ScheduleEvent>) -> El {
    let week = theme.week_schedule(monday, events, &ScheduleOptions::default(), |_, act| match act {
        ScheduleAct::Change(event, to) => println!("event {event} is at {} on {} now", to.from, to.day),
        act => println!("{act:?}"),
    });
    let tiles = [
        Tile::new("This week", week.access_label("This week").flex_1().min_h_0()).least(5, 4),
        Tile::new("Orders", text("12,480").text_size(28.)).beside(theme.badge("+4%", Tone::Success)),
    ];
    let places = vec![TilePlace::new(0, 0, 8, 6), TilePlace::new(8, 0, 4, 2)];
    let tiles = theme.tiles(tiles, places, &TileOptions::default(), |_, places| {
        // Where each tile is now: keep it.
        println!("{places:?}");
    });
    div().size_full().overflow_y_scroll().p(24.).child(tiles)
}
```

**Tiles.** A tile is moved by its head and changes its size by its corner. The others make room, and all lie as high as
they can. A tile is known by its name, so give each one of its own. What is on a tile and is to fill it takes
`flex_1().min_h_0()`. For a narrow window give other places, on a grid of fewer `TileOptions::columns`. A finger scrolls
the page, and takes a tile once it has rested on its head or its corner for a moment.

**A week.** The events are the app's: `on_act` says what the user did as a `ScheduleAct`. A moved event stays where it
was put. A new one shows once the app adds it, and one to be removed goes once the app takes it away.
`ScheduleOptions::calendar` has the names of the days and the day of today, `now` the time for the line in it, and
`days` makes it a single day or a week of work. The schedule has no clock and knows no time zones. An event goes by
whole steps from the time that it had, so one at 9:10 stays at 9:10 on another day. A finger scrolls the hours
and, where they end, the page. It takes an event once it has rested on it for a moment. For a menu on an event chain
`on_press` to the schedule: a press of the right button gets there from events and from free time.

**Cropping.** The part is in shares of the picture, so it stays right for a larger copy of it. `CropOptions::aspect`
keeps its form, `round` shows it as a circle, and `least` is the least size in pixels. `crop_image` copies pixels: call
it when the user saves, not on each change.

**The menu.** `FlowItem::links` opens links with an icon and some words, `FlowItem::new` what the app makes for it, and
`FlowItem::link` opens nothing and is pressed. It opens under the pointer after a short while and at once by a press,
and stays open on the way from the name to the panel, and while a hand holds something on it. A press elsewhere, Escape
and another size of the window close it. If the focus was in it, that goes back to the name. The list of a select or a
popover on the panel belongs to it, and keeps it open. An open panel stays as it is when the app draws the page again,
and its links do what they say. The panel is never wider than the window: text on it breaks, and links stand in one
column where there is no room for two.

None of them asks for a frame when nobody uses it. With reduced motion everything is at its new place at once.
`cargo run --release -p organza-desktop --example studio` shows all four on one page, with a graph and a globe.

### Buttons with icons, and text areas

`Theme::icon_button(icon, name)` is a square button as high as the others. The name is what a
screen reader says; `Theme::tooltip` shows it to everyone else. `Theme::text_area(text)` is a text
field for several lines. It has room for three, and grows with its text up to a `max_h`.

```rust
use organza::{El, Icon, Ui, div, icons};
use organza_widgets::Theme;

fn write_a_note(ui: &mut Ui, theme: &Theme) -> El {
    let plus = ui.add_icon(Icon::from_svg(icons::PLUS).expect("a valid icon")); // once, and keep the id
    let add = theme.icon_button(plus, "Add a picture").on_click(|_, _| println!("add"));
    let words = theme.text_area("").placeholder("Write a note").max_h(200.).flex_1();
    div().flex_row().items_start().gap(8.).child(words).child(theme.tooltip(add, "Add a picture"))
}
```

### Buttons that stay pressed, and buttons with a menu

| Call | What it is |
| --- | --- |
| `theme.toggle_button(label, on, on_change)` | a button that stays pressed until the next press |
| `theme.icon_toggle(icon, name, on, on_change)` | the same with an icon, as high as an icon button |
| `theme.toggle_group(options, on, on_change)` | some of these side by side, of which any number is on |
| `theme.menu_button(label, menu)` | a button with an arrow, which opens a menu under it |
| `theme.split_button(label, menu, on_click)` | a button that does the usual thing, with an arrow for the other ways |

A toggle group takes and gives the indices of those that are on, from the lowest. It is one stop for Tab, and the arrow
keys move the focus in it without a change. For one of several use a segmented control.

```rust
use organza::{El, Menu, MenuItem};
use organza_widgets::Theme;

fn tools(theme: &Theme) -> El {
    let ways = Menu::new("More ways to save")
        .item(MenuItem::new("Save as…", |_| println!("save as")))
        .item(MenuItem::new("Save a copy", |_| println!("save a copy")));
    theme
        .toolbar()
        .access_label("Document")
        .child(theme.toggle_group(&["Bold", "Italic", "Underline"], vec![0], |_, on| println!("on: {on:?}")))
        .child(theme.toggle_button("Wrap lines", true, |_, on| println!("wrap: {on}")))
        .child(theme.split_button("Save", ways, |_, _| println!("save")))
}
```

A press, Enter, Space or Down opens the menu. A key highlights its first item, and a press none. `Theme::open_menu_under(ui, owner, menu)`
opens such a menu under any element. It follows the element, and goes above it when there is no room below.

### Cards, signs and callouts

These only show something, and none of them has a state of its own:

| Call | What it is |
| --- | --- |
| `theme.card()` | a box with a border around what you chain with `child` |
| `theme.group_box(title)` | a card with a title, which names it for a screen reader |
| `theme.divider()` | a line across a column, or upright in a row |
| `theme.avatar(name, picture)` | a round picture, or the first letters of the name |
| `theme.badge(words, tone)` | a few words or a count on a small pill |
| `theme.key_cap(&key)` | a shortcut in the words of the system |
| `theme.callout(tone, title, words)` | a note, a warning or an error that stays in the page |
| `theme.skeleton()` | a plain shape in the place of what is still loading. It stands still |
| `theme.empty_state(title, words)` | what a list shows when there is nothing in it |
| `theme.description_list(rows)` | names with their values in two columns, such as "Size" with `text("12 MB")` |

`Tone` is `Note`, `Success`, `Warning` or `Danger`. It picks a colour of the theme (`muted`, `success`,
`warning`, `danger`), and the sign of a callout. The words are in the text colour on every tone. A
`child` chained on a callout stands at its right, and one on an empty state under its words: both are
places for a button.

```rust
use organza::{El, Role, div};
use organza_widgets::{Theme, Tone};

fn inbox(theme: &Theme, is_loading: bool, is_offline: bool) -> El {
    let line = || theme.skeleton().h(40.);
    let list = if is_loading {
        let lines = div().role(Role::Progress).access_label("Loading the messages");
        lines.flex_col().gap(8.).children((0..4).map(|_| line()))
    } else {
        let write = theme.button("Write one").on_click(|_, _| println!("write"));
        theme.empty_state("No messages", "What people send you comes here.").child(write)
    };
    let offline = theme
        .callout(Tone::Warning, "You are offline", "New messages come when you are back.")
        .access_label("Warning")
        .child(theme.button("Try again"));
    div().flex_col().gap(16.).when(is_offline, |page| page.child(offline)).child(theme.card().child(list))
}
```

### Popovers, drawers and toasts

Each of them opens over the page from a handler:

| Call | What it opens | What closes it |
| --- | --- | --- |
| `theme.open_popover(ui, owner, content)` | a small panel beside `owner`, which it follows | a press outside, Escape |
| `theme.open_drawer(ui, side, content)` | a panel that slides in from the left, the right or the bottom over the dimmed page | a press beside it, Escape |
| `theme.toasts().show(ui, "Saved")` | a message at the bottom right | five seconds, a press on it, or a pull to the right |

The first two take the focus and give it back, and return the overlay for
`Ui::close_overlay`. A toast takes no focus. Make one `Toasts` for a window and clone it
into the handlers, so that all messages lie on one pile, the newest in front. The pile spreads
under the pointer, and no message goes while the pointer or the keyboard's focus is on it. Of those that go by
themselves there are three at most. A screen reader says a message when it comes.

| Call | What the message has |
| --- | --- |
| `toasts.show(ui, "Saved")` | words, for five seconds |
| `toasts.show_with(ui, "Message deleted", "Undo", run)` | a word to press too, for ten seconds |
| `toasts.add(ui, Toast::new("Not sent").words("You are offline.").tone(Tone::Danger).stays())` | a sign, more words, a button with `action`, and `stays` until it is pressed |
| `toasts.task(ui, "Sending 3 photos")` | a spinner while something goes on. `say` changes its words, and `end` puts another message in its place |

`theme.hover_card(el, content)` shows a panel under `el` when the pointer rests on it for half a second, or when it has the focus
from the keyboard for as long. The panel stays while the pointer or the focus is on either of them, so a button in it can be
pressed. It takes no press from the page: one on `el` closes the panel and does what it does without it. Escape closes the
panel while the focus is on `el` or in the panel.
`content` is a closure, called each time that the panel opens. A touch screen has no pointer that rests, so what is in the
panel has to be somewhere else too.

```rust
use organza::{El, div};
use organza_widgets::{DrawerSide, Theme};

fn tools(theme: &Theme) -> El {
    let toasts = theme.toasts();
    let (popover, drawer) = (theme.clone(), theme.clone());
    div()
        .flex_row()
        .gap(8.)
        .child(theme.button("Filter").on_click(move |ui, button| {
            popover.open_popover(ui, button, popover.checkbox("Only unread", false, |_, _| {}));
        }))
        .child(theme.button("Menu").on_click(move |ui, _| {
            drawer.open_drawer(ui, DrawerSide::Left, drawer.button("Inbox"));
        }))
        .child(theme.button("Delete").on_click(move |ui, _| {
            toasts.show_with(ui, "Message deleted", "Undo", |_| println!("back again"));
        }))
}
```

### Numbers, dates, colours and long choices

| Call | What it is |
| --- | --- |
| `theme.number_field(value, range, step, on_change)` | a field for a number with two arrows, which step it for as long as they are held |
| `theme.combobox(options, chosen, on_change)` | a field that finds one of many options as the user types |
| `theme.multi_select(options, chosen, on_change)` | the same for several of them, each shown as a tag with a cross |
| `theme.time_field(time, options, on_change)` | a field for a time of the day, with arrows that step the hour or the minute |
| `theme.code_field(pattern, code, on_change)` | a cell for each character of a one-time code |
| `theme.shortcut_field(keys, options, on_change)` | a field that takes a shortcut from the keyboard |
| `theme.date_picker(date, options, on_change)` | a field that opens a calendar |
| `theme.calendar(date, options, on_change)` | that calendar on the page |
| `theme.color_picker(color, options, on_change)` | a field that opens a panel for a colour |
| `theme.color_panel(color, options, on_change)` | that panel on the page |

A number field takes what was typed at Enter and when the user leaves it, brings it into the
range and shows as many digits after the point as the step has. Words that are no number give
way to the last one. The combobox finds the options with every word that was typed, and puts the
chosen option back when the user leaves without choosing. Only the options in view are nodes, so it
serves thousands of them; for a few, use a select. The list of a multi select stays open while the user
chooses, and `on_change` gets the indices of all that are chosen, in the order they were chosen in.

A time field shows `--:--` while it has no time. Digits fill the hour and go on to the minute. `TimeOptions` has the first and
the last time that can be given, and says whether the hours go to twelve and whether the seconds have a place. A
time outside of them gives way to the nearest one when the user leaves the field.

In the pattern of a code field `0` is a digit, `a` a letter or a digit, and `A` makes the letter a capital. Anything else
stands between the cells, as the line in `"000-000"`. A code pasted into any cell fills them all. `on_change` gets the
code without the line and without empty cells, at each change: it is whole when it is as long as there are cells. When
the focus comes to a whole code, what is typed starts a new one, for a code that was wrong.

A press on a shortcut field has it wait for the keys. The next ones with Command, Control or Option (Alt) are the shortcut,
and so is a function key alone. They come to the field also when a menu item has them. Escape and going away leave it as it was, and
Backspace or the cross takes it away, which gives `None`. It holds a `Key`, which `MenuItem::shortcut` takes.

A `Date` is a year, a month and a day. `CalendarOptions` has the names of the months and the days, which are English until
you give others, the first and the last day that can be chosen, and today: the calendar
has no clock, so the app says which day it is.

```rust
use organza::{El, div};
use organza_widgets::{CalendarOptions, Date, Theme};

fn trip(theme: &Theme, now: i64) -> El {
    // The seconds of the user's clock since 1970: organza_files::local_time gives them.
    let today = Date::from_seconds(now);
    let options = CalendarOptions { today: Some(today), first: Some(today), ..Default::default() };
    let cities = ["Lisbon", "London", "Lyon", "Madrid", "Milan"];
    div()
        .flex_col()
        .gap(12.)
        .child(theme.combobox(&cities, 0, |_, city| println!("city {city}")).access_label("City"))
        .child(theme.date_picker(None, &options, |_, date| println!("on {date}")))
        .child(theme.number_field(2., 1. ..=9., 1., |_, people| println!("{people} people")).access_label("People"))
}
```

The panel for a colour has an area for its saturation and brightness, a strip for its hue and a field for its code. With
`ColorOptions { opacity: true, .. }` it has a strip for the opacity too, and `ready` puts colours below it that one press
takes. A press or a drag goes to a place, and the arrow keys go by one step, or by ten with Shift. `on_change` is called
at each change, also while the user drags. A `Color` is read from its code and written as one:
`"#2f6fed".parse::<Color>()` and `color.to_string()`, with two more digits when it is not opaque.

```rust
use organza::{Color, El, rgb};
use organza_widgets::{ColorOptions, Theme};

fn ribbon(theme: &Theme, saved: &str) -> El {
    let color: Color = saved.parse().unwrap_or(theme.accent);
    let ready = [0x2743d6, 0xf5ae0a, 0xd9364f].map(rgb).to_vec();
    let options = ColorOptions { ready, ..Default::default() };
    theme.color_picker(color, &options, |_, color| println!("a ribbon in {color}"))
}
```

### Forms

`Theme::field(label, control)` puts a label over a control, and a `hint` or an `error` under it. The app says when
something is wrong. This form says nothing before the first try, and from then on looks again at each change:

```rust
use organza::{El, View, div};
use organza_widgets::Theme;

#[derive(Default)]
struct SignUp {
    name: String,
    days: Vec<usize>,
    tried: bool,
}

impl SignUp {
    fn wrong_name(&self) -> Option<&'static str> {
        self.name.trim().is_empty().then_some("Write your name")
    }

    fn wrong_days(&self) -> Option<&'static str> {
        self.days.is_empty().then_some("Choose one day at least")
    }
}

fn draw(form: &SignUp, view: &View<SignUp>) -> El {
    let theme = Theme::light();
    let name = view.on_text(|s: &mut SignUp, name| s.name = name.into());
    let days = view.on_value(|s: &mut SignUp, days| s.days = days);
    let send = view.on(|s: &mut SignUp| {
        s.tried = true;
        if s.wrong_name().or(s.wrong_days()).is_none() {
            println!("{} comes on {} days", s.name, s.days.len());
        }
    });
    let said = |wrong: Option<&'static str>| wrong.filter(|_| form.tried);
    let name = theme.text_field(&form.name).w_full().on_change(name);
    let days = theme.multi_select(&["Monday", "Tuesday", "Friday"], &form.days, days).w_full();
    div()
        .w(320.)
        .flex_col()
        .gap(16.)
        .child(theme.field("Name", name).hint("As in your passport").error(said(form.wrong_name())))
        .child(theme.field("Days", days).error(said(form.wrong_days())))
        .child(theme.primary_button("Send").on_click(send))
}
```

While there is an error the control has a border in the `danger` colour, and the words of the error stand in the place of the
hint. Without a view give `error` a `Value`, and set that. Empty words mark the control and leave the hint, for two
controls that are wrong together, such as a name and a password.

A press on the label focuses the control, and a screen reader names the control by it. The control keeps its width: give it
`w_full` to fill the form. An empty label takes no room, for a checkbox, which has words of its own. `child` takes a field
as it is. For more builders on it, make an element of it first: `El::from(field).flex_1()`.

A control of your own is marked in the same way when it has an `invalid_border_color`. `El::invalid` marks an element and all
that is in it, and `Ui::set_invalid` changes it later. It changes only the look, so say in words what is wrong.

### A code editor

`Theme::code_editor(lang, code)` gives a handle: keep it in the state of the app and put its `el()` on the page, with a
height. The language is named as after a code fence, such as `rust`, `js`, `python` or `diff`, and gives the colours. Only the lines
in view are nodes, so a file of a hundred thousand lines scrolls as fast as one of a hundred.

```rust
use organza::{El, div};
use organza_widgets::{CodeEditor, CodeOptions, Theme};

/// The editor goes into the state of the app, and the element on its page.
fn source(theme: &Theme, code: &str) -> (CodeEditor, El) {
    let options = CodeOptions { tab: 2, ..Default::default() };
    let editor = theme.code_editor("rust", code).options(options);
    let editor = editor.on_change(|_, editor| println!("{} lines now", editor.line_count()));
    let page = div().size_full().flex_col().child(editor.el().flex_1());
    (editor, page)
}
```

A new line starts as far to the right as the one before it, and one step more after an open bracket. A bracket or a quote
that is typed gets its other half. A press sets the caret, two take the word, three the line, and a press on a number takes
its line. With nothing selected, copy and cut take the whole line. These keys are the editor's, where `Cmd` is Control on
Windows and Linux:

| Keys | What they do |
| --- | --- |
| Tab, Shift+Tab | moves the selected lines a step to the right or left. With nothing selected, Tab types spaces to the next step |
| Cmd+] and Cmd+[ | the same, wherever the caret is |
| Cmd+/ | makes the lines comments, or code again |
| Option+Up, Option+Down (Alt) | moves the lines up or down |
| Cmd+Shift+K | deletes the lines |
| Escape | takes the selection away, and then leaves the editor: Tab goes on from there |

`text` and `set_text` read and replace the code, `selection`, `select` and `insert` work at a `CodePlace`, which is a line and a
byte in it, both from 0, and `undo` and `redo` are for buttons. `text` puts the whole code together, so do not call it at each
letter of long code. In a `View`, draw the editor with the same code again and what the user typed stays. Give it other
code, and that takes its place. To go back to the code that it began with, call `set_text`.

An editor that the app keeps may leave the page and come back, as one of several tabs does. Its code, the caret, the steps to
undo and how far it is scrolled stay. Editors that take turns in one place each have their own.

`CodeOptions` turns the numbers off, makes the code `read_only`, and sets the font, the size, the colours and whether
Tab types a tab. `Theme::code_colors` are the colours for the theme, `highlight` colours a code that is not edited, and
`CODE_FONT` names a font with letters of one width on each system. The editor does not fold code, wrap lines, search, or
have more carets than one, and it knows a language by its words, not by its grammar.

### A terminal

`organza-terminal` is a crate of its own. `Terminal::run(theme, command)` gives a handle: keep it in the state of the app and
put its `el()` on the page, with a height. The program starts once the terminal has a size there, and `shell()` is the
command for the shell of the user.

```rust
use organza::{El, div};
use organza_terminal::{Terminal, TerminalOptions, shell};
use organza_widgets::Theme;

/// The terminal goes into the state of the app, and the element on its page.
fn console(theme: &Theme) -> (Terminal, El) {
    let options = TerminalOptions { text_size: 12., scrollback: 50_000, ..Default::default() };
    let terminal = Terminal::run(theme, shell())
        .options(options)
        .on_title(|_, title| println!("{title}"))
        .on_exit(|_, end| println!("the shell has ended: {end:?}"));
    let page = div().size_full().flex_col().child(terminal.el().flex_1());
    (terminal, page)
}
```

Any `std::process::Command` runs in it, with its arguments, folder and variables. The program ends when the last clone of
the handle is gone and the terminal is not on the page. On Windows this needs version 1809 of Windows 10 or a newer one: an
app with this crate does not start on an older one. The browser, iOS and Android run no programs, and the terminal says so.

`go_to_folder` has the shell go to a folder, as a file manager wants it, and returns whether it was told to. It types nothing
while a program runs, in the middle of a command, or after the user has begun to type one: `waits_for_command` says when it
would. `runs_program` says whether a program would end with the terminal, so that the app can ask before it quits, and
`on_key` hears of each key before the program does, for the key that closes the terminal. The shells that it knows are
`bash`, `zsh`, `fish`, `ksh` and, from `shell()` on Windows, PowerShell, which says itself when it shows its prompt.

A terminal without a program shows what the app gives it, such as the output of a build or of a computer far away:

```rust
use organza::Ui;
use organza_terminal::Terminal;
use organza_widgets::Theme;

fn remote(theme: &Theme, send: impl Fn(Vec<u8>) + 'static) -> Terminal {
    Terminal::new(theme)
        .on_input(move |_, bytes| send(bytes))
        .on_resize(|_, (columns, rows)| println!("tell the other side: {columns} by {rows}"))
}

/// Call this with what comes from there. A line ends with `\r\n`.
fn received(ui: &mut Ui, terminal: &Terminal, bytes: &[u8]) {
    terminal.feed(ui, bytes);
}
```

It does what programs expect of `xterm-256color`: 16, 256 and all colours, the page of its own that an editor fills, the
mouse, pasted text with marks, and letters of two columns. The colours are those of the theme, or `TerminalOptions::colors`.
There are no pictures in it, no links, and no way for a program to read the clipboard or to write to it.

| Keys and mouse | What they do |
| --- | --- |
| Cmd+C and Cmd+V, Control+Shift+C and V on Windows and Linux | copies what is selected, and pastes |
| A press and a drag, two presses, three | selects letters, a word, a line with all its rows. Shift extends it |
| Shift with the mouse | selects also when the program has the mouse |
| The wheel, Shift+PageUp and Shift+PageDown | scrolls through the rows that went off the screen |
| Control+Tab | leaves the terminal. Tab goes to the program |
| Insert, also with Shift or Control | goes to the program, and neither copies nor pastes |
| Cmd+Left, Cmd+Right and Cmd+Backspace on macOS | goes to the start or the end of the line, and deletes up to its start |

`send` types for the user, `paste` pastes a text, `text` and `selected_text` read the rows, and `clear` forgets those that
scrolled away. In a `View`, draw the terminal again and its program runs on.

### Tables and trees

`Theme::table(columns, count, cell)` asks `cell` for the words of a cell by its row and its
column, and only for the rows in view: a table of a million rows is made and scrolled in the
time that one of a thousand takes. A drag at the edge of a title sets the width of its column,
and so does Shift with Left or Right on a title. With `on_sort` a press on a title sorts: your function puts your
own data in order, and the table shows it again. After any other change of the data call `refresh`.

```rust
use std::cell::RefCell;
use std::rc::Rc;

use organza::El;
use organza_widgets::{Column, Theme};

fn files(theme: &Theme, files: Vec<(String, u64)>) -> El {
    let count = files.len();
    let files = Rc::new(RefCell::new(files));
    let (sorted, opened) = (files.clone(), files.clone());
    let table = theme
        .table([Column::new("Name", 240.), Column::new("Bytes", 100.).right()], count, move |row, column| {
            let (name, bytes) = &files.borrow()[row];
            if column == 0 { name.clone() } else { bytes.to_string() }
        })
        .on_sort(move |_, column, down| {
            let mut files = sorted.borrow_mut();
            if column == 0 { files.sort() } else { files.sort_by_key(|file| file.1) }
            if down {
                files.reverse();
            }
        })
        .on_open(move |_, row| println!("open {}", opened.borrow()[row].0));
    table.el().h(300.)
}
```

`Theme::tree(items)` shows items under items. A `TreeItem` has an id that you pick, by which
`on_select` and `on_open` name it, and `set_items` keeps open what was open. Right and Left open and close an item, and a letter goes
to the next one that starts with it.

```rust
use organza::El;
use organza_widgets::{Theme, TreeItem};

fn project(theme: &Theme) -> El {
    let src = TreeItem::new(1, "src").open().child(TreeItem::new(2, "main.rs")).child(TreeItem::new(3, "page.rs"));
    let tree = theme.tree([src, TreeItem::new(4, "Cargo.toml")]).on_open(|_, id| println!("open {id}"));
    tree.el().h(300.)
}
```

With `on_select_rows` the user selects several rows of a table, and with `on_select_items` several items of a tree: a
press with Command, or Control on Windows and Linux, adds one or takes it out, Shift selects up to one, also with the
arrow keys, and Command-A selects all. `selected_rows` and `selected_items` give them, and `select_rows` and
`select_items` set them. A table knows its rows by their number, so a press on a title leaves none selected,
unless your function for `on_sort` selects the rows of the same things again with `select_rows`, as `examples/tables.rs` in
`organza-desktop` does. A `refresh` keeps the numbers: do the same after one that shows another order.

`Table::icon(column, icon)` puts an icon before the words of a column, given by the row, and `TreeItem::icon` one
before the label of an item.

`on_move` lets the user drag the selected rows to another place. A line shows where they go, and the rows scroll when the
pointer is near their edge. Option (Alt) with Up and Down does the same by the keyboard, and Escape ends a drag. Your
function moves them in your own data. In a tree they also go into an item, which has a frame then: into each that has items
under it, and into a `TreeItem::folder`. The function gets a `TreePlace`, and gives the tree its new items with `set_items`.

```rust
use std::cell::RefCell;
use std::rc::Rc;

use organza::{El, IconId};
use organza_widgets::{Column, Theme};

fn songs(theme: &Theme, names: Vec<String>, note: IconId) -> El {
    let count = names.len();
    let names = Rc::new(RefCell::new(names));
    let moved = names.clone();
    let table = theme
        .table([Column::new("Song", 240.)], count, move |row, _| names.borrow()[row].clone())
        .icon(0, move |_| Some(note))
        .on_select_rows(|_, rows| println!("{} selected", rows.len()))
        .on_move(move |_, rows, before| {
            let mut names = moved.borrow_mut();
            let at = before - rows.iter().filter(|&&row| row < before).count();
            let taken: Vec<String> = rows.iter().rev().map(|&row| names.remove(row)).collect();
            names.splice(at..at, taken.into_iter().rev());
        });
    table.el().h(300.)
}
```

A finger scrolls the rows and drags none of them.

`Table` and `Tree` are handles: a clone is the same one. Keep one to `select` a row or show other data. One that the app
keeps may leave the page and come back: it is sorted, scrolled and open as the user left it, with the same rows selected.
The rows scroll by themselves, so give the element a height, or `flex_1` in a column that has one.

### Charts

`Theme::chart(names, series)` draws `Series::bars`, `Series::line` and `Series::area` over one axis, which ends at round
numbers. Several series get a legend. The pointer over a place, the arrow keys, or a tap show all values there.

```rust
use organza::{El, div};
use organza_widgets::{Series, Theme};

fn sales(theme: &Theme) -> El {
    let months = ["Jan", "Feb", "Mar", "Apr"];
    let series = [Series::bars("Sold", [12., 18., 9., 24.]), Series::line("Planned", [10., 14., 18., 22.])];
    let chart = theme.chart(months, series).format(|v| format!("{v} k")).el().access_label("Sales by month");
    let disk = theme.pie_chart([("Photos", 120.), ("Apps", 64.), ("Free", 72.)], |gb| format!("{gb} GB"));
    div().flex_col().gap(24.).child(chart).child(disk)
}
```

`stacked` puts bars and areas on each other, `range` sets the ends of the axis, and a value that is no number leaves a gap. A chart
is a handle: `set` shows other values, and only what differs is changed, so a chart of what a server does now can change each
second. The colours of the series are told apart by people who see fewer colours, in both themes. There is one axis and no
zoom, and a chart draws all of its points: give it as many as it is wide, not a million.

### Cards that say one thing

A dashboard is made of small cards, each with one number, one picture or one control. `Theme::soft_card` is the card: large
corners and a soft shadow in place of a border. For what lies on it there are:

| To show | |
| --- | --- |
| How far something is | `progress_ring`, `journey` with a mark on a bow, `route_map` with a way on a small map |
| How a plan goes | `pace_bar` and `pace_ring` with a tick where it would be right by now, `forecast_line` with dots for what is to come |
| How a number went | `sparkline`, `dot_columns`, `pulse_line` for values that come one after the other |
| Time | `countdown`, `day_strip` with a few days of which one is chosen |
| People | `avatar_group`, and `eyes` that look at the pointer |

| To set | |
| --- | --- |
| A value | `dial`, `level` for a volume or a brightness, `waveform` for the place in a sound |
| On or off | `play_button`, `round_toggle` |
| One of a few amounts | `pick_bars` |

```rust
use organza::{El, FONT_SEMIBOLD, div, text};
use organza_widgets::{Theme, Value};

fn storage(theme: &Theme) -> El {
    let (used, percent) = (Value::new(0.72_f32), Value::new(72.));
    let number = theme.rolling_number(&percent, |v| format!("{v:.0}%")).font_weight(FONT_SEMIBOLD);
    let ring = theme.progress_ring(&used).size(72.).access_label("Disk in use").child(number);
    let clean = theme.button("Clean up").on_click(move |ui, _| {
        used.set(ui, 0.38);
        percent.set(ui, 38.);
    });
    let words = div().flex_col().items_start().gap(8.).child(text("Disk").font_weight(FONT_SEMIBOLD)).child(clean);
    theme.soft_card().flex_row().items_center().gap(16.).p(20.).child(ring).child(words)
}

fn heating(theme: &Theme) -> El {
    let shown = Value::new(21.);
    let number = theme.rolling_number(&shown, |v| format!("{v:.1}°"));
    let dial = theme.dial(21., 14. ..=28., 0.5, move |ui, warm| shown.set(ui, warm.into()));
    theme.soft_card().p(20.).child(dial.access_label("Warmth of the kitchen").child(number))
}
```

Most of them take a [`Value`](#a-page-that-follows-from-its-state): set it, and what is drawn goes to the new one from where it is, also when you set
it again on the way or at every frame. A press, a drag and the arrow keys set those that a hand sets. With reduced motion they
are there at once. All ask for no frame at rest: a `countdown` wakes the app once a second. `pulse_line` and `eyes` are handles: put
their `el()` on the page, and `push` a value or let them `blink`. `route_map` draws the streets that you give it in a `RoutePlan`. It
loads nothing, and is no map of the world.

A `pace_bar` fills to the share that is used, and `PaceOptions::pace` puts a tick where it would be right by now: what is over the tick
was used too fast. `planned` adds in a paler shade what is sure to be used yet. Past 1 the bar begins again in the colour of danger, and
shows by how much the limit was passed.

`cargo run --release -p organza-desktop --example cards` shows a page of nineteen such cards, and `-- dark` the same at night.
Each is a function of its own, to copy into an app.

### Two texts compared

`Theme::diff(lang, before, after)` shows what changed between two texts, with the colours of the language, a sign for each line
that went or came, and the words that differ in a line that was changed. Lines far from any change are folded.

```rust
use organza::{El, div, text};
use organza_widgets::{DiffOptions, Theme};

fn review(theme: &Theme, before: &str, after: &str) -> El {
    let options = DiffOptions { side_by_side: true, ..Default::default() };
    let diff = theme.diff("rust", before, after).options(options);
    let (removed, added) = diff.changed_lines();
    let next = diff.clone();
    let button = theme.button("Next change").on_click(move |ui, _| _ = next.next_change(ui));
    let lines = text(format!("{removed} lines out, {added} in")).text_color(theme.muted);
    let bar = theme.toolbar().child(button).child(lines);
    div().size_full().flex_col().child(bar).child(diff.el().flex_1())
}
```

Only the lines in view are nodes, as in the code editor. `context` says how many lines around a change stay, and `set` compares
other texts. It compares two texts that the app has: it reads no repository and no patch file, and lines do not wrap.

### A chat

`Theme::chat(messages)` shows messages with the newest at the end. It stays there while more come, and once the user
scrolls up it stays where they read: a button counts what came since, and goes to the end.

```rust
use organza::{El, div};
use organza_widgets::{Chat, ChatMessage, Theme};

/// The chat goes into the state of the app, and the element on its page.
fn talk(theme: &Theme) -> (Chat, El) {
    let chat = theme.chat([
        ChatMessage::by("Ada", "Did the build work?").time("10:32"),
        ChatMessage::own("It did, thank you.").time("10:33"),
    ]);
    let sent = chat.clone();
    let field = theme.text_field("").placeholder("Message").w_full().on_submit(move |ui, field| {
        let words = ui.input_text(field).unwrap_or_default().to_string();
        sent.push(ui, ChatMessage::own(words));
        ui.set_input_text(field, "");
    });
    let page = div().size_full().flex_col().gap(8.).child(chat.el().flex_1()).child(field);
    (chat, page)
}
```

`ChatMessage::child` puts what a closure makes under the words, such as a picture or a [Markdown](#markdown) document that streams
in. The closure runs again when the chat comes back to the page. `picture` shows a face in place of the first letters of the name.
`set_typing` says that someone writes. `on_top` asks for older messages when the user comes near the first one or the chat is not
full, and only once until `add_older` puts some over it, without a jump. The text can be selected across
messages, and a screen reader says each new one. Every message is a node, so load a long chat in parts.

### An assistant

Three widgets for an app that one talks to: a ball that moves with the voice, the box to ask in, and the steps in which the
assistant thinks. They know no model and no microphone: the app has those, and tells the widgets what goes on.

```rust
use organza::{El, Ui, div};
use organza_widgets::{PromptBox, Theme, ThinkingSteps, Value, Voice};

/// All of it goes into the state of the app, and the element on its page.
struct Assistant {
    voice: Value<Voice>,
    level: Value<f32>,
    steps: ThinkingSteps,
    ask: PromptBox,
}

fn assistant(theme: &Theme) -> (Assistant, El) {
    let (voice, level) = (Value::new(Voice::Idle), Value::new(0.));
    let ask = theme
        .prompt_box("Ask anything", |ui, ask, prompt| {
            println!("{} and {} files", prompt.words, prompt.attachments.len());
            ask.set_busy(ui, true);
        })
        .on_stop(|ui, ask| ask.set_busy(ui, false));
    let steps = theme.thinking_steps("Thinking");
    let ball = theme.voice_bead(["Ready", "Listening", "Thinking", "Speaking"], &voice, &level);
    let page = div().size_full().flex_col().gap(16.).p(24.).child(ball).child(steps.el()).child(ask.el());
    (Assistant { voice, level, steps, ask }, page)
}

fn thinks(ui: &mut Ui, assistant: &Assistant) {
    assistant.voice.set(ui, Voice::Thinking);
    assistant.steps.push(ui, "Reading the report");
}

/// Call it as often as you measure the voice.
fn hears(ui: &mut Ui, assistant: &Assistant, loud: f32) {
    assistant.level.set(ui, loud);
}
```

`voice_bead` is a ball of glass in which colours flow. While it listens and speaks its skin ripples with `level`, from 0 to 1, and
while it thinks its colours wind up. The names are what a screen reader says for each state. Other colours are
`.bg_shader(organza_shaders::bead().colors(…))` on it. It is a shader, so have one on a page, and it takes 220 px unless you set
a `size`: the ball itself takes six tenths of that, and its light the rest.

`prompt_box` grows with its lines. Enter sends, Shift-Enter starts a line, and Tab goes on to the buttons. `attach` puts an `Attachment` with a name, a
note and a picture over the words, `on_files` hears of files that are dropped on it, and `tools` puts what you like before the
button, such as a choice of the model. Each of these gets the box, to change it there. While `set_busy` says that the assistant works, light runs round the box and its button
stops the work.

`thinking_steps` counts the time. `push` begins the next step and gives the one before a check mark, `note` writes under it, and
`finish` folds all of them under another title, which opens them again. For the answer there is
[`stream_text`](#texts-that-move).

An idle ball, a box that is not busy and steps that are finished ask for no frame. With reduced motion the ball stands still and
only its light tells what it does, and the border of the box shines all round.
`cargo run --release -p organza-desktop --example assistant` shows them at work.

### Nodes with links, and a plan by days

Two widgets on which people plan their work. All that is on them is carried by the pointer, and glides where it goes. For cards
in columns there is a [`board`](#widgets-for-every-day). The app holds the places as plain data and gets them again after
each change, so to store them is all that it does. Give a [`Value`](#a-page-that-follows-from-its-state) in their place to set
them from outside, as for an undo.

```rust
use organza::{El, div, point, text};
use organza_widgets::{CalendarOptions, Date, GraphLayout, GraphLink, GraphNode, PlanSpan, PlanTask, Theme};

fn flow(theme: &Theme) -> El {
    let nodes = [
        GraphNode::new(1, "Orders", text("Orders")).inputs(0).flows(true),
        GraphNode::new(2, "Only paid", text("Only paid")).removable(),
        GraphNode::new(3, "Report", text("Report")).outputs(0),
    ];
    let places = [(1, point(0., 40.)), (2, point(180., 0.)), (3, point(380., 40.))];
    let layout = GraphLayout::new(places).links([GraphLink::new(1, 2), GraphLink::new(2, 3)]);
    theme.node_graph(nodes, layout, &Default::default(), |_, layout| println!("{} links", layout.links.len()))
}

fn plan(theme: &Theme, monday: Date) -> El {
    let tasks = [PlanTask::new(1, "Draw the pages").done(0.6), PlanTask::new(2, "Build them").after(1)];
    let spans = vec![PlanSpan::new(1, monday, 3), PlanSpan::new(2, monday.plus_days(3), 5)];
    let options = CalendarOptions { today: Some(monday.plus_days(1)), ..Default::default() };
    theme.day_plan(monday, 14, tasks, spans, &options, |_, spans| println!("{spans:?}"))
}

fn page(theme: &Theme, monday: Date) -> El {
    let both = [flow(theme), plan(theme, monday)];
    div().size_full().flex_col().gap(16.).p(24.).bg(theme.surface).children(both.map(|el| el.flex_1()))
}
```

In the `node_graph` a link is drawn from the port at the right of a node to one at the left of another, and snaps to it. An end that is
pulled off its port goes elsewhere, or away. `inputs` and `outputs` say how many ports a node has. While `flows` is on, light
runs along the links that leave the node. The wheel or a drag moves the ground, Command or Control with the wheel looks from nearer or
further off, and a double press shows all. The graph lets the user make a circle: an app that wants none sets the layout back.

In the `day_plan` a bar is carried to other days or pulled at its ends, by whole days. A task that comes `after` another one is moved
along when that ends later, and cannot begin before that has ended. A task without a span has its name in an empty row, and a drag
over that gives it some days. The names of the days and months come from the [options of a
calendar](#numbers-dates-colours-and-long-choices).

Escape leaves what is carried where it was. A finger scrolls the plan, and carries a bar once it has rested on it.
With the keyboard Tab stops at one thing on each of them, the arrow keys go to the others, and Option (Alt) with an arrow key moves it, which
a screen reader says. Space opens the menu of a node, which links it without a drag. Shift with Left and Right changes the last
day of a task. At rest neither asks for a frame, but for a graph in which something flows.
`cargo run --release -p organza-desktop --example boards` shows them at work beside a board of cards.

### Data that lives

Two widgets for numbers that change while one looks at them: a globe on which light flies between places, and ribbons that show
how much goes from where to where. Each is a handle: keep it in the state of the app, put its `el` on the page, and tell it when
there is something new. For the days of a year there is [`activity_grid`](#widgets-for-every-day).

```rust
use organza::{El, Ui, div};
use organza_widgets::{FlowRibbons, Globe, GlobePlace, Theme};

struct Today {
    globe: Globe,
    money: FlowRibbons,
}

fn today(theme: &Theme) -> (Today, El) {
    let places = [
        GlobePlace::new("Baku", 40.4, 49.9).note("412 online").size(1.6),
        GlobePlace::new("Tokyo", 35.7, 139.7).note("141 online"),
        GlobePlace::new("Nairobi", -1.3, 36.8),
    ];
    let globe = theme.globe(places).ways([(0, 1), (2, 0)]);
    let flows = [("Salary", "Home", 1900.), ("Salary", "Food", 1150.), ("Orders", "Savings", 1300.)];
    let money = theme.flow_ribbons(flows).format(|amount| format!("${amount:.0}"));
    let page = div()
        .size_full()
        .flex_col()
        .gap(16.)
        .p(24.)
        .child(globe.el().access_label("Who is online"))
        .child(money.el().access_label("Where the money goes"));
    (Today { globe, money }, page)
}

/// Somebody in Tokyo wrote to somebody in Baku.
fn wrote(ui: &mut Ui, today: &Today) {
    today.globe.send(ui, 1, 0);
}

fn next_month(ui: &mut Ui, today: &Today) {
    today.money.set(ui, [("Salary", "Home", 1950.), ("Salary", "Food", 1420.), ("Orders", "Savings", 900.)]);
}
```

`globe` takes places by their latitude and longitude, and `ways` between them by their numbers. On these light flies again and again,
and `send` has one fly once, for something that has just happened. Where it lands a wave runs over the land. The globe turns by itself at the `spin` you give it,
the user turns and throws it with the pointer, and `turn_to` turns it to a place. It takes 320 px unless you set a `size`. The map is a
grid of dots that is in the program, so nothing is loaded.

`flow_ribbons` finds the places in the flows, and puts each to the right of those that something comes from. What would lead
back to where it came from is left out, as is an amount that is not more than 0. `color` gives a place a colour of its own, and
light runs along the ribbons unless they are `still`. They are 240 px high unless you set an `h`.

Both show the words of what the pointer is on, or a tap. With the focus the arrow keys, Home and End go from one place
or ribbon to the next, Escape puts the words away, and a screen reader says them. `on_pick` of the globe hears of a press and of Enter.
`set` gives new data, and what changed moves to it from where it was.

Ribbons that are `still` ask for no frame at rest, nor does a globe with a `spin` of 0 and no ways. Out of view both rest.
With reduced motion everything stands still, and new data is there at once. `cargo run --release -p organza-desktop --example live_data`
shows them at work, with the days of a year.

### A pile of notifications

`notice_pile` holds what has come while the user was busy, the latest on top. It lies on the page, such as in a panel at the side.

```rust
use organza::{El, ImageId, Ui};
use organza_widgets::{Notice, NoticePile, Theme};

/// Keep the pile in the state of the app, and put `news.el()` on the page.
fn news(theme: &Theme) -> (NoticePile, El) {
    let news = theme.notice_pile(|ui, news, key| {
        println!("open what {key} is about");
        news.remove(ui, key);
    });
    let page = news.el().w(320.);
    (news, page)
}

fn a_photo_came(ui: &mut Ui, news: &NoticePile, key: u64, picture: ImageId) {
    news.push(ui, Notice::new(key, "Ada sent a photo").words("Look at the lights!").time("now").picture(picture));
}
```

Under the pointer, for the focus and at a tap it spreads to a list, and is a pile again when the pointer has gone. `push` lets a
new one fall on the others, and one with a key that is there takes the place of that. The user throws one away to a side, or takes
it away with its cross or Delete, which `on_remove` hears of. `NoticeOptions` has the words of the buttons for an app in another
language. With reduced motion all are at their places at once, and at rest it asks for no frame. For words that go by themselves there
are [toasts](#popovers-drawers-and-toasts).

`cargo run --release -p organza-desktop --example album` shows it beside a wall of photos, with a tour of the page.

### Texts that move

These are texts that draw attention: a title that greets, a state that changes, an answer that is being written. Each has its
place from the start, so nothing around it moves, a screen reader hears it as a plain text, and with reduced motion it is there
at once. `cargo run --release -p organza-desktop --example effects` shows all of them.

```rust
use organza::{El, div};
use organza_widgets::{Reveal, Theme, Value};

fn welcome(theme: &Theme, state: &Value<String>, answer: &Value<String>) -> El {
    div()
        .flex_col()
        .gap(12.)
        .text_color(theme.text)
        .child(theme.reveal_text("Good morning, Ada", Reveal::Focus).text_size(32.).font_weight(700))
        .child(theme.decode_text(state))
        .child(theme.shimmer_text("Thinking…"))
        .child(theme.stream_text(answer))
}
```

- `Theme::reveal_text(words, how)` comes in as `Reveal` says: `Rise`, `Focus`, `Pop` or `Gather`.
- `Theme::decode_text` runs each letter through others until it is the right one, and only those that changed.
- `Theme::stream_text` is for the answer of a language model. Set the `Value` to the whole text so far: each new word comes into
  focus, and words that come in a lump are spread over half a second.
- `Theme::shimmer_text` has a band of light that runs over it while something goes on. Remove it when that is done, as it asks for
  frames. `shimmer_text_in` takes the two colours.
- `Theme::morph_text` turns into the next text: the letters that both have glide to their new places. `Theme::morph_code(lang, code)`
  does it with the words of code in its colours, for a tour or a lesson.
- `Theme::lens_text` grows under the pointer, letter by letter.

All but the last and the shimmer take a plain text or a `Value`, and play again when that is set. Size, weight and colour chain on them
as on `text`. Use one or two on a page, for what matters most there.

### Effects at the pointer

Three wrap a page and draw over it, and take no press from it: `Theme::pointer_trail(page)` leaves a trail behind the pointer,
`Theme::pointer_ring(page)` has a ring follow it on a spring, which frames each button it comes to, and
`Theme::press_burst(page)` sends out sparks at each click. Two are for one element: `Theme::lit_card(content)` is a card
that a light follows, also on its border, and `Theme::leaning(button)` leans towards the pointer.

```rust
use organza::{El, div, text};
use organza_widgets::Theme;

fn page(theme: &Theme) -> El {
    let card = theme.lit_card(text("Team plan").text_color(theme.text)).w(240.);
    let start = theme.leaning(theme.primary_button("Get started").on_click(|_, _| println!("start")));
    let page = div().size_full().flex_col().items_start().gap(24.).p(32.).child(card).child(start);
    theme.pointer_ring(theme.press_burst(page))
}
```

They have the colour of the theme's focus and ask for frames only while something moves. With reduced motion the ring and the light are
where the pointer is at once, and the others do not show. The pointer of the system stays: chain `cursor(Cursor::Hidden)` on
the page to have the ring alone. A finger has no trail and no ring.

### Split panes

`Theme::split_row(first, second, width, range, on_change)` puts two parts side by side with a line between them to drag,
and `Theme::split_column` one above the other. The line takes the focus, and the arrow keys
move it. A double press gives the first width back. With a `Value` the app hides a sidebar with `set(ui, 0.)` when the range starts at 0.

### The command palette

`Theme::open_palette(ui, menu, hint)` opens a field over a list of commands. It takes a `Menu`, as the
menu bar and `open_menu` do, so one function serves all three. What `enabled_when` says no to is
left out. Open it from a shortcut:

```rust
use organza::{El, Key, Menu, MenuItem, div};
use organza_widgets::Theme;

fn commands() -> Menu {
    Menu::new("Commands")
        .item(MenuItem::new("New note", |_| println!("new")).shortcut("cmd-n".parse().expect("a key")))
        .item(MenuItem::new("Print", |_| println!("print")))
}

fn page(theme: &Theme, content: El) -> El {
    let theme = theme.clone();
    div().size_full().child(content).on_key(move |ui, _, key: &Key| {
        let opens = key.command && key.shift && key.name == "p";
        if opens {
            theme.open_palette(ui, commands(), "Type a command");
        }
        opens
    })
}
```

### Focus rings and scroll areas

A focused button, switch or select field shows a 2 px ring in the focus colour
just outside its box. The ring of a slider or a checkbox leaves 2 px free. The ring
changes no layout, and a press anywhere in a checkbox's row toggles it.

`Theme::scroll_area(content)` scrolls a column with a thumb at its right edge,
and the panel of a dialog holds one, so a tall dialog shows the same thumb. The
wheel scrolls it over the thumb's track too, and at an end of the content the wheel
goes on to an outer scroll box. A scroll area cuts what is drawn outside its box,
so give its content 4 px of padding to show the focus rings at its edge. The
scroll area scrolls down only. For a sideways or two-way scroll, put
`overflow_x_scroll` or `overflow_scroll` on an `El`.

## System glass

`El::glass` puts the system's own material behind a node. On macOS 26 and newer
`Glass::Panel` is Liquid Glass, and on an older macOS the sidebar material.
`Glass::Window` is the back of the window, which shows what is behind the window, blurred. Windows 11 has
a material for the whole window from version 22H2 on, acrylic, and shows it for both.
`Ui::has_glass` says whether the system has any.

```rust
use organza::{El, Glass, div, rgba};

fn page(sidebar: El, main: El) -> El {
    let panel = div().w(200.).h_full().rounded(18.).bg(rgba(0x7f7f7f22)).glass(Glass::Panel).child(sidebar);
    div().size_full().flex().p(12.).gap(12.).glass(Glass::Window).child(panel).child(main)
}
```

The buttons, fields and text on it are still drawn by Organza. The background, gradient
and shadow of a glass node are drawn only where the system has no glass: on an older Windows,
on Linux and without a window. Know these limits:

- The glass is under the whole page. It does not blur what Organza draws, which
  [`backdrop_blur`](#frosted-glass) does, and a background that another node paints there covers it. Put the page's colour in `WindowOptions::clear`.
- On Windows the material lies behind the whole window as soon as one node has glass. A panel has no edge of its own there,
  so give it a child with a thin colour. The system shows a plain colour instead while another window is in use, or
  when the user turned transparency off.
- On macOS each glass node is one view of the system. Use it for a few large panels, not for rows.
- The corners are one radius, the largest of the four. A scroll container does not cut the glass.
- It is light or dark by the brightness of `WindowOptions::clear`. A page that changes its look while the window is open
  says so with `Ui::set_dark_glass`.
- A page that has no glass at first and may get it later calls `Ui::set_dark_glass` before its first frame. Windows needs
  to know then, and shows `WindowOptions::clear` in place of the glass otherwise.

`cargo run -p organza-desktop --example system_glass` shows both.

## Drawing without a GPU

Without a usable GPU, and with `ORGANZA_SOFTWARE=1`, a software rasterizer draws the window on the processor. What
costs a GPU nothing can cost much there, such as round corners around a large list that scrolls.
`Ui::is_drawn_in_software` says so; only Windows tells it. Asked for with the variable, it is known when the page is
built. Else it may be known only after the first frame: a frame runs then, so `App::frame` can restyle the page.

## Lists

`VirtualList` builds only the rows that are in view. It keeps a spacer above and
below them, each as tall as the rows it stands for. Give it the number of items
and an estimate of a row's height. Call `update` each frame, after scrolling and
before the frame is prepared, and it builds the rows that came into view and
drops the rest.

```rust
use organza::{El, NodeId, Ui, VirtualList, div, text};
use organza_desktop::{App, FrameInfo};

fn row(mail: &str) -> El {
    div().h(32.).px(12.).items_center().child(text(mail))
}

struct Inbox {
    mails: Vec<String>,
    list: VirtualList,
}

impl Inbox {
    fn new(ui: &mut Ui, mails: Vec<String>) -> Inbox {
        let container: NodeId = ui.append(ui.root(), div().size_full().overflow_y_scroll()).expect("the root is live");
        let list = VirtualList::new(ui, container, mails.len(), 32.);
        Inbox { mails, list }
    }
}

impl App for Inbox {
    fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
        self.list.update(ui, &mut |_, index| row(&self.mails[index]));
    }
}
```

`set_count` changes the number of items, and the rows that stay do not move.
Rows above the view that are not as high as the estimate do not move it either, so
a list can open at its end: call `Ui::scroll_to` with a large offset, then `update`.
Build the list once and keep it in the app, as above.

### Grids, and long lists of equal rows

`VirtualGrid` shows items in cells of one size, in as many columns as fit, or in one
column as a list. It has only the cells in view, and it uses a cell that scrolls out of
view again for the item that comes into it. So its cost does not depend on the number of
items: in a list of 100,000, a scroll by one row takes 4 µs of a frame, and 57 µs with
`VirtualList`, which adds up the heights of all rows. Rows of different heights need
`VirtualList`.

```rust
use organza::{FrameInfo, GridCell, GridShape, NodeId, Role, Slot, Ui, VirtualGrid, div, text};
use organza_desktop::App;

struct Shelf {
    books: Vec<String>,
    /// The title of each cell is what the app keeps for it.
    grid: VirtualGrid<Slot>,
}

impl Shelf {
    fn new(ui: &mut Ui, books: Vec<String>) -> Shelf {
        let body = Slot::default();
        let view = div().size_full().overflow_y_scroll().child(div().role(Role::List).slot(&body));
        ui.append(ui.root(), view);
        let shape = GridShape::columns(140., 80.).gap(8.).padding(12., 12., 12.);
        let mut grid = VirtualGrid::new(body.get().expect("the root is live"), shape);
        grid.set_count(books.len());
        Shelf { books, grid }
    }
}

impl App for Shelf {
    fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
        // A cell with nothing in it, and the slot of its title.
        let mut make = |_: &mut Ui| {
            let title = Slot::default();
            (div().role(Role::ListItem).p(8.).child(text("").truncate().slot(&title)), title)
        };
        let mut fill = |ui: &mut Ui, cell: &mut GridCell<Slot>| {
            let title: NodeId = cell.state.get().expect("the cell is live");
            ui.set_text(title, &self.books[cell.index]);
        };
        self.grid.update(ui, &mut make, &mut fill);
    }
}
```

Call `set_count` when the items or their order change, `set_shape` for cells of another
size, and `clear` for cells of another look. `reveal` scrolls to an item, and `item_at`
gives the one under a point. A cell is not tied to its item: what `fill` does not set
stays from the item before, and so do a hover and the focus. Put the focus on the body,
and `on_press` on each cell: the `index` that `ui.access(cell)` gives is the item it shows.

Rows and cells far down are drawn as the first ones are, to the pixel. An offset is an `f32`,
though, whose step is a quarter of a pixel at 4 million pixels, which is 100,000 rows of 40 px, and
half a pixel soon after: a scroll goes by such steps there, and `Ui::bounds` rounds places to them.

## Images and icons

`Ui::add_image` takes an `Image` of premultiplied RGBA8 pixels and returns an
`ImageId`. The image is uploaded to the GPU once. `load_image` and
`decode_image` read a file or bytes with the system decoders. `img` draws an
image in its box, and `object_fit` picks how it fills the box. A large image takes
longer to decode than a frame: do it on another thread, and send the `Image` to the
`Ui` with [`on_main`](#updates-from-other-threads).

```rust
use std::path::Path;

use organza::{Fit, Ui, div, img, rgb};
use organza_macos::load_image;

fn avatar(ui: &mut Ui, path: &Path) -> std::io::Result<()> {
    let photo = ui.add_image(load_image(path)?);
    let row = div()
        .flex_row()
        .gap(12.)
        .child(img(photo).w(96.).h(96.).rounded_full().object_fit(Fit::Cover))
        .child(img(photo).w(120.).h(80.).object_fit(Fit::Contain).bg(rgb(0xe2e8f0)));
    ui.append(ui.root(), row);
    Ok(())
}
```

An `ImageFill` can have a `Hole`: a circle in which the image is not drawn, so that what is behind it shows. A page that
changes in a growing circle is made of it. Set it with `Ui::set_paint` on the node of the image.

To show a photo small, decode it small: `load_image_within` and
`decode_image_within` take the longest side in device pixels. They turn the photo
upright, as the camera was held. A photo of 24 million pixels takes 7 to 16 MB on
its way from its file to 512 pixels, and 220 to 330 MB when it is decoded whole. An
interlaced PNG and a GIF always are, and take 100 to 190 MB.

```rust
use std::path::PathBuf;
use std::thread;

use organza::{Ui, img};
use organza_macos::{load_image_within, on_main};

/// Shows the photo 128 logical pixels wide once it is decoded.
fn thumbnail(ui: &Ui, path: PathBuf) {
    let side = (128. * ui.scale()).ceil() as u32;
    thread::spawn(move || {
        let Ok(image) = load_image_within(&path, side) else { return };
        on_main(move |ui: &mut Ui| {
            let photo = ui.add_image(image);
            ui.append(ui.root(), img(photo).w(128.).h(128.));
        });
    });
}
```

A picture that fills a box and is cut by it (`Fit::Cover`) is better decoded with
`load_image_covering`, which takes the width and the height of the box and keeps no
pixel outside it: a photo held upright takes a half to a third of the memory in a
wide box.

Icons are SVG outlines. `organza::icons` has 20 built in, as constants such as
`STAR` and `CHECK`, and `organza::icons::ALL` lists them by name. `Icon::from_svg`
reads your own SVG. `add_icon` returns an `IconId`, and `icon` draws it tinted
by the element's text colour. An icon is rasterized into the glyph atlas at each
device size it is drawn at. `Ui::set_icon` shows another icon in the same box.

```rust
use organza::{Icon, Ui, div, icon, icons, rgb};

fn badges(ui: &mut Ui) {
    let star = ui.add_icon(Icon::from_svg(icons::STAR).expect("a valid icon"));
    let row = div()
        .flex_row()
        .gap(8.)
        .child(icon(star).size(24.).text_color(rgb(0xf59e0b)))
        .child(icon(star).size(16.).text_color(rgb(0x0f172a)));
    ui.append(ui.root(), row);
}
```

## Canvas

`canvas` draws with a `Canvas` painter in the node's box: rectangles, also with round corners, their outlines, lines,
polylines, polygons, arcs and a soft glow. The painter runs when the layer of the node is
encoded. Call `Ui::repaint` on the node when the data the painter reads changed.

```rust
use organza::{Canvas, Point, canvas, point, rgb};

fn sparkline(values: Vec<f32>) -> organza::El {
    canvas(move |c: &mut Canvas| {
        let (w, h) = (c.size.w, c.size.h);
        let span = values.len().saturating_sub(1).max(1) as f32;
        let points: Vec<Point> = values
            .iter()
            .enumerate()
            .map(|(i, v)| point(w * i as f32 / span, h * (1. - v)))
            .collect();
        c.polyline(&points, 2., rgb(0x2563eb));
    })
    .w(160.)
    .h(48.)
}
```

## More windows than one

`Ui::open_window` opens another window, with options and a page of its own, from wherever there is a `Ui`:

```rust
use std::cell::Cell;
use std::rc::Rc;

use organza::{Slot, Ui, WindowOptions, div, text};

fn build(ui: &mut Ui) {
    let (count, shown) = (Rc::new(Cell::new(0)), Slot::default());
    let label = text("0").slot(&shown);
    let more = div().p(8.).child(text("More")).on_click(move |ui: &mut Ui, _| {
        let (first, count, shown) = (ui.window_id(), count.clone(), shown.clone());
        let options = WindowOptions { title: "Counter".into(), width: 240., height: 120., ..Default::default() };
        ui.open_window(options, move |ui| {
            let add = div().p(8.).child(text("Add one")).on_click(move |ui, _| {
                count.set(count.get() + 1);
                let (now, Some(label)) = (count.get(), shown.get()) else { return };
                ui.in_window(first, move |ui| ui.set_text(label, &now.to_string()));
            });
            ui.append(ui.root(), add);
            Box::new(())
        });
    });
    ui.append(ui.root(), div().flex_col().child(label).child(more));
}
```

All windows run on one thread, so their pages share what they show in an `Rc<RefCell<…>>`, with no lock.
A page changes only its own nodes. For another page there is `Ui::in_window`: it runs a closure on the page
of that window, after the event or the frame that is under way, and draws what changed. `Ui::open_window`
answers with the `WindowId` for it, and `Ui::window_id` names the window that a page is in. A closure for a
window that has closed does not run.

Each window has its own `App`, and `App::closing` runs when it closes. The program ends with the last window.

Before that, `App::may_close` is asked: an app with something that is not saved returns false there and shows its question.
Once the user answered, it calls `Ui::close_window`, and then returns true.
From another thread, `organza_desktop::on_window` runs a closure on the page of one window, and `on_main` on
that of the oldest one that is open. On macOS the menu bar has the `menus` of the window with the keyboard.

In a headless test, `Ui::take_new_windows` gives the windows that the page asked for. The example `windows` of
`organza-desktop` has a list in one window and the notes on it in others.

## A window in another program

`organza_macos::run` takes the whole process: the event loop, the menu bar and the end of it. A macOS
program that has these already, as one with windows of another framework does, calls `organza_macos::open`:

```rust,ignore
organza_macos::open(options, ask_to_quit, |ui| Box::new(MyApp::new(ui)))?;
```

It answers at once, and the program goes on when the window closes. While the window has the keyboard its
menu bar is shown in place of the program's, and Quit in it calls `ask_to_quit`. While a window is open, a
second `open` is an `AlreadyExists` error, and `organza_macos::bring_to_front` shows the open one. The page
opens more windows with `Ui::open_window`.

## Fingers

A page needs nothing of its own for a finger. On a phone, a tablet or a touch screen of a browser:

- A finger that moves scrolls what it is on, and what it scrolls goes on for a moment when the finger leaves. The next
  touch stops it, and does no more.
- One that goes up where it came down clicks. It may move by 8 logical pixels.
- One that rests for half a second presses the second button, so it opens a context menu.
- On a node with `on_drag`, such as a slider or a scroll bar, it drags from the start.

There is no pointer that rests over a node. So a hover paint shows only while a finger is down, and a tooltip not at
all: put nothing there that a user must know. An `on_hover` of your own that opens something asks
`Ui::pointer_is_finger()` and leaves a finger alone. A target of 44 logical pixels is easy to hit. Two fingers have no meaning
yet, so a page cannot be zoomed with them.

A test sends fingers through `organza_shell::Shell::touch`, as the crates of the systems do. `Ui::drags_at` says
whether a finger at a place would drag or scroll.

## In a browser

The program that runs on a desktop runs in a browser too, where WebGPU draws it in a canvas. Build it for
`wasm32-wasip1`:

```sh
rustup target add wasm32-wasip1
cargo build --release --target wasm32-wasip1
```

It is one file, `target/wasm32-wasip1/release/my-app.wasm`. Put it on a server as `app.wasm`, next to the two files in
`crates/organza-web/web`: `organza.js`, which runs it, and `index.html`, a page with nothing but the canvas. No other tool
is needed. In a page of your own these lines do the same:

```html
<canvas></canvas>
<script type="module">
  import { start } from './organza.js'
  await start(document.querySelector('canvas'), 'app.wasm')
</script>
```

The canvas has the size that the page gives it with CSS, and the program follows that. A browser gives WebGPU only to a
page that came over HTTPS or from `localhost`. Where it has none, `start` fails with a message that the page can show.

The program is an ordinary one with a `main` that calls `organza_desktop::run`. Clicks, fingers, the keyboard, input
methods, the clipboard, the shape of the pointer and the dark appearance work as on a desktop. The browser draws the
letters with its own fonts and those in `WindowOptions::fonts`. Shift-Insert is the browser's, as Control-V is: it pastes, and
the app does not hear the key. In a browser on a Mac the app hears of no Insert.

A screen reader finds the page too. `organza.js` puts an element that nobody sees over each node of the
[access tree](#accessibility), so a button is a button there, a slider a slider, and a row says which one it is of how
many. These elements follow the page a tenth of a second after it changed, and the page scrolls along when the reader goes
on to a row that is out of view.

What is not there:

- Threads: `std::thread::spawn` panics. Also files: `load_image_covering` fails, so give `Ui::add_image` the pixels.
- More windows than one, file dialogs and the menu bar.

The example `window` of `organza-desktop` is a file of 0.98 MB, before the server compresses it. CI uses it in Chrome.
Other browsers and real phones were not tried.

## On iOS

Built for iOS, the same program fills the screen of an iPhone or an iPad. Metal draws it, as on a Mac.

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
cargo build --release --target aarch64-apple-ios-sim
```

An app is a folder with the program and an `Info.plist`. `crates/organza-macos/tests/phone/Info.plist` is one that
works. Two of its entries matter to Organza:

```xml
<key>UIApplicationSceneManifest</key>
<dict>
    <key>UIApplicationSupportsMultipleScenes</key>
    <false/>
    <key>UISceneConfigurations</key>
    <dict>
        <key>UIWindowSceneSessionRoleApplication</key>
        <array>
            <dict>
                <key>UISceneConfigurationName</key>
                <string>Page</string>
            </dict>
        </array>
    </dict>
</dict>
<key>CADisableMinimumFrameDurationOnPhone</key>
<true/>
```

Without the first one the app has no window. The second lets it draw 120 times a second on a phone that can.

To try it in a simulator that runs:

```sh
mkdir -p MyApp.app
cp Info.plist MyApp.app/
cp target/aarch64-apple-ios-sim/release/my-app MyApp.app/
codesign --force --sign - MyApp.app
xcrun simctl install booted MyApp.app
xcrun simctl launch booted com.example.my-app
```

The name of the program is `CFBundleExecutable` in the `Info.plist`, and the last word above is its
`CFBundleIdentifier`. For a real phone Xcode signs the app with your account: make a project for an app there, and copy
the program into it as a build step.

The page lies between the edges that the system keeps for itself, and over the keyboard while that is shown.
`WindowOptions::clear` colours the rest. `App::closing` may not run: the system ends an app without a word, so save as you go.

VoiceOver finds the nodes of the [access tree](#accessibility), one after the other. It presses them, sets a slider
higher and lower, scrolls with three fingers, and the page scrolls along to a row that was out of view. An app does
nothing for it but what that section says.

What is not there: input methods that compose a text, as for Chinese or Japanese, the handles that select a text, file
dialogs, notifications and more windows than one. CI uses the page in the simulator, and reads there what the system
tells VoiceOver. A real phone was not tried, nor VoiceOver itself.

## On Android

Built for Android, the same program fills the screen of a phone or a tablet with Android 10 or newer. Vulkan draws it,
as on Linux. It needs the Android SDK with its NDK, and a JDK.

A small class in Java, `OrganzaActivity`, starts the program and passes on what happens on the screen, and another one
tells TalkBack of the page. So the program is loaded as a library, and the linker has to keep the function that Java looks for. Say so once, in `.cargo/config.toml`:

```toml
[target.aarch64-linux-android]
linker = "aarch64-linux-android29-clang"
rustflags = ["-Clink-arg=-Wl,-u,JNI_OnLoad,--export-dynamic-symbol=JNI_OnLoad,-z,max-page-size=16384"]
```

That linker is in the NDK, in `toolchains/llvm/prebuilt/<your computer>/bin`: put the folder in `PATH`. The last flag is
for phones with memory pages of 16 KB. Then:

```sh
rustup target add aarch64-linux-android
cargo build --release --target aarch64-linux-android
sh ../organza/crates/organza-linux/android/build.sh target/aarch64-linux-android/release/my-app arm64-v8a my-app.apk AndroidManifest.xml
adb install my-app.apk
```

`build.sh` compiles both, puts them into an app with the program and your manifest, and signs that. Start from the
`AndroidManifest.xml` next to it: change the `package`, the label and the versions, and leave the entries of the activity
as they are. The script says how to sign with a key of your own, and a shop wants that. A project with Gradle needs no
script: add the folder `crates/organza-linux/android` to its Java sources, and copy the program to
`src/main/jniLibs/arm64-v8a/liborganza.so`.

The page lies between the edges that the system keeps for itself, and over the keyboard while that is shown.
`WindowOptions::clear` colours the rest. The back key is Escape for the page, so it closes a dialog or a menu. When the page
has no use for it, the user leaves the app, which goes on out of sight. The system may end it there without a word, so
save as you go. What the program prints is in `adb logcat -s organza`.

TalkBack and the other services of the system find the nodes of the [access tree](#accessibility). They press them, set
sliders, write into fields, and the page scrolls along to a row that was out of view. While no service listens, nothing
is made for them. An app does nothing for it but what that section says.

What is not there: the handles that select a text, file dialogs, notifications and more windows than one. A keyboard on
the screen cannot read the text around the caret, so it suggests no words. CI uses the page in the emulator, with fingers
and as a service does. A real phone was not tried, nor TalkBack itself.

## Updates from other threads

`organza_desktop::on_main` runs a closure on the main thread with the window's `Ui`,
and wakes the window so the change is drawn. Call it from any thread. Calls from
one thread run in order. A call made before the window exists runs when it
opens, and a call made after it closed is dropped. A `NodeId` is `Send`, so the
closure can carry the node it changes.

An app that keeps what threads tell it in a channel of its own reads it in
`App::frame`. Let the thread wake it with `on_main(|ui| ui.wake_at(Instant::now()))`
and not with `request_frame`: then news that changes nothing on the screen draws nothing,
and a window at rest does not take back the memory it draws with.

```rust
use std::thread;
use std::time::Duration;

use organza::{Ui, text};
use organza_desktop::{WindowOptions, on_main};

fn main() {
    let options = WindowOptions { title: "Status".into(), width: 320., height: 120., ..Default::default() };
    organza_desktop::run(options, |ui: &mut Ui| {
        let status = ui.append(ui.root(), text("Working")).expect("the root is live");
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(2));
            on_main(move |ui: &mut Ui| ui.set_text(status, "Done"));
        });
        Box::new(())
    });
}
```

## Folders

`organza-files` reads folders for an app that shows files. It is a crate of its own,
so an app that needs none does not carry it. `list` reads a folder into a `Listing`:
folders first, names as people read them (`file 9` before `file 10`, letter case
and accents do not count). A folder waits for the disk, so read it on a thread of
its own. `Watch` tells when to read it again.

```rust
use std::path::PathBuf;
use std::thread;

use organza::{Ui, text};
use organza_files::{Watch, list};
use organza_desktop::{WindowOptions, on_main};

fn main() -> std::io::Result<()> {
    let folder = PathBuf::from("/Applications");
    // The watch works until it is dropped, so keep it.
    let _watch = Watch::new(&folder.clone(), move || {
        let folder = folder.clone();
        thread::spawn(move || {
            let Ok(files) = list(&folder, |file| !file.hidden) else { return };
            on_main(move |ui: &mut Ui| {
                let root = ui.root();
                ui.clear_children(root);
                ui.append(root, text(&format!("{} apps", files.len())));
            });
        });
    })?;
    organza_desktop::run(WindowOptions::default(), |ui: &mut Ui| {
        ui.append(ui.root(), text("Install an app"));
        Box::new(())
    })
}
```

`Listing::order` gives the indices of the entries in another order (`SortKey::Modified`,
`SortKey::Size`, or backwards), and only of those whose name holds a search. An entry
costs its name and 24 bytes, and two listings that show the same are equal, so a
page need not change when nothing it shows did. When something did, `Listing::places_in`
tells where each entry is in the newer listing, so a selection stays on its files.
`ListingBuilder` makes a listing of
what is not on a disk. Show a long one with a `VirtualGrid`.

Times are in UTC. `local_time` moves one to the user's clock, with the summer time
of its own day.

The system tells `Watch` of a change at once, also when a file is written to. For a
folder that it says nothing about, such as one of the network on Linux, `Watch` looks
once a second, and does not hear of a file that is only written to. On macOS a folder
is read with fewer calls than `std` makes.

`disks` lists the disks of the computer and `user_folder` finds the user's own folders,
such as Downloads, by the place and not by the name, which is often translated. `open`
gives a file to the program that the user opens such files with.

### Changing files

The crate also changes what is on the disk, and nothing in it writes over a
file: where a name is taken the error is `AlreadyExists`. `rename` gives a file
another name or another folder of the same disk, and `trash` puts it in the Trash, or the
Recycle Bin of Windows, and gives the path it has there, so that `rename` can bring it back. `copy` takes along all that belongs
to a file. It says how many bytes are done, and stops when it is told to:

```rust
fn back_up(folder: &std::path::Path) -> std::io::Result<()> {
    let to = folder.with_extension("backup");
    organza_files::copy(folder, &to, &mut |bytes| {
        println!("{bytes} bytes");
        true // false stops, and leaves nothing behind
    })
}
```

On Windows and Linux the small files of a folder are copied several at a time where both disks are
quick anywhere, as an SSD and the network are. The system writes a copy to the disk a little later,
and `copy` does not wait for that.

A copy has a hidden name until it is whole. A program that is killed leaves it there, and
`clear_unfinished` removes it the next time.

`relocate` moves a file to another disk too. There it makes a copy, waits until that is on the
disk, and removes the original: only the files that it has copied, and only if they have not
changed since. `Moved::Left` says that the copy is whole and a part of the original is still
there, which an app should tell its user.

`delete` removes a file or a folder for good. It says of each file whether it is gone or why it
stays, goes on with the others, and stops when it is told to. A link is removed and not followed, and
what another program changes in the folder meanwhile leads it nowhere else:

```rust
fn remove_for_good(folder: &std::path::Path) -> bool {
    organza_files::delete(folder, &mut |file, removed| {
        if let Err(error) = removed {
            println!("{} stays: {error}", file.display());
        }
        true // false stops, and keeps the rest
    })
}
```

They all wait for the disk, so they belong on a thread too. `Ui::choose_files` with
`FileDialog::folder()` asks the user where to put something. `Ui::copy_files` puts files on
the clipboard and `Ui::copied_files` gives those that are there, also with the Finder, the
Explorer and the file managers of Linux. `Ui::copy_picture` does the same with the bytes of a PNG
file, and `Ui::copied_picture` gives a picture that is there, such as one of the screen.

## Timers and frames

`App::frame` runs at the start of every display refresh while frames are
wanted. A frame is wanted while something animates, or when the app asks for
one with `Ui::request_frame`. With no change and no animation, the display link
stops, so an idle window costs nothing. For a timer, `Ui::wake_at` asks for a
frame at a given time and none before it, and the platform sleeps until then.
The frame is drawn only if something changes in it. Other frames may run before it,
and only the earliest time asked for is kept, so ask for the next one in every frame:

```rust
use std::time::{Duration, Instant};

use organza::{Slot, Ui, div, text};
use organza_desktop::{App, FrameInfo};

struct Clock {
    ticks: u32,
    next: Instant,
    label: Slot,
}

impl App for Clock {
    fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
        if info.time >= self.next {
            self.ticks += 1;
            self.next += Duration::from_secs(1);
            if let Some(id) = self.label.get() {
                ui.set_text(id, &self.ticks.to_string());
            }
        }
        ui.wake_at(self.next);
    }
}

fn clock(ui: &mut Ui) -> Clock {
    let label = Slot::default();
    ui.append(ui.root(), div().size_full().items_center().justify_center().child(text("0").slot(&label)));
    Clock { ticks: 0, next: Instant::now() + Duration::from_secs(1), label }
}
```

What moves by itself should go by `Ui::frame_time`, the time of the frame that runs, and not by the clock of the computer: then a
page without a window draws the same pictures each time.

A timer of one node needs no `App`. `Ui::after(id, wait, f)` calls `f` once, `wait` from
now, and draws no frame before that. A node has one such timer: a new one replaces it,
`Ui::stop_timer` ends it, and it goes with its node. Start it again in the call for one
that repeats:

```rust
use std::time::Duration;

use organza::{NodeId, Ui};

/// Shows and hides a caret, twice a second.
fn blink(ui: &mut Ui, caret: NodeId) {
    let hidden = ui.paint(caret).is_some_and(|p| p.opacity == 0.);
    ui.set_opacity(caret, if hidden { 1. } else { 0. });
    ui.after(caret, Duration::from_millis(500), blink);
}
```

## Accessibility

The core keeps an access tree, the page as a screen reader sees it.
`Ui::access_tree` lists the exposed nodes, a parent before its children: the
page, then the overlays from the bottom up. With a modal open it lists only
the modal and the overlays above it. Nothing is laid out or encoded for it, and
a platform crate asks for it when it needs to. The windows of macOS, Windows and
Linux hand the tree to the system when it asks, so VoiceOver, Narrator and Orca can
read the page and press, adjust and edit its controls, and walk and select the text of
an input. On a phone VoiceOver and TalkBack read, press and adjust, and in a browser its
screen reader does. An app that no screen reader asks pays one pointer per node, except
in a browser, which does not say whether one is there.

Each listed node has a role: Group, Button, CheckBox, Switch, Slider,
PopUpButton, Menu, MenuItem, Dialog, List, ListItem, TabList, Tab, RadioGroup,
RadioButton, Progress, Status, Image, Text, Heading, Link, TextField, TextArea or PasswordField. Set one with `El::role`.

What the core works out by itself:

- A text node with text is a Text. An empty one is not listed.
- A text input is a TextField, or a TextArea when it is multi-line. Its own
  field is not listed. One for a password is a PasswordField, also with another role set,
  and it has no value.
- A node with an `on_click` is a Button. It is a Group instead when it holds
  a focusable node, a clickable node or a node with a role.
- A focusable node, or one with a label, is a Group. Other nodes are not
  listed, and their children belong to the nearest listed ancestor.
- A leaf role (Button, CheckBox, Switch, Slider, PopUpButton, MenuItem, Tab,
  RadioButton, Progress, Image, Text, Heading, Link, TextField, TextArea, PasswordField) lists
  nothing under it. A ListItem or a Status
  lists what is under it only when it holds a focusable node, a clickable node or
  a node with a role.
- A label is the one set with `El::access_label`, else the text of the node.
  A text field has its placeholder. A Button, CheckBox, Switch, MenuItem, ListItem, Tab, RadioButton, Status,
  Heading, Link or Image has the shown texts under it, joined by a space.
- A value is the one set with `El::access_value`, else the text of a text
  input, or the shown option of a select.
- A node that is `display: none`, has `El::access_hidden`, or is scaled to
  zero, is skipped with all it holds.

What the app should add:

- `access_label` on a button of your own with an icon and no text. `Theme::icon_button` takes the name.
- `access_label` on an image.
- `access_label` on a switch, a slider and a select, since their labels are
  not in the tree.
- `access_expanded` on a control that opens and closes something in the page, with
  whether it is open now, and `Ui::set_access` when that changes.
- The role `Status` on a message that comes by itself. A screen reader says it when
  it comes, wherever its focus is.
- `access_selected` on the chosen items of a List, and `access_disabled` on a
  control that is shown and cannot be used now. Neither changes the look or the
  handlers, but a screen reader cannot press what is disabled. `El::disabled`
  turns the handlers off as well.

Widgets set their own roles and values. A button is a Button, a checkbox a
CheckBox and a switch a Switch, both with `Toggled` that follows each change.
A slider is a Slider with a `Number` from 0 to 1 that follows each change. A
select is a PopUpButton, and its open menu is a Menu of MenuItems. A dialog's
panel is a Dialog, and so is that of a popover and a drawer. Tabs are a TabList of
Tabs, and a radio group and a segmented control are a RadioGroup of RadioButtons,
where the chosen one is `Toggled(true)`. A bar is a Progress with a `Number` from 0
to 1, and a spinner a Progress without a value. The title of a section is a Button
that says whether it is expanded, and a toast is a Status. A combobox, a multi select, a number field, a time field and a
code field are a TextField, and the first two say whether their list is open. The tags of a multi select are the ListItems of a
List. `Theme::field` names its control by the label, and gives it the hint or the error as its help. The
error is a Status too, so it is said when it comes. The systems are not told in another way that a value is wrong. The rows of a table and a tree are
the ListItems of a List, with their place and the number of all, and an item of a tree with others under it says whether it is
expanded. A day is a Button with its whole date, a date picker a PopUpButton, the line of
a split pane a Slider, and a command palette a Dialog. An icon button is a Button with the name that it was
given, and a text area a TextArea. A meter is a Progress with a `Number` in its own range. A group box is a Group
named by its title, which is a Heading. A callout and an empty state are Groups: name the first with its kind, such as
"Warning", and give either the role Status when it comes while the user works. An avatar is an Image with the
name, and a badge and a key cap are Texts. A card is a Group once it has a label, and a Button with an `on_click`.
Each column of a board, and a sortable list, is a List of ListItems with their place as the value and the keys that move them as the
help. A range slider is a Group of two Sliders, a place for files is a Button, and the row of a file a ListItem with how it goes as
its value. A timeline is a List in which the item of now is selected, a grid of activity an Image whose value is the day that the
keys are on, and the switch from light to dark a Switch. A tour and a viewer of pictures are Dialogs.
Tiles and a schedule are Lists of ListItems too: the value of a tile is its place, and that of an event its day and
time. A picture that is cropped is an Image, with the part that is chosen as the value. A flowing menu is a Group of
PopUpButtons and Links.
A divider and a skeleton are not listed. A tooltip's text is the help of its element, and its box is
hidden. A role, label, value or help that the app sets afterwards wins.

A platform reads the tree with `access_tree`, and acts with `access_press`
(a click, as Enter does), `access_adjust` (the arrow key of a slider),
`access_set_text` (the whole text of an input, as typing does), `access_show` (scrolls
to a node and leaves the focus where it is) and `access_scroll` (scrolls what is around
a node by pages). `Ui::seen_bounds` is the part of a node that is in view. `Ui::set_access`
changes what the app says about a node, and `Ui::access` reads it back.

## Testing headless

`Headless` runs the app without a window. It builds the app as `run` does, and
`frame` runs one frame, `ui` gives the `Ui` to read or change, `key` gives it a
key, and `save` writes the current state to a PNG. It draws on the GPU, or with the system's
software one. The tests of the core use `FakeText` with `Ui::new` and need neither.

```rust
use std::io;
use std::path::Path;

use organza::{Slot, Ui, div, text};
use organza_desktop::{Headless, WindowOptions};

fn counter_picture(path: &Path) -> io::Result<()> {
    let options = WindowOptions { title: "Counter".into(), width: 320., height: 200., ..Default::default() };
    let mut app = Headless::new(&options, 2., |ui: &mut Ui| {
        let label = Slot::default();
        ui.append(ui.root(), div().size_full().items_center().justify_center().child(text("0").slot(&label)));
        Box::new(())
    })?;
    app.frame();
    app.save(path)
}

#[test]
fn typed_text_reaches_the_field_and_enter_submits_it() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use organza::{EditCommand, text_input};

    let submitted = Rc::new(RefCell::new(String::new()));
    let sink = submitted.clone();
    let options = WindowOptions { title: "Field".into(), width: 320., height: 200., ..Default::default() };
    let mut app = Headless::new(&options, 1., move |ui: &mut Ui| {
        let field = text_input("").w(200.).on_submit(move |ui, id| {
            *sink.borrow_mut() = ui.input_text(id).unwrap_or_default().to_string();
        });
        ui.append(ui.root(), field);
        Box::new(())
    })
    .expect("a GPU, or a software one");

    let root = app.ui().root();
    let field = app.ui().children(root)[0];
    app.ui().focus(field);
    app.ui().edit(EditCommand::Insert("ab".into()));
    app.ui().edit(EditCommand::Enter);
    app.frame();
    assert_eq!(submitted.borrow().as_str(), "ab");
}
```

The picture writes the state of the first frame, and the test runs real
`EditCommand`s on the focused input, the same calls the keyboard makes.

An app can take a picture of its own page too, in its window or without one: `ui.take_picture(|ui, picture| …)` gives an
`Image` with the pixels that the window shows, for a button that copies or saves what is on the page. `Headless::step` runs
what is due at a time that you give, as a window does, so an app can also run on without one.

## Tools for a running app

Start the app with `organza_devtools::run` where `organza_desktop::run` would stand. It opens the same window. In a debug
build the app can then be looked into, and used by an AI agent. A release build has nothing of this: there it is
`organza_desktop::run`, as it is on a phone and in a browser.

```rust
use organza::{WindowOptions, text};

fn main() {
    organza_devtools::run(WindowOptions::default(), |ui| {
        ui.append(ui.root(), text("Hello"));
        Box::new(())
    });
}
```

`cargo run -p organza-devtools --example tools` is such an app to try it with.

### The inspector

F12, or Control-Shift-I (Command-Shift-I on macOS), opens it in a window of its own, unless the app or one of its menus uses
that key. On the left is the tree of all nodes of the page, as it is now. Select one, and it is marked on the page, and on the
right is what there is to know about it: its place, its text, its role for a screen reader, and each property of its style and
its paint that is not the default. With "Pick an element" the pointer chooses the node on the page, and a press there keeps
it. The app does not feel that press. The same key closes the inspector.

### An AI agent uses the app

`organza-mcp` is a server of the [Model Context Protocol](https://modelcontextprotocol.io), which Claude Code, Codex, Cursor and
others speak. With it an agent builds and starts the app, reads the page, clicks, types and looks at pictures of it. So it
can see for itself whether what it wrote works.

```sh
cargo install organza-devtools
claude mcp add organza -- organza-mcp
```

For another agent, give the command `organza-mcp` in its settings. It runs in the folder of your app and starts that with
`cargo run`. To have it start another program, name that: `organza-mcp target/debug/my-app --demo`.

| Tool | What it does |
| --- | --- |
| `start`, `stop` | Builds and starts the app, without a window unless it is asked for one, and closes it |
| `page` | The page as an outline of what a screen reader finds: `- button "Add" [e2] focused` |
| `click`, `hover`, `drag`, `scroll` | What a pointer does, to `e2` or to `Add`. A click fails when something covers the element |
| `type`, `key` | Text for a field, and keys such as `enter` and `cmd-s` |
| `picture` | The page, or one element, as the window draws it |
| `inspect` | What the inspector says about a node |
| `wait` | Until a text comes or goes |
| `choose_files` | The answer to a file dialog, which nobody sees without a window |
| `log` | What cargo and the app printed |

An element keeps its name, `e2`, for as long as it is on the page. Each answer waits until the page is at rest and says what
changed on it. With [`organza_reload::view!`](#change-the-code-while-the-app-runs) in the same app, a change that the agent saves
is on the page that it uses half a second later, and the state stays.

Good to know:

- The agent finds what a screen reader finds. An element of your own that has no role and no label is a problem for both: see
  [Accessibility](#accessibility).
- Only the program that started the app can use it, over the standard input and output of the app. No port is open. The app
  closes when the agent does.
- What the agent does is real: a button that deletes a file deletes it, also without a window.
- The text of a password field is in no answer. A picture shows what the window shows.
- The agent uses the first window of the app. Without a window, the clipboard is one of the app's own, and nothing answers a
  notification.
- A window that is hidden or minimized may draw no picture, and may answer late.

## Memory at rest

A window gives memory back by itself, two seconds after its last frame and two
seconds after it can no longer be seen. An app calls nothing for it.

| The window | What goes |
| --- | --- |
| is shown and still (`Trim::Idle`) | the GPU buffers of every layer, spare buffers, shaped text that no node shows, the room of removed nodes |
| is hidden (`Trim::Hidden`) | that, and all that the tree can make again: instances, image textures, and the glyph and icon atlases |

The instances of a layer are kept twice while a window draws: by the `Ui`, which patches
them, and in a GPU buffer. The GPU reads nothing while nothing is drawn, so a window at
rest keeps the first copy only. The next frame copies it again. Measured on 19 December
2026 on one Mac (a page of text rows in one layer, at rest, footprint of the process):

| Rows | Instances | Before | Now | First frame after the rest |
| --- | --- | --- | --- | --- |
| 300 | 0.6 MB | 19 MB | 18 MB | about the same |
| 4000 | 7.7 MB | 60 MB | 52 MB | 1.2 to 2.3 ms |
| 20 000 | 39.6 MB | 214 MB | 150 MB | 1.2 to 4.8 ms |

A window that animates never rests. There, a layer that has not changed for about 120
frames gives up its second buffer for encoding, and a GPU buffer over 64 KiB has at most
an eighth to spare, not up to its own size again.

A hidden window runs `App::frame` for `wake_at` and draws nothing. When it is shown
again the next frame makes everything anew, with the same pixels. The images you added
keep their decoded pixels, since nothing else has them: remove the ones you do not need.

A window knows that it is hidden on macOS, on Windows and on X11: minimized, on another
desktop, or covered by other windows. On Wayland it is not told.

The caret of an input blinks for ten seconds after the last edit or move and then stays
shown, so that an input nobody types in draws no frames.

An app that draws with no window, or wants memory back at another time, can call
`Ui::trim_memory` and then `trim` of the renderer or of `Headless`.

### Large blocks on macOS

The allocator of macOS keeps large freed blocks for later, and they count as the app's
memory. `PageAlloc` maps blocks of 1 MiB and more from the kernel and gives them back when
they are freed. The app turns it on:

```rust
#[global_allocator]
static ALLOC: organza_macos::PageAlloc = organza_macos::PageAlloc;
```

Measured on 19 December 2026 on one Mac: a page of 40 000 nodes is opened, closed, and
the window is then hidden. The footprint of the process, in three runs:

| Build | After the page closed | Hidden |
| --- | --- | --- |
| before the trims | 179–181 MB | 176–178 MB |
| with the trims | 122–179 MB | 119–176 MB |
| with the trims and `PageAlloc` | 68–103 MB | 64 MB |

## An allocator on Windows

Organza sets no global allocator, and a library must not: the choice belongs to the
app. On Windows the system allocator (the process heap) is slow for the many small
blocks a frame makes. An app can set another one in its own `main.rs`. For example,
with `mimalloc` (a dependency of the app, not of Organza):

```toml
[dependencies]
mimalloc = "0.1"
```

```rust
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;
```

It needs a C compiler at build time (the MSVC build tools on Windows).

Measured on 3 December 2026 on a Windows PC (integrated GPU,
DirectX 12), with the no-window harness of [BENCHMARKS.md](../BENCHMARKS.md#on-windows-without-a-window):
the cycles of the main thread per frame, median over 240 frames, the build with
`mimalloc` against the same build without it, in the same round, eight rounds:

| Scenario | with ÷ without (median, lowest–highest of the rounds) |
| --- | --- |
| ScrollTable | 0.75 (0.69–0.78) |
| RefreshTable | 0.73 (0.69–0.76) |
| ScrollList | 0.89 (0.83–0.93) |
| WorkspaceQuotes | 0.78 (0.76–0.80) |
| WorkspaceScroll | 0.80 (0.76–0.85) |
| WorkspaceHover | 0.78 (0.75–0.83) |

That is 11 to 27 % fewer cycles in the scenes that draw text and lists. Scenes with
almost no work (Spinner, ScrollSidebar, ScrollPage) did not change within the noise.
The working set was 0.8 MB larger after `Renderer::new` and 2.7 MB larger after the first
frame. This was measured with Organza's own harness; your app's gain depends on how
much it allocates per frame. Measure it in your app before you keep it. On macOS and
Linux this was not measured.

## A smaller program file

Cargo builds a release for a short build, not for a small file. An app that ships sets this in its own `Cargo.toml`:

```toml
[profile.release]
codegen-units = 1
lto = "fat"
strip = true
panic = "abort"
opt-level = "z"

[profile.release.package.organza]
opt-level = 2

[profile.release.package.organza-shell]
opt-level = 2
```

The last lines keep the two crates fast that work in each frame. An app with heavy work of its own gives its crate
`opt-level = 3` in the same way. Two programs on a Mac, measured on 30 December 2026: `organza-perf`, with all its scenes,
and the example `window`, a page of controls. The instructions are those of one frame without a window.

| Settings | `organza-perf` | `window` | Scroll a table | Trading: quotes |
| --- | --- | --- | --- | --- |
| Cargo's own | 2.81 MB | 2.57 MB | 0.77 million | 2.81 million |
| The first three lines | 1.73 MB | 1.48 MB | 0.77 million | 2.81 million |
| And `panic = "abort"` | 1.51 MB | 1.26 MB | 0.78 million | 2.85 million |
| All of them | 1.22 MB | 1.05 MB | 0.86 million | 3.20 million |

So the first four lines cost nothing but time to build, and the rest makes the CPU do 10 to 14 % more for a frame. With
`panic = "abort"` a panic ends the program at once: nothing is dropped, no other thread goes on, and `catch_unwind`
catches nothing. `strip = true` also takes the names out of a crash report: keep an unstripped build to read those.

On Linux the linker can leave out more. Put [`no-tables.ld`](../bench/no-tables.ld) next to the `Cargo.toml` of the
workspace, and this into `.cargo/config.toml`:

```toml
[target.x86_64-unknown-linux-gnu]
rustflags = [
    "-C", "force-unwind-tables=no",
    "-C", "link-arg=-Wl,-z,pack-relative-relocs",
    "-C", "link-arg=-Wl,--icf=all",
    "-C", "link-arg=-Wl,-O2",
    "-C", "link-arg=-Wl,-z,noseparate-code",
    "-C", "link-arg=-Wl,-T,no-tables.ld",
]
```

Build with `cargo build --release --target x86_64-unknown-linux-gnu`: then the flags stay away from build scripts and
macros. There `organza-perf` is 2.29 MB with the first four lines, 1.87 MB with all of them and these flags but the last,
and 1.70 MB with the last too.

- `pack-relative-relocs` makes a program that needs glibc 2.36 or newer, of August 2022. Leave it out for older systems.
- `--icf=all` is of `lld`, which Rust uses on x86-64. Functions with the same code then have the same address.
- `no-tables.ld` leaves out the tables for unwinding, so it goes only with `panic = "abort"`. A debugger or a profiler
  cannot walk the stack of such a program.

## What costs what

Organza keeps three kinds of work apart. A change costs one of these, and the
rest of the tree is left alone.

| Change | Layout | Encode | Notes |
| --- | --- | --- | --- |
| `set_bg`, `set_opacity`, `set_paint`, a hover or pressed state | no | the node's layer is patched in place | Patched when the node keeps its instances. A new image id writes the node again. A `set_opacity` on a node with little below it encodes that part of the layer again. With much below it (32 or more: a node counts 1, its text its bytes, a canvas 32), only the first change encodes. After it a fade costs one number per frame. A node with a layer of its own (a scroll container, `.layer()`, a node that moves) has its own paint patched, and the layer around it is encoded in part when its opacity reaches exactly 0 or leaves it. |
| An eased or spring transition, or a timed animation | no | patched per frame | A paint change each frame, for the node that moves. When a node moves by a transform, its own box is drawn in the layer above it, so its own instances change, but the instances of its subtree do not. |
| A `backdrop_blur` | no | patched | The node draws by two calls of its own. For the GPU it is one copy of the box and two passes over it for a small radius. A larger one adds a pass for each time that it doubles, and halves the size of the picture with each. When what is behind it changes, the whole box is drawn again. A change of the radius from or to 0 encodes a part of the layer. |
| A `bg_shader` | no | patched per frame | Two instances that say the time and where the pointer is, and a draw call of its own. The GPU shades every pixel of the box in each frame, which is most of what it costs. |
| A rotation, eased or from a timed animation | no | no | The angle is applied at draw time, and no instance changes. The first angle other than 0 gives the node's own paint a draw call of its own, and that part of its layer is encoded once. The node keeps the call when it comes back to 0, until its part of the layer is encoded for another reason. A software adapter draws that first frame whole, and repaints only the box around the node after it. |
| A hover, pressed or focus text colour | no | the texts and icons that inherit it are patched | The walk below the element visits its whole subtree, at each frame of a transition. An element without such a colour is not walked. |
| `set_text` on a single line whose width stays the same | no | patched | A change of width is a layout change. So is a change of where the spaces are in a text that wraps or has a line limit. Use `tabular_numbers()` for digits. |
| `set_icon`, `set_placeholder` | no | patched | An icon keeps its box and is fitted into it. A placeholder with another number of letters encodes the input's own layer again, which holds only its text. |
| `set_style`, `append`, `insert`, `remove` | the node, its parent, and more ancestors while their sizes change | only the changed nodes and the ones that moved, in the parent's layer | Every other box keeps its layout, and is not asked again. A percent height (`size`, `min_size` or `max_size`) is the exception: that node is asked again when its parent's height changes. Instances that did not change are copied, or left where they are when every changed subtree keeps its number of instances and a quarter or less of the layer changed. When most of the layer changed, it is walked instead, which is no slower than a whole encode. |
| `set_grid_columns` | the grid, its parent, and more ancestors while their sizes change | only the changed cells, as with `set_style` | A grid's columns that stay the same change nothing. The other cells keep their layout. |
| Scrolling a container | no | no | The layer moves at draw time. |
| An idle frame | no | no | The display link stops, and `wake_at` sleeps until a timer. |
| `add_image` | no | no | The image is decoded when added and uploaded once. |
| First draw of a glyph or an icon size | no | the atlas | Rasterized once into the glyph atlas, then reused. |

Each node that is a scroll container or marked with `layer()` has its own
layer, so a change inside it encodes that layer only, for a layer with a fixed
size. A layer whose size follows its content encodes the parent layer too. An
`append` or `remove` writes the rows that changed or moved and copies the rest.
Keep a frequently changing node in its own layer, and keep static content in
another.
