//! The clipboard, and the files that are dragged over the window: what another program offers comes through a pipe.

use std::cell::RefCell;
use std::io::{self, PipeReader, Read, Write};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use organza::{Clipboard, Point};

use super::protocol::{self as p, Kind};
use super::{Arg, Connection, Globals, Id, Proxy, Said, State};
use crate::sys::poll::{self, Wait};
use crate::uris;
use crate::window::Event;

/// The names of plain text, the best first. The upper ones are those of X11, which some programs still offer alone.
const TEXTS: [&str; 5] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING", "TEXT"];

const FILES: &str = "text/uri-list";

/// How long another program may be silent before what it offers is given up.
const PATIENCE: Duration = Duration::from_millis(1000);

/// Copying, as `wl_data_device_manager` counts what is done with something that is dragged.
const COPY: u32 = 1;

/// Something that another program offers, in some forms.
struct Offer {
    proxy: Proxy,
    forms: Vec<String>,
}

impl Offer {
    /// The first of `names` that it has.
    fn form<'a>(&self, names: &[&'a str]) -> Option<&'a str> {
        names.iter().copied().find(|name| self.forms.iter().any(|form| form == name))
    }

    /// Asks for it in `form`. It comes through the pipe once the request is sent.
    fn receive(&self, form: &str) -> io::Result<PipeReader> {
        let (reader, writer) = io::pipe()?;
        self.proxy.send(p::data_offer::RECEIVE, &[Arg::Text(form), Arg::File(writer.as_fd())]);
        Ok(reader)
    }

    fn end(self) {
        self.proxy.end(p::data_offer::DESTROY);
    }
}

/// Files that are held over the window.
struct Drag {
    offer: Offer,
    files: Vec<PathBuf>,
    at: Point,
}

/// What this window copied, for as long as the clipboard has it.
pub(super) struct Copied {
    pub source: Proxy,
    pub text: Arc<str>,
}

/// What comes from other programs and goes to them.
pub(super) struct Data {
    pub manager: Option<Proxy>,
    pub device: Option<Proxy>,
    /// Offers of which it is not known yet what they are for.
    new: Vec<Offer>,
    selection: Option<Offer>,
    pub copied: Option<Copied>,
    drag: Option<Drag>,
}

/// All that comes through `pipe`, or what came until the other program was silent for too long.
fn read_all(mut pipe: PipeReader) -> Vec<u8> {
    use std::os::fd::AsRawFd;
    let (mut all, mut some) = (Vec::new(), [0; 4096]);
    loop {
        match poll::poll(pipe.as_raw_fd(), false, &[], Wait::Until(Instant::now() + PATIENCE)) {
            Ok(true) => {}
            _ => return all,
        }
        match pipe.read(&mut some) {
            Ok(0) | Err(_) => return all,
            Ok(length) => all.extend_from_slice(&some[..length]),
        }
    }
}

impl Data {
    pub fn new(globals: &Globals, seat: Option<&Proxy>) -> Data {
        let manager = globals.one(&p::DATA_DEVICE_MANAGER);
        let device = manager.as_ref().zip(seat).map(|(manager, seat)| {
            manager.make(p::data_device_manager::GET_DATA_DEVICE, &[Arg::New, Arg::Object(seat)])
        });
        Data { manager, device, new: Vec::new(), selection: None, copied: None, drag: None }
    }

    /// Takes the offer `id` out of those whose purpose is not known.
    fn take_new(&mut self, id: Option<Id>) -> Option<Offer> {
        let at = self.new.iter().position(|offer| Some(offer.proxy.id()) == id)?;
        Some(self.new.swap_remove(at))
    }

    /// Hears of the forms of an offer, or who wants what this window copied.
    pub fn hear(&mut self, said: &mut Said) {
        if said.kind == Kind::DataOffer {
            if said.code == p::data_offer::ON_OFFER
                && let Some(offer) = self.new.iter_mut().find(|offer| offer.proxy.id() == said.from)
            {
                offer.forms.extend(said.text(0).map(str::to_owned));
            }
            return;
        }
        let Some(copied) = self.copied.as_ref().filter(|copied| copied.source.id() == said.from) else { return };
        match said.code {
            p::data_source::ON_SEND => {
                let Some(to) = said.take_file(1) else { return };
                let text = copied.text.clone();
                // The other program may read slowly, and this window may be the one that reads.
                let write = move || drop(std::fs::File::from(to).write_all(text.as_bytes()));
                let _ = thread::Builder::new().name("clipboard".into()).spawn(write);
            }
            p::data_source::ON_CANCELLED => {
                if let Some(copied) = self.copied.take() {
                    copied.source.end(p::data_source::DESTROY);
                }
            }
            _ => {}
        }
    }

    /// Puts `text` in the clipboard. `serial` is the number of what the user did for it.
    fn copy(&mut self, text: &str, serial: u32) {
        let Some((manager, device)) = self.manager.as_ref().zip(self.device.as_ref()) else { return };
        let source = manager.make(p::data_device_manager::CREATE_DATA_SOURCE, &[Arg::New]);
        for name in TEXTS {
            source.send(p::data_source::OFFER, &[Arg::Text(name)]);
        }
        device.send(p::data_device::SET_SELECTION, &[Arg::Object(&source), Arg::Uint(serial)]);
        if let Some(old) = self.copied.replace(Copied { source, text: text.into() }) {
            old.source.end(p::data_source::DESTROY);
        }
    }
}

impl State {
    pub(super) fn hear_data_device(&mut self, said: &mut Said) {
        use p::data_device;
        let data = &mut self.data;
        match said.code {
            data_device::ON_DATA_OFFER => {
                data.new.extend(said.take_new(0).map(|proxy| Offer { proxy, forms: Vec::new() }));
            }
            data_device::ON_SELECTION => {
                let new = data.take_new(said.object(0));
                if let Some(old) = std::mem::replace(&mut data.selection, new) {
                    old.end();
                }
            }
            data_device::ON_ENTER => {
                let Some(offer) = data.take_new(said.object(4)) else { return };
                let is_here = said.object(1) == Some(self.surface.id());
                let pipe = offer.form(&[FILES]).filter(|_| is_here).and_then(|form| offer.receive(form).ok());
                let serial = Arg::Uint(said.uint(0));
                let Some(pipe) = pipe else {
                    offer.proxy.send(p::data_offer::ACCEPT, &[serial, Arg::None]);
                    return offer.end();
                };
                offer.proxy.send(p::data_offer::ACCEPT, &[serial, Arg::Text(FILES)]);
                if offer.proxy.version() >= 3 {
                    offer.proxy.send(p::data_offer::SET_ACTIONS, &[Arg::Uint(COPY), Arg::Uint(COPY)]);
                }
                self.connection.flush();
                let files = uris::files(&String::from_utf8_lossy(&read_all(pipe)));
                let at = Point { x: said.fixed(2) as f32, y: said.fixed(3) as f32 };
                self.events.push_back(Event::FilesOver(at, files.clone()));
                data.drag = Some(Drag { offer, files, at });
            }
            data_device::ON_MOTION => {
                if let Some(drag) = &mut data.drag {
                    drag.at = Point { x: said.fixed(1) as f32, y: said.fixed(2) as f32 };
                    self.events.push_back(Event::FilesOver(drag.at, drag.files.clone()));
                }
            }
            data_device::ON_DROP => {
                if let Some(Drag { offer, files, at }) = data.drag.take() {
                    self.events.push_back(Event::FilesDropped(at, files));
                    if offer.proxy.version() >= 3 {
                        offer.proxy.send(p::data_offer::FINISH, &[]);
                    }
                    offer.end();
                }
            }
            data_device::ON_LEAVE => {
                if let Some(drag) = data.drag.take() {
                    drag.offer.end();
                    self.events.push_back(Event::FilesLeft);
                }
            }
            _ => {}
        }
    }
}

/// The clipboard of the session, for the page.
pub(super) struct Pasteboard {
    pub connection: &'static Connection,
    pub state: Rc<RefCell<State>>,
}

impl Clipboard for Pasteboard {
    fn read(&mut self) -> Option<String> {
        let state = self.state.borrow();
        if let Some(copied) = &state.data.copied {
            return Some(copied.text.to_string());
        }
        let offer = state.data.selection.as_ref()?;
        let pipe = offer.receive(offer.form(&TEXTS)?).ok()?;
        self.connection.flush();
        let bytes = read_all(pipe);
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn write(&mut self, text: &str) {
        let state = &mut *self.state.borrow_mut();
        let serial = state.seat.as_ref().map_or(0, |seat| seat.last());
        state.data.copy(text, serial);
        self.connection.flush();
    }
}
