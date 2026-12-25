"""Translate a Native SDK view into Inuit's static Svelte dialect."""

import argparse
import re
from html import escape
from pathlib import Path
from xml.etree import ElementTree as ET


STYLES = {
    "column": "flex flex-col",
    "row": "flex flex-row",
    "panel": "bg-[#f3f4f6] rounded-lg",
    "text": "",
    "button": "rounded-md px-3 py-2 items-center",
}
IDENTIFIER = r"[A-Za-z_][A-Za-z_0-9]*"
LABEL = re.compile(rf"(?:[^{{}}]|\{{{IDENTIFIER}(?:\.{IDENTIFIER})*\}})*")


def translate(source: str) -> str:
    if "<!DOCTYPE" in source or "<?" in source:
        raise ValueError("declarations and processing instructions are unsupported")
    root = ET.fromstring(source)
    button = 0

    def lower(node: ET.Element) -> str:
        nonlocal button
        tag = node.tag
        if tag not in STYLES:
            raise ValueError(f"unsupported element <{tag}>")
        attrs = dict(node.attrib)
        classes = [STYLES[tag]]
        extra = ""
        text = (node.text or "").strip()
        if tag in ("text", "button"):
            if len(node) or not LABEL.fullmatch(text):
                raise ValueError(f"expected plain text and path bindings in <{tag}>")
            body = escape(text, quote=False)
            if tag == "text":
                if attrs.get("size") == "heading":
                    classes.append("text-2xl font-semibold")
                    del attrs["size"]
                if attrs.get("foreground") == "text_muted":
                    classes.append("text-[#525967]")
                    del attrs["foreground"]
                out = "span"
            else:
                action = attrs.pop("on-press", "")
                if not re.fullmatch(IDENTIFIER, action):
                    raise ValueError("expected a bare on-press message name")
                variant = attrs.pop("variant", "secondary")
                if variant not in ("primary", "secondary"):
                    raise ValueError(f"unsupported button variant {variant!r}")
                primary = variant == "primary"
                classes.append("bg-[#172333]" if primary else "bg-[#dfe4eb]")
                color = "text-white" if primary else "text-[#172333]"
                body = f'<span class="{color}">{body}</span>'
                button += 1
                extra = f' id="press-{button}" on:click={{{action}}}'
                out = "button"
        else:
            if text or any((child.tail or "").strip() for child in node):
                raise ValueError(f"unexpected text in <{tag}>")
            for name, utility in (("gap", "gap"), ("padding", "p")):
                if name in attrs:
                    value = attrs.pop(name)
                    if not re.fullmatch(r"[0-9]+", value):
                        raise ValueError(f"expected integer {name} on <{tag}>")
                    classes.append(f"{utility}-[{value}px]")
            if attrs.get("grow") == "1":
                classes.append("flex-1")
                del attrs["grow"]
            body = "".join(lower(child) for child in node)
            out = "div"
        if attrs:
            raise ValueError(f"unsupported attributes on <{tag}>: {', '.join(attrs)}")
        style = " ".join(classes).strip()
        return f'<{out} class="{style}"{extra}>{body}</{out}>'

    return lower(root)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("view", type=Path)
    args = parser.parse_args()
    try:
        print(translate(args.view.read_text(encoding="utf-8")))
    except (OSError, ValueError, ET.ParseError, RecursionError) as error:
        parser.error(f"{args.view}: {error}")
