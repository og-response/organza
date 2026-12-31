//! The window in a session of Wayland.
//!
//! The compositor says how large the window is, on which displays it is and when it can take the next frame. Its
//! events become those of the page here:
//!
//! - `seat`: the pointer, the keyboard and the input method.
//! - `data`: the clipboard, and files that are dragged over the window.
//! - `frame`: the title bar and the shadow, for a compositor that draws neither.
//! - `picture`: what is shown from memory instead of by the GPU: the pointer and the icon.
//! - `protocol`: the interfaces, made from their descriptions.

mod data;
mod frame;
mod picture;
pub mod protocol;
mod seat;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::os::fd::RawFd;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use organza::{Clipboard, Cursor, WindowOptions};
use organza_shell::Edge;

use self::data::Data;
use self::frame::Frame;
use self::picture::Pictures;
use self::protocol::{self as p, Kind};
use self::seat::Seat;
use crate::access::Place;
use crate::renderer::Renderer;
use crate::settings;
use crate::sys::poll::Wait;
use crate::sys::vulkan;
pub use crate::sys::wayland::Connection;
use crate::sys::wayland::{Arg, Event as Said, Id, Interface, Proxy};
use crate::window::{Caret, Event, Host, Page, Shape, has_room, program};

/// The states of a window that `xdg_toplevel` tells apart.
const MAXIMIZED: u32 = 1;
const FULLSCREEN: u32 = 2;
const TILED: std::ops::RangeInclusive<u32> = 5..=8;
const SUSPENDED: u32 = 9;

/// Who draws the title bar: a value of `zxdg_toplevel_decoration_v1`.
const BY_THE_PAGE: u32 = 1;
const BY_THE_COMPOSITOR: u32 = 2;

/// The parts that `wp_fractional_scale_v1` divides a point into.
const PARTS: f64 = 120.;

/// A connection to the compositor of this session: that of a window that closed, or a new one. `None` when it is no
/// session of Wayland.
pub fn connect() -> Option<&'static Connection> {
    if let Some(spare) = SPARE.with_borrow_mut(Vec::pop) {
        // What it still said is not for the next window.
        while spare.next().is_some() {}
        return Some(spare);
    }
    let is_set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    (is_set("WAYLAND_DISPLAY") || is_set("WAYLAND_SOCKET")).then(Connection::open).flatten()
}

/// What the compositor offers: the number, the interface and the version of each.
struct Globals {
    registry: Proxy,
    list: Vec<(u32, String, u32)>,
}

impl Globals {
    /// All that the compositor of `connection` offers.
    fn of(connection: &'static Connection) -> io::Result<Globals> {
        let mut globals = Globals { registry: connection.registry(), list: Vec::new() };
        connection.roundtrip()?;
        while let Some(said) = connection.next() {
            globals.hear(&said);
        }
        Ok(globals)
    }

    /// Takes note of what came or went.
    fn hear(&mut self, said: &Said) {
        match said.code {
            p::registry::ON_GLOBAL => {
                self.list.push((said.uint(0), said.text(1).unwrap_or_default().to_owned(), said.uint(2)));
            }
            p::registry::ON_GLOBAL_REMOVE => self.list.retain(|global| global.0 != said.uint(0)),
            _ => {}
        }
    }

    /// Every one with this interface, and its number.
    fn all(&self, interface: &'static Interface) -> Vec<(u32, Proxy)> {
        let same = self.list.iter().filter(|global| global.1.as_bytes() == interface.name().to_bytes());
        same.map(|&(name, _, version)| (name, self.registry.bind(name, interface, version))).collect()
    }

    fn one(&self, interface: &'static Interface) -> Option<Proxy> {
        self.all(interface).into_iter().next().map(|(_, proxy)| proxy)
    }

    /// One that no window can do without.
    fn needed(&self, interface: &'static Interface) -> io::Result<Proxy> {
        let missing = || format!("the compositor has no {}", interface.name().to_string_lossy());
        self.one(interface).ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, missing()))
    }
}

/// A display.
struct Output {
    name: u32,
    proxy: Proxy,
    scale: i32,
    /// Its size in device pixels, and how many frames it shows in a second.
    size: (i32, i32),
    rate: Option<f32>,
}

impl Output {
    fn new((name, proxy): (u32, Proxy)) -> Output {
        Output { name, proxy, scale: 1, size: (0, 0), rate: None }
    }

    /// Takes note of what the display is. True when all of it was said.
    fn hear(&mut self, said: &Said) -> bool {
        const CURRENT: u32 = 1;
        match said.code {
            p::output::ON_SCALE => self.scale = said.int(0).max(1),
            p::output::ON_MODE if said.uint(0) & CURRENT != 0 => {
                self.size = (said.int(1), said.int(2));
                self.rate = (said.int(3) > 0).then(|| said.int(3) as f32 / 1000.);
            }
            p::output::ON_DONE => return true,
            _ => {}
        }
        // The first version does not say when it is done.
        self.proxy.version() < 2
    }

    /// Whether the window that `options` ask for fits on it.
    fn has_room(&self, options: &WindowOptions) -> bool {
        let points = |pixels: i32| f64::from(pixels) / f64::from(self.scale);
        self.size == (0, 0) || has_room(options, (points(self.size.0), points(self.size.1)))
    }
}

/// What the compositor asks the window to be. It holds from the event that ends such an asking.
#[derive(Clone, Debug, Default, PartialEq)]
struct Asked {
    /// The size in points with the title bar, or 0 where the window may choose.
    size: (i32, i32),
    states: Vec<u32>,
}

impl Asked {
    fn is(&self, state: u32) -> bool {
        self.states.contains(&state)
    }
}

/// The window, and what is known of the session.
struct State {
    connection: &'static Connection,
    globals: Globals,
    compositor: Proxy,
    surface: Proxy,
    wm: Proxy,
    shell: Proxy,
    toplevel: Proxy,
    decoration: Option<Proxy>,
    /// What the window draws around its page itself, and whether it would if the compositor does not. The title is
    /// kept for that.
    frame: Option<Frame>,
    title: Option<String>,
    /// How the picture is stretched to the size in points. Without it the scale is whole.
    viewport: Option<Proxy>,
    /// What says the scale.
    fraction: Option<Proxy>,
    outputs: Vec<Output>,
    /// The displays that the window is on.
    on: Vec<Id>,
    seat: Option<Seat>,
    data: Data,
    pictures: Pictures,
    /// Its name for the dialogs of other programs.
    exported: Option<Proxy>,
    handle: String,
    asked: Asked,
    /// Whether the compositor has said what the window is to be.
    is_configured: bool,
    /// The size of the page in points, and the one that it has when nobody asks for another.
    size: (i32, i32),
    own_size: (i32, i32),
    /// The scale that the compositor prefers, if it says one.
    preferred: Option<f64>,
    scale: f64,
    /// The size and scale that the surface was last given, and the height of the bar then.
    fitted: Option<((i32, i32), f64, i32)>,
    /// What says that the window can take the next frame, and whether it went with a frame already.
    callback: Option<Proxy>,
    is_sent: bool,
    shape: Shape,
    has_edges: bool,
    events: VecDeque<Event>,
}

/// A window of the compositor.
pub struct Window {
    connection: &'static Connection,
    state: Rc<RefCell<State>>,
}

impl Window {
    /// Opens the window that `options` ask for. It has its size then, and shows nothing yet.
    pub fn open(connection: &'static Connection, options: &WindowOptions) -> io::Result<Rc<Window>> {
        Window::with(connection, Globals::of(connection)?, options)
    }

    fn with(connection: &'static Connection, globals: Globals, options: &WindowOptions) -> io::Result<Rc<Window>> {
        let (compositor, wm) = (globals.needed(&p::COMPOSITOR)?, globals.needed(&p::WM_BASE)?);
        let outputs: Vec<Output> = globals.all(&p::OUTPUT).into_iter().map(Output::new).collect();
        let surface = compositor.make(p::compositor::CREATE_SURFACE, &[Arg::New]);
        let of_surface = |interface, request| {
            let maker = globals.one(interface)?;
            Some(maker.make(request, &[Arg::New, Arg::Object(&surface)]))
        };
        let viewport = of_surface(&p::VIEWPORTER, p::viewporter::GET_VIEWPORT);
        // Without the first the second is of no use.
        let fraction = viewport
            .as_ref()
            .and_then(|_| of_surface(&p::FRACTIONAL_SCALE_MANAGER, p::fractional_scale_manager::GET_FRACTIONAL_SCALE));
        let shell = wm.make(p::wm_base::GET_XDG_SURFACE, &[Arg::New, Arg::Object(&surface)]);
        let toplevel = shell.make(p::xdg_surface::GET_TOPLEVEL, &[Arg::New]);
        let decoration = globals.one(&p::DECORATION_MANAGER).map(|manager| {
            let request = p::decoration_manager::GET_TOPLEVEL_DECORATION;
            let decoration = manager.make(request, &[Arg::New, Arg::Object(&toplevel)]);
            let by = if options.decorations { BY_THE_COMPOSITOR } else { BY_THE_PAGE };
            decoration.send(p::toplevel_decoration::SET_MODE, &[Arg::Uint(by)]);
            decoration
        });
        let seat = globals.one(&p::SEAT).map(|seat| Seat::new(seat, &globals));
        let size = (points(options.width), points(options.height));
        let mut state = State {
            connection,
            data: Data::new(&globals, seat.as_ref().map(Seat::proxy)),
            pictures: Pictures::new(&globals, &compositor),
            globals,
            compositor,
            surface,
            wm,
            shell,
            toplevel,
            decoration,
            frame: None,
            title: options.decorations.then(|| options.title.clone()),
            viewport,
            fraction,
            outputs,
            on: Vec::new(),
            seat,
            exported: None,
            handle: String::new(),
            asked: Asked::default(),
            is_configured: false,
            size,
            own_size: size,
            preferred: None,
            scale: 1.,
            fitted: None,
            callback: None,
            is_sent: false,
            shape: Shape::Of(Cursor::Default),
            has_edges: !options.decorations,
            events: VecDeque::new(),
        };
        // What the displays, the pointer and the keyboard are.
        connection.roundtrip()?;
        state.hear_all();
        if state.decoration.is_none() {
            state.follow_decorations(BY_THE_PAGE);
        }
        state.describe(options);
        state.surface.send(p::surface::COMMIT, &[]);
        while !state.is_configured {
            connection.wait(&[], Wait::Forever)?;
            state.hear_all();
        }
        // The page is made with all of this.
        state.events.retain(|event| !matches!(event, Event::Resized | Event::Redraw | Event::Display));
        Ok(Rc::new(Window { connection, state: Rc::new(RefCell::new(state)) }))
    }
}

/// A side of a window in whole points.
fn points(side: f64) -> i32 {
    (side.round() as i32).max(1)
}

impl State {
    /// When there is something to do though the compositor says nothing.
    fn next_due(&self) -> Wait {
        if !self.events.is_empty() {
            return Wait::Not;
        }
        let repeat = self.seat.as_ref().and_then(Seat::next_repeat);
        let coming = self.data.is_coming().map(|coming| coming.1);
        repeat.into_iter().chain(coming).min().map_or(Wait::Forever, Wait::Until)
    }

    /// Tells the compositor of the window what `options` ask for.
    fn describe(&mut self, options: &WindowOptions) {
        use p::toplevel;
        let window = &self.toplevel;
        window.send(toplevel::SET_TITLE, &[Arg::Text(&options.title)]);
        window.send(toplevel::SET_APP_ID, &[Arg::Text(&program())]);
        if let Some((width, height)) = options.min_size {
            let height = points(height) + self.bar_height();
            window.send(toplevel::SET_MIN_SIZE, &[Arg::Int(points(width)), Arg::Int(height)]);
        }
        let is_too_large = options.fit_screen && self.outputs.first().is_some_and(|screen| !screen.has_room(options));
        if options.maximized || is_too_large {
            window.send(toplevel::SET_MAXIMIZED, &[]);
        }
        if let Some(icon) = &options.icon {
            self.pictures.show_icon(&self.globals, window, icon);
        }
        // Whoever started the program may let its window have the keyboard.
        if options.activate
            && let Ok(token) = std::env::var("XDG_ACTIVATION_TOKEN")
        {
            self.activate(&token);
        }
        self.rescale();
    }

    /// Brings the window to the front, as the user did something for which the compositor gave `token`.
    fn activate(&self, token: &str) {
        if let Some(activation) = self.globals.one(&p::ACTIVATION) {
            activation.send(p::activation::ACTIVATE, &[Arg::Text(token), Arg::Object(&self.surface)]);
        }
    }

    /// Takes in all that the compositor said.
    fn hear_all(&mut self) {
        while let Some(mut said) = self.connection.next() {
            self.hear(&mut said);
        }
    }

    fn hear(&mut self, said: &mut Said) {
        match said.kind {
            Kind::Registry => self.hear_of_globals(said),
            Kind::WmBase => self.wm.send(p::wm_base::PONG, &[Arg::Uint(said.uint(0))]),
            Kind::Output => self.hear_output(said),
            Kind::Surface if said.from == self.surface.id() => self.hear_surface(said),
            Kind::FractionalScale => {
                self.preferred = Some(f64::from(said.uint(0)) / PARTS);
                self.rescale();
            }
            Kind::Toplevel => match said.code {
                p::toplevel::ON_CONFIGURE => {
                    self.asked = Asked { size: (said.int(0), said.int(1)), states: said.numbers(2) };
                }
                p::toplevel::ON_CLOSE => self.events.push_back(Event::Close),
                _ => {}
            },
            Kind::ToplevelDecoration => self.follow_decorations(said.uint(0)),
            Kind::XdgSurface => self.be_what_is_asked(said.uint(0)),
            Kind::Callback if self.callback.as_ref().is_some_and(|callback| callback.id() == said.from) => {
                self.callback = None;
                self.events.push_back(Event::Ready);
            }
            Kind::Exported => self.handle = said.text(0).unwrap_or_default().to_owned(),
            Kind::Buffer => self.pictures.hear(said),
            Kind::Seat => self.hear_seat(said),
            Kind::Pointer => self.hear_pointer(said),
            Kind::Keyboard => self.hear_keyboard(said),
            Kind::TextInput => self.hear_input_method(said),
            Kind::DataDevice => self.hear_data_device(said),
            Kind::DataSource if self.data.is_out(said.from) => self.hear_drag_out(said),
            Kind::DataOffer | Kind::DataSource => self.data.hear(said),
            _ => {}
        }
    }

    /// The compositor says that it draws the title bar, or that the page does.
    fn follow_decorations(&mut self, by: u32) {
        let Some(title) = self.title.as_ref().filter(|_| by == BY_THE_PAGE) else {
            if let Some(frame) = self.frame.take() {
                frame.end();
            }
            return;
        };
        if self.frame.is_none() {
            settings::ask();
            self.frame = Frame::new(&self.globals, &self.compositor, &self.surface, title);
        }
    }

    /// A display may have come or gone.
    fn hear_of_globals(&mut self, said: &Said) {
        self.globals.hear(said);
        let name = said.uint(0);
        if said.code == p::registry::ON_GLOBAL_REMOVE {
            if let Some(at) = self.outputs.iter().position(|output| output.name == name) {
                let gone = self.outputs.remove(at);
                self.on.retain(|&id| id != gone.proxy.id());
                self.rescale();
            }
        } else if said.text(1).is_some_and(|interface| interface.as_bytes() == p::OUTPUT.name().to_bytes()) {
            let proxy = self.globals.registry.bind(name, &p::OUTPUT, said.uint(2));
            self.outputs.push(Output::new((name, proxy)));
        }
    }

    fn hear_output(&mut self, said: &Said) {
        let Some(output) = self.outputs.iter_mut().find(|output| output.proxy.id() == said.from) else { return };
        if output.hear(said) {
            self.rescale();
            self.events.push_back(Event::Display);
        }
    }

    fn hear_surface(&mut self, said: &Said) {
        match said.code {
            p::surface::ON_ENTER => self.on.extend(said.object(0)),
            p::surface::ON_LEAVE => self.on.retain(|&id| Some(id) != said.object(0)),
            // What says the scale in parts of a point is asked first.
            p::surface::ON_PREFERRED_BUFFER_SCALE if self.fraction.is_none() => {
                self.preferred = Some(said.int(0).max(1).into());
            }
            _ => return,
        }
        self.rescale();
        self.events.push_back(Event::Display);
    }

    /// The displays that the window is on, or all of them while it is on none.
    fn screens(&self) -> impl Iterator<Item = &Output> {
        self.outputs.iter().filter(|output| self.on.is_empty() || self.on.contains(&output.proxy.id()))
    }

    /// Takes the scale that the compositor prefers, or else the largest of the displays.
    fn rescale(&mut self) {
        let largest = self.screens().map(|output| output.scale).max().unwrap_or(1);
        let scale = self.preferred.unwrap_or(largest.into());
        if std::mem::replace(&mut self.scale, scale) != scale {
            self.events.push_back(Event::Resized);
        }
    }

    /// The end of an asking: the window is from now on what it said.
    fn be_what_is_asked(&mut self, serial: u32) {
        self.shell.send(p::xdg_surface::ACK_CONFIGURE, &[Arg::Uint(serial)]);
        let (width, height) = (self.asked.size.0, (self.asked.size.1 - self.bar_height()).max(0));
        let size = (if width > 0 { width } else { self.own_size.0 }, if height > 0 { height } else { self.own_size.1 });
        let has_its_own = !self.asked.states.iter().any(|&s| s == MAXIMIZED || s == FULLSCREEN || TILED.contains(&s));
        if has_its_own {
            self.own_size = size;
        }
        self.size = size;
        self.is_configured = true;
        self.events.push_back(Event::Visible(!self.asked.is(SUSPENDED)));
        self.events.push_back(Event::Resized);
        // The answer holds from the next frame on, which may otherwise be long to come.
        self.events.push_back(Event::Redraw);
    }

    fn page(&self) -> Page {
        let pixels = |side: i32| (f64::from(side) * self.scale).round() as u32;
        let maximized = self.asked.is(MAXIMIZED) || self.asked.is(FULLSCREEN);
        Page { width: pixels(self.size.0), height: pixels(self.size.1), scale: self.scale, maximized }
    }

    /// Tells the compositor how large the next frame is seen. It holds from that frame on.
    fn fit(&mut self) {
        self.draw_frame(true);
        let now = Some((self.size, self.scale, self.bar_height()));
        if std::mem::replace(&mut self.fitted, now) == now {
            return;
        }
        let (width, height) = (Arg::Int(self.size.0), Arg::Int(self.size.1));
        match &self.viewport {
            Some(viewport) => viewport.send(p::viewport::SET_DESTINATION, &[width, height]),
            // The first versions of a surface know no scale.
            None if self.surface.version() >= 3 => {
                self.surface.send(p::surface::SET_BUFFER_SCALE, &[Arg::Int(self.scale as i32)]);
            }
            None => {}
        }
        let bar = self.bar_height();
        let window = [Arg::Int(0), Arg::Int(-bar), width, Arg::Int(self.size.1 + bar)];
        self.shell.send(p::xdg_surface::SET_WINDOW_GEOMETRY, &window);
    }
}

thread_local! {
    /// The connections of windows that closed.
    static SPARE: RefCell<Vec<&'static Connection>> = const { RefCell::new(Vec::new()) };
}

impl Drop for State {
    fn drop(&mut self) {
        // Each is made of the next one, and has to go before it.
        if let Some(frame) = &self.frame {
            frame.end();
        }
        if let Some(decoration) = &self.decoration {
            decoration.send(p::toplevel_decoration::DESTROY, &[]);
        }
        self.toplevel.send(p::toplevel::DESTROY, &[]);
        self.shell.send(p::xdg_surface::DESTROY, &[]);
        self.surface.send(p::surface::DESTROY, &[]);
        // The next window of this connection asks for its own.
        if let Some(device) = self.data.device.take() {
            device.release(p::data_device::RELEASE, 2);
        }
        if let Some(seat) = self.seat.take() {
            seat.end();
        }
        for output in self.outputs.drain(..) {
            output.proxy.release(p::output::RELEASE, 3);
        }
        self.connection.flush();
        SPARE.with_borrow_mut(|spare| spare.push(self.connection));
    }
}

/// The edge as `xdg_toplevel` counts them.
fn number_of(edge: Edge) -> u32 {
    match edge {
        Edge::Top => 1,
        Edge::Bottom => 2,
        Edge::Left => 4,
        Edge::TopLeft => 5,
        Edge::BottomLeft => 6,
        Edge::Right => 8,
        Edge::TopRight => 9,
        Edge::BottomRight => 10,
    }
}

impl Host for Window {
    #[allow(unsafe_code)]
    fn renderer(&self) -> io::Result<Renderer> {
        let (display, surface) = (self.connection.raw(), self.state.borrow().surface.raw());
        // SAFETY: the connection stays as long as the program. The loop drops the renderer before this window, whose
        // surface goes with it, and nothing else gives that a picture.
        unsafe { Renderer::for_window(vulkan::Window::Wayland { display, surface }) }
    }

    fn page(&self) -> Page {
        self.state.borrow().page()
    }

    /// The compositor does not say where a window is.
    fn place(&self) -> Place {
        Place { x: 0., y: 0., unit: 1. }
    }

    fn wait(&self, others: &[RawFd], until: Wait) -> io::Result<()> {
        let state = self.state.borrow();
        let (coming, until) = (state.data.is_coming(), until.sooner(state.next_due()));
        drop(state);
        match coming {
            Some((pipe, _)) => self.connection.wait(&[others, &[pipe]].concat(), until),
            None => self.connection.wait(others, until),
        }
    }

    fn hears(&self) -> (Vec<RawFd>, Wait) {
        let state = self.state.borrow();
        let pipe = state.data.is_coming().map(|coming| coming.0);
        let until = if self.connection.has_events() { Wait::Not } else { state.next_due() };
        (std::iter::once(self.connection.file()).chain(pipe).collect(), until)
    }

    fn next(&self) -> Option<Event> {
        let mut state = self.state.borrow_mut();
        state.read_files();
        loop {
            if let Some(event) = state.events.pop_front() {
                return Some(event);
            }
            let Some(mut said) = self.connection.next() else {
                state.draw_frame(false);
                return state.seat.as_mut().and_then(|seat| seat.repeat(Instant::now()));
            };
            state.hear(&mut said);
        }
    }

    fn frame(&self) {
        let state = &mut *self.state.borrow_mut();
        state.fit();
        if state.callback.is_none() || state.is_sent {
            state.callback = Some(state.surface.make(p::surface::FRAME, &[Arg::New]));
            state.is_sent = false;
        }
    }

    fn drawn(&self) {
        self.state.borrow_mut().is_sent = true;
        self.connection.flush();
    }

    fn refresh_rate(&self) -> Option<f32> {
        self.state.borrow().screens().filter_map(|output| output.rate).reduce(f32::max)
    }

    fn has_edges(&self) -> bool {
        self.state.borrow().has_edges
    }

    fn move_by_pointer(&self) {
        self.state.borrow().move_by_pointer();
    }

    fn resize_by_pointer(&self, edge: Edge) {
        self.state.borrow().resize_by_pointer(edge);
    }

    fn minimize(&self) {
        self.state.borrow().toplevel.send(p::toplevel::SET_MINIMIZED, &[]);
    }

    fn toggle_maximize(&self) {
        self.state.borrow().toggle_maximize();
    }

    /// Without a token the compositor lets no window come to the front, and none can ask to be shown again.
    fn to_front(&self, token: Option<String>) {
        if let Some(token) = token {
            self.state.borrow().activate(&token);
        }
    }

    fn show_shape(&self, shape: Shape) {
        let mut state = self.state.borrow_mut();
        state.shape = shape;
        state.show_shape();
    }

    fn show_caret(&self, caret: Option<Caret>) {
        if let Some(seat) = &mut self.state.borrow_mut().seat {
            seat.show_caret(caret);
        }
    }

    fn stop_composing(&self) {
        if let Some(seat) = &mut self.state.borrow_mut().seat {
            seat.stop_composing();
        }
    }

    fn name(&self) -> String {
        let mut state = self.state.borrow_mut();
        if state.exported.is_none()
            && let Some(exporter) = state.globals.one(&p::EXPORTER)
        {
            let request = p::exporter::EXPORT_TOPLEVEL;
            state.exported = Some(exporter.make(request, &[Arg::New, Arg::Object(&state.surface)]));
            // An error ends the connection, which the loop hears of.
            let _ = self.connection.roundtrip();
            state.hear_all();
        }
        if state.handle.is_empty() { String::new() } else { format!("wayland:{}", state.handle) }
    }

    fn drag_out(&self, files: Vec<PathBuf>) {
        self.state.borrow_mut().drag_out(files);
        self.connection.flush();
    }

    fn clipboard(&self) -> Box<dyn Clipboard> {
        Box::new(data::Pasteboard { connection: self.connection, state: self.state.clone() })
    }
}

#[cfg(test)]
mod tests;
