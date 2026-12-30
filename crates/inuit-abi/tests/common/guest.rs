//! Run the same linked guest code and case file under QEMU or macOS arch.
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, fs, thread};

#[path = "../../../inuit-inaug/sources.rs"]
mod sources;

struct Temporary(PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn find(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let cargo = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    env::split_paths(&path)
        .chain(cargo)
        .map(|dir| dir.join(format!("{name}{}", env::consts::EXE_SUFFIX)))
        .find(|file| file.is_file())
        .map(|file| std::path::absolute(file).unwrap())
}

// Use files rather than pipes so a compiler diagnostic cannot block the child.
fn run(dir: &Path, cmd: &mut Command) -> (ExitStatus, String, String) {
    let stdout = dir.join("stdout");
    let stderr = dir.join("stderr");
    let mut child = cmd
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(fs::File::create(&stdout).unwrap())
        .stderr(fs::File::create(&stderr).unwrap())
        .spawn()
        .unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    let start = Instant::now();
    // The limit guards against a guest that never answers. A Mac that is busy
    // with other work takes twice as long over the largest comparison.
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() >= Duration::from_secs(180) {
            let _ = child.kill();
            child.wait().unwrap();
            panic!("timed out: {cmd:?}");
        }
        thread::sleep(Duration::from_millis(10));
    };
    let read = |path| String::from_utf8_lossy(&fs::read(path).unwrap()).into_owned();
    (status, read(stdout), read(stderr))
}

fn build(dir: &Path, cmd: &mut Command) {
    let (status, out, err) = run(dir, cmd);
    assert!(status.success(), "{cmd:?}: {status}\n{out}{err}");
}

fn guest_tools(dir: &Path) -> Option<(Command, PathBuf)> {
    // Use the compiler that owns the guest target, even if a host-only
    // distribution comes before rustup on PATH.
    for args in [&["rustc"][..], &["rustup", "run", "stable", "rustc"]] {
        let Some(tool) = find(args[0]) else { continue };
        let (status, lib, _) = run(
            dir,
            Command::new(&tool)
                .args(&args[1..])
                .args(["--print", "target-libdir"]),
        );
        let lld = Path::new(lib.trim())
            .join("../bin")
            .join(format!("rust-lld{}", env::consts::EXE_SUFFIX));
        let guest = Path::new(lib.trim()).join("../../x86_64-unknown-none/lib");
        if status.success() && lld.is_file() && guest.is_dir() {
            let mut rustc = Command::new(tool);
            rustc.args(&args[1..]);
            return Some((rustc, lld));
        }
    }
    None
}

fn clang(dir: &Path) -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return find("clang");
    }
    let developer = env::var_os("DEVELOPER_DIR")
        .unwrap_or_else(|| "/Applications/Xcode.app/Contents/Developer".into());
    let (status, path, _) = run(
        dir,
        Command::new(find("xcrun")?)
            .env("DEVELOPER_DIR", developer)
            .args(["--find", "clang"]),
    );
    status.success().then(|| PathBuf::from(path.trim()))
}

// The folder of OpenSSL that holds the library a QEMU names and cannot find:
// Homebrew may have linked QEMU to a folder that a newer version replaced.
fn openssl() -> Option<PathBuf> {
    for root in ["/opt/homebrew/opt", "/usr/local/opt"] {
        // A root that is not there is passed over: the other may hold OpenSSL.
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let lib = entry.path().join("lib");
            if entry.file_name().to_string_lossy().starts_with("openssl")
                && lib.join("libcrypto.3.dylib").is_file()
            {
                return Some(lib);
            }
        }
    }
    None
}

enum Runtime {
    Qemu { qemu: PathBuf, nasm: PathBuf },
    Arch,
}

fn harness(dir: &Path, guest: &Path, lld: &Path) -> Result<Runtime, &'static str> {
    let clang = clang(dir).ok_or("no clang")?;
    // INUIT_GUEST_ARCH=1 runs the same payload through Rosetta on a Mac, which
    // takes seconds where the emulator takes minutes on a Mac that is busy.
    let emulated = env::var_os("INUIT_GUEST_ARCH").is_none();
    if emulated && let Some(qemu) = find("qemu-system-x86_64") {
        let boot = guest.join("qemu");
        let nasm = find("nasm").ok_or("no nasm")?;
        // The shim supplies these headers' interfaces, not the host SDK.
        fs::create_dir(dir.join("sys")).unwrap();
        for header in [
            "inttypes.h",
            "stdio.h",
            "stdlib.h",
            "string.h",
            "sys/mman.h",
        ] {
            fs::write(dir.join(header), "").unwrap();
        }
        build(
            dir,
            Command::new(clang)
                .env_remove("SDKROOT")
                .args([
                    "--target=x86_64-unknown-none",
                    "-ffreestanding",
                    "-fno-stack-protector",
                    "-O2",
                    "-I.",
                    "-c",
                ])
                .arg(boot.join("shim.c"))
                .args(["-o", "shim.o"]),
        );
        build(
            dir,
            Command::new(lld)
                .args(["-flavor", "gnu", "--oformat=binary", "-T"])
                .arg(boot.join("harness.ld"))
                .args(["shim.o", "-o", "harness.bin"]),
        );
        Ok(Runtime::Qemu { qemu, nasm })
    } else if cfg!(target_os = "macos") {
        if !run(
            dir,
            Command::new("/usr/bin/arch").args(["-x86_64", "/usr/bin/true"]),
        )
        .0
        .success()
        {
            return Err("no QEMU or x86_64 runtime");
        }
        // The system headers come from the SDK that xcrun names, whatever the
        // shell of the machine points at.
        let developer = env::var_os("DEVELOPER_DIR")
            .unwrap_or_else(|| "/Applications/Xcode.app/Contents/Developer".into());
        let mut command = Command::new(clang);
        command.args(["-arch", "x86_64", "-O1"]);
        if let Some(xcrun) = find("xcrun") {
            let (status, path, _) = run(
                dir,
                Command::new(xcrun).env("DEVELOPER_DIR", developer).args([
                    "--sdk",
                    "macosx",
                    "--show-sdk-path",
                ]),
            );
            let path = path.trim();
            if status.success() && Path::new(path).is_dir() {
                command.arg("-isysroot").arg(path);
            }
        }
        command.arg(guest.join("harness.c")).args(["-o", "harness"]);
        let (status, out, err) = run(dir, &mut command);
        if !status.success() {
            // A Mac whose clang finds no system headers cannot run the
            // harness through Rosetta.
            if err.contains("file not found") {
                return Err("clang finds no system headers for x86_64");
            }
            panic!("building the harness failed: {status}\n{out}{err}");
        }
        Ok(Runtime::Arch)
    } else {
        Err("no qemu-system-x86_64 or macOS arch")
    }
}

/// Start a case file for harness.c. Streaming writers fill in the count at 12..16 later.
pub fn header(kind: u32, count: u32) -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(kind.to_le_bytes());
    bytes.extend(count.to_le_bytes());
    bytes
}

pub fn compare(port: &str, files: impl Iterator<Item = Vec<u8>>) {
    let skip = |reason: &str| {
        assert!(env::var("INUIT_GUEST_REQUIRED").as_deref() != Ok("1"),
            "{port}.in guest comparison required: {reason}");
        println!("{port}.in guest: skipped: {reason}");
    };
    let Some(compiler) = find("in") else {
        return skip("in not found on PATH or in ~/.cargo/bin");
    };
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp =
        Temporary(env::temp_dir().join(format!("inuit-{port}-{}-{stamp}", std::process::id())));
    let dir = &temp.0;
    fs::create_dir(dir).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let guest = root.join("tests/guest");
    let Some((mut rustc, lld)) = guest_tools(dir) else {
        return skip("need rust-lld and rustup target add x86_64-unknown-none");
    };
    let runner = match harness(dir, &guest, &lld) {
        Ok(runner) => runner,
        Err(reason) => return skip(reason),
    };

    let compile = |name: &str, output: &str| {
        let mut cmd = Command::new(&compiler);
        cmd.args(["compile", "--path"])
            .arg(dir.join(format!("{name}.in")))
            .args([
                "--target",
                "native",
                "--target-triple",
                "x86_64-unknown-none",
                "--linkage",
                "static-lib",
                "--profile",
                "lean",
                "--out",
            ])
            .arg(dir.join(output));
        cmd
    };
    if matches!(port, "math" | "hidden" | "edge" | "viewport") {
        fs::write(
            dir.join("probe.in"),
            "fn probe(value: f32) -> f32 {\n  return value;\n}\n",
        )
        .unwrap();
        if !run(dir, &mut compile("probe", "probe.a")).0.success() {
            return skip("compiler has no type f32");
        }
    }
    // The compiler caches beside its source. Copy every file of `inaug/`: the
    // port and whatever it imports, directly or through another file.
    for (name, path) in sources::discover(&root.join("../..")) {
        fs::copy(path, dir.join(format!("{name}.in"))).unwrap();
    }
    // Resolve extern calls before the harness moves .text. Use the same
    // core and compiler-builtins as the freestanding production payload.
    build(dir, &mut compile(port, "port.o"));
    if port == "edit" {
        // The standalone runtime needs the same no_std Unicode tables as the binding.
        build(
            dir,
            Command::new(env!("CARGO"))
                .args(["rustc", "--locked", "--release", "--target=x86_64-unknown-none", "-p", "unicode-segmentation"])
                .arg("--manifest-path").arg(root.join("Cargo.toml"))
                .arg("--target-dir").arg(dir)
                .args(["--", "-Cembed-bitcode=yes", "-Crelocation-model=pic"]),
        );
        rustc.args(["--cfg", "inauguration_edit", "--extern", "unicode_segmentation=x86_64-unknown-none/release/libunicode_segmentation.rlib"]);
    }
    build(
        dir,
        rustc
            .args([
                "--edition=2024",
                "--target=x86_64-unknown-none",
                "--crate-type=staticlib",
                "-Cpanic=abort",
                "-Crelocation-model=pic",
                "-Clto",
                "-O",
            ])
            .arg(guest.join("runtime.rs"))
            .args(["-o", "runtime.a"]),
    );
    build(
        dir,
        Command::new(lld)
            .args(["-flavor", "gnu", "--gc-sections", "-e", "0", "-T"])
            .arg(guest.join("runtime.ld"))
            .args(["port.o", "runtime.a", "-o", "guest.a"]),
    );

    for cases in files {
        let kind = u32::from_le_bytes(cases[8..12].try_into().unwrap());
        let count = u32::from_le_bytes(cases[12..16].try_into().unwrap());
        assert!(count > 0, "no cases for kind {kind}");
        fs::write(dir.join("cases"), cases).unwrap();
        let (mut cmd, runtime, success) = if let Runtime::Qemu { qemu, nasm } = &runner {
            build(
                dir,
                Command::new(nasm)
                    .args(["-f", "bin"])
                    .arg(guest.join("qemu/boot.asm"))
                    .args(["-o", "guest.img"]),
            );
            let mut cmd = Command::new(qemu);
            cmd.args([
                "-m",
                "512M",
                "-kernel",
                "guest.img",
                "-display",
                "none",
                "-no-reboot",
                "-nic",
                "none",
                "-debugcon",
                "stdio",
                "-device",
                "isa-debug-exit,iobase=0xf4,iosize=4",
            ]);
            (cmd, "QEMU", 1) // isa-debug-exit returns (status << 1) | 1.
        } else {
            let mut cmd = Command::new("/usr/bin/arch");
            cmd.args(["-x86_64", "./harness", "guest.a", "cases"]);
            (cmd, "macOS arch", 0)
        };
        let (mut status, mut out, mut err) = run(dir, &mut cmd);
        // A run that cannot start for a missing library is made once more with
        // the folder of OpenSSL that is installed. The folders cargo names stay.
        if runtime == "QEMU"
            && status.code() != Some(success)
            && out.trim().is_empty()
            && err.contains("Library not loaded")
            && let Some(lib) = openssl()
            && let Ok(folders) = env::join_paths(
                env::split_paths(&env::var_os("DYLD_FALLBACK_LIBRARY_PATH").unwrap_or_default())
                    .chain([lib]),
            )
        {
            cmd.env("DYLD_FALLBACK_LIBRARY_PATH", folders);
            (status, out, err) = run(dir, &mut cmd);
        }
        let expected =
            format!("{count} cases of kind {kind} ran in the code of the guest and 0 differed.");
        // The first line gives the count. A kind may say more below it.
        let first = out.trim().lines().next().unwrap_or("");
        assert!(
            status.code() == Some(success) && first == expected,
            "{runtime} kind {kind}: {status}\n{out}{err}"
        );
        print!("{runtime}: {out}");
    }
}
