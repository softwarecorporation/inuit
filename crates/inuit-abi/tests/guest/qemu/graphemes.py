"""Boot a C caller linked against the freestanding inuit-abi release library."""
import os
from pathlib import Path
import sys
import subprocess
import tempfile

here = Path(__file__).resolve().parent
release = Path(sys.argv[1]).resolve() / "x86_64-unknown-none/release"
font = sys.stdin.buffer.read(int(sys.argv[2])) if len(sys.argv) >= 3 else b""
probe = "selection.c" if font else "graphemes.c"
if sys.argv[3:] == ["--stack"]:
    probe = "stack.c"
elif sys.argv[3:] == ["--mesh"]:
    probe = "mesh.c"
lld = Path(subprocess.check_output(["rustc", "--print", "target-libdir"], text=True).strip()).parent / "bin/rust-lld"

with tempfile.TemporaryDirectory() as tmp:
    def build(*args):
        subprocess.run(args, cwd=tmp, check=True, env={k: v for k, v in os.environ.items() if k != "SDKROOT"})

    flags = ["-DCONTROL_FRAMES"] if sys.argv[3:] == ["--controls"] else []
    if sys.argv[3:] == ["--short-controls"]:
        flags = ["-DREPORT_WARNINGS"]
    build("clang", "--target=x86_64-unknown-none", "-ffreestanding", "-fno-stack-protector", "-O2", *flags,
          "-c", here / probe, "-o", "probe.o")
    # Cargo can place each dependency in its own build directory instead of deps/.
    paths = {release / "deps", *(lib.parent for lib in release.glob("build/*/*/out/*.rlib"))}
    build("rustc", "--edition=2024", "--target=x86_64-unknown-none", "--crate-type=staticlib", "-Cpanic=abort",
          *(f"-Ldependency={path}" for path in sorted(paths)), "--extern", f"inuit_abi={release}/libinuit_abi.rlib",
          here.parents[3] / "inuit-payload/src/lib.rs", "-o", "guest.a")
    build(lld, "-flavor", "gnu", "--oformat=binary", "-T", here / "harness.ld", "--gc-sections",
          "-e", "boot", "probe.o", "guest.a", "-o", "harness.bin")
    # boot.asm takes two extra input blocks for the comparison probes.
    (Path(tmp) / "guest.a").write_bytes(font)
    (Path(tmp) / "cases").write_bytes(sys.stdin.buffer.read() if font else b"")
    build("nasm", "-f", "bin", here / "boot.asm", "-o", "guest.img")
    command = [
        "qemu-system-x86_64", "-m", "512M", "-kernel", "guest.img", "-display", "none",
        "-no-reboot", "-nic", "none", "-debugcon", "stdio", "-device", "isa-debug-exit,iobase=0xf4,iosize=4",
    ]
    result = subprocess.run(command, cwd=tmp, timeout=60, stdout=subprocess.PIPE)
    # A QEMU of Homebrew may name a folder of OpenSSL that is not installed
    # and fail to start. The run is made once more with a folder that is.
    if result.returncode != 1 and not result.stdout:
        for lib in sorted(Path("/opt/homebrew/opt").glob("openssl*/lib/libcrypto.3.dylib")) + sorted(
            Path("/usr/local/opt").glob("openssl*/lib/libcrypto.3.dylib")
        ):
            env = dict(os.environ, DYLD_FALLBACK_LIBRARY_PATH=str(lib.parent))
            result = subprocess.run(command, cwd=tmp, timeout=60, stdout=subprocess.PIPE, env=env)
            break
    # isa-debug-exit returns (status << 1) | 1. Require the guest marker too.
    if font:
        if result.returncode != 1 or not result.stdout.endswith(b"OK"):
            raise SystemExit(f"QEMU {probe} status {result.returncode}, received {len(result.stdout)} bytes")
        sys.stdout.buffer.write(result.stdout[:-2])
        sys.exit(0)
    if result.returncode != 1 or result.stdout != b"OK":
        raise SystemExit(f"QEMU status {result.returncode}, probe line {result.returncode >> 1}, output {result.stdout!r}")
    print("QEMU: inuit_edit and inuit_key passed all six grapheme cases")
