#!/usr/bin/env python3
"""Convert flat-layer TMX maps to the grouped Tiled layer layout.

    Game Logic   Collision, Triggers{portals}, Spawn Points{spawn_tile, boss_enemy}
    Ground       Base, Variation, Features, Details
    Environment  Shadows, Structures, Objects, item_boxes
    Foreground   Overhead

The rewrite is textual: every existing layer and object-group block is moved verbatim
(CSV rows, properties, ids and visibility untouched); only the tile-layer `name` changes
and markup lines gain one indent level per enclosing group. Missing layout layers are
added empty. Each result is re-parsed and compared with the original before it is
written, so a map is either converted exactly or left alone.

Usage: scripts/convert_tmx_layer_groups.py [--check] MAP.tmx...
"""

from __future__ import annotations

import argparse
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

RENAMES = {
    "collision": "Collision",
    "spawn_tile": "spawn_tile",
    "ground": "Base",
    "terrain": "Features",
    "architecture": "Structures",
    "decoration": "Objects",
    "foreground": "Overhead",
}
OBJECT_GROUPS = ("portals", "item_boxes", "boss_enemy")

# (group name, children); a child is a tile-layer name, an object-group name, or a nested group.
LAYOUT: list[tuple[str, list]] = [
    ("Game Logic", [
        "Collision",
        ("Triggers", ["portals"]),
        ("Spawn Points", ["spawn_tile", "boss_enemy"]),
    ]),
    ("Ground", ["Base", "Variation", "Features", "Details"]),
    ("Environment", ["Shadows", "Structures", "Objects", "item_boxes"]),
    ("Foreground", ["Overhead"]),
]
# Layers created empty when the map has no source for them. Collision and spawn_tile are
# gameplay data and are never invented.
CREATE_EMPTY = {"Base", "Variation", "Features", "Details", "Shadows", "Structures", "Objects", "Overhead"}

OPEN_RE = re.compile(r"^(?P<indent>[ \t]*)<(?P<tag>layer|objectgroup|group)\b(?P<rest>.*)$")


class ConversionError(Exception):
    pass


def _blocks(lines: list[str], unit: str) -> tuple[list[str], list[tuple[str, str, list[str]]], list[str]]:
    """Split into (prefix, [(tag, name, block lines)], suffix) for the map's direct layer children."""
    prefix: list[str] = []
    blocks: list[tuple[str, str, list[str]]] = []
    suffix: list[str] = []
    index = 0
    while index < len(lines):
        match = OPEN_RE.match(lines[index])
        if match and match.group("indent") == unit:
            tag = match.group("tag")
            if tag == "group":
                raise ConversionError("map already contains layer groups")
            if suffix:
                raise ConversionError(f"unexpected content between layers: {suffix[0].strip()!r}")
            name_match = re.search(r'\bname="([^"]*)"', lines[index])
            if not name_match:
                raise ConversionError(f"{tag} without a name")
            end = index
            if not lines[index].rstrip().endswith("/>"):
                closing = f"{unit}</{tag}>"
                while lines[end].rstrip() != closing:
                    end += 1
                    if end >= len(lines):
                        raise ConversionError(f"unclosed {tag} `{name_match.group(1)}`")
            blocks.append((tag, name_match.group(1), lines[index:end + 1]))
            index = end + 1
            continue
        (suffix if blocks else prefix).append(lines[index])
        index += 1
    if [line.strip() for line in suffix if line.strip()] != ["</map>"]:
        raise ConversionError("expected only `</map>` after the last layer")
    return prefix, blocks, suffix


def _indent_block(block: list[str], extra: str) -> list[str]:
    # Markup lines carry indentation; CSV rows and `</data>` start at column 0 and stay put.
    return [extra + line if line[:1] in (" ", "\t") else line for line in block]


def _empty_layer(unit: str, layer_id: int, name: str, width: int, height: int) -> list[str]:
    rows = [",".join(["0"] * width) for _ in range(height)]
    csv = ",\n".join(rows)
    return [
        f'{unit}<layer id="{layer_id}" name="{name}" width="{width}" height="{height}">\n',
        f'{unit}{unit}<data encoding="csv">\n',
        *[line + "\n" for line in csv.split("\n")],
        "</data>\n",
        f"{unit}</layer>\n",
    ]


def convert_text(text: str) -> str:
    lines = text.splitlines(keepends=True)
    map_line = next((i for i, line in enumerate(lines) if line.lstrip().startswith("<map ")), None)
    if map_line is None:
        raise ConversionError("missing <map> element")
    child = next(line for line in lines[map_line + 1:] if line.strip())
    unit = child[: len(child) - len(child.lstrip())]
    if not unit:
        raise ConversionError("cannot detect indentation")
    prefix, blocks, suffix = _blocks(lines, unit)

    map_attrs = ET.fromstring(lines[map_line].strip().rstrip(">").rstrip("/") + "/>").attrib
    width, height = int(map_attrs["width"]), int(map_attrs["height"])
    next_layer_id = int(map_attrs["nextlayerid"])

    by_name: dict[str, list[str]] = {}
    for tag, name, block in blocks:
        if tag == "objectgroup":
            if name not in OBJECT_GROUPS:
                raise ConversionError(f"unknown object group `{name}`")
            new_name = name
        else:
            if name not in RENAMES:
                raise ConversionError(f"unknown tile layer `{name}`")
            new_name = RENAMES[name]
            block = [block[0].replace(f'name="{name}"', f'name="{new_name}"', 1), *block[1:]]
        if new_name in by_name:
            raise ConversionError(f"duplicate layer `{name}`")
        by_name[new_name] = block

    used: set[str] = set()

    def emit(children: list, depth: int) -> list[str]:
        nonlocal next_layer_id
        out: list[str] = []
        indent = unit * depth
        for item in children:
            if isinstance(item, tuple):
                group_name, group_children = item
                group_id = next_layer_id
                next_layer_id += 1
                out.append(f'{indent}<group id="{group_id}" name="{group_name}">\n')
                out.extend(emit(group_children, depth + 1))
                out.append(f"{indent}</group>\n")
            elif item in by_name:
                used.add(item)
                out.extend(_indent_block(by_name[item], unit * (depth - 1)))
            elif item in CREATE_EMPTY:
                layer = _empty_layer(unit, next_layer_id, item, width, height)
                next_layer_id += 1
                out.extend(_indent_block(layer, unit * (depth - 1)))
        return out

    body = emit(LAYOUT, 1)
    leftover = set(by_name) - used
    if leftover:
        raise ConversionError(f"layers not placed: {sorted(leftover)}")
    prefix[map_line] = re.sub(
        r'\bnextlayerid="\d+"', f'nextlayerid="{next_layer_id}"', prefix[map_line], count=1
    )
    return "".join(prefix + body + suffix)


def _layer_key(element: ET.Element) -> tuple:
    attrs = {k: v for k, v in element.attrib.items() if k != "name"}
    data = element.find("data")
    cells = re.split(r"[,\s]+", (data.text or "").strip()) if data is not None else []
    found = element.find("properties")
    props = _markup(ET.tostring(found)) if found is not None else b""
    return (attrs, data.attrib if data is not None else None, cells, props)


def _markup(raw: bytes) -> bytes:
    """Serialized XML with inter-element indentation removed."""
    return re.sub(rb">\s+<", b"><", raw).strip()


def verify(original: str, converted: str) -> None:
    """The converted map must hold exactly the original layers, objects and header."""
    old_root = ET.fromstring(original.encode())
    new_root = ET.fromstring(converted.encode())
    old_map = {k: v for k, v in old_root.attrib.items() if k != "nextlayerid"}
    new_map = {k: v for k, v in new_root.attrib.items() if k != "nextlayerid"}
    if old_map != new_map:
        raise ConversionError("map attributes changed")
    if [ET.tostring(t) for t in old_root.findall("tileset")] != [
        ET.tostring(t) for t in new_root.findall("tileset")
    ]:
        raise ConversionError("tilesets changed")
    if new_root.findall("layer") or new_root.findall("objectgroup"):
        raise ConversionError("layers left at the map root")

    new_layers = {layer.get("name"): layer for layer in new_root.iter("layer")}
    for layer in old_root.findall("layer"):
        new = new_layers.pop(RENAMES[layer.get("name")])
        if _layer_key(layer) != _layer_key(new):
            raise ConversionError(f"layer `{layer.get('name')}` content changed")
    for name, layer in new_layers.items():
        cells = re.split(r"[,\s]+", layer.find("data").text.strip())
        if name not in CREATE_EMPTY or any(cell != "0" for cell in cells):
            raise ConversionError(f"unexpected new layer `{name}`")
        if len(cells) != int(new_root.get("width")) * int(new_root.get("height")):
            raise ConversionError(f"new layer `{name}` has the wrong size")

    old_groups = {g.get("name"): ET.tostring(g) for g in old_root.findall("objectgroup")}
    new_groups = {g.get("name"): ET.tostring(g) for g in new_root.iter("objectgroup")}
    if {k: _markup(v) for k, v in old_groups.items()} != {k: _markup(v) for k, v in new_groups.items()}:
        raise ConversionError("object groups changed")

    ids = [int(e.get("id")) for e in new_root.iter() if e.tag in ("layer", "objectgroup", "group")]
    if len(ids) != len(set(ids)) or max(ids) >= int(new_root.get("nextlayerid")):
        raise ConversionError("layer ids are not unique or exceed nextlayerid")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="convert and verify in memory; write nothing")
    parser.add_argument("maps", nargs="+", type=Path)
    args = parser.parse_args(argv)
    failed = 0
    for path in args.maps:
        original = path.read_text(encoding="utf-8")
        try:
            converted = convert_text(original)
            verify(original, converted)
        except ConversionError as error:
            print(f"{path}: {error}", file=sys.stderr)
            failed += 1
            continue
        if not args.check:
            path.write_text(converted, encoding="utf-8")
        print(f"{path}: {'ok' if args.check else 'converted'}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
