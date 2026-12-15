#!/usr/bin/env python3
"""Validate wall art in Tiled maps.

  cap-over-floor        In the 45-degree view a wall seen from the south shows
                        its cap (top) with a brick face below it, ending on the
                        floor.  A cap straight above bare floor has no face, so
                        the wall reads as a hole in the ground.  A cap above
                        void is fine: that is a wall's back edge or a pit rim.
  wall-not-sortable     Every wall tile belongs on a `-sortable` layer: south
                        walls draw over the player, north walls behind him, and
                        bumpy walls need both.  The only exception is backing
                        brick that other art covers (a door set into a wall),
                        since two sortable tiles with the same footing draw in
                        no fixed order.
  missing-sort-break    On a sortable layer a wall face sits directly on the
                        cap of the wall below it and collision runs unbroken
                        across the joint, so the upper wall takes the lower
                        wall's footing and draws over a player standing in
                        front of it.  Paint the lower wall's cap cell on the
                        `Sort Break` layer.

Only tilesets listed in WALL_TILES are checked; add a tileset there when its
walls should be validated.  Floor is a cell with a Ground tile and no other art
(a door or stair set into a wall fills the face).

Usage: scripts/check_wall_faces.py [map.tmx ...]   (default: every scenario map)
Exit status is 1 when anything is found.
"""

from __future__ import annotations

import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FLIP_MASK = 0x1FFFFFFF

# tileset stem -> tile ids that are wall caps / wall faces (brick and base rows)
# The map_patterns/ maps are the reference: every wall there is correct, so a
# new tileset entry must leave them clean.
WALL_TILES: dict[str, dict[str, set[int]]] = {
    "burned-shrine": {
        "cap": {6, 7, 8, 9, 10, 11, 12, 17, 18, 44, 45},
        "face": {2, 3, 4, 5, 13, 14, 15, 16},
    },
    "jeps-shaft": {"cap": set(range(12)), "face": set(range(12, 18))},
    "watch-vault-wall-top": {"cap": set(range(14)), "face": set()},
    "wardens-vaults": {"cap": set(), "face": {0, 1, 2, 3, 6, 7, 8, 9}},
    # town facades and interior walls; dark panels are interior wall tops; 109+ are props
    "wall": {
        "cap": set(range(4, 12)) | set(range(22, 27)),
        "face": set(range(4)) | set(range(12, 22)) | set(range(30, 54)) | set(range(58, 87))
        | {90} | set(range(96, 105)) | {108},
    },
    "snowbound_lodge_wall": {"cap": set(), "face": set(range(6))},
    "snowbound_lodge": {"cap": set(), "face": {6}},  # side wall; 0-3 floor, rest props
}


def tile_layers(node: ET.Element, group: str = ""):
    for child in node:
        if child.tag == "group":
            yield from tile_layers(child, child.get("name", ""))
        elif child.tag == "layer":
            yield group, child


def decode(layer: ET.Element) -> list[int]:
    data = layer.find("data")
    if data is None or data.get("encoding") != "csv":
        raise ValueError(f"layer {layer.get('name')!r} is not CSV encoded")
    return [int(v) & FLIP_MASK for v in data.text.replace("\n", ",").split(",") if v.strip()]


def check_map(path: Path) -> list[str]:
    root = ET.parse(path).getroot()
    width, height = int(root.get("width")), int(root.get("height"))
    size = width * height
    tilesets = sorted(
        (int(ts.get("firstgid")), Path(ts.get("source", ts.get("name", ""))).stem)
        for ts in root.findall("tileset")
    )

    def kind(gid: int) -> str | None:
        if not gid:
            return None
        first, stem = max(t for t in tilesets if t[0] <= gid)
        for name, ids in WALL_TILES.get(stem, {}).items():
            if gid - first in ids:
                return name
        return None

    ground = [False] * size
    art = [False] * size
    collision = [False] * size
    sort_break = [False] * size
    wall: list[str | None] = [None] * size
    top_art = [-1] * size  # index of the highest layer with art in the cell
    top_wall = [-1] * size  # index of the highest layer with wall art in the cell
    sortable_wall = [False] * size  # that highest wall layer is sortable
    for index, (group, layer) in enumerate(tile_layers(root)):
        if group == "Game Logic":
            if layer.get("name") == "Collision":
                collision = [bool(gid) for gid in decode(layer)]
            elif layer.get("name") == "Sort Break":
                sort_break = [bool(gid) for gid in decode(layer)]
            continue
        sortable = layer.get("name", "").endswith("-sortable")
        for i, gid in enumerate(decode(layer)):
            if not gid:
                continue
            top_art[i] = index
            if group == "Ground":
                ground[i] = True
            else:
                art[i] = True
            found = kind(gid)
            if found:  # wall art counts as art even when painted on a Ground layer
                art[i] = True
                top_wall[i], sortable_wall[i] = index, sortable
                if wall[i] != "face":  # a face painted over a cap still reads as a face
                    wall[i] = found

    hits: dict[tuple[str, int], list[int]] = {}

    def hit(problem: str, i: int) -> None:
        hits.setdefault((problem, i // width), []).append(i % width)

    for i in range(size - width):
        if wall[i] == "cap" and not art[i + width] and ground[i + width]:
            hit("cap-over-floor", i)
    for i in range(size):
        if wall[i] is not None and not sortable_wall[i] and top_art[i] == top_wall[i]:
            hit("wall-not-sortable", i)
        below = i + width
        if (
            below < size
            and sortable_wall[i]
            and sortable_wall[below]
            and wall[i] == "face"
            and wall[below] == "cap"
            and collision[i]
            and collision[below]
            and not sort_break[below]
        ):
            hit("missing-sort-break", below)

    out = []
    for (problem, y), xs in sorted(hits.items(), key=lambda h: (h[0][1], h[0][0])):
        xs.sort()
        runs, start = [], xs[0]
        for a, b in zip(xs, xs[1:] + [None]):
            if b != a + 1:
                runs.append(f"{start}" if start == a else f"{start}-{a}")
                start = b
        out.append(f"{path.name}: {problem} at y={y} x={','.join(runs)}")
    return out


def main(argv: list[str]) -> int:
    paths = [Path(a) for a in argv] or sorted(ROOT.glob("assets/scenarios/*/media/maps/**/*.tmx"))
    findings = [line for p in paths for line in check_map(p)]
    print("\n".join(findings) if findings else f"walls OK ({len(paths)} maps)")
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
