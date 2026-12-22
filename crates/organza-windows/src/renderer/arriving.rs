//! A value that another thread makes while this one goes on.
//!
//! The system loads the driver of the GPU when the device is made, which is most of what an app
//! waits for when it starts. The window, the fonts and the page need no device, so
//! they are made in that time.

use std::io;
use std::thread::{self, JoinHandle};

/// A `T`, or the thread that makes it.
pub struct Arriving<T> {
    here: Option<T>,
    maker: Option<JoinHandle<io::Result<Moved<T>>>>,
}

/// What one thread made and another takes.
struct Moved<T>(T);

// SAFETY: see `Arriving::by`, the only one that sends it.
unsafe impl<T> Send for Moved<T> {}

impl<T: 'static> Arriving<T> {
    /// One that is here.
    pub fn here(value: T) -> Arriving<T> {
        Arriving { here: Some(value), maker: None }
    }

    /// One that `make` makes on a thread of its own.
    ///
    /// # Safety
    ///
    /// What `make` returns may be used on another thread once the one that made it has ended.
    pub unsafe fn by(make: impl FnOnce() -> io::Result<T> + Send + 'static) -> io::Result<Arriving<T>> {
        let maker = thread::Builder::new().spawn(|| make().map(Moved))?;
        Ok(Arriving { here: None, maker: Some(maker) })
    }

    /// The value, for which the first call waits.
    pub fn get(&mut self) -> io::Result<&mut T> {
        if let Some(maker) = self.maker.take() {
            let made = maker.join().unwrap_or_else(|_| Err(io::Error::other("the thread that made it panicked")));
            self.here = Some(made?.0);
        }
        self.now().ok_or_else(|| io::Error::other("it could not be made"))
    }

    /// The value, when it was waited for.
    pub fn now(&mut self) -> Option<&mut T> {
        self.here.as_mut()
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_value_is_waited_for_once_and_then_stays() {
        let (go, wait) = mpsc::channel();
        // SAFETY: the pointer has no other owner on the thread that made it.
        let mut value = unsafe { Arriving::by(move || Ok(Rc::new(wait.recv().unwrap()))) }.unwrap();
        assert!(value.now().is_none(), "it is not made yet");
        go.send(7).unwrap();
        assert_eq!(**value.get().unwrap(), 7);
        assert_eq!(value.now().map(|v| **v), Some(7));
        assert_eq!(**value.get().unwrap(), 7);
    }

    #[test]
    fn a_value_that_could_not_be_made_is_an_error_each_time() {
        // SAFETY: a number.
        let mut value = unsafe { Arriving::<u32>::by(|| Err(io::Error::other("no device"))) }.unwrap();
        assert_eq!(value.get().unwrap_err().to_string(), "no device");
        assert!(value.get().is_err());
        assert!(value.now().is_none());
    }
}
