//! Does with the page what an agent asks for, one thing after the other, by the events that a user makes. An answer
//! goes out once the page has come to rest, and says what changed on it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use organza::{
    AccessNode, AccessValue, App, EditCommand, Event, FileDialog, FileDialogId, FileDialogKind, Image, KEY_NAMES, Key,
    KeyModifiers, Menu, Motion, NodeId, Point, PointerButton, Rect, Role, Ui, point,
};
use organza_shell::{KeyName, KeyPress, Modifiers, edit_by_key};

use crate::json::{Json, object};
use crate::page::{self, Names};
use crate::{base64, png};

/// How long an answer waits for a page that keeps moving, such as one with a spinner.
const REST: Duration = Duration::from_millis(600);
/// How long a window may take to draw a picture. One that nobody can see draws none.
const PICTURE: Duration = Duration::from_secs(5);
/// How long `wait` waits when it is not told, and at most.
const PATIENCE: (f64, f64) = (5_000., 60_000.);
/// How many moves a drag takes to its end, one in each frame.
const MOVES: u8 = 8;
/// How many nodes an answer names to choose from.
const CHOICE: usize = 8;

/// The app that the driver acts on.
pub struct Driven<'a> {
    pub app: &'a mut dyn App,
    pub menus: &'a [Menu],
}

/// What an agent does with the app.
pub struct Driver {
    requests: Receiver<String>,
    answer: Box<dyn Fn(&Json)>,
    /// Whether no window shows the page, so that nobody else answers what it asks of the system.
    is_headless: bool,
    names: Names,
    /// The outline that the agent saw last.
    told: String,
    work: Option<Work>,
    /// How many frames in a row wanted nothing.
    quiet: u8,
    dialog: Option<(FileDialogId, FileDialog)>,
    /// What happened that the page does not show, for the next answer.
    notes: Vec<String>,
}

/// A request that has no answer yet.
struct Work {
    ask: Json,
    phase: Phase,
    /// When it goes on, even if the page has not come to rest.
    until: Instant,
}

enum Phase {
    /// Nothing is done yet.
    New,
    /// The node was brought into view.
    Shown(NodeId),
    /// These events are to come, one in each frame.
    Events(VecDeque<Event>, String),
    /// It is done, and this is what to say once the page is at rest.
    Done(String),
    /// The picture is being drawn. The part of it that is wanted, in logical pixels.
    Picture(Rc<RefCell<Option<Result<Image, String>>>>, Option<Rect>),
    /// The page is to show this text, or no longer.
    Wait { text: String, gone: bool },
}

/// An answer: what to say, whether the outline comes after it, and a picture.
struct Said {
    text: String,
    page: Tell,
    picture: Option<Image>,
}

/// How much of the page an answer tells.
enum Tell {
    Nothing,
    Changes,
    All,
}

impl Driver {
    /// A driver that reads its requests from `requests`, a line of JSON each, and gives its answers to `answer`.
    pub fn new(requests: Receiver<String>, answer: impl Fn(&Json) + 'static, is_headless: bool) -> Driver {
        Driver {
            requests,
            answer: Box::new(answer),
            is_headless,
            names: Names::default(),
            told: String::new(),
            work: None,
            quiet: 0,
            dialog: None,
            notes: Vec::new(),
        }
    }

    /// Goes on with the work, at the start of a frame.
    pub fn step(&mut self, ui: &mut Ui, driven: &mut Driven, now: Instant) {
        self.quiet = if ui.wants_frame() { 0 } else { self.quiet.saturating_add(1) };
        if self.is_headless {
            self.be_the_system(ui);
        }
        if self.work.is_none() {
            self.work = self.next_request(now);
        }
        if let Some(mut work) = self.work.take() {
            match self.go_on(ui, driven, &mut work, now) {
                None => self.work = Some(work),
                Some(said) => self.reply(ui, &work.ask, said),
            }
            // The next request may be in the queue by now.
            ui.request_tick();
        }
    }

    /// Answers what is still open: the app closes.
    pub fn close(&mut self) {
        if let Some(work) = self.work.take() {
            self.send(&work.ask, &Ok("The app closed its window and ended.".into()), None);
        }
    }

    fn next_request(&mut self, now: Instant) -> Option<Work> {
        let line = self.requests.try_recv().ok()?;
        match Json::read(&line) {
            Ok(ask) => Some(Work { ask, phase: Phase::New, until: now + REST }),
            Err(err) => {
                self.send(&Json::Null, &Err(err), None);
                None
            }
        }
    }

    /// Answers for the system what the page asks of it, where there is no window.
    fn be_the_system(&mut self, ui: &mut Ui) {
        while let Some((_, notification)) = ui.take_notification() {
            self.notes.push(format!("The app sent a notification: {:?} {:?}", notification.title, notification.text));
        }
        for window in ui.take_new_windows() {
            self.notes.push(format!(
                "The app opened another window, {:?}, which cannot be used here. Start the app with its window to see it.",
                window.options.title
            ));
        }
        if let Some(asked) = ui.take_file_dialog() {
            self.dialog = Some(asked);
        }
    }

    /// The next part of the work, if the page is ready for it. Returns the answer when that was the last one.
    fn go_on(
        &mut self,
        ui: &mut Ui,
        driven: &mut Driven,
        work: &mut Work,
        now: Instant,
    ) -> Option<Result<Said, String>> {
        let at_rest = self.quiet >= 2 || now >= work.until;
        let next = match &mut work.phase {
            Phase::New if at_rest => self.begin(ui, driven, &work.ask, now, &mut work.until),
            Phase::Shown(node) if at_rest => {
                let node = *node;
                self.act(ui, driven, &work.ask, Some(node), now, &mut work.until)
            }
            Phase::Events(events, said) => {
                if let Some(event) = events.pop_front() {
                    ui.dispatch(event);
                    return None;
                }
                work.until = now + REST;
                Ok(Phase::Done(std::mem::take(said)))
            }
            Phase::Done(said) if at_rest => {
                let page = match work.ask.get("do").and_then(Json::text) {
                    Some("page") => Tell::All,
                    Some("inspect") => Tell::Nothing,
                    _ => Tell::Changes,
                };
                return Some(Ok(Said { text: std::mem::take(said), page, picture: None }));
            }
            Phase::Picture(taken, part) => {
                let part = *part;
                let Some(picture) = taken.take() else {
                    let hidden = "the window drew no picture. It draws none while it is hidden or minimized.";
                    return (now >= work.until).then(|| Err(hidden.into()));
                };
                return Some(picture.map(|image| {
                    let picture = part.map_or(image.clone(), |part| cut(&image, part, ui.scale()));
                    let text = format!("{} × {} pixels", picture.width, picture.height);
                    Said { text, page: Tell::Nothing, picture: Some(picture) }
                }));
            }
            Phase::Wait { text, gone } => {
                let shows = ui.access_tree().iter().any(|node| holds(node, text));
                if shows != *gone {
                    let said = format!("{text:?} {}", if *gone { "is gone" } else { "is on the page" });
                    return Some(Ok(Said { text: said, page: Tell::Changes, picture: None }));
                }
                let still = if *gone { "is still on the page" } else { "did not come" };
                return (now >= work.until).then(|| Err(format!("{text:?} {still}")));
            }
            Phase::New | Phase::Shown(_) | Phase::Done(_) => return None,
        };
        match next {
            Ok(phase) => {
                work.phase = phase;
                // The page has yet to come to rest from it.
                self.quiet = 0;
                None
            }
            Err(err) => Some(Err(err)),
        }
    }

    /// Starts a request. One that is for a node first brings that into view.
    fn begin(
        &mut self,
        ui: &mut Ui,
        driven: &mut Driven,
        ask: &Json,
        now: Instant,
        until: &mut Instant,
    ) -> Result<Phase, String> {
        let Some(target) = ask.get("target") else { return self.act(ui, driven, ask, None, now, until) };
        let target = target.text().ok_or("`target` is a text")?;
        let types = ask.get("do").and_then(Json::text) == Some("type");
        let node = self.find(ui, target, types)?;
        if ask.get("do").and_then(Json::text) == Some("inspect") {
            return self.act(ui, driven, ask, Some(node), now, until);
        }
        ui.reveal(node);
        *until = now + REST;
        Ok(Phase::Shown(node))
    }

    fn act(
        &mut self,
        ui: &mut Ui,
        driven: &mut Driven,
        ask: &Json,
        node: Option<NodeId>,
        now: Instant,
        until: &mut Instant,
    ) -> Result<Phase, String> {
        *until = now + REST;
        let number = |name: &str| ask.get(name).and_then(Json::number);
        let text = |name: &str| ask.get(name).and_then(Json::text);
        match text("do").ok_or("`do` says what to do")? {
            "page" => Ok(Phase::Done(String::new())),
            "click" => {
                let (at, on) = self.spot(ui, ask, node, true)?;
                let count = number("count").unwrap_or(1.).clamp(1., 3.) as usize;
                let button = text("button").unwrap_or("left");
                let button = match button {
                    "left" => PointerButton::Primary,
                    "right" => PointerButton::Secondary,
                    "middle" => PointerButton::Middle,
                    other => return Err(format!("no button {other:?}: use left, right or middle")),
                };
                let (held, _) = held(text("modifiers").unwrap_or_default())?;
                ui.dispatch(Event::MouseMove { pos: at });
                ui.set_modifiers(held);
                for _ in 0..count {
                    if button == PointerButton::Primary {
                        ui.dispatch(Event::MouseDown { pos: at });
                        ui.dispatch(Event::MouseUp { pos: at });
                    } else {
                        ui.dispatch(Event::ButtonDown { pos: at, button });
                    }
                }
                ui.set_modifiers(KeyModifiers::default());
                Ok(Phase::Done(format!("Clicked {on}.")))
            }
            "hover" => {
                let (at, on) = self.spot(ui, ask, node, false)?;
                ui.dispatch(Event::MouseMove { pos: at });
                Ok(Phase::Done(format!("The pointer is over {on}.")))
            }
            "drag" => {
                let (from, on) = self.spot(ui, ask, node, true)?;
                let to = match text("to") {
                    Some(to) => self.find(ui, to, false).and_then(|to| self.reach(ui, to))?,
                    None => point(
                        number("to_x").ok_or("`to`, or `to_x` and `to_y`, say where the drag ends")? as f32,
                        number("to_y").ok_or("`to_y` is missing")? as f32,
                    ),
                };
                let between = |step: u8| {
                    let part = f32::from(step) / f32::from(MOVES);
                    Event::MouseMove { pos: point(from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part) }
                };
                let mut events = VecDeque::from([between(0), Event::MouseDown { pos: from }]);
                events.extend((1..=MOVES).map(between));
                events.push_back(Event::MouseUp { pos: to });
                Ok(Phase::Events(events, format!("Dragged {on} to {}, {}.", to.x.round(), to.y.round())))
            }
            "scroll" => {
                let middle = point(ui.viewport().w / 2., ui.viewport().h / 2.);
                let is_free = node.is_none() && ask.get("x").is_none();
                let (at, on) = if is_free { (middle, "the page".into()) } else { self.spot(ui, ask, node, false)? };
                let delta = point(number("dx").unwrap_or(0.) as f32, number("dy").unwrap_or(0.) as f32);
                if delta == Point::default() {
                    return Err("`dx` and `dy` say how far, in logical pixels".into());
                }
                ui.dispatch(Event::MouseMove { pos: at });
                let moved =
                    if ui.dispatch(Event::Scroll { pos: at, delta }) { "Scrolled" } else { "Nothing scrolls at" };
                Ok(Phase::Done(format!("{moved} {on}.")))
            }
            "type" => self.type_text(ui, driven, ask, node),
            "key" => {
                let keys = text("keys").ok_or("`keys` names the key, such as `enter` or `cmd-s`")?;
                let mut unused = Vec::new();
                for key in keys.split_whitespace() {
                    let parsed = key.parse::<Key>().map_err(|err| err.to_string())?;
                    if !press(ui, driven, parsed) {
                        unused.push(key);
                    }
                }
                let unused =
                    if unused.is_empty() { String::new() } else { format!(" Nothing used {}.", unused.join(" ")) };
                Ok(Phase::Done(format!("Pressed {keys}.{unused}")))
            }
            "inspect" => {
                let node = match node {
                    Some(node) => node,
                    None => {
                        let at = self.place(ask).ok_or("`target`, or `x` and `y`, say what to look at")?;
                        ui.hit_test(at).ok_or("no node is there")?
                    }
                };
                Ok(Phase::Done(self.inspect(ui, node)))
            }
            "picture" => {
                let part = node.map(|node| ui.seen_bounds(node).ok_or("it is not in view")).transpose()?;
                let taken = Rc::new(RefCell::new(None));
                let slot = taken.clone();
                ui.take_picture(move |_, picture| *slot.borrow_mut() = Some(picture));
                *until = now + PICTURE;
                Ok(Phase::Picture(taken, part))
            }
            "wait" => {
                let gone = ask.get("gone").and_then(Json::text);
                let wanted = text("text").or(gone).ok_or("`text` or `gone` says what to wait for")?.to_string();
                let long = number("ms").unwrap_or(PATIENCE.0).clamp(0., PATIENCE.1);
                *until = now + Duration::from_secs_f64(long / 1000.);
                Ok(Phase::Wait { text: wanted, gone: gone.is_some() })
            }
            "choose_files" => self.choose_files(ui, ask),
            "quit" => {
                ui.close_window();
                *until = now + PICTURE;
                Ok(Phase::Done("The app was told to close.".into()))
            }
            other => Err(format!("nothing is called {other:?}")),
        }
    }

    /// The node that `target` means: a name from the outline, or what a node is called. With `types` a field is meant.
    fn find(&mut self, ui: &Ui, target: &str, types: bool) -> Result<NodeId, String> {
        if let Some(node) = self.names.node(target) {
            return if ui.is_live(node) { Ok(node) } else { Err(format!("[{target}] is gone from the page")) };
        }
        let nodes = ui.access_tree();
        let wanted = target.trim().to_lowercase();
        let is_field = |node: &AccessNode| matches!(node.role, Role::TextField | Role::TextArea | Role::PasswordField);
        let is_used = |node: &AccessNode| {
            if types { is_field(node) } else { node.can_press || node.can_adjust || node.focusable || is_field(node) }
        };
        let is_called = |node: &AccessNode| node.label.trim().to_lowercase() == wanted;
        let has = |node: &AccessNode| node.label.to_lowercase().contains(&wanted);
        // What can be used comes before what only says the words, and the whole name before a part of it.
        let ways: [&dyn Fn(&AccessNode) -> bool; 4] =
            [&|n| is_used(n) && is_called(n), &|n| is_used(n) && has(n), &is_called, &has];
        for way in ways {
            let found: Vec<&AccessNode> = nodes.iter().filter(|node| way(node)).collect();
            match found[..] {
                [] => {}
                [one] => return Ok(one.id),
                _ => {
                    let mut lines: Vec<String> =
                        found.iter().take(CHOICE).map(|node| page::line(ui, &mut self.names, node)).collect();
                    if found.len() > CHOICE {
                        lines.push(format!("and {} more", found.len() - CHOICE));
                    }
                    return Err(format!("{target:?} may be any of these. Name one by its [e…]:\n{}", lines.join("\n")));
                }
            }
        }
        Err(format!("nothing on the page is called {target:?}"))
    }

    /// The point that `x` and `y` name.
    fn place(&self, ask: &Json) -> Option<Point> {
        let number = |name: &str| ask.get(name).and_then(Json::number);
        Some(point(number("x")? as f32, number("y")? as f32))
    }

    /// Where the pointer goes, and what is there in words.
    fn spot(&mut self, ui: &Ui, ask: &Json, node: Option<NodeId>, uses: bool) -> Result<(Point, String), String> {
        let Some(node) = node else {
            let at = self.place(ask).ok_or("`target`, or `x` and `y`, say where")?;
            return Ok((at, format!("{}, {}", at.x, at.y)));
        };
        let listed = ui.access_tree().into_iter().find(|listed| listed.id == node);
        let name = match &listed {
            Some(listed) => page::line(ui, &mut self.names, listed),
            None => format!("[{}]", self.names.of(node)),
        };
        if uses && listed.is_some_and(|listed| listed.disabled) {
            return Err(format!("{name} takes no press"));
        }
        Ok((self.reach(ui, node)?, name))
    }

    /// A point of the node where the pointer is on it, and not on something above it.
    fn reach(&mut self, ui: &Ui, node: NodeId) -> Result<Point, String> {
        let name = self.names.of(node);
        let seen = ui.seen_bounds(node).ok_or_else(|| format!("[{name}] is not in view"))?;
        let is_under = |mut node: NodeId, above: NodeId| loop {
            if node == above {
                return true;
            }
            let Some(parent) = ui.parent(node) else { return false };
            node = parent;
        };
        let part = |x: f32, y: f32| point(seen.x + seen.w * x, seen.y + seen.h * y);
        let places = [part(0.5, 0.5), part(0.1, 0.5), part(0.9, 0.5), part(0.5, 0.1), part(0.5, 0.9)];
        let is_there = |at: &Point| ui.hit_test(*at).is_some_and(|hit| is_under(hit, node) || is_under(node, hit));
        if let Some(at) = places.into_iter().find(is_there) {
            return Ok(at);
        }
        let above = ui.access_at(places[0]).and_then(|id| ui.access_tree().into_iter().find(|listed| listed.id == id));
        let above = above.map_or("something else".to_string(), |above| page::line(ui, &mut self.names, &above));
        Err(format!("[{name}] is covered by {above}"))
    }

    fn type_text(
        &mut self,
        ui: &mut Ui,
        driven: &mut Driven,
        ask: &Json,
        node: Option<NodeId>,
    ) -> Result<Phase, String> {
        let text = ask.get("text").and_then(Json::text).ok_or("`text` is what to type")?;
        let is_set = |name: &str| ask.get(name).is_some_and(Json::is_true);
        if node.is_some() {
            let (at, name) = self.spot(ui, ask, node, true)?;
            for event in [Event::MouseMove { pos: at }, Event::MouseDown { pos: at }, Event::MouseUp { pos: at }] {
                ui.dispatch(event);
            }
            if ui.focused().is_none() {
                return Err(format!("{name} does not take the keyboard"));
            }
        }
        if ui.focused_input().is_some() {
            if is_set("clear") {
                ui.edit(EditCommand::SelectAll);
            }
            // It takes the place of what is selected in one step, as a user's typing does.
            let edit =
                if text.is_empty() { EditCommand::Delete(Motion::Left) } else { EditCommand::Insert(text.into()) };
            if is_set("clear") || !text.is_empty() {
                ui.edit(edit);
            }
        } else {
            // What takes the keys itself, such as a terminal, gets them one by one.
            for c in text.chars() {
                let name = match c {
                    ' ' => "space".into(),
                    '\n' => "enter".into(),
                    '\t' => "tab".into(),
                    c => c.to_string(),
                };
                if !press(ui, driven, Key { name, shift: c.is_uppercase(), ..Key::default() }) {
                    return Err(format!("nothing takes the text: {c:?} was not used. Name a field with `target`"));
                }
            }
        }
        if is_set("submit") {
            press(ui, driven, Key { name: "enter".into(), ..Key::default() });
        }
        Ok(Phase::Done("Typed the text.".into()))
    }

    fn choose_files(&mut self, ui: &mut Ui, ask: &Json) -> Result<Phase, String> {
        if !self.is_headless {
            return Err("the window has the dialog of the system, which is for the user".into());
        }
        let files = ask.get("files").and_then(Json::list).unwrap_or_default();
        let files: Vec<PathBuf> = files.iter().filter_map(Json::text).map(PathBuf::from).collect();
        let (id, dialog) = self.dialog.take().ok_or("the app shows no file dialog")?;
        if files.len() > 1 && dialog.kind != FileDialogKind::OpenMany {
            self.dialog = Some((id, dialog));
            return Err("the dialog takes one file".into());
        }
        let said = if files.is_empty() { "Cancelled the file dialog." } else { "Gave the app the files." };
        ui.answer_file_dialog(id, files);
        Ok(Phase::Done(said.into()))
    }

    /// What there is to know about a node, and about those around it.
    fn inspect(&mut self, ui: &Ui, node: NodeId) -> String {
        let mut out = format!("[{}]\n", self.names.of(node));
        for (name, value) in page::describe(ui, node) {
            out.push_str(&format!("{name}: {value}\n"));
        }
        let mut name = |id| self.names.of(id);
        if let Some(parent) = ui.parent(node) {
            out.push_str(&format!("in: [{}]\n", name(parent)));
        }
        let children = ui.children(node);
        let names: Vec<String> = children.iter().take(50).map(|child| format!("[{}]", name(*child))).collect();
        if !names.is_empty() {
            out.push_str(&format!("holds: {}\n", names.join(" ")));
        }
        out
    }

    fn reply(&mut self, ui: &Ui, ask: &Json, said: Result<Said, String>) {
        let mut picture = None;
        let text = said.map(|said| {
            picture = said.picture;
            let now = page::outline(ui, &mut self.names);
            let mut parts = vec![said.text];
            parts.append(&mut self.notes);
            if let Some((_, dialog)) = &self.dialog {
                parts.push(format!("The app shows a file dialog ({}). Answer it with `choose_files`.", kind(dialog)));
            }
            match said.page {
                Tell::Nothing => {}
                Tell::Changes => match page::changes(&self.told, &now) {
                    Some(changes) if changes.is_empty() => parts.push("Nothing changed on the page.".into()),
                    Some(changes) => parts.push(format!("What changed on the page:\n{changes}")),
                    None => parts.push(format!("The page now:\n{now}")),
                },
                Tell::All => parts.push(now.clone()),
            }
            if !matches!(said.page, Tell::Nothing) {
                self.told = now;
            }
            parts.retain(|part| !part.is_empty());
            parts.join("\n")
        });
        self.send(ask, &text, picture);
    }

    fn send(&self, ask: &Json, said: &Result<String, String>, picture: Option<Image>) {
        let id = ask.get("id").cloned().unwrap_or(Json::Null);
        let (Ok(text) | Err(text)) = said;
        let mut answer = object([("id", id), ("ok", Json::Bool(said.is_ok())), ("text", text.as_str().into())]);
        if let Some(picture) = picture {
            answer = answer.with("png", base64::encode(&png::encode(&picture)).into());
        }
        (self.answer)(&answer);
    }
}

/// What a file dialog is for, in words.
fn kind(dialog: &FileDialog) -> String {
    let kind = match dialog.kind {
        FileDialogKind::Open => "a file to open",
        FileDialogKind::OpenMany => "files to open",
        FileDialogKind::Folder => "a folder",
        FileDialogKind::Save => "where to save a file",
    };
    dialog.title.as_ref().map_or(kind.to_string(), |title| format!("{title:?}, {kind}"))
}

/// Whether a node says `text`, in its label or its value.
fn holds(node: &AccessNode, text: &str) -> bool {
    let text = text.to_lowercase();
    let value = matches!(&node.value, AccessValue::Text(value) if value.to_lowercase().contains(&text));
    value || node.label.to_lowercase().contains(&text)
}

/// The modifiers in `cmd-shift`, as the page has them and as a press has them. Off macOS Control is the main one, and
/// the page sees it as Command.
fn held(text: &str) -> Result<(KeyModifiers, Modifiers), String> {
    if text.is_empty() {
        return Ok((KeyModifiers::default(), Modifiers::default()));
    }
    let key: Key =
        format!("{text}-a").parse().map_err(|_| format!("{text:?} is no modifier: use cmd, ctrl, alt or shift"))?;
    Ok(modifiers(&key))
}

fn modifiers(key: &Key) -> (KeyModifiers, Modifiers) {
    let is_mac = cfg!(target_os = "macos");
    let command = key.command || key.control && !is_mac;
    let page = KeyModifiers { shift: key.shift, control: key.control && is_mac, option: key.option, command };
    let press = Modifiers { shift: key.shift, control: command, alt: key.option };
    (page, press)
}

/// Presses a key as the user does: it edits the focused input, or goes to the page, the app and the menus. Returns
/// whether one of them used it.
fn press(ui: &mut Ui, driven: &mut Driven, mut key: Key) -> bool {
    let (page, held) = modifiers(&key);
    (key.command, key.control) = (page.command, page.control);
    let named = KEY_NAMES.iter().find(|name| **name == key.name);
    let types = !(key.command || key.control || key.option);
    let text = match named {
        Some(&"space") => Some(" ".to_string()),
        Some(_) => None,
        None if key.shift => Some(key.name.to_uppercase()),
        None => Some(key.name.clone()),
    };
    let press = KeyPress {
        key: named.map_or_else(|| KeyName::Character(key.name.clone()), |name| KeyName::Named(name)),
        text: text.filter(|_| types),
    };
    ui.set_modifiers(page);
    // Control of a Mac is not the main modifier there, which is all that a press can tell.
    let used = !key.control && edit_by_key(ui, &press, held) || organza::press(ui, driven.app, driven.menus, &key);
    ui.set_modifiers(KeyModifiers::default());
    used
}

/// The part of the picture that `part` is, in logical pixels of which each is `scale` pixels wide.
fn cut(image: &Image, part: Rect, scale: f32) -> Image {
    let side = |from: f32, long: f32, most: u32| {
        let start = ((from * scale).floor().max(0.) as u32).min(most.saturating_sub(1));
        let end = (((from + long) * scale).ceil() as u32).clamp(start + 1, most.max(start + 1));
        (start as usize, end as usize)
    };
    let ((left, right), (top, bottom)) = (side(part.x, part.w, image.width), side(part.y, part.h, image.height));
    let row = image.width as usize * 4;
    let rows = image.pixels.chunks_exact(row.max(1)).skip(top).take(bottom - top);
    let pixels: Vec<u8> = rows.flat_map(|row| row[left * 4..right * 4].iter().copied()).collect();
    Image::new((right - left) as u32, (bottom - top) as u32, pixels).unwrap_or_else(|| image.clone())
}

#[cfg(test)]
#[path = "drive_tests.rs"]
mod tests;
