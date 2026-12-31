# Organza design

Organza is a native GPU UI framework in Rust. The goal is a smaller CPU cost per
frame than GPUI and GPUI Fast on the same screens, with fewer dependencies and
no unsafe code in the core.

## Why GPUI spends CPU every frame

GPUI is a hybrid immediate-mode framework. A view that notifies is rendered
again: GPUI builds new elements, lays them out with Taffy, paints them into a
new scene, sorts the scene and sends it to the GPU. GPUI Fast adds retained
views and cached scroll tiles, which cut 73-88% of that cost. Both still build
and paint something on every frame where anything changes.

## What Organza does instead

1. **Retained tree, no rebuild.** The application builds nodes once and
   changes them with setters (`set_text`, `set_bg`, `set_opacity`). Nothing is
   rebuilt or diffed.
2. **Two kinds of change.** A paint change (colour, opacity) patches the
   node's GPU instances in place. A layout change (size, text, children)
   marks the node for layout. The next layout asks the marked node the same
   questions its parent asked, and goes up to the parent only while the
   answers change (see Layout engine).
3. **Layers.** The children of a scroll container or of a node marked
   `.layer()` are encoded into their own instance buffer. The parent layer
   only stores where the child layer goes. Scrolling changes a transform at
   draw time: no layout, no encoding, no upload. The instances are placed
   from the layer's *base*, a multiple of 65,536 px at most two such steps above the
   scroll offset, so their coordinates stay small, and exact, however far down
   the content is. A scroll that leaves these two steps encodes the layer again.
   Opacity works the same way as a scroll.
   A node whose opacity changes becomes a *fade group* when what is drawn
   below it is large: 32 or more, where a node counts 1, its text its bytes
   and a canvas 32. The node's own paint and its children are encoded at full
   opacity, and the plan multiplies the group's opacity into their draw calls.
   So a fade costs one number per frame, and the instances do not change, not
   even at opacity 0. A group at rest at full opacity joins the draw
   calls around it and is dissolved by the next encode.
   A layer logs which instance ranges changed at each version, so a renderer
   copies only those into an older buffer: one patch copies one node's
   instances, and a whole encode or a reused layer slot copies everything.
   A layout or text change is written over the old instances too, when each
   changed or moved subtree keeps its number of instances and they hold a
   quarter of the layer or less. Otherwise the layer is walked, and the
   subtrees no change reached are copied from the last encode.
   A text whose glyph count changed once keeps spare room: its instances are
   rounded up to a multiple of 8 with instances of no size, which draw nothing.
   Its next change of count that fits in the room is written in place, so a
   price that gains a digit costs the text and not the layer. The room is given
   back when the text needs less than a quarter of it. A text that never changes
   its count has none, and a text input has none.
4. **Clips per instance.** Every instance carries the rectangle of its
   clipping ancestors and the fragment shader cuts to it. `overflow_hidden`
   costs no layer and no draw call, so a table can clip every cell.
5. **Virtual lists.** `VirtualList` keeps spacers above and below the rows in
   view and each row in its own layer. Scrolling moves the layers; a row is
   built when it comes into view and dropped when it leaves.
   `VirtualGrid` has cells of one size, so it works their places out and needs
   neither spacers nor heights. It keeps its cells and fills them again.
6. **One pipeline.** Quads, borders, shadows, glyphs, strokes, polygons and
   arcs share one 64-byte instance format, one pipeline and one draw call per
   layer segment. Painter's order is the tree order, so nothing is sorted.
7. **Patches keep their place.** A node with a hover paint emits the same
   instances in both states, and a canvas that draws as many shapes as
   before overwrites its own; so hovering and live charts patch in place.
   Each layer counts its encodes, and a node patches only instances from
   the latest one.
8. **Idle is free.** With no dirty node and no animation the display link
   stops. `Ui::wake_at` sleeps until a timer is due instead of ticking.

## What Organza does not have yet

Organza is a renderer, a layout engine and input routing, with a set of ready
widgets on top. The core describes the page as an access tree, which the macOS
crate hands to VoiceOver, the Windows crate to UI Automation and the Linux crate to
AT-SPI. Missing so far: text shadow and exit animations. The core's code size and
dependency count are small partly for that reason; see BENCHMARKS.md for what is
measured.

## Glyph atlases

Glyphs and icons are rasterized into atlases: a mask atlas for text and icons,
which starts at 512 pixels and grows to 4096, and a colour atlas for colour
glyphs such as emoji, which starts at 256 and grows to 2048. An atlas doubles
its side when a rectangle does not fit, and what it holds stays where it was.

When the largest size is full, a glyph or an icon that finds no room makes the
text atlas start over empty. Then every live layer is encoded again, so no node
keeps a place that is gone. A start over that still leaves something out waits
for `ATLAS_HOLD` before it runs again. Frames in flight keep reading the old
texture until they finish. A glyph larger than the largest size never fits, so
it draws nothing.

## Rotation

A node's own instances carry its scale and its move, and not its rotation: an
instance is an upright rectangle. The rotation is applied by the plan. The
own paint of a node that is turned stands between `Cmd::TurnStart` and
`Cmd::TurnEnd` in its layer, so it is a draw call of its own, and its children are in
the node's layer, as those of every node with a transform. A `DrawItem` has the
cosine and sine of its angle in `turn`: a point `p` of the layer lands at
`offset + zoom * turn(p)`. So a new angle changes numbers in the plan and
nothing else.

The first angle other than 0 encodes the part of the layer that the node is in, to put the
two commands there (`Node::turns`). They stay when the angle comes back to 0, and the plan keeps
the calls apart, so a chevron that opens and closes, or a spinner that passes
0, encodes nothing and moves no call. They go when that part of the layer is encoded
for another reason while the angle is 0. A software adapter repaints a changed call
whole, but only around its instances when it is turned in one of the two frames.

A node turns about the centre of its box, padding included. Boxes and icons are drawn on whole
device pixels, up to half a pixel from where they are laid out, and the centre moves with them: the
own paint of a node with an icon turns about the centre of the box plus the rounding of the icon, that of
another node, and the node's layer, about the centre of the box on whole pixels. So an
icon in the middle of its box stays in its place at every angle. Hit testing turns about the
layout centre and does not round, so what is drawn can be off from where it is hit: at 180 degrees by up to
about a device pixel and a half on each axis, times the scale of the node.

A rectangle that cuts is upright in the layer it comes from. The cut of what is
above a turned node is upright in the window, so it stays in `DrawItem::clip`. The
cut of a turned node that clips is upright in the node's own layer, so it is given
there, in `DrawItem::cut`, and the vertex shader joins it with the clip of each
instance. A call has one such cut. When a cut is askew in the layer it reaches, as
one from a clipping node turned by another angle further up, the upright box
around it is taken.

The shaders take another path when `turn.z` is set, and the path of an unturned call
does not change. There the quad reaches one device pixel past the box, or half a
texel past a glyph's mask, as the edge is not on the pixel grid and its smoothed half lies
outside. The clip is tested in layer coordinates, with a smoothed edge.

A call that is turned is upright in none of its bounds. The damage of a frame on a software
adapter takes the upright box around the four corners of an instance, and for a
call whose angle changed the box around all its instances, before and after.

## Depth

A pose is applied as a rotation is, by the plan: `rotates` is true for a node with one, so its own paint is a call
of its own, and a new pose changes numbers in the plan alone. What a flat box becomes for the eye is a map with nine
numbers, `Warp`: a point `(x, y)` lands at the first two numbers of `x * warp.x + y * warp.y + warp.at` over the third.
A `DrawItem` has it in `warp`, and then its `offset`, `zoom` and `turn` say nothing. Most calls have none.

`Warp::of` is the only place that knows the pose. Two nested ones are multiplied, so a node in depth inside another
is drawn onto the plane of the outer one, and nothing is sorted by depth: the order is that of the tree, and
`El::z_index` changes it among siblings. `Node::stacks` says that a child has had an index, so a page without one
sorts nothing.

The vertex shader gives each corner its distance from the eye as `w`, so the hardware interpolates in depth. The width of a
smoothed edge and the size of a texel change over the box, so the pixel shader takes them from the derivatives,
and reads a texture at four places of the pixel. Calls without a pose do not come there. A call has five rows of numbers.

What the pointer finds is the way back: `Moved::inverse` undoes the map. A node seen from its edge has none, and is not found.
A clip above a node in depth is upright in the window and stays exact; a cut of the node itself is upright in its layer.
What reaches behind the eye has no box, so its damage is the whole clip.

## Shaders of their own

A box with `El::bg_shader` is drawn by a pipeline of its own: the renderer's vertex shader places the box, and the fragment
shader comes from the app as an `organza::Shader`. What that is told fits into two instances, so it is uploaded, patched and
copied as any other paint. All its shaders get the same input and have no texture and no buffer, so one layout serves them.

In depth the scale of the box is another one at each pixel. The vertex shader then says 0 for it, and `fill` works it out
from the derivatives before the shader's own `paint` reads it, so a shader does not have to know where its box stands.

Organza has no compiler for shaders in it. A shader is written once, in WGSL, and a test makes SPIR-V, Metal, HLSL and plain
WGSL from it with `naga`, and the bytecode of Direct3D with the compiler of Windows. All of that is in the repository, and the
tests fail when it is not what the WGSL gives. An app holds the code for its own system alone.

A renderer makes the pipeline when it first draws the shader. Code that a system does not take, or that is not there, is left
out, and the background of the element shows.

The clock is in the core. It goes on only in frames where the box is seen, and at most a tenth of a second in one, so that after
a rest the picture goes on from where it was. In an `f32` a time of days has no fractions left to move by, so the number the
shader gets goes up for an hour and then down again.

## Frames drawn over the last one

A swap chain has a few buffers that take turns, and each still holds the frame that was drawn
into it. On Windows and Linux a frame changes only the pixels that differ from what its buffer
holds. `Partial` in `organza-shell` keeps what the last frames changed, so a buffer also gets
what changed while it waited for its turn. A frame is whole when the size, the scale, the
background changed or a glyph atlas was made anew, and when nearly all of it changed.

What costs time depends on the device, so there are three ways (`How`):

- **`Around`, on a GPU.** One rectangle around all that changed, with every call that reaches
  into it. The GPU shades a pixel in no time, and a second rectangle would cost the CPU a
  second set of calls. `around.rs` compares the instances of the changed layers with the box
  that each had, and takes no list of what to draw.
- **`Pieces`, on a software adapter.** The CPU shades every pixel, so it pays to find the
  few tiles of 32 pixels that changed, and to draw only the instances that reach into them. Each
  tile knows the box that changed in it, so a strip of 32 pixels that lies across two rows of
  tiles is drawn as 32 pixels, not as 64.
- **`Copies`, for a window on the software adapter of Windows**, where the buffer of the last
  frame can still be read. The buffer takes what it missed from there. A scroll does too: when
  the plans of two frames differ only in the offset of one scrolled area, by whole pixels,
  its pixels are copied to their new place (`scroll.rs`). Drawn are the strip that came into view and
  what does not move along, such as the scroll bar, where it is now and where the copy put
  its old pixels. A background of one colour under the whole area looks the same after the
  move, so it needs nothing, and of a border only the sides across the scroll are drawn. A table
  keeps the ground and the lines of its rows in one layer. When a row leaves at the top, each
  other one is the same a place earlier: the tracker finds by how many places they went on, and
  draws only the rows that came or changed.

Random pages with random changes and scrolls are drawn in each way, and every frame has to have
the bytes of the same frame drawn whole.

## What nobody sees

A page is often a colour, then a card over it, then what lies in the card. `organza_shell::floor` finds the large opaque
boxes of a plan, at least 64 device pixels each way without their corners and borders. A rectangle of a frame that lies in
one is cleared to its colour and drawn from the instance after it, so neither the box nor what is under it costs a pixel.

On a software adapter a frame that is drawn whole is also cut at these boxes, into 24 parts at most, as each part goes over the plan
once more. A GPU shades the pixels faster than it takes those calls, so there the frame stays in one part. A
page with a blur is not cut, as the blur reads what the other parts have drawn. macOS needs none of this: its renderer draws the opaque boxes
first, from the front to the back, and the depth test skips the rest.

Finding the boxes reads each quad of the plan once a frame and keeps its memory. `a_frame_without_what_lies_under_a_card_has_the_same_pixels`
compares the pixels with and without it.

## Hit testing

A node is hit where it is drawn, not where its layout box is. Each node's base
transform (from `El::scale`, `El::rotate`, `El::translate` or `set_paint`) moves its subtree. The
hit walk maps the point into each node's frame by the inverse transform, from
the top down, and tests the node's box and clip there. Hover, pressed and focus
transforms are not base transforms, so a hover look never moves the hit area and
cannot flicker the hover. A scale of zero, or a scale that is not finite, is never
hit. A clipping ancestor clips in its own frame, so a part drawn past it is not
hit. The same mapping gives `DragEvent::local` and the caret of a press in a text
input, through one helper on `Ui`. `Ui::bounds` stays the layout box.

Hit testing skips what the pointer cannot be over. Each node keeps the reach of
its children: the box that they and everything they hold fill, as drawn, worked
out from the layout boxes and the base transforms. The extent of a node, which
holds the node too, is put together from that reach, its size and its own
transform when asked for, and a node whose extent does not hold the point is not
entered. A node with many children is searched by position for the few that can
hold the point, when their boxes come in order down or across the page. A change
to a style, a transform or the children of a node makes its reach and the reach
above it be worked out again when next asked for. A child that is placed or sized
differently makes its parent out of date, and not itself, because its reach does
not depend on its size. So the answer stays that of a walk of every node, even
between two frames.
Reaches are worked out when first asked for, so the first hit on a page with no
pointer before it costs about 60 % of the old walk, and every hit after it is warm.

## Overlays and the second root

The tree has two roots, each with its own layer. The page holds the app's nodes.
When the element given to `Ui::new` asks for a layer, it is put under a full-size
parent, so its layer is its own; the page is then that element. The overlay host
is the second root, the size of the window, and every overlay hangs from it. Each overlay gets a layer of its own, so opening one
encodes only that layer. Hit testing looks at the overlays first, from the top
down. A modal overlay takes the pointer and the keyboard, and the page under it
is not reached. The page's root style never applies to the host, so padding and
flex on the page do not move an overlay.

An anchored overlay (`Overlay::anchor`) is placed from the laid out sizes in
`anchor.rs`. It goes through three phases. Opened, it is measured with its width
and height capped and no place, so that its own size shows. The next round
places it at the side that fits, cutting its height to the room when neither
side fits. Placed, it keeps what it was placed from: the anchor's box, the
window and its own size. A change of any of them sends it back to the measure.
Placement runs inside `Ui::layout`, which repeats its passes at most five times, enough for one anchored overlay under another,
and each pass writes a style only when a value differs. So a still frame runs
no layout, a move takes two more passes, and the overlay is in place in the
frame that moved it. The width never depends on the place: the place is clamped
so that the overlay keeps 8 px from the window's edge, so the text wraps the same
at any place.

## Layout rounds of a frame

`Ui::prepare` first calls the timed animations that are due, so what they change
is laid out. Then it lays out the tree and settles it. Settling calls the handlers
that the layout made due, and lays out again after each round, so a handler's
change shows in the same frame. The handlers are `on_scroll` for the containers
that moved, `on_hover` for the nodes under the pointer that changed,
`on_focus_visible` for the nodes around the shown focus that changed, and
`on_scroll_metrics`. After the rounds, `prepare` steps the transitions and
the caret blink, patches the paints that changed, encodes the layers that need
it, and builds the draw plan. There are at most four such rounds. After
the fourth, the pending moves are dropped: their offsets are already clamped,
and the metrics are reported in the next frame. A container removed by a handler
is skipped, and a node that takes the slot of a removed one is not called.

## State paints

A node has a base paint: background, border colour, radius, shadows,
gradient, image, text colour, opacity and transform. Hover, pressed and focus each carry a refinement
of a few of those fields, and `Refine::apply` gives the paint for the state.
Each state change is a paint change: the node's instances are patched in place,
and no layout runs. With `transition`, the paint eases from one state to the
next over the duration, a fraction of the way each frame; an image does not
ease. A node with a hover paint emits the same instances in both states, so a
hover patches in place: it keeps a place for each shadow of each state, outer and
inset ones apart, and one that a state lacks draws nothing.

The text colour of a paint is the one field that other nodes read. A text or an
icon below such a node is marked `tinted` when it is mounted and has no colour of
its own, and looks its colour up through its parents when it is emitted. A change
of the paint queues the marked nodes below. A node that is not marked reads one
flag.

Letter spacing is added to a run after it is shaped, so the shape cache holds each
text once for all spacings, and all that reads the places of glyphs follows it.

A spring is a closed form of the time since its start, so
the frames drawn do not change where it is.

## Focus

One node holds the keyboard focus. A press gives it to the nearest focusable node
under the pointer, or removes it when there is none. Tab and Shift-Tab move it
through the focusable nodes in tree order, wrapping at the ends and scrolling the
node into view. A focus from code does not show the focus paint, and a focus from
Tab does. A text input always shows it, since it is the place the keys go. A node
that is hidden, by `hidden()` or by a hidden ancestor, cannot take the focus from
code, from Tab or from a closing overlay. A focused node that becomes hidden loses
the focus, and showing it again does not give the focus back. When a modal overlay opens, the focus it
had is remembered and given back when the overlay closes. If the focus is in an
overlay above the modal when the modal closes, that overlay takes the remembered
focus and gives it back when it closes in turn. A closing overlay never takes the
focus from a live node that is outside it. Keys go to the focused
node, then to its ancestors, each through `on_key`. The first handler that
returns true stops the others, and a key that no node uses goes to `App::key`.

## Text input and IME

A text input is two nodes. The outer node keeps the state and the box and roots
its own layer. Its one child holds the text and is as wide as the box. Editing is
a pure model in `edit.rs`: the text, the selection as an anchor and a caret, and
the marked text of a composition. `EditCommand` changes it, and the caller passes
the caret stops for vertical motions. Because the field is painted in the outer
node's layer, an edit encodes only that layer.

On macOS, `keys.rs` decides where a key press goes first and converts AppKit's
UTF-16 offsets to byte offsets. The view implements `NSTextInputClient`:
`insertText` and `setMarkedText` become `EditCommand`s, and
`firstRectForCharacterRange` reports the caret's rectangle so that the system
places its candidate window beside it. Losing the focus ends a composition: the
marked text becomes plain text in the field, as `blurring_ends_the_composition_and_keeps_its_text`
checks in `crates/organza/src/input_tests.rs`.

## Widgets

`organza-widgets` is a set of functions on `Theme`. Each returns an `El` that the
app can chain builders on, such as `on_click`. A widget keeps the colours and
sizes it was made with, so a theme that changes later does not restyle it.
Widgets hold their own small state in shared cells, so a checkbox or a slider
flips and shows the new value before its `on_change` runs. Each widget handles
its keys and its focus paint itself, so Tab reaches every widget in order.
Dialogs and tooltips are overlays. The widgets are tested headless with the
same events the window sends.

## Crates

| Crate | Unsafe | What it holds |
| --- | --- | --- |
| `organza` | forbidden | tree, styles, layout, text layout, layers, encoding, canvas, input, virtual lists |
| `organza-macos` | yes (FFI) | AppKit window, display link, Metal renderer, CoreText shaping and glyph atlas; on iOS a UIKit view |
| `organza-windows` | yes (FFI) | Win32 window, Direct3D 11 renderer, DirectWrite shaping and glyph atlas, UI Automation |
| `organza-linux` | yes (FFI) | a window of Wayland or X11, Vulkan renderer, HarfBuzz shaping and glyph atlas, a client of D-Bus, the file dialogs of the desktop portals; on Android a class in Java and the fonts of the system |
| `organza-web` | yes (the memory it shares with the script) | a canvas, WebGPU renderer, glyph atlas with the browser's fonts |
| `organza-shell` | forbidden | events, keys, the frame clock, the damage of a frame |
| `organza-desktop` | forbidden | `organza-windows` on Windows, `organza-linux` on Linux and Android, `organza-macos` on macOS and iOS, and `organza-web` in a browser |
| `organza-shaders` | forbidden | the WGSL of the moving backgrounds, and its code for each system |
| `organza-perf` | no | the benchmark showcase: the same scenarios as GPUI Fast's `gpui_perf` |

`organza-macos` reaches the system through its own layer, `src/sys`, and through
no other crate. A message to an Objective-C object is one call with the method's
own signature. Each is declared once, and the declaration makes both the Rust
function and the entry that a test compares with the running system. The layer
allocates nothing for a message, and an object is counted by one type,
`Retained`. What a frame needs is kept for the next one: the instance buffers,
the list of draw calls, the pass and the block that ends a frame.

A panic never unwinds through the system's frames: a panic in an event handler,
a frame or a job for the main thread prints its message and aborts the process.
An exception that AppKit raises is not a panic. It passes through Organza's
methods to AppKit, which reports it as in any application.

The core talks to the platform through one trait, `TextBackend` (shaping and
glyph rasterisation). Tests use a fake backend, so the core runs headless.
The core forbids `unsafe`; a differential fuzz test checks that patched
frames match a full rebuild over thousands of random trees and edits.

## A browser and a phone

A browser, iOS and Android each have one page and no window that a user moves. The `Shell` drives it as on a desktop:
it knows what a finger, a key and a frame mean.

A browser and Android do not let a program load the system's font libraries, so they draw the letters themselves.
`organza_shell::text::drawn` asks them for the width of a text and for its pixels, keeps both, and leaves the rest of the
text as it is everywhere. In a browser that is a canvas nobody sees, and on Android `Paint`.

In a browser the program is one file of WebAssembly, and `organza.js` does for it what only a script can. A frame
writes what changed into the memory of the program, and the script copies that to the GPU in one call. The program
leaves `main` with its page made, and the script calls it for each event and each frame that it asked for.

On Android the program is an ordinary one that is loaded as a library. `OrganzaActivity` starts its `main` on a thread
of its own. Events come over in a list, and nothing the page asks for waits for the thread of the screen. Only when the
system takes the window away does that thread wait, until the page has let go of it: Android wants that.

JavaScript and Java cannot read the access tree of the page. `organza_shell::access_bytes` writes it into bytes that both
can, and only when something in it differs: 100 ms after a frame, so an animation does not send each of its steps. On the
other side it is a layer of elements that nobody sees, or an `AccessibilityNodeProvider`, which answers the system from
the last copy and asks no thread of the page. Android says whether a service listens, and nothing is written until then.
A browser does not say, so there it is always written.

## The window of Windows

`organza-windows` calls the system through its own declarations in `src/sys`: Win32
for the window, Direct3D 11 for drawing, DirectWrite for text, WIC for pictures and
UI Automation for screen readers. A COM interface is declared once with `interface!`,
which gives its methods and the layout of its table, and an object of ours that the
system calls is a table before a Rust value. Each function of the system has one
declaration in the crate, and the compiler refuses a second one that differs.

One step of the window's loop gives the page what happened, then the closures that
other threads queued, then a turn, which runs the app and draws when something
changed. Then the thread sleeps until a message, a time the page asked for, or the
moment the system can take the next frame. The system calls the window in the middle
of its own work, for example while the user drags a border. Such a call only writes
down an event, or does a step when none is under way, so no code of the app runs
inside another call into the page.

A screen reader gets the page only when it asks for it. From then on the window
compares the access tree with the last one after each step, and tells the system
what differs. Nobody pays for that in an app that no screen reader looks at.

The text of an input is a text pattern of UI Automation (`access/text.rs`). A range of it
keeps two bytes and reads the text anew at each question, so it is never of a text that
is gone: an end that the text no longer has moves to the last place before it between
two characters. The core says where the letters are and how the lines wrap
(`Ui::input_rects`, `Ui::input_lines`), and what a word is comes from `organza-shell`, which
Linux asks too.

A dialog that chooses files runs on a thread of its own, and its answer comes back
through the same queue as `on_main`. The page is drawn under it meanwhile.

## The window of Linux

`organza-linux` opens the system's libraries when it runs (`src/sys`), so a program
starts on a system that lacks one of them and says which. It speaks to the server of the
windows itself: over the tables of messages that Wayland describes its protocols with,
which `tools/wayland.py` makes from the protocols' own files, and with X11 in the bytes
of its protocol over a socket. Where `WAYLAND_DISPLAY` names a compositor the window is
one of Wayland, and otherwise one of X11. Both are a `Host` of one loop (`window.rs`),
which is that of Windows: what happened, then the queue, then a turn, then a sleep in
`poll` until the server, another thread or a time that the page asked for.

A frame of Wayland is drawn when the compositor asks for one. On X11 the Present
extension says when the display showed the last one, and a clock with the rate of the
display takes its place where there is none. Nothing is asked for while nothing changes.

Some compositors of Wayland, such as that of GNOME, draw no title bar. The window then
draws one itself, with a shadow that resizes it (`title_bar.rs`, `wayland/frame.rs`), on
surfaces around that of the page. The page and its renderer know nothing of them.

What the desktop offers over D-Bus goes through a client of a few hundred lines
(`dbus.rs`): the dialogs that choose files, whether windows are dark, and the bus on
which programs describe themselves to a screen reader (`access.rs`).

That description has a thread of its own (`access/link.rs`), which starts after the first
frame and sleeps until the desktop says that somebody wants to know. From then on the
window hands it the access tree after each frame that may have changed it. The thread
keeps the last one, answers what is asked from it, and says what differs from the one
before. So a question waits for no frame, and a frame for no question; only what a
reader changes or looks up by its place goes to the window, as a job of its queue.

## Reading a font's tables for simple text

`organza::font_tables` reads the bytes of a font's cmap, GSUB, GPOS, GDEF,
morx, kern and kerx, which the backend hands over, and makes a `SimplePlan`
once for each font file. A backend that shapes with the system may use it to
shape a string itself when the system would do nothing it cannot repeat:

- Only fast characters are taken: Latin, Greek and Cyrillic without combining
  marks, common punctuation, currency signs and a few symbols, and only those
  the font maps. The subtables of cmap for Unicode must agree.
- The lookups read are those of the default language systems of `latn`,
  `cyrl`, `grek` and `DFLT` (with HarfBuzz's fallbacks), in the features
  `ccmp`, `rlig`, `calt`, `liga`, `clig`, `rclt` and `rvrn`. A lookup that only
  some of the four apply, or of a feature that is neither one of these nor one
  that is only applied when asked for, has its first glyphs made unsafe.
- Multiple, alternate and reverse substitutions, contexts longer than one
  glyph on each side, and lookups that would skip a glyph a string may hold
  make their first glyphs unsafe. A ligature of fast characters is kept as a
  sequence to refuse. A context of one glyph before and one after, changing one
  glyph by single substitutions, is kept as a `Ctx1` and applied in lookup
  order. A rule that no string can match is ignored. A substitution into a
  glyph that is already unsafe makes its source unsafe too.
- GPOS may only kern pairs by the first glyph's advance. kern and kerx may only
  hold pairs. In morx, a subtable on by default must stay still: the glyphs of
  the fewest classes that keep it still are made unsafe.
- What is not understood makes the plan take less: a table that cannot be
  read, or that takes more than a fixed amount of work, gives no fast
  characters. Every offset is checked, and nothing recurses.

Its tests build tiny tables byte by byte for each lookup type, change their
bytes at random (3000 fonts in a normal run, millions in an ignored test), and
in `organza-macos` read the system's fonts through Core Text: the unsafe
characters are those the measurements found (SF splits Ĳ, Ŀ, ǅ and their kin
in two and joins two em dashes; Helvetica Neue joins 'f'), and the glyphs of
every string a plan takes are those of a CTLine.

## Shaping simple text on macOS

`CoreText` shapes a text without a CTLine when the plan of its face takes the
text and every glyph and advance in it was learned (`simple_shaper.rs`). Its
glyphs, x of each glyph, y and width are then those of a fresh CTLine, bit for
bit after the cast to `f32`, and it calls no system function and allocates
nothing.

- The plan is made once for each face, from its tables, and the faces of one
  font file share it. A face whose Cyrillic б, г, д, п or т a line does not
  give its own glyph (a `locl` the plan does not read) has no fast path.
- A character's glyph is the one a CTLine gives it alone, which carries the
  features the face asks for, such as tabular figures, unless a context of the
  plan changes it. An advance is kept for the character, its glyph, the next
  character and glyph, the script of the text, and whether a glyph of the line
  is not the font's own: Core Text gives one glyph two advances for µ and μ,
  and shifts every advance of a line a little when it substitutes a glyph.
- Core Text gives punctuation, digits and spaces the script of a letter near
  them, and some fonts kern such a pair otherwise in Latin, Greek and Cyrillic
  (Rockwell's `«Y` is 0.52 pt wider after `Да ` at 13 pt; Tahoma's dashes
  likewise). A text whose letters are of one script gives every character that
  script, which is in the key; a text of two scripts is not taken.
- x is the sum of the advances before it, added in `f64` from 0 and then cast;
  the width is the whole sum.
- A text the plan takes but whose pairs are not all known is drawn from its
  CTLine, as before, and then learned from a second CTLine: Core Text gives a
  pair a slightly different advance the first time it uses it. That line is
  checked whole first (one run of the face asked for, the glyphs the fast path
  would give, y of 0, each x equal to the sum, the width equal as an `f32`, and
  no advance that disagrees with one learned before), or nothing is learned.
- Texts longer than 4096 bytes are not taken: Core Text kerns no pair of a line
  longer than 10 240 UTF-16 units.
- A size learns only once it has been in use for 256 shapes after its first:
  a size asked for while a text size is animated, or a page zoomed, would
  learn what no later text uses, and takes a CTLine alone.
- A size keeps at most 16 384 glyphs and advances, past which it starts over,
  and all sizes together 65 536 (about 2.5 MB of tables). When they would be
  more, sizes not used for 4096 shapes give up theirs; if that is not enough,
  the text teaches nothing. The sizes in use keep what they know, and the
  others take a CTLine as if there were no fast path, so many sizes never cost
  more than Core Text alone. What a size learned goes with its font when the
  backend drops it.

Every other text takes a CTLine made from one attributed string of Organza's
own, used again for every line: its string reads the UTF-16 units where the
object keeps them, and its copy is itself. A run's font is matched to its face
by its pointer before its name.

The tests compare the fast path with a fresh CTLine for SF at 400, 500, 600 and
700, with tabular figures and in italic, Menlo and Helvetica Neue, at sizes 11
to 32, on 19 200 texts in a normal run (each the first time it is shaped fast
and again after all the others) and on 2.56 million in an ignored test, and
for SF, Rockwell and Tahoma on short texts of a few characters, whose pairs are
soon known, before each is first shaped. With `malloc_logger`, a new simple
text takes no `malloc` once warm (`tests/shape_malloc.rs`); texts of other
scripts still take Core Text's own.

## Layout engine

Organza has its own flexbox, block, grid and absolute layout, on its own node
storage. It follows the code of Taffy 0.15.1, the engine of GPUI, step by step
where the result depends on it, and gives the same boxes to the last bit. So
the benchmark compares architecture, not layout rules. `layout_record.txt` keeps
boxes recorded from Taffy, and a test compares with them.
One rule is Organza's own. A text gave Taffy no baseline, so a row with
`items_baseline` lined up the bottoms of its texts. In Organza a text answers with
the baseline of its first line, as in CSS, and the test turns that off.

| File | What it holds |
| --- | --- |
| `style.rs` | the public style of a node |
| `layout.rs` | the pass: which nodes are asked again, and the text measurement |
| `layout_types.rs` | the question a parent asks, the answer, the box |
| `layout_cache.rs` | the questions and answers a node keeps |
| `layout_math.rs` | lengths, limits, alignment and overflow, for all the layouts |
| `layout_scratch.rs` | the working memory |
| `flex_layout.rs`, `block_layout.rs`, `grid_layout.rs`, `leaf_layout.rs`, `absolute_layout.rs`, `root_layout.rs` | one kind of layout each |

### Working memory

The working memory of the layout belongs to the `Ui` (`Ui::layout_scratch`) and
is used again by every pass. A pass over a page that was laid out before
allocates nothing, for nested flex, block, grid and absolute boxes too.

The layout of a box runs inside the layout of the box around it. So each kind of
item has one stack. A container pushes its items on top, names them by their
index, and cuts the stack back before it returns. It copies an item out of the
stack while it asks the item's node, because that layout may move the stack. A
grid needs several lists that grow at the same time, so it takes a set of lists
from a pool (`GridPool`): the pool has as many sets as grids were nested. The
grid empties the lists when it puts the set back, and each list notes how many
entries it had, so a small grid after a large one does not hide what the large
one needed. The set is on the heap and not on the call stack of the grid.

An answer (`LayoutOutput`) owns no memory. The boxes out of the flow that still
look for the box that places them are on a stack too. The answer says how many
of the last ones are its own, and whoever asked takes them over or cuts them
off. The cache keeps those of a final layout next to it.

A stack gives its room back (`Keeper` in `layout_scratch.rs`). When 64 passes in
a row needed a quarter of the room or less, it shrinks to what the largest of
them needed. Room above 64 KB is given back at once, unless one of the last 64
passes also needed that much. So one large page does not keep its peak. The pool
gives back sets by the same rule, those of the deepest grids first.

A box depends only on what its children answer. Each node keeps the
questions its parent asked it and the answers it gave (`layout_cache.rs`):
up to nine size measurements and four final layouts. Only the last final
layout answers a question, because its run placed the children.

A question is kept with the parent's width and height, and a kept answer
serves a question with the same ones. The height counts only for a node whose
style reads it, which is a percent in `size.height`, `min_size.height` or
`max_size.height`: the parent's height is read nowhere else to lay a node
out. Any other node gives the same answer at any parent height, so a row
appended to a column asks nothing of the rows above it. A style that starts to
read the height marks the node and its parent, and the old answers are asked
again without a height, so they do not serve the new style.

An answer lists the fixed and absolute boxes below a node that it does not place
(`Candidate`) by their `NodeId`: the slot and its generation. A node that takes
the slot of a removed one has another id, so the answer is not the same when one
is swapped for another in a frame.

A change marks the node in `Ui::layout_changes`. It does not clear the
ancestors. A pass (`lay_out_once`) takes the marked nodes deepest first and
asks each one its old questions again:

- The node keeps its answers: the pass ends there. Nothing above it moves.
- An answer differs: the parent is marked, and the same is done with it.
- The node has no final layout, or it lost an answer: the parent is marked
  without a check. A node hidden with `Display::None` stops the pass.
- A fixed node, or an absolute node in a parent that is not positioned, is
  placed by an ancestor further up. Its place is not in its parent's
  answers, so the pass clears the ancestors and lays out from the top.

When many nodes change at once, the same rules decide, node by node. A node
is asked its old questions only when its parent is not marked or queued: if the
parent is asked again anyway, it lays the node out with its own questions, so
the pass only clears the node's cache. A chain of marked boxes is then one walk
down the chain, and the marked cells of one row cost one check of one cell and
one layout of the row. A node marked many times counts once.

The page and the overlay host are laid out only when a pass reaches them. A
measurement is kept as its size; one with margins that collapse is not kept, and
the cache then counts it as lost. When a kept measurement is asked again and the
answer now has such margins, that is a different answer, also at the same size.

The scrollable overflow is one of the answers, and it moves with every change
of a text. Two answers that differ only there are the same to the parent when the
part that reaches the parent is the same. A grid may give a child another size
than the child answered, and so may whatever places a box out of the flow, so
there the size the box got decides. The node then keeps its new overflow for
itself, and the pass ends. So a text in a row that the column gives its width ends
the pass at the row, whether or not its cell has a fixed size.

A flex row lays out the insides of baseline-aligned items even to measure itself.
After such a measurement the row's last final layout does not answer any more, so
the next one puts the insides back.

`set_text` runs no layout when the old text is one whole line that is not cut,
the new run has the same width, and the new text has no newline. A text that
wraps or has a line limit also needs its glyphs and spaces in the same places
(`breaks_alike`). Otherwise it breaks or is cut differently at some width, and the
answers the node and its parent kept for that width would be wrong.

## Memory while a tree is built

An `El` is 248 bytes, from 1560. The parts few nodes use (hover, active and
focus paint, text style, transition, animation, access, input, and all the
handlers with the cursor and the drops) sit behind one `Option<Box<..>>` each,
and the handlers behind one box together. A box that is not used is one
pointer. In a `Node` one pointer stands for all of them, and its box is made for the
first of them that is set. The layout cache keeps older final layouts and boxes
out of the flow in a box of the same kind. `Node` is 368 bytes. The setters make a box when it is
first used, so the later of two calls on one part still wins, as before.
The access of a node stays unset when it is set to its defaults.

The style and the paint are one pointer each, in the `El` and in the `Node`, and
none until the first setter. Most nodes look like others: the cells of a column,
the texts of a list. So when a node is mounted, `shared.rs` looks for the same
style and the same paint among the last 64 that were given out, and the nodes
hold one value together. The pool finds them by a print of all their bits, which
costs about 8 ns a node. A node that changes gets a value of its own, which does
not go into the pool, and writes over that one from then on, so a paint that is
set in each frame makes no new value. A view holds the value of the node also
in its last description, which was a copy before.

An `Instance` stays at 64 bytes. Its clip could be a number of a list instead of
16 bytes in each. A draft of that, with 48 bytes, made no frame faster and saved
0.1 to 0.3 MB on the pages with the most text, and each renderer would have to
look the clip up in one more buffer.

A page builds its whole `El` tree before it mounts it, so the `El` is the peak
of memory while a page is built: 40 000 nodes were 62 MB of `El`. A smaller `El`
lowers that peak, and the process keeps the peak as its footprint.

`Ui::insert` makes room in the node arena for every node of the element once,
before it mounts them (`El::count` counts them, with the field of a text
input). Slots freed by `remove` are taken off the count first. The arena grows
to what the tree needs, by a quarter of its size at least, so a single small
child inserted again and again still copies it only a few times in all. It
never grows past the next power of two of its length, which is where pushing
the nodes one at a time would end, so it never holds more room than before.
The room is asked for while the whole `El` is still alive, so the heap a build
requests at its peak is higher than before (+15 % for the workspace page),
although most of that room is never written to.

The shape cache keeps its entries in one list, and a bucket of its map holds
where they are. A bucket with one entry holds it in the map slot itself. It
becomes a `Vec` only when a second text has the same hash.

The first update after a mount reads more instructions than before, because
the memory it needs is new to the process: the freed `El` tree no longer leaves
a large resident heap behind to reuse, and each page the update touches for the
first time is a page fault, which the instruction counter of the process
includes. The faults moved, they did not grow: the run as a whole takes fewer.
The second update costs the same as before.

The numbers are in [BENCHMARKS.md](../BENCHMARKS.md#memory-while-a-tree-is-built).

## Memory of a new text

Once a page is warm, a text never seen before takes no Rust allocation, with
FakeText and with Core Text (`crates/organza-macos/tests/text_memory.rs`).
Core Text's own `malloc`s for the line are not counted there; a simple text on
the fast path above takes none.

- `TextBackend::shape_into` shapes into a run the caller has. The backends of
  the systems and FakeText write the glyphs into its list. A backend that does
  not override it falls back to `shape` and still allocates.
- An entry the shape cache drops leaves its text buffer and its run as a
  spare, unless they hold more than 256 bytes or glyphs. A miss shapes into a
  spare with room for its text, but not more than four times as much: spares
  wait in lists by room, 16 to 256. When only larger spares are left, the miss
  gives one back, so short texts do not keep the rooms long texts left. A text
  longer than 256 bytes takes no spare. New entries get room in powers of two,
  at least 16, so a spare fits most later texts. An entry of a short text holds
  up to about 300 bytes more for it.
- At its entry limit a miss first drops one entry that was not used for the
  frames the cache keeps and that no node holds, found by a clock hand. A scan
  at the end of the frame then drops the rest of the old entries as before.
  Entries and spares together stay within the entry and byte limits, which
  count the rooms of their texts and glyphs, not their lengths, and
  spares no miss took for 64 frames are given back.
- A text node writes a new text into its `String`. A removed node leaves its
  text part (up to 512), its own text style (up to 512), the room of its
  children and its layout cache, and the lists of its layer (up to 64 layers)
  for the next node that is mounted.
- All of this is given back when the window rests or is hidden
  (`Ui::trim_memory`), and a layer that no encode wrote for 120 frames gives
  back the second set of its lists.
- A rich text composes into a run that a text let go and nothing holds.

Exact zero needs the spares to last until the cache is full again. At 200
new texts a frame the byte limit stops the spares short, and those frames take
about 44 blocks on average, where they took 1000. A mix of text lengths that
moves to larger rooms grows some spares until the larger ones come back.

## How claims are checked

`organza-perf --auto` runs the `gpui_perf --auto` scenarios with the same
content, window size, scroll speed (32 px a frame), warm-up (30 frames),
measured frames (240), stepping (every display tick) and the same counters:
main-thread CPU per frame (median and p95), instructions, process CPU and
memory footprint, with a helper process holding the CPU clock up. `bench/compare.sh` runs GPUI, GPUI Fast and Organza
alternately on one machine and writes `bench/results/`.
