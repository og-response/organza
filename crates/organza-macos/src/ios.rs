//! The screen of a phone or a tablet: [`run`] opens the page there, between the edges that the system keeps for itself
//! and over the keyboard while that is shown.
//!
//! The [`Shell`] knows what a finger and a key mean, and when to draw. The view here hears of them, and a display link
//! paces the frames. It stops when nothing changes.
//!
//! UIKit calls the view from the middle of what it is asked to do. So the state is borrowed only for as long as the
//! page works, and UIKit is asked for things after that.

pub(crate) mod access;

use std::cell::RefCell;
use std::time::Instant;

use organza::{App, Clipboard, Color, NotificationId, Point, Size, Ui, WindowOptions, div};
use organza_shell::{KeyName, KeyPress, Modifiers, Shell, Touch, Turn, queue};

use crate::coretext::CoreText;
use crate::renderer::Renderer;
use crate::sys::dispatch::on_main_queue;
use crate::sys::foundation::{
    NSArray, NSNotification, NSNotificationCenter, NSObject, NSRunLoop, NSString, NSTimer, run_loop_common_modes,
};
use crate::sys::geometry::{CAFrameRateRange, CGRect, CGSize};
use crate::sys::metal::MTLPixelFormat;
use crate::sys::quartz::{CADisplayLink, CAMetalLayer};
use crate::sys::runtime::ObjectType;
use crate::sys::uikit::{
    self, CATransaction, DARK, LIGHT, NSSet, UIColor, UIEvent, UIPasteboard, UIPress, UIScreen, UITouch, UIView,
    UIViewController, UIWindow, UIWindowScene,
};
use crate::sys::{MainThreadMarker, Retained, messages, selector, subclass};

thread_local! {
    /// The page, from [`run`] on.
    static LIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
}

/// The page, the app and what draws them.
struct Live {
    renderer: Renderer,
    shell: Shell,
    layer: Retained<CAMetalLayer>,
    clear: Color,
    screen: Option<Screen>,
}

/// What UIKit has of the page, once there is a place for it.
#[derive(Clone)]
struct Screen {
    /// Kept, as the scene does not keep it.
    _window: Retained<UIWindow>,
    view: Retained<OrganzaPage>,
    link: Retained<CADisplayLink>,
    /// Starts the link again at a time.
    timer: Option<Retained<NSTimer>>,
}

/// Has the page do `what`. `None` before there is one.
fn with<T>(what: impl FnOnce(&mut Live) -> T) -> Option<T> {
    LIVE.with_borrow_mut(|live| live.as_mut().map(what))
}

/// Whether the system shows dark apps.
pub fn dark_appearance() -> bool {
    MainThreadMarker::new().is_some_and(|mtm| UIScreen::main(mtm).traits().style() == DARK)
}

/// Opens the page of the app on the screen. `build` receives the empty root, which has the size of the options until
/// the system gives the app its place, and returns the application. It runs until the system ends the program. Without a
/// usable Metal device it prints the error to stderr and exits with status 1. Of the options, the colour, the most
/// frames a second, the menus for their keys, and the fonts are used.
///
/// The `Info.plist` of the app needs `UIApplicationSceneManifest`: the guide has one, in "On iOS".
pub fn run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    let mtm = MainThreadMarker::new().expect("run on the main thread");
    let mut renderer = match Renderer::new() {
        Ok(renderer) => renderer,
        Err(err) => {
            eprintln!("organza: {err}");
            std::process::exit(1)
        }
    };
    renderer.set_clear(options.clear);
    let layer = CAMetalLayer::new();
    layer.set_device(Some(renderer.device()));
    layer.set_pixel_format(MTLPixelFormat::BGRA8Unorm);
    layer.set_framebuffer_only(true);
    layer.set_opaque(true);
    let text = CoreText::with_app_fonts(&renderer, options.fonts);
    let size = Size { w: options.width as f32, h: options.height as f32 };
    let mut ui = Ui::new(Box::new(text), size, 1., div().size_full());
    ui.set_clipboard(Box::new(Pasteboard));
    let app = build(&mut ui);
    queue::open(ui.window_id());
    queue::attach(|| on_main_queue(resume));
    let mut shell = Shell::new(ui, app, options.menus);
    shell.set_max_fps(options.max_fps);
    LIVE.set(Some(Live { renderer, shell, layer, clear: options.clear, screen: None }));

    let listener = OrganzaListener::new(());
    let center = NSNotificationCenter::shared();
    for (name, heard) in [
        (uikit::scene_will_connect(), selector!("connect:")),
        (uikit::scene_did_enter_background(), selector!("hide:")),
        (uikit::scene_will_enter_foreground(), selector!("reappear:")),
    ] {
        // SAFETY: the listener has these methods, which take the notification. It lives as long as the program.
        unsafe { center.add_observer(listener.as_object(), heard, Some(name), None) };
    }
    std::mem::forget(listener);
    uikit::application_main(mtm);
    std::process::exit(0)
}

/// The general pasteboard. The system may ask the user before it gives what another app copied.
struct Pasteboard;

impl Clipboard for Pasteboard {
    fn read(&mut self) -> Option<String> {
        UIPasteboard::general().text().map(|text| text.to_string())
    }

    fn write(&mut self, text: &str) {
        UIPasteboard::general().set_text(Some(&NSString::from_text(text)));
    }
}

subclass! {
    /// Hears of the place that the system gives the app.
    pub(crate) struct OrganzaListener: NSObject, state: (), protocols: [];
    const LISTENER_METHODS;

    own "connect:" fn connect(&self, notification: &NSNotification) {
        let scene = notification.object();
        if let Some(scene) = scene.as_ref().and_then(|scene| scene.downcast_ref::<UIWindowScene>()) {
            show(scene);
        }
    }

    own "hide:" fn hide(&self, _notification: &NSNotification) {
        with(|live| live.shell.set_visible(false));
        step();
    }

    own "reappear:" fn reappear(&self, _notification: &NSNotification) {
        with(|live| live.shell.set_visible(true));
        resume();
    }
}

subclass! {
    /// The view of the page: it takes the fingers and the keys.
    pub(crate) struct OrganzaPage: UIView, state: (), protocols: ["UIKeyInput"];
    const PAGE_METHODS;

    override "layoutSubviews" fn layout(&self) {
        let (bounds, scale) = (self.bounds(), self.traits().scale().max(1.));
        with(|live| live.place(bounds, scale));
        resume();
    }

    override "touchesBegan:withEvent:" fn touches_began(&self, touches: &NSSet, _event: Option<&UIEvent>) {
        self.touched(Touch::Down, touches);
    }

    override "touchesMoved:withEvent:" fn touches_moved(&self, touches: &NSSet, _event: Option<&UIEvent>) {
        self.touched(Touch::Moved, touches);
    }

    override "touchesEnded:withEvent:" fn touches_ended(&self, touches: &NSSet, _event: Option<&UIEvent>) {
        self.touched(Touch::Up, touches);
    }

    override "touchesCancelled:withEvent:" fn touches_cancelled(&self, touches: &NSSet, _event: Option<&UIEvent>) {
        self.touched(Touch::Cancelled, touches);
    }

    override "canBecomeFirstResponder" fn can_become_first_responder(&self) -> bool {
        true
    }

    /// The keys that type nothing, and the shortcuts. All others come back as text.
    override "pressesBegan:withEvent:" fn presses_began(&self, presses: &NSSet, event: Option<&UIEvent>) {
        let press = presses.any();
        let key = press.as_ref().and_then(|press| press.downcast_ref::<UIPress>()?.key());
        let key = key.and_then(|key| key_of(key.usage(), key.modifiers(), &key.characters().to_string()));
        let used = key.and_then(|(press, held)| {
            with(|live| {
                live.shell.modifiers(held);
                let used = live.shell.key(&press);
                live.shell.modifiers(Modifiers::default());
                used
            })
        });
        if used == Some(true) {
            follow();
        } else {
            self.presses_began_of_view(presses, event);
        }
    }

    override "hasText" fn has_text(&self) -> bool {
        true
    }

    override "insertText:" fn insert_text(&self, text: &NSString) {
        with(|live| match &*text.to_string() {
            "\n" => _ = live.shell.key(&named("enter")),
            "\t" => _ = live.shell.key(&named("tab")),
            text => live.shell.commit(text),
        });
        follow();
    }

    override "deleteBackward" fn delete_backward(&self) {
        with(|live| live.shell.key(&named("backspace")));
        follow();
    }

    override "accessibilityElements" fn accessibility_elements(&self) -> Option<Retained<NSArray>> {
        Some(access::elements(self))
    }

    own "step:" fn step(&self, _link: &CADisplayLink) {
        step();
    }

    own "resume:" fn resume(&self, _timer: &NSTimer) {
        resume();
    }
}

messages! {
    const OWN;

    impl OrganzaListener {
        super_init new() -> Retained<OrganzaListener> = "init";
    }

    impl OrganzaPage {
        super_init with_frame(frame: CGRect) -> Retained<OrganzaPage> = "initWithFrame:";
        /// What a view does with a key that it does not use.
        super_call presses_began_of_view(presses: &NSSet, event: Option<&UIEvent>) = "pressesBegan:withEvent:";
    }
}

impl OrganzaPage {
    fn touched(&self, touch: Touch, touches: &NSSet) {
        let finger = touches.any();
        let Some(finger) = finger.as_ref().and_then(|finger| finger.downcast_ref::<UITouch>()) else { return };
        let at = finger.place_in(Some(self));
        with(|live| live.shell.touch(touch, Point { x: at.x as f32, y: at.y as f32 }, Instant::now()));
        follow();
    }
}

fn named(name: &'static str) -> KeyPress {
    KeyPress { key: KeyName::Named(name), text: None }
}

/// The key with this number in the tables of USB, unless UIKit gives its text. On a keyboard of Apple words go with
/// Option and lines with Command, for which the page has other keys.
fn key_of(usage: isize, flags: isize, characters: &str) -> Option<(KeyPress, Modifiers)> {
    let held = |bit: u32| flags >> bit & 1 != 0;
    let (shift, option, command) = (held(17), held(19), held(20));
    let mut modifiers = Modifiers { shift, control: command, alt: option };
    let name = match usage {
        0x29 => "escape",
        0x3A..=0x45 => {
            ["f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12"][(usage - 0x3A) as usize]
        }
        0x49 => "insert",
        0x4A => "home",
        0x4B => "pageup",
        0x4C => "delete",
        0x4D => "end",
        0x4E => "pagedown",
        0x4F => "right",
        0x50 => "left",
        0x51 => "down",
        0x52 => "up",
        0x2A if option || command => "backspace",
        0x2B if shift => "tab",
        _ if command => {
            let key = KeyName::Character(characters.to_lowercase());
            return Some((KeyPress { key, text: None }, modifiers));
        }
        _ => return None,
    };
    let name = match name {
        "left" | "right" if command => {
            modifiers.control = false;
            if name == "left" { "home" } else { "end" }
        }
        "up" | "down" if command => {
            if name == "up" {
                "home"
            } else {
                "end"
            }
        }
        "left" | "right" | "backspace" | "delete" if option => {
            (modifiers.control, modifiers.alt) = (true, false);
            name
        }
        _ => name,
    };
    Some((named(name), modifiers))
}

/// Shows the page in `scene`. A second one gets nothing: the app has one place.
fn show(scene: &UIWindowScene) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(Some((c, layer))) = with(|live| live.screen.is_none().then(|| (live.clear, live.layer.clone()))) else {
        return;
    };
    let window = UIWindow::in_scene(mtm, scene);
    let controller = UIViewController::new(mtm);
    let around = controller.view();
    around.set_background(Some(&UIColor::srgb(c.r.into(), c.g.into(), c.b.into(), c.a.into())));
    let is_dark = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b < 0.5;
    window.set_style(if is_dark { DARK } else { LIGHT });

    let view = OrganzaPage::with_frame((), CGRect::ZERO);
    view.layer().add_sublayer(&layer);
    around.add_subview(&view);
    view.set_frame_is_kept(false);
    let free = around.safe_area();
    for edge in [
        view.top().equal_to(&free.top()),
        view.left().equal_to(&free.left()),
        view.right().equal_to(&free.right()),
        // Without a keyboard this is the bottom of the safe area.
        view.bottom().equal_to(&around.keyboard().top()),
    ] {
        edge.set_active(true);
    }

    // SAFETY: the view has the method, which takes the link.
    let link = unsafe { CADisplayLink::to(view.as_object(), selector!("step:")) };
    // A phone with a faster display gives its frames only to an app that asks for them.
    link.set_preferred_rate(CAFrameRateRange { minimum: 60., maximum: 120., preferred: 120. });
    link.add_to(&NSRunLoop::main(), run_loop_common_modes());
    with(|live| live.screen = Some(Screen { _window: window.clone(), view, link, timer: None }));
    window.set_root(Some(&controller));
    window.show();
}

/// Starts the display link, which asks for frames until nothing changes.
fn resume() {
    if let Some(Some(screen)) = with(|live| live.screen.clone()) {
        screen.link.set_paused(false);
    }
}

/// Goes on after something that the page heard: a frame may be due, and the keyboard may have to come or go.
fn follow() {
    resume();
    let wanted = with(|live| (live.screen.clone(), live.shell.ui().focused_input().is_some()));
    let Some((Some(screen), types)) = wanted else { return };
    if types != screen.view.is_first_responder() {
        if types {
            screen.view.become_first_responder()
        } else {
            screen.view.resign_first_responder()
        };
    }
}

/// Runs the app and draws, when something is due, and then rests until something is again.
fn step() {
    let Some((screen, until)) = with(|live| (live.screen.clone(), live.step())) else { return };
    let Some(mut screen) = screen else { return };
    if let Some(timer) = screen.timer.take() {
        timer.invalidate();
    }
    screen.link.set_paused(until != Turn::Draw);
    if let Turn::WaitUntil(at) = until {
        let seconds = at.saturating_duration_since(Instant::now()).as_secs_f64();
        // SAFETY: the view has the method, which takes the timer.
        let timer = unsafe { NSTimer::after(seconds, screen.view.as_object(), selector!("resume:"), None, false) };
        NSRunLoop::main().add_timer(&timer, run_loop_common_modes());
        screen.timer = Some(timer);
    }
    let view = screen.view.clone();
    with(|live| live.screen = Some(screen));
    follow_keyboard();
    access::tell(&view);
}

/// The app itself may have moved the focus.
fn follow_keyboard() {
    let differs = with(|live| {
        let types = live.shell.ui().focused_input().is_some();
        live.screen.as_ref().is_some_and(|screen| screen.view.is_first_responder() != types)
    });
    if differs == Some(true) {
        follow();
    }
}

impl Live {
    /// The view has another size or scale.
    fn place(&mut self, bounds: CGRect, scale: f64) {
        CATransaction::begin();
        CATransaction::set_at_once(true);
        self.layer.set_frame(bounds);
        self.layer.set_contents_scale(scale);
        let CGSize { width, height } = bounds.size;
        self.layer.set_drawable_size(CGSize { width: (width * scale).round(), height: (height * scale).round() });
        CATransaction::commit();
        self.shell.resized(Size { w: width as f32, h: height as f32 }, scale);
        self.shell.request_frame();
    }

    /// Runs what is due. [`Turn::Draw`]: there may be more to draw at once.
    fn step(&mut self) -> Turn {
        // Notifications are not shown here yet.
        let unseen: Vec<NotificationId> = self.shell.serve_alone().into_iter().map(|(id, _)| id).collect();
        unseen.into_iter().for_each(|id| self.shell.ui().end_notification(id));
        let now = Instant::now();
        let turn = self.shell.turn(now);
        if turn == Turn::Draw {
            let mut given = false;
            self.renderer.draw_into(self.shell.ui(), || {
                let next = self.layer.next_drawable();
                given = next.is_some();
                next
            });
            // The display was busy for a second. Without another frame the screen would stay as it was.
            if !given {
                self.shell.request_frame();
            }
        } else if let Some(how) = self.shell.trim(now) {
            self.renderer.trim(how);
        }
        if queue::pending(self.shell.page().window_id()) {
            return Turn::Draw;
        }
        let due = match turn {
            Turn::Draw => return Turn::Draw,
            Turn::Wait => None,
            Turn::WaitUntil(at) => Some(at),
        };
        [due, self.shell.trim_at()].into_iter().flatten().min().map_or(Turn::Wait, Turn::WaitUntil)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_named_and_the_keys_of_apple_for_words_and_lines_become_those_of_the_page() {
        let (shift, option, command) = (1 << 17, 1 << 19, 1 << 20);
        let name = |usage, flags| {
            key_of(usage, flags, "A").map(|(press, held)| (press.key, held.shift, held.control, held.alt))
        };
        let plain = |name| Some((KeyName::Named(name), false, false, false));
        assert_eq!(name(0x50, 0), plain("left"));
        assert_eq!(name(0x50, command), plain("home"));
        assert_eq!(name(0x4F, option | shift), Some((KeyName::Named("right"), true, true, false)));
        assert_eq!(name(0x51, command), Some((KeyName::Named("end"), false, true, false)));
        assert_eq!(name(0x45, 0), plain("f12"));
        assert_eq!((name(0x49, 0), name(0x75, 0)), (plain("insert"), None), "Help has a number of its own");
        assert_eq!(name(0x04, command), Some((KeyName::Character("a".into()), false, true, false)));
        assert_eq!(name(0x04, 0), None, "it comes as text");
        assert_eq!(name(0x2A, 0), None);
    }
}
