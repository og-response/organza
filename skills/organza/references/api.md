# Organza: every public name

Written by `node skills/api.mjs` from the sources: do not change it by hand. If a method is not here, it does not exist.
Search it before you write a call (`grep -n "padding" api.md`). A method that starts with a dot is called on a value of
the type above it. If no result is shown, it gives the value back, so calls chain. Lengths are `f32` in points.

## organza

The core: nodes, styles, text, input. The same on every system.

- `div() -> El` An empty box with no paint, text or children.
- `text(s: impl Into<String>) -> El` A text leaf.
- `rich_text<I, S>(spans: I) -> El where I: IntoIterator<Item = S>, S: Into<Span>` A paragraph of spans, one text leaf.
- `span(s: impl Into<String>) -> Span` A span with no style of its own: the text's style applies to it.
- `text_input(initial: &str) -> El` An editable text: one line, a box of lines with `El::multiline`, or a password with `El::password`.
- `img(id: ImageId) -> El` An image drawn in the element's padding box.
- `icon(id: IconId) -> El` An icon drawn in the element's content box, fitted and centred with its aspect kept.
- `canvas(paint: impl Fn(&mut Canvas<'_>)) -> El` A node drawn by `paint`: lines, shapes and arcs, see `crate::Canvas`.
- `icons::CHECK: &str` A check mark.
- `icons::CLOSE: &str` A cross, as on a close button.
- `icons::PLUS: &str` A plus sign.
- `icons::CHEVRON_DOWN: &str` A chevron pointing down.
- `icons::ARROW_RIGHT: &str` An arrow pointing right.
- `icons::HEART: &str` A heart.
- `icons::STAR: &str` A five-point star.
- `icons::INFO: &str` An information sign: a circle with an i.
- `icons::EYE: &str` An open eye.
- `icons::SEARCH: &str` A magnifying glass.
- `icons::LOCK: &str` A padlock.
- `icons::BOLT: &str` A lightning bolt.
- `icons::CLOCK: &str` A clock face.
- `icons::FOLDER: &str` A folder.
- `icons::WIFI: &str` Wi-Fi signal arcs.
- `icons::USER: &str` A person's head and shoulders.
- `icons::DOWNLOAD: &str` A download arrow above a tray.
- `icons::WARNING: &str` A warning triangle with an exclamation mark.
- `icons::MAIL: &str` An envelope.
- `icons::SPARKLE: &str` A four-point sparkle.
- `icons::ALL: &[(&str, &str)]` Every icon, as (name, svg).
- `type menu::Action = Rc<dyn Fn(&mut Ui)>` The handler of a menu item.
- `menu::shortcut(menus: &[Menu], ui: &Ui, key: &Key) -> Option<Action>` The handler of the enabled item that `key` runs: the first enabled item in menu order whose shortcut is `key`, those of an enabled submenu included.
- `menu::item_at(menus: &[Menu], index: usize) -> Option<Vec<&MenuItem>>` The item with the number `index`, after the items that hold it, outermost first.
- `menu::has_shortcut(menus: &[Menu], key: &Key) -> bool` Whether some item of `menus` has `key` as its shortcut, enabled or not.
- `text::columns(c: char) -> usize` How many columns `c` takes in a font whose letters have one width: 2 for East Asian characters and emoji, 0 for a mark that stands on the character before it and for what is not seen, and 1 for the rest.
- `text::SUBPIXEL_VARIANTS: f32` The number of horizontal phases a glyph is rasterised at within one device pixel.
- `press(ui: &mut Ui, app: &mut dyn App, menus: &[Menu], key: &Key) -> bool` Gives `key` to the Ui, then to the app, and when neither uses it, runs the enabled menu item whose shortcut it is.
- `hsla(h: f32, s: f32, l: f32, a: f32) -> Color` HSL with hue, saturation and lightness in 0..=1, as GPUI's `hsla`.
- `rgb(hex: u32) -> Color` An opaque colour from `0xRRGGBB`.
- `rgba(hex: u32) -> Color` A colour from `0xRRGGBBAA`, with straight alpha.
- `FONT_BOLD: u16` A bold font weight, 700, for `El::font_weight`.
- `FONT_MEDIUM: u16` A medium font weight, 500, for `El::font_weight`.
- `FONT_SEMIBOLD: u16` A semibold font weight, 600, for `El::font_weight`.
- `KEY_NAMES: &[&str]` The names of the keys that are not characters.
- `is_key_name(name: &str) -> bool` Whether `name` is a key name that `Key` has: one character, or one of `KEY_NAMES`.
- `point(x: f32, y: f32) -> Point` A `Point` from its coordinates.
- `size(w: f32, h: f32) -> Size` A `Size` from its width and height.
- `MAX_IMAGE_SIDE: u32` The largest side of an image, in pixels.
- `type BuildPage = Box<dyn FnOnce(&mut Ui) -> Box<dyn App>>` Makes the page of a window, as the closure of `run` does.
- `type PageTask = Box<dyn FnOnce(&mut Ui)>` Something to do on a page.

### El

A description of a node and its children, mounted once with `Ui::append`.

- `.access(&self) -> Option<&Access>` What was set on the element for a screen reader, if anything.
- `.role(role: Role)` Sets the role of the node.
- `.access_label(label: impl Into<String>)` Sets the label of the node, the name a screen reader says.
- `.access_value(value: AccessValue)` Sets the value of the node.
- `.access_help(help: impl Into<String>)` Sets the help text of the node.
- `.access_hidden()` Leaves the node, and all it holds, out of the access tree.
- `.access_disabled()` Tells a screen reader that the node cannot be used now.
- `.access_selected(selected: bool)` Tells a screen reader whether the node is chosen in its list.
- `.access_expanded(expanded: bool)` Tells a screen reader that the node opens and closes something on the page, and whether that is open.
- `.child(child: impl Into<El>)` Appends `child` as the last child.
- `.children<I: IntoIterator<Item = E>, E: Into<El>>(children: I)` Appends each of `children`, in order.
- `.when(condition: bool, f: impl FnOnce(Self) -> Self)` Applies `f` when `condition` is true, and returns the element unchanged otherwise.
- `.slot(slot: &Slot)` Stores the node's id in `slot` when the element is mounted.
- `.style(f: impl FnOnce(&mut Style))` Changes the layout style directly, for the properties the other methods do not cover.
- `.flex()` Makes the node a flex container, with its children in a row unless `El::flex_col` is used.
- `.flex_col()` Makes the node a flex container whose children stack in a column.
- `.flex_row()` Makes the node a flex container whose children lie in a row.
- `.flex_wrap()` Makes the node a flex container whose children wrap onto new lines.
- `.grid_columns(tracks: impl IntoIterator<Item = Track>)` Makes the node a grid container with these columns.
- `.grid_cols(n: usize)` Makes the node a grid container with `n` equal columns.
- `.grid_rows(tracks: impl IntoIterator<Item = Track>)` Sets the first rows of the grid.
- `.col_span(n: usize)` How many columns the node takes in its grid.
- `.row_span(n: usize)` How many rows the node takes in its grid.
- `.col_start(n: usize)` The column the node starts in, counted from 1, as in CSS.
- `.hidden()` Hides the node and its subtree from layout and paint.
- `.flex_1()` Lets the node grow and shrink with the free space of its flex parent, from a basis of 0.
- `.flex_grow()` Lets the node take a share of the free space of its flex parent, with grow factor 1.
- `.flex_shrink_0()` Stops the node from shrinking in its flex parent.
- `.items_center()` Centres the children across the cross axis, or in height in a grid.
- `.items_start()` Aligns the children to the start of the cross axis, or of the height in a grid.
- `.items_end()` Aligns the children to the end of the cross axis, or of the height in a grid.
- `.items_baseline()` Aligns the children on their text baselines: that of the first line in each.
- `.justify_center()` Centres the children on the main axis.
- `.justify_end()` Packs the children at the end of the main axis.
- `.justify_between()` Spreads the children apart, with the free space between them.
- `.gap(v: f32)` Sets a gap of `v` logical pixels between the children, and between the rows and the columns of a grid.
- `.gap_x(v: f32)` Sets a gap of `v` logical pixels between columns.
- `.gap_y(v: f32)` Sets a gap of `v` logical pixels between rows.
- `.w(v: f32)` Sets the width in logical pixels.
- `.h(v: f32)` Sets the height in logical pixels.
- `.size(v: f32)` Sets the width and the height to `v` logical pixels each.
- `.w_full()` Makes the width the full width of the parent.
- `.h_full()` Makes the height the full height of the parent.
- `.size_full()` Makes the width and the height the full size of the parent.
- `.w_frac(f: f32)` Makes the width the fraction `f` of the parent's width: 0.5 is half, 1 is all of it.
- `.min_w(v: f32)` Sets the minimum width in logical pixels.
- `.min_h(v: f32)` Sets the minimum height in logical pixels.
- `.min_w_0()` Lets the width shrink to 0, so a flex item can be narrower than its content.
- `.min_h_0()` Lets the height shrink to 0.
- `.max_w(v: f32)` Sets the maximum width in logical pixels.
- `.max_h(v: f32)` Sets the maximum height in logical pixels.
- `.p(v: f32)` Sets the padding on all four sides, in logical pixels.
- `.px(v: f32)` Sets the padding on the left and right sides, in logical pixels.
- `.py(v: f32)` Sets the padding on the top and bottom sides, in logical pixels.
- `.pt(v: f32)` Sets the padding on the top side, in logical pixels.
- `.pr(v: f32)` Sets the padding on the right side, in logical pixels.
- `.pb(v: f32)` Sets the padding on the bottom side, in logical pixels.
- `.pl(v: f32)` Sets the padding on the left side, in logical pixels.
- `.border_all(v: f32)` Sets the border width on all four sides, in logical pixels.
- `.border_x(v: f32)` Sets the border width on the left and right sides, in logical pixels.
- `.border_y(v: f32)` Sets the border width on the top and bottom sides, in logical pixels.
- `.border_t(v: f32)` Sets the border width on the top side, in logical pixels.
- `.border_r(v: f32)` Sets the border width on the right side, in logical pixels.
- `.border_b(v: f32)` Sets the border width on the bottom side, in logical pixels.
- `.border_l(v: f32)` Sets the border width on the left side, in logical pixels.
- `.border(v: f32)` Sets the border width on all four sides, in logical pixels.
- `.relative()` Places the node in the normal flow, offset by its insets.
- `.absolute()` Takes the node out of the flow.
- `.top(v: f32)` Sets the top inset in logical pixels: the distance from the top of the parent's box.
- `.right(v: f32)` Sets the right inset in logical pixels: the distance from the right of the parent's box.
- `.bottom(v: f32)` Sets the bottom inset in logical pixels: the distance from the bottom of the parent's box.
- `.left(v: f32)` Sets the left inset in logical pixels: the distance from the left of the parent's box.
- `.overflow_y_scroll()` Children scroll vertically in their own layer.
- `.overflow_x_scroll()` Children scroll sideways in their own layer.
- `.overflow_scroll()` Children scroll both ways in their own layer.
- `.overflow_hidden()` Children are clipped to the padding box.
- `.layer()` Children are encoded in their own layer: changes inside do not re-encode the parent's layer.
- `.bg(c: Color)` Sets the background colour.
- `.border_color(c: Color)` Sets the border colour.
- `.rounded(r: f32)` Rounds the corners with radius `r` in logical pixels.
- `.rounded_corners(r: Corners)` Rounds each corner by its own radius, for a part that ends a row or a column.
- `.rounded_full()` Rounds the corners as far as they go, so a square becomes a circle.
- `.opacity(o: f32)` Sets the opacity, from 0 to 1.
- `.object_fit(fit: Fit)` How the image fits the box: stretched by default, see `Fit`.
- `.shadow(color: Color, offset: Point, blur: f32, spread: f32)` A soft shadow, as CSS `box-shadow`: the box moved by `offset`, grown by `spread` (negative shrinks it) and blurred by `blur`.
- `.shadows(shadows: impl Into<Shadows>)` The shadows of the box, as CSS `box-shadow` with a list: the first is on top.
- `.bg_gradient(angle_degrees: f32, from: Color, to: Color)` A linear gradient fill from `from` to `to`, as CSS: 0 degrees runs to the top, 90 to the right.
- `.text_gradient(angle_degrees: f32, from: Color, to: Color)` Fills the letters of the element's own text, or its icon, with a linear gradient from `from` to `to`, as CSS does with `background-clip: text`.
- `.backdrop_blur(radius: f32)` Blurs what the page draws behind the element, in its box and its rounded corners, as CSS `backdrop-filter: blur()`.
- `.transition(timing: impl Into<Timing>)` Runs changes of paint over `timing`, such as hover paint.
- `.enter_from(f: impl FnOnce(&mut Paint))` Starts the node from the paint `f` makes of its own, and moves it to its own paint with its transition.
- `.animate(timing: impl Into<Timing>, f: impl FnMut(&mut Ui, NodeId, f32))` Calls `f` each frame with the position of `timing` from 0 to 1, from the node's first frame.
- `.animate_own(timing: impl Into<Timing>, f: impl FnMut(&mut Ui, NodeId, f32))` Like `El::animate`, for a widget that moves something in an element that it gives to the app, which may animate that too.
- `.animate_loop(timing: impl Into<Timing>, f: impl FnMut(&mut Ui, NodeId, f32))` Like `El::animate`, but starts over at the end of each round.
- `.scale(scale: f32)` Moves the node by `scale` about the centre of its box, and everything in it.
- `.rotate(degrees: f32)` Turns the node and everything in it by `degrees` clockwise about the centre of its box: its fill, border and shadows, its text, icons and images, and its children, with the cut of the node if it clips.
- `.translate(x: f32, y: f32)` Moves the node and everything in it by `x` and `y` logical pixels.
- `.pose(pose: Pose)` Turns the node and everything in it out of the page, about the centre of its box, and moves it nearer to the eye or away from it: a card that leans to the pointer, a cover of a gallery, a ring of pictures.
- `.hover_pose(pose: Pose)` The pose shown while the pointer is over the node.
- `.active_pose(pose: Pose)` The pose shown while the node is pressed.
- `.hover_bg(c: Color)` The background shown while the pointer is over the node.
- `.hover_bg_gradient(angle_degrees: f32, from: Color, to: Color)` The gradient shown while the pointer is over the node, as `El::bg_gradient`.
- `.hover_scale(scale: f32)` The scale shown while the pointer is over the node.
- `.hover_translate(x: f32, y: f32)` The translation shown while the pointer is over the node.
- `.active_bg(c: Color)` The background shown from a primary mouse down on the node, or on one of its descendants, until the mouse goes up or leaves the window.
- `.active_bg_gradient(angle_degrees: f32, from: Color, to: Color)` The gradient shown while the node is pressed, as `El::bg_gradient`.
- `.active_border_color(c: Color)` The border colour shown while the node is pressed.
- `.active_scale(scale: f32)` The scale shown while the node is pressed.
- `.active_translate(x: f32, y: f32)` The translation shown while the node is pressed.
- `.active_shadows(shadows: impl Into<Shadows>)` The shadows shown while the node is pressed, in place of all the base ones.
- `.cursor(cursor: Cursor)` The pointer shape over the node.
- `.hover_border_color(c: Color)` The border colour shown while the pointer is over the node.
- `.hover_shadow(color: Color, offset: Point, blur: f32, spread: f32)` The shadow shown while the pointer is over the node, as `El::shadow`.
- `.hover_shadows(shadows: impl Into<Shadows>)` The shadows shown while the pointer is over the node, in place of all the base ones.
- `.hover_text_color(c: Color)` The colour of the text and the icons in the node while the pointer is over it.
- `.active_text_color(c: Color)` The colour of the text and the icons in the node while it is pressed, as `El::hover_text_color`.
- `.focus_text_color(c: Color)` The colour of the text and the icons in the node while it has the focus from the keyboard, as `El::hover_text_color`.
- `.text_size(size: f32)` Sets the font size in logical pixels.
- `.text_xs()` Sets the font size to 12 logical pixels.
- `.text_sm()` Sets the font size to 14 logical pixels.
- `.text_base()` Sets the font size to 16 logical pixels.
- `.text_lg()` Sets the font size to 18 logical pixels.
- `.text_xl()` Sets the font size to 20 logical pixels.
- `.text_color(c: Color)` Sets the colour of the text, or the tint of an icon.
- `.font_weight(w: u16)` Sets the font weight on the CSS scale: 400 is regular and 700 bold.
- `.font_family(family: &str)` Sets the font family by name, as the text backend knows it.
- `.tabular_numbers()` Makes every digit take the same width, so columns of numbers line up.
- `.italic()` Sets the italic face of the font.
- `.underline()` Puts a rule under each line of the text, in the text's colour.
- `.line_through()` Puts a rule through the middle of each line of the text, in the text's colour.
- `.text_left()` Sets each line of the text at the left of its box.
- `.text_center()` Centres each line of the text in its box.
- `.text_right()` Sets each line of the text at the right of its box.
- `.line_height(lh: f32)` Sets the distance between lines in logical pixels.
- `.line_height_times(times: f32)` Sets the distance between lines as so many times the font size, whatever that is: 1.2 is close, and 1.618 is what a text has without it.
- `.letter_spacing(px: f32)` Adds `px` logical pixels after each character, the last one of a line included, as CSS `letter-spacing`.
- `.whitespace_nowrap()` Keeps the text on one line.
- `.letter_effect(f: impl Fn(&mut Letter))` Draws each letter of the text as `f` says, for an effect: moved, scaled, faded, blurred, in other colours, or as another letter.
- `.line_clamp(n: u32)` Limits the text to `n` lines.
- `.truncate()` Keeps the text on one line, ending it in "…" when it does not fit.
- `.truncate_middle()` Keeps the text on one line, with "…" in its middle when it does not fit, so that both its start and its end stay in view.
- `.truncate_start()` Keeps the text on one line, with "…" at its start when it does not fit, so that its end stays in view.
- `.on_click(f: impl FnMut(&mut Ui, NodeId))` Calls `f` when the node is clicked, or a descendant that has no click handler of its own is.
- `.on_press(f: impl FnMut(&mut Ui, NodeId, PressEvent) -> bool)` Calls `f` when a pointer button goes down over the node or a node under it: which button, how many times in a row, with which modifier keys and where, see `PressEvent`.
- `.on_any_press(f: impl FnMut(&mut Ui, NodeId, PressEvent))` Calls `f` when a pointer button goes down over the node or a node under it, also when an `El::on_press` there uses the press: for what any press puts away, such as a tooltip.
- `.on_span_click(f: impl FnMut(&mut Ui, NodeId, usize))` Calls `f` with the node and the index of the span, in the list given to `rich_text` or `Ui::set_rich_text`, when a `Span::link` of this text is clicked: pressed and released over the same link.
- `.on_scroll(f: impl FnMut(&mut Ui, NodeId))` Calls `f` when the node's scroll offset changes: by the wheel, by `Ui::scroll_to` or `Ui::scroll_to_x`, or when a layout clamps it.
- `.on_scroll_metrics(f: impl FnMut(&mut Ui, NodeId, ScrollMetrics))` Calls `f` with the metrics of a scroll container when they differ from the last call: once at the first frame, then after each change of the offset, the content or the view.
- `.focusable()` Lets the node take the focus, by a press or with Tab.
- `.tab_index(index: i16)` The place of the node in Tab order within its focus root: a lower index comes first, and nodes with the same index keep tree order.
- `.z_index(index: i16)` How near to the eye the node is drawn among the children of its parent: one with a higher index is drawn over one with a lower index, and those with the same one are drawn in tree order.
- `.disabled(disabled: bool)` Turns the node and its subtree off, or on again, as `Ui::set_disabled` does later: for a button that has nothing to do now.
- `.disabled_opacity(opacity: f32)` The opacity shown while the node itself is `El::disabled`, and not only one above it.
- `.invalid(invalid: bool)` Says that what is in the node is wrong, or right again, as `Ui::set_invalid` does later: for a field with a value that the app does not take.
- `.invalid_border_color(c: Color)` The border colour shown while the node, or one above it, is `El::invalid`.
- `.ignore_pointer()` Makes the node and its subtree invisible to the pointer.
- `.selectable()` Lets the pointer select the text below the node, over all its texts in tree order: a drag selects, a double press selects a word and a triple press a paragraph.
- `.selection_color(c: Color)` The fill behind the text that is selected in the node and in what is below it: in a `crate::text_input` or in an `El::selectable` region.
- `.unselectable()` Leaves the node and what is below it out of the `El::selectable` region around it: a press in it selects nothing, and its text is not copied.
- `.focus_bg(c: Color)` The background shown while the node has the focus from the keyboard, which is by Tab or `Ui::focus_next`.
- `.focus_border_color(c: Color)` The border colour shown while the node has the focus from the keyboard.
- `.focus_shadow(color: Color, offset: Point, blur: f32, spread: f32)` The shadow shown while the node has the focus from the keyboard, as `El::shadow`.
- `.focus_shadows(shadows: impl Into<Shadows>)` The shadows shown while the node has the focus from the keyboard, in place of all the base ones.
- `.focus_ring(color: Color, width: f32, gap: f32)` A ring shown around the node while it has the focus from the keyboard: `width` wide and `gap` px outside its border box, as CSS `outline` with `outline-offset`.
- `.on_key(f: impl FnMut(&mut Ui, NodeId, &Key) -> bool)` Gives the node the keys that reach it: the focused node first, then its ancestors.
- `.on_wheel(f: impl FnMut(&mut Ui, NodeId, Point) -> bool)` Calls `f` with the node and the wheel delta in logical pixels when the wheel turns over the node or a node under it.
- `.on_drag(f: impl FnMut(&mut Ui, NodeId, DragEvent))` Gives the node the steps of a drag from a press on it, or on a descendant without a drag handler.
- `.on_hover(f: impl FnMut(&mut Ui, NodeId, bool))` Calls `f` with true when the pointer enters the node, and with false when it leaves.
- `.on_move(f: impl FnMut(&mut Ui, NodeId, Point))` Calls `f` at each move of the pointer over the node or a node under it, with the point in the node's border box: for what follows the pointer, such as the values of a chart at the place under it.
- `.on_focus_visible(f: impl FnMut(&mut Ui, NodeId, bool))` Calls `f` with true when the node, or one in it, begins to show that it has the focus, and with false when that ends.
- `.drag_value<T: 'static>(value: T)` Lets a press on the node, or on a node under it that has no value of its own, carry `value` once the pointer moves more than 4 logical pixels.
- `.on_drag_out(f: impl FnMut(&mut Ui, NodeId))` Lets the value of `El::drag_value` go on outside of the window, as files that the system drags for other applications.
- `.on_drop<T: 'static>(f: impl FnMut(&mut Ui, NodeId, &T, DropEvent))` Calls `f` with a value of type `T` that is let go over the node, and with the point of the drop.
- `.on_drop_over(f: impl FnMut(&mut Ui, NodeId, bool))` Calls `f` with true when a value or files that the node takes come over it, and with false when they leave, are dropped or the drag ends.
- `.placeholder(s: &str)` The text shown while the input is empty, at half opacity.
- `.multiline()` Lets the input hold several lines: Enter inserts a newline and the text wraps to the width.
- `.password()` Makes the input one for a password, which shows a dot for each `char` of its text.
- `.enter_submits()` Makes Enter call `El::on_submit` in a multi-line input, as in a chat.
- `.on_change(f: impl FnMut(&mut Ui, NodeId))` Called once for each change of the text, after it changed.
- `.on_edit(f: impl FnMut(&mut Ui, NodeId, &EditCommand) -> bool)` Gives each edit of the keyboard to `f` before the input makes it: typed text, a move of the caret, a delete, paste, undo and the composing text of an input method.
- `.keys_first()` Gives each key press to `El::on_key` of the input before it is typed or edits the text.
- `.caret_color(c: Color)` The colour of the caret.
- `.on_submit(f: impl FnMut(&mut Ui, NodeId))` Called when Enter is pressed in a single-line input, or in a multi-line one with `El::enter_submits`.
- `.glass(glass: Glass)` Puts the system's glass behind the node.
- `.keymap(keymap: Keymap) -> El` Gives the node `keymap` as one of its key handlers, so the keymap sees the keys while the node or a node under it has the focus, and a binding on an inner node wins over the same key on an outer one.
- `.bg_shader(fill: ShaderFill)` Fills the element with what a shader draws, over its background and under its border and what is in it, cut to its rounded corners.
- `.key(key: impl Hash)` Names the element among its siblings, for a `View`: the element with the same key in the next description is the same node, wherever it is among them.
- `.local<T: 'static>(local: &Local<T>)` Lets the element drawn in the place of this one go on with what `local` remembers.
- `.keep_children()` Leaves what is in the element to its widget: when a `View` draws it again, the nodes in it stay as they are.
- `.window_drag()` Makes the node move the window, as a title bar does: a press on it that moves drags the window, and a double press maximizes the window or gives it its size back.
- `.window_maximize_button()` Tells the system that the node is the button that maximizes the window, in a page with a title bar of its own.

### Slot

A place to keep the id of a node, filled when the element that carries it is mounted. Has `Default`.

- `.get(&self) -> Option<NodeId>` The id of the node this slot was given to at its latest mount, or None before one.

### Ui

A retained tree of nodes built from `El`s, laid out, encoded into GPU instances and patched in place.

- `.access(&self, id: NodeId) -> Option<&Access>` What the app set on the node, if anything.
- `.set_access(&mut self, id: NodeId, change: impl FnOnce(&mut Access))` Changes what the app says about the node.
- `.access_tree(&self) -> Vec<AccessNode>` The nodes a screen reader sees, parents before their children.
- `.access_at(&self, p: Point) -> Option<NodeId>` The node of the access tree under `p`: the node `Ui::hit_test` finds there, or its nearest ancestor that is listed.
- `.access_press(&mut self, id: NodeId) -> bool` Clicks the node, as Enter does on the focused node, without moving the focus.
- `.access_adjust(&mut self, id: NodeId, up: bool) -> bool` Adjusts a slider in the access tree up (`up`) or down, by the key its own handler reads.
- `.access_show(&mut self, id: NodeId) -> bool` Scrolls each scroll container around the node until the node is inside it, as a screen reader wants for the node it has come to.
- `.access_scroll(&mut self, id: NodeId, pages: Point) -> bool` Scrolls the nearest scroll container that holds the node, or is it, and can go that way: by `pages` times nine tenths of what it shows, x to the right and y down.
- `.access_set_text(&mut self, id: NodeId, text: &str) -> bool` Replaces the whole text of a text input in the access tree, as typing does: the caret goes to the end and `on_change` is called once when the text changed.
- `.files_over(&mut self, pos: Point, files: &[PathBuf]) -> bool` Files are held over the window at `pos`.
- `.files_exit(&mut self)` The files left the window, or the system ended the drag.
- `.files_drop(&mut self, pos: Point, files: Vec<PathBuf>) -> bool` The files were let go at `pos`.
- `.drag_files_out(&mut self, files: Vec<PathBuf>) -> bool` Has the dragged value go on outside of the window as `files`, whole paths, which the system then drags for other applications.
- `.dragged(&self) -> Option<NodeId>` The node whose value is being carried now, or None when no value is, including when only files are over the window.
- `.choose_files(&mut self, dialog: FileDialog, chosen: impl FnOnce(&mut Ui, Vec<PathBuf>))` Shows a dialog of the system, and runs `chosen` with what the user chose: one path, or more with `FileDialog::open_many`, or none when the dialog was cancelled or could not be shown.
- `.focus(&mut self, id: NodeId)` Gives the focus to `id`, if it can take it.
- `.focus_visible(&mut self, id: NodeId)` Gives the focus to `id` as Tab does: it shows the focus paint and is scrolled into view.
- `.used_keyboard(&self) -> bool` Whether the user last pressed a key, and not a button of the pointer.
- `.reveal(&mut self, id: NodeId)` Scrolls each scroll container around `id` on both axes until the node is inside it, with the room its focus ring needs.
- `.blur(&mut self)` Removes the focus.
- `.focused(&self) -> Option<NodeId>` The focused node, if any.
- `.focused_input(&self) -> Option<NodeId>` The focused node, if it is a text input.
- `.focus_next(&mut self)` Moves the focus to the next node in Tab order, wrapping around, and scrolls it into view.
- `.focus_previous(&mut self)` Moves the focus to the previous node in Tab order, wrapping around, and scrolls it into view.
- `.key(&mut self, key: &Key) -> bool` Gives `key` to the focused node, then to its ancestors, until a handler returns true.
- `.key_first(&mut self, key: &Key) -> bool` Gives a key press to the key handlers of the focused input and of the nodes around it, when the input has `El::keys_first` and composes no text.
- `.set_tab_index(&mut self, id: NodeId, index: i16)` Changes the place of the node in Tab order, as `crate::El::tab_index` sets it: in a row of choices, Tab stops at the chosen one alone.
- `.tab_index(&self, id: NodeId) -> Option<i16>` The place of the node in Tab order.
- `.set_native_glass(&mut self, native: bool)` Tells the page whether the platform puts glass behind it.
- `.has_glass(&self) -> bool` Whether the system puts glass behind this page: on macOS, and on Windows 11 from version 22H2 on.
- `.set_dark_glass(&mut self, dark: bool)` Makes the glass dark or light, to go with a page that has its own look.
- `.dark_glass(&self) -> Option<bool>` What `Ui::set_dark_glass` was told last.
- `.glass_panels(&self) -> Vec<GlassPanel>` The glass nodes that are shown, from the back to the front: the window's back first, and a panel before the ones inside it.
- `.add_icon(&mut self, icon: Icon) -> IconId` Adds an icon and returns its id.
- `.add_image(&mut self, image: Image) -> ImageId` Adds an image and returns its id.
- `.remove_image(&mut self, id: ImageId)` Removes an image.
- `.image(&self, id: ImageId) -> Option<&Image>` The image with this id, if it is still added.
- `.pointer(&self) -> Option<Point>` Where the pointer is in window coordinates, or None outside the window.
- `.is_button_down(&self) -> bool` Whether the primary button or a finger is down.
- `.modifiers(&self) -> KeyModifiers` The modifier keys that are held now, for a handler that does something else with one, as a Shift-click that selects a range.
- `.set_modifiers(&mut self, modifiers: KeyModifiers)` Says which modifier keys are held.
- `.hit_test(&self, p: Point) -> Option<NodeId>` The topmost node under `p`, in window coordinates.
- `.drags_at(&self, p: Point) -> bool` Whether a press at `p`, in window coordinates, starts a drag of a node with `crate::El::on_drag`.
- `.dispatch(&mut self, event: Event) -> bool` Routes an input event.
- `.cancel_click(&mut self)` Has the press that is down now click nothing when it ends: for a handler of `crate::El::on_drag` that has taken what was pressed away, and with it what in it would be clicked at the release.
- `.cursor(&self) -> Cursor` The pointer shape under the pointer: the nearest node that sets one.
- `.pointer_is_finger(&self) -> bool` Whether the pointer is a finger, which rests over nothing: what comes for a pointer that rests, such as a tooltip, leaves it alone.
- `.set_pointer_is_finger(&mut self, is_finger: bool)` Says whether the pointer is a finger from now on.
- `.hovered(&self) -> Option<NodeId>` The node under the pointer that has a hover paint: the nearest one, or None.
- `.max_scroll(&self, id: NodeId) -> Option<f32>` How far the node's content can scroll down, in logical pixels: the content's height past its view. 0 when nothing overflows or y does not scroll, and None for a stale id.
- `.max_scroll_x(&self, id: NodeId) -> Option<f32>` How far the node's content can scroll sideways, as `Ui::max_scroll`.
- `.scroll_y(&self, id: NodeId) -> Option<f32>` The vertical scroll offset in logical pixels, or None for a node with no layer of its own.
- `.scroll_x(&self, id: NodeId) -> Option<f32>` The sideways scroll offset in logical pixels, or None for a node with no layer of its own.
- `.scroll_to(&mut self, id: NodeId, y: f32)` Scrolls a scroll container down, clamped to its content.
- `.scroll_to_x(&mut self, id: NodeId, x: f32)` Scrolls a scroll container sideways, clamped to its content.
- `.drawn_bounds(&self, id: NodeId) -> Option<Rect>` Where the node's layout box is drawn in the window: `Ui::bounds` with the base transforms of the node and of its ancestors applied.
- `.seen_bounds(&self, id: NodeId) -> Option<Rect>` The part of `Ui::drawn_bounds` that is inside of the window and of all the scroll containers and other clipping nodes around the node.
- `.bounds(&self, id: NodeId) -> Option<Rect>` Where the node's layout box is in the window, after scrolling.
- `.layout(&mut self)` Lays out what changed since the last call, and places the anchored overlays.
- `.notify(&mut self, notification: Notification)` Has the system show a notification.
- `.notify_with(&mut self, notification: Notification, clicked: impl FnOnce(&mut Ui))` Like `Ui::notify`, and runs `clicked` when the user clicks on it, once the window is in front.
- `.open_overlay(&mut self, el: El, options: Overlay) -> NodeId` Adds `el` above the whole page and returns its id.
- `.dismiss_on_resize(&mut self, id: NodeId)` Has the dismiss handler of the overlay `id` called when the window changes its size, as a press outside does: for an overlay at a point, such as a context menu, which would be out of place then.
- `.let_press_through(&mut self, id: NodeId, goes_on: bool)` Has a press outside the overlay `id` go on to what it lands on, once the dismiss handler has run.
- `.overlay_owner(&self, id: NodeId) -> Option<NodeId>` The node that the open overlay `id` belongs to, see `Overlay::owner`: for one that asks which of the others were opened from what is in it.
- `.close_overlay(&mut self, id: NodeId)` Removes an overlay.
- `.overlays(&self) -> Vec<NodeId>` The open overlays, bottom first.
- `.take_picture(&mut self, taken: impl FnOnce(&mut Ui, Result<Image, String>))` Draws the page into a picture, with the pixels that its window shows, and runs `taken` with it once this event or frame is over.
- `.prepare(&mut self) -> &[DrawItem]` Lays out, patches and encodes what changed, and plans the draw calls.
- `.plan(&self) -> &[DrawItem]` The draw calls of the last `Ui::prepare`, in drawing order.
- `.backdrop(&self, width: usize, height: usize) -> Option<u32>` The colour of the plan's backdrop, premultiplied RGBA8 as `Instance::color`, when it has one for a target of `width` by `height` device pixels: the first instance of the first call is an opaque, square, borderless quad over every pixel, drawn as it is.
- `.layer_instances(&self, layer: u32) -> (&[Instance], u64)` A layer's instances and a version that changes whenever they do.
- `.layer_changes(&self, layer: u32, since: u64) -> Option<Vec<Range<u32>>>` The ranges of instance indices of `layer` that may differ from what they were at version `since`.
- `.layer_changes_into(&self, layer: u32, since: u64, ranges: &mut Vec<Range<u32>>) -> bool` `Ui::layer_changes` into `ranges`, whose memory is used again, for a renderer that asks in every frame.
- `.layer_slots(&self) -> usize` The number of layer slots, live or freed.
- `.layer_live(&self, layer: u32) -> bool` Whether `layer` is in use.
- `.scroll_metrics(&self, id: NodeId) -> Option<ScrollMetrics>` The metrics of a scroll container, or None for a node that is not one.
- `.selected_text(&self) -> Option<String>` The selected text of the page, or None when none is selected.
- `.select_text(&mut self, id: NodeId)` Selects all the text of the `crate::El::selectable` node `id`.
- `.clear_text_selection(&mut self)` Drops the text selection of the page.
- `.takes_edit(&self, command: &EditCommand) -> bool` Whether `Ui::edit` has something to do for `command` now: any command while a text input has the focus, and without one, copying and selecting all while text of the page is selected and no modal overlay is open above it.
- `.text_offset_at(&mut self, id: NodeId, pos: Point) -> Option<usize>` The byte of the text node `id` nearest to `pos`, a point of the window: where a press would put a caret.
- `.input_text(&self, id: NodeId) -> Option<&str>` The text of the input `id`.
- `.input_selection(&self, id: NodeId) -> Option<Range<usize>>` The selected bytes of the input `id`: empty when only the caret is shown.
- `.input_marked(&self, id: NodeId) -> Option<Range<usize>>` The bytes of the composing text of the input `id`, if it has any.
- `.set_input_text(&mut self, id: NodeId, text: &str)` Replaces the whole text, puts the caret at its end and clears the selection.
- `.set_placeholder(&mut self, id: NodeId, placeholder: &str)` Changes the placeholder of the input `id`.
- `.is_password(&self, id: NodeId) -> bool` Whether the input `id` is one for a password: see `El::password`.
- `.set_password_shown(&mut self, id: NodeId, shown: bool)` Shows the text of the password input `id`, or dots in its place again, as a button with an eye does.
- `.set_input_selection(&mut self, id: NodeId, range: Range<usize>)` Selects the bytes `range` of the input `id`, with the caret at its end.
- `.set_clipboard(&mut self, clipboard: Box<dyn Clipboard>)` Replaces the clipboard that copy, cut and paste use.
- `.copy_text(&mut self, text: &str)` Puts `text` on the clipboard that copy, cut and paste use.
- `.copy_files(&mut self, files: &[PathBuf])` Puts `files` on the clipboard that copy, cut and paste use, so that they can be pasted in another program such as the Finder, the Explorer or the file manager of a Linux desktop.
- `.copied_files(&mut self) -> Vec<PathBuf>` The files on the clipboard, copied here or in another program.
- `.copy_picture(&mut self, png: &[u8])` Puts a picture on the clipboard, so that it can be pasted in another program.
- `.copied_picture(&mut self) -> Option<Vec<u8>>` The picture on the clipboard as the bytes of a file, copied here or in another program.
- `.copied_text(&mut self) -> Option<String>` The text on the clipboard that copy, cut and paste use, copied here or in another program.
- `.edit(&mut self, command: EditCommand) -> bool` Applies `command` to the focused input.
- `.can_undo(&self, id: NodeId) -> bool` Whether the input `id` has a step to undo.
- `.can_redo(&self, id: NodeId) -> bool` Whether the input `id` has an undone step to make again.
- `.set_input_steps(&mut self, id: NodeId, undo: bool, redo: bool)` Says whether there is a step to undo and one to redo, for an input whose edits the app makes itself in `El::on_edit`.
- `.caret_rect(&self, id: NodeId) -> Option<Rect>` The caret rectangle of the focused input `id`, where the caret is drawn in window coordinates, with the base transforms applied.
- `.input_rects(&self, id: NodeId, range: Range<usize>) -> Vec<Rect>` Where the bytes `range` of the input `id` are drawn, in window coordinates with the base transforms applied: a rectangle for each line that they are on, without what the input's box cuts off.
- `.input_offset_at(&self, id: NodeId, pos: Point) -> Option<usize>` The byte of the input `id` where a press at `pos` of the window puts the caret.
- `.input_lines(&self, id: NodeId) -> Vec<Range<usize>>` The bytes on each line of the input `id`, as its box wraps them.
- `.input_seen(&self, id: NodeId) -> Option<Range<usize>>` The bytes of the input `id` that are not scrolled out of its box: the letters of its one line, or whole lines.
- `.input_stops(&self, id: NodeId) -> Vec<usize>` The bytes of the input `id` where the caret can stand, from 0 to the end of the text.
- `.frame_time(&self) -> Instant` The time that this frame is for, by which timers and animations go.
- `.after(&mut self, id: NodeId, wait: Duration, f: impl FnOnce(&mut Ui, NodeId))` Calls `f` once, `wait` from now, for a message that goes away by itself or a step every second.
- `.stop_timer(&mut self, id: NodeId)` Ends the timer of the node, if it has one.
- `.animate(&mut self, id: NodeId, timing: impl Into<Timing>, f: impl FnMut(&mut Ui, NodeId, f32))` Calls `f` once a frame with the position of `timing`, from 0 at the first frame to 1 at the last.
- `.animate_loop(&mut self, id: NodeId, timing: impl Into<Timing>, f: impl FnMut(&mut Ui, NodeId, f32))` Like `Ui::animate`, but starts over at the end of each round and goes on until `Ui::stop_animation`.
- `.stop_animation(&mut self, id: NodeId)` Ends the timed animation of the node.
- `.animate_own(&mut self, id: NodeId, timing: impl Into<Timing>, f: impl FnMut(&mut Ui, NodeId, f32))` Like `Ui::animate`, for a widget that moves something in an element that it gives to the app.
- `.animate_own_loop(&mut self, id: NodeId, timing: impl Into<Timing>, f: impl FnMut(&mut Ui, NodeId, f32))` Like `Ui::animate_own`, but starts over at the end of each round, as `Ui::animate_loop` does, and goes on until `Ui::stop_own_animation`.
- `.stop_own_animation(&mut self, id: NodeId)` Ends the animation that `Ui::animate_own` or `Ui::animate_own_loop` has started.
- `.set_reduced_motion(&mut self, reduced: bool)` Turns reduced motion on or off.
- `.reduced_motion(&self) -> bool` Whether reduced motion is on.
- `Ui::new(text: Box<dyn TextBackend>, viewport: Size, scale: f32, root: El) -> Ui` Builds a tree with `root` as the page, for a window of `viewport` logical pixels at `scale` device pixels per logical pixel.
- `.root(&self) -> NodeId` The page: the element given to `Ui::new`.
- `.is_live(&self, id: NodeId) -> bool` Whether `id` still names a live node: it was not removed.
- `.viewport(&self) -> Size` The window size in logical pixels.
- `.scale(&self) -> f32` The device pixels per logical pixel.
- `.frame_number(&self) -> u64` The number of frames prepared so far.
- `.stats(&self) -> FrameStats` The work done for the last frame: everything since the `prepare` before it, including layout run early by a virtual list.
- `.node_count(&self) -> usize` The number of live nodes, including the page's root and the overlay host.
- `.layer_count(&self) -> usize` The number of live layers.
- `.request_frame(&mut self)` Asks for one more frame, as an animation does each frame.
- `.wants_frame(&self) -> bool` Whether a frame is wanted: something changed, a transition runs, or a frame was requested.
- `.start_frame(&mut self, now: Instant)` Starts the frame at `now`, which ends the wait for every wake up to then.
- `.advance_to(&mut self, now: Instant)` Sets the time that transitions run by, as `Ui::start_frame` does.
- `.wake_at(&mut self, at: Instant)` Asks for a frame at `at` and none before it, as a timer does: the platform sleeps until then instead of ticking every refresh.
- `.next_wake(&self) -> Option<Instant>` When the platform runs the next frame if nothing asks for one before.
- `.request_tick(&mut self)` Asks for the next display tick even if nothing is drawn in it, as a benchmark driver that steps every tick does.
- `.take_tick(&mut self) -> bool` Whether a tick was asked for since the last call.
- `.set_viewport(&mut self, viewport: Size, scale: f32)` Sets the window size in logical pixels and the device pixels per logical pixel.
- `.append(&mut self, parent: NodeId, el: El) -> Option<NodeId>` Appends `el` as the last child of `parent` and returns its id.
- `.insert(&mut self, parent: NodeId, index: usize, el: El) -> Option<NodeId>` Inserts `el` as child number `index` of `parent`.
- `.remove(&mut self, id: NodeId)` Removes the node and its subtree.
- `.clear_children(&mut self, id: NodeId)` Removes every child of the node, and the overlays that are owned by them.
- `.layout_size(&self, id: NodeId) -> Option<Size>` The node's border-box size from the last layout.
- `.children(&self, id: NodeId) -> Vec<NodeId>` The children of the node, in order.
- `.parent(&self, id: NodeId) -> Option<NodeId>` The parent of a node.
- `.set_paint(&mut self, id: NodeId, f: impl FnOnce(&mut Paint))` Changes paint without changing layout: patched in place when the node keeps the same number of instances.
- `.set_z_index(&mut self, id: NodeId, index: i16)` Changes how near to the eye the node is drawn among its siblings, as `El::z_index` sets it.
- `.z_index(&self, id: NodeId) -> Option<i16>` How near to the eye the node is drawn among its siblings.
- `.repaint(&mut self, id: NodeId)` Runs a canvas node's painter again, or the `El::letter_effect` of a text, for data it reads that changed.
- `.set_bg(&mut self, id: NodeId, bg: Color)` Sets the background colour.
- `.set_opacity(&mut self, id: NodeId, opacity: f32)` Sets the opacity, from 0 to 1.
- `.set_hover(&mut self, id: NodeId, f: impl FnOnce(&mut Refine))` Changes how the node looks while the pointer is over it.
- `.set_active(&mut self, id: NodeId, f: impl FnOnce(&mut Refine))` Changes how the node looks while it is pressed.
- `.set_style(&mut self, id: NodeId, f: impl FnOnce(&mut Style))` Changes the layout style: the node and its parent are laid out again, and more ancestors while their sizes change.
- `.set_disabled(&mut self, id: NodeId, disabled: bool)` Turns the node and all it holds off, or on again.
- `.set_invalid(&mut self, id: NodeId, invalid: bool)` Says that what is in the node is wrong, or right again.
- `.disabled(&self, id: NodeId) -> bool` Whether the node or one that holds it is turned off, so that the user cannot use it: for a widget that does something a while after a press.
- `.set_grid_columns(&mut self, id: NodeId, tracks: impl IntoIterator<Item = Track>)` Changes the columns of a grid container, for example when the window gets narrow.
- `.text_width(&mut self, text: &str, style: &TextStyle) -> f32` The width of `text` on one line in `style`, in logical pixels, without a node for it.
- `.set_text(&mut self, id: NodeId, text: &str)` Sets the text of a text node.
- `.set_rich_text<I, S>(&mut self, id: NodeId, spans: I) where I: IntoIterator<Item = S>, S: Into<Span>` Sets the text and the styles of a text node.
- `.set_icon(&mut self, id: NodeId, icon: IconId)` Shows another icon in an icon node.
- `.set_text_color(&mut self, id: NodeId, color: Color)` Sets the text colour of a text node or the tint of an icon node.
- `.text(&self, id: NodeId) -> Option<&str>` The text of a text node, or None for any other node or a stale id.
- `.paint(&self, id: NodeId) -> Option<&Paint>` The node's base paint, not the hover, focus or pressed paint it may show.
- `.style(&self, id: NodeId) -> Option<&Style>` The node's layout style.
- `.set_on_click(&mut self, id: NodeId, handler: Handler)` Replaces the click handler of the node.
- `.set_on_scroll(&mut self, id: NodeId, handler: Handler)` Replaces the scroll handler of the node, as `El::on_scroll`.
- `.trim_memory(&mut self, how: Trim)` Gives memory back that the page does not need while it stands still.
- `.changes_view(&mut self, f: impl FnOnce(&mut Ui)) -> bool` Runs `f`, and returns whether that changed the state of a `View`.
- `.minimize_window(&mut self)` Minimizes the window.
- `.toggle_maximize_window(&mut self)` Maximizes the window, or gives it its size back when it is maximized.
- `.bring_window_to_front(&mut self)` Shows the window before all others, also when it is minimized, and gives it the keyboard.
- `.close_window(&mut self)` Closes the window, as the system's close button does: `crate::App::closing` runs first.
- `.window_maximized(&self) -> bool` Whether the window is maximized.
- `.window_buttons(&self) -> Option<Rect>` Where the system shows its own window buttons over the page, which leaves that place free: see `crate::WindowOptions::window_buttons`.
- `.set_zoom(&mut self, zoom: f32)` Draws the whole page `zoom` times as large, on top of the display's scale: 1 is the normal size.
- `.zoom(&self) -> f32` The zoom the app asked for with `Ui::set_zoom`.
- `.take_window_commands(&mut self) -> Vec<WindowCommand>` What the page asked of the window since the last call, in order.
- `.is_drawn_in_software(&self) -> bool` Whether a software rasterizer draws the window, on the processor: the app asked for it with `ORGANZA_SOFTWARE=1`, or the system has no usable GPU.
- `.set_drawn_in_software(&mut self, software: bool)` Tells the page whether a software rasterizer draws its window.
- `.set_window_maximized(&mut self, maximized: bool)` Tells the page whether its window is maximized.
- `.set_window_buttons(&mut self, buttons: Option<Rect>)` Tells the page where the system's window buttons are over it, without the zoom.
- `.set_window(&mut self, size: Size, scale: f32)` Tells the page the size of its window and the device pixels per pixel of `size`, both without the zoom, and applies the zoom asked for.
- `.window_to_page(&self, p: Point) -> Point` The place on the page of the point `p` of the window, which is given without the zoom.
- `.page_to_window(&self, r: Rect) -> Rect` Where the rectangle `r` of the page is in the window, without the zoom.
- `.is_maximize_button_at(&self, pos: Point) -> bool` Whether the point `pos` of the page is on the button that maximizes the window: see `El::window_maximize_button`.
- `.moves_window(&self, pos: Point) -> bool` Whether a press at `pos` moves the window: the nearest node there that takes a press is one with `El::window_drag`.
- `.open_window(&mut self, options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> WindowId` Opens another window, with a page and an `App` of its own, once this event or frame is over.
- `.window_id(&self) -> WindowId` Names the window that this page is in.
- `.in_window(&mut self, window: WindowId, f: impl FnOnce(&mut Ui))` Runs `f` on the page of another window, once this event or frame is over, and draws what it changed.
- `.set_window_id(&mut self, id: WindowId)` Gives the page the name that its window was opened with.
- `.take_new_windows(&mut self) -> Vec<NewWindow>` The windows that the page asked for since the last call, in order.
- `.take_window_tasks(&mut self) -> Vec<(WindowId, PageTask)>` What is to be done on other pages since the last call, in order.

### menu::Menu

A menu: a title and its items, in order. Has `Default`.

- `.title: String` The title shown in the menu bar.
- `.items: Vec<MenuItem>` The items and separators, in order.
- `Menu::new(title: impl Into<String>) -> Menu` An empty menu with `title`.
- `.item(item: MenuItem) -> Menu` Adds `item` at the end.
- `.separator() -> Menu` Adds a separator line at the end.
- `.submenu(menu: Menu) -> Menu` Adds an item at the end that opens `menu` beside it, titled as that is.

### menu::MenuItem

One entry of a menu: an item that runs a handler, one that opens another menu, or a separator.

- `MenuItem::new(title: impl Into<String>, action: impl Fn(&mut Ui)) -> MenuItem` An item titled `title` that runs `action` when chosen.
- `MenuItem::submenu(menu: Menu) -> MenuItem` An item that opens `menu` beside it, titled as that is.
- `.shortcut(key: Key) -> MenuItem` The key that runs the item.
- `.enabled_when(enabled: impl Fn(&Ui) -> bool) -> MenuItem` Decides whether the item is enabled, each time its menu is shown or its shortcut is pressed.
- `.checked_when(checked: impl Fn(&Ui) -> bool) -> MenuItem` Gives the item a check mark while `checked` says so: for what is on or off, or for the chosen one of several.
- `.danger() -> MenuItem` Marks an item that takes something away, such as Delete.
- `.title(&self) -> &str` The title the item shows.
- `.key(&self) -> Option<&Key>` The key that runs the item, if it has one.
- `.is_separator(&self) -> bool` Whether the entry is a separator line rather than an item.
- `.menu(&self) -> Option<&Menu>` The menu that the item opens, if it is one made with `MenuItem::submenu`.
- `.is_checked(&self, ui: &Ui) -> Option<bool>` Whether the item has its check mark now.
- `.is_danger(&self) -> bool` Whether the item takes something away.
- `.is_enabled(&self, ui: &Ui) -> bool` Whether the item can run now.
- `.run(&self, ui: &mut Ui)` Runs the item's handler once with `ui`.

### style::Rect

Four values, one for each side of a box. Has `Default`.

- `.left: T` The value of the left side.
- `.right: T` The value of the right side.
- `.top: T` The value of the top side.
- `.bottom: T` The value of the bottom side.
- `Rect::all(v: T) -> Self` The same value on all four sides.
- `.map<R>(f: impl Fn(T) -> R) -> Rect<R>` The four sides with `f` applied to each.

### style::Size

A width and a height. Has `Default`.

- `.width: T` The value of the horizontal axis.
- `.height: T` The value of the vertical axis.
- `Size::all(v: T) -> Self` The same value on both axes.
- `.map<R>(f: impl Fn(T) -> R) -> Size<R>` Both values with `f` applied to each.

### style::Point

A value for the horizontal axis and one for the vertical axis. Has `Default`.

- `.x: T` The value of the horizontal axis.
- `.y: T` The value of the vertical axis.

### style::LengthPercentage

A length in logical pixels or a share of the containing block's size, where 1 is all of it.

- `LengthPercentage::Length(f32)` Logical pixels.
- `LengthPercentage::Percent(f32)` A share of the containing block, where 1 is all of it.
- `LengthPercentage::ZERO: Self` No length.

### style::LengthPercentageAuto

A `LengthPercentage`, or `Auto`.

- `LengthPercentageAuto::Length(f32)` Logical pixels.
- `LengthPercentageAuto::Percent(f32)` A share of the containing block, where 1 is all of it.
- `LengthPercentageAuto::Auto` Left to the layout.
- `LengthPercentageAuto::ZERO: Self` No length.
- `.is_auto() -> bool` Whether the value is `Auto`.

### style::Dimension

The width or the height of a box, or its size along a flex container before it grows or shrinks.

- `Dimension::Length(f32)` Logical pixels.
- `Dimension::Percent(f32)` A share of the containing block, where 1 is all of it.
- `Dimension::Auto` Left to the layout.
- `Dimension::MinContent` As small as the content gets without overflowing.
- `Dimension::MaxContent` As big as the content gets without wrapping.
- `Dimension::FitContent` The free space, but not less than `MinContent` and not more than `MaxContent`.
- `Dimension::FitContentPx(f32)` As `FitContent`, with this many logical pixels in place of the free space.
- `Dimension::FitContentPercent(f32)` As `FitContent`, with this share of the containing block in place of the free space.
- `Dimension::Stretch` All of the free space.
- `Dimension::Content` The size of the content, whatever the width or height says.
- `Dimension::ZERO: Self` No length.
- `.is_auto() -> bool` Whether the value is `Auto`.

### style::Display

How a node lays its children out. One of `Block`, `FlowRoot`, `Flex`, `None`.

### style::Position

What places a node, and whether it takes space among its siblings. One of `Static`, `Relative`, `Absolute`, `Fixed`, `Sticky`.

### style::BoxSizing

What `size`, `min_size` and `max_size` measure. One of `BorderBox`, `ContentBox`.

### style::Overflow

What a box does with content larger than it, on one axis. One of `Visible`, `Clip`, `Hidden`, `Scroll`.

### style::Contain

What a box keeps from the layout around it. Has `Default`.

- `Contain::NONE: Self` Nothing is kept in.
- `Contain::LAYOUT: Self` The box gives its parent no baseline and no scrollable overflow.
- `Contain::PAINT: Self` The box gives its parent no scrollable overflow.
- `Contain::CONTENT: Self` `LAYOUT` and `PAINT` together.

### style::Direction

The side a line starts on. One of `Ltr`, `Rtl`.

### style::TextAlign

How the children of a block that have a width of their own are placed across it. One of `Auto`, `LegacyLeft`, `LegacyRight`, `LegacyCenter`.

### style::FlexDirection

The way a flex container runs. One of `Row`, `Column`, `RowReverse`, `ColumnReverse`.

### style::FlexWrap

Whether a flex container starts a new line when one is full. One of `NoWrap`, `Wrap`, `WrapReverse`.

### style::AlignItemsKeyword

The place an `AlignItems` names. One of `Normal`, `Start`, `End`, `FlexStart`, `FlexEnd`, `SelfStart`, `SelfEnd`, `Center`, `Baseline`, `Stretch`.

### style::AlignContentKeyword

The place an `AlignContent` names. One of `Normal`, `Start`, `End`, `FlexStart`, `FlexEnd`, `Center`, `Stretch`, `SpaceBetween`, `SpaceEvenly`, `SpaceAround`.

### style::AlignmentSafety

What happens when an aligned box is larger than its space. One of `Default`, `Unsafe`, `Safe`.

### style::AlignItems

Where one box goes in the space it has. Has `Default`.

- `.keyword: AlignItemsKeyword` The place.
- `.safety: AlignmentSafety` What happens when the box is larger than the space.
- `AlignItems::NORMAL: Self` `AlignItemsKeyword::Normal`, with the safety `AlignmentSafety::Default`.
- `AlignItems::START: Self` `AlignItemsKeyword::Start`, with the safety `AlignmentSafety::Default`.
- `AlignItems::END: Self` `AlignItemsKeyword::End`, with the safety `AlignmentSafety::Default`.
- `AlignItems::FLEX_START: Self` `AlignItemsKeyword::FlexStart`, with the safety `AlignmentSafety::Default`.
- `AlignItems::FLEX_END: Self` `AlignItemsKeyword::FlexEnd`, with the safety `AlignmentSafety::Default`.
- `AlignItems::SELF_START: Self` `AlignItemsKeyword::SelfStart`, with the safety `AlignmentSafety::Default`.
- `AlignItems::SELF_END: Self` `AlignItemsKeyword::SelfEnd`, with the safety `AlignmentSafety::Default`.
- `AlignItems::CENTER: Self` `AlignItemsKeyword::Center`, with the safety `AlignmentSafety::Default`.
- `AlignItems::BASELINE: Self` `AlignItemsKeyword::Baseline`, with the safety `AlignmentSafety::Default`.
- `AlignItems::STRETCH: Self` `AlignItemsKeyword::Stretch`, with the safety `AlignmentSafety::Default`.
- `AlignItems::SAFE_START: Self` `AlignItemsKeyword::Start`, with the safety `AlignmentSafety::Safe`.
- `AlignItems::SAFE_END: Self` `AlignItemsKeyword::End`, with the safety `AlignmentSafety::Safe`.
- `AlignItems::SAFE_FLEX_START: Self` `AlignItemsKeyword::FlexStart`, with the safety `AlignmentSafety::Safe`.
- `AlignItems::SAFE_FLEX_END: Self` `AlignItemsKeyword::FlexEnd`, with the safety `AlignmentSafety::Safe`.
- `AlignItems::SAFE_SELF_START: Self` `AlignItemsKeyword::SelfStart`, with the safety `AlignmentSafety::Safe`.
- `AlignItems::SAFE_SELF_END: Self` `AlignItemsKeyword::SelfEnd`, with the safety `AlignmentSafety::Safe`.
- `AlignItems::SAFE_CENTER: Self` `AlignItemsKeyword::Center`, with the safety `AlignmentSafety::Safe`.
- `.with_safety(safety: AlignmentSafety)` The same place with another safety.

### style::AlignContent

Where a group of boxes goes in the space it has, and the space between them. Has `Default`.

- `.keyword: AlignContentKeyword` The place.
- `.safety: AlignmentSafety` What happens when the boxes are larger than the space.
- `AlignContent::NORMAL: Self` `AlignContentKeyword::Normal`, with the safety `AlignmentSafety::Default`.
- `AlignContent::START: Self` `AlignContentKeyword::Start`, with the safety `AlignmentSafety::Default`.
- `AlignContent::END: Self` `AlignContentKeyword::End`, with the safety `AlignmentSafety::Default`.
- `AlignContent::FLEX_START: Self` `AlignContentKeyword::FlexStart`, with the safety `AlignmentSafety::Default`.
- `AlignContent::FLEX_END: Self` `AlignContentKeyword::FlexEnd`, with the safety `AlignmentSafety::Default`.
- `AlignContent::CENTER: Self` `AlignContentKeyword::Center`, with the safety `AlignmentSafety::Default`.
- `AlignContent::STRETCH: Self` `AlignContentKeyword::Stretch`, with the safety `AlignmentSafety::Default`.
- `AlignContent::SPACE_BETWEEN: Self` `AlignContentKeyword::SpaceBetween`, with the safety `AlignmentSafety::Default`.
- `AlignContent::SPACE_EVENLY: Self` `AlignContentKeyword::SpaceEvenly`, with the safety `AlignmentSafety::Default`.
- `AlignContent::SPACE_AROUND: Self` `AlignContentKeyword::SpaceAround`, with the safety `AlignmentSafety::Default`.
- `AlignContent::SAFE_START: Self` `AlignContentKeyword::Start`, with the safety `AlignmentSafety::Safe`.
- `AlignContent::SAFE_END: Self` `AlignContentKeyword::End`, with the safety `AlignmentSafety::Safe`.
- `AlignContent::SAFE_FLEX_START: Self` `AlignContentKeyword::FlexStart`, with the safety `AlignmentSafety::Safe`.
- `AlignContent::SAFE_FLEX_END: Self` `AlignContentKeyword::FlexEnd`, with the safety `AlignmentSafety::Safe`.
- `AlignContent::SAFE_CENTER: Self` `AlignContentKeyword::Center`, with the safety `AlignmentSafety::Safe`.
- `.with_safety(safety: AlignmentSafety)` The same place with another safety.

### style::Style

Everything that sizes and places a node and its children. Has `Default`.

- `.display: Display` How the children are laid out.
- `.item_is_table: bool` Whether the node is a table, which a block does not stretch.
- `.item_is_replaced: bool` Whether the node shows content with a size of its own, such as an image.
- `.item_is_compressible_replaced: bool` Whether a least size from the content gives way to a percent in `size` or `max_size`, as for an image.
- `.box_sizing: BoxSizing` What the sizes measure.
- `.direction: Direction` The side a line starts on.
- `.overflow: Point<Overflow>` What happens to content larger than the box, on each axis.
- `.scrollbar_width: f32` The room a scroll bar takes on an axis that scrolls, in logical pixels.
- `.contain: Contain` What the box keeps from the layout around it.
- `.position: Position` What places the node.
- `.inset: Rect<LengthPercentageAuto>` How far each side of the node is from the same side of the box it is placed in.
- `.size: Size<Dimension>` The width and the height.
- `.min_size: Size<LengthPercentageAuto>` The least width and height.
- `.max_size: Size<LengthPercentageAuto>` The greatest width and height.
- `.aspect_ratio: Option<f32>` The width divided by the height, for a side that is not set.
- `.margin: Rect<LengthPercentageAuto>` The space outside the border.
- `.padding: Rect<LengthPercentage>` The space between the border and the content.
- `.border: Rect<LengthPercentage>` The width of the border.
- `.align_items: AlignItems` Where the children go across a flex container, or down the cells of a grid.
- `.align_self: Option<AlignItems>` Where this node goes, in place of the parent's `align_items`.
- `.justify_items: AlignItems` Where the children go along the cells of a grid.
- `.justify_self: Option<AlignItems>` Where this node goes, in place of the parent's `justify_items`.
- `.align_content: AlignContent` Where the lines of a flex container, the rows of a grid or the children of a block go down the node.
- `.justify_content: AlignContent` Where the items of a flex container or the columns of a grid go along it.
- `.gap: Size<LengthPercentage>` The space between the children of a flex container or a grid.
- `.text_align: TextAlign` Where the children of a block go across it.
- `.flex_direction: FlexDirection` The way a flex container runs.
- `.flex_wrap: FlexWrap` Whether a flex container has more than one line.
- `.flex_basis: Dimension` The size along the flex container before the node grows or shrinks.
- `.flex_grow: f32` The share of the free space the node takes.
- `.flex_shrink: f32` The share of the missing space the node gives up.
- `Style::DEFAULT: Self` The style a node starts from: a flex row with no size, margin, padding or border.

### text::FontId

A resolved font face, handed out by the `TextBackend`. Has `Default`.

### text::FontSpec

A font to shape with: a family, a weight, italic, tabular figures and ligatures. Has `Default`.

- `.family: Option<Rc<str>>` `None` is the platform's UI font.
- `.weight: u16` The weight on the CSS scale: 400 is regular, 700 bold.
- `.italic: bool` Whether the italic face is used.
- `.tabular: bool` Tabular figures (`tnum`): every digit has the same advance.
- `.ligatures: bool` The common ligatures (`liga` and `clig`), on unless the text has letter spacing.

### text::FontMetrics

Distances from the baseline of a font, in logical pixels. Has `Default`.

- `.ascent: f32` How far the font reaches above the baseline, in logical pixels.
- `.descent: f32` How far the font reaches below the baseline, in logical pixels.

### text::ShapedGlyph

One glyph of a shaped run.

- `.id: u16` The glyph's id in its font.
- `.x: f32` The glyph's x in logical pixels, from the start of the run.
- `.y: f32` How far above the baseline the glyph's origin is.
- `.cluster: u32` Byte offset of the cluster in the source text.
- `.font: FontId` The face that has the glyph: the run's own, or a fallback.

### text::ShapedRun

A run of text shaped into glyphs, with its width and font metrics. Has `Default`.

- `.glyphs: Vec<ShapedGlyph>` The glyphs, in order.
- `.width: f32` The advance of the whole run, in logical pixels.
- `.metrics: FontMetrics` The font metrics of the run's font.

### text::GlyphKey

A glyph raster request: the font size in logical pixels, the device pixels per logical pixel, and a quarter-pixel x phase in device pixels.

- `.font: FontId` The font of the glyph.
- `.glyph: u16` The glyph's id in its font.
- `.size_bits: u32` The font size, as the bits of an `f32`.
- `.scale_bits: u32` The device pixels per logical pixel, as the bits of an `f32`.
- `.subpixel: u8` The horizontal phase of the glyph, from 0 to `SUBPIXEL_VARIANTS - 1`.

### text::AtlasGlyph

Where a rasterised glyph lives in the atlas, in device pixels. Has `Default`.

- `.atlas: [u16; 4]` The place in the atlas: x, y, width and height, in device pixels.
- `.left: i16` The offset of the glyph's left edge from its origin, in device pixels.
- `.top: i16` How far the glyph's top edge is above the baseline, in device pixels.
- `.colored: bool` An emoji: its own colours, drawn from the colour atlas.

### trait text::TextBackend

The platform text system: shaping and glyph rasterisation.

- `fn font(&mut self, spec: &FontSpec) -> FontId` The face for `spec`.
- `fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun` Shapes `text` at `size` logical pixels into a run of glyphs.
- `fn shape_into(&mut self, font: FontId, size: f32, text: &str, out: &mut ShapedRun) { … }` Shapes `text` into `out`, in place of the run it held.
- `fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph>` Rasterises the glyph into the atlas on first use.
- `fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]>` Puts a coverage mask (one byte per pixel, row by row from the top) into the atlas.
- `fn out_of_room(&mut self) -> bool { … }` Whether a glyph or a mask found no room in the atlas since the last call.
- `fn start_over(&mut self) { … }` Empties every atlas that found no room since it last started over.
- `fn release(&mut self) { … }` Gives back every atlas and what else can be made again.

### text::LineHeight

The height of a line of text.

- `LineHeight::Relative(f32)` A multiple of the font size, such as 1.5.
- `LineHeight::Px(f32)` A height in logical pixels.

### text::TextAlign

Where each line of a text sits in its box, from the box's left edge. One of `Left`, `Center`, `Right`.

### text::TextStyle

How text is set: its font, size, line height, colour, alignment, decorations and wrapping. Has `Default`.

- `.font: FontSpec` The font.
- `.size: f32` The font size, in logical pixels.
- `.line_height: LineHeight` The height of a line.
- `.letter_spacing: f32` The space added after each character, in logical pixels.
- `.color: Color` The colour of the text.
- `.wrap: bool` Whether the text wraps at the width of its box.
- `.max_lines: u32` The most lines the text takes.
- `.ellipsis: Ellipsis` Where the "…" of a text on one line stands.
- `.align: TextAlign` Where each line sits in the box.
- `.underline: bool` Whether each line has a rule under it.
- `.line_through: bool` Whether each line has a rule through its middle.
- `.line_height_px(&self) -> f32` The height of a line in logical pixels.

### text::Ellipsis

Where the "…" of a text that does not fit stands. One of `End`, `Middle`, `Start`.

### text::LineSpan

A line of a wrapped run: glyphs `start..end`, shifted left by `x0`.

- `.start: u32` The index of the first glyph of the line.
- `.end: u32` The index one past the line's last glyph.
- `.x0: f32` How far the line is shifted left, in logical pixels, so that it starts at 0.
- `.width: f32` The width of the line, in logical pixels.

### text::FakeText

A headless backend for tests: every glyph is `size * 0.5` wide, spaces too. Has `Default`.

- `.shaped: usize` How many runs were shaped.

### Access

What the app says about a node. Has `Default`.

- `.role: Option<Role>` The role.
- `.label: Option<String>` The name a screen reader says.
- `.value: AccessValue` The value.
- `.help: Option<String>` A longer text about the node, such as a tooltip.
- `.hidden: bool` Whether the node, and all it holds, is left out of the tree.
- `.disabled: bool` Whether the node is shown but cannot be used now.
- `.selected: bool` Whether the node is one of those chosen in its list.
- `.index: Option<usize>` The place of the node among all items of its list, from 0, when only some of them are nodes.
- `.expanded: Option<bool>` Whether what the node opens and closes on the page is open, such as the section under a title.

### AccessValue

The value of a node: what it holds or how far it is set.

- `AccessValue::None` No value.
- `AccessValue::Toggled(bool)` Whether a checkbox, a switch or a menu item is on, or a tab or a radio button is the chosen one.
- `AccessValue::Number { now: f32, min: f32, max: f32 }` A number, with the least and the most it can be.
- `AccessValue::Text(String)` Text, such as the text of an input or the chosen option.

### Role

What a node is, to a screen reader. One of `Group`, `Button`, `CheckBox`, `Switch`, `Slider`, `PopUpButton`, `Menu`, `MenuItem`, `Dialog`, `List`, `ListItem`, `Image`, `Text`, `Heading`, `Link`, `TextField`, `TextArea`, `TabList`, `Tab`, `RadioGroup`, `RadioButton`, `Progress`, `Status`, `PasswordField`.

### Anchor

Ties an overlay to a node: it sits under the node, or beside it with `AnchorAlign::Beside`, and follows it.

- `.node: NodeId` The node the overlay follows.
- `.gap: f32` The space between the anchor and the overlay, in logical pixels.
- `.align: AnchorAlign` Where the overlay sits across the anchor.
- `.match_width: bool` Whether the overlay is at least as wide as the anchor.

### AnchorAlign

Where an anchored overlay sits across its anchor. One of `Start`, `Center`, `End`, `Beside`.

### trait App

The application: state and callbacks around the `Ui`.

- `fn frame(&mut self, _ui: &mut Ui, _info: &FrameInfo) { … }` Runs at the start of every display refresh while frames are wanted.
- `fn key(&mut self, _ui: &mut Ui, _key: &Key) -> bool { … }` Runs for a key press that `Ui::key` did not use.
- `fn may_close(&mut self, _ui: &mut Ui) -> bool { … }` Asks whether the window may close: its close button, a key or a menu item for it, `Ui::close_window`, or Quit.
- `fn closing(&mut self, _ui: &mut Ui) { … }` Runs once before the process ends: on Quit, or when the window closes.

### FrameInfo

The frame that is being run.

- `.frame: u64` The number of the frame, from 1.
- `.time: Instant` The time the frame is for.

### WindowIcon

The icon of a window: RGBA pixels, 8 bits a channel, rows from the top.

- `WindowIcon::new(width: u32, height: u32, rgba: Vec<u8>) -> Option<WindowIcon>` An icon from its size and pixels.
- `.size(&self) -> (u32, u32)` The width and height in pixels.
- `.rgba(&self) -> &[u8]` The pixels.

### WindowOptions

How a window is made. Has `Default`.

- `.title: String` The title of the window.
- `.width: f64` The width of the window, in points.
- `.height: f64` The height of the window, in points.
- `.clear: Color` The colour the frame is cleared to before it is drawn.
- `.max_fps: Option<f32>` Caps the frame rate below the display's, e.g. 60 on a 120 Hz display.
- `.activate: bool` Whether the window takes the keyboard and brings the app forward.
- `.menus: Vec<Menu>` The app's own menus, shown between Edit and Window on macOS.
- `.decorations: bool` Whether the system draws its title bar and borders around the page.
- `.window_buttons: Option<(f64, f64)>` Keeps the system's close, minimize and zoom buttons over the page of a window without `decorations`, with the upper left corner of the first one here, in points from that of the window.
- `.min_size: Option<(f64, f64)>` The least width and height the user can give the window, in points.
- `.icon: Option<WindowIcon>` The icon of the window in its title bar and the taskbar, on Windows and X11.
- `.maximized: bool` Whether the window opens maximized.
- `.fit_screen: bool` Opens the window maximized when the main screen has no room for `width` and `height` with 40 points to spare, so its right and lower edges are never off the screen.
- `.fonts: Vec<Cow<'static, [u8]>>` Font files the app ships, each the bytes of a font: `include_bytes!("a.ttf").into()`.

### Canvas

What a `Painter` draws on.

- `.size: Size` The node's border box size.
- `.rect(&mut self, r: Rect, color: Color)` Fills the rectangle `r`, in logical pixels from the node's top-left corner.
- `.rounded_rect(&mut self, r: Rect, radii: Corners, color: Color)` Fills the rectangle `r` with its corners rounded by `radii`, each by at most half of its shorter side.
- `.outline(&mut self, r: Rect, radii: Corners, width: f32, color: Color)` The outline of the rectangle `r`, `width` wide and inside of its edge, with corners as those of `Canvas::rounded_rect`.
- `.glow(&mut self, centre: Point, radius: f32, color: Color, within: Rect, radii: Corners)` A soft light: `color` at `centre`, which fades out to nothing at `radius`.
- `.line(&mut self, a: Point, b: Point, width: f32, color: Color)` A straight stroke with round ends.
- `.polyline(&mut self, points: &[Point], width: f32, color: Color)` Strokes through the points, one round-ended segment between each pair.
- `.dashed_line(&mut self, a: Point, b: Point, width: f32, dash: f32, gap: f32, color: Color)` Dashes `dash` long with `gap` between them, from `a` towards `b`.
- `.quad(&mut self, corners: [Point; 4], color: Color)` A convex quadrilateral, corners in either winding.
- `.triangle(&mut self, a: Point, b: Point, c: Point, color: Color)` Fills the triangle with corners `a`, `b` and `c`, in either winding.
- `.area(&mut self, points: &[Point], base: f32, color: Color)` Fills between a polyline, left to right, and the line `y = base`.
- `.arc(&mut self, center: Point, radius: f32, start: f32, sweep: f32, width: f32, color: Color)` A stroke along a circle: `start` and `sweep` in radians, clockwise from 12 o'clock.

### Color

A colour in sRGB space with straight alpha, each channel in 0..=1. Has `Default`.

- `.r: f32` The red channel, from 0 to 1.
- `.g: f32` The green channel, from 0 to 1.
- `.b: f32` The blue channel, from 0 to 1.
- `.a: f32` The alpha: 0 is transparent, 1 is opaque.
- `Color::TRANSPARENT: Color` Fully transparent black.
- `Color::BLACK: Color` Opaque black.
- `Color::WHITE: Color` Opaque white.
- `.opacity(factor: f32) -> Color` The colour with its alpha multiplied by `factor`.
- `.is_visible(&self) -> bool` Whether the colour can be seen at all: its alpha is above 0.
- `.lerp(to: Color, t: f32) -> Color` The colour a fraction `t` of the way to `to`.
- `.pack_premul() -> u32` Packs to RGBA8 with premultiplied alpha, the layout the shader reads.

### NoColor

Words that are no code of a colour.

### DropEvent

Where a value or files were let go: the window point and the point in the node's border box, as `crate::DragEvent` gives them.

- `.pos: Point` The pointer in window coordinates, in logical pixels.
- `.local: Point` The pointer in the node's border box, in logical pixels.

### Files

Files from the system. Has `Default`.

### trait Clipboard

The clipboard an input copies from and pastes to, and that an app puts files and pictures on.

- `fn read(&mut self) -> Option<String>` The clipboard's text, or None when it holds none.
- `fn write(&mut self, text: &str)` Replaces what the clipboard holds with `text`.
- `fn read_files(&mut self) -> Vec<PathBuf> { … }` The files the clipboard holds.
- `fn write_files(&mut self, _files: &[PathBuf]) { … }` Replaces what the clipboard holds with `files`.
- `fn read_picture(&mut self) -> Option<Vec<u8>> { … }` The picture the clipboard holds, as the bytes of a file.
- `fn write_picture(&mut self, _png: &[u8]) { … }` Replaces what the clipboard holds with a picture, the bytes of a PNG file.

### EditCommand

A change to the focused input.

- `EditCommand::Insert(String)` Replaces the selection or the marked text.
- `EditCommand::Enter` Enter: inserts a newline in a multi-line input.
- `EditCommand::LineBreak` Shift-Enter, and Option-Enter on macOS: inserts a newline in every multi-line input.
- `EditCommand::Move(Motion, bool)` Moves the caret.
- `EditCommand::Delete(Motion)` Deletes the selection, or the text from the caret to the motion's target.
- `EditCommand::SelectAll` Selects all the text.
- `EditCommand::Copy` Copies the selection to the clipboard.
- `EditCommand::Cut` Copies the selection to the clipboard, then deletes it.
- `EditCommand::Paste` Replaces the selection with the clipboard's text.
- `EditCommand::Mark { text: String, selected: Range<usize> }` Replaces the marked text, or the selection, with composing text.
- `EditCommand::Unmark` Ends the composition: the marked text stays.
- `EditCommand::Undo` Takes the last change of the text back.
- `EditCommand::Redo` Makes the last undone change again.

### MemoryClipboard

A clipboard kept in memory. Has `Default`.

### Motion

Where the caret moves to. One of `Left`, `Right`, `WordLeft`, `WordRight`, `Up`, `Down`, `LineStart`, `LineEnd`, `Start`, `End`, `ParagraphStart`, `ParagraphEnd`.

### FileDialog

A dialog of the system that chooses files.

- `.kind: FileDialogKind` What it chooses.
- `.title: Option<String>` The title.
- `.button: Option<String>` The word on the button that chooses.
- `.folder: Option<PathBuf>` The folder it starts in.
- `.name: String` The name a file to write starts with.
- `.filters: Vec<FileFilter>` The types of files that the user can choose between.
- `FileDialog::open() -> FileDialog` Chooses a file to read.
- `FileDialog::open_many() -> FileDialog` Chooses one or more files to read.
- `FileDialog::folder() -> FileDialog` Chooses a folder.
- `FileDialog::save(name: impl Into<String>) -> FileDialog` Chooses where to write a file, which is called `name` until the user calls it something else.
- `.title(title: impl Into<String>) -> FileDialog` Sets the title.
- `.button(word: impl Into<String>) -> FileDialog` Sets the word on the button that chooses, such as "Move".
- `.start_in(folder: impl Into<PathBuf>) -> FileDialog` Starts in `folder`.
- `.filter(name: impl Into<String>, extensions: &[&str]) -> FileDialog` Adds a type of files: its name for the user, and the extensions of its files, with or without the dot.

### FileDialogId

The number of a dialog that the page asked for.

### FileDialogKind

What a `FileDialog` chooses. One of `Open`, `OpenMany`, `Folder`, `Save`.

### FileFilter

A type of files in a `FileDialog`: its name, and the extensions of its files without the dot.

- `.name: String` The name the user reads.
- `.extensions: Vec<String>` The extensions, without the dot and in the case they were given.

### Key

A key press, as the focused node sees it. Has `Default`.

- `.name: String` The key's name, as listed on `Key`, or the character it types.
- `.shift: bool` Whether Shift is held.
- `.control: bool` Whether Control is held.
- `.option: bool` Whether Option (Alt) is held.
- `.command: bool` Whether Command is held.
- `.modifiers(&self) -> KeyModifiers` The modifier keys held during the press.
- `.is_press_of(&self, other: &Key) -> bool` Whether `other` is the same press: the same modifiers and the same name, whatever the case of a letter.
- `.label(&self) -> String` The key as a menu shows it: `⇧⌘N` on macOS, and `Ctrl+Shift+N` elsewhere, where Control is the command key.

### Corners

The radii of the four corners, in logical pixels. Has `Default`.

- `.tl: f32` The top-left radius, in logical pixels.
- `.tr: f32` The top-right radius, in logical pixels.
- `.br: f32` The bottom-right radius, in logical pixels.
- `.bl: f32` The bottom-left radius, in logical pixels.
- `Corners::all(v: f32) -> Self` The same radius at all four corners.

### Edges

The widths of the four sides, in logical pixels. Has `Default`.

- `.top: f32` The width of the top side, in logical pixels.
- `.right: f32` The width of the right side, in logical pixels.
- `.bottom: f32` The width of the bottom side, in logical pixels.
- `.left: f32` The width of the left side, in logical pixels.
- `Edges::all(v: f32) -> Self` The same width on all four sides.
- `.is_uniform(&self) -> bool` Whether all four sides are equal.
- `.is_zero(&self) -> bool` Whether all four sides are 0.

### Point

A position in logical pixels: `x` runs to the right and `y` down. Has `Default`.

- `.x: f32` The horizontal position, in logical pixels.
- `.y: f32` The vertical position, in logical pixels, counted down from the top.

### Rect

An axis-aligned box: its top-left corner and its size, in logical pixels. Has `Default`.

- `.x: f32` The left edge, in logical pixels.
- `.y: f32` The top edge, in logical pixels.
- `.w: f32` The width, in logical pixels.
- `.h: f32` The height, in logical pixels.
- `Rect::new(x: f32, y: f32, w: f32, h: f32) -> Self` A box from its top-left corner and its size, in logical pixels.
- `.right(&self) -> f32` The x of the right edge: `x + w`.
- `.bottom(&self) -> f32` The y of the bottom edge: `y + h`.
- `.center(&self) -> Point` The centre of the box.
- `.contains(&self, p: Point) -> bool` Whether `p` is inside.
- `.offset(&self, dx: f32, dy: f32)` The same size, moved by `dx` and `dy` logical pixels.
- `.intersect(&self, other: &Rect) -> Rect` The overlap with `other`.
- `.union(&self, other: &Rect) -> Rect` The smallest box around this one and `other`.
- `.is_empty(&self) -> bool` Whether the width or the height is zero or less.
- `.inset(&self, e: Edges) -> Rect` The box shrunk by `e` on each side.

### Size

A width and a height in logical pixels. Has `Default`.

- `.w: f32` The width, in logical pixels.
- `.h: f32` The height, in logical pixels.

### Glass

The material of a glass node. One of `Panel`, `Window`.

### GlassPanel

Where a glass node is drawn.

- `.id: NodeId` The node.
- `.glass: Glass` Its material.
- `.rect: Rect` Its box in the window, in logical pixels.
- `.radius: Corners` Its corner radii, in logical pixels.

### Track

A column or a row of a grid.

- `Track::Px(f32)` A track of this many pixels.
- `Track::Fr(f32)` A share of the space left after the other tracks.
- `Track::Auto` As big as its content wants.

### Icon

A vector icon: outlines in a view box, drawn in one colour.

- `Icon::from_svg(svg: &str) -> Option<Icon>` Reads an SVG document.
- `.view_box(&self) -> Rect` The view box, in the icon's own units: its `viewBox`, or its width and height.
- `.shapes(&self) -> &[Shape]` The outlines, in the order they are drawn.
- `.fitted(&self, width: u32, height: u32) -> Rect` The part of a `width` by `height` pixel box that the view box fills, with its aspect kept and centred (SVG's `xMidYMid meet`).
- `.rasterize(&self, width: u32, height: u32) -> Vec<u8>` The icon's coverage in a `width` by `height` pixel box, one byte per pixel, row by row from the top.

### IconId

A handle to an icon added with `Ui::add_icon`.

### Shape

One outline of an icon.

- `.path: Path` The outline, in the icon's view box units.
- `.fill: Option<FillRule>` The fill rule, or None when the outline is not filled.
- `.stroke: Option<f32>` The stroke width, in view box units.

### Fit

How an image fills its box. One of `Fill`, `Contain`, `Cover`.

### Hole

A round hole in an `ImageFill`. Has `Default`.

- `.centre: Point` The middle of the hole, from the top left corner of the node's box inside its border, in logical pixels.
- `.radius: f32` Its radius, in logical pixels.

### Image

An image of `width` by `height` pixels.

- `.width: u32` The width in pixels.
- `.height: u32` The height in pixels.
- `.pixels: Arc<[u8]>` Premultiplied RGBA8, row by row from the top: `4 * width * height` bytes.
- `Image::new(width: u32, height: u32, pixels: impl Into<Arc<[u8]>>) -> Option<Image>` An image from its size and pixels.
- `.is_well_formed(&self) -> bool` Whether the sides are at most `MAX_IMAGE_SIDE` and `pixels` holds exactly `width * height` RGBA pixels.

### ImageFill

The image a node draws and how it fits the node's box.

- `.id: ImageId` The image to draw.
- `.fit: Fit` How the image fits the node's box.
- `.hole: Option<Hole>` A round hole in the image, which shows what is behind it.

### ImageId

A handle to an image added with `Ui::add_image`.

### Cursor

The pointer shape over a node. One of `Default`, `Pointer`, `Text`, `Crosshair`, `Grab`, `Grabbing`, `NotAllowed`, `ResizeX`, `ResizeY`, `VerticalText`, `ResizeUp`, `ResizeDown`, `ResizeLeft`, `ResizeRight`, `ResizeNwse`, `ResizeNesw`, `ResizeColumn`, `ResizeRow`, `Move`, `ContextMenu`, `Alias`, `Copy`, `ZoomIn`, `ZoomOut`, `Help`, `Progress`, `Wait`, `Hidden`.

- `Cursor::ALL: [Cursor; 28]` Every shape.

### DragEvent

A step of a drag, given to the node's `on_drag` handler.

- `.phase: DragPhase` Whether this is the start, a move or the end of the drag.
- `.pos: Point` The pointer in window coordinates, in logical pixels.
- `.local: Point` The pointer in the node's border box, in logical pixels.

### DragPhase

Where a drag is in its course: the press, each move, and the end. One of `Start`, `Move`, `End`.

### Event

A platform input event, in window coordinates in logical pixels.

- `Event::MouseMove { pos: Point }` The pointer moved to `pos`.
- `Event::MouseDown { pos: Point }` A press of the primary button at `pos`.
- `Event::ButtonDown { pos: Point, button: PointerButton }` A press of any button at `pos`.
- `Event::MouseUp { pos: Point }` A release of the primary button at `pos`.
- `Event::Scroll { pos: Point, delta: Point }` `delta` follows the content: positive x scrolls right, positive y scrolls down.
- `Event::MouseExit` The pointer left the window.

### KeyModifiers

The modifier keys held during an event: see `Ui::modifiers`. Has `Default`.

- `.shift: bool` Whether Shift is held.
- `.control: bool` Whether Control is held, on macOS.
- `.option: bool` Whether Option (Alt) is held.
- `.command: bool` Whether Command (Control on Windows and Linux) is held.

### PointerButton

A button of the pointer, named by its use and not by its place. One of `Primary`, `Secondary`, `Middle`, `Back`, `Forward`.

### PressEvent

A press of a pointer button, given to a node's `on_press` handler.

- `.button: PointerButton` The button that went down.
- `.count: u32` How many presses of this button in a row: 1, 2 for a double press, and 3 for a triple one and each after it.
- `.modifiers: KeyModifiers` The modifier keys held at the press.
- `.pos: Point` The pointer in window coordinates, in logical pixels.
- `.local: Point` The pointer in the node's border box, in logical pixels.

### KeyParseError

Why a text is not a key.

- `KeyParseError::Empty` The text is empty.
- `KeyParseError::Spaces` The text has white space.
- `KeyParseError::UnknownModifier(String)` A modifier other than `cmd`, `ctrl`, `alt` and `shift`.
- `KeyParseError::RepeatedModifier(String)` A modifier that is named twice.
- `KeyParseError::NoKey` The text names modifiers and no key.
- `KeyParseError::UnknownName(String)` A key that is neither one of `KEY_NAMES` nor one character.

### Keymap

Key sequences and the actions they run. Has `Default`.

- `Keymap::new() -> Keymap` An empty keymap.
- `.bind(keys: &str, action: impl Fn(&mut Ui)) -> Result<Keymap, KeyParseError>` Adds a binding: `keys` is one key or several separated by white space (a chord), each as `Key` parses.
- `.press(&self, ui: &mut Ui, key: &Key) -> bool` Gives `key` to the keymap.

### VirtualList

A list of `count` items of which only those near the viewport exist as nodes.

- `VirtualList::new(ui: &mut Ui, container: NodeId, count: usize, estimate: f32) -> Self` Takes over the children of `container`, which scrolls in y.
- `.with_overscan(px: f32)` Builds this many pixels of items past each edge of the viewport.
- `.container(&self) -> NodeId` The node that holds the items.
- `.items(&self) -> impl Iterator<Item = (usize, NodeId)> + '_` The items that exist, with their indices.
- `.item(&self, index: usize) -> Option<NodeId>` The node of the item at `index`, or None when that item is not built.
- `.update(&mut self, ui: &mut Ui, build: &mut dyn FnMut(&mut Ui, usize) -> El) -> bool` Builds the items that came into view and removes those that left it.
- `.set_count(&mut self, ui: &mut Ui, count: usize)` Changes the number of items.

### Menu

A menu: a title and its items, in order. Has `Default`.

- `.title: String` The title shown in the menu bar.
- `.items: Vec<MenuItem>` The items and separators, in order.
- `Menu::new(title: impl Into<String>) -> Menu` An empty menu with `title`.
- `.item(item: MenuItem) -> Menu` Adds `item` at the end.
- `.separator() -> Menu` Adds a separator line at the end.
- `.submenu(menu: Menu) -> Menu` Adds an item at the end that opens `menu` beside it, titled as that is.

### MenuItem

One entry of a menu: an item that runs a handler, one that opens another menu, or a separator.

- `MenuItem::new(title: impl Into<String>, action: impl Fn(&mut Ui)) -> MenuItem` An item titled `title` that runs `action` when chosen.
- `MenuItem::submenu(menu: Menu) -> MenuItem` An item that opens `menu` beside it, titled as that is.
- `.shortcut(key: Key) -> MenuItem` The key that runs the item.
- `.enabled_when(enabled: impl Fn(&Ui) -> bool) -> MenuItem` Decides whether the item is enabled, each time its menu is shown or its shortcut is pressed.
- `.checked_when(checked: impl Fn(&Ui) -> bool) -> MenuItem` Gives the item a check mark while `checked` says so: for what is on or off, or for the chosen one of several.
- `.danger() -> MenuItem` Marks an item that takes something away, such as Delete.
- `.title(&self) -> &str` The title the item shows.
- `.key(&self) -> Option<&Key>` The key that runs the item, if it has one.
- `.is_separator(&self) -> bool` Whether the entry is a separator line rather than an item.
- `.menu(&self) -> Option<&Menu>` The menu that the item opens, if it is one made with `MenuItem::submenu`.
- `.is_checked(&self, ui: &Ui) -> Option<bool>` Whether the item has its check mark now.
- `.is_danger(&self) -> bool` Whether the item takes something away.
- `.is_enabled(&self, ui: &Ui) -> bool` Whether the item can run now.
- `.run(&self, ui: &mut Ui)` Runs the item's handler once with `ui`.

### Notification

A message that the system shows outside of the window, and keeps in its list of them.

- `.title: String` What it is about, in a few words.
- `.text: String` The rest, in a line or two.
- `.tag: Option<String>` Names what it is about for the program.
- `Notification::new(title: impl Into<String>) -> Notification` A notification with this title and no text.
- `.text(text: impl Into<String>) -> Notification` Sets the text under the title.
- `.tag(tag: impl Into<String>) -> Notification` Takes the place of the last notification with this tag, if that is still there.

### NotificationId

The number of a notification that the page asked for.

### Overlay

How an overlay behaves. Has `Default`.

- `.modal: bool` A modal overlay takes the pointer and the keyboard.
- `.on_dismiss: Option<Handler>` Called when a press lands outside the overlay.
- `.owner: Option<NodeId>` The node the overlay belongs to.
- `.anchor: Option<Anchor>` Ties the overlay to a node: it sits under the node and follows it.

### Path

A path: subpaths made of segments. Has `Default`.

- `.segments: Vec<Segment>` The segments, in order, in path units.
- `Path::parse(d: &str) -> Option<Path>` Reads SVG path data.

### Segment

One step of a path, in absolute coordinates.

- `Segment::Move(Point)` Starts a subpath at the point.
- `Segment::Line(Point)` A straight edge to the point.
- `Segment::Cubic(Point, Point, Point)` A cubic curve to the last point, with the first two as its control points.
- `Segment::Close` Closes the subpath with a straight edge back to its start.

### Pose

How a node and all in it are turned out of the page, about the centre of its box. Has `Default`.

- `.turn_x: f32` The turn about the level axis, in degrees: above 0 the top edge goes away from the eye, as `rotateX` of CSS.
- `.turn_y: f32` The turn about the upright axis, in degrees: above 0 the right edge goes away from the eye, as `rotateY` of CSS.
- `.z: f32` How far the node is moved towards the eye, in logical pixels.
- `.eye: f32` How far the eye is from the page, in logical pixels, as `perspective` of CSS: a near eye sees a turned card change its shape more.
- `Pose::FLAT: Pose` In the page and not turned, for an eye 1000 logical pixels away.
- `.is_flat(&self) -> bool` Whether the node lies in the page, so that it is drawn as if it had no pose.

### Warp

A map from one plane onto another as an eye sees it.

- `.x: [f32; 3]` What one step along the x axis adds.
- `.y: [f32; 3]` What one step along the y axis adds.
- `.at: [f32; 3]` Where the origin lands.
- `.map(&self, p: Point) -> Option<Point>` Where `p` lands, and none when it is beside the eye or behind it.
- `.around(&self, r: Rect) -> Option<Rect>` The upright box around where `r` lands, and none when some of it is behind the eye.
- `.unmap(&self, p: Point) -> Option<Point>` The point that lands on `p`.

### FillRule

How a fill decides which parts of a path are inside it. One of `NonZero`, `EvenOdd`.

### Span

A string with its own styles, for `rich_text` and `crate::Ui::set_rich_text`. Has `Default`.

- `.font_weight(weight: u16) -> Span` Sets the weight of the span's font on the CSS scale: 700 is bold.
- `.italic() -> Span` Uses the italic face of the font.
- `.font_family(family: &str) -> Span` Uses the font family with this name.
- `.tabular_numbers() -> Span` Uses tabular figures: every digit has the same advance.
- `.text_color(c: Color) -> Span` Sets the colour of the span's glyphs.
- `.bg(c: Color) -> Span` Fills the span's glyphs with a background, one rectangle for each line.
- `.underline() -> Span` Puts a rule under the span, in its colour.
- `.line_through() -> Span` Puts a rule through the span, in its colour.
- `.link() -> Span` Makes the span clickable: a click on it calls the text's `crate::El::on_span_click` handler.

### Letter

One letter of a text, as `crate::El::letter_effect` gets it.

- `.index: usize` Its number in the text, from 0, in the order of reading.
- `.count: usize` How many letters the text has.
- `.at: usize` The offset of its first byte in the text.
- `.line: usize` The number of its line, from 0.
- `.cell: Rect` Its place in the box of the text, from the top left corner: as wide as the letter and as high as the line.
- `.translate: Point` How far it is moved, in logical pixels.
- `.scale: f32` Its scale about the middle of its cell.
- `.opacity: f32` Its opacity, from 0 to 1, on top of that of the text.
- `.blur: f32` How far it is blurred, in logical pixels, as `blur()` in CSS.
- `.color: Color` Its colour.
- `.color_end: Option<Color>` Its colour at the right side of its cell, when it is not one colour: that at the left is `color`.
- `.instead: Option<char>` A letter that is drawn in its place, in the middle of its cell.

### ScrollMetrics

How far a scroll container is scrolled, on each axis.

- `.offset: Point` How far the content is scrolled, in logical pixels: x sideways, y down.
- `.view: Size` The size the container shows.
- `.content: Size` The size of the content.

### Shader

The code of a fill, compiled for each of the systems.

- `.name: &str` A name for error messages.
- `.spirv: &[u8]` For Vulkan: SPIR-V with the entry point `fill`.
- `.dxbc: &[u8]` For Direct3D 11: the bytecode of a pixel shader.
- `.metal: &str` For Metal: the source, with the function `fill`.
- `.wgsl: &str` For WebGPU: the source, with the entry point `fill`.

### ShaderFill

A shader with what it is told: its colours, its numbers, and how fast it goes.

- `.shader: &Shader` What works the pixels out.
- `.colors: [Color; 4]` The colours, whose places mean what the shader says.
- `.params: [f32; 4]` The numbers that `ShaderFill::scale`, `ShaderFill::strength`, `ShaderFill::grain` and `ShaderFill::detail` set, or whatever else the shader takes them for.
- `.speed: f32` How fast the time of the shader goes: 1 is as its author meant it, and at 0 it stands still.
- `.start: f32` The time in seconds at which the shader begins, and where it stays while motion is reduced.
- `.follows_pointer: bool` Whether the shader is told where the pointer is.
- `.max_fps: f32` The most frames in a second. 0: as many as the display shows.
- `ShaderFill::new(shader: &Shader, colors: [Color; 4], params: [f32; 4]) -> Self` A fill by `shader`, at speed 1 and from the time 0, that does not follow the pointer.
- `.colors(colors: [Color; 4])` Other colours.
- `.scale(scale: f32)` How large its shapes are: 1 is as its author meant them, and 2 is twice as large.
- `.strength(strength: f32)` How strong its effect is: 1 is as its author meant it.
- `.grain(grain: f32)` How much film grain lies over it, from 0 to 1.
- `.detail(detail: f32)` The number that each shader has a use of its own for, which it names.
- `.speed(speed: f32)` How fast it goes: 1 is as its author meant it, 0.5 half as fast, and at 0 it stands still.
- `.start(seconds: f32)` Begins at `seconds` of the shader's time, so that two of a kind on one page differ.
- `.follow_pointer(follows: bool)` Whether it answers to the pointer, if its shader can.
- `.max_fps(fps: f32)` Draws at most `fps` frames in a second.

### Shadow

A shadow, as CSS `box-shadow`. Has `Default`.

- `.color: Color` The colour of the shadow.
- `.offset: Point` How far the shadow moves, in logical pixels.
- `.blur: f32` The blur radius, in logical pixels.
- `.spread: f32` How far the shadow grows on each side, in logical pixels: outwards, or inwards for an inset shadow.
- `.inset: bool` Whether the shadow is inside the box, as CSS `inset`.
- `Shadow::new(color: Color, offset: Point, blur: f32, spread: f32) -> Shadow` An outer shadow, with the numbers in the order of CSS.
- `.inset() -> Shadow` The same shadow inside the box, as CSS `inset`.

### Shadows

The shadows of a node, in the order of CSS: the first is on top. Has `Default`.

### Curve

The shape of an eased change, from 0 at its start to 1 at its end.

- `Curve::Linear` Constant speed.
- `Curve::In` Starts slowly: the cube of the time.
- `Curve::Out` Ends slowly: `1 - (1 - t)^3`.
- `Curve::InOut` Starts and ends slowly: a cubic that is symmetric about the middle.
- `Curve::Bezier(f32, f32, f32, f32)` A CSS `cubic-bezier` through the control points `(x1, y1)` and `(x2, y2)`.

### Timing

How a change of paint runs: an ease over a duration, or a spring.

- `Timing::Ease { duration: Duration, curve: Curve }` Runs over `duration` on `curve`.
- `Timing::Spring { response: Duration, bounce: f32 }` A damped spring.
- `Timing::ease(duration: Duration, curve: Curve) -> Self` An ease over `duration` on `curve`.
- `Timing::spring(response: Duration, bounce: f32) -> Self` A spring with the period `response` and the given `bounce`.

### Gradient

A linear gradient over the node's box. Has `Default`.

- `.angle: f32` The angle in degrees, as CSS: 0 points to the top and 90 to the right.
- `.from: Color` The colour at the start of the gradient.
- `.to: Color` The colour at the end of the gradient.

### NodeId

A node handle.

- `.to_bits() -> u64` The handle as a number that no other node of its Ui has, for a system that names nodes by numbers.

### Paint

What a node draws of itself, apart from text. Has `Default`.

- `.bg: Color` The background colour.
- `.border_color: Color` The border colour.
- `.radius: Corners` The corner radii, in logical pixels.
- `.shadows: Shadows` The shadows, the first on top.
- `.ring: Option<Ring>` The focus ring, if any.
- `.gradient: Option<Gradient>` The gradient fill, if any.
- `.image: Option<ImageFill>` The image drawn over the background.
- `.shader: Option<Box<ShaderFill>>` The shader that fills the box over the background, in place of the image.
- `.text_color: Option<Color>` The colour of the text and the icons of the node and of what is in it, in place of the one they inherit.
- `.text_gradient: Option<Gradient>` The gradient that the node's own text or icon is filled with, in place of its colour.
- `.backdrop_blur: f32` How much of what is drawn behind the node is blurred in its box, as the radius of CSS `backdrop-filter: blur()`, in logical pixels. 0 for none.
- `.opacity: f32` The opacity, from 0 to 1.
- `.transform: Transform` The transform of the node and its subtree.
- `.pose: Pose` How the node and its subtree stand in depth.
- `.lerp(&self, to: &Paint, t: f32) -> Paint` The paint a fraction `t` of the way to `to`: 0 is this paint, 1 is `to`.

### Ring

A ring drawn around the node's border box, outside it, as CSS `outline` with `outline-offset`. Has `Default`.

- `.color: Color` The colour of the ring.
- `.width: f32` The width of the ring, in logical pixels.
- `.gap: f32` The space between the box and the ring, in logical pixels.

### Transform

How a node and its subtree are moved: scaled and turned about the centre of the node's border box, then moved by `translate` logical pixels. Has `Default`.

- `.scale: f32` The scale about the centre of the box. 1 is unchanged.
- `.translate: Point` The move in logical pixels, applied after the scale and the rotation.
- `.rotate: f32` The rotation about the centre of the box, in degrees clockwise. 0 is unchanged.
- `Transform::IDENTITY: Transform` No scale, no move and no rotation.
- `.is_identity(&self) -> bool` Whether the transform changes nothing.
- `.is_drawable(&self) -> bool` Whether the node shows at all: its scale is a positive finite number.

### Trim

How much `Ui::trim_memory` gives back. One of `Idle`, `Hidden`.

### trait Lasting

The state of a widget that outlives a `View`'s redraw.

- `fn fits(&self, next: &Self) -> bool { … }` Whether the widget can go on as `next`, the one drawn in its place.
- `fn go_on(&self, ui: &mut Ui, next: &Rc<Self>)` Goes on as `next`.
- `fn leave(&self, ui: &mut Ui) { … }` The element is drawn again without this widget, as a button that has no tooltip any more.

### Local

What a widget remembers by itself, such as which month a calendar shows.

- `Local::new(initial: T) -> Local<T> where T: PartialEq` A memory that starts at `initial`.
- `.get(&self) -> T` What it remembers now.
- `.set(&self, value: T)` Remembers `value` from now on.
- `Local::of(state: &Rc<W>) -> Local<Rc<W>>` The memory of a widget that keeps all its state in one struct.

### View

A part of a page that follows from a state.

- `View::new(state: S, draw: impl Fn(&S, &View<S>) -> El) -> View<S>` A view of `state`, described by `draw`.
- `.set_draw(&self, ui: &mut Ui, draw: impl Fn(&S, &View<S>) -> El)` Has `draw` describe the view from now on, and draws it again at the next frame.
- `.el(&self) -> El` The element that puts the view into a page.
- `.read<R>(&self, f: impl FnOnce(&S) -> R) -> R` Reads the state.
- `.update<R>(&self, ui: &mut Ui, f: impl FnOnce(&mut S) -> R) -> R` Changes the state, and has the view drawn again at the next frame.
- `.on<A, F: FnMut(&mut S)>(&self, f: F) -> impl FnMut(&mut Ui, A)` A handler that changes the state, for `El::on_click` and for each callback of a widget whose value does not matter.
- `.on_value<A, F: FnMut(&mut S, A)>(&self, f: F) -> impl FnMut(&mut Ui, A)` A handler that changes the state with the value it gets: whether a checkbox is on, or how far a slider is.
- `.on_text<F: FnMut(&mut S, &str)>(&self, f: F) -> impl FnMut(&mut Ui, NodeId)` A handler that changes the state with the text of the input it is on, for `El::on_change` and `El::on_submit`.

### GridCell

A cell of a `VirtualGrid`: its node, the item it shows and what the app keeps for it.

- `.node: NodeId` The node.
- `.index: usize` The item it shows.
- `.state: C` What the app keeps for the cell, such as the `Slot`s of its parts.

### GridShape

The size of the cells of a `VirtualGrid` and the space around them, in logical pixels.

- `.min_width: Option<f32>` The least width of a cell.
- `.height: f32` The height of a cell.
- `.gap: f32` The space between two cells.
- `.side: f32` The space left and right of the cells.
- `.top: f32` The space above the first row.
- `.bottom: f32` The space below the last row.
- `GridShape::rows(height: f32) -> GridShape` One column of rows `height` high.
- `GridShape::columns(min_width: f32, height: f32) -> GridShape` As many columns as fit with cells at least `min_width` wide, and `height` high.
- `.gap(gap: f32) -> GridShape` Sets the space between two cells.
- `.padding(side: f32, top: f32, bottom: f32) -> GridShape` Sets the space around all cells.

### VirtualGrid

A grid or a list of `count` items in cells of one size, of which only those in view exist as nodes.

- `VirtualGrid::new(body: NodeId, shape: GridShape) -> VirtualGrid<C>` A grid with no items yet, whose cells are put into `body`.
- `.body(&self) -> NodeId` The node that holds the cells.
- `.count(&self) -> usize` The number of items.
- `.set_count(&mut self, count: usize)` The items changed, or their order or number did.
- `.set_shape(&mut self, shape: GridShape)` Changes the size of the cells and the space around them.
- `.clear(&mut self, ui: &mut Ui)` Removes the cells, so that the next `VirtualGrid::update` makes new ones.
- `.update(&mut self, ui: &mut Ui, make: &mut dyn FnMut(&mut Ui) -> (El, C), fill: &mut dyn FnMut(&mut Ui, &mut GridCell<C>)) -> bool` Brings the cells in line with the scroll, the size of the view and the items.
- `.offset(&self, ui: &Ui) -> f32` How far the view is scrolled.
- `.scroll_to(&mut self, ui: &mut Ui, offset: f32)` Scrolls the view to `offset`.
- `.reveal(&mut self, ui: &mut Ui, index: usize)` Scrolls as little as shows the item `index` whole, with the space above and below it that `GridShape::padding` gives the first and the last one.
- `.columns(&self) -> usize` How many columns there are.
- `.rows_in_view(&self) -> usize` How many rows the view shows whole, and at least one: what Page Down moves by.
- `.place(&self, index: usize) -> Rect` Where the item `index` lies in the body.
- `.item_at(&self, p: Point) -> Option<usize>` The item at `p`, a point of the body, as `PressEvent::local` of a handler on the body is.
- `.range(&self) -> Range<usize>` The items that have a cell.
- `.cells(&self) -> &[GridCell<C>]` The cells, in no order.
- `.cells_mut(&mut self) -> &mut [GridCell<C>]` The cells, in no order, to change what the app keeps for them.
- `.cell(&self, index: usize) -> Option<&GridCell<C>>` The cell of the item `index`, if it has one.

### WindowCommand

What the page asks its window to do. One of `Minimize`, `ToggleMaximize`, `Close`, `Move`, `ToFront`.

### NewWindow

A window that a page asked for, which a platform crate makes.

- `.id: WindowId` The name that `Ui::open_window` gave for it.
- `.options: WindowOptions` How the window is made.
- `.build: BuildPage` Makes the page.

### WindowId

Names a window of the program for as long as the program runs.

## organza-widgets

Widgets drawn from a `Theme`.

- `highlight(lang: &str, code: &str, colors: &CodeColors) -> Vec<Span>` The spans of `code`, written in the language named `lang` as after a code fence.
- `CODE_FONT: &str` A font of one width that the system comes with.
- `crop_image(image: &Image, area: Rect) -> Image` The part `area` of `image` as a picture of its own, for an app that saves it or shows it.
- `theme_wave(ui: &mut Ui, from: NodeId, change: impl FnOnce(&mut Ui))` Runs `change`, which gives the page another look, and shows the new page in a circle that grows from the middle of `from` over the old one: for a switch from light to dark, or to another theme.

### Theme

The colours, corner radius and text size that the widgets are drawn with.

- `.background: Color` The page behind the widgets.
- `.surface: Color` The fill of fields, boxes, menus and dialogs.
- `.border: Color` The border of fields, buttons and boxes.
- `.text: Color` Text.
- `.muted: Color` Secondary text and the thumb of a scroll bar.
- `.accent: Color` The fill of a primary button, a checked box, a switch that is on and the part of a slider left of its knob.
- `.on_accent: Color` Text and marks drawn on the accent colour.
- `.danger: Color` The words of what takes something away, such as Delete in a menu, and the sign of an error.
- `.warning: Color` The sign of a warning, and a meter past one of its limits.
- `.success: Color` The sign of what went well, and a meter within its limits.
- `.hover: Color` The fill of a hovered button or menu option.
- `.pressed: Color` The fill of a pressed button or menu option.
- `.focus: Color` The ring of a widget that has the focus from the keyboard, and, at 30 %, the fill of selected text in a field.
- `.radius: f32` The corner radius of boxes, in logical pixels.
- `.text_size: f32` The text size of labels, in logical pixels.
- `.control: f32` The height of a control of one line, in logical pixels: of a button, a field, a select, a segmented control and all others that stand in a row with them, so that the row has one height.
- `.control_radius: Option<f32>` The corner radius of controls, where it is not `Theme::radius`: of buttons, fields of one line, selects and segmented controls.
- `.main_button: Option<(Color, Color)>` The fill of the main button of a view and the colour of its words, where they are not the accent colour and the one on it.
- `.has_borders: bool` Whether cards, buttons and fields have a border.
- `.control_fill: Option<Color>` The fill of a button or a field at rest.
- `.activity_grid(&self, first: Date, counts: impl IntoIterator<Item = u32>, options: &ActivityOptions, words: impl Fn(Date, u32) -> String) -> El` The days from `first` on as small squares, one week beside the other, each the stronger in the accent colour the more was done on it: `counts` says how much, day after day.
- `.voice_bead(&self, names: [&str; 4], voice: impl Into<Value<Voice>>, level: impl Into<Value<f32>>) -> El` A ball of glass in which colours flow, for an assistant that one speaks with.
- `.prompt_box(&self, placeholder: &str, on_send: impl FnMut(&mut Ui, &PromptBox, Prompt)) -> PromptBox` A box for what the user asks an assistant: a text that grows with its lines, what is attached above it, and below it a button that sends.
- `.prompt_box_with(&self, options: PromptOptions, on_send: impl FnMut(&mut Ui, &PromptBox, Prompt)) -> PromptBox` The same with other words, for an app in another language.
- `.thinking_steps(&self, title: &str) -> ThinkingSteps` The steps in which an assistant thinks, under a `title` such as "Thinking" with the time that it has taken.
- `.badge(&self, words: &str, tone: Tone) -> El` A few words on a small tinted pill, such as "New", "Paid" or a count.
- `.key_cap(&self, key: &Key) -> El` A key or a shortcut drawn as the cap of a key, with the words of `Key::label`: `⇧⌘N` on macOS and `Ctrl+Shift+N` elsewhere.
- `.avatar(&self, name: &str, picture: Option<ImageId>) -> El` A round picture of someone, or the first letters of `name` while there is no picture.
- `.toolbar(&self) -> El` A bar of controls, such as `Theme::icon_button`, `Theme::icon_toggle` and `Theme::select`.
- `.status_bar(&self) -> El` A thin bar for the state of what a window shows, such as "Saved" or the place of the caret.
- `.board<C: Into<BoardColumn>>(&self, columns: impl IntoIterator<Item = C>, cards: impl IntoIterator<Item = BoardCard>, layout: impl Into<Value<Vec<Vec<usize>>>>, options: &BoardOptions, on_change: impl FnMut(&mut Ui, Vec<Vec<usize>>)) -> El` Cards in columns, such as what is to do, in work and done, that the user moves from one to another.
- `.sortable(&self, items: impl IntoIterator<Item = BoardCard>, order: impl Into<Value<Vec<usize>>>, options: &BoardOptions, on_change: impl FnMut(&mut Ui, Vec<usize>)) -> El` A list that the user puts in order: songs, steps, what matters most.
- `.breadcrumb(&self, path: &[&str], on_open: impl FnMut(&mut Ui, usize)) -> El` The way to where the user is, such as Home › Projects › Organza.
- `.button(&self, label: &str) -> El` A button with `label`, centred when the button is wider than the label.
- `.primary_button(&self, label: &str) -> El` A button in the accent colour, or in that of `Theme::button`, for the main action of a view.
- `.danger_button(&self, label: &str) -> El` A button in the danger colour, for what cannot be taken back, such as Delete.
- `.icon_button(&self, picture: IconId, name: &str) -> El` A square button with an icon and no words, as high as a button with a label.
- `.calendar(&self, date: impl Into<Value<Option<Date>>>, options: &CalendarOptions, on_change: impl FnMut(&mut Ui, Date)) -> El` A calendar that shows a month, with the day `date` chosen, or with none for `None`.
- `.date_picker(&self, date: impl Into<Value<Option<Date>>>, options: &CalendarOptions, on_change: impl FnMut(&mut Ui, Date)) -> El` A field that shows `date` and opens a calendar under it, where the user chooses another.
- `.range_calendar(&self, days: impl Into<Value<Option<(Date, Date)>>>, options: &CalendarOptions, on_change: impl FnMut(&mut Ui, (Date, Date))) -> El` A calendar in which the user chooses all days from one to another, for a journey, a report or a filter: `days` are the first and the last one, or `None`.
- `.date_range_picker(&self, days: impl Into<Value<Option<(Date, Date)>>>, options: &CalendarOptions, on_change: impl FnMut(&mut Ui, (Date, Date))) -> El` A field that shows the first and the last of `days` and opens a `Theme::range_calendar` under it.
- `.callout(&self, tone: Tone, title: &str, words: &str) -> El` A tinted box in the page with a sign, a `title` and `words` under it, for a note, a warning or an error that stays.
- `.card(&self) -> El` A box with a border on the surface colour, which holds what belongs together.
- `.group_box(&self, title: &str) -> El` A card with `title` at its top, such as the settings of one kind.
- `.divider(&self) -> El` A line of 1 px between two things.
- `.carousel(&self, pages: impl IntoIterator<Item = (&str, El)>, chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` Pages side by side, of which one shows, with dots under them and an arrow at each end of the dots.
- `.chart(&self, names: impl IntoIterator<Item = impl Into<String>>, series: impl IntoIterator<Item = Series>) -> Chart` A chart of `series` over one axis, with `names` under their places from left to right, such as months.
- `.pie_chart(&self, parts: impl IntoIterator<Item = (&str, f64)>, format: impl Fn(f64) -> String) -> El` A ring cut into `parts`, which are names with their amounts, and beside it a list of them with the share of each.
- `.chat(&self, messages: impl IntoIterator<Item = ChatMessage>) -> Chat` The messages of a chat, the oldest first, in a box that scrolls.
- `.chat_with(&self, messages: impl IntoIterator<Item = ChatMessage>, options: ChatOptions) -> Chat` The same with other words, for an app in another language.
- `.diff(&self, lang: &str, before: impl Into<String>, after: impl Into<String>) -> Diff` What changed from `before` to `after`, two texts in the language named `lang` as after a code fence, such as `rust`, or an empty name for plain text.
- `.code_editor(&self, lang: &str, code: impl Into<String>) -> CodeEditor` An editor for code in the language named `lang` as after a code fence, such as `rust`, `js` or `python`, with `code` in it.
- `.code_colors(&self) -> CodeColors` The colours for code on this theme: those for a dark page when its surface is dark.
- `.code_field(&self, pattern: &str, code: impl Into<Value<String>>, on_change: impl FnMut(&mut Ui, String)) -> El` A field for a one-time code, with a cell for each character of it.
- `.color_panel(&self, color: impl Into<Value<Color>>, options: &ColorOptions, on_change: impl FnMut(&mut Ui, Color)) -> El` A panel in which the user chooses a colour: an area for its saturation, from left to right, and its brightness, from below to above, a strip for its hue, one for its opacity when the options have it, and a field for its code, such as `#2f6fed`.
- `.color_picker(&self, color: impl Into<Value<Color>>, options: &ColorOptions, on_change: impl FnMut(&mut Ui, Color)) -> El` A field that shows `color` and its code, and opens a `Theme::color_panel` under it.
- `.combobox(&self, options: &[&str], chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` A field that finds one of many `options` as the user types, with the option `chosen` in it.
- `.open_confirm(&self, ui: &mut Ui, confirm: Confirm) -> NodeId` Opens the question `confirm` in a dialog over the dimmed page.
- `.picture_crop(&self, image: ImageId, area: impl Into<Value<Rect>>, options: &CropOptions, on_change: impl FnMut(&mut Ui, Rect)) -> El` The picture `image` with a frame around a part of it, which the user chooses: for the picture of a person, or a photo that is to fit somewhere.
- `.description_list(&self, rows: impl IntoIterator<Item = (&str, El)>) -> El` What is known about a thing in two columns: `rows` are the names with their values, such as "Size" with `text("12 MB")`.
- `.open_dialog(&self, ui: &mut Ui, content: El) -> NodeId` Opens a modal dialog that holds `content` in a centred panel of at most 480 px over a dimmed backdrop.
- `.dock(&self, panels: impl IntoIterator<Item = DockPanel>, layout: impl Into<Value<DockLayout>>, options: &DockOptions, on_change: impl FnMut(&mut Ui, DockLayout)) -> El` Panels in places side by side, as in an editor, which the user moves.
- `.open_drawer(&self, ui: &mut Ui, side: DrawerSide, content: El) -> NodeId` Opens a drawer with `content` that slides in from `side` over the dimmed page: for a menu, the parts of an item or filters.
- `.pointer_trail(&self, page: impl Into<El>) -> El` `page` with a trail behind the pointer, which is thin at its end and gone a third of a second later.
- `.pointer_ring(&self, page: impl Into<El>) -> El` `page` with a ring that follows the pointer on a spring.
- `.press_burst(&self, page: impl Into<El>) -> El` `page` on which each click sends out sparks.
- `.decode_text(&self, value: impl Into<Value<String>>) -> El` A text that is found out: its letters run through others, and one after the other stops at the right one.
- `.flip_card(&self, front: El, back: El, turned: impl Into<Value<bool>>, on_change: impl FnMut(&mut Ui, bool)) -> El` A card with a `front` and a `back`, which turns over at a press, Enter or Space: a word and its meaning, a plan and what is in it.
- `.card_ring(&self, cards: impl IntoIterator<Item = (&str, El)>, card: Size, chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` Cards on a ring that turns, of which the one in front is chosen: for pictures, covers or products.
- `.card_flow(&self, cards: impl IntoIterator<Item = (&str, El)>, card: Size, chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` Cards in a row, of which the chosen one stands in front and the others lean away from it on both sides, as covers on a shelf.
- `.card_pile(&self, cards: impl IntoIterator<Item = (&str, El)>, card: Size, chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` Cards one on another, of which the chosen one is on top: a drag throws it to the side, from where it goes under the others.
- `.lens_text(&self, words: impl Into<String>) -> El` A text whose letters grow towards the pointer, as if it held a lens over them, in the colour of the theme's focus.
- `.lit_card(&self, content: impl Into<El>) -> El` A card, as `Theme::card` is, on which a soft light follows the pointer, and lights its border where it is near.
- `.leaning(&self, el: impl Into<El>) -> El` Has `el` lean towards the pointer while that is over it, and swing back when it leaves, as if one drew the other.
- `.loading_screen(&self, label: &str, share: impl Into<Value<f32>>, on_open: impl FnMut(&mut Ui)) -> El` A page that covers all of the element it is put in while the app gets ready: tiles that turn in waves, `label` under them, and how far it has come, from 0 to 1.
- `.morph_text(&self, value: impl Into<Value<String>>) -> El` A text that turns into the next one: the letters that both have glide to their new places, the others go and come.
- `.morph_code(&self, lang: &str, code: impl Into<Value<String>>) -> El` Code in the colours of its language that turns into the next version of it, for a tour or a lesson: the words that both have glide to their new lines.
- `.raised_button(&self, label: &str) -> El` A button with `label` that stands out of the page like the key of a machine, in the accent colour: for the one action that an empty page, a game or a greeting is about.
- `.reveal_text(&self, value: impl Into<Value<String>>, how: Reveal) -> El` A text that comes on the page as `how` says: its letters rise, come into focus, pop up or fly together.
- `.shimmer_text(&self, words: impl Into<String>) -> El` A text with a band of light that runs over it, for a line that says what goes on, such as "Thinking…".
- `.shimmer_text_in(&self, words: impl Into<String>, rest: Color, bright: Color) -> El` `Theme::shimmer_text` in the colour `rest` with a light in the colour `bright`.
- `.stream_text(&self, value: impl Into<Value<String>>) -> El` A text that grows while it is written, as the answer of a language model does.
- `.tilt_card(&self, content: El) -> El` A card that leans to the pointer, comes a little nearer and catches the light, for something to pick up: a product, a plan, a member.
- `.skeleton(&self) -> El` A plain grey bar in the place of something that is still loading, as high as a line of text and as wide as its parent.
- `.empty_state(&self, title: &str, words: &str) -> El` What a list shows when there is nothing in it: a `title` that says so and `words` that say what to do, in the middle.
- `.field(&self, label: &str, control: impl Into<El>) -> Field` A `control`, such as a text field, with `label` over it.
- `.file_drop(&self, options: &FileDropOptions, on_files: impl FnMut(&mut Ui, Vec<PathBuf>)) -> El` A place for files with a dashed border.
- `.file_row(&self, name: &str, bytes: u64, state: impl Into<Value<FileState>>, options: &FileRowOptions, on_act: impl FnMut(&mut Ui, FileAct)) -> El` The row of a file with its `name`, its size in `bytes` and how it goes with it: a bar that fills while it is sent, then a check mark, or in red what went wrong with a button to try again.
- `.flow_menu(&self, items: impl IntoIterator<Item = FlowItem>, open: impl Into<Value<Option<usize>>>) -> El` Names in a row, as at the top of a site, that open a panel each: when the pointer comes to one, or by a press.
- `.pick_bars(&self, bars: &[(&str, f32)], chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` A few bars side by side with a name under each, such as the days of a week, of which the `chosen` one has the accent colour.
- `.countdown(&self, left: impl Into<Value<Duration>>, on_end: impl FnMut(&mut Ui)) -> El` The time that is `left`, in boxes for the hours, the minutes and the seconds, whose digits roll.
- `.day_strip(&self, first: Date, count: usize, chosen: impl Into<Value<usize>>, options: &CalendarOptions, on_change: impl FnMut(&mut Ui, usize)) -> El` The `count` days from `first` on side by side, with a pill on the `chosen` one, which counts from 0.
- `.dial(&self, value: impl Into<Value<f32>>, range: RangeInclusive<f32>, step: f32, on_change: impl FnMut(&mut Ui, f32)) -> El` A dial with a scale of lines from the first to the last value of `range`, lit up to `value`.
- `.dot_columns(&self, values: impl Into<Value<Vec<f32>>>, marked: Range<usize>) -> El` Columns of dots, one for each of `values`: the more dots, the larger the value.
- `.eyes(&self) -> Eyes` Two eyes that look at the pointer.
- `.journey(&self, value: impl Into<Value<f32>>, mark: impl Into<El>) -> El` A way in a bow from one place to another, with `mark` on it as far as `value` says, from 0 to 1: a flight, a delivery or a ride.
- `.level(&self, picture: IconId, value: impl Into<Value<f32>>, on_change: impl FnMut(&mut Ui, f32)) -> El` A tall level that is filled from its foot as far as `value` says, from 0 to 1, with `picture` in the fill: for the volume or the light, where a thumb takes it.
- `.route_map(&self, plan: RoutePlan, value: impl Into<Value<f32>>) -> El` A small map with a way on it and an arrow as far along as `value` says, from 0 for its start to 1 for its end.
- `.pace_bar(&self, value: impl Into<Value<f32>>, options: PaceOptions) -> El` A bar that says how much of a limit is used, and whether that is too fast: `value` is the share of the limit, such as 0.7, and the tick of `PaceOptions::pace` is where it would be right by now.
- `.pace_ring(&self, value: impl Into<Value<f32>>, options: PaceOptions) -> El` The same as `Theme::pace_bar` on a ring, for the one limit that a page is about.
- `.avatar_group(&self, people: &[(&str, Option<ImageId>)], most: usize) -> El` The `people`, each with a name and perhaps a picture, as round pictures that lie over each other.
- `.play_button(&self, name: &str, on: impl Into<Value<bool>>, on_change: impl FnMut(&mut Ui, bool)) -> El` A round button in the accent colour that starts and stops something, such as a sound or a download: a triangle while it is off, and two bars while it is `on`, that is while it plays.
- `.round_toggle(&self, picture: IconId, name: &str, on: impl Into<Value<bool>>, on_change: impl FnMut(&mut Ui, bool)) -> El` A round button with an icon that stays pressed, for something that is on or off, such as the network or the dark look: in the accent colour while it is `on`, and pale while it is not.
- `.pulse_line(&self, count: usize, range: RangeInclusive<f32>) -> PulseLine` A line with room for `count` values, two at least, which come one after the other.
- `.progress_ring(&self, value: impl Into<Value<f32>>) -> El` A ring that is filled as far as `value` says, from 0 to 1, in the accent colour.
- `.sparkline(&self, values: impl Into<Value<Vec<f32>>>) -> El` A small line through `values`, with a light fill under it and a dot at the last one, for the course of a number that stands beside it.
- `.forecast_line(&self, values: impl Into<Value<Vec<f32>>>, now: usize) -> El` A line of what was, which goes on in dots to what is expected: `values` in even steps, of which the one at `now` is the last that is known.
- `.waveform(&self, levels: impl IntoIterator<Item = f32>, place: impl Into<Value<f32>>, on_change: impl FnMut(&mut Ui, f32)) -> El` The wave of a sound as a row of bars, for a voice message or a player.
- `.soft_card(&self) -> El` A card without an edge, which soft shadows lift from the page: round corners and more room than `Theme::card` has.
- `.hover_card(&self, el: El, content: impl Fn() -> El) -> El` Shows a panel with `content` under `el` when the pointer has been on it for half a second, or when `el` has the focus from the keyboard for as long: who is behind a name, say, or where a link goes.
- `.globe(&self, places: impl IntoIterator<Item = GlobePlace>) -> Globe` A globe whose land is made of dots, with `places` on it.
- `.flow_ribbons<A: Into<String>, B: Into<String>>(&self, flows: impl IntoIterator<Item = (A, B, f64)>) -> FlowRibbons` Ribbons that show how much goes from where to where, as in a Sankey diagram: money, people or energy.
- `.open_menu(&self, ui: &mut Ui, at: Point, menu: Menu) -> NodeId` Opens `menu` with its corner at `at`, a point of the window, or as near as it fits: at the pointer for a context menu, which `El::on_press` opens, or under a button.
- `.open_menu_under(&self, ui: &mut Ui, owner: NodeId, menu: Menu) -> NodeId` Opens `menu` under `owner`, or above it when there is no room below, as the menu of a button does: for an `icon_button` with three dots, say, from whose `on_click` you call it with the id that it gets.
- `.menu_button(&self, label: &str, menu: Menu) -> El` A button with `label` and an arrow, which opens `menu` under it: a press, Enter, Space or Down.
- `.split_button(&self, label: &str, menu: Menu, on_click: impl FnMut(&mut Ui, NodeId)) -> El` Two buttons in one box: the first has `label` and calls `on_click`, and the arrow beside it opens `menu` with the other ways to do that, such as "Save" with "Save as" and "Save a copy".
- `.meter(&self, value: impl Into<Value<f32>>, range: RangeInclusive<f32>, good: RangeInclusive<f32>) -> El` A bar that shows where `value` is in `range`, such as the space used on a disk.
- `.multi_select(&self, options: &[&str], chosen: impl Into<Value<Vec<usize>>>, on_change: impl FnMut(&mut Ui, Vec<usize>)) -> El` A field that takes several of many `options`, with those of `chosen` in it as tags, in the order they were chosen in.
- `.notice_pile(&self, on_press: impl FnMut(&mut Ui, &NoticePile, u64)) -> NoticePile` Notifications that lie on each other, the latest on top, and spread to a list under the pointer, for the focus and at a tap.
- `.notice_pile_with(&self, options: NoticeOptions, on_press: impl FnMut(&mut Ui, &NoticePile, u64)) -> NoticePile` The same with other words, for an app in another language.
- `.number_field(&self, number: impl Into<Value<f64>>, range: RangeInclusive<f64>, step: f64, on_change: impl FnMut(&mut Ui, f64)) -> El` A field for a number within `range`, with two arrows at its right that change it by `step`, again and again while they are held.
- `.pagination(&self, page: impl Into<Value<usize>>, count: usize, on_change: impl FnMut(&mut Ui, usize)) -> El` The numbers of `count` pages side by side, with the one that shows marked and an arrow at each end.
- `.open_palette(&self, ui: &mut Ui, menu: Menu, hint: &str) -> NodeId` Opens the command palette: a field over a list of the items of `menu`, which finds those with every word that was typed.
- `.picture_grid(&self, pictures: impl IntoIterator<Item = Picture>, options: &PictureOptions) -> El` Small pictures side by side, in rows as wide as the grid.
- `.open_pictures(&self, ui: &mut Ui, pictures: impl IntoIterator<Item = Picture>, at: usize, options: &PictureOptions) -> Option<NodeId>` Opens a viewer of `pictures` over the page with the one at `at`, and returns that overlay.
- `.node_graph(&self, nodes: impl IntoIterator<Item = GraphNode>, layout: impl Into<Value<GraphLayout>>, options: &GraphOptions, on_change: impl FnMut(&mut Ui, GraphLayout)) -> El` Nodes with links between them, on a ground without an end: for a flow of steps, a pipeline or a mind map that the user builds.
- `.day_plan(&self, first: Date, days: usize, tasks: impl IntoIterator<Item = PlanTask>, spans: impl Into<Value<Vec<PlanSpan>>>, options: &CalendarOptions, on_change: impl FnMut(&mut Ui, Vec<PlanSpan>)) -> El` A plan by days: a row for each of the `tasks`, with a bar over the days that it takes.
- `.open_popover(&self, ui: &mut Ui, owner: NodeId, content: El) -> NodeId` Opens a panel with `content` under `owner`, or above it when there is no room below: for a few settings or a short explanation that need no page of their own.
- `.progress(&self, value: impl Into<Value<f32>>) -> El` A bar that is filled as far as `value` says, from 0 to 1.
- `.spinner(&self) -> El` A wheel of twelve spokes that turns while something goes on, 20 px wide unless the app sets a size.
- `.radio_group(&self, options: &[&str], chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` A column of `options` with a circle before each, of which the `chosen` one is filled.
- `.range_slider(&self, range: impl Into<Value<(f32, f32)>>, options: &RangeOptions, words: impl Fn(f32) -> String, on_change: impl FnMut(&mut Ui, (f32, f32))) -> El` A slider with two knobs at the ends of `range`, each from 0 to 1, for a filter such as a price from one to another.
- `.rating(&self, value: impl Into<Value<usize>>, most: usize, on_change: impl FnMut(&mut Ui, usize)) -> El` A row of `most` stars, of which the first `value` are filled.
- `.rolling_number(&self, value: impl Into<Value<f64>>, format: impl Fn(f64) -> String) -> El` A number whose digits roll to their next value, like those of a counter: up when it grows, and down when it falls.
- `.week_schedule(&self, first: impl Into<Value<Date>>, events: impl Into<Value<Vec<ScheduleEvent>>>, options: &ScheduleOptions, on_act: impl FnMut(&mut Ui, ScheduleAct)) -> El` The days from `first` on side by side with their hours, and the events that are on them, for a calendar, a plan of shifts or a timetable.
- `.scroll_area(&self, content: El) -> El` A scroll area that shows `content` and scrolls it vertically, with a thumb at the right edge.
- `.thumbed(&self, view: &Slot, viewport: El) -> El` Puts the thumb of a scroll area at the right of `viewport`, a box that scrolls down and whose `Slot` is `view`.
- `.search_field(&self, words: impl Into<Value<String>>, options: &SearchOptions, on_change: impl FnMut(&mut Ui, String)) -> El` A field to search with: a `Theme::text_field` with a glass at its left and a cross at its right that empties it.
- `.disclosure(&self, title: &str, content: El, open: impl Into<Value<bool>>, on_change: impl FnMut(&mut Ui, bool)) -> El` A `title` that opens and closes `content` under it, open at first when `open` is.
- `.accordion(&self, sections: impl IntoIterator<Item = (&str, El)>, open: impl Into<Value<Option<usize>>>, on_change: impl FnMut(&mut Ui, Option<usize>)) -> El` An accordion: sections under each other, of which at most one is open.
- `.segmented(&self, options: &[&str], chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` A segmented control: two to five short `options` side by side, all as wide as the widest, with a pill on the `chosen` one.
- `.select(&self, options: &[&str], chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` A menu of `options` with the option `chosen` shown.
- `.settings(&self, pages: impl IntoIterator<Item = SettingsPage>, chosen: impl Into<Value<usize>>, options: &SettingsOptions, on_change: impl FnMut(&mut Ui, usize)) -> El` A settings page: `pages` of settings in groups, the list of the pages at the left, and a search over it.
- `.shortcut_field(&self, shortcut: impl Into<Value<Option<Key>>>, options: &ShortcutOptions, on_change: impl FnMut(&mut Ui, Option<Key>)) -> El` A field that shows a shortcut and takes another one from the keyboard.
- `.before_after(&self, before: impl Into<El>, after: impl Into<El>, at: impl Into<Value<f32>>, on_change: impl FnMut(&mut Ui, f32)) -> El` Two pictures of one thing on each other with a line between them, `before` on its left and `after` on its right: a photo and what was made of it, or an old page and the new one.
- `.busy_card(&self, content: impl Into<El>, busy: impl Into<Value<bool>>) -> El` A card, as `Theme::card` is, with a light that runs round its border while it is `busy`: a model that writes an answer, or a build that goes on, where a bar would say too much.
- `.confetti(&self, page: impl Into<El>, bursts: impl Into<Value<usize>>) -> El` `page` over which confetti flies each time that the number `bursts` grows: for the end of something long, such as the last step of a course.
- `.endless_row(&self, items: impl IntoIterator<Item = impl Into<El>>, speed: f32) -> El` Items in a row that goes by without an end: the names of customers, the news of the day, or pictures.
- `.hold_button(&self, label: &str, on_confirm: impl FnMut(&mut Ui, NodeId)) -> El` A button with `label` that has to be held for nine tenths of a second, for what cannot be taken back, such as Delete all.
- `.island(&self, face: impl Into<El>, more: impl Into<El>, open: impl Into<Value<bool>>, on_change: impl FnMut(&mut Ui, bool)) -> El` A pill that shows `face`, a word or two about what goes on, and grows to show `more` at a press, Enter or Space: the song that plays and its buttons, a call, or a download.
- `.launch_bar(&self, items: impl IntoIterator<Item = (&str, El)>, on_launch: impl FnMut(&mut Ui, usize)) -> El` A bar of icons that grow as the pointer comes near them, and push the others aside, with the name of the one under the pointer over it: for the few apps, tools or places that are used all the time.
- `.opening_card(&self, name: &str, card: impl Fn() -> El, page: impl Fn() -> El, open: impl Into<Value<bool>>, on_change: impl FnMut(&mut Ui, bool)) -> El` A card that opens to a page from where it stands, and closes to it again: a story, a photo or a product in a list, with all about it.
- `.wheel_picker(&self, options: &[&str], chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` A drum with `options`, of which the one in front is chosen: for an hour, a size or a country, where a list would take too much of a small window.
- `.work_button(&self, labels: [&str; 4], work: impl Into<Value<Work>>, on_press: impl FnMut(&mut Ui, NodeId)) -> El` A button in the accent colour that shows how the work goes which it starts: it closes to a circle with a turning arc while that is busy, and opens again in the colour of success with a check mark, or in that of danger with a cross.
- `.sidebar(&self, items: impl IntoIterator<Item = impl Into<SidebarItem>>, chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` The places of an app under each other, with the `chosen` one marked.
- `.sidebar_rail(&self, items: impl IntoIterator<Item = impl Into<SidebarItem>>, chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` A narrow `Theme::sidebar` of 56 px, with the icons alone, or the first letters of a place that has none.
- `.slider(&self, value: impl Into<Value<f32>>, on_change: impl FnMut(&mut Ui, f32)) -> El` A slider at `value`, from 0 to 1.
- `.split_row(&self, first: El, second: El, width: impl Into<Value<f32>>, range: RangeInclusive<f32>, on_change: impl FnMut(&mut Ui, f32)) -> El` Two parts side by side with a line between them: `first` is `width` logical pixels wide and `second` takes what is left.
- `.split_column(&self, first: El, second: El, height: impl Into<Value<f32>>, range: RangeInclusive<f32>, on_change: impl FnMut(&mut Ui, f32)) -> El` Two parts one above the other with a line between them: `first` is `height` logical pixels high and `second` takes what is left.
- `.stepper(&self, steps: &[&str], at: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` The titles of `steps` in a row, each with its number and a line to the next one.
- `.tab_strip<T: Into<StripTab>>(&self, tabs: impl IntoIterator<Item = T>, chosen: impl Into<Value<usize>>, options: &StripOptions, on_act: impl FnMut(&mut Ui, TabAct)) -> El` The tabs of what is open, such as the documents of an editor or the folders of a file manager.
- `.table(&self, columns: impl IntoIterator<Item = Column>, count: usize, cell: impl Fn(usize, usize) -> String) -> Table` A table of `count` rows.
- `.tabs(&self, pages: impl IntoIterator<Item = (&str, El)>, chosen: impl Into<Value<usize>>, on_change: impl FnMut(&mut Ui, usize)) -> El` Tabs: a row of titles with the page of the `chosen` one under it.
- `.text_field(&self, initial: &str) -> El` A single-line text field with `initial` text, 200 px wide unless the app sets a width.
- `.text_area(&self, initial: &str) -> El` A field for several lines of `initial` text, 320 px wide unless the app sets a width.
- `Theme::light() -> Theme` A light theme: dark text on white.
- `Theme::dark() -> Theme` A dark theme: light text on near-black.
- `.compact() -> Theme` The same theme for a dense window, such as that of a file manager, an editor or a player: controls of 28 px in place of 36, with text of 13 px.
- `.on_page() -> Theme` The same theme for the controls that lie on the page itself and not on a card, such as those of a header.
- `.edge(&self) -> Color` The border of a card, a button or a field: `Theme::border`, or nothing in a theme without borders.
- `.card_radius(&self) -> f32` The corner radius of `Theme::card` and of a dialog.
- `.frame_radius(&self) -> f32` The corner radius of what has its own content to scroll, such as a table or a code editor.
- `.gloss_tile(&self, picture: IconId, color: Color, side: f32) -> El` A glossy tile in `color` with `picture` on it, `side` px wide and high: for a category, an account or an app in a list, where the colour is what the eye finds it by.
- `.quiet_tile(&self, picture: IconId, color: Color, side: f32) -> El` A tile as `Theme::gloss_tile` makes it, without the gloss: the icon in `color` on a neutral fill.
- `.ambient_light(&self, color: Color) -> El` A light in `color` that falls from the top of a page and is gone before its middle, in the colour of what the page is about: the accent of the theme, or that of the category which is open.
- `.floating_bar(&self) -> El` A bar that floats over the foot of a page, with the few things that the page is used for: a row with round ends that blurs what is under it.
- `.tiles(&self, tiles: impl IntoIterator<Item = Tile>, places: impl Into<Value<Vec<TilePlace>>>, options: &TileOptions, on_change: impl FnMut(&mut Ui, Vec<TilePlace>)) -> El` Tiles on a grid, such as the parts of a dashboard, that the user arranges.
- `.time_field(&self, time: impl Into<Value<Option<Time>>>, options: &TimeOptions, on_change: impl FnMut(&mut Ui, Option<Time>)) -> El` A field for a time of the day, as `09:30`, or `--:--` while there is none.
- `.timeline(&self, items: impl IntoIterator<Item = TimelineItem>, now: impl Into<Value<usize>>) -> El` A list of `items` in the order of time, on a line that is drawn as far as the item `now`: an order on its way, the steps of a release, a history.
- `.toasts(&self) -> Toasts` The messages of a window, with the look of this theme.
- `.checkbox(&self, label: &str, on: impl Into<Value<bool>>, on_change: impl FnMut(&mut Ui, bool)) -> El` A checkbox with `label`, checked when `on`.
- `.switch(&self, on: impl Into<Value<bool>>, on_change: impl FnMut(&mut Ui, bool)) -> El` A switch: a pill with a knob, at the left when `on` is false and at the right when true.
- `.toggle_button(&self, label: &str, on: impl Into<Value<bool>>, on_change: impl FnMut(&mut Ui, bool)) -> El` A button with `label` that stays pressed: tinted with the accent colour while it is `on`, and as `Theme::button` while it is not.
- `.icon_toggle(&self, picture: IconId, name: &str, on: impl Into<Value<bool>>, on_change: impl FnMut(&mut Ui, bool)) -> El` A square button with an icon that stays pressed, as `Theme::toggle_button` does.
- `.toggle_group(&self, options: &[&str], on: impl Into<Value<Vec<usize>>>, on_change: impl FnMut(&mut Ui, Vec<usize>)) -> El` Short `options` side by side, of which any can be `on`, such as Bold, Italic and Underline, or the days of an alarm.
- `.tool_row<T: Into<Tool>>(&self, tools: impl IntoIterator<Item = T>, more: &str) -> El` Tools side by side, for a `Theme::toolbar` or a `Theme::window_bar`, that never run out of it: those that have no room are in a menu behind three dots, which `more` names for a screen reader.
- `.tooltip(&self, el: El, text: &str) -> El` Shows `text` in a small box when the pointer rests on `el`, or while `el` or a widget in it has the focus from the keyboard.
- `.open_tour(&self, ui: &mut Ui, steps: impl IntoIterator<Item = TourStep>, options: &TourOptions, on_end: impl FnOnce(&mut Ui, bool)) -> Option<NodeId>` Opens a tour of the page over it, and returns that overlay.
- `.tree(&self, items: impl IntoIterator<Item = TreeItem>) -> Tree` A tree of `items`.
- `.dark_switch(&self, name: &str, is_dark: impl Into<Value<bool>>, on_change: impl FnMut(&mut Ui, bool)) -> El` A button that switches the page between light and dark: a sun while it is light and a moon while it is dark.
- `.window_bar(&self, content: impl Into<El>, options: &WindowBarOptions) -> El` The bar at the top of a window without `decorations`, with `content` in it: tabs, a search, buttons, or the name of the app.

### Value

The value of a widget, such as a checkbox, a slider or a select, which the app reads and sets from outside it.

- `Value::new(initial: T) -> Value<T>` A value that starts at `initial`.
- `.get(&self) -> T` The value now, also after the user changed it.
- `.set(&self, ui: &mut Ui, value: T)` Changes the value and shows it in the widget.

### ActivityOptions

The words around a `Theme::activity_grid`, and which day its weeks start with. Has `Default`.

- `.sunday_first: bool` Whether the week starts on Sunday and not on Monday.
- `.months: [String; 12]` The names of the months from January on, which stand over the grid.
- `.weekdays: [String; 7]` The names of the days of the week from Monday on.
- `.ends: [String; 2]` What stands at the two ends of the row that explains the colours.
- `.color: Option<Color>` The colour of the busiest days.
- `.today: Option<Date>` Today, which gets a ring.

### Attachment

A file, a picture or another thing that goes with the words of a `PromptBox`.

- `.key: u64` The app's number for it.
- `.name: String` Its name.
- `.note: String` A few words under the name, such as its size.
- `.picture: Option<ImageId>` A small picture of it.
- `Attachment::new(key: u64, name: impl Into<String>) -> Attachment` An attachment with the app's number and its name, such as that of a file.
- `.note(words: impl Into<String>) -> Attachment` A few words under the name, such as "1.2 MB".
- `.picture(picture: ImageId) -> Attachment` A small picture of it, before the name.

### Prompt

What the user sent with a `PromptBox`. Has `Default`.

- `.words: String` The words, without the space around them.
- `.attachments: Vec<Attachment>` What was attached, in the order in which it came.

### PromptBox

The box to write to an assistant in.

- `.on_stop(f: impl FnMut(&mut Ui, &PromptBox)) -> PromptBox` Calls `f` with the box when the user presses the button while the assistant works.
- `.on_files(f: impl FnMut(&mut Ui, &PromptBox, Vec<PathBuf>)) -> PromptBox` Calls `f` with the box and the files that the user drops on it, for the app to `PromptBox::attach`.
- `.tools(tools: impl Fn(&PromptBox) -> El) -> PromptBox` Puts what `tools` gives before the button in the lower row, such as a button that attaches a file and a choice of the model.
- `.colors(colors: [Color; 3]) -> PromptBox` Other colours for the light that runs round the box while the assistant works.
- `.el(&self) -> El` The box for the page, as wide as its parent.
- `.set_busy(&self, ui: &mut Ui, is_busy: bool)` Shows whether the assistant works.
- `.is_busy(&self) -> bool` Whether the assistant works, as the app said last.
- `.attach(&self, ui: &mut Ui, attachment: Attachment)` Attaches something, or shows it anew when something with its key is there already.
- `.detach(&self, ui: &mut Ui, key: u64)` Takes away what has this key.
- `.attachments(&self) -> Vec<Attachment>` What is attached now.
- `.words(&self) -> String` The words in the box now.
- `.set_words(&self, ui: &mut Ui, words: &str)` Puts other words into the box, such as one of a few questions that the app proposes.
- `.focus(&self, ui: &mut Ui)` Gives the box the focus.

### PromptOptions

The words of a `PromptBox`, for an app in another language. Has `Default`.

- `.placeholder: String` What stands in the empty box, and what a screen reader calls it.
- `.send: String` The name of the button that sends.
- `.stop: String` The name of the same button while the assistant works.
- `.remove: String` The name of the button that takes something away.

### ThinkingSteps

The steps that an assistant thinks in.

- `.el(&self) -> El` The steps for the page, as wide as their parent.
- `.push(&self, ui: &mut Ui, words: &str)` Begins the next step, and marks the one before as done.
- `.note(&self, ui: &mut Ui, words: &str)` Writes `words` under the last step, in the place of those that were there: what the assistant says to itself.
- `.finish(&self, ui: &mut Ui, title: &str)` Ends the last step, stops the time, and folds the steps under another title, such as "Thought it through".
- `.is_open(&self) -> bool` Whether the steps show, and not the title alone.
- `.set_open(&self, ui: &mut Ui, is_open: bool)` Opens or folds the steps, as a press on the title does.

### Voice

What the one behind a `Theme::voice_bead` does. One of `Idle`, `Listening`, `Thinking`, `Speaking`.

### BoardCard

A card of a `Theme::board`, or a row of a `Theme::sortable`.

- `BoardCard::new(name: impl Into<String>, child: impl Into<El>) -> BoardCard` A card with `child` on it.
- `.on_open(open: impl FnMut(&mut Ui)) -> BoardCard` Runs `open` at a press on the card that does not move it, and at Enter.

### BoardColumn

A column of a `Theme::board`.

- `BoardColumn::new(name: impl Into<String>) -> BoardColumn` A column with this name.
- `.tint(tint: Color) -> BoardColumn` Puts a dot of this colour before the name.
- `.most(cards: usize) -> BoardColumn` Says how many cards the column should have at most, such as the work that is done at once.

### BoardOptions

The look and the words of a `Theme::board`, and the words of a `Theme::sortable`. Has `Default`.

- `.width: f32` The least width of a column, 240 by default.
- `.of: String` What stands between the place of a card and the count of them: "of", as in "2 of 3".
- `.lifted: String` What a screen reader says before the place of a card that is lifted: "Lifted".
- `.help: String` How to move a card, for screen readers: "Press Space to lift it, the arrow keys to move it" and so on.

### CalendarOptions

The words of a calendar and the days that can be chosen in it. Has `Default`.

- `.today: Option<Date>` The day that gets a ring.
- `.first: Option<Date>` The first day that can be chosen.
- `.last: Option<Date>` The last day that can be chosen.
- `.sunday_first: bool` Whether a week starts with Sunday, and not with Monday.
- `.months: [String; 12]` The names of the months, from January.
- `.weekdays: [String; 7]` The short names of the days, from Monday.
- `.empty: String` What the field of a date picker says while there is no date.

### Tone

What a callout or a badge is about. One of `Note`, `Success`, `Warning`, `Danger`.

### Chart

Bars, lines and areas over one axis.

- `.stacked() -> Chart` Puts the bars on each other, and the areas on each other, for parts of a whole.
- `.range(range: RangeInclusive<f64>) -> Chart` The values at the ends of the axis, in place of round ones around the data.
- `.format(format: impl Fn(f64) -> String) -> Chart` Writes a value as `format` says, at the axis and where the values show: with a unit, say, or `2.5M`.
- `.el(&self) -> El` The chart for the page.
- `.set(&self, ui: &mut Ui, names: impl IntoIterator<Item = impl Into<String>>, series: impl IntoIterator<Item = Series>)` Shows other data.

### Series

A row of values in a `Chart`, with its name.

- `Series::bars(name: impl Into<String>, values: impl IntoIterator<Item = f64>) -> Series` A series of bars, for amounts to compare.
- `Series::line(name: impl Into<String>, values: impl IntoIterator<Item = f64>) -> Series` A line through the values, for what changes over time.
- `Series::area(name: impl Into<String>, values: impl IntoIterator<Item = f64>) -> Series` A line with a light fill under it.
- `.color(color: Color) -> Series` Draws the series in `color`, and not in that of its place among the others.

### Chat

The messages of a chat.

- `.on_top(f: impl FnMut(&mut Ui)) -> Chat` Calls `f` when the user comes near the oldest message, or when the messages do not fill the chat, for the app to add older ones with `Chat::add_older`.
- `.el(&self) -> El` The chat for the page.
- `.push(&self, ui: &mut Ui, message: ChatMessage)` Adds `message` at the end.
- `.add_older(&self, ui: &mut Ui, messages: impl IntoIterator<Item = ChatMessage>)` Adds `messages`, the oldest first, before those that are there.
- `.clear(&self, ui: &mut Ui)` Takes all messages away, for another chat in this place.
- `.set_typing(&self, ui: &mut Ui, words: &str)` Shows `words` under the messages, such as "Ada writes …", which a screen reader says too.
- `.scroll_to_end(&self, ui: &mut Ui)` Goes to the newest message.
- `.len(&self) -> usize` How many messages there are.
- `.is_empty(&self) -> bool` Whether there are no messages, so that the app can show an `Theme::empty_state` there.

### ChatMessage

A message of a `Chat`.

- `ChatMessage::own(words: impl Into<String>) -> ChatMessage` A message of the user, at the right.
- `ChatMessage::by(author: impl Into<String>, words: impl Into<String>) -> ChatMessage` A message of someone else, at the left, with the name of the `author` over it and their first letters beside it.
- `.time(words: impl Into<String>) -> ChatMessage` When it was written, such as "10:32", in small letters at its end.
- `.picture(picture: ImageId) -> ChatMessage` The picture of the author, in the place of the first letters.
- `.child(part: impl Fn() -> El) -> ChatMessage` Adds what `part` makes under the words: a picture, a file, some code, or a text that the app changes while the answer comes.

### ChatOptions

The words of a `Chat`, for an app in another language. Has `Default`.

- `.you: String` What a screen reader calls the author of the user's own messages.
- `.to_end: String` The name of the button that goes to the newest message.

### CodeColors

The colours of the parts of code.

- `.keyword: Color` Words of the language, such as `if`.
- `.string: Color` Strings and characters in quotes.
- `.number: Color` Numbers.
- `.comment: Color` Comments.
- `.name: Color` Names that are called, and names that start with a capital letter.
- `.added: Color` Lines a diff adds.
- `.removed: Color` Lines a diff removes.
- `CodeColors::light() -> CodeColors` Colours to read on a light page.
- `CodeColors::dark() -> CodeColors` Colours to read on a dark page.

### CodeEditor

An editor for code.

- `.options(options: CodeOptions) -> CodeEditor` Changes how the editor looks and what its keys do.
- `.on_change(f: impl FnMut(&mut Ui, CodeEditor)) -> CodeEditor` Calls `f` with the editor after each change of the code that the user makes.
- `.el(&self) -> El` The editor for the page.
- `.text(&self) -> String` The code, with a newline between the lines.
- `.set_text(&self, ui: &mut Ui, code: &str)` Replaces the code.
- `.line_count(&self) -> usize` How many lines the code has: at least one.
- `.line(&self, line: usize) -> String` The line `line`, counted from 0, without its newline.
- `.selection(&self) -> Range<CodePlace>` The selected part of the code.
- `.selected_text(&self) -> String` The selected code.
- `.select(&self, ui: &mut Ui, range: Range<CodePlace>)` Selects the code in `range`, with the caret at its end, and scrolls there.
- `.insert(&self, ui: &mut Ui, code: &str)` Puts `code` in the place of the selection, as one step that can be undone.
- `.undo(&self, ui: &mut Ui)` Takes the last step of the user or of `CodeEditor::insert` back.
- `.redo(&self, ui: &mut Ui)` Makes the last undone step again.
- `.focus(&self, ui: &mut Ui)` Gives the editor the keyboard.

### CodeOptions

How a `CodeEditor` looks and what its keys do. Has `Default`.

- `.line_numbers: bool` Whether the lines have numbers.
- `.read_only: bool` Whether the code can only be read, selected and copied.
- `.tab: usize` How many columns a tab is wide, and how many spaces the Tab key types.
- `.tabs: bool` Whether the Tab key types a tab, and not spaces.
- `.text_size: f32` The size of the letters, in logical pixels.
- `.font: Rc<str>` The font.
- `.colors: Option<CodeColors>` The colours of the code.

### CodePlace

A place in code: a line, and a byte in it, both counted from 0. Has `Default`.

- `.line: usize` The line, from 0.
- `.column: usize` The byte in the line, from 0.
- `CodePlace::new(line: usize, column: usize) -> CodePlace` The place at the byte `column` of the line `line`, both from 0.

### Diff

What changed between two texts.

- `.options(options: DiffOptions) -> Diff` Changes how it looks.
- `.el(&self) -> El` It for the page.
- `.set(&self, ui: &mut Ui, before: impl Into<String>, after: impl Into<String>)` Compares two other texts.
- `.changed_lines(&self) -> (usize, usize)` How many lines were removed, and how many were added.
- `.next_change(&self, ui: &mut Ui) -> bool` Selects the first line of the next change after the selection and scrolls there.
- `.previous_change(&self, ui: &mut Ui) -> bool` Selects the first line of the change before the selection and scrolls there.
- `.selected_text(&self) -> String` The selected lines, with a newline between them.

### DiffOptions

How a `Diff` looks. Has `Default`.

- `.side_by_side: bool` Whether the two texts are side by side, and not in one column with the removed lines above the added ones.
- `.line_numbers: bool` Whether the lines have numbers.
- `.context: usize` How many lines that did not change are shown around each change.
- `.folded: String` What the line in the place of the hidden ones says after their number.
- `.changed: [String; 2]` What a screen reader says before a removed line, and before an added one.
- `.tab: usize` How many columns a tab is wide.
- `.text_size: f32` The size of the letters, in logical pixels.
- `.font: Rc<str>` The font.
- `.colors: Option<CodeColors>` The colours of the code and of the changes.

### ColorOptions

What a panel for a colour has in it. Has `Default`.

- `.opacity: bool` Whether the user chooses the opacity too.
- `.ready: Vec<Color>` Ready colours, which a press takes.
- `.names: [String; 4]` The names that a screen reader says: of the area for the saturation and the brightness, of the hue, of the opacity and of the field for the code.

### Confirm

A question for `Theme::open_confirm`.

- `Confirm::new(title: &str, act: &str, run: impl FnOnce(&mut Ui)) -> Confirm` Asks `title`, such as "Delete 3 files?".
- `.words(words: &str) -> Confirm` Says more under the title, such as what cannot be taken back.
- `.cancel(cancel: &str) -> Confirm` The words of the button that does nothing, for an app in another language.
- `.danger() -> Confirm` Something is lost by it: its button has the danger colour, and Enter does nothing at first, since the other button has the focus.

### CropOptions

Which parts of a picture can be chosen with `Theme::picture_crop`, and its words. Has `Default`.

- `.aspect: Option<f32>` The width of the part for a height of 1, such as `16. / 9.`.
- `.round: bool` Shows the part as a circle, for the picture of a person.
- `.least: u32` The least width and height of the part, in pixels of the picture. 1 by default.
- `.by: String` The word in "1280 by 720".
- `.at: String` The word before the place of the part: "at".
- `.help: String` How to change the part, for screen readers: "The arrow keys move the part" and so on.

### Date

A day: a year, a month and a day of it, in the calendar that the world shares.

- `Date::MIN: Date` The first day that a `Date` can be.
- `Date::MAX: Date` The last day that a `Date` can be.
- `Date::new(year: i32, month: u8, day: u8) -> Option<Date>` The day `day` of `month`, both from 1, in `year`, from 1 to 9999.
- `Date::from_seconds(seconds: i64) -> Date` The day that holds the second `seconds` since the start of 1970.
- `.year() -> i32` The year.
- `.month() -> u8` The month, from 1 to 12.
- `.day() -> u8` The day of the month, from 1.
- `.weekday() -> u8` The day of the week: 0 for Monday, 6 for Sunday.
- `.plus_days(days: i64) -> Date` The day `days` later, or earlier for a negative number.
- `.plus_months(months: i32) -> Date` The same day `months` later, or earlier for a negative number, or the last day of a month that is shorter.

### DockLayout

Where the panels of a `Theme::dock` are, by their ids: one place with the panels behind each other as tabs, or places side by side or under each other, each with its share of the room.

- `DockLayout::Tabs { panels: Vec<String>, shown: usize }` Panels in one place, of which the one with the index `shown` shows.
- `DockLayout::Row(Vec<(f32, DockLayout)>)` Places side by side, each with its share.
- `DockLayout::Column(Vec<(f32, DockLayout)>)` Places under each other, each with its share.
- `DockLayout::tabs(ids: impl IntoIterator<Item = impl Into<String>>) -> DockLayout` One place with the panels `ids` as tabs, of which the first shows.
- `DockLayout::row(parts: impl IntoIterator<Item = (f32, DockLayout)>) -> DockLayout` `parts` side by side, each with its share of the width, such as 0.25.
- `DockLayout::column(parts: impl IntoIterator<Item = (f32, DockLayout)>) -> DockLayout` `parts` under each other, each with its share of the height.
- `.holds(&self, id: &str) -> bool` Whether the panel `id` is somewhere, or else closed.
- `.open(&mut self, id: &str)` Shows the panel `id` where it is.
- `.close(&mut self, id: &str)` Takes the panel `id` away, and its place when it was alone there.

### DockOptions

The words of a `Theme::dock`, for an app in another language. Has `Default`.

- `.moves: [String; 4]` The items in the menu of a tab that move its panel: to the left, to the right, up and down.
- `.close: String` The item that closes the panel.

### DockPanel

A panel of a `Theme::dock`.

- `DockPanel::new(id: impl Into<String>, title: impl Into<String>, content: impl Into<El>) -> DockPanel` A panel with `title` on its tab and `content` under that.
- `.closable() -> DockPanel` Gives the tab a cross that closes the panel.

### NoDockLayout

A text that is no `DockLayout`.

- `.at: usize` The byte at which it stops being one.

### DrawerSide

The edge of the window that a drawer comes from. One of `Left`, `Right`, `Bottom`.

### Reveal

How a text comes on the page. One of `Rise`, `Focus`, `Pop`, `Gather`.

### Field

A control with a label, made with `Theme::field`.

- `.hint(hint: &str) -> Field` Shows `hint` under the control while there is no error.
- `.error(error: impl Into<Value<Option<String>>>) -> Field` Marks the control as wrong while `error` is there, and shows its words in the danger colour in the place of the hint.

### FileAct

What the user wants to do with a file in a `Theme::file_row`. One of `Remove`, `Again`.

### FileDropOptions

What a `Theme::file_drop` says, and which files it takes. Has `Default`.

- `.title: String` What it asks for: "Drop files here, or press to choose" by default.
- `.words: String` More words under it, such as "PNG or JPG, up to 10 MB".
- `.extensions: Vec<String>` The extensions of the files that it takes, with or without the dot.
- `.kind: String` The name of these files in the dialog of the system, such as "Pictures".
- `.refused: String` What stands before the names of files that it does not take: "Not a file for this place:" by default.

### FileRowOptions

The words of a `Theme::file_row`. Has `Default`.

- `.waiting: String` What it says of a file that waits, and of one that is there.
- `.done: String` See `waiting`.
- `.remove: String` The names of its two buttons, before the name of the file: "Remove" and "Try again".
- `.again: String` See `remove`.

### FileState

How it goes with a file, for the `state` of a `Theme::file_row`.

- `FileState::Waiting` It has not begun.
- `FileState::Sending(f32)` So much of it has gone, from 0 to 1.
- `FileState::Done` It is there.
- `FileState::Failed(String)` It did not work, for this reason, such as "No connection".

### FlowItem

A name in a `Theme::flow_menu`, and what it opens.

- `FlowItem::new(name: impl Into<String>, content: impl Fn() -> El) -> FlowItem` A name that opens a panel with what `content` makes, each time anew.
- `FlowItem::links(name: impl Into<String>, links: impl IntoIterator<Item = FlowLink>) -> FlowItem` A name that opens a panel with links, in two columns from five on where the window has the room.
- `FlowItem::link(name: impl Into<String>, on_press: impl FnMut(&mut Ui)) -> FlowItem` A name that opens no panel, and calls `on_press` when it is pressed.

### FlowLink

A link in a panel of a `Theme::flow_menu`.

- `FlowLink::new(name: impl Into<String>, on_press: impl FnMut(&mut Ui)) -> FlowLink` A link with this name, which calls `on_press`.
- `.words(words: impl Into<String>) -> FlowLink` Says more about it, under its name.
- `.icon(icon: IconId) -> FlowLink` Puts an icon before it.

### Eyes

Two eyes that look where the pointer is, for a greeting, a field with a password or a page where nothing was found.

- `.el(&self) -> El` The eyes for the page, 52 by 24 px.
- `.look(&self, ui: &mut Ui)` Has them look at the pointer, or ahead when it is not over the window.
- `.blink(&self, ui: &mut Ui)` Has them blink once.

### PaceOptions

What a `Theme::pace_bar` and a `Theme::pace_ring` show beside the value. Has `Default`.

- `.pace: Option<f32>` The share that would be right by now, such as 0.5 in the middle of the month: a tick marks it.
- `.planned: f32` The share that is planned but not used yet, such as the bills to come: an outline after the fill.
- `.color: Option<Color>` Another colour for the fill than the accent of the theme.

### PulseLine

A line that values are written on as they come: the beat of a heart, the load of a computer or a sound.

- `.el(&self) -> El` The line for the page, as wide as its parent and 56 px high.
- `.push(&self, ui: &mut Ui, value: f32)` Writes `value` at the head of the line.

### RoutePlan

What a `Theme::route_map` draws, in logical pixels on a plane of the app's own, whose y goes down. Has `Default`.

- `.streets: Vec<(Vec<Point>, f32)>` The streets, each as the points that it goes through and its width.
- `.parks: Vec<Rect>` Parks and other green places.
- `.water: Vec<(Vec<Point>, f32)>` Rivers and lakes, each as the points that it goes through and its width.
- `.route: Vec<Point>` The way, from its start to its end.

### FlowRibbons

Ribbons between places, each as wide as the amount that goes there.

- `.color(name: impl Into<String>, color: Color) -> FlowRibbons` Draws the place `name` in `color`.
- `.format(format: impl Fn(f64) -> String) -> FlowRibbons` Writes an amount as `format` says, such as with a currency.
- `.still() -> FlowRibbons` Has no light run along the ribbons, so that they ask for no frame once they are there.
- `.el(&self) -> El` The ribbons for the page.
- `.set<A: Into<String>, B: Into<String>>(&self, ui: &mut Ui, flows: impl IntoIterator<Item = (A, B, f64)>)` Shows other flows.

### Globe

A globe with places on it, and light that flies between them.

- `.ways(ways: impl IntoIterator<Item = (usize, usize)>) -> Globe` Ways on which light flies again and again, each from one place to another by their numbers.
- `.color(color: Color) -> Globe` The colour of the places and of the light.
- `.spin(degrees: f32) -> Globe` How fast the globe turns by itself, in degrees a second to the east.
- `.facing(latitude: f64, longitude: f64) -> Globe` The latitude and the longitude that face the user at first.
- `.on_pick(f: impl FnMut(&mut Ui, usize)) -> Globe` Calls `f` with the number of a place that the user presses, or that is marked when they press Enter.
- `.el(&self) -> El` The globe for the page.
- `.send(&self, ui: &mut Ui, from: usize, to: usize)` Has a light fly from the place `from` to the place `to` once, for something that happened now.
- `.turn_to(&self, ui: &mut Ui, place: usize)` Turns the globe until the place `place` faces the user.
- `.set(&self, ui: &mut Ui, places: impl IntoIterator<Item = GlobePlace>, ways: impl IntoIterator<Item = (usize, usize)>)` Shows other places and other ways between them.

### GlobePlace

A place on a `Globe`.

- `GlobePlace::new(name: impl Into<String>, latitude: f64, longitude: f64) -> GlobePlace` A place with its name, which shows at the pointer, and where it is in degrees: `latitude` to the north and `longitude` to the east.
- `.note(note: impl Into<String>) -> GlobePlace` Words that show after the name, such as how many are there.
- `.size(size: f32) -> GlobePlace` How large its dot is: 1 is the usual size, and one from 1.5 on has a light around it.
- `.color(color: Color) -> GlobePlace` Draws the place, and the light that starts from it, in `color` and not in that of the globe.

### Notice

A notification of a `NoticePile`.

- `.key: u64` The app's number for it.
- `.title: String` What it says first.
- `.words: String` More about it, on up to two lines.
- `.time: String` When it came, in a word or two.
- `Notice::new(key: u64, title: impl Into<String>) -> Notice` A notification with the app's number and its title, such as "Ada sent a photo".
- `.words(words: impl Into<String>) -> Notice` More about it under the title.
- `.time(time: impl Into<String>) -> Notice` When it came, such as "now" or "2 min".
- `.icon(icon: IconId, color: Color) -> Notice` An icon before the words, on a square of `color`.
- `.picture(picture: ImageId) -> Notice` A picture before the words, such as that of who sent it.

### NoticeOptions

The words of a `NoticePile`, for an app in another language. Has `Default`.

- `.name: String` What a screen reader calls the pile.
- `.clear: String` The button that takes all away.
- `.remove: String` The name of the button that takes one away.

### NoticePile

A pile of notifications.

- `.on_remove(f: impl FnMut(&mut Ui, &NoticePile, u64)) -> NoticePile` Calls `f` with the pile and the key of each notification that the user takes away.
- `.el(&self) -> El` The pile for the page, as wide as its parent and as high as what shows of it.
- `.push(&self, ui: &mut Ui, notice: Notice)` Puts a notification on top of the others.
- `.remove(&self, ui: &mut Ui, key: u64)` Takes the notification with this key away.
- `.clear(&self, ui: &mut Ui)` Takes all away.
- `.keys(&self) -> Vec<u64>` The keys of those that are there, the latest first.
- `.is_open(&self) -> bool` Whether they lie side by side as a list, and not on each other.
- `.set_open(&self, ui: &mut Ui, is_open: bool)` Spreads them to a list, or puts them on each other again.

### Picture

A picture for `Theme::picture_grid` and `Theme::open_pictures`.

- `Picture::new(image: ImageId, name: impl Into<String>) -> Picture` The picture `image`, which `Ui::add_image` has given.
- `.words(words: impl Into<String>) -> Picture` A second line under the name, such as where and when it was taken.
- `.small(image: ImageId) -> Picture` The image to show in the grid, for a picture that is too large to be drawn small.
- `.at(slot: &Slot) -> Picture` The element that shows the picture on the page.

### PictureOptions

How the pictures of a `Theme::picture_grid` lie, and the words of its viewer, to be said in the language of the app. Has `Default`.

- `.side: f32` The least width of a small picture.
- `.wall: bool` Whether they hang as photos on a wall: in columns, each as high as its shape makes it.
- `.of: String` The word in "3 of 12".
- `.close: String` What a screen reader says of the buttons.
- `.next: String` The button to the next picture.
- `.back: String` The button to the picture before.
- `.closer: String` The button that zooms in.
- `.farther: String` The button that zooms out.
- `.whole: String` The button that shows the whole picture again.

### GraphLayout

Where the nodes of a `Theme::node_graph` are, and the links between them: plain data, for the app to store. Has `Default`.

- `.places: Vec<(u64, Point)>` The ids of the nodes, each with the place of its top left corner, in logical pixels on a ground without an end.
- `.links: Vec<GraphLink>` The links.
- `GraphLayout::new(places: impl IntoIterator<Item = (u64, Point)>) -> GraphLayout` A layout with the nodes at their places, and without links.
- `.links(links: impl IntoIterator<Item = GraphLink>) -> GraphLayout` Adds links to it.
- `.place(&self, id: u64) -> Option<Point>` Where the node `id` is, if it is there.
- `.put(&mut self, id: u64, at: Point)` Puts the node `id` somewhere, also one that was not there.
- `.remove(&mut self, id: u64)` Takes the node `id` away, with its links.

### GraphLink

A link from an output of one node to an input of another one, in a `GraphLayout`.

- `.from: u64` The id of the node that it comes from.
- `.output: usize` Which output of that, counted from 0 at the top.
- `.to: u64` The id of the node that it goes to.
- `.input: usize` Which input of that, counted from 0 at the top.
- `GraphLink::new(from: u64, to: u64) -> GraphLink` A link from the first output of the node `from` to the first input of the node `to`.
- `.output(output: usize) -> GraphLink` The same from another output, counted from 0.
- `.input(input: usize) -> GraphLink` The same to another input, counted from 0.

### GraphNode

A node of a `Theme::node_graph`.

- `GraphNode::new(id: u64, name: impl Into<String>, content: impl Into<El>) -> GraphNode` A node with `content` on it, one input at its left and one output at its right.
- `.inputs(count: usize) -> GraphNode` How many inputs it has, under each other at its left: 0 for one that only gives.
- `.outputs(count: usize) -> GraphNode` How many outputs it has, under each other at its right: 0 for one that only takes.
- `.fill(color: Color) -> GraphNode` Fills it with another colour than the surface of the theme.
- `.removable() -> GraphNode` Lets the user take it away, with Delete or by its menu.
- `.flows(flows: bool) -> GraphNode` Has light run along the links that leave it, while something goes through them.
- `.on_open(f: impl FnMut(&mut Ui)) -> GraphNode` Calls `f` when the user opens the node, by a click or with Enter.

### GraphOptions

The words in the menu of a node of a `Theme::node_graph`, for an app in another language. Has `Default`.

- `.connect: String` The item that has the nodes under it to which a link can go.
- `.disconnect: String` The item that has the links under it that can be taken away.
- `.remove: String` The item that takes the node away.
- `.show_all: String` The item that shows all the nodes.

### PlanSpan

The days that a task of a `Theme::day_plan` takes: plain data, for the app to store.

- `.task: u64` The id of the task.
- `.first: Date` Its first day.
- `.last: Date` Its last day, which is the first one for a task of one day.
- `PlanSpan::new(task: u64, first: Date, days: u32) -> PlanSpan` The task `task` from the day `first` on, for a number of days, at least one.
- `.days(&self) -> u32` How many days it takes.

### PlanTask

A task of a `Theme::day_plan`, with a row of its own.

- `PlanTask::new(id: u64, name: impl Into<String>) -> PlanTask` A task.
- `.color(color: Color) -> PlanTask` Gives its bar another colour than the accent of the theme.
- `.after(id: u64) -> PlanTask` Says that it begins only after the task `id` has ended.
- `.done(share: f32) -> PlanTask` Shows how much of it is done, from 0 to 1.
- `.on_open(f: impl FnMut(&mut Ui)) -> PlanTask` Calls `f` when the user opens the task, by a click on its bar or with Enter.

### RangeOptions

What a `Theme::range_slider` says of its knobs, and what it shows over its track. Has `Default`.

- `.names: [String; 2]` The names of the two knobs, which a screen reader says: "From" and "To" by default.
- `.bars: Vec<f32>` How many things there are in each part of the track, from left to right, such as homes at a price.
- `.step: f32` How far an arrow key moves a knob: 0.05 by default.

### Rolyn

The look of the finance app Rolyn, in one of its six colours. One of `Sapphire`, `Lagoon`, `Meadow`, `Heather`, `Saffron`, `Graphite`.

- `Rolyn::ALL: [Rolyn; 6]` All six, for a list to choose from.
- `.name() -> &str` The name of the colour, such as "Sapphire".
- `.light() -> Theme` The look by day: white cards on a light grey page.
- `.dark() -> Theme` The look by night: near-black cards on black.

### ScheduleAct

What the user did on a `Theme::week_schedule`.

- `ScheduleAct::Open(usize)` Pressed the event, or Enter on it.
- `ScheduleAct::Change(usize, ScheduleEvent)` Moved the event or changed its length.
- `ScheduleAct::Add(ScheduleEvent)` Pulled over free time, or pressed twice there.
- `ScheduleAct::Remove(usize)` Pressed Delete on the event.

### ScheduleEvent

An event of a `Theme::week_schedule`: a meeting, a lesson, a shift.

- `.name: String` What it is.
- `.words: String` More about it, such as where it is.
- `.day: Date` The day that it is on.
- `.from: Time` When it begins.
- `.to: Time` When it ends.
- `.tint: Option<Color>` Its colour, or that of the theme's accent.
- `ScheduleEvent::new(name: impl Into<String>, day: Date, from: Time, to: Time) -> ScheduleEvent` An event on this day, from one time to another.
- `.words(words: impl Into<String>) -> ScheduleEvent` More about it, such as where it is.
- `.tint(tint: Color) -> ScheduleEvent` Gives it a colour of its own.

### ScheduleOptions

The hours and the words of a `Theme::week_schedule`. Has `Default`.

- `.calendar: CalendarOptions` The names of the days and the months, and the day of today, which is marked.
- `.days: usize` How many days it shows, 7 by default.
- `.now: Option<Time>` The time now.
- `.hour: f32` The height of an hour, 52 by default.
- `.first_hour: u8` The hour at the top at first, 8 by default.
- `.step: u8` The minutes that an event moves by, 15 by default.
- `.changes: bool` Whether the user can move, add and take away events.
- `.halves: Option<[String; 2]>` What stands after the hours before noon and after it, such as "AM" and "PM", which then go from 12 to 11 twice.
- `.to: String` The word between two times, for screen readers: "to".
- `.lifted: String` What a screen reader says before the time of an event that is lifted: "Lifted".
- `.help: String` How to move an event, for screen readers: "Press Space to lift it, the arrow keys to move it" and so on.

### SearchOptions

The words of a `Theme::search_field`. Has `Default`.

- `.placeholder: String` What it says while it is empty, which is its name for a screen reader too: "Search".
- `.clear: String` What a screen reader calls the cross: "Clear".
- `.key: Option<Key>` The key that brings the user here.
- `.field: Slot` The slot that gets the text input.

### Setting

A setting on a `SettingsPage`: a title with the control that changes it.

- `Setting::new(title: impl Into<String>, control: impl Into<El>) -> Setting` A setting with `title` at the left and `control` at the right, such as a switch or a select.
- `.hint(hint: impl Into<String>) -> Setting` Words under the title that say more about the setting.
- `.keywords(words: impl Into<String>) -> Setting` More words that the search finds the setting by.
- `.wide() -> Setting` Puts the control under the words, as wide as the page, such as a text area or a list.

### SettingsOptions

The words of `Theme::settings`, for an app in another language. Has `Default`.

- `.search: String` What the empty search field says.
- `.nothing: [String; 2]` What stands there when the search finds nothing: a title, and what to do.

### SettingsPage

A page of `Theme::settings`: groups of settings under a title.

- `SettingsPage::new(title: impl Into<String>) -> SettingsPage` A page with `title`, which has no settings yet.
- `.icon(icon: IconId) -> SettingsPage` The icon before the title in the list of the pages.
- `.group(title: impl Into<String>, settings: impl IntoIterator<Item = Setting>) -> SettingsPage` Adds a group of `settings` in one box, with `title` over it.

### ShortcutOptions

The words of a shortcut field. Has `Default`.

- `.empty: String` What the field says while there is no shortcut.
- `.waiting: String` What it says while it waits for the keys.

### Work

How the work of a `Theme::work_button` goes. One of `Idle`, `Busy`, `Done`, `Failed`.

### SidebarItem

A place in a `Theme::sidebar`.

- `SidebarItem::new(title: impl Into<String>) -> SidebarItem` A place with `title`.
- `.icon(icon: IconId) -> SidebarItem` The icon before the title.
- `.badge(words: impl Into<String>) -> SidebarItem` A word or a count at the right, such as "12".
- `.section(title: impl Into<String>) -> SidebarItem` Starts a new part of the sidebar with this place, with `title` over it.

### StripOptions

The words of a `Theme::tab_strip`. Has `Default`.

- `.add: Option<String>` What a screen reader calls the button that asks for a new tab: "New tab".
- `.close: String` What a screen reader calls the cross: "Close".
- `.changed: String` What a screen reader says of a tab with changes: "Not saved".

### StripTab

A tab of a `Theme::tab_strip`.

- `StripTab::new(name: impl Into<String>) -> StripTab` A tab with `name` on it, which is cut when it is long.
- `.icon(icon: IconId) -> StripTab` Puts a picture before the name.
- `.hint(hint: impl Into<String>) -> StripTab` Shows more in a tooltip, such as the whole path of a file.
- `.changed(changed: bool) -> StripTab` Shows whether it has changes that are not saved: a dot in the place of the cross, until the pointer comes.
- `.pinned(pinned: bool) -> StripTab` Keeps it open: it has no cross, and it moves only among the other pinned ones.

### TabAct

What the user did on a `Theme::tab_strip`.

- `TabAct::Open(usize)` Chose the tab.
- `TabAct::Close(usize)` Asked to close the tab.
- `TabAct::Move { from: usize, to: usize }` Moved the tab to the place `to` that it has afterwards.
- `TabAct::Add` Asked for a new tab.
- `TabAct::Menu(usize, Point)` Pressed the right button on the tab at this point of the window, for `Theme::open_menu`.
- `.apply<T>(&self, tabs: &mut Vec<T>, chosen: &mut usize)` Does it to the app's own list of what is open, and to the place of the chosen one in that.

### Column

A column of a `Table`: its title, its width and the side its cells keep to.

- `Column::new(title: impl Into<String>, width: f32) -> Column` A column with `title`, `width` logical pixels wide at first, whose cells start at the left.
- `.right() -> Column` Lets the cells end at the right, with digits of one width: for numbers.

### Table

Rows of cells under titles.

- `.on_select(f: impl FnMut(&mut Ui, usize)) -> Table` Calls `f` with the row that the user selects, by a press or with the arrow keys.
- `.on_select_rows(f: impl FnMut(&mut Ui, Vec<usize>)) -> Table` Lets the user select several rows, and calls `f` with all that are selected, from the top down, when other ones are.
- `.on_move(f: impl FnMut(&mut Ui, Vec<usize>, usize)) -> Table` Lets the user put the selected rows in another place: by a drag, with a line where they go, or with Option (Alt) and Up or Down.
- `.icon(column: usize, icon: impl Fn(usize) -> Option<IconId>) -> Table` Puts an icon before the words of each cell of `column`, such as one for the kind of a file.
- `.on_open(f: impl FnMut(&mut Ui, usize)) -> Table` Calls `f` with the row that the user opens, by a double press or with Enter.
- `.on_sort(f: impl FnMut(&mut Ui, usize, bool)) -> Table` Lets a press on a title sort the rows.
- `.el(&self) -> El` The table for the page.
- `.refresh(&self, ui: &mut Ui, count: usize)` Shows the data again: there are `count` rows now.
- `.selected(&self) -> Option<usize>` The selected row.
- `.selected_rows(&self) -> Vec<usize>` The selected rows, from the top down.
- `.select_rows(&self, ui: &mut Ui, rows: impl IntoIterator<Item = usize>)` Selects `rows` and no other ones, and scrolls to the first of them.
- `.select(&self, ui: &mut Ui, row: Option<usize>)` Selects `row` and scrolls it into view, or selects none.

### Tile

A tile of `Theme::tiles`.

- `Tile::new(name: impl Into<String>, child: impl Into<El>) -> Tile` A tile with `child` on it under its `name`.
- `.beside(el: impl Into<El>) -> Tile` Puts `el` at the right of the name, such as a number or a button.
- `.least(columns: usize, rows: usize) -> Tile` The least columns and rows that the user can make it, 2 and 2 by default.

### TileOptions

The grid of `Theme::tiles` and its words, to be said in the language of the app. Has `Default`.

- `.columns: usize` How many columns the grid has, 12 by default.
- `.width: f32` The least width of a column, 40 by default.
- `.height: f32` The height of a row, 56 by default.
- `.gap: f32` The room between two tiles, 12 by default.
- `.column: String` The word in "Column 2".
- `.row: String` The word in "row 1".
- `.by: String` The word in "4 by 3", for the columns and the rows of a tile.
- `.lifted: String` What a screen reader says before the place of a tile that is lifted: "Lifted".
- `.help: String` How to move a tile, for screen readers: "Press Space to lift it, the arrow keys to move it" and so on.

### TilePlace

Where a tile of `Theme::tiles` is on the grid, and how many of its columns and rows it takes. Has `Default`.

- `.column: usize` The first column, counted from 0.
- `.row: usize` The first row, counted from 0.
- `.columns: usize` How many columns it is wide.
- `.rows: usize` How many rows it is high.
- `TilePlace::new(column: usize, row: usize, columns: usize, rows: usize) -> TilePlace` A place at `column` and `row`, so many `columns` wide and `rows` high.

### Time

A time of the day: an hour, a minute and a second.

- `Time::MIN: Time` The first second of a day, 00:00.
- `Time::MAX: Time` The last second of a day, 23:59:59.
- `Time::new(hour: u8, minute: u8, second: u8) -> Option<Time>` The time `hour`:`minute`:`second`, with the hour from 0 to 23.
- `Time::from_seconds(seconds: i64) -> Time` The time at the second `seconds` since the start of 1970, or since any other midnight.
- `.hour() -> u8` The hour, from 0 to 23.
- `.minute() -> u8` The minute, from 0 to 59.
- `.second() -> u8` The second, from 0 to 59.
- `.seconds() -> u32` The seconds since midnight.

### TimeOptions

How a time field shows a time, and the times that it takes. Has `Default`.

- `.twelve_hours: bool` Whether the hours go from 12 to 11 twice, with one of `halves` after them.
- `.seconds: bool` Whether the seconds have a place.
- `.first: Option<Time>` The first time that the user can give.
- `.last: Option<Time>` The last time that the user can give.
- `.halves: [String; 2]` The names of the halves of the day.

### TimelineItem

Something that happened, or is to happen, in a `Theme::timeline`.

- `TimelineItem::new(title: impl Into<String>) -> TimelineItem` An item with this title.
- `.time(time: impl Into<String>) -> TimelineItem` When it is, such as "14:20" or "Yesterday".
- `.words(words: impl Into<String>) -> TimelineItem` A few words under the title.
- `.child(child: impl Into<El>) -> TimelineItem` What stands under the words, such as a picture or a button.

### Toast

A message for `Toasts::add`: what it says, and how long it stays.

- `Toast::new(title: impl Into<String>) -> Toast` A message that says `title`.
- `.words(words: impl Into<String>) -> Toast` More words under the title, in the muted colour.
- `.tone(tone: Tone) -> Toast` Puts the sign of `tone` before it, such as a check mark for `Tone::Success`.
- `.action(word: impl Into<String>, run: impl FnOnce(&mut Ui)) -> Toast` A button with this `word` at its end, such as "Undo".
- `.stays() -> Toast` Keeps it until the user presses it, for what must not be missed.

### ToastTask

The message of something that goes on, which `Toasts::task` shows.

- `.say(&self, ui: &mut Ui, words: &str)` Shows `words` under the title, such as "2 of 3".
- `.end(&self, ui: &mut Ui, toast: Toast)` Ends the task: `toast` takes the place of its message, and goes as any other one does.

### Toasts

Shows short messages in the bottom right corner, such as "Saved".

- `.set_theme(&self, theme: &Theme)` Gives the messages to come the look of `theme`, such as when the app goes from light to dark.
- `.show(&self, ui: &mut Ui, message: &str)` Shows `message` for five seconds.
- `.show_with(&self, ui: &mut Ui, message: &str, word: &str, run: impl FnOnce(&mut Ui))` Shows `message` for ten seconds with a `word` to press after it, such as "Undo".
- `.add(&self, ui: &mut Ui, toast: Toast)` Shows `toast`, which may have a sign, a title with words under it and a button.
- `.task(&self, ui: &mut Ui, title: &str) -> ToastTask` Shows a message with a spinner for something that goes on, such as an upload.

### Tool

A tool of a `Theme::tool_row`: an item of a menu, which stands in the row as a button while there is room.

- `Tool::new(item: MenuItem) -> Tool` A tool that does what `item` does, with its title as the words on the button.
- `.icon(icon: IconId) -> Tool` Shows a picture in place of the title, which is then in a tooltip with the key of the item.

### TourOptions

The words on the buttons of a `Theme::open_tour`. Has `Default`.

- `.next: String` Goes on: "Next".
- `.back: String` Goes back: "Back".
- `.done: String` Ends the tour at its last step: "Done".
- `.skip: String` Ends it before that: "Skip".
- `.of: String` What a screen reader says between the number of a step and the count of them: "of", as in "2 of 5".

### TourStep

A step of a `Theme::open_tour`: a title, a few words, and the part of the page that they are about.

- `TourStep::new(title: impl Into<String>) -> TourStep` A step with this title in the middle of the window, which is about no part of the page, such as the first one.
- `.at(slot: &Slot) -> TourStep` Lights the element with this slot.
- `.words(words: impl Into<String>) -> TourStep` What to say of it.

### Tree

Items under items.

- `.on_select(f: impl FnMut(&mut Ui, usize)) -> Tree` Calls `f` with the id of the item that the user selects, by a press or with the arrow keys.
- `.on_select_items(f: impl FnMut(&mut Ui, Vec<usize>)) -> Tree` Lets the user select several items, and calls `f` with the ids of all that are selected, from the top down, when other ones are, also when an item that holds some is closed and selected instead of them.
- `.on_move(f: impl FnMut(&mut Ui, Vec<usize>, TreePlace)) -> Tree` Lets the user put the selected items in another place: by a drag, with a line or a frame where they go, or with Option (Alt) and Up or Down among those beside them.
- `.on_open(f: impl FnMut(&mut Ui, usize)) -> Tree` Calls `f` with the id of the item that the user opens, by a double press or with Enter, when it holds no others.
- `.el(&self) -> El` The tree for the page.
- `.set_items(&self, ui: &mut Ui, items: impl IntoIterator<Item = TreeItem>)` Shows other items.
- `.selected(&self) -> Option<usize>` The id of the selected item.
- `.selected_items(&self) -> Vec<usize>` The ids of the selected items, from the top down.
- `.select_items(&self, ui: &mut Ui, ids: impl IntoIterator<Item = usize>)` Selects the items `ids` and no other ones, opens those that hold them and scrolls to the first of them.
- `.select(&self, ui: &mut Ui, id: Option<usize>)` Selects the item `id`, opens those that hold it and scrolls it into view, or selects none.

### TreeItem

An item of a `Tree`, with the items under it. Has `Default`.

- `TreeItem::new(id: usize, label: impl Into<String>) -> TreeItem` An item with `label`.
- `.child(item: TreeItem) -> TreeItem` Puts `item` under this one, after those that are there.
- `.children(items: impl IntoIterator<Item = TreeItem>) -> TreeItem` Puts `items` under this one, after those that are there.
- `.icon(icon: IconId) -> TreeItem` Puts an icon before the label.
- `.folder() -> TreeItem` Makes it an item that can hold others also while nothing is under it: it has an arrow, and the user can put items into it, see `Tree::on_move`.
- `.open() -> TreeItem` Shows what is under the item from the start.

### TreePlace

Where the user puts items of a `Tree`, by the id of another item: see `Tree::on_move`.

- `TreePlace::Before(usize)` Above the item, under what holds that.
- `TreePlace::After(usize)` Below the item and all that is under it, under what holds that.
- `TreePlace::Into(usize)` Under the item, after those that are there.

### WindowBarOptions

The buttons and the words of a `Theme::window_bar`. Has `Default`.

- `.buttons: bool` Whether the bar has buttons to minimize, maximize and close the window at its right.
- `.minimize: String` What a screen reader calls the button that minimizes.
- `.maximize: String` What it calls the one that maximizes.
- `.restore: String` What it calls that one while the window is maximized.
- `.close: String` What it calls the one that closes.

## organza-shaders

Moving backgrounds for `El::bg_shader`.

- `satin() -> ShaderFill` Satin in slow folds, with light that runs over it.
- `borealis() -> ShaderFill` Curtains of light over a night sky.
- `bloom() -> ShaderFill` Four colours that flow into each other like ink in water, and make room for the pointer.
- `pond() -> ShaderFill` A field of dots that waves run through, and that swells around the pointer.
- `skylight() -> ShaderFill` Shafts of light that fall from above, with dust in them, and lean to the pointer.
- `drift() -> ShaderFill` A flight among the stars, with a nebula behind them, that leans with the pointer.
- `mercury() -> ShaderFill` Liquid metal that mirrors a room of soft lamps, and dents under the pointer.
- `terrain() -> ShaderFill` The lines of a map of hills that slowly change, and rise under the pointer.
- `strings() -> ShaderFill` Threads of light that swing together and pass over each other, and that the pointer plucks.
- `dune() -> ShaderFill` Hills of sand one behind the other, each lit along its ridge, with the grain of a film.
- `lagoon() -> ShaderFill` Sunlight on the floor of shallow water, where the pointer makes rings.
- `mosaic() -> ShaderFill` Small tiles that light up as clouds pass under them, and around the pointer.
- `bead() -> ShaderFill` A ball of glass in which four colours flow, with its light around it, on a clear ground: for the face of something that listens and speaks, such as the `voice_bead` of `organza-widgets`.
- `all() -> [(&str, ShaderFill); 12]` Each of the backgrounds, with its name.

## organza-desktop

The window on macOS, Windows and Linux, and `Headless`, which draws without one.

- `dark_appearance() -> bool` Whether the system shows dark windows.
- `load_image_covering(path: &Path, width: u32, height: u32) -> Result<Image>` Decodes an image file to fill a box.
- `on_main(f: impl FnOnce(&mut Ui) + Send)` Runs `f` on the window's thread with the window's Ui, and wakes the window so the change is drawn.
- `on_window(window: WindowId, f: impl FnOnce(&mut Ui) + Send)` Runs `f` on the page of `window`, as `on_main` does on that of the first one.
- `run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> !` Opens the window and runs the application until it closes.

### Headless

An app with no window.

- `Headless::new(options: &WindowOptions, scale: f64, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> Result<Headless>` An app of the size in `options`, at `scale`, that shapes its text with the system's fonts and the fonts in `options`.
- `Headless::with_text(options: &WindowOptions, scale: f64, text: impl FnOnce(&Renderer) -> Box<dyn TextBackend>, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> Result<Headless>` Like `Headless::new`, but the text is shaped by the backend that `text` makes from the renderer, such as one with only the fonts an app ships.
- `.ui(&mut self) -> &mut Ui` The app's Ui, to read it or change it between frames, as a test does.
- `.key(&mut self, key: &Key) -> bool` Gives a key press to the Ui, then to the app's `App::key`, and when neither uses it, runs the enabled menu item whose shortcut it is.
- `.frame(&mut self)` Runs one application frame, at the next step of 60 Hz.
- `.draw(&mut self) -> Result<()>` Draws the current state on the GPU into a kept texture and waits for the GPU to finish, reading nothing back: what a window's frame costs the GPU, without the present.
- `.turn(&mut self, now: Instant) -> Result<bool>` Runs one turn of a window's display at `now` and draws the page into a texture if something changed, as a window does: a benchmark that holds a scene calls it at the rate of a display.
- `.step(&mut self, now: Instant) -> Result<Turn>` Does what a window does at `now`: runs the app's frame when one is due, and draws the page into a texture if something changed.
- `.close(&mut self)` Runs the app's `App::closing`, as a window does before it closes.
- `.trim(&mut self, how: Trim)` Gives memory back, as a window does by itself: at rest with `organza::Trim::Idle`, hidden with `organza::Trim::Hidden`.
- `.pixels(&mut self) -> Result<Vec<u8>>` Draws the current state, including changes made since the last frame, and returns its pixels: BGRA, premultiplied, rows packed, top first.
- `.save(&mut self, path: &Path) -> Result<()>` Draws the current state, as `Headless::pixels` does, and writes it to `path` as a PNG.

## organza-markdown

Markdown as selectable text.

- `markdown(source: &str, style: &MarkdownStyle) -> El` `source` drawn as Markdown, for a text that does not change.

### MarkdownStyle

The colours, fonts and sizes that Markdown is drawn with.

- `.text: Color` Text.
- `.muted: Color` Quotes, list marks and the language of a code block.
- `.link: Color` Links.
- `.code_bg: Color` The fill behind code.
- `.border: Color` The borders of code blocks and tables, rules, and the bar of a quote.
- `.hover: Color` The fill of the copy button under the pointer.
- `.code: CodeColors` The colours of the parts of code.
- `.mono: Rc<str>` The font of code: Menlo on macOS, Consolas on Windows and DejaVu Sans Mono elsewhere.
- `.size: f32` The size of the text, in logical pixels.
- `.line_height: f32` The height of a line of text, in logical pixels.
- `.copy_label: Option<Rc<str>>` The label of the copy button on a code block, or None for no button.
- `.on_link: Option<Rc<dyn Fn(&mut Ui, &str)>>` Called with the address of a link that was clicked.
- `MarkdownStyle::new(theme: &Theme) -> MarkdownStyle` The style that goes with `theme`.
- `.on_link(f: impl Fn(&mut Ui, &str)) -> MarkdownStyle` Calls `f` with the address of each link that is clicked.

### MarkdownView

Markdown whose source changes.

- `MarkdownView::new(style: MarkdownStyle) -> MarkdownView` A view with nothing drawn yet.
- `.build(&mut self, source: &str) -> El` The element that shows `source`.
- `.set(&mut self, ui: &mut Ui, source: &str)` Shows `source`.
- `.node(&self) -> Option<NodeId>` The node that holds the text, once it is in a page.

## organza-terminal

A terminal, with a program that runs in it or with what the app feeds it.

- `shell() -> Command` The shell of the user, as a terminal of the system starts it: in the folder of the user, and on macOS as the first one of a login, which sets the variables that apps do not have there.

### TerminalColors

The colours of a `Terminal`.

- `.text: Color` Text without a colour of its own.
- `.background: Color` What is behind it.
- `.caret: Color` The caret.
- `.selection: Color` What is behind selected text.
- `.named: [Color; 16]` The sixteen that programs ask for by number: black, red, green, yellow, blue, magenta, cyan and white, and then the brighter ones of the same names.
- `TerminalColors::of(theme: &Theme) -> TerminalColors` The colours for a terminal on a page with `theme`: dark when its surface is dark.

### Terminal

A terminal.

- `Terminal::new(theme: &Theme) -> Terminal` A terminal without a program.
- `Terminal::run(theme: &Theme, command: Command) -> Terminal` A terminal in which `command` runs.
- `.options(options: TerminalOptions) -> Terminal` Changes how the terminal looks and what it keeps.
- `.on_title(f: impl FnMut(&mut Ui, String)) -> Terminal` Calls `f` when the program names what it does, such as a file or a folder.
- `.on_bell(f: impl FnMut(&mut Ui, ())) -> Terminal` Calls `f` when the program rings the bell of the terminal, which makes no sound by itself.
- `.on_exit(f: impl FnMut(&mut Ui, Result<ExitStatus>)) -> Terminal` Calls `f` when the program has ended, or with an error when it could not start.
- `.on_input(f: impl FnMut(&mut Ui, Vec<u8>)) -> Terminal` Calls `f` with what is typed into a terminal without a program, as the bytes that a program would get.
- `.on_resize(f: impl FnMut(&mut Ui, (usize, usize))) -> Terminal` Calls `f` with the number of columns and rows when the terminal gets another size.
- `.on_key(f: impl FnMut(&mut Ui, &Terminal, &Key) -> bool) -> Terminal` Calls `f` with each key before the program gets it.
- `.el(&self) -> El` The terminal for the page.
- `.feed(&self, ui: &mut Ui, bytes: impl AsRef<[u8]>)` Writes `bytes` on the terminal, as the output of a program.
- `.send(&self, ui: &mut Ui, bytes: impl Into<Vec<u8>>)` Gives `bytes` to the program as if they were typed.
- `.paste(&self, ui: &mut Ui, text: &str)` Pastes `text`, as the key for it does with the clipboard.
- `.text(&self) -> String` All the text, with a newline between the lines.
- `.selected_text(&self) -> String` The selected text.
- `.clear(&self, ui: &mut Ui)` Forgets the rows that scrolled away.
- `.title(&self) -> String` What the program last named itself.
- `.size(&self) -> (usize, usize)` The number of columns and rows.
- `.is_running(&self) -> bool` Whether the program runs, or will once the terminal is on the page.
- `.waits_for_command(&self) -> bool` Whether the shell waits for a command of which nothing is typed yet.
- `.runs_program(&self) -> bool` Whether the shell runs a program, which would end with the terminal.
- `.go_to_folder(&self, ui: &mut Ui, folder: &Path) -> bool` Has the shell go to `folder`, as if the user had typed that, and returns whether it was told to.
- `.focus(&self, ui: &mut Ui)` Gives the terminal the keyboard.

### TerminalOptions

How a terminal looks and what it keeps. Has `Default`.

- `.scrollback: usize` How many rows are kept that scrolled away.
- `.text_size: f32` The size of the letters, in logical pixels.
- `.font: Rc<str>` The font.
- `.colors: Option<TerminalColors>` The colours.
- `.option_is_alt: bool` Whether Option on macOS works as the Alt key of programs, and types no letters such as `ø`.

## organza-devtools

The inspector of a running app, and what lets an agent use it. For debug builds.

- `run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> !` Opens the window and runs the application until it closes, as `organza_desktop::run` does.


