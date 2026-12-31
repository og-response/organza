//! Terminals of Windows, which are there since the version 1809 of Windows 10.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString, c_void};
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::ptr::{null, null_mut};
use std::sync::{Mutex, MutexGuard};

use super::Started;

/// `STARTUPINFOEXW`.
#[repr(C)]
struct StartupInfo {
    size: u32,
    reserved: *mut u16,
    desktop: *mut u16,
    title: *mut u16,
    /// The place, the size and the colours of a window, which a program in a terminal has not.
    window: [u32; 7],
    flags: u32,
    show: u16,
    reserved_size: u16,
    reserved_bytes: *mut u8,
    files: [*mut c_void; 3],
    attributes: *mut c_void,
}

/// `PROCESS_INFORMATION`.
#[repr(C)]
struct ProcessInfo {
    process: *mut c_void,
    thread: *mut c_void,
    process_id: u32,
    thread_id: u32,
}

/// `COORD`: columns and rows.
#[repr(C)]
#[derive(Clone, Copy)]
struct Size {
    columns: i16,
    rows: i16,
}

impl Size {
    fn of((columns, rows): (usize, usize)) -> Size {
        let short = |n: usize| n.min(i16::MAX as usize) as i16;
        Size { columns: short(columns), rows: short(rows) }
    }
}

/// `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE`.
const CONSOLE: usize = 0x0002_0016;
/// `STARTF_USESTDHANDLES`: with none given, the program has those of its terminal, and not those of the app.
const OWN_FILES: u32 = 0x100;
/// `EXTENDED_STARTUPINFO_PRESENT` and `CREATE_UNICODE_ENVIRONMENT`.
const HOW: u32 = 0x0008_0000 | 0x0400;
const FOREVER: u32 = u32::MAX;

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreatePseudoConsole(size: Size, input: *mut c_void, output: *mut c_void, how: u32, console: *mut isize) -> i32;
    fn ResizePseudoConsole(console: isize, size: Size) -> i32;
    fn ClosePseudoConsole(console: isize);
    fn InitializeProcThreadAttributeList(list: *mut c_void, count: u32, how: u32, size: *mut usize) -> i32;
    fn UpdateProcThreadAttribute(
        list: *mut c_void,
        how: u32,
        what: usize,
        value: isize,
        size: usize,
        before: *mut c_void,
        returned: *mut usize,
    ) -> i32;
    fn DeleteProcThreadAttributeList(list: *mut c_void);
    fn CreateProcessW(
        program: *const u16,
        line: *mut u16,
        process_rights: *const c_void,
        thread_rights: *const c_void,
        inherit: i32,
        how: u32,
        variables: *const c_void,
        folder: *const u16,
        start: *const StartupInfo,
        started: *mut ProcessInfo,
    ) -> i32;
    fn WaitForSingleObject(what: *mut c_void, milliseconds: u32) -> u32;
    fn GetExitCodeProcess(process: *mut c_void, code: *mut u32) -> i32;
    fn TerminateProcess(process: *mut c_void, code: u32) -> i32;
}

/// The terminal of a program.
pub struct Console {
    /// None once it is closed.
    console: Mutex<Option<isize>>,
    process: OwnedHandle,
}

pub struct Child(OwnedHandle);

/// A terminal that is closed when the start goes wrong.
struct Opened(isize);

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: the terminal is open, and nobody else has it.
        unsafe { ClosePseudoConsole(self.0) };
    }
}

/// The list with the terminal in it that the new process is started with.
struct Attributes(Vec<usize>);

impl Attributes {
    fn new(console: isize) -> io::Result<Attributes> {
        let mut size = 0;
        // SAFETY: without a list the call only writes how large it is.
        unsafe { InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size) };
        let mut list = vec![0usize; size.div_ceil(size_of::<usize>())];
        // SAFETY: the list has the size that the system asked for.
        if unsafe { InitializeProcThreadAttributeList(list.as_mut_ptr().cast(), 1, 0, &mut size) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut list = Attributes(list);
        // SAFETY: the list is made, and has room for one attribute. This one is the handle itself, not a pointer to it.
        let set = unsafe {
            let size = size_of::<isize>();
            UpdateProcThreadAttribute(list.0.as_mut_ptr().cast(), 0, CONSOLE, console, size, null_mut(), null_mut())
        };
        if set == 0 { Err(io::Error::last_os_error()) } else { Ok(list) }
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: the list was made.
        unsafe { DeleteProcThreadAttributeList(self.0.as_mut_ptr().cast()) };
    }
}

pub fn start(command: Command, size: (usize, usize)) -> io::Result<Started> {
    let variables = variables(&command);
    let program = find(&command, &variables)?;
    let mut line = line(&command)?;
    let (their_input, input) = io::pipe()?;
    let (output, their_output) = io::pipe()?;
    let mut console = 0;
    // SAFETY: both files are open, and the call writes the handle. The terminal has copies of them from then on.
    let said = unsafe {
        CreatePseudoConsole(Size::of(size), their_input.as_raw_handle(), their_output.as_raw_handle(), 0, &mut console)
    };
    if said < 0 {
        return Err(io::Error::from_raw_os_error(said));
    }
    let opened = Opened(console);
    let mut attributes = Attributes::new(console)?;
    let start = StartupInfo {
        size: size_of::<StartupInfo>() as u32,
        reserved: null_mut(),
        desktop: null_mut(),
        title: null_mut(),
        window: [0; 7],
        flags: OWN_FILES,
        show: 0,
        reserved_size: 0,
        reserved_bytes: null_mut(),
        files: [null_mut(); 3],
        attributes: attributes.0.as_mut_ptr().cast(),
    };
    let mut started = ProcessInfo { process: null_mut(), thread: null_mut(), process_id: 0, thread_id: 0 };
    let program = wide(program.as_os_str())?;
    let folder = command.get_current_dir().map(|folder| wide(folder.as_os_str())).transpose()?;
    let block = block(&variables)?;
    // SAFETY: the texts end with a zero and the variables with two, the line can be written to, and all of it lives
    // until the call returns.
    let made = unsafe {
        CreateProcessW(
            program.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            HOW,
            block.as_ptr().cast(),
            folder.as_ref().map_or(null(), |folder| folder.as_ptr()),
            &start,
            &mut started,
        )
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call gave these two handles, and nothing else has them.
    let process = unsafe {
        drop(OwnedHandle::from_raw_handle(started.thread));
        OwnedHandle::from_raw_handle(started.process)
    };
    let child = Child(process.try_clone()?);
    std::mem::forget(opened);
    let console = Console { console: Mutex::new(Some(console)), process };
    let (output, input) = (File::from(OwnedHandle::from(output)), File::from(OwnedHandle::from(input)));
    Ok(Started { output, input, console, child })
}

impl Console {
    fn console(&self) -> MutexGuard<'_, Option<isize>> {
        self.console.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn resize(&self, size: (usize, usize)) {
        if let Some(console) = *self.console() {
            // SAFETY: the terminal is open for as long as the lock is held.
            unsafe { ResizePseudoConsole(console, Size::of(size)) };
        }
    }

    /// Windows does not tell which program reads.
    pub fn is_in_front(&self) -> Option<bool> {
        None
    }

    pub fn takes_letters(&self) -> bool {
        false
    }

    /// Closes the terminal, which the program hears of. Returns whether it still ran.
    pub fn hang_up(&self) -> bool {
        let console = self.console().take();
        if let Some(console) = console {
            // SAFETY: the terminal is open, and nobody else has it any more. The call waits until the last output is
            // read, which another thread does.
            unsafe { ClosePseudoConsole(console) };
        }
        // SAFETY: the handle is open. No time to wait means a look.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) != 0 }
    }

    pub fn kill(&self) {
        // SAFETY: the handle is open. For a process that has ended the call does nothing.
        unsafe { TerminateProcess(self.process.as_raw_handle(), 1) };
    }
}

impl Child {
    /// Waits for the end of the program.
    pub fn wait(self, console: &Console) -> io::Result<ExitStatus> {
        let mut code = 0;
        // SAFETY: the handle is open, and the call writes the number.
        let told = unsafe {
            WaitForSingleObject(self.0.as_raw_handle(), FOREVER);
            GetExitCodeProcess(self.0.as_raw_handle(), &mut code)
        };
        let error = io::Error::last_os_error();
        // The output ends when the terminal is closed, and not with the program.
        console.hang_up();
        if told == 0 { Err(error) } else { Ok(ExitStatus::from_raw(code)) }
    }
}

/// The variables of the program by their names in large letters: Windows does not tell those from small ones.
type Variables = BTreeMap<OsString, (OsString, OsString)>;

/// The variables of the app with the changes that the command makes.
fn variables(command: &Command) -> Variables {
    let mut all: Variables = std::env::vars_os().map(|(k, v)| (k.to_ascii_uppercase(), (k, v))).collect();
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => all.insert(name.to_ascii_uppercase(), (name.into(), value.into())),
            None => all.remove(&name.to_ascii_uppercase()),
        };
    }
    all
}

fn block(variables: &Variables) -> io::Result<Vec<u16>> {
    let mut block = Vec::new();
    for (name, value) in variables.values() {
        if name.encode_wide().chain(value.encode_wide()).any(|c| c == 0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        block.extend(name.encode_wide().chain([u16::from(b'=')]).chain(value.encode_wide()).chain([0]));
    }
    // An empty block has two zeros as well.
    block.extend([0, 0]);
    Ok(block)
}

/// The file of the program: the path that is given, or the first one of its name in the folders of `PATH`. The system
/// would look in the folder of the app and the current one first, where anyone may have put a file.
fn find(command: &Command, variables: &Variables) -> io::Result<PathBuf> {
    let program = Path::new(command.get_program());
    let named = |path: PathBuf| {
        let with = if path.extension().is_none() { path.with_extension("exe") } else { path };
        with.is_file().then_some(with)
    };
    let found = if program.components().count() > 1 {
        named(program.into())
    } else {
        let folders = variables.get(OsStr::new("PATH")).map(|(_, value)| value.as_os_str()).unwrap_or_default();
        std::env::split_paths(folders).filter(|folder| folder.is_absolute()).find_map(|f| named(f.join(program)))
    };
    let found = found.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "program not found"))?;
    let ending = found.extension().unwrap_or_default().to_ascii_lowercase();
    if ending == "bat" || ending == "cmd" {
        // cmd.exe reads the line of a script by rules of its own, which no quotes are safe from.
        let why = "a script is run by its shell: cmd.exe /c, with the script as an argument";
        return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
    }
    Ok(found)
}

/// The program and its arguments as one line, which the program takes apart again.
fn line(command: &Command) -> io::Result<Vec<u16>> {
    let mut line = Vec::new();
    for part in std::iter::once(command.get_program()).chain(command.get_args()) {
        if !line.is_empty() {
            line.push(u16::from(b' '));
        }
        quote(&wide(part)?, &mut line);
    }
    line.push(0);
    Ok(line)
}

/// Writes one argument, which ends with a zero, with quotes around it when it needs them.
fn quote(part: &[u16], line: &mut Vec<u16>) {
    let part = &part[..part.len() - 1];
    let is = |c: u16, byte: u8| c == u16::from(byte);
    if !part.is_empty() && !part.iter().any(|&c| is(c, b' ') || is(c, b'\t') || is(c, b'"')) {
        return line.extend_from_slice(part);
    }
    line.push(u16::from(b'"'));
    let mut slashes = 0;
    for &c in part {
        if is(c, b'"') {
            // The backslashes before a quote are doubled, and one more makes it a letter.
            line.extend(std::iter::repeat_n(u16::from(b'\\'), slashes + 1));
        }
        slashes = if is(c, b'\\') { slashes + 1 } else { 0 };
        line.push(c);
    }
    line.extend(std::iter::repeat_n(u16::from(b'\\'), slashes));
    line.push(u16::from(b'"'));
}

/// `text` with a zero at its end.
fn wide(text: &OsStr) -> io::Result<Vec<u16>> {
    let mut wide: Vec<u16> = text.encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    wide.push(0);
    Ok(wide)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_quoted_as_programs_read_them() {
        let mut command = Command::new("a b.exe");
        command.args(["plain", "", "two words", "a\"b", "c:\\x y\\", "\\\"", "c:\\x\\"]);
        let line = line(&command).unwrap();
        let line = String::from_utf16(&line[..line.len() - 1]).unwrap();
        assert_eq!(line, r#""a b.exe" plain "" "two words" "a\"b" "c:\x y\\" "\\\"" c:\x\"#);
    }

    #[test]
    fn a_script_is_not_run_by_itself() {
        let script = std::env::temp_dir().join("organza-terminal-test.cmd");
        std::fs::write(&script, "echo a").unwrap();
        let error = start(Command::new(&script), (10, 10)).err().expect("an error");
        std::fs::remove_file(&script).unwrap();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }
}
