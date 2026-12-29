//! Memory that another program reads.

use std::ffi::{CStr, c_char, c_int, c_uint};
use std::fs::File;
use std::io;
use std::os::fd::FromRawFd;
use std::os::unix::fs::FileExt;

unsafe extern "C" {
    fn memfd_create(name: *const c_char, flags: c_uint) -> c_int;
}

/// Programs that this one starts do not have it.
const CLOSE_ON_EXEC: c_uint = 1;

/// A file with these bytes that is only in memory, and goes when nobody has it any more.
pub fn shared(bytes: &[u8]) -> io::Result<File> {
    const NAME: &CStr = c"organza";
    // SAFETY: the name ends with a zero. The answer is a file of this program, or no file.
    let file = unsafe {
        let file = memfd_create(NAME.as_ptr(), CLOSE_ON_EXEC);
        if file < 0 {
            return Err(io::Error::last_os_error());
        }
        File::from_raw_fd(file)
    };
    file.write_all_at(bytes, 0)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_memory_has_the_bytes_that_were_given() {
        let file = shared(b"some bytes").unwrap();
        let mut read = [0; 10];
        file.read_exact_at(&mut read, 0).unwrap();
        assert_eq!((&read, file.metadata().unwrap().len()), (b"some bytes", 10));
        assert_eq!(shared(&[]).unwrap().metadata().unwrap().len(), 0);
    }
}
