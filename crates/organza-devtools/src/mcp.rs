//! The server by which an agent uses an app: the Model Context Protocol over standard input and output. It starts the
//! app as a process of its own and passes on what the agent asks for.
//!
//! It speaks the revision 2026-07-28 of the protocol, in which each request says its version, and the ones before it,
//! which start with `initialize`.

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::json::{Json, object};
use crate::wire;

const MODERN: &str = "2026-07-28";
/// The revisions that start with `initialize`, the newest first.
const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const TOOLS: &str = include_str!("tools.json");
const INSTRUCTIONS: &str = "Uses an Organza app while it runs. Call `start` first, from the folder of the app: it builds \
    and runs it, and returns the page as an outline in which each element has a name such as [e3]. Then click, type and \
    press keys by those names or by labels. Each answer says what changed on the page. Take a `picture` to see how it \
    looks. The app's main must call organza_devtools::run in place of organza_desktop::run.";

/// How long a build and a start may take.
const START: Duration = Duration::from_secs(900);
/// How long the app may take to show its page once cargo has started it.
const FIRST: Duration = Duration::from_secs(30);
/// How long an app may take for an answer. What waits by itself takes as much longer as it was told to.
const ANSWER: Duration = Duration::from_secs(20);
/// How long an app may take to close.
const END: Duration = Duration::from_secs(3);
/// How often a wait looks whether it is still wanted.
const LOOK: Duration = Duration::from_millis(50);
/// How often a long wait says that it goes on.
const NEWS: Duration = Duration::from_secs(5);
/// How many lines of what the app printed are kept, and how many an error shows.
const LOG: usize = 2000;
const TAIL: usize = 40;

/// Serves one agent until it closes the standard input. `command` is the program to start, with its arguments. When it
/// is empty, `start` runs cargo.
pub fn serve(command: Vec<String>) {
    let shared = Arc::new(Shared::default());
    let (calls, waiting) = channel();
    let works = shared.clone();
    // The calls run one after the other beside this thread, which goes on to read.
    let worker = thread::spawn(move || {
        let mut worker = Worker { command, app: None, shared: works };
        waiting.into_iter().for_each(|call: Call| worker.answer(call));
    });
    for line in io::stdin().lock().lines().map_while(Result::ok).filter(|line| !line.trim().is_empty()) {
        match read(&line) {
            Asked::Nothing => {}
            Asked::Reply(reply) => say(&reply),
            Asked::Cancel(id) => lock(&shared.cancelled).push(id),
            Asked::Call(call) => {
                // It ends only with this thread.
                let _ = calls.send(call);
            }
        }
    }
    shared.ends.store(true, Ordering::Relaxed);
    drop(calls);
    let _ = worker.join();
}

/// What the reader tells the worker.
#[derive(Default)]
struct Shared {
    /// The requests that the agent does not want answered any more.
    cancelled: Mutex<Vec<Json>>,
    /// Whether the agent is gone.
    ends: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn say(message: &Json) {
    let mut out = io::stdout().lock();
    // An agent that is gone reads nothing, and the end of the input says so too.
    let _ = writeln!(out, "{message}").and_then(|()| out.flush());
}

/// A call of a tool.
struct Call {
    id: Json,
    tool: String,
    args: Json,
    is_modern: bool,
    /// What the agent calls the news about it, if it wants some.
    news: Option<Json>,
}

/// What a line from the agent comes to.
enum Asked {
    Nothing,
    Reply(Json),
    Cancel(Json),
    Call(Call),
}

fn read(line: &str) -> Asked {
    let message = match Json::read(line) {
        Ok(message) => message,
        Err(err) => return Asked::Reply(refusal(Json::Null, -32700, &err, None)),
    };
    let params = message.get("params").cloned().unwrap_or(Json::Null);
    let Some(method) = message.get("method").and_then(Json::text) else {
        return match message.get("id") {
            Some(id) if message.get("result").is_none() && message.get("error").is_none() => {
                Asked::Reply(refusal(id.clone(), -32600, "a request has a method", None))
            }
            _ => Asked::Nothing,
        };
    };
    let Some(id) = message.get("id").cloned() else {
        let cancelled = params.get("requestId").filter(|_| method == "notifications/cancelled");
        return cancelled.map_or(Asked::Nothing, |id| Asked::Cancel(id.clone()));
    };
    let meta = |name: &str| params.get("_meta").and_then(|meta| meta.get(name));
    let version = meta("io.modelcontextprotocol/protocolVersion").and_then(Json::text);
    if let Some(version) = version.filter(|version| *version != MODERN) {
        let versions = object([("supported", Json::List(vec![MODERN.into()])), ("requested", version.into())]);
        return Asked::Reply(refusal(id, -32022, "Unsupported protocol version", Some(versions)));
    }
    let is_modern = version.is_some();
    let kept = [("ttlMs", Json::Number(3_600_000.)), ("cacheScope", "public".into())];
    let abilities = || object([("tools", object([]))]);
    let result = match method {
        "tools/call" => {
            let tool = params.get("name").and_then(Json::text).unwrap_or_default().to_string();
            if !tools().iter().any(|known| known.get("name").and_then(Json::text) == Some(&tool)) {
                return Asked::Reply(refusal(id, -32602, &format!("no tool is called {tool:?}"), None));
            }
            let args = params.get("arguments").cloned().unwrap_or(object([]));
            return Asked::Call(Call { id, tool, args, is_modern, news: meta("progressToken").cloned() });
        }
        "tools/list" => {
            let list = object([("tools", Json::List(tools()))]);
            if is_modern { kept.into_iter().fold(list, |list, (name, value)| list.with(name, value)) } else { list }
        }
        "server/discover" => {
            let versions = Json::List(vec![MODERN.into()]);
            let found = object([
                ("supportedVersions", versions),
                ("capabilities", abilities()),
                ("instructions", INSTRUCTIONS.into()),
            ]);
            kept.into_iter().fold(found, |found, (name, value)| found.with(name, value))
        }
        "initialize" => {
            let wanted = params.get("protocolVersion").and_then(Json::text).unwrap_or_default();
            let version = LEGACY.into_iter().find(|version| *version == wanted).unwrap_or(LEGACY[0]);
            object([
                ("protocolVersion", version.into()),
                ("capabilities", abilities()),
                ("serverInfo", myself()),
                ("instructions", INSTRUCTIONS.into()),
            ])
        }
        "ping" => object([]),
        other => return Asked::Reply(refusal(id, -32601, &format!("no method is called {other:?}"), None)),
    };
    Asked::Reply(reply(id, result, is_modern || method == "server/discover"))
}

fn tools() -> Vec<Json> {
    let tools = Json::read(TOOLS).expect("the list of the tools is JSON");
    tools.list().unwrap_or_default().to_vec()
}

fn myself() -> Json {
    object([("name", "organza".into()), ("version", env!("CARGO_PKG_VERSION").into())])
}

fn reply(id: Json, result: Json, is_modern: bool) -> Json {
    let result = if is_modern {
        let meta = object([("io.modelcontextprotocol/serverInfo", myself())]);
        result.with("resultType", "complete".into()).with("_meta", meta)
    } else {
        result
    };
    object([("jsonrpc", "2.0".into()), ("id", id), ("result", result)])
}

fn refusal(id: Json, code: i32, message: &str, data: Option<Json>) -> Json {
    let error = object([("code", Json::Number(code.into())), ("message", message.into())]);
    let error = match data {
        Some(data) => error.with("data", data),
        None => error,
    };
    object([("jsonrpc", "2.0".into()), ("id", id), ("error", error)])
}

/// What does the calls, with the app that it started.
struct Worker {
    command: Vec<String>,
    app: Option<Running>,
    shared: Arc<Shared>,
}

/// Whether a call is still wanted, and the news about it.
struct Wanted<'a> {
    shared: &'a Shared,
    call: &'a Call,
    since: Instant,
    told: u64,
}

impl Wanted<'_> {
    /// Whether to go on. While that takes long it tells the agent `news` from time to time.
    fn goes_on(&mut self, news: impl FnOnce() -> String) -> bool {
        let told = self.since.elapsed().as_secs() / NEWS.as_secs();
        if let Some(token) = self.call.news.as_ref().filter(|_| told > self.told) {
            self.told = told;
            let params = object([
                ("progressToken", token.clone()),
                ("progress", Json::Number(told as f64)),
                ("message", news().into()),
            ]);
            say(&object([("jsonrpc", "2.0".into()), ("method", "notifications/progress".into()), ("params", params)]));
        }
        !self.shared.ends.load(Ordering::Relaxed) && !lock(&self.shared.cancelled).contains(&self.call.id)
    }
}

impl Worker {
    fn answer(&mut self, call: Call) {
        let shared = self.shared.clone();
        let mut wanted = Wanted { shared: &shared, call: &call, since: Instant::now(), told: 0 };
        if wanted.goes_on(String::new) {
            let result = self.run(&call, &mut wanted);
            if wanted.goes_on(String::new) {
                let is_error = result.is_err();
                let content = result.unwrap_or_else(|err| vec![words(&err)]);
                let result = object([("content", Json::List(content)), ("isError", Json::Bool(is_error))]);
                say(&reply(call.id.clone(), result, call.is_modern));
            }
        }
        lock(&shared.cancelled).retain(|id| *id != call.id);
    }

    fn run(&mut self, call: &Call, wanted: &mut Wanted) -> Result<Vec<Json>, String> {
        match call.tool.as_str() {
            "start" => {
                self.app = None;
                let mut app = Running::start(self.command(&call.args)?, &call.args)?;
                let page = app.first_page(FIRST, wanted)?;
                self.app = Some(app);
                Ok(vec![words(&format!("The app runs. Its page:\n{page}"))])
            }
            "stop" => {
                let app = self.app.take().ok_or("no app runs")?;
                Ok(vec![words(&app.stop())])
            }
            "log" => {
                let app = self.app.as_mut().ok_or("no app was started")?;
                let log = lock(&app.log).news();
                Ok(vec![words(if log.is_empty() { "Nothing was printed since the last call." } else { &log })])
            }
            tool => {
                let app = self.app.as_mut().ok_or("no app runs: call `start` first")?;
                let answer = app.ask(tool, &call.args, wanted)?;
                let text = words(answer.get("text").and_then(Json::text).unwrap_or_default());
                let picture = answer.get("png").map(|png| {
                    object([("type", "image".into()), ("data", png.clone()), ("mimeType", "image/png".into())])
                });
                Ok([Some(text), picture].into_iter().flatten().collect())
            }
        }
    }

    /// The program to start: the one that the server was given, or cargo.
    fn command(&self, args: &Json) -> Result<Command, String> {
        let mut command = match self.command.split_first() {
            Some((program, rest)) => {
                let mut command = Command::new(program);
                command.args(rest);
                command
            }
            None => {
                let mut command = Command::new("cargo");
                command.arg("run");
                for name in ["package", "bin", "example", "features"] {
                    if let Some(value) = args.get(name) {
                        let value = value.text().ok_or_else(|| format!("`{name}` is a text"))?;
                        command.arg(format!("--{name}={value}"));
                    }
                }
                command.arg("--");
                command
            }
        };
        command.args(args.get("args").and_then(Json::list).unwrap_or_default().iter().filter_map(Json::text));
        Ok(command)
    }
}

fn words(text: &str) -> Json {
    object([("type", "text".into()), ("text", text.into())])
}

/// What an app printed, and cargo before it.
#[derive(Default)]
struct Log {
    lines: VecDeque<String>,
    /// How many of the lines the agent has not seen.
    new: usize,
    /// Whether the app is built, and cargo starts it where it is cargo that runs.
    is_built: bool,
}

impl Log {
    fn add(&mut self, line: &str) {
        self.is_built |= line.trim_start().starts_with("Running `");
        self.lines.push_back(line.trim_end().to_string());
        self.new += 1;
        if self.lines.len() > LOG {
            self.lines.pop_front();
        }
    }

    fn last(&self, count: usize) -> String {
        let skipped = self.lines.len().saturating_sub(count);
        self.lines.iter().skip(skipped).map(|line| format!("{line}\n")).collect()
    }

    fn news(&mut self) -> String {
        let new = std::mem::take(&mut self.new);
        self.last(new)
    }
}

/// What comes from an app that was asked something.
enum Heard {
    Answer(Result<Json, String>),
    /// It started, or started again.
    Start,
    /// It ended.
    End,
}

/// Whether an app that started again is asked once more. What acts on an element would act on another one.
fn can_be_asked_again(what: &str) -> bool {
    matches!(what, "page" | "wait")
}

/// Whether the program builds the app before it starts it, which may take long.
fn builds(program: &str) -> bool {
    Path::new(program).file_stem().is_some_and(|name| name == "cargo" || name == "organza-reload")
}

/// An app that was started.
struct Running {
    child: Child,
    /// None once it was told to close.
    input: Option<ChildStdin>,
    answers: Receiver<Json>,
    log: Arc<Mutex<Log>>,
    asked: u32,
}

impl Running {
    fn start(mut command: Command, args: &Json) -> Result<Running, String> {
        command.env(wire::DRIVE, if args.get("window").is_some_and(Json::is_true) { "window" } else { "headless" });
        command.env_remove(wire::SIZE);
        let size = args.get("size").map(|size| size.text().unwrap_or_default());
        let scale = args.get("scale").and_then(Json::number);
        if size.is_some() || scale.is_some() {
            let size = format!("{}@{}", size.unwrap_or_default(), scale.unwrap_or(1.));
            if wire::size(&size).is_none() {
                return Err(format!("{size} is no size: give one such as 800x600, and a scale such as 2"));
            }
            command.env(wire::SIZE, size);
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let program = command.get_program().to_string_lossy().into_owned();
        let mut child = command.spawn().map_err(|err| format!("could not start {program}: {err}"))?;
        let log = Arc::new(Mutex::new(Log { is_built: !builds(&program), ..Default::default() }));
        let (send, answers) = channel();
        if let Some(out) = child.stdout.take() {
            let log = log.clone();
            thread::spawn(move || read_lines(out, &log, Some(&send)));
        }
        if let Some(out) = child.stderr.take() {
            let log = log.clone();
            thread::spawn(move || read_lines(out, &log, None));
        }
        let input = child.stdin.take();
        Ok(Running { child, input, answers, log, asked: 0 })
    }

    /// Waits until the app is built and shows its page, for which it has as long as `first`, and returns the outline.
    fn first_page(&mut self, first: Duration, wanted: &mut Wanted) -> Result<String, String> {
        let is_built = {
            let log = self.log.clone();
            move || lock(&log).is_built
        };
        let mut built = None;
        let answer = self.ask_until("page", &object([]), wanted, |started| {
            let since = built.or_else(|| is_built().then(Instant::now));
            built = since;
            started.elapsed() > START || since.is_some_and(|since| since.elapsed() > first)
        });
        let answer = answer.map_err(|err| {
            if self.is_running() {
                format!(
                    "{err} Its main must call organza_devtools::run in place of organza_desktop::run, in a debug \
                     build. What was printed last:\n{}",
                    lock(&self.log).last(TAIL)
                )
            } else {
                err
            }
        })?;
        lock(&self.log).new = 0;
        Ok(answer.get("text").and_then(Json::text).unwrap_or_default().to_string())
    }

    /// Asks the app to do something and returns what it answers.
    fn ask(&mut self, what: &str, args: &Json, wanted: &mut Wanted) -> Result<Json, String> {
        let waits = if what == "wait" { args.get("ms").and_then(Json::number).unwrap_or(5_000.) } else { 0. };
        let long = ANSWER + Duration::from_millis(waits.clamp(0., 60_000.) as u64);
        let started_again = self.answers.try_iter().any(|answer| answer.get(wire::STARTS).is_some());
        if started_again && !can_be_asked_again(what) {
            return Err(self.new_page(wanted));
        }
        self.ask_until(what, args, wanted, |started| started.elapsed() > long)
    }

    /// Says that the app started again, with its page.
    fn new_page(&mut self, wanted: &mut Wanted) -> String {
        let page = self.ask_until("page", &object([]), wanted, |started| started.elapsed() > ANSWER);
        let page = page.map(|page| page.get("text").and_then(Json::text).unwrap_or_default().to_string());
        let (Ok(page) | Err(page)) = page;
        format!(
            "The app started again by itself since the last answer, so its elements have new names and its state may be \
             gone. Its page now:\n{page}"
        )
    }

    fn ask_until(
        &mut self,
        what: &str,
        args: &Json,
        wanted: &mut Wanted,
        mut is_late: impl FnMut(Instant) -> bool,
    ) -> Result<Json, String> {
        self.asked += 1;
        let id = Json::Number(self.asked.into());
        let request = object([("id", id.clone()), ("do", what.into())]);
        let fields = if let Json::Object(fields) = args { &fields[..] } else { &[] };
        let fields = fields.iter().filter(|(name, _)| name != "id" && name != "do");
        let request = fields.fold(request, |request, (name, value)| request.with(name, value.clone()));
        let started = Instant::now();
        while self.tell(&request) {
            match self.listen(&id, wanted, &mut || is_late(started)) {
                Heard::Answer(answer) => return answer,
                Heard::Start if can_be_asked_again(what) => {}
                Heard::Start => return Err(self.new_page(wanted)),
                Heard::End => break,
            }
        }
        let status = self.wait(END);
        let status =
            status.map_or("The app takes no more requests".to_string(), |status| format!("It ended: {status}"));
        Err(format!("{status}. What was printed last:\n{}", lock(&self.log).last(TAIL)))
    }

    /// Gives the app a request. Returns whether it takes any.
    fn tell(&mut self, request: &Json) -> bool {
        let Some(input) = &mut self.input else { return false };
        writeln!(input, "{request}").and_then(|()| input.flush()).is_ok()
    }

    /// Waits for the answer to the request `id`.
    fn listen(&mut self, id: &Json, wanted: &mut Wanted, is_late: &mut dyn FnMut() -> bool) -> Heard {
        loop {
            match self.answers.recv_timeout(LOOK) {
                Ok(answer) if answer.get("id") == Some(id) => {
                    let text = answer.get("text").and_then(Json::text).unwrap_or_default().to_string();
                    let is_ok = answer.get("ok").is_some_and(Json::is_true);
                    return Heard::Answer(if is_ok { Ok(answer) } else { Err(text) });
                }
                Ok(answer) if answer.get(wire::STARTS).is_some() => return Heard::Start,
                // It is for a request that nobody waits for any more.
                Ok(_) => {}
                Err(RecvTimeoutError::Disconnected) => return Heard::End,
                Err(RecvTimeoutError::Timeout) => {
                    let log = self.log.clone();
                    if !wanted.goes_on(|| lock(&log).last(1).trim().to_string()) {
                        return Heard::Answer(Err("cancelled".into()));
                    }
                    if is_late() {
                        return Heard::Answer(Err("The app runs and does not answer.".into()));
                    }
                }
            }
        }
    }

    fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// How the app ended, once it has. None when it still runs after `long`.
    fn wait(&mut self, long: Duration) -> Option<ExitStatus> {
        let started = Instant::now();
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) if started.elapsed() < long => thread::sleep(Duration::from_millis(10)),
                _ => return None,
            }
        }
    }

    /// Closes the app and says how it ended. It closes when its input ends.
    fn stop(mut self) -> String {
        self.input = None;
        match self.wait(END) {
            Some(status) => format!("The app closed: {status}."),
            None => "The app did not close, so it was ended.".into(),
        }
    }
}

/// An app does not outlive the server.
impl Drop for Running {
    fn drop(&mut self) {
        self.input = None;
        if self.wait(END).is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Keeps what comes from `out` in the log, and sends on the answers in it.
fn read_lines(out: impl Read, log: &Mutex<Log>, answers: Option<&Sender<Json>>) {
    let mut out = BufReader::new(out);
    let mut line = Vec::new();
    while out.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
        let text = String::from_utf8_lossy(&line);
        // The app may have printed a part of a line before the answer.
        let (own, answer) = text.split_once(wire::MARK).map_or((&*text, None), |(own, rest)| (own, Some(rest)));
        if answer.is_none() || !own.is_empty() {
            lock(log).add(own);
        }
        if let Some((answer, answers)) = answer.and_then(|answer| Json::read(answer).ok()).zip(answers) {
            // The app was stopped when nobody takes it.
            let _ = answers.send(answer);
        }
        line.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replied(line: &str) -> Json {
        match read(line) {
            Asked::Reply(reply) => reply,
            _ => panic!("no reply to {line}"),
        }
    }

    const META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}"#;

    #[test]
    fn a_client_of_today_learns_the_versions_and_the_tools_without_a_handshake() {
        let found = replied(&format!(r#"{{"jsonrpc":"2.0","id":"a","method":"server/discover","params":{{{META}}}}}"#));
        assert_eq!(found.get("id"), Some(&"a".into()));
        let result = found.get("result").expect("a result");
        assert_eq!(result.get("supportedVersions").expect("versions").to_string(), "[\"2026-07-28\"]");
        assert_eq!(result.get("resultType").and_then(Json::text), Some("complete"));
        let list = replied(&format!(r#"{{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{{{META}}}}}"#));
        let result = list.get("result").expect("a result");
        assert!(result.get("ttlMs").is_some() && result.get("cacheScope").is_some());
        let info = result.get("_meta").and_then(|meta| meta.get("io.modelcontextprotocol/serverInfo"));
        assert_eq!(info.and_then(|info| info.get("name")).and_then(Json::text), Some("organza"));

        let other = replied(&format!(
            r#"{{"id":1,"method":"tools/list","params":{{{}}}}}"#,
            META.replace("2026-07-28", "2031-01-01")
        ));
        assert_eq!(
            other.get("error").expect("an error").to_string(),
            r#"{"code":-32022,"message":"Unsupported protocol version","data":{"supported":["2026-07-28"],"requested":"2031-01-01"}}"#
        );
    }

    #[test]
    fn a_client_of_before_shakes_hands_and_gets_its_own_version_or_the_newest() {
        for (wanted, given) in [("2025-06-18", "2025-06-18"), ("1999-01-01", "2025-11-25")] {
            let line = format!(r#"{{"id":0,"method":"initialize","params":{{"protocolVersion":"{wanted}"}}}}"#);
            let reply = replied(&line);
            let result = reply.get("result").expect("a result");
            assert_eq!(result.get("protocolVersion").and_then(Json::text), Some(given));
            assert!(result.get("resultType").is_none());
        }
        assert!(matches!(read(r#"{"method":"notifications/initialized"}"#), Asked::Nothing));
        assert_eq!(replied(r#"{"id":3,"method":"ping"}"#).get("result"), Some(&object([])));
        assert!(replied(r#"{"id":4,"method":"tools/list"}"#).get("result").is_some_and(|r| r.get("ttlMs").is_none()));
    }

    #[test]
    fn what_cannot_be_done_is_refused_with_the_code_of_the_protocol() {
        for (line, code) in [
            ("{", -32700.),
            (r#"{"id":1}"#, -32600.),
            (r#"{"id":1,"method":"resources/list"}"#, -32601.),
            (r#"{"id":1,"method":"tools/call","params":{"name":"format_disk"}}"#, -32602.),
        ] {
            let code_of = |reply: Json| reply.get("error").and_then(|error| error.get("code")).and_then(Json::number);
            assert_eq!(code_of(replied(line)), Some(code), "{line}");
        }
        assert!(matches!(read(r#"{"id":1,"result":{}}"#), Asked::Nothing));
        let cancel = read(r#"{"method":"notifications/cancelled","params":{"requestId":7}}"#);
        assert!(matches!(cancel, Asked::Cancel(Json::Number(7.))));
    }

    #[test]
    fn each_tool_has_a_name_words_and_a_schema() {
        let tools = tools();
        assert!(tools.len() > 10);
        for tool in tools {
            assert!(tool.get("description").and_then(Json::text).is_some_and(|words| words.ends_with('.')), "{tool}");
            let schema = tool.get("inputSchema").expect("a schema");
            assert_eq!(schema.get("type").and_then(Json::text), Some("object"));
            let Some(Json::Object(fields)) = schema.get("properties") else { panic!("{tool}") };
            assert!(fields.iter().all(|(_, field)| field.get("type").is_some()), "{tool}");
        }
    }

    #[test]
    fn cargo_runs_with_what_was_asked_for_and_nothing_else() {
        let worker = |command: &[&str]| Worker {
            command: command.iter().map(|word| word.to_string()).collect(),
            app: None,
            shared: Arc::default(),
        };
        let args =
            Json::read(r#"{"example":"--config=x","package":"app","args":["--demo"],"window":true}"#).expect("JSON");
        let words = |worker: Worker, args| -> Vec<String> {
            let command = worker.command(args).expect("a command");
            let program = std::iter::once(command.get_program());
            program.chain(command.get_args()).map(|word| word.to_string_lossy().into_owned()).collect()
        };
        assert_eq!(
            words(worker(&[]), &args),
            ["cargo", "run", "--package=app", "--example=--config=x", "--", "--demo"]
        );
        assert_eq!(words(worker(&["my-app", "-v"]), &args), ["my-app", "-v", "--demo"]);
    }

    #[test]
    fn the_log_keeps_the_last_lines_and_tells_each_once() {
        let (send, answers) = channel();
        let printed = format!("one\ntwo {}{{\"id\":1}}\n{}{{\"id\":2}}\nthree", wire::MARK, wire::MARK);
        let shared = Mutex::new(Log::default());
        read_lines(printed.as_bytes(), &shared, Some(&send));
        let mut log = shared.into_inner().expect("the log");
        assert_eq!(log.news(), "one\ntwo\nthree\n");
        assert_eq!(log.news(), "");
        assert_eq!(answers.try_iter().count(), 2);
        assert!(!log.is_built);
        log.add("     Running `target/debug/app`");
        assert!(log.is_built);
        (0..LOG + 5).for_each(|n| log.add(&n.to_string()));
        assert_eq!(log.lines.len(), LOG);
        assert_eq!(log.last(1), format!("{}\n", LOG + 4));
        assert_eq!(log.news().lines().count(), LOG);
    }

    #[test]
    #[ignore = "it is the program of the test below, which has no tools and goes on"]
    fn a_program_without_the_tools() {
        thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn a_given_program_without_the_tools_is_not_waited_for_as_a_build_is() {
        let mut command = Command::new(std::env::current_exe().expect("this program"));
        command.args(["--ignored", "--exact", "mcp::tests::a_program_without_the_tools"]);
        let mut app = Running::start(command, &object([])).expect("it starts");
        let call = Call { id: Json::Null, tool: "start".into(), args: object([]), is_modern: true, news: None };
        let mut wanted = Wanted { shared: &Shared::default(), call: &call, since: Instant::now(), told: 0 };
        let error = app.first_page(Duration::from_millis(200), &mut wanted).expect_err("no page");
        assert!(error.contains("organza_devtools::run"), "{error}");
        assert!(wanted.since.elapsed() < Duration::from_secs(20));
        let _ = app.child.kill();

        assert!(["cargo", "/bin/cargo", "cargo.exe", "organza-reload"].into_iter().all(builds));
        assert!(!builds("target/debug/my-app"));
    }
}
