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
//! Nothing is built and the Rust of every part is called in three cases: when
//! `INUIT_INAUGURATION` is `off`, when the compiler is not found, and when it
//! has no static library for the target. A file is left out on its own when the
//! compiler cannot build it. The build says which way it built, and writes the
//! same to `inauguration.json` in the folder of the build.
//!
//! A file may import another with `import "./name.in";`. The compiler then
//! puts the functions of both into the library of the first, and the
//! configuration is set for the file and for every file it holds, directly or
//! through another. A file that another file imports is not linked on its own,
//! because the programs link the libraries together and the functions of all of
//! them need different names.
//!
//! A file that uses the type `f32` needs a compiler that has it. Whether a
//! file uses it is read from its code and not from its comments. Inauguration
//! `0.9.322` has it not: the first that has it is on the branch
//! `inuit-compiler-f32-c-abi` of Inauguration. A compiler that cannot read the
//! type passes such a file over, with a message, and compiles the others.
//!
//! For a target of Apple the compiler writes an archive. For an ELF target,
//! such as Linux and the guest, it writes one relocatable object under the
//! name of the library. That object is put into an archive with a table of its
//! symbols here, which is what a linker reads as a library.
//!
//! The configuration `inauguration_bytes` is set when a linked library calls
//! `load8` or `store8`, which the binding then lends it.

use std::{
    env,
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
    bindings(&crate_dir, &out);

    let sources = names(&root.join("inaug"), "in");
    let imported: Vec<String> = sources
        .iter()
        .flat_map(|source| imports(&text_of(&root, source)))
        .collect();
    println!("cargo::rustc-check-cfg=cfg(inauguration_bytes)");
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

/// The path of Inauguration's compiler, or `None`. It is `in` in a folder of
/// the PATH, or in `~/.cargo/bin`.
fn compiler() -> Option<PathBuf> {
    let name = format!("in{}", env::consts::EXE_SUFFIX);
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .find_map(|folder| {
            let file = folder.join(&name);
            file.is_file().then_some(file)
        })
        .or_else(|| {
            let file = PathBuf::from(env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"))?)
                .join(".cargo/bin")
                .join(name);
            file.is_file().then_some(file)
        })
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
    // A file that uses the type `f32` says whether the compiler has it.
    let has = probe(
        compiler,
        target,
        &room,
        "fn probe(value: f32) -> f32 {\n  return value;\n}\n",
    )
    .is_ok();
    for source in sources {
        if imported.contains(source) {
            continue;
        }
        let text = text_of(root, source);
        if !has && uses_f32(&text) {
            built.passed.push((
                source.clone(),
                "it needs a compiler that has the type f32, and this one has it not".to_owned(),
            ));
            continue;
        }
        // A library that is not built leaves nothing behind for a program to link.
        let fresh = room.join(format!("libinuit-{source}.a"));
        let built_ok = compile(compiler, &room.join(format!("{source}.in")), target, &fresh)
            .and_then(|()| archive(&fresh));
        match built_ok {
            Ok(()) => keep(&fresh, &out.join(format!("libinuit-{source}.a"))),
            Err(reason) => {
                built.passed.push((source.clone(), reason));
                continue;
            }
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
        built.rust = Some("Inauguration's compiler could not build any file of inaug/".to_owned());
        return;
    }
    println!("cargo::rustc-link-search=native={}", out.display());
    for file in &built.files {
        println!("cargo::rustc-cfg=inauguration_{}", file.replace('-', "_"));
    }
    for library in &built.libraries {
        println!("cargo::rustc-link-lib=static=inuit-{library}");
    }
    if built
        .files
        .iter()
        .any(|file| calls_bytes(&text_of(root, file)))
    {
        println!("cargo::rustc-cfg=inauguration_bytes");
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
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if output.status.success() && text.contains("\"success\": true") && library.is_file() {
        return Ok(());
    }
    let _ = fs::remove_file(library);
    Err(reason(&text))
}

/// Why the compiler did not build a file, from what it says in JSON: its
/// reason, which begins with its code.
fn reason(text: &str) -> String {
    for key in ["reason", "error"] {
        let Some(rest) = text.split(&format!("\"{key}\": \"")).nth(1) else {
            continue;
        };
        let value: String = rest.chars().take_while(|c| *c != '"').collect();
        if !value.is_empty() {
            return value;
        }
    }
    text.chars()
        .filter(|c| !c.is_ascii_whitespace())
        .take(200)
        .collect()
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
/// keeps its date, so that nothing that uses it is built again.
fn keep(fresh: &Path, library: &Path) {
    match (fs::read(fresh), fs::read(library)) {
        (Ok(new), Ok(old)) if new == old => {
            let _ = fs::remove_file(fresh);
        }
        _ => {
            let _ = fs::rename(fresh, library);
        }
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

/// True when the code of a file of Inauguration names the type `f32`. What
/// follows `//` on a line is a comment and is not code.
fn uses_f32(text: &str) -> bool {
    text.lines().any(|line| {
        line.split("//")
            .next()
            .unwrap_or_default()
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|word| word == "f32")
    })
}

/// True when the code of a file of Inauguration calls `load8` or `store8`.
fn calls_bytes(text: &str) -> bool {
    text.lines().any(|line| {
        let code = line.split("//").next().unwrap_or_default();
        code.contains("load8(") || code.contains("store8(")
    })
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
