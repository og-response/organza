//! The clipboard and files that are dragged over the window. Both are selections of the server: a program that has
//! something says so, and one that wants it asks it for a form of it, which comes as a property of a window.

use std::cell::RefCell;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::{Clipboard, Point};

use super::drag::{Out, Thrown};
use super::wire::{Request, u8_at, u32_at, u32s};
use super::{Atoms, State, Wire, change_property, get_property};
use crate::copied::{self, Copied, FILES};
use crate::sys::poll::{self, Wait};
use crate::uris;
use crate::window::Event;

const SET_SELECTION_OWNER: u8 = 22;
const CONVERT_SELECTION: u8 = 24;
const SEND_EVENT: u8 = 25;

/// The type of a list of types.
const ATOM: u32 = 4;

/// How long another program may be silent before what it has is given up.
const PATIENCE: Duration = Duration::from_millis(1000);

/// Room for the head of a request that changes a property.
const HEAD: usize = 64;

/// Something on its way to another program, in parts: it takes the next one when it has deleted the last.
pub struct Outgoing {
    window: u32,
    property: u32,
    target: u32,
    bytes: Vec<u8>,
    sent: usize,
}

/// Files that are held over the window.
#[derive(Default)]
struct Drag {
    /// The window that they come from, and the version of the protocol that it speaks.
    from: u32,
    version: u32,
    has_files: bool,
    /// Whether they were asked for, and came.
    is_asked: bool,
    files: Option<Rc<[PathBuf]>>,
    at: Point,
    /// The user let them go before they came.
    is_dropped: bool,
}

/// What comes from other programs and goes to them.
#[derive(Default)]
pub struct Data {
    /// What this window copied, for as long as the clipboard has it.
    pub copied: Option<Rc<Copied>>,
    pub outgoing: Vec<Outgoing>,
    drag: Option<Drag>,
    /// Files of the page that are dragged out of the window, and those that are for another program to take.
    pub out: Option<Out>,
    pub thrown: Option<Thrown>,
    pub dragged: Option<Rc<Copied>>,
}

/// Has the server send `event` to `window`.
pub fn send(wire: &mut Wire, window: u32, mask: u32, event: &[u8; 32]) {
    wire.send(Request::new(SEND_EVENT, 0).u32(window).u32(mask).bytes(event));
}

/// A message to `window` that is no part of the first protocol.
pub fn message(window: u32, kind: u32, numbers: [u32; 5]) -> [u8; 32] {
    const CLIENT_MESSAGE: u8 = 33;
    let mut event = [0; 32];
    (event[0], event[1]) = (CLIENT_MESSAGE, 32);
    for (to, number) in event[4..].as_chunks_mut().0.iter_mut().zip([window, kind].into_iter().chain(numbers)) {
        *to = number.to_ne_bytes();
    }
    event
}

/// The text of a property of the type `kind`: the older types have Latin letters alone.
fn text_of(atoms: &Atoms, kind: u32, bytes: &[u8]) -> String {
    if kind == atoms.string {
        bytes.iter().copied().map(char::from).collect()
    } else {
        String::from_utf8_lossy(bytes).into()
    }
}

impl State {
    /// Asks the owner of `selection` for `target`, as the property `to` of the window.
    fn convert(&mut self, selection: u32, target: u32, to: u32, time: u32) {
        let ask = Request::new(CONVERT_SELECTION, 0).u32(self.window).u32(selection).u32(target).u32(to).u32(time);
        self.wire.send(ask);
    }

    /// Waits for an event that `fits`. All others stay for the loop.
    fn wait_for(&mut self, mut fits: impl FnMut(&[u8]) -> bool) -> io::Result<Option<Vec<u8>>> {
        use std::os::fd::AsRawFd;
        let until = Instant::now() + PATIENCE;
        let mut others = Vec::new();
        self.wire.flush()?;
        let found = loop {
            match self.wire.next() {
                Some(event) if fits(&event) => break Some(event),
                Some(event) => others.push(event),
                None if Instant::now() >= until => break None,
                None => {
                    if poll::poll(self.wire.stream().as_raw_fd(), false, &[], Wait::Until(until))? {
                        self.wire.read()?;
                    }
                }
            }
        };
        self.wire.put_back(others);
        Ok(found)
    }

    /// Takes the property that a selection came as, in parts when it is long.
    fn take_property(&mut self, property: u32) -> io::Result<Option<(u32, Vec<u8>)>> {
        const NEW_VALUE: u8 = 0;
        const PROPERTY_NOTIFY: u8 = 28;
        let window = self.window;
        let Some((kind, whole)) = get_property(&mut self.wire, window, property, true)? else { return Ok(None) };
        if kind != self.atoms.incr {
            return Ok(Some((kind, whole)));
        }
        let mut all = Vec::new();
        loop {
            let is_part = |event: &[u8]| {
                let is_ours = u32_at(event, 4) == window && u32_at(event, 8) == property;
                u8_at(event, 0) & 0x7f == PROPERTY_NOTIFY && is_ours && u8_at(event, 16) == NEW_VALUE
            };
            if self.wait_for(is_part)?.is_none() {
                return Ok(None);
            }
            match get_property(&mut self.wire, window, property, true)? {
                Some((_, part)) if part.is_empty() => return Ok(Some((kind, all))),
                Some((_, part)) => all.extend(part),
                // An event of a part that was taken already.
                None => {}
            }
        }
    }

    /// What another program has in the clipboard, in the first of the forms `targets` that it has.
    fn ask(&mut self, targets: &[u32]) -> io::Result<Option<(u32, Vec<u8>)>> {
        const SELECTION_NOTIFY: u8 = 31;
        let (clipboard, property) = (self.atoms.clipboard, self.atoms.organza);
        for &target in targets {
            self.convert(clipboard, target, property, 0);
            let is_answer = |event: &[u8]| {
                u8_at(event, 0) & 0x7f == SELECTION_NOTIFY
                    && u32_at(event, 12) == clipboard
                    && u32_at(event, 16) == target
            };
            let Some(answer) = self.wait_for(is_answer)? else { return Ok(None) };
            if u32_at(&answer, 20) != 0 {
                return self.take_property(property);
            }
        }
        Ok(None)
    }

    /// What another program has in the clipboard as text, in the first of the forms `targets` that it has.
    fn ask_text(&mut self, targets: [u32; 2]) -> io::Result<Option<String>> {
        let took = self.ask(&targets)?;
        Ok(took.map(|(kind, bytes)| text_of(&self.atoms, kind, &bytes)))
    }

    /// The text in the clipboard.
    fn paste(&mut self) -> io::Result<Option<String>> {
        match copied::ours() {
            Some(copied) => Ok(copied.text()),
            None => self.ask_text([self.atoms.utf8, self.atoms.string]),
        }
    }

    /// The files in the clipboard.
    fn paste_files(&mut self) -> io::Result<Vec<PathBuf>> {
        if let Some(copied) = copied::ours() {
            return Ok(copied.files());
        }
        let list = self.ask_text([self.atoms.uri_list, self.atoms.gnome_files])?;
        Ok(list.map_or(Vec::new(), |list| uris::files(&list)))
    }

    /// The picture in the clipboard.
    fn paste_picture(&mut self) -> io::Result<Option<Vec<u8>>> {
        if let Some(copied) = copied::ours() {
            return Ok(copied.picture());
        }
        let Atoms { png, jpeg, bmp, .. } = self.atoms;
        Ok(self.ask(&[png, jpeg, bmp])?.map(|(_, bytes)| bytes))
    }

    /// Puts `copied` in the clipboard.
    pub fn copy(&mut self, copied: Copied) -> io::Result<()> {
        self.data.copied = Some(copied::keep(copied));
        let own = Request::new(SET_SELECTION_OWNER, 0).u32(self.window).u32(self.atoms.clipboard).u32(self.time);
        self.wire.send(own);
        self.wire.flush()
    }

    /// Another program has the clipboard now.
    pub fn lose_clipboard(&mut self, event: &[u8]) {
        if u32_at(event, 12) == self.atoms.clipboard {
            self.data.copied = None;
        } else if u32_at(event, 12) == self.atoms.xdnd_selection {
            self.data.dragged = None;
        }
    }

    /// Gives another program what it asks this window for.
    pub fn give(&mut self, event: &[u8]) {
        const SELECTION_NOTIFY: u8 = 31;
        let [time, window, selection, target, property] = [4, 12, 16, 20, 24].map(|at| u32_at(event, at));
        // The oldest programs name no property.
        let property = if property == 0 { target } else { property };
        let copied = match selection {
            _ if selection == self.atoms.clipboard => self.data.copied.clone(),
            _ if selection == self.atoms.xdnd_selection => self.data.dragged.clone(),
            _ => None,
        };
        let is_given = copied.is_some_and(|copied| self.give_form(window, property, target, &copied));
        let mut answer = [0; 32];
        answer[0] = SELECTION_NOTIFY;
        let numbers = [time, window, selection, target, if is_given { property } else { 0 }];
        for (to, number) in answer[4..].as_chunks_mut().0.iter_mut().zip(numbers) {
            *to = number.to_ne_bytes();
        }
        send(&mut self.wire, window, 0, &answer);
    }

    fn give_form(&mut self, window: u32, property: u32, target: u32, copied: &Copied) -> bool {
        const CHANGE_WINDOW: u8 = 2;
        const EVENTS: u32 = 1 << 11;
        const PROPERTY_CHANGES: u32 = 1 << 22;
        let Atoms { targets, utf8, plain, string, text: any, incr, uri_list, gnome_files, png, .. } = self.atoms;
        let forms: &[u32] = match copied {
            Copied::Text(_) => &[utf8, plain, string, any],
            Copied::Files(_) => &[uri_list, gnome_files],
            Copied::Picture(_) => &[png],
        };
        if target == targets {
            let list: Vec<u8> = [&[targets], forms].concat().iter().flat_map(|atom| atom.to_ne_bytes()).collect();
            change_property(&mut self.wire, window, property, ATOM, 32, &list);
            return true;
        }
        if !forms.contains(&target) {
            return false;
        }
        let bytes = copied.in_form(if target == gnome_files { FILES[1] } else { copied.forms()[0] });
        let kind = if target == any { utf8 } else { target };
        if bytes.len() + HEAD <= self.wire.setup.longest {
            change_property(&mut self.wire, window, property, kind, 8, &bytes);
            return true;
        }
        // Too long for a request: it goes in parts.
        self.wire.send(Request::new(CHANGE_WINDOW, 0).u32(window).u32(EVENTS).u32(PROPERTY_CHANGES));
        change_property(&mut self.wire, window, property, incr, 32, &(bytes.len() as u32).to_ne_bytes());
        self.data.outgoing.push(Outgoing { window, property, target: kind, bytes, sent: 0 });
        true
    }

    /// Another program has taken a part of a long text, and gets the next one. An empty one ends it.
    pub fn give_more(&mut self, event: &[u8]) {
        const DELETED: u8 = 1;
        let (window, property) = (u32_at(event, 4), u32_at(event, 8));
        let is_it = |out: &Outgoing| out.window == window && out.property == property;
        let Some(at) = self.data.outgoing.iter().position(is_it).filter(|_| u8_at(event, 16) == DELETED) else {
            return;
        };
        let out = &mut self.data.outgoing[at];
        let part = &out.bytes[out.sent..];
        let part = &part[..part.len().min(self.wire.setup.longest - HEAD)];
        change_property(&mut self.wire, window, property, out.target, 8, part);
        out.sent += part.len();
        if part.is_empty() {
            self.data.outgoing.swap_remove(at);
        }
    }

    /// A message of the protocol of dragging, XDND.
    pub fn hear_drag(&mut self, kind: u32, numbers: [u32; 5]) -> io::Result<()> {
        let atoms = self.atoms;
        if kind == atoms.xdnd_status {
            self.hear_status(numbers);
            return Ok(());
        }
        let from = numbers[0];
        if kind == atoms.xdnd_enter {
            let has_more = numbers[1] & 1 != 0;
            let kinds = if has_more {
                let list = get_property(&mut self.wire, from, atoms.xdnd_type_list, false)?;
                list.map_or(Vec::new(), |(_, list)| u32s(&list).collect())
            } else {
                numbers[2..].to_vec()
            };
            let has_files = kinds.contains(&atoms.uri_list);
            self.data.drag = Some(Drag { from, version: numbers[1] >> 24, has_files, ..Drag::default() });
            return Ok(());
        }
        let (window, scale) = (self.window, self.scale);
        let Some(drag) = self.data.drag.as_mut().filter(|drag| drag.from == from) else { return Ok(()) };
        if kind == atoms.xdnd_position {
            let root = ((numbers[2] >> 16) as i16, numbers[2] as i16);
            drag.at = super::place_in(&mut self.wire, window, root)?.map_or(drag.at, |at| super::points(at, scale));
            let has_files = drag.has_files;
            let asks = has_files && !std::mem::replace(&mut drag.is_asked, true);
            let action = if has_files { atoms.xdnd_copy } else { 0 };
            // Every move is to be said, wherever it is.
            let answer = [window, u32::from(has_files) | 2, 0, 0, action];
            send(&mut self.wire, from, 0, &message(from, atoms.xdnd_status, answer));
            if asks {
                self.convert(atoms.xdnd_selection, atoms.uri_list, atoms.xdnd_selection, numbers[3]);
            } else {
                self.show_drag();
            }
        } else if kind == atoms.xdnd_leave {
            let had_files = drag.files.is_some();
            self.data.drag = None;
            self.events.extend(had_files.then_some(Event::FilesLeft));
        } else if kind == atoms.xdnd_drop {
            drag.is_dropped = true;
            if drag.files.is_some() || !drag.has_files {
                self.drop_files();
            }
        }
        Ok(())
    }

    /// The files that are dragged have come, or the program they come from has none.
    pub fn hear_files(&mut self, event: &[u8]) -> io::Result<()> {
        if u32_at(event, 12) != self.atoms.xdnd_selection || self.data.drag.is_none() {
            return Ok(());
        }
        let property = u32_at(event, 20);
        let took = if property == 0 { None } else { self.take_property(property)? };
        let files = took.map_or(Vec::new(), |(_, list)| uris::files(&String::from_utf8_lossy(&list)));
        if let Some(drag) = &mut self.data.drag {
            drag.files = Some(files.into());
            if drag.is_dropped { self.drop_files() } else { self.show_drag() }
        }
        Ok(())
    }

    fn show_drag(&mut self) {
        if let Some(Drag { files: Some(files), at, .. }) = &self.data.drag {
            self.events.push_back(Event::FilesOver(*at, files.clone()));
        }
    }

    fn drop_files(&mut self) {
        let Some(Drag { from, version, files, at, .. }) = self.data.drag.take() else { return };
        let is_taken = files.is_some();
        self.events.extend(files.map(|files| Event::FilesDropped(at, files.to_vec())));
        if version >= 2 {
            let action = if is_taken { self.atoms.xdnd_copy } else { 0 };
            let end = message(from, self.atoms.xdnd_finished, [self.window, is_taken.into(), action, 0, 0]);
            send(&mut self.wire, from, 0, &end);
        }
    }
}

/// The version of the protocol of dragging that the window speaks, as a property of it.
pub fn accept_drags(wire: &mut Wire, window: u32, atoms: &Atoms) {
    const VERSION: u32 = 5;
    change_property(wire, window, atoms.xdnd_aware, ATOM, 32, &VERSION.to_ne_bytes());
}

/// The numbers of a message.
pub fn numbers(event: &[u8]) -> [u32; 5] {
    [12, 16, 20, 24, 28].map(|at| u32_at(event, at))
}

/// The clipboard of the session, for the page.
pub struct Pasteboard(pub Rc<RefCell<State>>);

impl Clipboard for Pasteboard {
    fn read(&mut self) -> Option<String> {
        // An error ends the connection, which the loop hears of.
        self.0.borrow_mut().paste().ok().flatten()
    }

    fn write(&mut self, text: &str) {
        let _ = self.0.borrow_mut().copy(Copied::Text(text.into()));
    }

    fn read_files(&mut self) -> Vec<PathBuf> {
        self.0.borrow_mut().paste_files().unwrap_or_default()
    }

    fn write_files(&mut self, files: &[PathBuf]) {
        let _ = self.0.borrow_mut().copy(Copied::Files(files.into()));
    }

    fn read_picture(&mut self) -> Option<Vec<u8>> {
        self.0.borrow_mut().paste_picture().ok().flatten()
    }

    fn write_picture(&mut self, png: &[u8]) {
        let _ = self.0.borrow_mut().copy(Copied::Picture(png.into()));
    }
}
