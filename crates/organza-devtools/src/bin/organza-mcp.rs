//! Lets an AI agent use an Organza app while it runs. An agent starts it as an MCP server over standard input and
//! output: `organza-mcp`, in the folder of the app. By itself it starts apps with `cargo run`. With words after it,
//! such as `organza-mcp target/debug/my-app --demo`, it starts that program.

fn main() {
    let command: Vec<String> = std::env::args().skip(1).collect();
    if command.first().is_some_and(|first| first == "--help" || first == "-h" || first == "--version") {
        println!("organza-mcp {}\n", env!("CARGO_PKG_VERSION"));
        println!("Lets an AI agent use an Organza app, over the Model Context Protocol on standard input and output.");
        println!("The app calls organza_devtools::run and is a debug build.\n");
        println!("  organza-mcp                   starts apps with `cargo run` in this folder");
        println!("  organza-mcp <program> [args]  starts this program");
        return;
    }
    organza_devtools::mcp::serve(command);
}
