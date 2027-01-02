# Changelog

All notable changes to Organza are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## Unreleased

- macOS: `insert` is the name of Insert on a keyboard for a PC too. The system gives it the code and the character of Help, so the
  key counts as Insert on every keyboard that Apple did not make, also on one that says Help there. Help of a keyboard of Apple
  stays as it was. Control-Insert and Shift-Insert go to the app on macOS, and neither copy nor paste.
- `Ui::is_drawn_in_software` says that a software rasterizer draws the window, as `ORGANZA_SOFTWARE=1` asks or because
  there is no usable GPU, so that a page can leave out what costs much there. Only Windows says so; elsewhere it is false.
- On macOS the system's window buttons over a page stay in the middle of their row when the page is zoomed.

## 0.1.0, 1 January 2027

The first release: a GPU UI framework for macOS, Windows and Linux, written in Rust, without a crate from anybody else.

```sh
cargo add organza organza-desktop organza-widgets
```

- **One app for every system.** A window, a renderer and text of Organza's own on each, with Metal, Direct3D and Vulkan. The
  same app also runs in a browser, on iOS and on Android.
- **A page that follows from its state.** A `View` describes it, and only what differs is laid out and drawn. At rest an app
  draws nothing.
- **Widgets for a whole app**, light and dark, by pointer and by keys: from buttons and fields to tables, trees, charts, a dock,
  the header of a window with tabs, a code editor, a terminal, Markdown, a chat, a board, and effects and backgrounds that move.
  `Rolyn` is a second look in six colours.
- **Tools.** `organza-reload` shows a change of the code in the running app. `organza-devtools` has an inspector, and lets an
  AI agent use the app. `Headless` draws a page to a PNG for a test.

Begin with [the guide](https://organza.ostinos.com/guide/your-first-app.html), or copy
[the starter project](https://github.com/og-response/organza/tree/main/skills/organza/assets/starter). It needs Rust 1.90.

What was not tried yet: Linux on a desktop with a real GPU, screen readers by hand, and real phones. The browser and the phones
are new. Until 1.0 a second number, such as 0.2, may change names that an app uses; a third one, such as 0.1.1, does not.

### Every change before it

This list was kept while Organza had no release.

- `insert` is a name of a key, as `delete` is: for `Key`, the shortcuts of menus and `Keymap`, and in a terminal. In a text input
  on Windows and Linux Control-Insert copies and Shift-Insert pastes, and Insert alone goes to `App::key`. macOS gives Insert
  of a keyboard for a PC the code and the character of Help, and no press has the name there.
- Widgets: `Rolyn`, a second look for an app, in six colours by day and by night: cards without a border, round controls, and a main
  button in the colour of the words. `control_radius`, `main_button`, `has_borders` and `control_fill` of `Theme` make that shape in
  any theme, so a theme that is written out in full needs them. Every widget has a form without borders, from tabs, tables and
  dialogs to the dock, the chat and the code editor. `Theme::on_page` is for controls that lie on the page and not on a card.
  `Theme::edge`, `card_radius` and `frame_radius` are for panels of an app's own. The look of `Theme::light` and `Theme::dark` is as
  it was.
- Widgets: `pace_bar` and `pace_ring` for a budget or a plan, with a tick where it would be right by now, and `forecast_line`, which
  goes on in dots. `gloss_tile` and `quiet_tile` for an icon, `ambient_light` for the top of a page and `floating_bar` for its foot.
  The example `rolyn` shows them.
- macOS: a key that is pressed without Command, Control or Option is named by the character it types on a Russian, Greek or
  other non-Latin layout too, as on Windows and Linux. Shortcuts still match the Latin key at the same place.
- The header of a window: `Theme::window_bar`, with the room for the buttons of macOS and with buttons of its own on Windows and
  Linux, `Theme::tab_strip` for what is open, which the user closes, adds, moves and scrolls, `Theme::search_field`, and
  `Theme::tool_row`, whose tools go into a menu when they have no room. The example `files` shows them in one window.
- **Controls in one line have one height.** Buttons, fields, selects, segments, toggles, dates and numbers were 28 to 42 pixels
  high side by side. All are now `Theme::control` high, a new field, which is 36. `Theme::compact` is a denser look for apps
  that show many things: controls of 28 pixels, words of 13, and lower rows in lists, menus and trees. A `Theme` that an app
  writes out field by field needs the new field.
- What is chosen no longer looks like the main button of the page: a segment is raised, and a toggle button and the number of
  a page have a tint of the accent.
- The words of a button stay in one line. The titles of `Theme::tabs` scroll sideways when they have no room, and the chosen
  one is in view.
- A tooltip waits until the pointer rests for 400 ms, and that of a neighbour then opens at once. A dialog that a click opened
  comes in within 200 ms. What a key opens is there without motion.
- `El::glass` shows the system's glass on Windows 11 too, from version 22H2 on. `Ui::has_glass` says whether the system has any,
  and `Ui::set_dark_glass` makes it dark or light while the window is open, also on macOS.
- What lies under a large opaque box is no longer drawn on Linux and Windows. Where the CPU shades the pixels, the frame is also cut
  at such boxes: a scrolled 2560×1600 page of cards took 20 ms of CPU time instead of 28, and 32 instead of 82 with shadows
  under the cards.
- `Ui::copy_picture` and `Ui::copied_picture`: pictures that are copied and pasted, also with other programs. `Clipboard` has
  `read_picture` and `write_picture` for it, which do nothing unless a clipboard of your own has them.
- Four larger widgets: `Theme::tiles` with `Tile`, `TilePlace` and `TileOptions`, `Theme::week_schedule` with `ScheduleEvent`,
  `ScheduleAct` and `ScheduleOptions`, `Theme::picture_crop` with `CropOptions` and `crop_image`, and `Theme::flow_menu` with
  `FlowItem` and `FlowLink`. The example `studio` shows them on a page.
- `Ui::let_press_through`: a press outside an overlay dismisses it and goes on to what it lands on. `Ui::overlay_owner`
  gives the node that an open overlay belongs to, and `Ui::is_button_down` says whether a hand still holds something.
- Linux: a window that a page opens while the only other one closes is always there. On X11 it could be missing.
- `Headless::save` writes the page to a PNG on Windows and Linux too. The starter project of the skill uses it, and did not
  build there without it. New for a platform crate: `organza_shell::png`.
- An app can keep its window open and ask the user about what is not saved: `App::may_close`, before the close button, Quit
  or `Ui::close_window` closes it. For a platform crate: `Shell::may_close`.
- Files can be dragged out of the window to other applications on macOS, Windows, X11 and Wayland: `El::on_drag_out` and
  `Ui::drag_files_out`. The other application may copy them or, except on macOS, link to them, and never move them. For
  a platform crate: `Ui::set_drags_out`, `Ui::can_drag_out`, `Ui::take_files_out` and `Ui::files_out_ended`.
- A page that follows from its state: `View`, whose `draw` describes a part of the page, and `View::on`, `on_value`, `on_text`
  and `update`, which change the state. Only the nodes that differ are changed. New for that: `El::key` for the rows of a list,
  `Local` with `El::local` for what a widget remembers, `Lasting` with `Local::of` and `El::keep_children` for larger widgets,
  and `Ui::changes_view`. All widgets go on where they were when a view draws them again. The setters stay as they are.
- A change of an app's code is on its page while it runs, and the state stays: `organza_reload::view!` in place of `View::new`,
  in the new crate `organza-reload`. When a type changed, the app starts again by itself. New for that: `View::set_draw`.
- Tools for a running app, in the new crate `organza-devtools`: with `organza_devtools::run` in place of
  `organza_desktop::run`, F12 opens an inspector with the tree of the page and what each node is, and the program `organza-mcp`
  lets an AI agent start the app, read its page, click, type and take pictures, over the Model Context Protocol. A release
  build has none of it. New for that: `Ui::take_picture` gives the page as the window draws it, `Headless::step` and
  `Headless::close` run an app on without a window, and `organza_shell::edit_by_key` types a key into the page.
- An app can take the edits and the keys of a text input itself, as a code editor and a terminal do: `El::on_edit`,
  `El::keys_first`, `El::caret_color`, `Ui::copied_text`, `Ui::set_input_steps` and `Ui::text_offset_at`.
- A title bar of the page's own does on Windows what that of the system does: `El::window_maximize_button` names the button over
  which Windows 11 shows its snap layouts, and the right button on a place with `El::window_drag` opens the menu of the window.
  Alt with the space bar opens it in every window. New for a platform: `Ui::is_maximize_button_at` and `Ui::moves_window`.
- Frosted glass: `El::backdrop_blur` blurs what the page draws behind an element, in its box and its rounded corners, on every
  system and in a browser. A page without one costs what it did.
- `El::text_gradient`: a text or an icon in the colours of a linear gradient.
- Moving backgrounds that the GPU draws: `El::bg_shader` with a `ShaderFill`, on every system and in a browser. The new crate
  `organza-shaders` has twelve: `satin`, `borealis`, `bloom`, `pond`, `skylight`, `drift`, `mercury`, `terrain`, `strings`, `dune`,
  `lagoon` and `mosaic`. Colours, scale, speed and more can be set, most answer to the pointer, and none asks for a frame while
  nobody sees it or with reduced motion. A `Shader` of an app's own works the same way.
- `Paint` has three more fields for these, `backdrop_blur`, `text_gradient` and `shader`, and `DrawItem` has `blur` and `shader`: code that writes one
  out field by field names them.
- Thousands of files are taken from a drag or from the clipboard at once on Windows, where 10,000 took two seconds.
- A combobox closes its list also when the focus came to it and left again between two frames.
- Text inputs for passwords: `El::password` shows a dot for each character, and nobody copies the text. `Ui::set_password_shown` draws
  the text, `Ui::is_password` tells such an input, and a screen reader finds a `Role::PasswordField` without its text.
- A page takes less memory: nodes that look alike hold one style and one paint together, and what few
  nodes have is in one box, so a node is 368 bytes, from 904.
- Text that is not in an input can be selected with the mouse and copied: `El::selectable`, `El::unselectable`,
  `Ui::selected_text`, `Ui::select_text`, `Ui::clear_text_selection`, `Ui::copy_text`.
- Eight more widgets: `Theme::tabs`, `Theme::segmented`, `Theme::radio_group`, `Theme::progress` with `Theme::spinner`,
  `Theme::accordion` with `Theme::disclosure`, `Theme::open_popover`, `Theme::open_drawer` and `Theme::toasts`. None asks
  for a frame at rest but the spinner, which asks for twelve a second.
- Widgets for apps with data: `Theme::table` with sorting and column widths, `Theme::tree`, `Theme::combobox`,
  `Theme::number_field`, `Theme::calendar` and `Theme::date_picker` with `Date` and `CalendarOptions`, `Theme::split_row`
  and `Theme::split_column`, and `Theme::open_palette`, a command palette. The rows of a table, a tree, a combobox and a
  palette are nodes only while they are in view.
- Menus in menus and check marks, in the menu bar of macOS and in every menu of `Theme`: `Menu::submenu`,
  `MenuItem::submenu` and `MenuItem::checked_when`. `Theme::open_palette` lists the items of a submenu with its title before
  theirs. New for that: `AnchorAlign::Beside`, `MenuItem::menu`, `MenuItem::is_checked` and `organza::menu::item_at`.
- Several selected rows in a table and a tree, with Command, Shift and Command-A: `Table::on_select_rows`,
  `selected_rows` and `select_rows`, and `Tree::on_select_items`, `selected_items` and `select_items`.
- Rows that the user drags to another place, or moves with Option and Up or Down: `Table::on_move`, and `Tree::on_move` with
  `TreePlace` and `TreeItem::folder`.
- Icons in rows: `Table::icon` and `TreeItem::icon`.
- A colour picker: `Theme::color_picker`, and its panel on the page, `Theme::color_panel`, with `ColorOptions` for an opacity
  and ready colours. A `Color` is read from its code, as in `"#2f6fed".parse()`, and written as one. New for that:
  `El::rounded_corners`.
- A code editor: `Theme::code_editor`, whose handle `CodeEditor` the app keeps, with `CodeOptions`, `CodePlace` and
  `CODE_FONT`. It has colours for the languages that Markdown knows, line numbers, and nodes only for the lines in view.
  `highlight` and `CodeColors` are in `organza-widgets` now, and `organza-markdown` still gives them. New for that:
  `Ui::text_width` and `Theme::code_colors`.
- A terminal, in the new crate `organza-terminal`: `Terminal::run` runs a program in it, such as the `shell` of the user, on
  macOS, Linux and Windows, and `Terminal::new` shows what the app feeds it. It has colours, the page of its own that an editor
  fills, the mouse, selecting, copying and pasting, and rows that scrolled away. `TerminalOptions` and `TerminalColors` change
  its look. New for that: `Theme::thumbed` is public.
- A terminal knows what its shell does: `Terminal::waits_for_command`, `Terminal::runs_program`, and `Terminal::go_to_folder`,
  which has the shell go to a folder. `Terminal::on_key` hears of a key before the program. A terminal that was taken from the
  page goes on when its `el` is put there again.
- `text::columns`: how many columns a character takes in a font whose letters have one width.
- With AltGr held on Windows and Linux, a key types its character and is no shortcut with Control or Alt.
- After Escape or `Ui::blur`, Tab goes on from the node that had the focus, and not from the start of the page.
- The backgrounds of spans that touch and have one colour are one rectangle, without a seam between them.
- Shapes of `Canvas::quad` that share an upright edge, such as the area of a chart, have no gap where that edge is in the middle of a
  pixel.
- Eleven small widgets: `Theme::icon_button`, `Theme::text_area`, `Theme::card` with `Theme::group_box`, `Theme::divider`,
  `Theme::avatar`, `Theme::badge`, `Theme::key_cap`, `Theme::meter`, `Theme::skeleton`, `Theme::callout` and
  `Theme::empty_state`. `Tone` says what a badge or a callout is about. None asks for a frame at rest.
- Forms: `Theme::field` puts a label over a control and a hint or an error under it. New controls for them are
  `Theme::code_field` for a one-time code, `Theme::time_field` with `Time` and `TimeOptions`, and `Theme::multi_select` for
  several of many options. `Theme::open_confirm` with `Confirm` asks before something is done, and `Theme::danger_button`
  is for what cannot be taken back.
- The ways through an app: `Theme::sidebar` and the narrow `Theme::sidebar_rail` with `SidebarItem`, `Theme::toolbar`,
  `Theme::status_bar`, `Theme::breadcrumb`, `Theme::pagination` and `Theme::stepper`.
- Buttons that stay pressed, `Theme::toggle_button`, `Theme::icon_toggle` and `Theme::toggle_group`, and buttons with a menu,
  `Theme::menu_button` and `Theme::split_button`. `Theme::open_menu_under` opens a menu under any element.
- `Theme::rating`, `Theme::shortcut_field` with `ShortcutOptions`, `Theme::hover_card` and `Theme::description_list`.
- `Ui::set_active` changes how a node looks while it is pressed, as `Ui::set_hover` does for the pointer over it.
- A finger scrolls the page also from an element with a tooltip, and does not open the tooltip. New for that:
  `Ui::pointer_is_finger`, which an `on_hover` that opens something asks, and `El::on_any_press`, which hears of a press
  that another handler uses.
- Six large widgets: `Theme::chart` with `Series` and `Theme::pie_chart`, `Theme::diff` with `DiffOptions`, `Theme::carousel`,
  `Theme::settings` with `SettingsPage` and `Setting`, `Theme::chat` with `ChatMessage`, and `Theme::dock` with `DockPanel` and
  a `DockLayout` that the app saves as a text.
- A table, a tree and a code editor that the app keeps are as the user left them when they come back to the page, and those that
  take turns in one place each keep their own rows, code and selection.
- Cards that say one thing at a glance: `Theme::soft_card`, and for what lies on it `Theme::progress_ring`, `Theme::dial`,
  `Theme::level`, `Theme::waveform`, `Theme::sparkline`, `Theme::dot_columns`, `Theme::pick_bars`, `Theme::day_strip`,
  `Theme::play_button`, `Theme::round_toggle`, `Theme::avatar_group`, `Theme::countdown`, `Theme::journey`, `Theme::route_map`
  with `RoutePlan`, `Theme::pulse_line` with `PulseLine`, and `Theme::eyes` with `Eyes`. The example `cards` shows them on a page.
- `Theme::rolling_number` shows its digits in their place also where a row makes it higher than its line.
- `Ui::frame_time` is the time of the frame that runs, for an app that moves things itself.
- `El::on_move` follows the pointer over a node, and `Canvas::rounded_rect` draws a rectangle with round corners.
- `El::letter_effect` draws a text letter by letter, each moved, scaled, faded, blurred, in other colours or as another letter, as a
  closure says with a `Letter`. `Canvas::outline` draws a line around a rectangle with round corners, and `Canvas::glow` a soft light.
- `Ui::animate_own` and `El::animate_own`: an animation of a widget, beside the one that the app may start on the same element.
- Texts that move: `Theme::reveal_text` with `Reveal`, `Theme::decode_text`, `Theme::stream_text` for the answer of a language
  model, `Theme::shimmer_text`, `Theme::morph_text` with `Theme::morph_code`, and `Theme::lens_text`.
- Effects at the pointer: `Theme::pointer_trail`, `Theme::pointer_ring`, `Theme::press_burst`, `Theme::lit_card` and
  `Theme::leaning`. They ask for frames only while something moves, and heed reduced motion as the texts do.
- An overlay with an `Anchor` stays in the window also when its least width asks for more.
- How a control looks while it is off or wrong: `El::disabled_opacity`, `El::invalid` with `Ui::set_invalid`, and
  `El::invalid_border_color`. Every widget is now dimmed by half while it is `disabled`. An `opacity` that you set for that
  may go, or stay: the lower of the two counts.
- `El::access` gives what was set on an element for a screen reader, and `Ui::tab_index` the place of a node in Tab order.
- A `Value` holds strings and lists too: what is in it has to be `Clone`, and no longer `Copy`.
- A combobox whose options all have room in its list shows no scroll thumb.
- A program for shipping is smaller: 1.22 MB in place of 1.66 MB on macOS for `organza-perf`, and 1.70 MB in place of 2.49 MB
  on Linux. The guide has the [settings](docs/GUIDE.md#a-smaller-program-file).
- Markdown is read in about a third less time.
- `WindowOptions::max_fps` gives the rate that it says: a frame that came a little late no longer moves all later ones.
- On macOS 14 and later a long animation wakes the program about once a frame, and not twice: Metal's own display link
  paces it.
- Organza in a browser: new crate `organza-web`, which `organza-desktop` is when an app is built for `wasm32-wasip1`.
  WebGPU draws the page in a canvas.
- Organza on iOS and on Android: `organza-desktop` built for them fills the screen of a phone or a tablet. Metal draws
  there in `organza-macos`, and Vulkan in `organza-linux`. Used in the simulators, not yet on a real phone.
- Screen readers in a browser, on iOS and on Android: VoiceOver, TalkBack and the screen reader next to a browser find the
  page, press, and set sliders. The page scrolls along with them. New for that: `Ui::access_show`,
  `Ui::access_scroll` and `Ui::seen_bounds`, and in `organza_shell` `access::Wish` with `access::grant`, and `AccessBytes`.
- Fingers: `organza_shell::Touch` and `Shell::touch` scroll, throw, click, drag and press the second button.
  `Ui::drags_at` says whether a press at a place would start a drag.
- `organza_shell::text::drawn`: the text of a system that measures and draws whole texts, as a browser and Android do.
- Notifications of the system on macOS, Windows and Linux: `Ui::notify`, `Ui::notify_with`, whose closure runs on a
  click, and `Notification`. `Ui::bring_window_to_front` shows the window before all others.
- More windows than one on macOS, Windows and Linux: `Ui::open_window`, `Ui::in_window`, which runs a closure on the page
  of another window, `Ui::window_id`, and `on_window` for other threads. The program ends with its last window.
- `Theme::rolling_number`: a number whose digits roll to their next value.
- `El::line_height_times`: the distance between lines as a share of the size of the text.
- `Theme` has two more colours, `warning` and `success`: code that writes a `Theme` out field by field names them.
- A field without a name of its own has that of the box around it for screen readers, so `access_label` on a combobox or
  a number field names it. A `Status` whose words change is said again.
- `Ui::after` and `Ui::stop_timer`: a timer of one node, for which the platform sleeps. `Ui::set_tab_index` changes where
  Tab stops.
- Six more roles for screen readers, `TabList`, `Tab`, `RadioGroup`, `RadioButton`, `Progress` and `Status`, and
  `El::access_expanded` for what opens and closes. A new `Status` is said when it comes. `Access` and `AccessNode` have
  the new field `expanded`, and a `match` on `Role` has six more cases.
- New crate `organza-markdown`: Markdown with code colours and tables, updated block by block while it streams in.
- `El::enter_submits`: Enter submits a multi-line input, and Shift-Enter inserts a newline (`EditCommand::LineBreak`).
- `VirtualList` keeps the view still when rows above it are not as high as estimated, and a jump builds only the
  rows in view.
- A window gives memory back when it rests and when it is hidden: `Ui::trim_memory`, `Trim`, and `trim` on the
  renderers and on `Headless`. A hidden window draws nothing.
- `PageAlloc` in `organza-macos`: an allocator the app can turn on, which gives large blocks back to the kernel at once.
- `organza_macos::open` opens the window in a program that has an event loop and a menu bar of its own, and that goes on
  when the window closes. `organza_macos::bring_to_front` shows it again.
- `El::glass`: Liquid Glass, or the system's material on an older macOS, under a panel or the whole window.
- A layer that does not change takes less memory: its GPU buffer is dropped when the window rests, has at most an
  eighth to spare when it is big, and its second encode buffer is freed while other things animate.
- `organza-desktop` windows with their own title bar: `WindowOptions::decorations`, `min_size`, `icon` and `maximized`,
  `El::window_drag`, `Ui::minimize_window`, `Ui::toggle_maximize_window`, `Ui::close_window` and `Ui::window_maximized`.
- `WindowOptions::window_buttons`: a window without decorations keeps the close, minimize and zoom buttons of macOS over
  its page, at a place of the app's choice, and `Ui::window_buttons` says where they are.
- `WindowOptions::fit_screen`: a window larger than the main screen opens maximized, in `organza-desktop`.
- `El::hover_bg_gradient`, `El::active_bg_gradient` and `El::active_border_color`: more of a state's own paint.
- `Ui::set_zoom`: the zoom of the whole page, in `organza-desktop`.
- `skills/organza`: a skill for AI agents that write apps with Organza, and `AGENTS.md` for those that change Organza itself.
- A frame on macOS leaves out what is scrolled out of view and draws each plain panel once: 4 to 15 % less GPU time at
  Retina scale in eight of the nine scenes of `organza-perf` for the second alone.
- Nineteen more shapes of the pointer, such as `Cursor::ResizeNwse`, `Cursor::Copy`, `Cursor::Wait` and `Cursor::Hidden`,
  and `Cursor::ALL`. A `match` on `Cursor` has as many more cases.
- `El::truncate_start` puts the "…" of a text that does not fit at its start, so that its end stays in view.
- On macOS 14 the pointer over a border that resizes ended the program: its two shapes came with macOS 15.
- On Linux without the frame clock of the display server, the time to draw a frame was added to the wait for the next
  one, so an animation ran at 56 to 59 frames a second and not at 60.
- On Windows without a video card a scrolled list draws only the strip that came into view, where it drew up to twice its
  height, and a scrolled table moves its pixels, where it was drawn whole in every frame.
- `Value` in `organza-widgets`: the app reads and sets a checkbox, a switch, a slider or a select from outside it.
- `El::items_baseline` lines texts up on the baseline of their first line. It lined up the bottoms of their boxes.
- A PNG of a picture with no transparent pixel has no alpha channel, so the file is smaller.
- `WindowOptions::fonts` and `Text::with_app_fonts`: fonts the app ships, with the system's fonts for what they lack.
- `organza-desktop` draws a named family at its nearest weight when it lacks the one asked for, not with another family.
- Several shadows on one element, in the order of CSS, and inset ones: `El::shadows`, `El::hover_shadows`,
  `El::active_shadows`, `El::focus_shadows`, `Shadow::new`, `Shadow::inset`, `Shadows`. `Paint::shadow` and
  `Refine::shadow` are now the lists `Paint::shadows` and `Refine::shadows`, and `Shadow` has a new field, `inset`:
  code that writes a `Shadow` out field by field names it, or calls `Shadow::new`.
- `El::letter_spacing`: space after each character, in logical pixels, inherited by the texts inside. Two public
  structs have a new field for it: `TextStyle::letter_spacing`, and `FontSpec::ligatures`, which a `TextBackend` should
  follow.
- `El::hover_text_color`, `El::active_text_color` and `El::focus_text_color`: a text colour of a state, inherited by
  the texts and icons inside and eased with the transition.
- A variable font asked for a weight past the end of its weight axis is drawn at that end, not at its regular weight.
- A window resized while it is minimized on Linux keeps its size, so it is not blank when it is shown again.
- `App::frame` no longer runs after `App::closing` in `organza-desktop`.
- A window without decorations can be resized by its edges again after a press whose release went to another window.
- `Ui::modifiers`: the modifier keys held, for a handler such as a Shift-click that selects a range. `KeyModifiers`,
  `Key::modifiers` and `Ui::set_modifiers` come with it.
- A window that loses the keyboard while Shift or Control is held lets go of it in `organza-desktop`.
- `El::rotate` and `Transform::rotate`: a node and what is in it turned about its centre, and hit where it is drawn. A
  new angle lays out and encodes nothing, so a loading icon can turn every frame. `Transform` and
  `scene::DrawItem` have new fields: code that writes a `Transform` out field by field adds `rotate: 0.`, and a
  renderer of its own follows `DrawItem::turn` and `DrawItem::cut`.
- A frame on macOS takes less GPU time, 28 to 45 % in the nine scenes of `organza-perf`: the middles of opaque boxes
  are drawn first, and nothing under them is shaded.
- A frame on macOS leaves out what its clip hides, chooses the shader for each run of what is left, and shades only the
  drawn part of an arc: 3 to 12 % less GPU time in eight of the nine scenes of `organza-perf` on a Retina display.
- `organza-macos` calls the system through its own declarations, without `objc2` and the crates it needs. An app that
  gives `Renderer` its own layer or device uses `CAMetalLayer`, `MTLDevice` and `Retained` of `organza_macos`.
- An exception that AppKit raises while it calls Organza is reported with its name and reason, as in any app.
- Flexbox, block and absolute layout are Organza's own, without the crate `taffy`, and give the same boxes. A pass over
  a page that was laid out before allocates nothing. `organza::taffy` is gone: `El::style`, `Ui::set_style` and
  `Ui::style` use `organza::style::Style`, so `taffy::Dimension::length(1.)` is now `style::Dimension::Length(1.)`.
- A child of a grid with `contain` whose content overflows by another amount tells the grid at once.
- A text never seen before takes no memory of its own in Organza once the page is warm: its glyphs, its key and its
  node use what an earlier text left. A `TextBackend` of your own keeps working, and gains the same with the new
  `TextBackend::shape_into`.
- On macOS, Organza shapes simple text (Latin, Greek and Cyrillic words, numbers and common signs) itself once Core
  Text has shown it how a font does it. The glyphs and their places are those of Core Text to the last bit, and a new
  text of this kind makes no call into the system. New module `organza::font_tables`.
- The caret stops blinking, shown, ten seconds after the last edit or move.
- The rows of a `VirtualList` and the cells of a `VirtualGrid` more than 4 million pixels down are drawn as the first
  ones are. Their texts could stand a pixel lower. A list of rows whose height is no whole number keeps its length: one
  of 100,000 rows of 43.3 px lost 2,800 px at the first frame.
- `El::selection_color`: the fill behind selected text, in an input and on a page. A `Theme::text_field` has the focus
  colour of the theme there, where it had a blue in every theme.
- `El::on_focus_visible`: called when the focus begins to show in a node and when that ends. `Ui::used_keyboard` says
  whether the last press was of a key. A `Theme::tooltip` shows for the keyboard focus too, and the first widget of a
  `Theme::open_dialog` and the options of a `Theme::select` show the focus when a key opened them.
- The chosen option of a `Theme::select` has a check mark in the menu. It had the fill of the option under the pointer.
- The colour of a `Theme::switch` eases along with its knob.
- A wake time holds until a frame reaches it. The caret of an input blinks in a window that does nothing else; on macOS
  an earlier frame or an open panel no longer ends the wait of `Ui::wake_at`, a minimized window runs its frames too,
  and `on_main` can ask for a frame that is drawn only if something changes. A platform calls `Ui::start_frame` at the
  start of a frame and sleeps until `Ui::next_wake`, which replaces `Ui::take_wake`.
- `El::on_press`: a press of any pointer button, with the count of presses in a row, the modifier keys and the point,
  for a double press or a context menu. `PressEvent`, `PointerButton` and `Event::ButtonDown` come with it. On macOS a
  Control-click is now a press of the secondary button, and it no longer clicks.
- `El::truncate_middle`: a text on one line with the `…` in its middle, so that its start and its end are both in view.
  `TextStyle` has a new field for it, `ellipsis`, and `text::Ellipsis` says where the `…` stands.
- An `Image` can be made on another thread and sent to the one with the `Ui`: its pixels are in an `Arc`, not in an
  `Rc`. `decode_image` keeps nothing of the images before on such a thread.
- `load_image_within` and `decode_image_within` in `organza-macos`: an image decoded at the size it is shown in,
  upright. A photo of 24 million pixels takes 7 to 16 MB on its way from its file to 512 pixels, not 220 to 330 MB.
- `Role::List` and `Role::ListItem`, `El::access_selected` and `El::access_disabled`: a screen reader hears which items
  of a list are chosen, and which controls cannot be used now.
- macOS: the page and the app get the keys of the menu bar's own items, such as Command-W and Command-A, before the bar
  does. An app with tabs can close one with Command-W.
- `Theme::open_menu` in `organza-widgets`: a context menu at a point of the window, made of the same `Menu` as the menu
  bar. `MenuItem::danger`, `Theme::danger` and `Key::label`, the text of a key such as `⇧⌘N`, come with it.
- `VirtualGrid`: a grid, or a list of equal rows, that has only the cells in view and uses them again. Its cost does not
  depend on the number of items. `Access::index` says where such an item is in its list, and a list is read in that
  order.
- `Ui::set_icon` and `Ui::set_placeholder` change the icon of a node and the placeholder of an input without a layout.
- `WindowOptions::min_size` works on macOS too.
- New crate `organza-files`: a folder read into a compact sorted list, with other orders, a search by name and a watch
  for changes.
- `load_image_covering` in `organza-desktop`: an image file decoded to fill a box, without what the box would cut off,
  and the way up that its file says. On Linux gdk-pixbuf decodes it. `organza-macos` and `organza-windows` have
  `decode_image_covering` too.
- `Key` names the function keys, `f1` to `f12`: in `App::key`, `on_key`, key bindings and menus, on every platform.
- `El::disabled` and `Ui::set_disabled`: a node and all it holds is off for the pointer, the keyboard and a screen
  reader, and on again.
- `Ui::dismiss_on_resize`: an overlay at a point is dismissed when the window changes its size. A context menu is.
- A screen reader can press a control or a list item that has an `on_press` and no `on_click`.
- `AnchorAlign::End`: an overlay with its right edge on the right edge of its anchor.
- `Ui::set_access` asks for a frame only when it changes something.
- `Listing::places_in` in `organza-files`: where each entry of a listing is in a newer one, to keep a selection.
- `copy`, `rename`, `relocate` and `trash` in `organza-files`, on macOS, Windows and Linux: files and folders are copied
  with all that belongs to them, moved between disks and put in the Trash or the Recycle Bin, and nothing is ever
  written over. `Moved` says whether the original is gone, and `clear_unfinished` removes the copies of a program that
  was killed.
- `copy` and `relocate` in `organza-files` copy the small files of a folder several at a time on Windows and Linux, unless
  a disk has a head to move. On Windows `relocate` also waits for them side by side.
- `delete` in `organza-files`: a file or a folder removed for good, with all that is in it. It says what is gone and what
  could not be removed, goes on with the rest, and stops when it is told to. It follows no link, also not one that
  another program puts in the place of a folder while it runs, so nothing outside of the folder is removed.
- `disks`, `user_folder`, `real_path` and `open` in `organza-files`: the disks of the computer, the user's own folders
  such as Downloads, a path without links, and a file given to the program that opens it.
- `Watch` in `organza-files` is told of a change by the system on Windows and Linux too. It looks once a second only
  where the system says nothing, as for a folder of the network.
- `FileId` in `organza-files`: the number that a disk gives a file, to know it again under another name.
- `Ui::copy_files` and `Ui::copied_files`: files that are copied and pasted, also with the Finder, the Explorer and the
  file managers of Linux. `Clipboard` has `read_files` and `write_files` for it, which do nothing unless a clipboard of
  your own has them.
- `organza-markdown` reads Markdown itself, without the crate `pulldown-cmark`, so the libraries for macOS depend on no
  other crate. It gives the same blocks but for a few rare texts, such as `[a]\[b]` or a task whose text is a heading,
  which are listed with their reasons in `record_tests.rs`. No text takes a time that grows faster than its length.
- A page that asks for ticks gets one for each frame its display shows in `organza-desktop`, not 60 a second.
- New crate `organza-windows`: Windows without another crate, through Organza's own declarations of Win32, Direct3D 11,
  DirectWrite, WIC and UI Automation. `organza-desktop` is this crate on Windows, so an app changes nothing. It no
  longer brings `wgpu`, `winit`, `cosmic-text` and what they need. What an app sees there:
  - the window is shown with its first frame in it, and is drawn while the user moves or resizes it;
  - a window that others cover draws nothing and gives memory back;
  - files are dropped on the node under the pointer, not at the last place it had before the drag;
  - only what changed is drawn. Without a GPU the system's software adapter draws the page, and a scroll moves the
    pixels that are there. `ORGANZA_PARTIAL_REDRAW=0` draws each frame whole.
- Screen readers on Windows, such as Narrator, and on Linux, such as Orca, read the page, press, adjust and edit its
  controls, and hear what changes.
- Screen readers walk the text of an input by letters, words and lines, select in it, hear where the caret goes and
  know where each letter is, on macOS, Windows and Linux.
- `Ui::input_rects`, `Ui::input_offset_at`, `Ui::input_lines`, `Ui::input_stops` and `Ui::input_seen`: where the letters
  of an input are, which one is at a place, how its text wraps, where its caret can stand, and what its box shows.
  `Rect::union` is the smallest box around two.
- The system's dialogs that open and save files and choose a folder, on macOS, Windows and Linux: `Ui::choose_files`,
  `FileDialog`, with a title and a word on the button of your own. A window of your own takes them with `Ui::take_file_dialog` and answers with `Ui::answer_file_dialog`.
- New crate `organza-linux`: Linux without another crate, through Organza's own declarations of Vulkan, Wayland, X11,
  HarfBuzz, FreeType, fontconfig and D-Bus. `organza-desktop` is this crate on Linux, so an app changes nothing. It no
  longer brings `wgpu`, `winit`, `cosmic-text`, `arboard` and what they need. What an app sees there:
  - a window that another compositor than GNOME's would decorate has a title bar and a shadow in GNOME too;
  - files can be dropped on a window of Wayland, and on X11 they go to the node under the pointer;
  - the pointer has the theme of the desktop, and `dark_appearance` says what the desktop's settings say;
  - only what changed is drawn, with a GPU and without. `ORGANZA_PARTIAL_REDRAW=0` draws each frame whole.
- `organza-desktop` is `organza-macos` on macOS, so it depends on no other crate on any system, and `Text` there is
  `CoreText`. What was only in `organza-desktop` is in `organza-macos` too: windows with their own title bar and the
  other fields of `WindowOptions`, `Ui::set_zoom`, fonts the app ships (`CoreText::with_app_fonts`, `with_fonts`),
  `Headless::with_text` and `Headless::pixels`. `Renderer::capture`, `Renderer::draw_offscreen` and `Headless::draw`
  answer with an `io::Result`, and a size that no texture has is an error. `Headless::draw_timed` says how long the
  GPU took.
- A family that is not installed gives the system's font on macOS, not one that the system picks for the name.
- Shortcuts with a sign, such as Control-comma or Control-[, work on layouts that are not Latin on Windows and Linux
  too, as those with a letter or a digit do.
- Depth: `El::pose`, `hover_pose` and `active_pose` turn a node out of the page, seen in perspective, with sharp text, smooth
  edges and hit testing where it is drawn. `El::z_index` and `Ui::set_z_index` say which sibling is on top.
- Seven widgets in depth: `Theme::card_ring`, `Theme::card_flow`, `Theme::card_pile`, `Theme::tilt_card`, `Theme::flip_card`,
  `Theme::raised_button` and `Theme::loading_screen`.
- Ten widgets that move for a reason: `Theme::launch_bar`, `Theme::opening_card`, `Theme::island`, `Theme::before_after`,
  `Theme::wheel_picker`, `Theme::work_button` with `Work`, `Theme::hold_button`, `Theme::busy_card`, `Theme::endless_row` and
  `Theme::confetti`. The example `motion` shows them on a page. New for that: `Ui::disabled` tells whether a node is turned off.
- Widgets for every day: `Theme::board` with `BoardColumn`, `BoardCard` and `BoardOptions`, `Theme::sortable`,
  `Theme::date_range_picker` with `Theme::range_calendar`, `Theme::range_slider` with `RangeOptions`, `Theme::file_drop` with
  `FileDropOptions`, `Theme::file_row` with `FileState`, `FileAct` and `FileRowOptions`, `Theme::timeline` with `TimelineItem`,
  `Theme::activity_grid` with `ActivityOptions`, `Theme::picture_grid` and `Theme::open_pictures` with `Picture` and
  `PictureOptions`, `Theme::open_tour` with `TourStep` and `TourOptions`, and `Theme::dark_switch` with `theme_wave`. The example
  `everyday` shows them on a page.
- Toasts lie on each other as a pile that spreads under the pointer, and a pull to the right takes one away. `Toasts::add` shows a
  `Toast` with a sign, more words and a button, `Toasts::task` one for something that goes on, with a `ToastTask`, and
  `Toasts::set_theme` gives the next ones another look. They have the surface and the border of the theme.
- An image can have a round hole that shows what is behind it: `ImageFill::hole` with `Hole`. An `ImageFill` written out field by
  field needs `hole: None`.
- Three widgets for an assistant: `Theme::voice_bead` with `Voice`, a ball that moves with a voice, `Theme::prompt_box` with
  `PromptBox` and `Attachment`, a box to ask in with a light round it while the answer comes, and `Theme::thinking_steps` with
  `ThinkingSteps`. The example `assistant` shows them on a page. New for that: `organza_shaders::bead`.
- Two widgets to plan on, with all carried by the pointer, a finger or the keys: `Theme::node_graph` with `GraphNode`,
  `GraphLayout`, `GraphLink` and `GraphOptions`, nodes with links between them, and `Theme::day_plan` with `PlanTask` and
  `PlanSpan`, a plan by days. The example `boards` shows them on a page beside a `Theme::board`. New for that:
  `Ui::cancel_click`, for a press that has become a drag, and `BoardColumn::most`, which warns of too many cards in a column.
- Two widgets for data that lives: `Theme::globe` with `Globe` and `GlobePlace`, a globe on which light flies between places, and
  `Theme::flow_ribbons` with `FlowRibbons`, how much goes from where to where. The example `live_data` shows them on a page
  with an `activity_grid`, whose days come in as a wave, swell at the pointer and go from one colour to the next. They get smaller
  where the page is narrow, before the grid scrolls.
- `Theme::notice_pile` with `NoticePile`, `Notice` and `NoticeOptions`: notifications that lie on each other, spread to a list under
  the pointer, and are thrown away to a side.
- `PictureOptions::wall` makes a `Theme::picture_grid` a wall of photos: columns in which each is as high as its shape makes it. The
  photos come one after the other, and glide to their places when the columns or the photos change. An open photo is not on the page
  too, the page shows blurred behind it, a fast drag turns or closes it, and the arrow keys go over the small ones. A
  `PictureOptions` written out field by field needs `wall: false`.
- The light of `Theme::open_tour` takes the corners of the part, sends out two waves when it is there, and the panel points at it. It
  stands beside a high part, and a press on the part goes on. The example `album` shows the wall, the pile and the tour on a page.
