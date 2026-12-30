//! The thread that looks at the source files, and what it does when one changed.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use std::{env, thread};

use organza::Ui;
use organza_shell::queue;

use crate::cargo::{App, Stamp};
use crate::library::Library;
use crate::page;
use crate::shape::Shape;

/// The time between two looks at the files.
const LOOK: Duration = Duration::from_millis(100);
/// An editor may write a file in more than one step. The files are read when nothing changed for this long.
const SETTLE: Duration = Duration::from_millis(20);

/// Starts the thread, once for the program. Returns whether the code may be replaced.
pub fn begin(cargo: &'static str, package: &'static str, module: &'static str) -> bool {
    static BEGUN: OnceLock<bool> = OnceLock::new();
    *BEGUN.get_or_init(|| {
        let program = env::current_exe().unwrap_or_default();
        let is_test = program.parent().is_none_or(|folder| folder.ends_with("deps") || folder.ends_with("out"));
        if is_test || env::var_os("ORGANZA_RELOAD").is_some_and(|value| value == "0") {
            return false;
        }
        let watch = move || {
            // A program that only draws a picture has no window, and nobody waits for a change there.
            while !queue::has_window() {
                thread::sleep(LOOK);
            }
            match App::running(cargo, package, module) {
                Ok(app) => Watch::new(app).run(),
                Err(why) => say(&format!("a change of the code is not shown while the app runs: {why}")),
            }
        };
        thread::Builder::new().name("organza-reload".into()).spawn(watch).is_ok()
    })
}

fn say(line: &str) {
    eprintln!("organza-reload: {line}");
}

struct Watch {
    app: App,
    sources: Vec<PathBuf>,
    /// The types of the running program.
    running: Shape,
    /// The files as they were when they were last built, whether that worked or not.
    seen: Stamp,
    /// Where a page says that it cannot take the new code.
    refused: (Sender<()>, Receiver<()>),
}

/// What became of a change.
enum Outcome {
    Shown,
    /// The code has an error, which was printed.
    Broken,
    /// Files changed again while they were built.
    Late,
    /// Only a new start shows it, for this reason.
    Again(String),
}

impl Watch {
    fn new(mut app: App) -> Watch {
        let sources = app.sources();
        let seen = app.stamp(&sources);
        let running = app.shape(&sources);
        Watch { app, sources, running, seen, refused: channel() }
    }

    fn run(mut self) {
        // What the running program was built from is known only when no file changed since.
        if let Some(file) = self.app.changed_since_built(&self.sources).filter(|_| !App::is_again()) {
            let why = format!("{} was changed while the app was built", self.app.short(&file));
            self.start_again(&why);
        }
        // Everything is built once before the first change, which then takes only as long as the app's own code.
        match self.app.build_library() {
            Ok(_) => say(&format!("save a change of the code to see it here ({} files)", self.sources.len())),
            Err(error) => return say(&format!("a change of the code is not shown while the app runs: {error}")),
        }
        loop {
            thread::sleep(LOOK);
            if self.refused.1.try_recv().is_ok() {
                self.start_again("the page has another state now");
            }
            let now = self.settled();
            if now == self.seen {
                continue;
            }
            self.seen = now;
            let begun = Instant::now();
            match self.bring() {
                Ok(Outcome::Shown) => {
                    say(&format!("the page has the new code ({:.2} s)", begun.elapsed().as_secs_f32()))
                }
                Ok(Outcome::Broken) => say("the page stays as it was until the code builds"),
                Ok(Outcome::Late) => {}
                Ok(Outcome::Again(why)) => self.start_again(&why),
                Err(error) => say(&format!("the new code could not be loaded: {error}")),
            }
        }
    }

    /// The files, once they stay the same.
    fn settled(&self) -> Stamp {
        let mut now = self.app.stamp(&self.sources);
        while now != self.seen {
            thread::sleep(SETTLE);
            let next = self.app.stamp(&self.sources);
            if next == now {
                break;
            }
            now = next;
        }
        now
    }

    /// Builds the code as it is now, and gives it to the pages.
    fn bring(&mut self) -> std::io::Result<Outcome> {
        if let Some(what) = self.running.difference(&self.app.shape(&self.sources)) {
            return Ok(Outcome::Again(format!("{what} changed")));
        }
        if !self.app.build_library()? {
            return Ok(Outcome::Broken);
        }
        // The compiler may have read a file that was not there before.
        let sources = self.app.sources();
        if sources != self.sources {
            self.seen = self.app.stamp(&sources);
            self.sources = sources;
        }
        // The types are read once more after that: what was compiled is known only when no file changed meanwhile.
        let shape = self.app.shape(&self.sources);
        if self.app.stamp(&self.sources) != self.seen {
            return Ok(Outcome::Late);
        }
        if let Some(what) = self.running.difference(&shape) {
            return Ok(Outcome::Again(format!("{what} changed")));
        }
        let (path, version) = self.app.new_version()?;
        let library = Library::load(&path)?;
        let refused = self.refused.0.clone();
        queue::push_to_each(move |ui: &mut Ui| renew(ui, library, version, &refused));
        Ok(Outcome::Shown)
    }

    /// Builds the program and starts it again. It returns when the code has an error.
    fn start_again(&mut self, why: &str) {
        say(&format!("the app starts again: {why}"));
        self.seen = self.app.stamp(&self.sources);
        match self.app.build_program() {
            Ok(true) => say(&format!("the app did not start again: {}", self.app.restart())),
            Ok(false) => say("the app goes on as it was until the code builds"),
            Err(error) => say(&format!("the app could not be built: {error}")),
        }
    }
}

/// Has the pages of this window drawn by the library from now on.
fn renew(ui: &mut Ui, library: Library, version: u64, refused: &Sender<()>) {
    let window = ui.window_id();
    let pages = page::pages().borrow().clone();
    for page in pages.iter().filter(|page| page.window() == window) {
        // A page whose function is gone or has another name stays: the page that made it may not show it any more.
        let taken = library.answer(&page.name).is_none_or(|answer| page.renew(ui, answer, version));
        if !taken {
            // The thread that listens lives as long as the program.
            let _ = refused.send(());
        }
    }
}
