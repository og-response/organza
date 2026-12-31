//! A program that runs in a terminal. The system gives a pair of files for it: the program takes the one for a terminal,
//! and what it writes comes out of the other. Three threads wait for the output, for room for the input, and for the end.

use std::fs::File;
use std::io::{self, Read, Write};
use std::process::{Command, ExitStatus};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

#[cfg_attr(any(target_os = "macos", target_os = "linux"), path = "unix.rs")]
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(any(target_os = "macos", target_os = "linux", windows)), path = "none.rs")]
mod sys;

/// How long a program has to end by itself when its terminal is gone.
const PATIENCE: Duration = Duration::from_secs(2);
/// How long the output of a program that ended is waited for. One that it started may hold the terminal for longer.
const REST: Duration = Duration::from_millis(300);
/// Has PowerShell say when it waits for a command, which Windows does not tell. The prompt of the user stays.
const MARKS: &str = "$OrganzaPrompt = $function:prompt; function prompt { \
                     (-join (& $OrganzaPrompt)) + [char]27 + ']133;B;organza' + [char]7 }";
/// The threads do little, and need no large stack.
const STACK: usize = 256 * 1024;

/// A program in a terminal. When it is dropped, the program is told that its terminal is gone, and ends.
pub(crate) struct Process {
    input: Sender<Vec<u8>>,
    console: Arc<sys::Console>,
}

/// What [`sys::start`] gives: the output of the program, its input, its terminal, and the program.
struct Started {
    output: File,
    input: File,
    console: sys::Console,
    child: sys::Child,
}

impl Process {
    /// Starts `command` in a terminal of `size` columns and rows. `heard` gets its output on another thread, and
    /// returns what the terminal answers. `ended` hears of the end, after all output.
    pub fn start(
        mut command: Command,
        size: (usize, usize),
        mut heard: impl FnMut(&[u8]) -> Vec<u8> + Send + 'static,
        ended: impl FnOnce(io::Result<ExitStatus>) + Send + 'static,
    ) -> io::Result<Process> {
        describe(&mut command);
        let Started { mut output, input: mut to, console, child } = sys::start(command, size)?;
        let (input, typed): (_, Receiver<Vec<u8>>) = channel();
        // Dropped on an error below, it ends the program.
        let process = Process { input: input.clone(), console: Arc::new(console) };
        let (done, read_all) = channel::<()>();
        spawn("terminal-output", move || {
            let _done = done;
            let mut bytes = vec![0; 64 * 1024];
            loop {
                match output.read(&mut bytes) {
                    // The program has ended, or closed its terminal: Linux says so with an error.
                    Ok(0) => break,
                    Ok(n) => {
                        let answers = heard(&bytes[..n]);
                        if !answers.is_empty() {
                            let _ = input.send(answers);
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        })?;
        spawn("terminal-input", move || {
            // A program that does not read stops this thread, and not the page.
            while let Ok(bytes) = typed.recv() {
                if to.write_all(&bytes).is_err() {
                    break;
                }
            }
        })?;
        let console = process.console.clone();
        spawn("terminal-end", move || {
            let status = child.wait(&console);
            // It hears of the end of the other thread, which sends nothing.
            let _ = read_all.recv_timeout(REST);
            ended(status);
        })?;
        Ok(process)
    }

    /// Types `bytes` for the program.
    pub fn write(&self, bytes: Vec<u8>) {
        // After its end nobody reads.
        let _ = self.input.send(bytes);
    }

    /// Whether the terminal belongs to the program itself, and not to one that it started. None where the system does
    /// not tell.
    pub fn is_in_front(&self) -> Option<bool> {
        self.console.is_in_front()
    }

    /// Whether the letters go to a program one by one, as to a shell in which a command is typed.
    pub fn takes_letters(&self) -> bool {
        self.console.takes_letters()
    }

    /// Tells the program that its terminal has another size, in columns and rows.
    pub fn resize(&self, size: (usize, usize)) {
        self.console.resize(size);
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let console = self.console.clone();
        // On another thread, since Windows waits for the last output here.
        let _ = spawn("terminal-close", move || {
            if console.hang_up() {
                thread::sleep(PATIENCE);
                console.kill();
            }
        });
    }
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new().name(name.into()).stack_size(STACK).spawn(f).map(|_| ())
}

/// The shell of the user, as a terminal of the system starts it: in the folder of the user, and on macOS as the first
/// one of a login, which sets the variables that apps do not have there. Give it to
/// [`Terminal::run`](crate::Terminal::run).
pub fn shell() -> Command {
    let mut command = if cfg!(windows) {
        let mut shell = Command::new("powershell.exe");
        shell.args(["-NoLogo", "-NoExit", "-Command", MARKS]);
        shell
    } else {
        let other = if cfg!(target_os = "macos") { "/bin/zsh" } else { "/bin/sh" };
        let path = std::env::var_os("SHELL").filter(|path| !path.is_empty()).unwrap_or_else(|| other.into());
        login(path)
    };
    if let Some(home) = std::env::home_dir().filter(|home| home.is_dir()) {
        command.current_dir(home);
    }
    command
}

/// The shell at `path`, which on macOS knows by its name that it is the first one of a login.
fn login(path: std::ffi::OsString) -> Command {
    #[cfg_attr(not(target_os = "macos"), expect(unused_mut, reason = "only macOS changes the name"))]
    let mut shell = Command::new(&path);
    #[cfg(target_os = "macos")]
    if let Some(name) = std::path::Path::new(&path).file_name() {
        use std::os::unix::process::CommandExt;

        let mut first = std::ffi::OsString::from("-");
        first.push(name);
        shell.arg0(first);
    }
    shell
}

/// Tells the program what the terminal can do, unless the command says so itself.
fn describe(command: &mut Command) {
    let is_set = |command: &Command, name: &str| command.get_envs().any(|(known, _)| known == name);
    let version = env!("CARGO_PKG_VERSION");
    let known = [
        ("TERM", "xterm-256color"),
        ("COLORTERM", "truecolor"),
        ("TERM_PROGRAM", "organza"),
        ("TERM_PROGRAM_VERSION", version),
    ];
    for (name, value) in known {
        if !is_set(command, name) {
            command.env(name, value);
        }
    }
    // An app that is not started from a terminal has no language, and programs would then write no letters past ASCII.
    let speaks = |name: &str| is_set(command, name) || std::env::var_os(name).is_some_and(|value| !value.is_empty());
    if cfg!(unix) && !["LC_ALL", "LC_CTYPE", "LANG"].into_iter().any(speaks) {
        command.env("LC_CTYPE", if cfg!(target_os = "macos") { "UTF-8" } else { "C.UTF-8" });
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux", windows)))]
#[path = "tests.rs"]
mod tests;
