//! An agent uses an app over the whole way: the server, its process, the pipes and the app without a window. The program
//! is both the test and the app: the server starts it again, with the variable that an app is driven by.

use std::cell::Cell;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use organza::{Slot, WindowOptions, div, text};

fn main() {
    if std::env::var_os("ORGANZA_DRIVE").is_some() {
        app();
    }
    // A release build of an app takes no requests.
    if cfg!(debug_assertions) {
        an_agent_uses_an_app_from_its_start_to_its_end();
        println!("an agent uses an app from its start to its end ... ok");
    }
}

/// A page with a counter, and a button that ends the app the hard way.
fn app() -> ! {
    let options = WindowOptions { width: 200., height: 100., ..Default::default() };
    organza_devtools::run(options, |ui| {
        let (count, shown) = (Cell::new(0), Slot::default());
        let label = text("0 clicks").slot(&shown);
        let add = div().w(80.).h(20.).child(text("Add")).on_click(move |ui, _| {
            count.set(count.get() + 1);
            print!("clicked ");
            if let Some(label) = shown.get() {
                ui.set_text(label, &format!("{} clicks", count.get()));
            }
        });
        let fail = div().w(80.).h(20.).child(text("Fail")).on_click(|_, _| panic!("told to fail"));
        // What an app says that starts again by itself, as `organza-reload` has it.
        let again =
            div().w(80.).h(20.).child(text("Again")).on_click(|_, _| println!("\u{1}organza {{\"starts\":true}}"));
        ui.append(ui.root(), div().flex_col().child(label).child(add).child(again).child(fail));
        Box::new(())
    })
}

struct Agent {
    server: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Agent {
    /// The line that the server answers `message` with.
    fn ask(&mut self, message: &str) -> String {
        writeln!(self.input, "{message}").expect("the server reads");
        let mut line = String::new();
        self.output.read_line(&mut line).expect("the server answers");
        line
    }

    /// The answer to a call of a tool, and whether it went well.
    fn call(&mut self, tool: &str, args: &str) -> (bool, String) {
        let line = self.ask(&format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{tool}","arguments":{{{args}}}}}}}"#
        ));
        assert!(line.starts_with(r#"{"jsonrpc":"2.0","id":1,"result":{"content":["#), "{line}");
        (line.contains(r#""isError":false"#), line)
    }

    fn does(&mut self, tool: &str, args: &str) -> String {
        let (went_well, line) = self.call(tool, args);
        assert!(went_well, "{tool} {args}: {line}");
        line
    }
}

fn an_agent_uses_an_app_from_its_start_to_its_end() {
    let app = std::env::current_exe().expect("this program");
    let mut server = Command::new(env!("CARGO_BIN_EXE_organza-mcp"))
        .arg(app)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the server starts");
    let input = server.stdin.take().expect("its input");
    let output = BufReader::new(server.stdout.take().expect("its output"));
    let mut agent = Agent { server, input, output };

    let hello =
        agent.ask(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#);
    assert!(hello.contains(r#""protocolVersion":"2025-11-25""#), "{hello}");
    assert!(!agent.call("page", "").0, "no app runs yet");

    let page = agent.does("start", r#""size":"300x200","scale":2"#);
    assert!(page.contains(r#"- text \"0 clicks\" [e1]\n- button \"Add\" [e2]"#), "{page}");
    let clicked = agent.does("click", r#""target":"Add","count":2"#);
    assert!(clicked.contains("2 clicks"), "{clicked}");
    let picture = agent.does("picture", "");
    assert!(picture.contains("600 × 400 pixels") && picture.contains(r#""mimeType":"image/png""#), "{picture}");
    let log = agent.does("log", "");
    assert!(log.contains("clicked clicked"), "{log}");

    // What an agent knows of the elements does not hold for an app that started again, so nothing is done with it.
    let (went_well, again) = agent.call("click", r#""target":"Again""#);
    assert!(!went_well && again.contains("started again") && again.contains("2 clicks"), "{again}");
    agent.does("click", r#""target":"Add""#);

    // An app that fails says why, and can be started again.
    let (went_well, why) = agent.call("click", r#""target":"Fail""#);
    assert!(!went_well && why.contains("told to fail"), "{why}");
    let again = agent.does("start", "");
    assert!(again.contains("0 clicks"), "{again}");
    let stopped = agent.does("stop", "");
    assert!(stopped.contains("The app closed"), "{stopped}");

    // The app ends with the server, and the server with the agent.
    agent.does("start", "");
    let Agent { mut server, input, .. } = agent;
    drop(input);
    assert!(server.wait().expect("the server ends").success());
}
