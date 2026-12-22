//! The winit window: it creates the window and its GPU surface, and passes
//! each platform event to the [`Shell`]. Everything it decides lives in the
//! shell and the renderer; this file only translates.

use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use organza::{App, Cursor, Point, PointerButton, Size, Ui, WindowCommand, WindowIcon, WindowOptions, div};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalSize};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as WinitKey, KeyCode, NamedKey, PhysicalKey};
use winit::window::{CursorIcon, Icon, ResizeDirection, Theme, Window, WindowAttributes, WindowId};

use crate::clipboard::SystemClipboard;
use crate::queue;
use crate::renderer::Renderer;
use crate::shell::{Edge, KeyName, KeyPress, Modifiers, Shell, Turn, Wheel};
use crate::text::Text;

/// How long a frame that the surface could not take waits before it is asked
/// again. Each refusal in a row doubles it, up to [`LONGEST_RETRY`]: a surface
/// may refuse for as long as its window is covered.
const RETRY: Duration = Duration::from_millis(16);

/// The longest wait between two tries.
const LONGEST_RETRY: Duration = Duration::from_millis(512);

/// Whether the system shows dark windows, as the last window reported.
static DARK: AtomicBool = AtomicBool::new(false);

/// Whether the system shows dark windows.
pub fn dark_appearance() -> bool {
    DARK.load(Ordering::Relaxed)
}

/// Queues `f` for the window's Ui. See [`crate::on_main`].
pub fn on_main(f: impl FnOnce(&mut Ui) + Send + 'static) {
    queue::push(Box::new(f));
}

/// The cursor shape of a organza cursor.
pub fn cursor_icon(cursor: Cursor) -> CursorIcon {
    match cursor {
        Cursor::Default => CursorIcon::Default,
        Cursor::Pointer => CursorIcon::Pointer,
        Cursor::Text => CursorIcon::Text,
        Cursor::Crosshair => CursorIcon::Crosshair,
        Cursor::Grab => CursorIcon::Grab,
        Cursor::Grabbing => CursorIcon::Grabbing,
        Cursor::NotAllowed => CursorIcon::NotAllowed,
        Cursor::ResizeX => CursorIcon::EwResize,
        Cursor::ResizeY => CursorIcon::NsResize,
    }
}

/// The direction winit resizes the window in by an edge. It knows the pointer shape of each.
pub fn direction(edge: Edge) -> ResizeDirection {
    match edge {
        Edge::Top => ResizeDirection::North,
        Edge::Bottom => ResizeDirection::South,
        Edge::Left => ResizeDirection::West,
        Edge::Right => ResizeDirection::East,
        Edge::TopLeft => ResizeDirection::NorthWest,
        Edge::TopRight => ResizeDirection::NorthEast,
        Edge::BottomLeft => ResizeDirection::SouthWest,
        Edge::BottomRight => ResizeDirection::SouthEast,
    }
}

/// The name organza uses for a named key, if it has one.
pub fn named_key(key: NamedKey) -> Option<&'static str> {
    Some(match key {
        NamedKey::Enter => "enter",
        NamedKey::Tab => "tab",
        NamedKey::Space => "space",
        NamedKey::Escape => "escape",
        NamedKey::ArrowLeft => "left",
        NamedKey::ArrowRight => "right",
        NamedKey::ArrowUp => "up",
        NamedKey::ArrowDown => "down",
        NamedKey::Backspace => "backspace",
        NamedKey::Delete => "delete",
        NamedKey::Home => "home",
        NamedKey::End => "end",
        NamedKey::PageUp => "pageup",
        NamedKey::PageDown => "pagedown",
        NamedKey::F1 => "f1",
        NamedKey::F2 => "f2",
        NamedKey::F3 => "f3",
        NamedKey::F4 => "f4",
        NamedKey::F5 => "f5",
        NamedKey::F6 => "f6",
        NamedKey::F7 => "f7",
        NamedKey::F8 => "f8",
        NamedKey::F9 => "f9",
        NamedKey::F10 => "f10",
        NamedKey::F11 => "f11",
        NamedKey::F12 => "f12",
        _ => return None,
    })
}

/// The Latin letter or digit of the key at a place on the keyboard, as a US
/// layout has it. Keys that are neither give None.
pub fn latin_at(code: KeyCode) -> Option<char> {
    Some(match code {
        KeyCode::KeyA => 'a',
        KeyCode::KeyB => 'b',
        KeyCode::KeyC => 'c',
        KeyCode::KeyD => 'd',
        KeyCode::KeyE => 'e',
        KeyCode::KeyF => 'f',
        KeyCode::KeyG => 'g',
        KeyCode::KeyH => 'h',
        KeyCode::KeyI => 'i',
        KeyCode::KeyJ => 'j',
        KeyCode::KeyK => 'k',
        KeyCode::KeyL => 'l',
        KeyCode::KeyM => 'm',
        KeyCode::KeyN => 'n',
        KeyCode::KeyO => 'o',
        KeyCode::KeyP => 'p',
        KeyCode::KeyQ => 'q',
        KeyCode::KeyR => 'r',
        KeyCode::KeyS => 's',
        KeyCode::KeyT => 't',
        KeyCode::KeyU => 'u',
        KeyCode::KeyV => 'v',
        KeyCode::KeyW => 'w',
        KeyCode::KeyX => 'x',
        KeyCode::KeyY => 'y',
        KeyCode::KeyZ => 'z',
        KeyCode::Digit0 => '0',
        KeyCode::Digit1 => '1',
        KeyCode::Digit2 => '2',
        KeyCode::Digit3 => '3',
        KeyCode::Digit4 => '4',
        KeyCode::Digit5 => '5',
        KeyCode::Digit6 => '6',
        KeyCode::Digit7 => '7',
        KeyCode::Digit8 => '8',
        KeyCode::Digit9 => '9',
        _ => return None,
    })
}

/// Whether a key event is typed by the user. The events that the platform
/// makes by itself, such as keys held when the window gets focus, are not.
pub fn key_is_typed(state: ElementState, synthetic: bool) -> bool {
    !synthetic && state == ElementState::Pressed
}

/// The name of a key event. With Control held and no Alt, a character that is
/// not ASCII (a Cyrillic or Greek letter, say) is replaced by the Latin letter at
/// the key's place, so shortcuts such as Control-C match on every layout. Text
/// that the layout types is not changed.
pub fn key_name(logical: &WinitKey, physical: PhysicalKey, control_without_alt: bool) -> Option<KeyName> {
    match logical {
        WinitKey::Named(named) => Some(KeyName::Named(named_key(*named)?)),
        WinitKey::Character(text) => {
            let latin = match physical {
                PhysicalKey::Code(code) if control_without_alt && !text.is_ascii() => latin_at(code),
                _ => None,
            };
            Some(match latin {
                Some(letter) if text.chars().next().is_some_and(char::is_uppercase) => {
                    KeyName::Character(letter.to_ascii_uppercase().to_string())
                }
                Some(letter) => KeyName::Character(letter.to_string()),
                None => KeyName::Character(text.to_string()),
            })
        }
        _ => None,
    }
}

/// The press that a key event is, if organza has a name for its key.
fn key_press(event: &KeyEvent, control_without_alt: bool) -> Option<KeyPress> {
    let key = key_name(&event.logical_key, event.physical_key, control_without_alt)?;
    Some(KeyPress { key, text: event.text.as_ref().map(|text| text.to_string()) })
}

/// Records a caret rectangle, and says whether it differs from the last one
/// recorded. The input method's window moves only when it does.
pub fn caret_moved(last: &mut Option<[f32; 4]>, rect: [f32; 4]) -> bool {
    if *last == Some(rect) {
        return false;
    }
    *last = Some(rect);
    true
}

/// The size of a window in logical pixels, from its size in device pixels at `scale`.
pub fn size_in_points(width: u32, height: u32, scale: f64) -> Size {
    Size { w: (f64::from(width) / scale) as f32, h: (f64::from(height) / scale) as f32 }
}

/// The size the page is drawn at: none while the window is minimized on Windows, which
/// gives a minimized window without decorations the size of a title in a corner of the screen.
/// It tells the size again when the window is restored. Other systems may not, so there the size stays.
fn shown_size(size: PhysicalSize<u32>, minimized: Option<bool>) -> PhysicalSize<u32> {
    if cfg!(windows) && minimized == Some(true) { PhysicalSize::new(0, 0) } else { size }
}

/// A point in logical pixels, from device pixels at `scale`.
fn logical(x: f64, y: f64, scale: f64) -> Point {
    Point { x: (x / scale) as f32, y: (y / scale) as f32 }
}

/// The page's name for a button other than the main one. None for one with no use here.
fn other_button(button: MouseButton) -> Option<PointerButton> {
    match button {
        MouseButton::Right => Some(PointerButton::Secondary),
        MouseButton::Middle => Some(PointerButton::Middle),
        MouseButton::Back => Some(PointerButton::Back),
        MouseButton::Forward => Some(PointerButton::Forward),
        MouseButton::Left | MouseButton::Other(_) => None,
    }
}

/// The wheel movement of a platform wheel event, in logical pixels.
fn wheel(delta: MouseScrollDelta, scale: f64) -> Wheel {
    match delta {
        MouseScrollDelta::LineDelta(x, y) => Wheel::Lines { x, y },
        MouseScrollDelta::PixelDelta(p) => Wheel::Pixels(logical(p.x, p.y, scale)),
    }
}

/// The window and everything it holds once it exists.
struct Live {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    renderer: Renderer,
    shell: Shell,
    scale: f64,
    cursor: CursorIcon,
    modifiers: Modifiers,
    caret: Option<[f32; 4]>,
    /// The wait before a refused frame is tried again.
    retry: Duration,
}

/// The application handler: the options and the build until the window
/// exists, then the window's state.
struct WindowApp<F> {
    options: Option<WindowOptions>,
    build: Option<F>,
    live: Option<Live>,
}

/// Opens the window and runs the application until it closes. `build`
/// receives the empty root (full window size) and returns the application.
/// Without a usable GPU, or when the window cannot be made, it prints the
/// error to stderr and exits with status 1. `App::closing` runs once when the
/// window closes, and the process then exits with status 0.
pub fn run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    let event_loop = match EventLoop::with_user_event().build() {
        Ok(event_loop) => event_loop,
        Err(err) => fail(err),
    };
    queue::attach(event_loop.create_proxy());
    let mut app = WindowApp { options: Some(options), build: Some(build), live: None };
    if let Err(err) = event_loop.run_app(&mut app) {
        fail(err);
    }
    process::exit(0)
}

/// Prints `error` to stderr and exits with status 1.
fn fail(error: impl std::fmt::Display) -> ! {
    eprintln!("organza: {error}");
    process::exit(1)
}

impl<F: FnOnce(&mut Ui) -> Box<dyn App>> ApplicationHandler for WindowApp<F> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let (Some(mut options), Some(build)) = (self.options.take(), self.build.take()) else { return };
        if options.fit_screen
            && let Some(screen) = event_loop.primary_monitor().or_else(|| event_loop.available_monitors().next())
        {
            let (size, scale) = (screen.size(), screen.scale_factor());
            options.maximized |= !has_room(&options, size.to_logical(scale));
        }
        let window = match event_loop.create_window(window_attributes(&options)) {
            Ok(window) => window,
            Err(err) => fail(err),
        };
        self.live = Some(make_live(event_loop, window, options, build));
        if let Some(live) = &mut self.live {
            live.shell.ui().request_frame();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(live) = &mut self.live else { return };
        match event {
            WindowEvent::CloseRequested => live.close(event_loop),
            WindowEvent::Resized(size) => live.resize(size),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                live.scale = scale_factor;
                live.resize(live.window.inner_size());
            }
            WindowEvent::CursorMoved { position, .. } => {
                live.shell.pointer_moved(logical(position.x, position.y, live.scale))
            }
            WindowEvent::CursorLeft { .. } => live.shell.pointer_left(),
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                if let Some(edge) = live.shell.button(state == ElementState::Pressed) {
                    report(live.window.drag_resize_window(direction(edge)));
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => {
                if let Some(button) = other_button(button) {
                    live.shell.other_button(button);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => live.shell.wheel(wheel(delta, live.scale)),
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                live.modifiers =
                    Modifiers { shift: state.shift_key(), control: state.control_key(), alt: state.alt_key() };
                live.shell.modifiers(live.modifiers);
            }
            WindowEvent::KeyboardInput { event, is_synthetic, .. } if key_is_typed(event.state, is_synthetic) => {
                let control_without_alt = live.modifiers.control && !live.modifiers.alt;
                if let Some(press) = key_press(&event, control_without_alt) {
                    live.shell.key(&press);
                }
            }
            WindowEvent::Ime(Ime::Preedit(text, cursor)) => live.shell.preedit(&text, cursor),
            WindowEvent::Ime(Ime::Commit(text)) => live.shell.commit(&text),
            WindowEvent::Ime(Ime::Disabled) => live.shell.preedit("", None),
            WindowEvent::Focused(focused) => {
                if !focused {
                    live.modifiers = Modifiers::default();
                }
                live.shell.focus_changed(focused);
            }
            WindowEvent::HoveredFile(path) => live.shell.file_hovered(path),
            WindowEvent::DroppedFile(path) => live.shell.file_dropped(path),
            WindowEvent::HoveredFileCancelled => live.shell.file_hover_cancelled(),
            WindowEvent::Occluded(covered) => live.shell.set_visible(!covered),
            WindowEvent::ThemeChanged(theme) => DARK.store(theme == Theme::Dark, Ordering::Relaxed),
            WindowEvent::RedrawRequested => live.shell.request_frame(),
            _ => {}
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: ()) {}

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(live) = &mut self.live else {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        };
        for job in queue::take_all() {
            live.shell.run_job(job);
        }
        live.run_commands(event_loop);
        live.show_cursor_and_ime();
        let now = Instant::now();
        let turn = live.shell.turn(now);
        live.run_commands(event_loop);
        if event_loop.exiting() {
            return;
        }
        if turn != Turn::Draw
            && let Some(how) = live.shell.trim(now)
        {
            live.renderer.trim(how);
        }
        let trim_at = live.shell.trim_at();
        let wake = match turn {
            Turn::Draw => None,
            Turn::Wait => trim_at,
            Turn::WaitUntil(at) => Some(trim_at.map_or(at, |trim| trim.min(at))),
        };
        if turn == Turn::Draw {
            live.draw(event_loop);
        } else {
            event_loop.set_control_flow(wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
        }
        if queue::pending() {
            event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now()));
        }
    }
}

/// Prints what the window system refused to stderr. The window goes on without it.
fn report<T>(asked: Result<T, impl std::fmt::Display>) -> Option<T> {
    asked.map_err(|err| eprintln!("organza: {err}")).ok()
}

/// The points a window that fits leaves free on its screen, for the taskbar and the title bar.
const SPARE: f64 = 40.;

/// Whether the window that `options` asks for fits on a screen of this size.
fn has_room(options: &WindowOptions, screen: LogicalSize<f64>) -> bool {
    options.width + SPARE <= screen.width && options.height + SPARE <= screen.height
}

/// The attributes of the window that `options` asks for.
fn window_attributes(options: &WindowOptions) -> WindowAttributes {
    let icon = options.icon.as_ref().and_then(window_icon);
    let attributes = WindowAttributes::default()
        .with_title(options.title.as_str())
        .with_inner_size(LogicalSize::new(options.width, options.height))
        .with_active(options.activate)
        .with_decorations(options.decorations)
        .with_maximized(options.maximized)
        .with_window_icon(icon.clone());
    let attributes = match options.min_size {
        Some((width, height)) => attributes.with_min_inner_size(LogicalSize::new(width, height)),
        None => attributes,
    };
    on_platform(attributes, options, icon)
}

/// What only Windows has: the large icon of the taskbar, and the shadow of a
/// window without decorations.
#[cfg(windows)]
fn on_platform(attributes: WindowAttributes, options: &WindowOptions, icon: Option<Icon>) -> WindowAttributes {
    use winit::platform::windows::WindowAttributesExtWindows;
    attributes.with_taskbar_icon(icon).with_undecorated_shadow(!options.decorations)
}

#[cfg(not(windows))]
fn on_platform(attributes: WindowAttributes, _: &WindowOptions, _: Option<Icon>) -> WindowAttributes {
    attributes
}

/// Whether the edges of the page resize the window. macOS resizes a window
/// without decorations itself, and winit cannot start a resize there.
fn resized_by_the_page(decorations: bool) -> bool {
    !decorations && !cfg!(target_os = "macos")
}

/// The icon as winit takes it.
fn window_icon(icon: &WindowIcon) -> Option<Icon> {
    let (width, height) = icon.size();
    report(Icon::from_rgba(icon.rgba().to_vec(), width, height))
}

/// The window, its surface, the renderer and the shell, for a new window. The
/// page has the size the window actually has, which a window manager may change.
fn make_live<F: FnOnce(&mut Ui) -> Box<dyn App>>(
    event_loop: &ActiveEventLoop,
    window: Window,
    options: WindowOptions,
    build: F,
) -> Live {
    let window = Arc::new(window);
    let scale = window.scale_factor();
    DARK.store(window.theme() == Some(Theme::Dark), Ordering::Relaxed);
    window.set_ime_allowed(true);
    let instance = wgpu::Instance::new(crate::renderer::without_indirect_validation(
        wgpu::InstanceDescriptor::new_with_display_handle(Box::new(event_loop.owned_display_handle())),
    ));
    let surface = match instance.create_surface(window.clone()) {
        Ok(surface) => surface,
        Err(err) => fail(err),
    };
    let mut renderer = match Renderer::for_surface(&instance, &surface) {
        Ok(renderer) => renderer,
        Err(err) => fail(err),
    };
    renderer.set_clear(options.clear);
    let physical = window.inner_size();
    if let Err(err) = renderer.configure(&surface, physical.width, physical.height) {
        fail(err);
    }
    let root = div().size_full();
    let size = size_in_points(physical.width, physical.height, scale);
    let mut ui = Ui::new(Box::new(Text::with_app_fonts(&renderer, options.fonts)), size, scale as f32, root);
    ui.set_clipboard(Box::new(SystemClipboard::open()));
    ui.set_window_maximized(window.is_maximized());
    let app = build(&mut ui);
    let mut shell = Shell::new(ui, app, options.menus);
    shell.set_max_fps(options.max_fps);
    shell.set_edges(resized_by_the_page(options.decorations));
    Live {
        window,
        surface,
        renderer,
        shell,
        scale,
        cursor: CursorIcon::Default,
        modifiers: Modifiers::default(),
        caret: None,
        retry: RETRY,
    }
}

impl Live {
    /// Runs the app's closing callback and ends the event loop.
    fn close(&mut self, event_loop: &ActiveEventLoop) {
        self.shell.close();
        event_loop.exit();
    }

    /// Does what the page asked of the window.
    fn run_commands(&mut self, event_loop: &ActiveEventLoop) {
        for command in self.shell.take_commands() {
            match command {
                WindowCommand::Minimize => self.window.set_minimized(true),
                WindowCommand::ToggleMaximize => self.window.set_maximized(!self.window.is_maximized()),
                WindowCommand::Close => self.close(event_loop),
                WindowCommand::Move => {
                    report(self.window.drag_window());
                }
            }
        }
    }

    /// The window's size changed: layout runs again and the surface follows.
    fn resize(&mut self, size: PhysicalSize<u32>) {
        let size = shown_size(size, self.window.is_minimized());
        if size.width > 0 && size.height > 0 {
            // While it is minimized, winit forgets that it will be maximized again.
            self.shell.set_maximized(self.window.is_maximized());
        }
        self.shell.resized(size_in_points(size.width, size.height, self.scale), self.scale);
        if let Err(err) = self.renderer.configure(&self.surface, size.width, size.height) {
            fail(err);
        }
    }

    /// Shows the pointer shape of the Ui, and puts the input method's candidate
    /// window under the focused input's caret, when either changed.
    fn show_cursor_and_ime(&mut self) {
        let edge = self.shell.edge();
        let ui = self.shell.ui();
        let cursor = edge.map_or_else(|| cursor_icon(ui.cursor()), |edge| direction(edge).into());
        let caret = ui.focused_input().and_then(|id| ui.caret_rect(id)).map(|rect| ui.page_to_window(rect));
        if cursor != self.cursor {
            self.window.set_cursor(cursor);
            self.cursor = cursor;
        }
        if let Some(rect) = caret.filter(|rect| caret_moved(&mut self.caret, [rect.x, rect.y, rect.w, rect.h])) {
            self.window.set_ime_cursor_area(
                LogicalPosition::new(f64::from(rect.x), f64::from(rect.y)),
                LogicalSize::new(f64::from(rect.w), f64::from(rect.h)),
            );
        }
    }

    /// Presents the page. A frame the surface could not take is asked for again.
    fn draw(&mut self, event_loop: &ActiveEventLoop) {
        match self.renderer.present(self.shell.ui(), &self.surface) {
            Ok(true) => {
                self.retry = RETRY;
                event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now()));
            }
            Ok(false) => {
                self.shell.request_frame();
                event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + self.retry));
                self.retry = (self.retry * 2).min(LONGEST_RETRY);
            }
            Err(err) => fail(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_organza_cursor_has_a_pointer_shape() {
        let shapes = [
            (Cursor::Default, CursorIcon::Default),
            (Cursor::Pointer, CursorIcon::Pointer),
            (Cursor::Text, CursorIcon::Text),
            (Cursor::Crosshair, CursorIcon::Crosshair),
            (Cursor::Grab, CursorIcon::Grab),
            (Cursor::Grabbing, CursorIcon::Grabbing),
            (Cursor::NotAllowed, CursorIcon::NotAllowed),
            (Cursor::ResizeX, CursorIcon::EwResize),
            (Cursor::ResizeY, CursorIcon::NsResize),
        ];
        for (cursor, icon) in shapes {
            assert_eq!(cursor_icon(cursor), icon);
        }
    }

    #[test]
    fn every_edge_has_its_own_pointer_shape() {
        let shapes = [
            (Edge::Top, CursorIcon::NResize),
            (Edge::Bottom, CursorIcon::SResize),
            (Edge::Left, CursorIcon::WResize),
            (Edge::Right, CursorIcon::EResize),
            (Edge::TopLeft, CursorIcon::NwResize),
            (Edge::TopRight, CursorIcon::NeResize),
            (Edge::BottomLeft, CursorIcon::SwResize),
            (Edge::BottomRight, CursorIcon::SeResize),
        ];
        for (edge, icon) in shapes {
            assert_eq!(CursorIcon::from(direction(edge)), icon);
        }
    }

    #[test]
    fn the_window_is_made_as_the_options_ask_and_plain_by_default() {
        let plain = window_attributes(&WindowOptions::default());
        assert!(plain.decorations && !plain.maximized);
        assert!(plain.min_inner_size.is_none() && plain.window_icon.is_none());
        let options = WindowOptions {
            decorations: false,
            maximized: true,
            min_size: Some((320., 200.)),
            icon: WindowIcon::new(1, 1, vec![255; 4]),
            ..Default::default()
        };
        let own = window_attributes(&options);
        assert!(!own.decorations && own.maximized && own.window_icon.is_some());
        assert_eq!(own.min_inner_size, Some(LogicalSize::new(320., 200.).into()));
    }

    #[test]
    fn a_screen_has_room_for_a_window_with_points_to_spare() {
        let options = WindowOptions { width: 1400., height: 900., ..Default::default() };
        let room = |width, height, scale| {
            has_room(&options, winit::dpi::PhysicalSize::<u32>::new(width, height).to_logical(scale))
        };
        assert!(room(1920, 1080, 1.) && room(2560, 1440, 1.25) && room(1440, 940, 1.));
        assert!(!room(1439, 940, 1.) && !room(1440, 939, 1.));
        assert!(!room(1366, 768, 1.) && !room(1024, 768, 1.) && !room(1920, 1080, 1.5));
    }

    #[test]
    fn the_keys_organza_names_are_named_and_others_are_not() {
        assert_eq!(named_key(NamedKey::ArrowLeft), Some("left"));
        assert_eq!(named_key(NamedKey::PageDown), Some("pagedown"));
        assert_eq!(named_key(NamedKey::Enter), Some("enter"));
        assert_eq!((named_key(NamedKey::F1), named_key(NamedKey::F12)), (Some("f1"), Some("f12")));
        assert_eq!(named_key(NamedKey::F13), None);
        assert_eq!(named_key(NamedKey::Shift), None);
    }

    #[test]
    fn a_wheel_line_is_forty_pixels_and_pixels_are_scaled_to_points() {
        assert_eq!(wheel(MouseScrollDelta::LineDelta(0., 1.), 2.), Wheel::Lines { x: 0., y: 1. });
        assert_eq!(
            wheel(MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(4., 8.)), 2.),
            Wheel::Pixels(Point { x: 2., y: 4. })
        );
    }

    #[test]
    fn a_device_pixel_point_becomes_a_logical_one() {
        assert_eq!(logical(300., 150., 1.5), Point { x: 200., y: 100. });
    }

    #[test]
    fn the_page_has_the_window_size_in_points() {
        assert_eq!(size_in_points(3000, 1500, 2.), Size { w: 1500., h: 750. });
        assert_eq!(size_in_points(300, 150, 1.5), Size { w: 200., h: 100. });
    }

    #[test]
    fn the_page_resizes_a_window_without_decorations_except_on_macos() {
        assert!(!resized_by_the_page(true));
        assert_eq!(resized_by_the_page(false), cfg!(not(target_os = "macos")));
    }

    #[test]
    fn a_minimized_window_has_no_size_to_draw_on_windows_and_keeps_it_elsewhere() {
        let left = PhysicalSize::new(160, 28);
        let minimized = if cfg!(windows) { PhysicalSize::new(0, 0) } else { left };
        assert_eq!(shown_size(left, Some(true)), minimized);
        assert_eq!(shown_size(left, Some(false)), left);
        assert_eq!(shown_size(left, None), left, "a system that does not say");
    }

    #[test]
    fn a_synthetic_key_event_is_not_typed() {
        assert!(key_is_typed(ElementState::Pressed, false));
        assert!(!key_is_typed(ElementState::Pressed, true));
        assert!(!key_is_typed(ElementState::Released, false));
    }

    #[test]
    fn the_latin_letter_at_a_place_is_the_one_a_us_layout_has() {
        assert_eq!(latin_at(KeyCode::KeyC), Some('c'));
        assert_eq!(latin_at(KeyCode::KeyZ), Some('z'));
        assert_eq!(latin_at(KeyCode::Digit7), Some('7'));
        assert_eq!(latin_at(KeyCode::Enter), None);
        assert_eq!(latin_at(KeyCode::ShiftLeft), None);
    }

    #[test]
    fn control_c_on_a_cyrillic_layout_is_the_latin_c() {
        let cyrillic = WinitKey::Character("\u{441}".into());
        let name = key_name(&cyrillic, PhysicalKey::Code(KeyCode::KeyC), true);
        assert_eq!(name, Some(KeyName::Character("c".into())));
    }

    #[test]
    fn without_control_or_for_ascii_the_layout_types_its_own_letter() {
        let cyrillic = WinitKey::Character("\u{441}".into());
        assert_eq!(
            key_name(&cyrillic, PhysicalKey::Code(KeyCode::KeyC), false),
            Some(KeyName::Character("\u{441}".into()))
        );
        let ascii = WinitKey::Character("q".into());
        assert_eq!(key_name(&ascii, PhysicalKey::Code(KeyCode::KeyA), true), Some(KeyName::Character("q".into())));
        let unknown = PhysicalKey::Unidentified(winit::keyboard::NativeKeyCode::Unidentified);
        assert_eq!(key_name(&cyrillic, unknown, true), Some(KeyName::Character("\u{441}".into())));
    }

    #[test]
    fn an_upper_case_non_latin_letter_gives_an_upper_case_latin_one() {
        let upper = WinitKey::Character("\u{421}".into());
        assert_eq!(key_name(&upper, PhysicalKey::Code(KeyCode::KeyC), true), Some(KeyName::Character("C".into())));
    }

    #[test]
    fn a_caret_that_did_not_move_is_not_reported_again() {
        let mut last = None;
        assert!(caret_moved(&mut last, [1., 2., 3., 4.]));
        assert!(!caret_moved(&mut last, [1., 2., 3., 4.]));
        assert!(caret_moved(&mut last, [5., 2., 3., 4.]));
    }
}
