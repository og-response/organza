//! Systems without terminals for apps: the browser, iOS and Android.

use std::io;
use std::process::{Command, ExitStatus};

use super::Started;

pub enum Console {}
pub enum Child {}

pub fn start(_: Command, _: (usize, usize)) -> io::Result<Started> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "this system runs no programs in a terminal"))
}

impl Console {
    pub fn resize(&self, _: (usize, usize)) {
        match *self {}
    }

    pub fn is_in_front(&self) -> Option<bool> {
        match *self {}
    }

    pub fn takes_letters(&self) -> bool {
        match *self {}
    }

    pub fn hang_up(&self) -> bool {
        match *self {}
    }

    pub fn kill(&self) {
        match *self {}
    }
}

impl Child {
    pub fn wait(self, _: &Console) -> io::Result<ExitStatus> {
        match self {}
    }
}
