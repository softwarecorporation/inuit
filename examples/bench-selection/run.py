"""Run under a fresh 780x1688x24 Xvfb. See docs/benchmarks/renderers.md."""

import ctypes
import json
import os
from pathlib import Path
import select
import subprocess
import time


def expected(selected):
    image = bytearray(b"\xff" * (780 * 1688 * 3))
    for row in range(13):
        top = 40 + 132 * row
        colour = b"\xff\0\0" if row in (0, 9) else b"\0\xff\0"
        stripe = (b"\0\0\xff" if row == selected else colour) * 200
        for y in range(top, min(top + 100, 1688)):
            start = (780 * y + 40) * 3
            image[start:start + len(stripe)] = stripe
    return image


def check(client, target, image):
    if not select.select([client.stdout], [], [], 10)[0]:
        raise TimeoutError("no frame")
    actual = json.loads(client.stdout.readline())
    if actual != target or type(actual) is not type(target):
        raise ValueError(f"expected click {target}, got {actual}")
    # A flush on the client socket can race a read on another connection.
    for _ in range(3):
        root = subprocess.check_output(["import", "-silent", "-window", "root", "-depth", "8", "rgb:-"], timeout=10)
        observed = time.monotonic_ns()
        if root == image:
            return observed
    raise ValueError(f"unexpected X root pixels after click {target}")


def replay(binary):
    images = {row: expected(row) for row in (None, 2, 9)}
    frames = []
    with subprocess.Popen([binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0) as client:
        try:
            check(client, None, images[None])
            clock = ctypes.c_int()
            if ctypes.CDLL(None).clock_getcpuclockid(client.pid, ctypes.byref(clock)):
                raise RuntimeError("client CPU clock unavailable")
            proc = Path(f"/proc/{client.pid}")
            for cycle, target in enumerate([2] * 15 + [9, 2] * 15 + [9] * 15):
                pattern = "alternating" if 15 <= cycle < 45 else "repeated"
                tap = f"[140,{90 + 132 * target}]\n".encode()
                for action, selected in (("select", target), ("clear", None)):
                    cpu = time.clock_gettime_ns(clock.value)
                    start = time.monotonic_ns()
                    client.stdin.write(tap)
                    observed = check(client, target, images[selected])
                    elapsed = time.clock_gettime_ns(clock.value) - cpu
                    frames.append(dict(pattern=pattern, action=action, target=target,
                                       cpu_ns=elapsed, root_ns=observed - start))
            memory = {}
            for file, key in (("status", "VmHWM"), ("smaps_rollup", "Rss"), ("smaps_rollup", "Pss")):
                line = next(s for s in (proc / file).read_text().splitlines() if s.startswith(key + ":"))
                memory[key] = int(line.split()[1])
            client.stdin.close()
            if client.wait(timeout=10) != 0:
                raise RuntimeError("client failed")
        finally:
            if client.poll() is None:
                client.kill()
    totals = {pattern: sum(f["cpu_ns"] for f in frames if f["pattern"] == pattern and f["action"] == "select")
              for pattern in ("repeated", "alternating")}
    return dict(select_cpu_ns=totals, memory_kib=memory, frames=frames)


if __name__ == "__main__":
    os.environ.pop("WAYLAND_DISPLAY", None)
    os.environ["INUIT_INAUGURATION"] = "required"
    build = ["cargo", "build", "--release", "--locked", "-p", "inuit", "--example", "selection", "--message-format=json-render-diagnostics"]
    messages = map(json.loads, subprocess.check_output(build).splitlines())
    binary, = (m["executable"] for m in messages if m.get("executable") and m["target"]["name"] == "selection")
    print(json.dumps(replay(binary)))
