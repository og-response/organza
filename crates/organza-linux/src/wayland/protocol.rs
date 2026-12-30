//! The interfaces of Wayland that the window uses: their requests, their events and what each takes.
//! Made by `tools/wayland.py`: change that instead.
#![allow(dead_code)]

use crate::sys::wayland::{Interface, interface, plain, with};

/// Which interface an event came through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Registry,
    Callback,
    Compositor,
    ShmPool,
    Shm,
    Buffer,
    DataOffer,
    DataSource,
    DataDevice,
    DataDeviceManager,
    Surface,
    Seat,
    Pointer,
    Keyboard,
    Output,
    Region,
    Subcompositor,
    Subsurface,
    WmBase,
    XdgSurface,
    Toplevel,
    DecorationManager,
    ToplevelDecoration,
    Viewporter,
    Viewport,
    FractionalScaleManager,
    FractionalScale,
    CursorShapeManager,
    CursorShapeDevice,
    TextInput,
    TextInputManager,
    Activation,
    ActivationToken,
    ToplevelIconManager,
    ToplevelIcon,
    Exporter,
    Exported,
    /// One that only the tests use.
    #[cfg(test)]
    Test,
}

pub static REGISTRY: Interface = interface(
    Kind::Registry,
    c"wl_registry",
    1,
    &[plain(c"bind", c"usun")],
    &[plain(c"global", c"usu"), plain(c"global_remove", c"u")],
);

pub static CALLBACK: Interface = interface(Kind::Callback, c"wl_callback", 1, &[], &[plain(c"done", c"u")]);

pub static COMPOSITOR: Interface = interface(
    Kind::Compositor,
    c"wl_compositor",
    6,
    &[with(c"create_surface", c"n", &[Some(&SURFACE)]), with(c"create_region", c"n", &[Some(&REGION)])],
    &[],
);

pub static SHM_POOL: Interface = interface(
    Kind::ShmPool,
    c"wl_shm_pool",
    1,
    &[
        with(c"create_buffer", c"niiiiu", &[Some(&BUFFER), None, None, None, None, None]),
        plain(c"destroy", c""),
        plain(c"resize", c"i"),
    ],
    &[],
);

pub static SHM: Interface = interface(
    Kind::Shm,
    c"wl_shm",
    1,
    &[with(c"create_pool", c"nhi", &[Some(&SHM_POOL), None, None])],
    &[plain(c"format", c"u")],
);

pub static BUFFER: Interface =
    interface(Kind::Buffer, c"wl_buffer", 1, &[plain(c"destroy", c"")], &[plain(c"release", c"")]);

pub static DATA_OFFER: Interface = interface(
    Kind::DataOffer,
    c"wl_data_offer",
    3,
    &[
        plain(c"accept", c"u?s"),
        plain(c"receive", c"sh"),
        plain(c"destroy", c""),
        plain(c"finish", c"3"),
        plain(c"set_actions", c"3uu"),
    ],
    &[plain(c"offer", c"s"), plain(c"source_actions", c"3u"), plain(c"action", c"3u")],
);

pub static DATA_SOURCE: Interface = interface(
    Kind::DataSource,
    c"wl_data_source",
    3,
    &[plain(c"offer", c"s"), plain(c"destroy", c""), plain(c"set_actions", c"3u")],
    &[
        plain(c"target", c"?s"),
        plain(c"send", c"sh"),
        plain(c"cancelled", c""),
        plain(c"dnd_drop_performed", c"3"),
        plain(c"dnd_finished", c"3"),
        plain(c"action", c"3u"),
    ],
);

pub static DATA_DEVICE: Interface = interface(
    Kind::DataDevice,
    c"wl_data_device",
    3,
    &[
        with(c"start_drag", c"?oo?ou", &[Some(&DATA_SOURCE), Some(&SURFACE), Some(&SURFACE), None]),
        with(c"set_selection", c"?ou", &[Some(&DATA_SOURCE), None]),
        plain(c"release", c"2"),
    ],
    &[
        with(c"data_offer", c"n", &[Some(&DATA_OFFER)]),
        with(c"enter", c"uoff?o", &[None, Some(&SURFACE), None, None, Some(&DATA_OFFER)]),
        plain(c"leave", c""),
        plain(c"motion", c"uff"),
        plain(c"drop", c""),
        with(c"selection", c"?o", &[Some(&DATA_OFFER)]),
    ],
);

pub static DATA_DEVICE_MANAGER: Interface = interface(
    Kind::DataDeviceManager,
    c"wl_data_device_manager",
    3,
    &[
        with(c"create_data_source", c"n", &[Some(&DATA_SOURCE)]),
        with(c"get_data_device", c"no", &[Some(&DATA_DEVICE), Some(&SEAT)]),
    ],
    &[],
);

pub static SURFACE: Interface = interface(
    Kind::Surface,
    c"wl_surface",
    6,
    &[
        plain(c"destroy", c""),
        with(c"attach", c"?oii", &[Some(&BUFFER), None, None]),
        plain(c"damage", c"iiii"),
        with(c"frame", c"n", &[Some(&CALLBACK)]),
        with(c"set_opaque_region", c"?o", &[Some(&REGION)]),
        with(c"set_input_region", c"?o", &[Some(&REGION)]),
        plain(c"commit", c""),
        plain(c"set_buffer_transform", c"2i"),
        plain(c"set_buffer_scale", c"3i"),
        plain(c"damage_buffer", c"4iiii"),
        plain(c"offset", c"5ii"),
    ],
    &[
        with(c"enter", c"o", &[Some(&OUTPUT)]),
        with(c"leave", c"o", &[Some(&OUTPUT)]),
        plain(c"preferred_buffer_scale", c"6i"),
        plain(c"preferred_buffer_transform", c"6u"),
    ],
);

pub static SEAT: Interface = interface(
    Kind::Seat,
    c"wl_seat",
    8,
    &[
        with(c"get_pointer", c"n", &[Some(&POINTER)]),
        with(c"get_keyboard", c"n", &[Some(&KEYBOARD)]),
        plain(c"get_touch", c"n"),
        plain(c"release", c"5"),
    ],
    &[plain(c"capabilities", c"u"), plain(c"name", c"2s")],
);

pub static POINTER: Interface = interface(
    Kind::Pointer,
    c"wl_pointer",
    8,
    &[with(c"set_cursor", c"u?oii", &[None, Some(&SURFACE), None, None]), plain(c"release", c"3")],
    &[
        with(c"enter", c"uoff", &[None, Some(&SURFACE), None, None]),
        with(c"leave", c"uo", &[None, Some(&SURFACE)]),
        plain(c"motion", c"uff"),
        plain(c"button", c"uuuu"),
        plain(c"axis", c"uuf"),
        plain(c"frame", c"5"),
        plain(c"axis_source", c"5u"),
        plain(c"axis_stop", c"5uu"),
        plain(c"axis_discrete", c"5ui"),
        plain(c"axis_value120", c"8ui"),
    ],
);

pub static KEYBOARD: Interface = interface(
    Kind::Keyboard,
    c"wl_keyboard",
    8,
    &[plain(c"release", c"3")],
    &[
        plain(c"keymap", c"uhu"),
        with(c"enter", c"uoa", &[None, Some(&SURFACE), None]),
        with(c"leave", c"uo", &[None, Some(&SURFACE)]),
        plain(c"key", c"uuuu"),
        plain(c"modifiers", c"uuuuu"),
        plain(c"repeat_info", c"4ii"),
    ],
);

pub static OUTPUT: Interface = interface(
    Kind::Output,
    c"wl_output",
    4,
    &[plain(c"release", c"3")],
    &[
        plain(c"geometry", c"iiiiissi"),
        plain(c"mode", c"uiii"),
        plain(c"done", c"2"),
        plain(c"scale", c"2i"),
        plain(c"name", c"4s"),
        plain(c"description", c"4s"),
    ],
);

pub static REGION: Interface = interface(
    Kind::Region,
    c"wl_region",
    1,
    &[plain(c"destroy", c""), plain(c"add", c"iiii"), plain(c"subtract", c"iiii")],
    &[],
);

pub static SUBCOMPOSITOR: Interface = interface(
    Kind::Subcompositor,
    c"wl_subcompositor",
    1,
    &[plain(c"destroy", c""), with(c"get_subsurface", c"noo", &[Some(&SUBSURFACE), Some(&SURFACE), Some(&SURFACE)])],
    &[],
);

pub static SUBSURFACE: Interface = interface(
    Kind::Subsurface,
    c"wl_subsurface",
    1,
    &[
        plain(c"destroy", c""),
        plain(c"set_position", c"ii"),
        with(c"place_above", c"o", &[Some(&SURFACE)]),
        with(c"place_below", c"o", &[Some(&SURFACE)]),
        plain(c"set_sync", c""),
        plain(c"set_desync", c""),
    ],
    &[],
);

pub static WM_BASE: Interface = interface(
    Kind::WmBase,
    c"xdg_wm_base",
    6,
    &[
        plain(c"destroy", c""),
        plain(c"create_positioner", c"n"),
        with(c"get_xdg_surface", c"no", &[Some(&XDG_SURFACE), Some(&SURFACE)]),
        plain(c"pong", c"u"),
    ],
    &[plain(c"ping", c"u")],
);

pub static XDG_SURFACE: Interface = interface(
    Kind::XdgSurface,
    c"xdg_surface",
    6,
    &[
        plain(c"destroy", c""),
        with(c"get_toplevel", c"n", &[Some(&TOPLEVEL)]),
        with(c"get_popup", c"n?oo", &[None, Some(&XDG_SURFACE), None]),
        plain(c"set_window_geometry", c"iiii"),
        plain(c"ack_configure", c"u"),
    ],
    &[plain(c"configure", c"u")],
);

pub static TOPLEVEL: Interface = interface(
    Kind::Toplevel,
    c"xdg_toplevel",
    6,
    &[
        plain(c"destroy", c""),
        with(c"set_parent", c"?o", &[Some(&TOPLEVEL)]),
        plain(c"set_title", c"s"),
        plain(c"set_app_id", c"s"),
        with(c"show_window_menu", c"ouii", &[Some(&SEAT), None, None, None]),
        with(c"move", c"ou", &[Some(&SEAT), None]),
        with(c"resize", c"ouu", &[Some(&SEAT), None, None]),
        plain(c"set_max_size", c"ii"),
        plain(c"set_min_size", c"ii"),
        plain(c"set_maximized", c""),
        plain(c"unset_maximized", c""),
        with(c"set_fullscreen", c"?o", &[Some(&OUTPUT)]),
        plain(c"unset_fullscreen", c""),
        plain(c"set_minimized", c""),
    ],
    &[
        plain(c"configure", c"iia"),
        plain(c"close", c""),
        plain(c"configure_bounds", c"4ii"),
        plain(c"wm_capabilities", c"5a"),
    ],
);

pub static DECORATION_MANAGER: Interface = interface(
    Kind::DecorationManager,
    c"zxdg_decoration_manager_v1",
    1,
    &[plain(c"destroy", c""), with(c"get_toplevel_decoration", c"no", &[Some(&TOPLEVEL_DECORATION), Some(&TOPLEVEL)])],
    &[],
);

pub static TOPLEVEL_DECORATION: Interface = interface(
    Kind::ToplevelDecoration,
    c"zxdg_toplevel_decoration_v1",
    1,
    &[plain(c"destroy", c""), plain(c"set_mode", c"u"), plain(c"unset_mode", c"")],
    &[plain(c"configure", c"u")],
);

pub static VIEWPORTER: Interface = interface(
    Kind::Viewporter,
    c"wp_viewporter",
    1,
    &[plain(c"destroy", c""), with(c"get_viewport", c"no", &[Some(&VIEWPORT), Some(&SURFACE)])],
    &[],
);

pub static VIEWPORT: Interface = interface(
    Kind::Viewport,
    c"wp_viewport",
    1,
    &[plain(c"destroy", c""), plain(c"set_source", c"ffff"), plain(c"set_destination", c"ii")],
    &[],
);

pub static FRACTIONAL_SCALE_MANAGER: Interface = interface(
    Kind::FractionalScaleManager,
    c"wp_fractional_scale_manager_v1",
    1,
    &[plain(c"destroy", c""), with(c"get_fractional_scale", c"no", &[Some(&FRACTIONAL_SCALE), Some(&SURFACE)])],
    &[],
);

pub static FRACTIONAL_SCALE: Interface = interface(
    Kind::FractionalScale,
    c"wp_fractional_scale_v1",
    1,
    &[plain(c"destroy", c"")],
    &[plain(c"preferred_scale", c"u")],
);

pub static CURSOR_SHAPE_MANAGER: Interface = interface(
    Kind::CursorShapeManager,
    c"wp_cursor_shape_manager_v1",
    1,
    &[
        plain(c"destroy", c""),
        with(c"get_pointer", c"no", &[Some(&CURSOR_SHAPE_DEVICE), Some(&POINTER)]),
        with(c"get_tablet_tool_v2", c"no", &[Some(&CURSOR_SHAPE_DEVICE), None]),
    ],
    &[],
);

pub static CURSOR_SHAPE_DEVICE: Interface = interface(
    Kind::CursorShapeDevice,
    c"wp_cursor_shape_device_v1",
    1,
    &[plain(c"destroy", c""), plain(c"set_shape", c"uu")],
    &[],
);

pub static TEXT_INPUT: Interface = interface(
    Kind::TextInput,
    c"zwp_text_input_v3",
    1,
    &[
        plain(c"destroy", c""),
        plain(c"enable", c""),
        plain(c"disable", c""),
        plain(c"set_surrounding_text", c"sii"),
        plain(c"set_text_change_cause", c"u"),
        plain(c"set_content_type", c"uu"),
        plain(c"set_cursor_rectangle", c"iiii"),
        plain(c"commit", c""),
    ],
    &[
        with(c"enter", c"o", &[Some(&SURFACE)]),
        with(c"leave", c"o", &[Some(&SURFACE)]),
        plain(c"preedit_string", c"?sii"),
        plain(c"commit_string", c"?s"),
        plain(c"delete_surrounding_text", c"uu"),
        plain(c"done", c"u"),
    ],
);

pub static TEXT_INPUT_MANAGER: Interface = interface(
    Kind::TextInputManager,
    c"zwp_text_input_manager_v3",
    1,
    &[plain(c"destroy", c""), with(c"get_text_input", c"no", &[Some(&TEXT_INPUT), Some(&SEAT)])],
    &[],
);

pub static ACTIVATION: Interface = interface(
    Kind::Activation,
    c"xdg_activation_v1",
    1,
    &[
        plain(c"destroy", c""),
        with(c"get_activation_token", c"n", &[Some(&ACTIVATION_TOKEN)]),
        with(c"activate", c"so", &[None, Some(&SURFACE)]),
    ],
    &[],
);

pub static ACTIVATION_TOKEN: Interface = interface(
    Kind::ActivationToken,
    c"xdg_activation_token_v1",
    1,
    &[
        with(c"set_serial", c"uo", &[None, Some(&SEAT)]),
        plain(c"set_app_id", c"s"),
        with(c"set_surface", c"o", &[Some(&SURFACE)]),
        plain(c"commit", c""),
        plain(c"destroy", c""),
    ],
    &[plain(c"done", c"s")],
);

pub static TOPLEVEL_ICON_MANAGER: Interface = interface(
    Kind::ToplevelIconManager,
    c"xdg_toplevel_icon_manager_v1",
    1,
    &[
        plain(c"destroy", c""),
        with(c"create_icon", c"n", &[Some(&TOPLEVEL_ICON)]),
        with(c"set_icon", c"o?o", &[Some(&TOPLEVEL), Some(&TOPLEVEL_ICON)]),
    ],
    &[plain(c"icon_size", c"i"), plain(c"done", c"")],
);

pub static TOPLEVEL_ICON: Interface = interface(
    Kind::ToplevelIcon,
    c"xdg_toplevel_icon_v1",
    1,
    &[plain(c"destroy", c""), plain(c"set_name", c"s"), with(c"add_buffer", c"oi", &[Some(&BUFFER), None])],
    &[],
);

pub static EXPORTER: Interface = interface(
    Kind::Exporter,
    c"zxdg_exporter_v2",
    1,
    &[plain(c"destroy", c""), with(c"export_toplevel", c"no", &[Some(&EXPORTED), Some(&SURFACE)])],
    &[],
);

pub static EXPORTED: Interface =
    interface(Kind::Exported, c"zxdg_exported_v2", 1, &[plain(c"destroy", c"")], &[plain(c"handle", c"s")]);

pub mod registry {
    pub const BIND: u32 = 0;
    pub const ON_GLOBAL: u32 = 0;
    pub const ON_GLOBAL_REMOVE: u32 = 1;
}

pub mod callback {
    pub const ON_DONE: u32 = 0;
}

pub mod compositor {
    pub const CREATE_SURFACE: u32 = 0;
    pub const CREATE_REGION: u32 = 1;
}

pub mod shm_pool {
    pub const CREATE_BUFFER: u32 = 0;
    pub const DESTROY: u32 = 1;
    pub const RESIZE: u32 = 2;
}

pub mod shm {
    pub const CREATE_POOL: u32 = 0;
    pub const ON_FORMAT: u32 = 0;
}

pub mod buffer {
    pub const DESTROY: u32 = 0;
    pub const ON_RELEASE: u32 = 0;
}

pub mod data_offer {
    pub const ACCEPT: u32 = 0;
    pub const RECEIVE: u32 = 1;
    pub const DESTROY: u32 = 2;
    pub const FINISH: u32 = 3;
    pub const SET_ACTIONS: u32 = 4;
    pub const ON_OFFER: u32 = 0;
    pub const ON_SOURCE_ACTIONS: u32 = 1;
    pub const ON_ACTION: u32 = 2;
}

pub mod data_source {
    pub const OFFER: u32 = 0;
    pub const DESTROY: u32 = 1;
    pub const SET_ACTIONS: u32 = 2;
    pub const ON_TARGET: u32 = 0;
    pub const ON_SEND: u32 = 1;
    pub const ON_CANCELLED: u32 = 2;
    pub const ON_DND_DROP_PERFORMED: u32 = 3;
    pub const ON_DND_FINISHED: u32 = 4;
    pub const ON_ACTION: u32 = 5;
}

pub mod data_device {
    pub const START_DRAG: u32 = 0;
    pub const SET_SELECTION: u32 = 1;
    pub const RELEASE: u32 = 2;
    pub const ON_DATA_OFFER: u32 = 0;
    pub const ON_ENTER: u32 = 1;
    pub const ON_LEAVE: u32 = 2;
    pub const ON_MOTION: u32 = 3;
    pub const ON_DROP: u32 = 4;
    pub const ON_SELECTION: u32 = 5;
}

pub mod data_device_manager {
    pub const CREATE_DATA_SOURCE: u32 = 0;
    pub const GET_DATA_DEVICE: u32 = 1;
}

pub mod surface {
    pub const DESTROY: u32 = 0;
    pub const ATTACH: u32 = 1;
    pub const DAMAGE: u32 = 2;
    pub const FRAME: u32 = 3;
    pub const SET_OPAQUE_REGION: u32 = 4;
    pub const SET_INPUT_REGION: u32 = 5;
    pub const COMMIT: u32 = 6;
    pub const SET_BUFFER_TRANSFORM: u32 = 7;
    pub const SET_BUFFER_SCALE: u32 = 8;
    pub const DAMAGE_BUFFER: u32 = 9;
    pub const OFFSET: u32 = 10;
    pub const ON_ENTER: u32 = 0;
    pub const ON_LEAVE: u32 = 1;
    pub const ON_PREFERRED_BUFFER_SCALE: u32 = 2;
    pub const ON_PREFERRED_BUFFER_TRANSFORM: u32 = 3;
}

pub mod seat {
    pub const GET_POINTER: u32 = 0;
    pub const GET_KEYBOARD: u32 = 1;
    pub const GET_TOUCH: u32 = 2;
    pub const RELEASE: u32 = 3;
    pub const ON_CAPABILITIES: u32 = 0;
    pub const ON_NAME: u32 = 1;
}

pub mod pointer {
    pub const SET_CURSOR: u32 = 0;
    pub const RELEASE: u32 = 1;
    pub const ON_ENTER: u32 = 0;
    pub const ON_LEAVE: u32 = 1;
    pub const ON_MOTION: u32 = 2;
    pub const ON_BUTTON: u32 = 3;
    pub const ON_AXIS: u32 = 4;
    pub const ON_FRAME: u32 = 5;
    pub const ON_AXIS_SOURCE: u32 = 6;
    pub const ON_AXIS_STOP: u32 = 7;
    pub const ON_AXIS_DISCRETE: u32 = 8;
    pub const ON_AXIS_VALUE120: u32 = 9;
}

pub mod keyboard {
    pub const RELEASE: u32 = 0;
    pub const ON_KEYMAP: u32 = 0;
    pub const ON_ENTER: u32 = 1;
    pub const ON_LEAVE: u32 = 2;
    pub const ON_KEY: u32 = 3;
    pub const ON_MODIFIERS: u32 = 4;
    pub const ON_REPEAT_INFO: u32 = 5;
}

pub mod output {
    pub const RELEASE: u32 = 0;
    pub const ON_GEOMETRY: u32 = 0;
    pub const ON_MODE: u32 = 1;
    pub const ON_DONE: u32 = 2;
    pub const ON_SCALE: u32 = 3;
    pub const ON_NAME: u32 = 4;
    pub const ON_DESCRIPTION: u32 = 5;
}

pub mod region {
    pub const DESTROY: u32 = 0;
    pub const ADD: u32 = 1;
    pub const SUBTRACT: u32 = 2;
}

pub mod subcompositor {
    pub const DESTROY: u32 = 0;
    pub const GET_SUBSURFACE: u32 = 1;
}

pub mod subsurface {
    pub const DESTROY: u32 = 0;
    pub const SET_POSITION: u32 = 1;
    pub const PLACE_ABOVE: u32 = 2;
    pub const PLACE_BELOW: u32 = 3;
    pub const SET_SYNC: u32 = 4;
    pub const SET_DESYNC: u32 = 5;
}

pub mod wm_base {
    pub const DESTROY: u32 = 0;
    pub const CREATE_POSITIONER: u32 = 1;
    pub const GET_XDG_SURFACE: u32 = 2;
    pub const PONG: u32 = 3;
    pub const ON_PING: u32 = 0;
}

pub mod xdg_surface {
    pub const DESTROY: u32 = 0;
    pub const GET_TOPLEVEL: u32 = 1;
    pub const GET_POPUP: u32 = 2;
    pub const SET_WINDOW_GEOMETRY: u32 = 3;
    pub const ACK_CONFIGURE: u32 = 4;
    pub const ON_CONFIGURE: u32 = 0;
}

pub mod toplevel {
    pub const DESTROY: u32 = 0;
    pub const SET_PARENT: u32 = 1;
    pub const SET_TITLE: u32 = 2;
    pub const SET_APP_ID: u32 = 3;
    pub const SHOW_WINDOW_MENU: u32 = 4;
    pub const MOVE: u32 = 5;
    pub const RESIZE: u32 = 6;
    pub const SET_MAX_SIZE: u32 = 7;
    pub const SET_MIN_SIZE: u32 = 8;
    pub const SET_MAXIMIZED: u32 = 9;
    pub const UNSET_MAXIMIZED: u32 = 10;
    pub const SET_FULLSCREEN: u32 = 11;
    pub const UNSET_FULLSCREEN: u32 = 12;
    pub const SET_MINIMIZED: u32 = 13;
    pub const ON_CONFIGURE: u32 = 0;
    pub const ON_CLOSE: u32 = 1;
    pub const ON_CONFIGURE_BOUNDS: u32 = 2;
    pub const ON_WM_CAPABILITIES: u32 = 3;
}

pub mod decoration_manager {
    pub const DESTROY: u32 = 0;
    pub const GET_TOPLEVEL_DECORATION: u32 = 1;
}

pub mod toplevel_decoration {
    pub const DESTROY: u32 = 0;
    pub const SET_MODE: u32 = 1;
    pub const UNSET_MODE: u32 = 2;
    pub const ON_CONFIGURE: u32 = 0;
}

pub mod viewporter {
    pub const DESTROY: u32 = 0;
    pub const GET_VIEWPORT: u32 = 1;
}

pub mod viewport {
    pub const DESTROY: u32 = 0;
    pub const SET_SOURCE: u32 = 1;
    pub const SET_DESTINATION: u32 = 2;
}

pub mod fractional_scale_manager {
    pub const DESTROY: u32 = 0;
    pub const GET_FRACTIONAL_SCALE: u32 = 1;
}

pub mod fractional_scale {
    pub const DESTROY: u32 = 0;
    pub const ON_PREFERRED_SCALE: u32 = 0;
}

pub mod cursor_shape_manager {
    pub const DESTROY: u32 = 0;
    pub const GET_POINTER: u32 = 1;
    pub const GET_TABLET_TOOL_V2: u32 = 2;
}

pub mod cursor_shape_device {
    pub const DESTROY: u32 = 0;
    pub const SET_SHAPE: u32 = 1;
}

pub mod text_input {
    pub const DESTROY: u32 = 0;
    pub const ENABLE: u32 = 1;
    pub const DISABLE: u32 = 2;
    pub const SET_SURROUNDING_TEXT: u32 = 3;
    pub const SET_TEXT_CHANGE_CAUSE: u32 = 4;
    pub const SET_CONTENT_TYPE: u32 = 5;
    pub const SET_CURSOR_RECTANGLE: u32 = 6;
    pub const COMMIT: u32 = 7;
    pub const ON_ENTER: u32 = 0;
    pub const ON_LEAVE: u32 = 1;
    pub const ON_PREEDIT_STRING: u32 = 2;
    pub const ON_COMMIT_STRING: u32 = 3;
    pub const ON_DELETE_SURROUNDING_TEXT: u32 = 4;
    pub const ON_DONE: u32 = 5;
    /// Hints for the kind of text: characters that are not shown, and that are not to be kept.
    pub const HIDDEN_TEXT: u32 = 0x40;
    pub const SENSITIVE_DATA: u32 = 0x80;
    /// The purposes of a text.
    pub const NORMAL: u32 = 0;
    pub const PASSWORD: u32 = 8;
}

pub mod text_input_manager {
    pub const DESTROY: u32 = 0;
    pub const GET_TEXT_INPUT: u32 = 1;
}

pub mod activation {
    pub const DESTROY: u32 = 0;
    pub const GET_ACTIVATION_TOKEN: u32 = 1;
    pub const ACTIVATE: u32 = 2;
}

pub mod activation_token {
    pub const SET_SERIAL: u32 = 0;
    pub const SET_APP_ID: u32 = 1;
    pub const SET_SURFACE: u32 = 2;
    pub const COMMIT: u32 = 3;
    pub const DESTROY: u32 = 4;
    pub const ON_DONE: u32 = 0;
}

pub mod toplevel_icon_manager {
    pub const DESTROY: u32 = 0;
    pub const CREATE_ICON: u32 = 1;
    pub const SET_ICON: u32 = 2;
    pub const ON_ICON_SIZE: u32 = 0;
    pub const ON_DONE: u32 = 1;
}

pub mod toplevel_icon {
    pub const DESTROY: u32 = 0;
    pub const SET_NAME: u32 = 1;
    pub const ADD_BUFFER: u32 = 2;
}

pub mod exporter {
    pub const DESTROY: u32 = 0;
    pub const EXPORT_TOPLEVEL: u32 = 1;
}

pub mod exported {
    pub const DESTROY: u32 = 0;
    pub const ON_HANDLE: u32 = 0;
}
