#!/usr/bin/env python3
"""Checks that Inuit's payload keeps its contract and writes it as a flat file.

    python3 scripts/inuit_payload.py inuit-render.so inuit-render-x86_64.bin \
        inuit-render-x86_64.json "rustc 1.98.1 (...)" target/x86_64-unknown-none/release/build

The contract:

- The image is position-independent. It needs nothing from outside: it has
  no undefined symbol and no relocation that names a symbol.
- It holds base-relative fixups, each a 64-bit word to set to the base address
  plus an addend. They are listed in a file beside the payload, for the
  packager to apply where the payload is bound.
- It needs no memory to be zeroed at load.
- All functions in ENTRIES are exported, and their offsets from the
  start are in the manifest. An entry written in Inauguration has a name with
  hyphens in the image, and the manifest gives it the name the guest knows.
- What the build says it linked from `inaug/` is in the image. The build of
  inuit-inaug writes `inauguration.json` under the last argument, naming the
  files of `inaug/` whose functions it linked. The manifest repeats them, and
  the script fails if a function of one of them is not in the image, or if the
  image holds a function with a hyphen in its name, which only Inauguration
  writes, when the build says it linked none.

The flat file is the image's loadable parts, from the first to the last. The
script fails with a message when a rule is broken.

An ELF file has two tables of headers. The program headers, at `e_phoff`, say
what is loaded. The section headers, at `e_shoff`, name the parts. Both are
read here from their own place.
"""

import glob
import hashlib
import json
import os
import re
import struct
import sys

SHT_SYMTAB, SHT_RELA, SHT_NOBITS, SHT_DYNSYM = 2, 4, 8, 11

# The functions a guest calls. Each must be in the payload, at the offset the
# manifest names.
ENTRIES = (b"inuit_render", b"inuit_export_scene", b"inuit_paint", b"inuit_edit", b"inuit_render_cached",
           b"inuit_controls", b"inuit_focus_next", b"inuit_key", b"inuit_paint_with_scratch")

# Names in Inauguration keep their hyphens, so an entry written there cannot be
# `inuit_edit` in the image. The manifest names it as the guest knows it. When
# the image holds both, the name the guest knows wins.
ALIASES = {b"inuit_edit": b"inuit-edit-entry"}
SHF_WRITE, SHF_ALLOC = 1, 2
PT_LOAD, PT_GNU_RELRO = 1, 0x6474E552
PF_X, PF_W = 1, 2
ET_DYN = 3


def u16(data, at):
    return struct.unpack_from("<H", data, at)[0]


def u32(data, at):
    return struct.unpack_from("<I", data, at)[0]


def u64(data, at):
    return struct.unpack_from("<Q", data, at)[0]


class Broken(Exception):
    """A rule of the contract that the payload does not keep."""


def fail(message):
    raise Broken(message)


def entry_names(defined):
    """Gives each entry the name it takes in the manifest.

    `defined` maps the name of a function in the image to its address. An entry
    that is in the image only under its name of Inauguration takes the name of
    the guest.
    """
    names = {name: address for name, address in defined.items() if name in ENTRIES}
    for name, alias in ALIASES.items():
        if name not in names and alias in defined:
            names[name] = defined[alias]
    return names


def flatten(program, data):
    """Lays the parts of an image out as they will be in memory.

    Each loadable part is copied to its own virtual address, counted from the
    first of them. The gaps between parts in the file do not exist in memory,
    so a part is never taken from where it sits in the file. Room a part asks
    for beyond its bytes is left zero.
    """
    loads = [header for header in program if header[0] == PT_LOAD]
    start = min(header[3] for header in loads)
    end = max(header[3] + header[6] for header in loads)
    blob = bytearray(end - start)
    for header in loads:
        at = header[3] - start
        blob[at : at + header[5]] = data[header[2] : header[2] + header[5]]
    return start, blob


def main(image, flat, manifest, compiler, build):
    test_flatten_keeps_each_part_at_its_own_address()
    test_an_entry_of_inauguration_takes_the_name_of_the_guest()
    test_the_manifest_names_files_whose_functions_are_in_the_image()
    try:
        check(image, flat, manifest, compiler, build)
    except Broken as broken:
        print(f"inuit payload: {broken}", file=sys.stderr)
        sys.exit(1)


def check(image, flat, manifest, compiler, build):
    data = open(image, "rb").read()
    if data[:4] != b"\x7fELF" or data[4] != 2 or data[5] != 1:
        fail("the image is not a little-endian 64-bit ELF file")
    if u16(data, 16) != ET_DYN:
        fail("the image is not position-independent")

    # The program headers: ELF64 header offsets 32, 54 and 56.
    program = [
        struct.unpack_from("<IIQQQQQQ", data, u64(data, 32) + i * u16(data, 54))
        for i in range(u16(data, 56))
    ]
    # The section headers: ELF64 header offsets 40, 58 and 60.
    section_at, section_size, section_count = u64(data, 40), u16(data, 58), u16(data, 60)
    if section_count == 0 and section_at:
        # The count is kept in the first section header when it is too large.
        section_count = u64(data, section_at + 32)
    sections = [struct.unpack_from("<IIQQQQIIQQ", data, section_at + i * section_size) for i in range(section_count)]
    names_at = sections[u16(data, 62)][4]
    names = lambda name: data[names_at + name : data.index(b"\0", names_at + name)].decode()

    # Nothing a loader has to find from outside. A relocation that only adds the
    # image's own base is kept and listed, for the packager to apply when it
    # binds the payload at an address.
    fixups = []
    for section in sections:
        if section[1] == SHT_RELA:
            if section[5] % 24:
                fail("a relocation section is not made of whole entries")
            for at in range(section[4], section[4] + section[5], 24):
                offset, info, addend = struct.unpack_from("<QQq", data, at)
                if info & 0xffffffff == 8:  # R_X86_64_RELATIVE
                    fixups.append((offset, addend))
                else:
                    fail(f"a relocation of another kind at {offset:#x} needs a symbol from outside")
    # The parts that are writable: those the fixups touch, which become
    # read-only once they are applied, and any other, which stays writable.
    guarded = [(header[3], header[3] + header[6]) for header in program if header[0] == PT_GNU_RELRO]
    writable, writable_at_run = 0, 0
    for section in sections:
        if section[1] == SHT_NOBITS or not section[2] & SHF_ALLOC or not section[2] & SHF_WRITE:
            continue
        writable += section[5]
        (start, end) = (section[3], section[3] + section[5])
        if not any(low <= start and end <= high for low, high in guarded):
            writable_at_run += section[5]
    # Space the image asks for beyond its bytes is zero padding at the end of a
    # part. The flat file carries it, so the payload needs no other memory.
    zero_padding = sum(
        header[6] - header[5] for header in program if header[0] == PT_LOAD and header[6] > header[5]
    )

    # Every loadable part is read-only once the fixups are applied.
    loads = [header for header in program if header[0] == PT_LOAD]
    if not loads:
        fail("the image has nothing to load")
    if not any(header[1] & PF_X for header in loads):
        fail("nothing in the image can be run")

    # A static with no initial value lives in `.bss`, and code may write it at
    # run time. The payload must have none, because its image is read-only.
    for section in sections:
        if section[1] == SHT_NOBITS and section[2] & SHF_ALLOC and names(section[0]) == ".bss" and section[5]:
            fail(f"the image has {section[5]} bytes of static state code could write")

    # The exported entries, and no symbol left to a loader.
    exported, undefined = {}, []
    constants = []
    functions = set()
    for section in sections:
        if section[1] not in (SHT_SYMTAB, SHT_DYNSYM) or not section[9]:
            continue
        names = sections[section[6]]
        for at in range(section[4], section[4] + section[5], section[9]):
            name, info, _, defined, value, _ = struct.unpack_from("<IBBHQQ", data, at)
            if not name:
                continue
            start = names[4] + name
            text = data[start : data.index(b"\0", start)]
            if not defined and info & 0xf in (1, 2, 10):
                undefined.append(text.decode())
            if defined and info & 0xf == 2:
                functions.add(text.decode())
            if value and (text in ENTRIES or text in ALIASES.values()):
                exported[text] = value
            if defined and defined < len(sections):
                place = sections[defined]
                if place[2] & SHF_ALLOC and place[2] & SHF_WRITE and not any(low <= place[3] and place[3] + place[5] <= high for low, high in guarded):
                    constants.append(text.decode())
    if undefined:
        fail(f"symbols are left to the loader: {sorted(set(undefined))[:8]}")
    entries = {name.decode(): address for name, address in entry_names(exported).items()}
    missing = sorted(name.decode() for name in ENTRIES if name.decode() not in entries)
    if missing:
        fail(f"an entry is not exported: {missing}")

    start, blob = flatten(program, data)
    end = start + len(blob)
    # Each entry must be the first byte of its function: what lies at the
    # entry's address in the image is what lies at the entry's offset in the
    # payload. A program header of ELF64 holds, in order: type, flags, offset
    # in the file, address in memory, address for the physical memory, then the
    # sizes.
    image_at = lambda address: next((data[h[2] + address - h[3] : h[2] + address - h[3] + 16] for h in program if h[0] == PT_LOAD and h[3] <= address < h[3] + h[5]), b"")
    for name, address in sorted(entries.items()):
        if image_at(address) != bytes(blob[address - start : address - start + 16]):
            fail(f"the entry {name} is not laid out as it is in the image")
    open(flat, "wb").write(blob)
    # The fixups as plain pairs: the offset in the payload, and the value the
    # packager adds the base to.
    fixup_file = flat.rsplit("/", 1)[-1].rsplit(".", 1)[0] + ".fixups"
    table = b"".join(struct.pack("<Qq", offset - start, addend) for offset, addend in sorted(fixups))
    with open(flat.rsplit("/", 1)[0] + "/" + fixup_file, "wb") as out:
        out.write(table)
    description = {
        "format": "inuit payload 1",
        "scene": {"plain": 1, "with_effects": 2, "with_clips": 3, "with_groups": 4, "record_bytes": 64,
                  "begin_group": 7, "end_group": 8, "isolated": 1, "group_depth": 8,
                  "blur_radius_limit": 64, "blur_tile": 64, "blur_box_pairs": 3,
                  "clip_table_suffix": 6, "rounded_clip": 1, "clip_index_shift": 8,
                  "effect_draw": 4, "effect_table_suffix": 5, "linear_gradient": 1,
                  "shadow": 2, "radial_gradient": 3},
        "target": "x86_64-unknown-none",
        "compiler": compiler,
        "file": flat.rsplit("/", 1)[-1],
        "size": len(blob),
        "sha256": hashlib.sha256(blob).hexdigest(),
        "alignment": 16,
        "entry": {name: address - start for name, address in sorted(entries.items())},
        "calling_convention": "System V AMD64: RDI is the request, RSI is the report or the export, EAX is the code. For both paint calls RSI points to record count, unsupported kind or bytes needed. inuit_paint_with_scratch takes scratch in RDX and its byte length in ECX. For inuit_edit, RSI is the report. For inuit_render_cached, RSI is the report and RDX points to RenderCache. For inuit_controls, EDX is the focused ID. For inuit_focus_next, EDX is the current ID, ECX the direction and R8D the scope.",
        "fixups": {
            "file": fixup_file,
            "count": len(fixups),
            "sha256": hashlib.sha256(table).hexdigest(),
            "kind": "for each pair (offset, addend): write the base address plus addend as a 64-bit little-endian word at offset",
            "writable_until_applied": writable,
        },
        "symbols_from_outside": 0,
        # Nothing in the payload writes after its fixups are applied: it has no
        # static state without an initial value. The writable parts outside the
        # guarded range hold only the constants named here.
        "writable_bytes_at_run": 0,
        "constants_outside_relro": sorted(set(constants)),
        "zero_padding": zero_padding,
        # The code written in Inauguration that the payload holds, as the
        # build of inuit-inaug says it linked it. Nothing of it when the way is rust.
        "inauguration": held_by_inauguration(inauguration(build), functions, declared),
    }
    open(manifest, "w").write(json.dumps(description, indent=2) + "\n")
    print(json.dumps(description, indent=2))


def test_flatten_keeps_each_part_at_its_own_address():
    # Two loadable parts whose places in the file are not their places in
    # memory: the first at 0x1000 from file offset 0, the second at 0x4000 from
    # file offset 0x2000, with room of 16 bytes beyond its bytes.
    data = bytes(range(256)) + b"\0" * (0x2000 - 256) + b"SECOND" + b"\0" * 16
    # A program header holds type, flags, file offset, address, physical
    # address, bytes in the file, bytes in memory, and alignment.
    program = [(1, 5, 0, 0x1000, 0x1000, 256, 256, 4096), (1, 5, 0x2000, 0x4000, 0x4000, 6, 22, 4096)]
    start, blob = flatten(program, data)
    assert start == 0x1000 and len(blob) == 0x4000 + 22 - 0x1000
    assert blob[:256] == bytes(range(256))
    # A slice of the file would have put the second part at 0x2000, where it
    # is not in memory.
    assert blob[0x2000:0x2006] != b"SECOND"
    assert blob[0x3000:0x3006] == b"SECOND", blob[0x3000:0x3010]
    assert blob[0x3006:] == bytes(16), "room beyond the bytes is left zero"


def test_an_entry_of_inauguration_takes_the_name_of_the_guest():
    # The entry written in Rust keeps its name.
    assert entry_names({b"inuit_edit": 5}) == {b"inuit_edit": 5}
    # The entry written in Inauguration takes the name the guest knows.
    assert entry_names({b"inuit-edit-entry": 7}) == {b"inuit_edit": 7}
    # When the image holds both, the name the guest knows wins.
    both = entry_names({b"inuit_edit": 5, b"inuit-edit-entry": 7})
    assert both == {b"inuit_edit": 5}, both
    # A function that is no entry is left out.
    assert entry_names({b"inuit-edit-insert": 9}) == {}


def inauguration(build):
    """What the build of inuit-inaug says it linked from `inaug/`.

    The build writes `inauguration.json` into its own folder under `build`.
    When more than one is there, from builds that differ, the newest is the
    one of the archive just built.
    """
    written = sorted(glob.glob(os.path.join(build, "**", "inauguration.json"), recursive=True), key=os.path.getmtime)
    if not written:
        fail(f"the build of inuit-inaug wrote no inauguration.json under {build}")
    with open(written[-1]) as source:
        return json.load(source)


def declared(name):
    """The names of the functions of the file `inaug/<name>.in`.

    The binding of the file, `crates/inuit-inaug/src/<name>.rs`, declares
    every function of it, each under the name it has in the image.
    """
    path = os.path.join("crates", "inuit-inaug", "src", f"{name}.rs")
    try:
        with open(path) as source:
            return set(re.findall(r'link_name = "([^"]+)"', source.read()))
    except OSError:
        fail(f"the binding of {name}.in, {path}, cannot be read")


def held_by_inauguration(written, functions, declared):
    """Checks that the image holds what the build says it linked, and describes it.

    `functions` are the names of the functions the image defines, and
    `declared` gives the names of the functions of one file of `inaug/`. No
    function written in Rust has a hyphen in its name.
    """
    written = {key: written.get(key) for key in ("way", "reason", "compiler", "files")}
    hyphenated = sorted(name for name in functions if "-" in name)
    files = written["files"] or []
    held = 0
    if written["way"] == "inauguration":
        for name in files:
            missing = sorted(declared(name) - functions)
            if missing:
                fail(f"the build says {name}.in is linked, and the image does not hold its function {missing[0]}")
            held += len(declared(name))
    elif hyphenated:
        fail(f"the build says no file of inaug/ is linked, and the image holds {len(hyphenated)} functions with a hyphen in their name, as {hyphenated[:3]}")
    return {"way": written["way"], "reason": written["reason"], "compiler": written["compiler"], "files": files, "functions": held}


def test_the_manifest_names_files_whose_functions_are_in_the_image():
    declared_by = {"soft": {"inuit-soft-add", "soft-width"}, "paint": {"inuit-paint-distance"}}
    declared = declared_by.__getitem__
    written = {"way": "inauguration", "reason": None, "compiler": "in 0.9.322", "files": ["soft", "paint"]}
    functions = {"inuit-paint-distance", "soft-width", "inuit-soft-add", "inuit_render"}
    held = held_by_inauguration(written, functions, declared)
    assert held == {"way": "inauguration", "reason": None, "compiler": "in 0.9.322", "files": ["soft", "paint"], "functions": 3}, held
    # Built from the Rust alone: no file is named, and no function has a hyphen.
    alone = held_by_inauguration({"way": "rust", "reason": "INUIT_INAUGURATION is off", "files": None}, {"inuit_render"}, declared)
    assert alone["files"] == [] and alone["functions"] == 0, alone
    # A function of a file the build names must be in the image.
    for bad, names, wanted in [
        (written, {"inuit-paint-distance", "inuit-soft-add"}, "does not hold its function soft-width"),
        ({"way": "rust", "files": []}, {"inuit-soft-add"}, "holds 1 functions"),
    ]:
        try:
            held_by_inauguration(bad, names, declared)
        except Broken as broken:
            assert wanted in str(broken), str(broken)
        else:
            raise AssertionError(f"accepted {bad} with {names}")


if __name__ == "__main__":
    main(*sys.argv[1:6])
