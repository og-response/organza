use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::*;
use crate::screen::Model;

/// The screen of a program that runs, and its end.
struct Run {
    process: Process,
    screen: Arc<Mutex<Model>>,
    ended: Receiver<io::Result<ExitStatus>>,
}

/// A command for the shell that every system has.
fn shell(script: &str) -> Command {
    let (program, flag) = if cfg!(windows) { ("cmd.exe", "/c") } else { ("/bin/sh", "-c") };
    let mut command = Command::new(program);
    command.args([flag, script]);
    command
}

fn run(command: Command) -> Run {
    let screen = Arc::new(Mutex::new(Model::new(10, 40, 1000)));
    let (sender, ended) = channel();
    let write = screen.clone();
    let heard = move |bytes: &[u8]| {
        let mut terminal = write.lock().unwrap();
        terminal.write(bytes);
        std::mem::take(&mut terminal.screen.answers)
    };
    let process = Process::start(command, (40, 10), heard, move |end| sender.send(end).unwrap()).expect("it starts");
    Run { process, screen, ended }
}

impl Run {
    fn text(&self) -> String {
        let terminal = self.screen.lock().unwrap();
        terminal.screen.numbers().map(|n| format!("{}\n", terminal.screen.line(n).text.trim_end())).collect()
    }

    fn end(&self) -> ExitStatus {
        self.ended.recv_timeout(Duration::from_secs(20)).expect("it ends").expect("it is told how")
    }

    /// Waits until the screen shows `text`.
    fn shows(&self, text: &str) {
        let start = Instant::now();
        while !self.text().contains(text) {
            assert!(start.elapsed() < Duration::from_secs(20), "no {text:?} in {:?}", self.text());
            thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn the_output_of_a_program_is_on_the_screen_and_its_end_is_told() {
    let run = run(shell("echo one two&& exit 3"));
    assert_eq!(run.end().code(), Some(3));
    assert!(run.text().starts_with("one two\n"), "{:?}", run.text());
}

#[test]
fn a_program_that_is_not_there_is_an_error() {
    let none = Command::new("organza-has-no-such-program");
    let error = Process::start(none, (40, 10), |_| Vec::new(), |_| ()).err().expect("an error");
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}

#[test]
fn the_folder_and_the_variables_of_the_command_are_those_of_the_program() {
    let folder = std::env::temp_dir().join("organza-terminal-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let print = if cfg!(windows) { "echo %ORGANZA_TEST%& cd" } else { "echo $ORGANZA_TEST; pwd -P" };
    let mut command = shell(print);
    command.env("ORGANZA_TEST", "a b").current_dir(&folder);
    let run = run(command);
    run.end();
    let _ = std::fs::remove_dir(&folder);
    let text = run.text().replace('\n', "");
    assert!(text.starts_with("a b") && text.contains("organza-terminal-folder"), "{text:?}");
}

#[cfg(windows)]
mod windows {
    use super::*;

    #[test]
    fn it_takes_what_is_typed_and_its_new_size() {
        let mut command = Command::new("cmd.exe");
        command.args(["/v:on", "/c", "echo ready& set /p a=& echo got !a!"]);
        let run = run(command);
        run.shows("ready");
        run.process.resize((50, 12));
        run.process.write(b"hello\r".to_vec());
        run.shows("got hello");
        assert!(run.end().success());
    }

    #[test]
    fn a_program_ends_with_its_terminal() {
        let run = run(shell("echo ready& pause"));
        run.shows("ready");
        drop(run.process);
        run.ended.recv_timeout(Duration::from_secs(20)).expect("it ends").unwrap();
    }
}

#[cfg(unix)]
mod unix {
    use super::*;

    #[test]
    fn it_is_a_terminal_that_takes_what_is_typed_and_its_new_size() {
        let run =
            run(shell("test -t 0 && test -t 1 && stty size; read a; stty size; echo \"got $a\"; read b; echo no"));
        run.shows("10 40");
        run.process.resize((50, 12));
        run.process.write("h\u{e9}\x7fello\r".into());
        run.shows("12 50");
        run.shows("got hello");
        run.process.write(b"\x03".to_vec());
        let end = run.end();
        assert!(!end.success(), "Control-C ends it: {end}");
        assert!(!run.text().contains("\nno"));
    }

    #[test]
    fn control_c_ends_it_also_when_the_app_ignores_it() {
        unsafe extern "C" {
            fn signal(signal: std::ffi::c_int, what: usize) -> usize;
        }
        let mut command = shell("echo ready; read a");
        // SAFETY: `signal` may be called in the new process, and 1 means to ignore.
        unsafe {
            std::os::unix::process::CommandExt::pre_exec(&mut command, || {
                signal(2, 1);
                Ok(())
            })
        };
        let run = run(command);
        run.shows("ready");
        run.process.write(b"\x03".to_vec());
        assert!(!run.end().success());
    }

    #[test]
    fn a_long_output_comes_whole_and_answers_go_back() {
        let run = run(shell("i=0; while [ $i -lt 3000 ]; do echo line $i; i=$((i+1)); done"));
        run.end();
        assert!(run.text().contains("line 2999\n") && run.text().contains("line 2500\nline 2501\n"));
        let run = super::run(shell("stty raw -echo; printf 'ab\\033[6n'; head -c 6 | od -An -c"));
        run.end();
        assert!(run.text().contains("033   [   1   ;   3   R"), "{:?}", run.text());
    }

    #[test]
    fn a_program_ends_with_its_terminal_even_one_that_does_not_want_to() {
        for script in ["sleep 100", "trap '' HUP; echo ready; while :; do sleep 0.05; done"] {
            let run = run(shell(script));
            if script.starts_with("trap") {
                run.shows("ready");
            }
            drop(run.process);
            let end = run.ended.recv_timeout(Duration::from_secs(20)).expect("it ends").unwrap();
            assert!(!end.success(), "{script}: {end}");
        }
    }
}
