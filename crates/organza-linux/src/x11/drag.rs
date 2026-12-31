//! Files of the page that the user drags out of the window: the other side of XDND, the protocol of dragging.
//!
//! The press has the pointer for as long as the button is down, so this window hears of every move, wherever that is.
//! It looks for the window under the pointer, and tells it where the files are. Over the own window they are the page's
//! again. The only thing that is offered is a copy, and nothing is done to the files when they were taken.

use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::hash::FastMap;
use organza::{Cursor, Point};

use super::data::{message, send};
use super::pointer::Did;
use super::wire::{Request, i16_at, u32_at};
use super::{State, TRANSLATE, Wire, get_property, points};
use crate::copied::Copied;
use crate::window::{Event, Shape};

const SET_SELECTION_OWNER: u8 = 22;

/// The version of the protocol that is spoken, and the oldest one of others that is much the same.
const VERSION: u32 = 5;
const OLDEST: u32 = 3;

/// How long after the release a program may still say that it takes the files. Later, nobody expects it.
const PATIENCE: Duration = Duration::from_secs(5);

/// A window that files can be dropped on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Taker {
    window: u32,
    /// Where its messages go: to itself, or to another one that stands for it.
    to: u32,
    version: u32,
}

/// What is under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Under {
    Nothing,
    /// The own window, at this place of the page.
    Home(Point),
    Other(Taker),
}

/// The window of another program that the files are held over.
struct Over {
    taker: Taker,
    /// Whether it still has to answer to the last place, and whether there is a newer one.
    is_asked: bool,
    has_moved: bool,
    takes: bool,
}

/// Files that are dragged out of the window.
#[derive(Default)]
pub(super) struct Out {
    /// Every window that was asked whether it takes files. They are the same for as long as a drag lasts.
    known: FastMap<u32, Option<Taker>>,
    over: Option<Over>,
    /// Where they are over the own page.
    home: Option<Point>,
    /// Whether the pointer moved since the last look at what is under it.
    has_moved: bool,
}

/// Files that were let go over a window which had not answered yet.
pub(super) struct Thrown {
    taker: Taker,
    at: Instant,
}

/// Whether files can be dropped on `window`, as its properties say.
fn taker(wire: &mut Wire, window: u32, aware: u32, proxy: u32) -> io::Result<Option<Taker>> {
    let mut number = |of, name| -> io::Result<Option<u32>> {
        Ok(get_property(wire, of, name, false)?
            .filter(|(_, bytes)| bytes.len() >= 4)
            .map(|(_, bytes)| u32_at(&bytes, 0)))
    };
    // One that a program left behind when it crashed does not say so of itself.
    let to = match number(window, proxy)? {
        Some(other) if number(other, proxy)? == Some(other) => other,
        _ => window,
    };
    let version = number(to, aware)?.filter(|&version| version >= OLDEST);
    Ok(version.map(|version| Taker { window, to, version: version.min(VERSION) }))
}

impl State {
    /// The user drags `files` with the button that is down, from now on also outside of the window.
    pub(super) fn drag_out(&mut self, files: Vec<PathBuf>) {
        if self.events.contains(&Event::Button(false)) {
            // Too late: they were let go.
            return self.events.push_back(Event::DragEnded);
        }
        self.data.thrown = None;
        self.data.dragged = Some(Rc::new(Copied::Files(files.into())));
        let own = Request::new(SET_SELECTION_OWNER, 0).u32(self.window).u32(self.atoms.xdnd_selection).u32(self.time);
        self.wire.send(own);
        self.data.out = Some(Out { has_moved: true, ..Out::default() });
        self.show_shape(self.shape);
    }

    /// Whether files of the page are dragged now.
    pub(super) fn is_dragging_out(&self) -> bool {
        self.data.out.is_some()
    }

    /// The shape of the pointer outside of the window, while files are dragged there.
    pub(super) fn shape_outside(&self) -> Option<Shape> {
        let out = self.data.out.as_ref().filter(|out| out.home.is_none())?;
        let is_taken = out.over.as_ref().is_some_and(|over| over.takes);
        Some(Shape::Of(if is_taken { Cursor::Copy } else { Cursor::NotAllowed }))
    }

    /// Takes what the pointer did with the files.
    pub(super) fn point_files(&mut self, did: &[Did]) -> io::Result<()> {
        for did in did {
            match did {
                Did::Moved(..) => {
                    if let Some(out) = &mut self.data.out {
                        out.has_moved = true;
                    }
                }
                Did::Released => self.let_go_of_files()?,
                Did::Entered | Did::Left | Did::Pressed | Did::Other(_) | Did::Wheel(_) => {}
            }
        }
        Ok(())
    }

    /// Looks what is under the pointer if it moved, and tells that. Returns whether it did.
    pub(super) fn follow_files(&mut self) -> io::Result<bool> {
        let Some(out) = &mut self.data.out else { return Ok(false) };
        if !std::mem::take(&mut out.has_moved) {
            return Ok(false);
        }
        let was_home = out.home.is_some();
        let (home, taker) = match self.under_pointer()? {
            Under::Home(at) => (Some(at), None),
            Under::Other(taker) => (None, Some(taker)),
            Under::Nothing => (None, None),
        };
        if let Some(out) = &mut self.data.out {
            out.home = home;
        }
        self.hold_over(taker);
        match home {
            Some(at) => self.events.push_back(Event::FilesOver(at, Rc::default())),
            None if was_home => self.events.push_back(Event::FilesLeft),
            None => {}
        }
        self.show_shape(self.shape);
        Ok(true)
    }

    /// The window under the pointer that takes files, from the desktop down.
    fn under_pointer(&mut self) -> io::Result<Under> {
        let root = self.wire.setup.root;
        let (x, y) = self.pointer.as_ref().map_or(self.place, |pointer| pointer.place).root;
        let mut window = root;
        loop {
            let ask = Request::new(TRANSLATE, 0).u32(root).u32(window).i16(x as i16).i16(y as i16);
            let Some(answer) = self.wire.ask(ask)? else { return Ok(Under::Nothing) };
            if window == self.window {
                let place = (i16_at(&answer, 12).into(), i16_at(&answer, 14).into());
                return Ok(Under::Home(points(place, self.scale)));
            }
            if window != root
                && let Some(taker) = self.taker(window)?
            {
                return Ok(Under::Other(taker));
            }
            match u32_at(&answer, 8) {
                // Nothing is there but the desktop, or a window that takes nothing.
                0 if window == root => return Ok(self.taker(root)?.map_or(Under::Nothing, Under::Other)),
                0 => return Ok(Under::Nothing),
                child => window = child,
            }
        }
    }

    fn taker(&mut self, window: u32) -> io::Result<Option<Taker>> {
        if let Some(&known) = self.data.out.as_ref().and_then(|out| out.known.get(&window)) {
            return Ok(known);
        }
        let taker = taker(&mut self.wire, window, self.atoms.xdnd_aware, self.atoms.xdnd_proxy)?;
        if let Some(out) = &mut self.data.out {
            out.known.insert(window, taker);
        }
        Ok(taker)
    }

    /// Tells `taker` that the files are over it, and the one before that they are not.
    fn hold_over(&mut self, taker: Option<Taker>) {
        let Some(out) = &mut self.data.out else { return };
        if out.over.as_ref().map(|over| over.taker) != taker {
            let left = out.over.take();
            out.over = taker.map(|taker| Over { taker, is_asked: false, has_moved: false, takes: false });
            if let Some(left) = left {
                self.tell(left.taker, self.atoms.xdnd_leave, [0; 4]);
            }
            if let Some(taker) = taker {
                let kinds = [taker.version << 24, self.atoms.uri_list, 0, 0];
                self.tell(taker, self.atoms.xdnd_enter, kinds);
            }
        }
        self.tell_place();
    }

    /// Tells the window under the pointer where that is, once it has answered to the last place.
    fn tell_place(&mut self) {
        let place = self.pointer.as_ref().map_or(self.place, |pointer| pointer.place);
        let Some(over) = self.data.out.as_mut().and_then(|out| out.over.as_mut()) else { return };
        over.has_moved = over.is_asked;
        if std::mem::replace(&mut over.is_asked, true) {
            return;
        }
        let taker = over.taker;
        let at = (place.root.0 as u32 & 0xffff) << 16 | place.root.1 as u32 & 0xffff;
        self.tell(taker, self.atoms.xdnd_position, [0, at, place.time, self.atoms.xdnd_copy]);
    }

    /// Sends a message of the protocol, which begins with the own window.
    fn tell(&mut self, taker: Taker, kind: u32, [a, b, c, d]: [u32; 4]) {
        send(&mut self.wire, taker.to, 0, &message(taker.window, kind, [self.window, a, b, c, d]));
    }

    /// The window under the pointer says whether it takes the files there.
    pub(super) fn hear_status(&mut self, [window, answer, ..]: [u32; 5]) {
        let takes = answer & 1 != 0;
        if let Some(thrown) = self.data.thrown.take_if(|thrown| thrown.taker.window == window) {
            return self.throw(thrown.taker, takes && thrown.at.elapsed() < PATIENCE);
        }
        let over = self.data.out.as_mut().and_then(|out| out.over.as_mut());
        let Some(over) = over.filter(|over| over.taker.window == window) else { return };
        over.is_asked = false;
        let has_moved = over.has_moved;
        if std::mem::replace(&mut over.takes, takes) != takes {
            self.show_shape(self.shape);
        }
        if has_moved {
            self.tell_place();
        }
    }

    /// Gives the files to a window that `takes` them, or tells it that they are gone.
    fn throw(&mut self, taker: Taker, takes: bool) {
        if takes {
            self.tell(taker, self.atoms.xdnd_drop, [0, self.time, 0, 0]);
        } else {
            self.tell(taker, self.atoms.xdnd_leave, [0; 4]);
        }
    }

    fn let_go_of_files(&mut self) -> io::Result<()> {
        // What is under the pointer may be new since the last look.
        self.follow_files()?;
        let Some(out) = self.data.out.take() else { return Ok(()) };
        self.events.extend(out.home.map(|at| Event::FilesDropped(at, Vec::new())));
        match out.over {
            Some(Over { taker, is_asked: true, .. }) => {
                self.data.thrown = Some(Thrown { taker, at: Instant::now() });
            }
            Some(Over { taker, takes, .. }) => self.throw(taker, takes),
            None => {}
        }
        self.end_drag_out();
        Ok(())
    }

    /// The user pressed Escape: nobody gets the files.
    pub(super) fn cancel_drag_out(&mut self) {
        let Some(out) = self.data.out.take() else { return };
        if let Some(over) = out.over {
            self.throw(over.taker, false);
        }
        self.end_drag_out();
    }

    fn end_drag_out(&mut self) {
        self.show_shape(self.shape);
        self.events.push_back(Event::DragEnded);
    }
}
