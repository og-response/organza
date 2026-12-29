//! The clipboard, and the files that are dragged over the window: what another program offers comes through a pipe.

use std::cell::RefCell;
use std::io::{self, PipeReader, Read, Write};
use std::os::fd::{AsFd, AsRawFd, RawFd};
use std::path::PathBuf;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use organza::{Clipboard, Point};

use super::protocol::{self as p, Kind};
use super::{Arg, Connection, Globals, Id, Proxy, Said, State};
use crate::copied::{Copied, FILES, TEXTS};
use crate::sys::poll::{self, Wait};
use crate::uris;
use crate::window::Event;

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
    files: Files,
    at: Point,
    /// Whether the user let go of them, which may be before their names have come.
    is_dropped: bool,
}

/// The files of a drag. The program that they come from writes their names while the window goes on.
enum Files {
    Coming { pipe: PipeReader, list: Vec<u8>, until: Instant },
    Here(Vec<PathBuf>),
}

impl Files {
    /// Takes what has come. Returns whether the names are all here now, and were not before.
    fn read(&mut self) -> bool {
        let Files::Coming { pipe, list, until } = self else { return false };
        let mut some = [0; 4096];
        while let Ok(true) = poll::poll(pipe.as_raw_fd(), false, &[], Wait::Not) {
            match pipe.read(&mut some) {
                Ok(length) if length > 0 => {
                    list.extend_from_slice(&some[..length]);
                    *until = Instant::now() + PATIENCE;
                }
                _ => return self.end(),
            }
        }
        *until <= Instant::now() && self.end()
    }

    /// Nothing more comes.
    fn end(&mut self) -> bool {
        if let Files::Coming { list, .. } = self {
            *self = Files::Here(uris::files(&String::from_utf8_lossy(list)));
        }
        true
    }
}

/// What this window copied, for as long as the clipboard has it.
pub(super) struct Own {
    pub source: Proxy,
    pub copied: Copied,
}

/// What comes from other programs and goes to them.
pub(super) struct Data {
    pub manager: Option<Proxy>,
    pub device: Option<Proxy>,
    /// Offers of which it is not known yet what they are for.
    new: Vec<Offer>,
    selection: Option<Offer>,
    pub own: Option<Own>,
    drag: Option<Drag>,
}

/// All that comes through `pipe`, or what came until the other program was silent for too long.
fn read_all(mut pipe: PipeReader) -> Vec<u8> {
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
        Data { manager, device, new: Vec::new(), selection: None, own: None, drag: None }
    }

    /// Takes the offer `id` out of those whose purpose is not known.
    fn take_new(&mut self, id: Option<Id>) -> Option<Offer> {
        let at = self.new.iter().position(|offer| Some(offer.proxy.id()) == id)?;
        Some(self.new.swap_remove(at))
    }

    /// The pipe that the names of dragged files come through, and when no more of them are waited for.
    pub fn is_coming(&self) -> Option<(RawFd, Instant)> {
        match &self.drag.as_ref()?.files {
            Files::Coming { pipe, until, .. } => Some((pipe.as_raw_fd(), *until)),
            Files::Here(_) => None,
        }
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
        let Some(own) = self.own.as_ref().filter(|own| own.source.id() == said.from) else { return };
        match said.code {
            p::data_source::ON_SEND => {
                let form = said.text(0).unwrap_or_default().to_owned();
                let Some(to) = said.take_file(1) else { return };
                let copied = own.copied.clone();
                // The other program may read slowly, and this window may be the one that reads.
                let write = move || drop(std::fs::File::from(to).write_all(&copied.in_form(&form)));
                let _ = thread::Builder::new().name("clipboard".into()).spawn(write);
            }
            p::data_source::ON_CANCELLED => {
                if let Some(own) = self.own.take() {
                    own.source.end(p::data_source::DESTROY);
                }
            }
            _ => {}
        }
    }

    /// Puts `copied` in the clipboard. `serial` is the number of what the user did for it.
    fn copy(&mut self, copied: Copied, serial: u32) {
        let Some((manager, device)) = self.manager.as_ref().zip(self.device.as_ref()) else { return };
        let source = manager.make(p::data_device_manager::CREATE_DATA_SOURCE, &[Arg::New]);
        for name in copied.forms() {
            source.send(p::data_source::OFFER, &[Arg::Text(name)]);
        }
        device.send(p::data_device::SET_SELECTION, &[Arg::Object(&source), Arg::Uint(serial)]);
        if let Some(old) = self.own.replace(Own { source, copied }) {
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
                let pipe = offer.form(&FILES[..1]).filter(|_| is_here).and_then(|form| offer.receive(form).ok());
                let serial = Arg::Uint(said.uint(0));
                let Some(pipe) = pipe else {
                    offer.proxy.send(p::data_offer::ACCEPT, &[serial, Arg::None]);
                    return offer.end();
                };
                offer.proxy.send(p::data_offer::ACCEPT, &[serial, Arg::Text(FILES[0])]);
                if offer.proxy.version() >= 3 {
                    offer.proxy.send(p::data_offer::SET_ACTIONS, &[Arg::Uint(COPY), Arg::Uint(COPY)]);
                }
                let files = Files::Coming { pipe, list: Vec::new(), until: Instant::now() + PATIENCE };
                let at = Point { x: said.fixed(2) as f32, y: said.fixed(3) as f32 };
                if let Some(old) = data.drag.replace(Drag { offer, files, at, is_dropped: false }) {
                    old.offer.end();
                }
            }
            data_device::ON_MOTION => {
                if let Some(drag) = &mut data.drag {
                    drag.at = Point { x: said.fixed(1) as f32, y: said.fixed(2) as f32 };
                    self.show_files();
                }
            }
            data_device::ON_DROP => {
                if let Some(drag) = &mut data.drag {
                    drag.is_dropped = true;
                    self.show_files();
                }
            }
            data_device::ON_LEAVE => {
                // What was dropped has left too, and may still be on its way.
                if let Some(drag) = data.drag.take_if(|drag| !drag.is_dropped) {
                    drag.offer.end();
                    self.events.push_back(Event::FilesLeft);
                }
            }
            _ => {}
        }
    }

    /// Takes the names of dragged files that have come.
    pub(super) fn read_files(&mut self) {
        if self.data.drag.as_mut().is_some_and(|drag| drag.files.read()) {
            self.show_files();
        }
    }

    /// Tells the page of the files over it, or gives them to it when the user let go. Without their names it waits.
    fn show_files(&mut self) {
        let Some(Drag { files: Files::Here(files), at, is_dropped, .. }) = &self.data.drag else { return };
        if !is_dropped {
            return self.events.push_back(Event::FilesOver(*at, files.clone()));
        }
        self.events.push_back(Event::FilesDropped(*at, files.clone()));
        if let Some(Drag { offer, .. }) = self.data.drag.take() {
            if offer.proxy.version() >= 3 {
                offer.proxy.send(p::data_offer::FINISH, &[]);
            }
            offer.end();
        }
    }
}

/// The clipboard of the session, for the page.
pub(super) struct Pasteboard {
    pub connection: &'static Connection,
    pub state: Rc<RefCell<State>>,
}

impl Pasteboard {
    /// What another program has in the first of the forms `names` that it offers.
    fn ask(&self, names: &[&str]) -> Option<String> {
        let state = self.state.borrow();
        let offer = state.data.selection.as_ref()?;
        let pipe = offer.receive(offer.form(names)?).ok()?;
        self.connection.flush();
        let bytes = read_all(pipe);
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn own(&self) -> Option<Copied> {
        Some(self.state.borrow().data.own.as_ref()?.copied.clone())
    }

    fn put(&self, copied: Copied) {
        let state = &mut *self.state.borrow_mut();
        let serial = state.seat.as_ref().map_or(0, |seat| seat.last());
        state.data.copy(copied, serial);
        self.connection.flush();
    }
}

impl Clipboard for Pasteboard {
    fn read(&mut self) -> Option<String> {
        self.own().map_or_else(|| self.ask(&TEXTS), |copied| copied.text())
    }

    fn write(&mut self, text: &str) {
        self.put(Copied::Text(text.into()));
    }

    fn read_files(&mut self) -> Vec<PathBuf> {
        let theirs = || self.ask(&FILES).map_or(Vec::new(), |list| uris::files(&list));
        self.own().map_or_else(theirs, |copied| copied.files())
    }

    fn write_files(&mut self, files: &[PathBuf]) {
        self.put(Copied::Files(files.into()));
    }
}
