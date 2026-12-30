//! A change of an app's code, from the saved file to the page. The app has no window, so this runs wherever there is a
//! compiler.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

/// A build on a slow machine that does other things too.
const PATIENCE: Duration = Duration::from_secs(60);

struct Running {
    child: Child,
    input: ChildStdin,
    lines: Receiver<String>,
    /// The lines that no call of [`Running::wait_for`] took yet.
    seen: Vec<String>,
    folder: PathBuf,
}

/// Sends each line to the test.
fn listen(from: impl std::io::Read + Send + 'static, to: Sender<String>) {
    thread::spawn(move || BufReader::new(from).lines().map_while(Result::ok).all(|line| to.send(line).is_ok()));
}

/// Cargo, without what the Cargo that runs this test has set for it, and without the warnings that are errors here.
fn without_ours(command: &mut Command) -> &mut Command {
    command.env_remove("RUSTFLAGS");
    for (name, _) in env::vars_os().filter(|(name, _)| name.to_string_lossy().starts_with("CARGO_")) {
        if !matches!(name.to_str(), Some("CARGO_HOME" | "CARGO_NET_OFFLINE")) {
            command.env_remove(name);
        }
    }
    command
}

impl Running {
    /// Copies the app to a folder with a space in its name, builds it with these arguments and starts the program that is
    /// there then.
    fn new(name: &str, arguments: &[&str], program: &str) -> Running {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("reload {name}"));
        let ours = Path::new(env!("CARGO_MANIFEST_DIR"));
        let organza = ours.ancestors().nth(2).unwrap().to_str().unwrap().replace('\\', "/");
        // Built things stay for the next time.
        let _ = fs::remove_dir_all(folder.join("src"));
        for folder in ["src", "examples"].map(|name| folder.join(name)) {
            fs::create_dir_all(folder).unwrap();
        }
        for file in ["Cargo.toml", "src/main.rs", "src/driver.rs", "src/lib.rs", "src/page.rs", "examples/small.rs"] {
            let text = fs::read_to_string(ours.join("tests/app").join(file)).unwrap();
            fs::write(folder.join(file), text.replace("ORGANZA", &organza)).unwrap();
        }
        let mut cargo = Command::new(env!("CARGO"));
        let built = without_ours(&mut cargo)
            .args(["build", "--quiet", "--offline"])
            .args(arguments)
            .current_dir(&folder)
            .status();
        assert!(built.unwrap().success());
        let program = folder.join("target").join(format!("{program}{}", env::consts::EXE_SUFFIX));
        let mut command = Command::new(program);
        without_ours(&mut command).arg("an argument").env("ORGANZA_RELOAD_ARGS", "--offline");
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        let (send, lines) = channel();
        listen(child.stdout.take().unwrap(), send.clone());
        listen(child.stderr.take().unwrap(), send);
        Running { input: child.stdin.take().unwrap(), child, lines, seen: Vec::new(), folder }
    }

    /// Waits for a line with this in it, and takes it. The lines before it stay for the next call: those of the page and
    /// of this crate come in no order.
    fn wait_for(&mut self, what: &str) -> String {
        let until = Instant::now() + PATIENCE;
        loop {
            if let Some(at) = self.seen.iter().position(|line| line.contains(what)) {
                return self.seen.remove(at);
            }
            match self.lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(line) => self.seen.push(line),
                Err(_) => panic!("no line has {what:?} in it:\n{}", self.seen.join("\n")),
            }
        }
    }

    /// Waits until the change is there and the page shows this.
    fn wait_for_page(&mut self, what: &str) {
        self.wait_for("the page has the new code");
        self.wait_for(&format!("page: {what}"));
    }

    fn click(&mut self, label: &str) {
        writeln!(self.input, "{label}").unwrap();
    }

    fn change(&self, file: &str, old: &str, new: &str) {
        let path = self.folder.join("src").join(file);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(old), "{file} has no {old:?}");
        fs::write(path, text.replace(old, new)).unwrap();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_saved_change_is_on_the_page_and_the_state_stays() {
    let mut app = Running::new("page", &[], "debug/small-app");
    app.wait_for("started with [\"an argument\"]");
    app.wait_for("page: Count: 0 | cells [7, 7] | drawing true");
    app.wait_for("save a change");
    app.click("add");
    app.wait_for("page: Count: 1");
    app.click("toggle");
    app.wait_for("open: true");

    // What the page shows, and then what its button does.
    app.change("page.rs", "Count: ", "Total: ");
    app.wait_for_page("Total: 1 | cells [7, 7] | drawing true");
    app.change("page.rs", "STEP: i32 = 1", "STEP: i32 = 10");
    app.wait_for("the page has the new code");
    app.click("add");
    app.wait_for("page: Total: 11");
    // What a widget remembers is still there, and the new code reaches the window from another thread.
    app.click("toggle");
    app.wait_for("open: false");
    // A window of the new code has a name that none of the old code can get.
    app.click("window");
    let window = app.wait_for("window: WindowId(");
    let id: u64 = window.trim_start_matches("window: WindowId(").trim_end_matches(')').parse().unwrap();
    assert!(id > u64::from(u32::MAX), "{id}");

    // An error is printed, and the page goes on.
    app.change("page.rs", "state.count += STEP", "state.count += STEPS");
    app.wait_for("cannot find value `STEPS`");
    app.wait_for("the page stays as it was");
    app.click("add");
    app.wait_for("page: Total: 21");
    app.change("page.rs", "state.count += STEPS", "state.count -= STEP");
    app.wait_for("the page has the new code");
    app.click("add");
    app.wait_for("page: Total: 11");

    // A panic takes the place of the page until the code is repaired.
    app.change("page.rs", "let is_open", "assert!(state.count < 5, \"too many\");\n    let is_open");
    app.wait_for_page("The page panicked | too many");
    app.change("page.rs", "state.count < 5", "state.count < 50");
    app.wait_for_page("Total: 11");

    // A file that was not there before.
    fs::write(app.folder.join("src/words.rs"), "pub const COUNT: &str = \"Sum\";\n").unwrap();
    for file in ["lib.rs", "main.rs"] {
        app.change(file, "mod page;", "mod page;\nmod words;");
    }
    app.change("page.rs", "\"Total: {}\", state.count", "\"{}: {}\", crate::words::COUNT, state.count");
    app.wait_for("page: Sum: 11");
    app.change("words.rs", "Sum", "All");
    app.wait_for("page: All: 11");
    // The new code knows that a view is drawing, also when a handler of the old code has it drawn.
    app.click("old");
    app.wait_for("page: All: 12 | cells [7, 7] | drawing true");
    assert!(!app.seen.iter().any(|line| line.contains("starts again")), "{}", app.seen.join("\n"));
}

#[test]
fn a_change_of_the_state_starts_the_app_again() {
    // An example, whose page is in a library, built for a system that Cargo was told.
    let version = Command::new("rustc").arg("-vV").output().unwrap().stdout;
    let version = String::from_utf8(version).unwrap();
    let host = version.lines().find_map(|line| line.strip_prefix("host: ")).unwrap();
    let program = format!("{host}/debug/examples/small");
    let mut app = Running::new("again", &["--example", "small", "--target", host], &program);
    app.wait_for("started with [\"an argument\"]");
    app.wait_for("page: Count: 0 | cells [7, 7]");
    app.wait_for("save a change");
    app.click("add");
    app.wait_for("page: Count: 1");
    // The type is the same, but not the constant in it.
    app.change("page.rs", "CELLS: usize = 2", "CELLS: usize = 3");
    app.wait_for("the app starts again: const CELLS in");
    app.wait_for("started with [\"an argument\"]");
    app.wait_for("page: Count: 0 | cells [7, 7, 7]");
    app.wait_for("save a change");

    // The new program does the same as the first one.
    app.change("page.rs", "Count: ", "Total: ");
    app.wait_for_page("Total: 0 | cells [7, 7, 7]");
    // With an error the old program goes on.
    app.change("page.rs", "count: i32,", "count: i32,\n    more: u8,");
    app.wait_for("missing field `more`");
    app.wait_for("the app goes on as it was");
    app.change("page.rs", "State { count: 0,", "State { count: 5, more: 0,");
    app.wait_for("page: Total: 5 | cells [7, 7, 7]");
}
