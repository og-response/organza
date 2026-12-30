//! The app as Cargo built it: which files it was made from, and how it is built again.

use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;
use std::{env, fs};

use crate::shape::{Code, Shape};

/// The folder in Cargo's `target` where the libraries are built, so that the running program stays as it is.
const FOLDER: &str = "organza-reload";
/// Set in the environment of an app that this crate started again.
const AGAIN: &str = "ORGANZA_RELOAD_AGAIN";

/// The running app.
pub struct App {
    cargo: PathBuf,
    /// The `Cargo.toml` of the package that the program is in.
    manifest: PathBuf,
    /// The name of the program, which may be an example.
    name: String,
    is_example: bool,
    profile: String,
    /// The system it was built for, when Cargo was told one.
    triple: Option<String>,
    /// Cargo's `target` folder.
    target: PathBuf,
    program: PathBuf,
    /// How many libraries were built.
    versions: u64,
    /// What each file says of the types, and when the file was written that was read for that.
    read: BTreeMap<PathBuf, (Written, Code)>,
}

/// When a file was last written, and how long it is.
type Written = Option<(SystemTime, u64)>;

fn written(path: &Path) -> Written {
    let file = fs::metadata(path).ok()?;
    Some((file.modified().ok()?, file.len()))
}

/// The source files at one time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp(Vec<(PathBuf, Written)>);

impl App {
    /// The app that runs. `package` is the folder of the package whose code calls this. The error says why the app cannot
    /// be built again.
    pub fn running(cargo: &str, package: &str, module: &str) -> Result<App, String> {
        let program = env::current_exe().map_err(|error| error.to_string())?;
        let name = program.file_stem().and_then(|name| name.to_str()).ok_or("the program has no name")?.to_owned();
        let folder = program.parent().ok_or("the program is in no folder")?;
        let is_example = folder.ends_with("examples");
        let profile = if is_example { folder.parent().unwrap_or(folder) } else { folder };
        let above = profile.parent().unwrap_or(profile);
        // With `--target` there is a folder for each system between the two.
        let is_target =
            |folder: &Path| folder.join("CACHEDIR.TAG").is_file() || folder.join(".rustc_info.json").is_file();
        let (target, triple) = match above.parent() {
            _ if is_target(above) => (above, None),
            Some(target) if is_target(target) => (target, above.file_name().and_then(|name| name.to_str())),
            _ => return Err(format!("{} is not where Cargo put it", program.display())),
        };
        // The package of the code is that of the program, unless the page is in a library. `cargo run` says it then.
        let is_here = module.split("::").next() == Some(&name.replace('-', "_"));
        let said = env::var("CARGO_MANIFEST_DIR").ok().filter(|_| !is_here);
        let app = App {
            cargo: cargo.into(),
            manifest: Path::new(said.as_deref().unwrap_or(package)).join("Cargo.toml"),
            is_example,
            profile: match profile.file_name().and_then(|name| name.to_str()) {
                Some("debug") => "dev".into(),
                Some(name) => name.into(),
                None => return Err("the program is in no folder of a profile".into()),
            },
            triple: triple.map(str::to_owned),
            target: target.into(),
            versions: 0,
            read: BTreeMap::new(),
            name,
            program,
        };
        if !app.manifest.is_file() {
            return Err(format!("there is no {}", app.manifest.display()));
        }
        if app.sources().is_empty() {
            return Err(format!("Cargo did not write {}", app.program.with_extension("d").display()));
        }
        // Those of programs that ran before. One that is still in use may stay.
        let _ = fs::remove_dir_all(app.versions());
        Ok(app)
    }

    /// Whether this crate started the app, and not the user.
    pub fn is_again() -> bool {
        env::var_os(AGAIN).is_some()
    }

    fn folder(&self) -> PathBuf {
        self.target.join(FOLDER)
    }

    /// Where the libraries are that were loaded, and on Windows the programs that ran. An app that starts empties it.
    fn versions(&self) -> PathBuf {
        self.folder().join("versions")
    }

    /// The app in the folder of the libraries.
    fn library(&self) -> PathBuf {
        let mut path = self.folder();
        path.extend(&self.triple);
        path.push(if self.profile == "dev" { "debug" } else { &self.profile });
        path.extend(self.is_example.then_some("examples"));
        path.join(self.program.file_name().unwrap_or_default())
    }

    /// The files that the app was built from, as Cargo notes them beside what it builds: those of its packages, and not
    /// those of packages from elsewhere.
    pub fn sources(&self) -> Vec<PathBuf> {
        let notes = [self.library(), self.program.clone()].map(|built| fs::read_to_string(built.with_extension("d")));
        let mut files: Vec<PathBuf> = notes.iter().flatten().flat_map(|note| noted(note)).collect();
        files.sort();
        files.dedup();
        // One that is gone was in the older of the two notes.
        files.retain(|file| file.exists());
        files
    }

    /// The `Cargo.toml` of each package that has one of the files, and `Cargo.lock`.
    fn manifests(&self, sources: &[PathBuf]) -> Vec<PathBuf> {
        let mut found = vec![self.manifest.clone()];
        found.extend(sources.iter().filter_map(|file| package(file)).map(|package| package.join("Cargo.toml")));
        let above = |name: &'static str| {
            let folders = self.manifest.ancestors().skip(1);
            folders.map(move |folder| folder.join(name)).filter(|path| path.is_file())
        };
        found.extend(above("Cargo.toml"));
        found.extend(above("Cargo.lock").next());
        found.sort();
        found.dedup();
        found
    }

    /// When each file was last written, and how long it is. Files that are new beside the others count too.
    pub fn stamp(&self, sources: &[PathBuf]) -> Stamp {
        let mut files: Vec<PathBuf> = sources.iter().cloned().chain(self.manifests(sources)).collect();
        let is_code = |file: &&PathBuf| file.extension().is_some_and(|kind| kind == "rs");
        let mut folders: Vec<&Path> = sources.iter().filter(is_code).filter_map(|file| file.parent()).collect();
        folders.sort();
        folders.dedup();
        for folder in folders {
            let entries = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
            files.extend(entries.filter(|path| is_code(&path)));
        }
        files.sort();
        files.dedup();
        Stamp(files.into_iter().map(|path| (written(&path), path)).map(|(written, path)| (path, written)).collect())
    }

    /// The types of the code as it is now, and what the packages say of themselves: when that differs from what the
    /// running program was built from, no library of the code may be loaded into it.
    pub fn shape(&mut self, sources: &[PathBuf]) -> Shape {
        let code = |file: &&PathBuf| file.extension().is_some_and(|kind| kind == "rs");
        for file in sources.iter().filter(code) {
            let now = written(file);
            if self.read.get(file).is_none_or(|(then, _)| *then != now) {
                let text = fs::read_to_string(file).unwrap_or_default();
                self.read.insert(file.clone(), (now, Code::read(&self.short(file), &text)));
            }
        }
        self.read.retain(|file, _| sources.contains(file));
        let mut shape = Shape::of(self.read.values().map(|(_, code)| code));
        for file in self.manifests(sources) {
            shape.add(self.short(&file), &fs::read_to_string(&file).unwrap_or_default());
        }
        shape
    }

    /// The first file that was changed after the compiler had read it for the running program.
    pub fn changed_since_built(&self, sources: &[PathBuf]) -> Option<PathBuf> {
        let built = fs::metadata(&self.program).and_then(|program| program.modified()).ok()?;
        let profile =
            if self.is_example { self.program.parent() } else { Some(&*self.program) }.and_then(Path::parent)?;
        let is_newer = |file: &&PathBuf| {
            let read = read_at(profile, file).unwrap_or(built);
            fs::metadata(file).and_then(|file| file.modified()).is_ok_and(|written| written > read)
        };
        sources.iter().find(is_newer).cloned()
    }

    fn build(&self) -> Command {
        let mut command = Command::new(&self.cargo);
        command.args(["build", "--quiet", "--manifest-path"]).arg(&self.manifest).args(["--profile", &self.profile]);
        command.args([if self.is_example { "--example" } else { "--bin" }, &self.name]);
        if let Some(triple) = &self.triple {
            command.args(["--target", triple]);
        }
        command.args(env::var("ORGANZA_RELOAD_ARGS").unwrap_or_default().split_whitespace());
        command.stdin(std::process::Stdio::null());
        command
    }

    /// Builds the app as a library. Cargo prints what is wrong with the code. `Ok(false)` says that it did.
    pub fn build_library(&self) -> io::Result<bool> {
        let layer = self.layer()?;
        let mut command = self.build();
        command.arg("--target-dir").arg(self.folder());
        if let Some(next) = env::var_os("RUSTC_WRAPPER").filter(|next| !next.is_empty()) {
            command.env("ORGANZA_RELOAD_NEXT", next);
        }
        command.env("RUSTC_WRAPPER", layer).env("ORGANZA_RELOAD_CRATE", self.name.replace('-', "_"));
        Ok(command.status()?.success())
    }

    /// Copies the library that was built last to a name that none had before it, for the loader. Returns its number too.
    pub fn new_version(&mut self) -> io::Result<(PathBuf, u64)> {
        self.versions += 1;
        let folder = self.versions();
        fs::create_dir_all(&folder)?;
        let name = format!("{}-{}-{}{}", self.name, std::process::id(), self.versions, env::consts::DLL_SUFFIX);
        let version = folder.join(name);
        fs::copy(self.library(), &version)?;
        Ok((version, self.versions))
    }

    /// The program that Cargo calls in place of the compiler: see `layer.rs`. It is built when there is none of this text.
    fn layer(&self) -> io::Result<PathBuf> {
        const TEXT: &str = include_str!("layer.rs");
        let hash = TEXT
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
        let layer = self.folder().join(format!("layer-{hash:016x}{}", env::consts::EXE_SUFFIX));
        if layer.is_file() {
            return Ok(layer);
        }
        fs::create_dir_all(self.folder())?;
        // Another app of the same workspace may do the same just now, so each works under a name of its own.
        let own = self.folder().join(format!("layer-{}", std::process::id()));
        let (code, built) = (own.with_extension("rs"), own.with_extension("new"));
        fs::write(&code, TEXT)?;
        let beside = self.cargo.with_file_name(format!("rustc{}", env::consts::EXE_SUFFIX));
        let compiler = env::var_os("RUSTC").map(PathBuf::from).unwrap_or(beside);
        let compiler = if compiler.is_file() { compiler } else { "rustc".into() };
        let mut command = Command::new(compiler);
        command.args(["--edition", "2024", "--crate-name", "layer", "-O", "-o"]).arg(&built).arg(&code);
        let done = command.stdin(std::process::Stdio::null()).status()?;
        let _ = fs::remove_file(&code);
        if !done.success() {
            return Err(io::Error::other("the compiler could not build the small program that it is called through"));
        }
        fs::rename(built, &layer)?;
        Ok(layer)
    }

    /// Builds the program itself, for a change that no library can bring.
    pub fn build_program(&self) -> io::Result<bool> {
        #[cfg(windows)]
        self.make_way()?;
        Ok(self.build().arg("--target-dir").arg(&self.target).status()?.success())
    }

    /// Windows does not write over a program that runs, but it renames one. A copy takes its place, for Cargo to compare
    /// with the code. The program has two names, that where the compiler put it and that where the user finds it.
    #[cfg(windows)]
    fn make_way(&self) -> io::Result<()> {
        fs::create_dir_all(self.versions())?;
        let entries = |folder: PathBuf| fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
        let folder = self.program.parent().unwrap_or(&self.program);
        let profile = if self.is_example { folder.parent().unwrap_or(folder) } else { folder };
        let packages = entries(profile.join("build")).flat_map(entries).map(|unit| unit.join("out"));
        let names = [self.name.clone(), self.name.replace('-', "_")];
        let is_ours = |path: &PathBuf| {
            let name = path.file_stem().map(|name| name.to_string_lossy());
            let is_named = name.is_some_and(|name| names.iter().any(|ours| name.starts_with(&**ours)));
            is_named && path.extension().is_some_and(|kind| kind == "exe")
        };
        let folders = packages.chain([folder.into(), profile.join("deps")]);
        // After a build that failed there are old ones already, and this program runs from one of them.
        let names = (0..).map(|number| self.versions().join(format!("{}-{number}.old", std::process::id())));
        let free = names.filter(|old| !old.exists());
        for (path, old) in folders.flat_map(entries).filter(is_ours).zip(free) {
            fs::rename(&path, &old)?;
            fs::copy(&old, &path)?;
        }
        Ok(())
    }

    /// Starts the program again in the place of this one. It returns only when that did not work.
    pub fn restart(&self) -> io::Error {
        let mut command = Command::new(&self.program);
        command.args(env::args_os().skip(1)).env(AGAIN, "1");
        #[cfg(unix)]
        return std::os::unix::process::CommandExt::exec(&mut command);
        #[cfg(windows)]
        match command.spawn() {
            Ok(_) => std::process::exit(0),
            Err(error) => error,
        }
    }

    /// The name of a file as the user writes it.
    pub fn short(&self, file: &Path) -> String {
        let package = self.manifest.parent().unwrap_or(Path::new(""));
        file.strip_prefix(package).unwrap_or(file).display().to_string()
    }
}

/// The files in one of Cargo's notes, `what was built: file file`, where a space in a name has a `\` before it.
fn noted(note: &str) -> Vec<PathBuf> {
    let files = note.lines().find_map(|line| line.split_once(": ")).map_or("", |(_, files)| files);
    let whole = files.replace("\\ ", "\0");
    whole.split(' ').filter(|file| !file.is_empty()).map(|file| file.replace('\0', " ").into()).collect()
}

/// The folder of the package that has the file.
fn package(file: &Path) -> Option<&Path> {
    file.ancestors().skip(1).find(|folder| folder.join("Cargo.toml").is_file())
}

/// When the compiler began to read the file, for what is in Cargo's folder of the profile. Cargo keeps that for each
/// thing it built, beside a list of the files. A Cargo that keeps it elsewhere gives `None`.
fn read_at(profile: &Path, file: &Path) -> Option<SystemTime> {
    let package = package(file)?;
    let manifest = fs::read_to_string(package.join("Cargo.toml")).ok()?;
    let name = manifest.lines().find_map(|line| line.strip_prefix("name")?.trim_start().strip_prefix('='))?;
    let name = name.trim().trim_matches('"');
    let relative = file.strip_prefix(package).ok()?.to_str()?;
    let entries = |folder: PathBuf| fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    let is_of_package = |folder: &PathBuf| {
        let folder = folder.file_name().and_then(|folder| folder.to_str()).and_then(|folder| folder.rsplit_once('-'));
        folder.is_some_and(|(package, _)| package == name)
    };
    let older = entries(profile.join(".fingerprint")).filter(is_of_package);
    let newer = entries(profile.join("build").join(name)).map(|unit| unit.join("fingerprint"));
    let has_file = |unit: &PathBuf| {
        entries(unit.clone()).any(|note| {
            let is_note = note.file_name().is_some_and(|name| name.to_string_lossy().starts_with("dep-"));
            is_note && contains(&note, relative.as_bytes())
        })
    };
    let time = |unit: PathBuf| fs::metadata(unit.join("invoked.timestamp")).and_then(|note| note.modified()).ok();
    older.chain(newer).filter(has_file).filter_map(time).max()
}

fn contains(file: &Path, what: &[u8]) -> bool {
    let mut bytes = Vec::new();
    let read = fs::File::open(file).and_then(|mut file| file.read_to_end(&mut bytes));
    read.is_ok() && bytes.windows(what.len().max(1)).any(|part| part == what)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_of_cargo_names_files_with_spaces() {
        let note = "/a\\ b/target/debug/app: /a\\ b/src/main.rs /a\\ b/src/page.rs C:\\c\\d.rs\n";
        assert_eq!(noted(note), ["/a b/src/main.rs", "/a b/src/page.rs", "C:\\c\\d.rs"].map(PathBuf::from));
        assert_eq!(noted("C:\\t\\app.exe: C:\\c\\d.rs\n"), [PathBuf::from("C:\\c\\d.rs")]);
        assert!(noted("").is_empty());
    }
}
