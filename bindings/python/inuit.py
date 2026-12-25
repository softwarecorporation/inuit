"""Render Inuit templates in process with version 1 of inuit_host.h."""

import ctypes as c
from dataclasses import dataclass
import json
from pathlib import Path


@dataclass(frozen=True)
class Frame:
    png: bytes
    tree: dict
    events: list


class _Bytes(c.Structure):
    _fields_ = [("data", c.c_char_p), ("length", c.c_size_t)]

    def __init__(self, data):
        if not isinstance(data, bytes):
            raise TypeError("expected bytes")
        super().__init__(data, len(data))


class _Font(c.Structure):
    _fields_ = [("data", _Bytes), ("index", c.c_uint32)]


class _Buffer(c.Structure):
    _fields_ = [("data", c.POINTER(c.c_char)), ("capacity", c.c_size_t)]

    def __init__(self, size):
        super().__init__(c.create_string_buffer(size), size)

    def read(self, size):
        return self.data[:min(size, self.capacity)]


class _Request(c.Structure):
    _fields_ = [
        ("version", c.c_uint32), ("kind", c.c_uint32),
        ("screen", _Bytes), ("context", _Bytes), ("folder", _Bytes),
        ("fonts", _Font * 4),
        ("width", c.c_float), ("height", c.c_float), ("scale", c.c_float),
        ("png", _Buffer), ("tree", _Buffer), ("message", _Buffer),
    ]


class _Report(c.Structure):
    _fields_ = [
        ("code", c.c_uint32), ("png_len", c.c_size_t),
        ("tree_len", c.c_size_t), ("message_len", c.c_size_t),
    ]


class _ReplayRequest(c.Structure):
    _fields_ = [("frame", _Request), ("steps", _Bytes), ("events", _Buffer)]


class _ReplayReport(c.Structure):
    _fields_ = [("frame", _Report), ("events_len", c.c_size_t)]


def _json(value):
    return _Bytes(json.dumps(value, ensure_ascii=False, allow_nan=False).encode())


class Host:
    """Load a trusted Inuit shared library and optionally supply a sans font."""

    def __init__(self, library, *, font=b""):
        self._lib = c.CDLL(str(Path(library).resolve()))
        self._lib.inuit_host_render.argtypes = [c.POINTER(_Request), c.POINTER(_Report)]
        self._lib.inuit_host_replay.argtypes = [c.POINTER(_ReplayRequest), c.POINTER(_ReplayReport)]
        self._lib.inuit_host_render.restype = self._lib.inuit_host_replay.restype = c.c_uint32
        self._font = _Font(_Bytes(font), 0)

    def render(self, screen: str, *, width: float, height: float, scale=1,
               context=None, steps=None, folder="") -> Frame:
        """Draw a fresh template, optionally replaying input steps in points."""
        request = _ReplayRequest()
        report = _ReplayReport()
        frame, out = request.frame, report.frame
        frame.version = 1
        frame.screen = _Bytes(screen.encode())
        frame.context = _json({} if context is None else context)
        frame.folder = _Bytes(str(folder).encode())
        frame.fonts[0] = self._font
        frame.width, frame.height, frame.scale = width, height, scale
        frame.message = _Buffer(1024)
        # A sizing probe draws the whole screen. Give ordinary frames room
        # on the first call without reserving a raw image's worth of memory.
        frame.png = _Buffer(128 * 1024)
        frame.tree = _Buffer(64 * 1024)
        if steps is not None:
            request.steps = _json(steps)
            request.events = _Buffer(8 * 1024)

        # The host reports exact sizes on NO_ROOM and retains no state.
        for attempt in range(2):
            if steps is None:
                code = self._lib.inuit_host_render(frame, out)
            else:
                code = self._lib.inuit_host_replay(request, report)
            if code == 0:
                lines = request.events.read(report.events_len).splitlines()
                return Frame(frame.png.read(out.png_len), json.loads(frame.tree.read(out.tree_len)),
                             [json.loads(line) for line in lines])
            if code != 4 or attempt:
                raise ValueError(frame.message.read(out.message_len).decode(errors="replace"))
            frame.png = _Buffer(out.png_len)
            frame.tree = _Buffer(out.tree_len)
            request.events = _Buffer(report.events_len)
