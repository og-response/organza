//! Terminals of macOS and Linux.

use std::ffi::{c_char, c_int, c_ulong, c_void};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitStatus};
use std::sync::{Mutex, MutexGuard};

use super::Started;

/// The size of a terminal, as the system has it.
#[repr(C)]
struct Size {
    rows: u16,
    columns: u16,
    /// In pixels, which few programs read.
    width: u16,
    height: u16,
}

impl Size {
    fn of((columns, rows): (usize, usize)) -> Size {
        let short = |n: usize| n.min(usize::from(u16::MAX)) as u16;
        Size { rows: short(rows), columns: short(columns), width: 0, height: 0 }
    }
}

/// The numbers of the system for what `ioctl`, `waitid` and `kill` are asked.
#[cfg(target_vendor = "apple")]
mod numbers {
    pub const SET_SIZE: u64 = 0x8008_7467;
    pub const TAKE_TERMINAL: u64 = 0x2000_7461;
    pub const CLOSE_IN_CHILDREN: u64 = 0x2000_6601;
    pub const LEAVE_IT: i32 = 0x20;
    pub const CONTINUE: i32 = 19;
    pub const WHOLE_LINES: u64 = 0x100;
}
#[cfg(not(target_vendor = "apple"))]
mod numbers {
    pub const SET_SIZE: u64 = 0x5414;
    pub const TAKE_TERMINAL: u64 = 0x540E;
    pub const CLOSE_IN_CHILDREN: u64 = 0x5451;
    pub const LEAVE_IT: i32 = 0x0100_0000;
    pub const CONTINUE: i32 = 18;
    pub const WHOLE_LINES: u32 = 0x2;
}
/// What the system does with a signal by itself.
const DEFAULT: usize = 0;
const HANG_UP: i32 = 1;
const KILL: i32 = 9;
/// `waitid` waits for one process, and for its end.
const ONE: c_int = 1;
const ENDED: c_int = 4;
/// More bytes than the struct of `tcgetattr` has: 72 on macOS and 60 on Linux.
const LOOK: usize = 256;
/// One of the four sets of flags that it starts with: for the input, the output, the line and the letters.
#[cfg(target_vendor = "apple")]
type Flags = u64;
#[cfg(not(target_vendor = "apple"))]
type Flags = u32;
/// The line editor of the system deletes whole letters of UTF-8.
const UTF8: u8 = 0x40;

#[cfg_attr(target_os = "linux", link(name = "util"))]
unsafe extern "C" {
    fn openpty(
        ours: *mut c_int,
        theirs: *mut c_int,
        name: *mut c_char,
        look: *const c_void,
        size: *const Size,
    ) -> c_int;
    fn ioctl(file: c_int, what: c_ulong, ...) -> c_int;
    fn tcgetattr(file: c_int, look: *mut c_void) -> c_int;
    fn tcsetattr(file: c_int, when: c_int, look: *const c_void) -> c_int;
    fn tcgetpgrp(file: c_int) -> c_int;
    fn setsid() -> c_int;
    fn signal(signal: c_int, what: usize) -> usize;
    fn kill(process: c_int, signal: c_int) -> c_int;
    fn waitid(kind: c_int, process: u32, told: *mut c_void, how: c_int) -> c_int;
}

/// Whether a program gets what is typed only with the end of a line.
fn is_whole_lines(look: &[u8; LOOK]) -> bool {
    let start = 3 * size_of::<Flags>();
    let mut flags = [0; size_of::<Flags>()];
    flags.copy_from_slice(&look[start..start + size_of::<Flags>()]);
    Flags::from_ne_bytes(flags) & numbers::WHOLE_LINES != 0
}

/// The end of a terminal that belongs to the app.
pub struct Console {
    ours: OwnedFd,
    /// The program, until it has ended. After that its number can be that of another one.
    process: Mutex<Option<c_int>>,
}

pub struct Child(std::process::Child);

pub fn start(mut command: Command, size: (usize, usize)) -> io::Result<Started> {
    let (ours, theirs) = open(size)?;
    command.stdin(theirs.try_clone()?).stdout(theirs.try_clone()?).stderr(theirs);
    // SAFETY: the closure runs in the new process before the program does. It calls three functions that may be called
    // there, and takes no memory and no lock.
    unsafe {
        command.pre_exec(|| {
            // A program ignores the signals that its app ignores, and an app that a script started in the background
            // ignores Control-C. The two that cannot be set give an error, which changes nothing.
            for number in 1..32 {
                signal(number, DEFAULT);
            }
            // A session of its own, whose terminal is the one that the program reads from. So Control-C reaches it.
            if setsid() < 0 || ioctl(0, numbers::TAKE_TERMINAL as c_ulong, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = command.spawn()?;
    // The program alone has the other end now, so its end can be seen.
    drop(command);
    let process = Mutex::new(Some(child.id() as c_int));
    let (output, input) = (File::from(ours.try_clone()?), File::from(ours.try_clone()?));
    Ok(Started { output, input, console: Console { ours, process }, child: Child(child) })
}

/// The two ends of a new terminal: that of the app, and that of the program.
fn open(size: (usize, usize)) -> io::Result<(OwnedFd, OwnedFd)> {
    let (mut ours, mut theirs): (RawFd, RawFd) = (-1, -1);
    // SAFETY: the call writes two numbers, and reads the size. Null for the others is allowed.
    if unsafe { openpty(&mut ours, &mut theirs, std::ptr::null_mut(), std::ptr::null(), &Size::of(size)) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call gave these two files, and nothing else has them.
    let (ours, theirs) = unsafe { (OwnedFd::from_raw_fd(ours), OwnedFd::from_raw_fd(theirs)) };
    for file in [&ours, &theirs] {
        // SAFETY: the file is open, and this takes no other argument.
        unsafe { ioctl(file.as_raw_fd(), numbers::CLOSE_IN_CHILDREN as c_ulong) };
    }
    // It starts with the flags of the input.
    let mut look = [0u8; LOOK];
    // SAFETY: there is room for the struct of either system, and the file is open.
    unsafe {
        if tcgetattr(theirs.as_raw_fd(), look.as_mut_ptr().cast()) == 0 {
            let second = if cfg!(target_endian = "little") { 1 } else { size_of::<usize>() - 2 };
            look[second] |= UTF8;
            tcsetattr(theirs.as_raw_fd(), 0, look.as_ptr().cast());
        }
    }
    Ok((ours, theirs))
}

impl Console {
    fn process(&self) -> MutexGuard<'_, Option<c_int>> {
        self.process.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn resize(&self, size: (usize, usize)) {
        let size = Size::of(size);
        // SAFETY: the file is open, and the call reads the size.
        unsafe { ioctl(self.ours.as_raw_fd(), numbers::SET_SIZE as c_ulong, &size) };
    }

    pub fn is_in_front(&self) -> Option<bool> {
        let process = self.process();
        // SAFETY: the file is open.
        Some(process.is_some_and(|process| unsafe { tcgetpgrp(self.ours.as_raw_fd()) } == process))
    }

    pub fn takes_letters(&self) -> bool {
        let mut look = [0u8; LOOK];
        // SAFETY: there is room for the struct of either system, and the file is open.
        let read = unsafe { tcgetattr(self.ours.as_raw_fd(), look.as_mut_ptr().cast()) } == 0;
        read && !is_whole_lines(&look)
    }

    /// Tells the program that its terminal is gone. Returns whether it still ran.
    pub fn hang_up(&self) -> bool {
        // One that is stopped has to go on to hear of it.
        self.signal(HANG_UP) && self.signal(numbers::CONTINUE)
    }

    pub fn kill(&self) {
        self.signal(KILL);
    }

    fn signal(&self, signal: c_int) -> bool {
        let process = self.process();
        // SAFETY: the number is that of the program: it is taken away under the lock before the system can give it to
        // another one.
        process.is_some_and(|process| unsafe { kill(process, signal) } == 0)
    }
}

impl Child {
    /// Waits for the end of the program.
    pub fn wait(mut self, console: &Console) -> io::Result<ExitStatus> {
        // The system fills a struct of at most 128 bytes, which is not read.
        let mut told = [0u64; 32];
        // The process stays, so that its number is not given to another one before the console forgets it.
        // SAFETY: there is room for the struct, and the child is not waited for by anyone else.
        while unsafe { waitid(ONE, self.0.id(), told.as_mut_ptr().cast(), ENDED | numbers::LEAVE_IT) } < 0 {
            if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                break;
            }
        }
        console.process().take();
        self.0.wait()
    }
}
