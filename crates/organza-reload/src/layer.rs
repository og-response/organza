//! A program of its own, which `cargo.rs` builds with the app's compiler and gives to Cargo as `RUSTC_WRAPPER`. Cargo
//! calls it in place of the compiler, with the compiler's path and arguments. It passes them on, but for one step: the
//! app itself is built as a library that can be loaded. Cargo has no setting for that which leaves the rest as it is.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, exit};

fn main() {
    let mut given = env::args_os().skip(1);
    let compiler = given.next().expect("the path of the compiler");
    let mut args: Vec<OsString> = given.collect();
    let after = |flag: &str, args: &[OsString]| args.iter().position(|a| a == flag).map(|at| at + 1);
    let app = env::var("ORGANZA_RELOAD_CRATE").unwrap_or_default();
    let is = |flag: &str, value: &str| after(flag, &args).is_some_and(|at| args.get(at).is_some_and(|a| a == value));
    let is_app =
        env::var_os("CARGO_PRIMARY_PACKAGE").is_some() && is("--crate-name", &app) && is("--crate-type", "bin");
    if is_app {
        let at = after("--crate-type", &args).expect("it is there");
        args[at] = "cdylib".into();
        // `cargo run` has shown the warnings, and nothing calls `main` in a library.
        args.extend(["--cap-lints".into(), "allow".into()]);
    }
    let next = env::var_os("ORGANZA_RELOAD_NEXT");
    let mut command = Command::new(next.as_ref().unwrap_or(&compiler));
    if next.is_some() {
        command.arg(&compiler);
    }
    let status = command.args(&args).status().expect("the compiler starts");
    if is_app && status.success() {
        // Cargo looks for a program, so the library gets its name.
        let folder = PathBuf::from(&args[after("--out-dir", &args).expect("Cargo names the folder")]);
        let extra = args.iter().filter_map(|a| a.to_str()?.strip_prefix("extra-filename=")).next().unwrap_or("");
        let library = format!("{}{app}{extra}{}", env::consts::DLL_PREFIX, env::consts::DLL_SUFFIX);
        let program = format!("{app}{extra}{}", env::consts::EXE_SUFFIX);
        fs::rename(folder.join(library), folder.join(program)).expect("the library is there");
    }
    exit(status.code().unwrap_or(1));
}
