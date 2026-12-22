//! Builds the files of `inaug/` with Inauguration's compiler and links them
//! when the compiler is found.
//!
//! When `in` is on the PATH or in `~/.cargo/bin`, this script compiles each
//! file of `inaug/` that no other file imports, for the target cargo builds,
//! into a static library in the folder of the build, and links it. A file
//! `inaug/<name>.in` gives the library `inuit-<name>` and the configuration
//! `inauguration_<name>`, where `_` takes the place of every `-`. The binding
//! of a library is `src/<name>.rs`, with the same rule for its name. This
//! script writes the list of the bindings into the folder of the build, and
//! each entry names its file, so a new binding needs no change to any other
//! file.
//!
//! Nothing is built and the Rust of every part is called in four cases: when
//! `INUIT_INAUGURATION` is `off`, when the compiler is not found, when it has
//! no static library for the target, and when it is not of the generation the
//! files need. A file is left out on its own when the compiler cannot build it,
//! or when the object it wrote for a target of ELF defines none of the
//! functions that the binding of the file declares, as a compiler for
//! `x86_64-unknown-linux-gnu` once did. The build says which way it built, and
//! writes the same to `inauguration.json` in the folder of the build.
//!
//! A file may import another with `import "./name.in";`. The compiler then
//! puts the functions of both into the library of the first, and the
//! configuration is set for the file and for every file it holds, directly or
//! through another. A file that another file imports is not linked on its own,
//! because the programs link the libraries together and the functions of all of
//! them need different names.
//!
//! The files need a compiler of the generation that has the type `f32`; the
//! first of it is the revision `0ed6b598` of Inauguration. Such a compiler also
//! loads and stores one byte on the Mac, writes a relocation for each call
//! from one function to another, and keeps the first argument of a call whose
//! second argument is a call. A small file that uses the type says whether the
//! compiler is of that generation. The release `0.9.322` is not, and builds
//! nothing. A compiler is told apart by its revision and not by the number it
//! gives of itself.
//!
//! For a target of Apple the compiler writes an archive. For an ELF target,
//! such as Linux and the guest, it writes one relocatable object under the
//! name of the library. That object is put into an archive with a table of its
//! symbols here, which is what a linker reads as a library.

use std::{
    env,
    ffi::OsStr,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    let crate_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let root = crate_dir.join("../..");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let target = env::var("TARGET").or_else(|_| env::var("HOST")).unwrap();
    println!("cargo::rerun-if-changed=build.rs");
    for watched in [root.join("inaug"), crate_dir.join("src")] {
        println!("cargo::rerun-if-changed={}", watched.display());
    }
    // The compiler is looked for on the PATH and in the folder of cargo, so a
    // change to either can change what this script builds.
    for name in ["INUIT_INAUGURATION", "PATH", "HOME", "USERPROFILE"] {
        println!("cargo::rerun-if-env-changed={name}");
    }
    // A compiler installed after a build that found none does not change the
    // PATH. So every place it is looked for is watched, also while nothing is
    // there: cargo runs this script again when the file appears.
    for candidate in candidates() {
        println!("cargo::rerun-if-changed={}", candidate.display());
    }
    bindings(&crate_dir, &out);

    let sources = names(&root.join("inaug"), "in");
    let imported: Vec<String> = sources
        .iter()
        .flat_map(|source| imports(&text_of(&root, source)))
        .collect();
    for source in &sources {
        println!(
            "cargo::rustc-check-cfg=cfg(inauguration_{})",
            source.replace('-', "_")
        );
    }

    let mut built = Built {
        target: target.clone(),
        compiler: None,
        libraries: Vec::new(),
        files: Vec::new(),
        passed: Vec::new(),
        rust: None,
    };
    if env::var_os("INUIT_INAUGURATION").is_some_and(|value| *value == *"off") {
        built.rust = Some("INUIT_INAUGURATION is off".to_owned());
    } else if let Some(compiler) = compiler() {
        // A compiler installed again in the same place builds everything again.
        println!("cargo::rerun-if-changed={}", compiler.display());
        built.compiler = Some((compiler.clone(), version(&compiler)));
        build(
            &root, &out, &target, &compiler, &sources, &imported, &mut built,
        );
    } else {
        built.rust = Some(
            "Inauguration's compiler `in` was not found on the PATH or in ~/.cargo/bin".to_owned(),
        );
    }
    built.say(&out);
}

/// The list of the bindings, which `src/lib.rs` includes.
fn bindings(crate_dir: &Path, out: &Path) {
    let mut list = String::new();
    for binding in names(&crate_dir.join("src"), "rs")
        .into_iter()
        .filter(|name| name != "lib")
    {
        let module = binding.replace('-', "_");
        // The list is included from another folder, so each module names its file.
        let file = crate_dir
            .join(format!("src/{binding}.rs"))
            .display()
            .to_string()
            .replace('\\', "\\\\");
        writeln!(list, "#[path = \"{file}\"] mod {module};").unwrap();
        writeln!(list, "pub use {module}::*;").unwrap();
    }
    fs::write(out.join("bindings.rs"), list).unwrap();
}

/// What this script built, which it says at the end.
struct Built {
    target: String,
    /// The compiler and what it says of itself.
    compiler: Option<(PathBuf, String)>,
    /// The files whose library is linked.
    libraries: Vec<String>,
    /// Every file whose functions are in a linked library, and whose
    /// configuration is set.
    files: Vec<String>,
    /// The files the compiler could not build, and why.
    passed: Vec<(String, String)>,
    /// Why nothing is built and the Rust is called.
    rust: Option<String>,
}

impl Built {
    /// Says which way was built, to the build and to `inauguration.json`.
    fn say(&self, out: &Path) {
        let message = match &self.rust {
            Some(why) => {
                format!("inuit: {why}: nothing of inaug/ is built and Inuit draws with the Rust.")
            }
            None => {
                let mut message = format!(
                    "inuit: the build of inuit-inaug linked {} files of inaug/ in {} libraries, which {} built for {}",
                    self.files.len(),
                    self.libraries.len(),
                    self.compiler.as_ref().map_or(
                        "Inauguration's compiler".to_owned(),
                        |(_, version)| format!("Inauguration's compiler {version}")
                    ),
                    self.target
                );
                if self.passed.is_empty() {
                    message.push('.');
                } else {
                    let _ = write!(
                        message,
                        ". Passed over: {}.",
                        self.passed
                            .iter()
                            .map(|(name, reason)| format!("{name}.in ({reason})"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                message
            }
        };
        println!("cargo::warning={message}");
        println!("{message}");
        let list = |names: &[String]| {
            format!(
                "[{}]",
                names
                    .iter()
                    .map(|name| quoted(name))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let mut json = format!(
            "{{\n  \"way\": {},\n",
            quoted(if self.rust.is_some() {
                "rust"
            } else {
                "inauguration"
            })
        );
        if let Some(why) = &self.rust {
            let _ = write!(json, "  \"reason\": {},\n", quoted(why));
        }
        if let Some((path, version)) = &self.compiler {
            let _ = write!(
                json,
                "  \"compiler\": {},\n  \"path\": {},\n",
                quoted(version),
                quoted(&path.display().to_string())
            );
        }
        let _ = writeln!(
            json,
            "  \"target\": {},\n  \"files\": {},\n  \"libraries\": {},\n  \"passed_over\": {{{}}}\n}}",
            quoted(&self.target),
            list(&self.files),
            list(&self.libraries),
            self.passed
                .iter()
                .map(|(name, reason)| format!("{}: {}", quoted(name), quoted(reason)))
                .collect::<Vec<_>>()
                .join(", ")
        );
        fs::write(out.join("inauguration.json"), json).unwrap();
    }
}

/// A string of JSON.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Every place Inauguration's compiler is looked for: `in` in each folder of
/// the PATH, and in `~/.cargo/bin`. A place where nothing is there is kept.
fn candidates() -> Vec<PathBuf> {
    candidates_of(env::var_os("PATH").as_deref(), env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")).as_deref())
}

/// The places of [`candidates`] for a PATH and a home folder.
fn candidates_of(path: Option<&OsStr>, home: Option<&OsStr>) -> Vec<PathBuf> {
    let name = format!("in{}", env::consts::EXE_SUFFIX);
    let on_path = path.into_iter().flat_map(|path| env::split_paths(path)).map(|folder| folder.join(&name));
    let cargo_bin = home.map(|home| PathBuf::from(home).join(".cargo/bin").join(&name));
    on_path.chain(cargo_bin).collect()
}

/// The path of Inauguration's compiler, or `None`: the first place that has
/// `in`, as [`candidates`] lists them.
fn compiler() -> Option<PathBuf> {
    candidates().into_iter().find(|file| file.is_file())
}

/// What the compiler says of itself, as `in --version` gives it.
fn version(compiler: &Path) -> String {
    Command::new(compiler)
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map_or_else(
            || "a compiler that says nothing of itself".to_owned(),
            |output| String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        )
}

/// Compiles the files that nothing imports and links them.
fn build(
    root: &Path,
    out: &Path,
    target: &str,
    compiler: &Path,
    sources: &[String],
    imported: &[String],
    built: &mut Built,
) {
    let room = out.join("building");
    let _ = fs::remove_dir_all(&room);
    fs::create_dir_all(&room).unwrap();
    // The compiler keeps a cache in a folder `target` of its own, beside what
    // it compiles. Every file of `inaug/` is copied into the room, so that
    // nothing is written beside the sources and an import still finds its file.
    for source in sources {
        fs::copy(
            root.join(format!("inaug/{source}.in")),
            room.join(format!("{source}.in")),
        )
        .unwrap();
    }
    // A plain file says whether the compiler has a static library for the target.
    if let Err(reason) = probe(
        compiler,
        target,
        &room,
        "fn probe() -> Int {\n  return 1;\n}\n",
    ) {
        if reason.starts_with("native-target-not-implemented") {
            let _ = fs::remove_dir_all(&room);
            built.rust = Some(format!(
                "Inauguration's compiler has no static library for {target}: {reason}"
            ));
            return;
        }
    }
    // A file that uses the type `f32` says whether the compiler is of the
    // generation the files need.
    if let Err(reason) = probe(
        compiler,
        target,
        &room,
        "fn probe(value: f32) -> f32 {\n  return value;\n}\n",
    ) {
        let _ = fs::remove_dir_all(&room);
        built.rust = Some(if lacks_type(&reason) {
            format!(
                "Inauguration's compiler has not the type f32, which the files of inaug/ need. The first with it is the revision 0ed6b598 of Inauguration: {reason}"
            )
        } else {
            format!(
                "Inauguration's compiler could not build the small file that uses the type f32, which the files of inaug/ need: {reason}"
            )
        });
        return;
    }
    for source in sources {
        if imported.contains(source) {
            continue;
        }
        // A library that is not built leaves nothing behind for a program to link.
        let fresh = room.join(format!("libinuit-{source}.a"));
        let built_ok = compile(compiler, &room.join(format!("{source}.in")), target, &fresh)
            .and_then(|()| exports(&fresh, &declared(root, source)))
            .and_then(|()| archive(&fresh))
            .and_then(|()| keep(&fresh, &out.join(format!("libinuit-{source}.a"))));
        if let Err(reason) = built_ok {
            built.passed.push((source.clone(), reason));
            continue;
        }
        built.libraries.push(source.clone());
        for file in held_by(root, source) {
            if !built.files.contains(&file) {
                built.files.push(file);
            }
        }
    }
    let _ = fs::remove_dir_all(&room);
    if built.libraries.is_empty() {
        built.rust = Some(format!(
            "Inauguration's compiler made a library of no file of inaug/{}",
            why_not(&built.passed)
        ));
        return;
    }
    println!("cargo::rustc-link-search=native={}", out.display());
    for file in &built.files {
        println!("cargo::rustc-cfg=inauguration_{}", file.replace('-', "_"));
    }
    for library in &built.libraries {
        println!("cargo::rustc-link-lib=static=inuit-{library}");
    }
}

/// Why the compiler made a library of no file: the first reasons it gave, each
/// beside its file, and how many more there are.
fn why_not(passed: &[(String, String)]) -> String {
    let first: Vec<String> = passed
        .iter()
        .take(3)
        .map(|(source, reason)| format!("{source}.in: {reason}"))
        .collect();
    let more = passed.len().saturating_sub(first.len());
    match (first.is_empty(), more) {
        (true, _) => String::new(),
        (false, 0) => format!(": {}", first.join("; ")),
        (false, more) => format!(": {}; and {more} more", first.join("; ")),
    }
}

/// The functions that the bindings of the files a library holds declare, which
/// are the ones Rust calls.
fn declared(root: &Path, source: &str) -> Vec<String> {
    let mut names = Vec::new();
    for file in held_by(root, source) {
        let Ok(binding) = fs::read_to_string(root.join(format!("crates/inuit-inaug/src/{file}.rs"))) else {
            continue;
        };
        names.extend(
            binding
                .split("#[link_name = \"")
                .skip(1)
                .map(|rest| rest.split('"').next().unwrap_or_default().to_owned()),
        );
    }
    names
}

/// Checks that the object the compiler wrote for a target of ELF defines, as a
/// global symbol, every function in `wanted`. A program can then call each of
/// them through the binding. For `x86_64-unknown-linux-gnu` the compiler at
/// `60f62d6d` wrote an object whose only global symbol is `main`: a program
/// that linked its library could call none of its functions. Gives the first
/// one that is missing. An archive, which is what the compiler writes for a
/// target of Apple, is not read here.
fn exports(library: &Path, wanted: &[String]) -> Result<(), String> {
    let object = fs::read(library).map_err(|error| format!("its library could not be read: {error}"))?;
    if wanted.is_empty() || object.starts_with(b"!<arch>\n") {
        return Ok(());
    }
    let Some(symbols) = elf::symbols(&object) else {
        return Ok(());
    };
    match wanted.iter().find(|name| !symbols.contains(name)) {
        Some(name) => Err(format!(
            "the compiler wrote an object that does not define {name} as a global symbol, so a program could call none of its functions"
        )),
        None => Ok(()),
    }
}

/// Compiles a file of Inauguration into a static library for a target, with
/// the flags of a lean build. The compiler runs in the folder of `library`,
/// where its cache stays.
fn compile(compiler: &Path, source: &Path, target: &str, library: &Path) -> Result<(), String> {
    let output = Command::new(compiler)
        .current_dir(library.parent().unwrap())
        .args(["compile", "--path"])
        .arg(source)
        .args(["--target", "native", "--target-triple"])
        .arg(target)
        .args(["--linkage", "static-lib", "--profile", "lean", "--out"])
        .arg(library)
        .arg("--json")
        .output()
        .map_err(|error| format!("its compiler could not be run: {error}"))?;
    let said = Said::read(&output.stdout, &output.stderr);
    if output.status.success() && said.success && library.is_file() {
        return Ok(());
    }
    let _ = fs::remove_file(library);
    Err(said.reason())
}

/// What the compiler said of one build, as `in compile --json` writes it.
#[derive(Default)]
struct Said {
    /// True when the compiler says it built the file.
    success: bool,
    /// Its reason, which begins with its code when it refused.
    reason: Option<String>,
    /// The error it tells of.
    error: Option<String>,
    /// All that the compiler wrote.
    written: String,
}

impl Said {
    /// Reads what the compiler wrote on either stream. The members of each
    /// object of JSON that is there are read, whatever the spaces between
    /// their parts, and what is not JSON says nothing.
    fn read(stdout: &[u8], stderr: &[u8]) -> Self {
        let mut said = Self {
            written: format!("{}{}", String::from_utf8_lossy(stdout), String::from_utf8_lossy(stderr)),
            ..Self::default()
        };
        for stream in [stdout, stderr] {
            for (name, value) in Json::members(stream) {
                match (name.as_str(), value) {
                    ("success", Value::Word(word)) => said.success |= word == "true",
                    ("reason", Value::Text(text)) => said.reason = said.reason.or(Some(text)),
                    ("error", Value::Text(text)) => said.error = said.error.or(Some(text)),
                    _ => {}
                }
            }
        }
        said
    }

    /// Why the compiler did not build a file: its reason, which begins with
    /// its code, or else its error. What it wrote when it says neither.
    fn reason(&self) -> String {
        self.reason.as_deref().or(self.error.as_deref()).map_or_else(
            || self.written.chars().filter(|c| !c.is_ascii_whitespace()).take(200).collect(),
            str::to_owned,
        )
    }
}

/// The value of a member of JSON: a string, a word such as `true`, `null` or a
/// number, or an object or an array, which is skipped.
enum Value {
    Text(String),
    Word(String),
    Nothing,
}

/// Reads the members of the objects of a text of JSON that lie inside no other.
struct Json<'a> {
    bytes: &'a [u8],
    at: usize,
    /// How many braces and brackets are open in what is being skipped.
    depth: usize,
}

impl<'a> Json<'a> {
    /// Every member of every outermost object of `bytes`, with its value.
    fn members(bytes: &'a [u8]) -> Vec<(String, Value)> {
        let mut this = Self { bytes, at: 0, depth: 0 };
        let mut members = Vec::new();
        while this.at < this.bytes.len() {
            if this.take(b'{') {
                members.extend(this.object());
            } else {
                this.at += 1;
            }
        }
        members
    }

    /// The members of an object whose opening brace has been read, up to its
    /// closing brace.
    fn object(&mut self) -> Vec<(String, Value)> {
        let mut members = Vec::new();
        loop {
            self.spaces();
            let Some(name) = self.string() else { break };
            self.spaces();
            if !self.take(b':') {
                break;
            }
            self.spaces();
            members.push((name, self.value()));
            self.spaces();
            if !self.take(b',') {
                break;
            }
        }
        members
    }

    /// Skips the spaces, and gives the value: a string as it is written, a
    /// bare word as it stands, and nothing for an object or an array.
    fn value(&mut self) -> Value {
        match self.peek() {
            Some(b'"') => self.string().map_or(Value::Nothing, Value::Text),
            Some(b'{') | Some(b'[') => {
                self.skip();
                Value::Nothing
            }
            _ => {
                let start = self.at;
                while self.at < self.bytes.len() && !matches!(self.bytes[self.at], b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r') {
                    self.at += 1;
                }
                Value::Word(String::from_utf8_lossy(&self.bytes[start..self.at]).into_owned())
            }
        }
    }

    /// Skips an object or an array with all that is in it.
    fn skip(&mut self) {
        self.depth = 0;
        while let Some(byte) = self.next() {
            match byte {
                b'"' => {
                    self.at -= 1;
                    let _ = self.string();
                }
                b'{' | b'[' => self.depth += 1,
                b'}' | b']' => {
                    if self.depth <= 1 {
                        return;
                    }
                    self.depth -= 1;
                }
                _ => {}
            }
        }
    }

    fn spaces(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.at += 1;
        Some(byte)
    }

    fn take(&mut self, wanted: u8) -> bool {
        if self.peek() == Some(wanted) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    /// The string at the opening quote, with its escapes read.
    fn string(&mut self) -> Option<String> {
        if !self.take(b'"') {
            return None;
        }
        let mut text = Vec::new();
        while let Some(byte) = self.next() {
            match byte {
                b'"' => return Some(String::from_utf8_lossy(&text).into_owned()),
                b'\\' => match self.next() {
                    Some(b'b') => text.push(8),
                    Some(b'f') => text.push(12),
                    Some(b'n') => text.push(b'\n'),
                    Some(b'r') => text.push(b'\r'),
                    Some(b't') => text.push(b'\t'),
                    Some(b'u') => {
                        if let Some(character) = self.unicode() {
                            let mut bytes = [0u8; 4];
                            text.extend_from_slice(character.encode_utf8(&mut bytes).as_bytes());
                        }
                    }
                    Some(other) => text.push(other),
                    None => {}
                },
                other => text.push(other),
            }
        }
        None
    }

    /// Four digits of a escape `\\u`, with the four that follow a surrogate.
    fn unicode(&mut self) -> Option<char> {
        let first = self.hex()?;
        if !(0xd800..0xdc00).contains(&first) {
            return char::from_u32(first);
        }
        if self.take(b'\\') && self.take(b'u') {
            let second = self.hex()?;
            if (0xdc00..0xe000).contains(&second) {
                return char::from_u32(0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00));
            }
        }
        None
    }

    /// A number of four digits of sixteen.
    fn hex(&mut self) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..4 {
            value = value * 16 + (self.next()? as char).to_digit(16)?;
        }
        Some(value)
    }
}

/// True when the compiler refused a file because it has not the type `f32`.
fn lacks_type(reason: &str) -> bool {
    reason.contains("unknown type")
}


/// Compiles a small file of `text`, which says what the compiler can do. The
/// file and its library are removed afterwards.
fn probe(compiler: &Path, target: &str, room: &Path, text: &str) -> Result<(), String> {
    let source = room.join("probe.in");
    fs::write(&source, text).unwrap();
    let library = room.join("probe.a");
    let _ = fs::remove_file(&library);
    let answer = compile(compiler, &source, target, &library);
    let _ = fs::remove_file(&source);
    let _ = fs::remove_file(&library);
    let _ = fs::remove_file(room.join("probe.abi.json"));
    answer
}

/// Replaces `library` by `fresh` when they differ. A library that is the same
/// keeps its date, so that nothing that uses it is built again. Gives why the
/// new library could not be put in place: an older one must not be linked in
/// its stead.
fn keep(fresh: &Path, library: &Path) -> Result<(), String> {
    match (fs::read(fresh), fs::read(library)) {
        (Ok(new), Ok(old)) if new == old => {
            let _ = fs::remove_file(fresh);
            Ok(())
        }
        _ => fs::rename(fresh, library)
            .map_err(|error| format!("its new library could not be put in place: {error}")),
    }
}

/// Puts the object the compiler wrote under the name of `library` into an
/// archive, when it is not one already.
fn archive(library: &Path) -> Result<(), String> {
    let object =
        fs::read(library).map_err(|error| format!("its library could not be read: {error}"))?;
    if object.starts_with(b"!<arch>\n") {
        return Ok(());
    }
    let Some(symbols) = elf::symbols(&object) else {
        return Err(
            "the compiler made a file that is neither an archive nor an ELF object".to_owned(),
        );
    };
    let name = library.file_name().unwrap().to_string_lossy();
    let name = format!(
        "{}.o",
        name.trim_start_matches("libinuit-").trim_end_matches(".a")
    );
    fs::write(library, elf::archive(&name, &object, &symbols))
        .map_err(|error| format!("its archive could not be written: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small ELF object of 64 bits that defines `globals` and `locals`, each
    /// in the section `.text`, and leaves `outside` to another object.
    fn object(globals: &[&str], locals: &[&str], outside: &[&str]) -> Vec<u8> {
        let mut strings = b"\0".to_vec();
        let mut places = Vec::new();
        for name in globals.iter().chain(locals).chain(outside) {
            places.push((strings.len(), strings.len() + name.len()));
            strings.extend_from_slice(name.as_bytes());
            strings.push(0);
        }
        let mut table = vec![0u8; 24];
        for (at, (binding, defined)) in places
            .iter()
            .zip(globals.iter().map(|_| (1u8, 1u16)).chain(locals.iter().map(|_| (0u8, 1u16))).chain(outside.iter().map(|_| (1u8, 0u16))))
        {
            table.extend((at.0 as u32).to_le_bytes());
            table.push(binding << 4);
            table.push(0);
            table.extend(defined.to_le_bytes());
            table.extend(0u64.to_le_bytes());
            table.extend(0u64.to_le_bytes());
        }
        let table_at = 64;
        let strings_at = table_at + table.len();
        let headers_at = strings_at + strings.len();
        let (table_len, strings_len) = (table.len(), strings.len());
        let mut bytes = vec![0u8; table_at];
        // The header of the file: what it is, a relocatable object of x86_64, and where the headers of the sections lie.
        bytes[..16].copy_from_slice(b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0");
        bytes[16..18].copy_from_slice(&1u16.to_le_bytes());
        bytes[18..20].copy_from_slice(&62u16.to_le_bytes());
        bytes[20..24].copy_from_slice(&1u32.to_le_bytes());
        bytes[52..54].copy_from_slice(&64u16.to_le_bytes());
        bytes[58..60].copy_from_slice(&64u16.to_le_bytes());
        bytes[60..62].copy_from_slice(&3u16.to_le_bytes());
        bytes[40..48].copy_from_slice(&(headers_at as u64).to_le_bytes());
        bytes.extend(table);
        bytes.extend(strings);
        // A header of a section: its name, its type, its flags, its address, its place, its size, the section of its names, its information, its alignment and the size of an entry.
        for header in [
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 2, 0, 0, table_at, table_len, 2, 1, 8, 24],
            [0, 3, 0, 0, strings_at, strings_len, 0, 0, 1, 0],
        ] {
            for (index, word) in header.iter().enumerate() {
                let width = [4, 4, 8, 8, 8, 8, 4, 4, 8, 8][index];
                bytes.extend_from_slice(&(*word as u64).to_le_bytes()[..width]);
            }
        }
        bytes
    }

    /// Writes `bytes` as a library in a folder of the temporary files.
    fn library(bytes: &[u8], name: &str) -> PathBuf {
        let folder = env::temp_dir().join("inuit-inaug-exports");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    /// A library is kept only when its object defines every function the binding declares.
    #[test]
    fn a_library_whose_object_lacks_a_declared_function_is_refused() {
        let wanted = ["inuit-paint-distance".to_owned(), "inuit-paint-coverage".to_owned()];
        let path = library(&object(&["inuit-paint-distance", "inuit-paint-coverage", "main"], &["paint-whole"], &["inuit-soft-add"]), "whole");
        exports(&path, &wanted).unwrap();
        // The object the compiler wrote for x86_64-unknown-linux-gnu: only `main` is global.
        let path = library(&object(&["main"], &["inuit-paint-distance"], &[]), "only-main");
        let refused = exports(&path, &wanted).unwrap_err();
        assert!(refused.contains("inuit-paint-distance"), "{refused}");
        assert!(!refused.contains("inuit-paint-coverage"), "{refused}");
        // A function defined in another object is not exported by this one.
        let path = library(&object(&["inuit-paint-distance"], &[], &["inuit-paint-coverage"]), "elsewhere");
        assert!(exports(&path, &wanted).is_err());
        // Nothing is asked of a library whose binding declares nothing, nor of an archive.
        let path = library(b"!<arch>\nnot read", "archive");
        exports(&path, &wanted).unwrap();
        let path = library(&object(&["main"], &[], &[]), "nothing-wanted");
        exports(&path, &[]).unwrap();
    }

    /// The reasons for the files that were passed over are said beside their files.
    #[test]
    fn why_no_library_was_made_is_said() {
        let passed = [("paint".to_owned(), "only main".to_owned()), ("soft".to_owned(), "only main".to_owned())];
        assert_eq!(why_not(&passed), ": paint.in: only main; soft.in: only main");
        let four = [("a".to_owned(), "x".to_owned()), ("b".to_owned(), "x".to_owned()), ("c".to_owned(), "x".to_owned()), ("d".to_owned(), "x".to_owned())];
        assert_eq!(why_not(&four), ": a.in: x; b.in: x; c.in: x; and 1 more");
        assert_eq!(why_not(&[]), "");
    }

    fn scratch(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("inuit-inaug-build-{name}"));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// The compiler is looked for in each folder of the PATH and then in the
    /// folder of cargo, and a place where nothing is there is kept.
    #[test]
    fn every_place_of_the_compiler_is_a_candidate() {
        let path = env::join_paths(["first", "second"]).unwrap();
        let found = candidates_of(Some(path.as_os_str()), Some(OsStr::new("/home/who")));
        let name = format!("in{}", env::consts::EXE_SUFFIX);
        assert_eq!(found, [PathBuf::from("first").join(&name), PathBuf::from("second").join(&name), PathBuf::from("/home/who/.cargo/bin").join(&name)]);
        assert_eq!(candidates_of(Some(path.as_os_str()), None).len(), 2, "without a home there is one place less");
        assert!(candidates_of(None, None).is_empty());
    }

    /// A message of JSON is read with or without a space after its colons.
    #[test]
    fn what_the_compiler_said_is_read_from_json() {
        assert!(Said::read(b"{\"success\":true}", b"").success, "a compact message says it built the file");
        assert!(Said::read(b"{\n  \"success\": true\n}\n", b"").success);
        let refused = Said::read(b"{\"success\":false,\"error\":\"unknown type in fn probe parameter value\"}", b"");
        assert!(!refused.success);
        assert_eq!(refused.reason(), "unknown type in fn probe parameter value");
        assert!(!Said::read(b"", b"in: .in: unknown type in fn probe parameter value\n").success, "what is not JSON says nothing");
    }

    /// Only the members of the outermost object are read, and a string is read with its escapes.
    #[test]
    fn only_the_outermost_members_are_read() {
        let text = b"{\"diagnostics\": [{\"success\": false, \"reason\": \"inside\"}], \"reason\": \"a quote: \\\" and a snowman: \\u2603 and an emoji: \\ud83e\\udde0\", \"success\": true, \"error\": null}";
        let said = Said::read(text, b"");
        assert!(said.success, "the one inside is not read");
        assert_eq!(said.reason().as_str(), "a quote: \" and a snowman: \u{2603} and an emoji: \u{1f9e0}");
        assert_eq!(said.error, None, "null is not a string");
        // Nothing is between the braces of a value that is an object or an array.
        let nested = Said::read(b"{\"success\": {\"x\": [1, 2, \"},\"]}, \"error\": \"after\"}", b"");
        assert!(!nested.success && nested.error.as_deref() == Some("after"));
        // A second object on the same stream is read too.
        assert!(Said::read(b"{\"success\": false} {\"success\": true}", b"").success);
    }

    /// A probe that failed for another reason does not say that the type is missing.
    #[test]
    fn a_probe_that_failed_for_another_reason_is_not_a_missing_type() {
        assert!(lacks_type("in: .in: unknown type in fn probe parameter value"));
        assert!(!lacks_type("native-target-not-implemented: target 'aarch64-apple-ios' with linkage 'staticlib' is not implemented by the owned backend"));
    }

    /// A library that cannot be put in place is reported, so that an older one is not linked.
    #[test]
    fn a_library_that_cannot_be_put_in_place_is_reported() {
        let folder = scratch("keep");
        let (fresh, library) = (folder.join("fresh.a"), folder.join("library.a"));
        fs::write(&fresh, b"new").unwrap();
        // A folder with a file in it stands where the library must go.
        fs::create_dir(&library).unwrap();
        fs::write(library.join("old.a"), b"old").unwrap();
        assert!(keep(&fresh, &library).is_err(), "nothing may say that the new library is in place");
        assert!(fresh.is_file());
        fs::remove_dir_all(&library).unwrap();
        fs::write(&library, b"old").unwrap();
        keep(&fresh, &library).unwrap();
        assert_eq!(fs::read(&library).unwrap(), b"new", "the new library is put in place");
        assert!(!fresh.exists());
        let again = folder.join("again.a");
        fs::write(&again, b"new").unwrap();
        keep(&again, &library).unwrap();
        assert!(!again.exists() && fs::read(&library).unwrap() == b"new", "a library that is the same keeps its date");
    }

    /// The functions that the bindings of the files a library holds declare are
    /// the ones asked of the object of the library.
    #[test]
    fn the_functions_the_bindings_declare_are_asked_of_the_object() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        // The library of paint.in holds six files, and their bindings declare these two.
        let paint = declared(&root, "paint");
        assert!(paint.contains(&"inuit-paint-distance".to_owned()) && paint.contains(&"inuit-soft-add".to_owned()), "{paint:?}");
        assert!(!declared(&root, "edit").contains(&"inuit-paint-distance".to_owned()));
    }
}

/// An ELF object that is little-endian and of 32 or 64 bits.
mod elf {
    /// The names of the global symbols the object defines.
    pub fn symbols(object: &[u8]) -> Option<Vec<String>> {
        let wide = match object.get(..6)? {
            [0x7f, b'E', b'L', b'F', 2, 1] => true,
            [0x7f, b'E', b'L', b'F', 1, 1] => false,
            _ => return None,
        };
        // A word of an address, a word of 32 bits and a word of 16 bits.
        let address = |at: usize| -> Option<usize> {
            if wide {
                Some(
                    u64::from_le_bytes(object.get(at..at.checked_add(8)?)?.try_into().ok()?)
                        as usize,
                )
            } else {
                Some(
                    u32::from_le_bytes(object.get(at..at.checked_add(4)?)?.try_into().ok()?)
                        as usize,
                )
            }
        };
        let word = |at: usize| -> Option<usize> {
            Some(u32::from_le_bytes(object.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
        };
        let half = |at: usize| -> Option<usize> {
            Some(u16::from_le_bytes(object.get(at..at.checked_add(2)?)?.try_into().ok()?) as usize)
        };
        // The place of the table of the headers of the sections, the size of one and how many there are.
        let (table, size, count) = if wide {
            (address(0x28)?, half(0x3a)?, half(0x3c)?)
        } else {
            (address(0x20)?, half(0x2e)?, half(0x30)?)
        };
        // Where a section lies, how long it is, and which section holds its names.
        let place = |header: usize| -> Option<(usize, usize, usize)> {
            if wide {
                Some((
                    address(header + 24)?,
                    address(header + 32)?,
                    word(header + 40)?,
                ))
            } else {
                Some((
                    address(header + 16)?,
                    address(header + 20)?,
                    word(header + 24)?,
                ))
            }
        };
        let mut symbols = Vec::new();
        for index in 0..count {
            let header = table.checked_add(index.checked_mul(size)?)?;
            // 2 is a table of symbols. Its names are in the section it names.
            if word(header + 4)? != 2 {
                continue;
            }
            let (offset, length, names) = place(header)?;
            let (start, _, _) = place(table.checked_add(names.checked_mul(size)?)?)?;
            let stride = if wide {
                address(header + 56)?
            } else {
                address(header + 36)?
            };
            for at in (offset..offset.checked_add(length)?).step_by(stride.max(1)) {
                // Where the name of the symbol lies, and the section that defines it.
                let (name, defined) = if wide {
                    (word(at)?, half(at + 6)?)
                } else {
                    (word(at)?, half(at + 14)?)
                };
                // 1 is a global symbol and 2 a weak one. A section of 0 says that the object does not define it.
                let binding = if wide {
                    object.get(at + 4)? >> 4
                } else {
                    object.get(at + 12)? >> 4
                };
                if name == 0 || defined == 0 || !matches!(binding, 1 | 2) {
                    continue;
                }
                let name = object
                    .get(start.checked_add(name)?..)?
                    .iter()
                    .take_while(|byte| **byte != 0)
                    .copied()
                    .collect::<Vec<u8>>();
                symbols.push(String::from_utf8_lossy(&name).into_owned());
            }
        }
        Some(symbols)
    }

    /// An archive in the format of GNU, which holds `object` as its member
    /// `name` and has a table of `symbols`.
    pub fn archive(name: &str, object: &[u8], symbols: &[String]) -> Vec<u8> {
        // The names of the members that are too long for their header.
        let strings: Vec<u8> = if name.len() < 16 {
            Vec::new()
        } else {
            format!("{name}/\n").into_bytes()
        };
        // The table of symbols: how many there are, where the member that defines each lies, and their names.
        let mut table = (symbols.len() as u32).to_be_bytes().to_vec();
        // Each entry of the table says where the member that defines the symbol lies.
        let member = 8
            + 60
            + even(
                4 + 4 * symbols.len() + symbols.iter().map(|name| name.len() + 1).sum::<usize>(),
            )
            + usize::from(!strings.is_empty()) * (60 + even(strings.len()));
        table.extend(std::iter::repeat_n((member as u32).to_be_bytes(), symbols.len()).flatten());
        for name in symbols {
            table.extend(name.as_bytes());
            table.push(0);
        }
        let mut archive = b"!<arch>\n".to_vec();
        archive.extend(header("/", &table, false));
        archive.extend(&table);
        archive.extend(pad(&table));
        if !strings.is_empty() {
            archive.extend(header("//", &strings, false));
            archive.extend(&strings);
            archive.extend(pad(&strings));
        }
        let member_name = if name.len() < 16 {
            format!("{name}/")
        } else {
            format!("/{}", strings.len() - name.len() - 2)
        };
        archive.extend(header(&member_name, object, true));
        archive.extend(object);
        archive.extend(pad(object));
        archive
    }

    /// True of a size that needs a byte of padding.
    fn even(size: usize) -> usize {
        size + size % 2
    }

    /// The byte that makes a member lie on an even address.
    fn pad(data: &[u8]) -> &'static [u8] {
        if data.len() % 2 == 1 { b"\n" } else { b"" }
    }

    /// The header of a member of an archive, of 60 bytes. Its date and its
    /// owner are 0, as an archiver writes them when the archive must be the
    /// same on every machine. A member that holds code has the mode 644.
    fn header(name: &str, data: &[u8], code: bool) -> Vec<u8> {
        let mode = if code { "644" } else { "0" };
        let mut header = format!(
            "{name:<16}0           0     0     {mode:<8}{:<10}`\n",
            data.len()
        )
        .into_bytes();
        header.truncate(60);
        header
    }
}

/// The text of a file of `inaug/`, or nothing when it cannot be read.
fn text_of(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(format!("inaug/{name}.in"))).unwrap_or_default()
}

/// The names of the files that a file of Inauguration imports, as in
/// `import "./name.in";`.
fn imports(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("import \"./")?
                .strip_suffix(".in\";")
        })
        .map(str::to_owned)
        .collect()
}

/// The files whose functions the library of a file of `inaug/` holds: the
/// file itself and every file it imports, directly or through another, each
/// once.
fn held_by(root: &Path, source: &str) -> Vec<String> {
    let mut files = vec![source.to_owned()];
    let mut at = 0;
    while at < files.len() {
        for imported in imports(&text_of(root, &files[at])) {
            if !files.contains(&imported) {
                files.push(imported);
            }
        }
        at += 1;
    }
    files
}

/// The names of the files of a folder that end in `extension`, without it, in
/// order.
fn names(folder: &Path, extension: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != extension) {
                return None;
            }
            Some(path.file_stem()?.to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    names
}
