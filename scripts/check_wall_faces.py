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

Use --watch-vault-geometry to review cap outlines, inside bevels, and the
two brick courses of Watch Vault walls. Adjacent caps are treated as one top
plane, so review those findings against the render where separate walls meet.
Use --stair-portals to check shared stone arches on the selected maps and
their portal connections. Stair triggers must meet the south edge of the
lower tread. Arrivals by an arch must land clear of it and face down.

Usage: scripts/check_wall_faces.py [--watch-vault-geometry] [--stair-portals] [map.tmx ...]
       (default: every scenario map)
Exit status is 1 when anything is found.
"""

from __future__ import annotations

import argparse
import sys
import xml.etree.ElementTree as ET
from collections.abc import Callable
from functools import cache
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FLIP_MASK = 0x1FFFFFFF
FLIP_H, FLIP_V, FLIP_D = 0x80000000, 0x40000000, 0x20000000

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
    "hearth-fort-wall-top": {"cap": set(range(8)), "face": set()},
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

# Local atlas IDs. Sides are sampled halfway along each edge, away from
# bevels. A bevel is a small diagonal trim at a corner between open sides.
# Includes shadow trim, which uses a darker highlight on the same outline.
WATCH_VAULT_CAPS = (
    ("NS", ""), ("NS", ""), ("NE", ""), ("NW", "SE"),
    ("NW", "SE"), ("NE", "SW"), ("NE", ""), ("SW", "NE"),
    ("ES", ""), ("W", ""), ("W", "NE"), ("W", ""),
    ("N", "SE SW"), ("NSW", ""),
)
FORT_CAPS = (
    ("", ""), ("", "NE"), ("", "NE NW"), ("E", ""),
    ("EN", ""), ("EN", "SW"), ("EW", ""), ("ENS", ""),
)
CAP_GEOMETRY = {
    "watch-vault-wall-top": WATCH_VAULT_CAPS,
    "hearth-fort-wall-top": FORT_CAPS,
}
SIDE_OFFSETS = {"N": (0, -1), "E": (1, 0), "S": (0, 1), "W": (-1, 0)}
CORNER_NAMES = ("NE", "SE", "SW", "NW")


def tile_layers(node: ET.Element, group: str = ""):
    for child in node:
        if child.tag == "group":
            yield from tile_layers(child, child.get("name", ""))
        elif child.tag == "layer":
            yield group, child


def decode(layer: ET.Element, *, mask: int = FLIP_MASK) -> list[int]:
    data = layer.find("data")
    if data is None or data.get("encoding") != "csv":
        raise ValueError(f"layer {layer.get('name')!r} is not CSV encoded")
    return [int(v) & mask for v in data.text.replace("\n", ",").split(",") if v.strip()]


def transformed_offset(offset: tuple[int, int], flags: int) -> tuple[int, int]:
    x, y = offset
    if flags & FLIP_D:
        x, y = y, x
    if flags & FLIP_H:
        x = -x
    if flags & FLIP_V:
        y = -y
    return x, y


def corner_offset(corner: str) -> tuple[int, int]:
    (ax, ay), (bx, by) = (SIDE_OFFSETS[side] for side in corner)
    return ax + bx, ay + by


def check_watch_vault_geometry(
    width: int,
    caps: dict[int, tuple[str, str, int]],
    faces: dict[int, tuple[int, int]],
    art: list[bool],
    hit: Callable[[str, int], None],
) -> None:
    cap_cells = {(i % width, i // width) for i in caps}
    face_cells = {(i % width, i // width): tile for i, tile in faces.items()}
    cap_trims = {
        (i % width, i // width): {transformed_offset(SIDE_OFFSETS[side], flags) for side in edges}
        for i, (edges, _, flags) in caps.items()
    }
    # A lookout has a continuous baseboard under its lowered sill, with
    # upper brick and a high cap end at both ends of the opening.
    sill_candidates = {
        (x, y) for (x, y), trim in cap_trims.items()
        if trim == {(0, -1), (0, 1)}
        and (x, y - 1) not in cap_cells
        and face_cells.get((x, y + 1), (-1, 0))[0] >= 6
    }
    lookout_sills = set()
    for start, y in sill_candidates:
        if (start - 1, y) in sill_candidates:
            continue
        end = start
        while (end + 1, y) in sill_candidates:
            end += 1
        if all(
            0 <= face_cells.get((x, y), (-1, 0))[0] < 6
            and (facing, 0) in cap_trims.get((x, y - 1), ())
            for x, facing in ((start - 1, 1), (end + 1, -1))
        ):
            lookout_sills.update((x, y) for x in range(start, end + 1))
    for i, (_, bevels, flags) in caps.items():
        x, y = i % width, i // width
        trimmed = cap_trims[x, y]
        beveled = {transformed_offset(corner_offset(corner), flags) for corner in bevels.split()}
        joined = {(dx, dy) for dx, dy in SIDE_OFFSETS.values() if (x + dx, y + dy) in cap_cells}
        for side, offset in SIDE_OFFSETS.items():
            if offset in trimmed and offset in joined:
                hit(f"cap-trim-on-join-{side}", i)
            elif offset not in trimmed and offset not in joined and (x, y) not in lookout_sills:
                hit(f"cap-untrimmed-edge-{side}", i)
        open_joins = joined - trimmed
        for corner in CORNER_NAMES:
            if not all(SIDE_OFFSETS[side] in open_joins for side in corner):
                continue
            dx, dy = corner_offset(corner)
            if (x + dx, y + dy) not in cap_cells and (dx, dy) not in beveled:
                hit(f"cap-missing-inside-bevel-{corner}", i)
            elif (x + dx, y + dy) in cap_cells and (dx, dy) in beveled:
                hit(f"cap-bevel-inside-solid-{corner}", i)

    for i, (tile, flags) in faces.items():
        x, y = i % width, i // width
        upper = tile < 6
        adjacent_row = y + 1 if upper else y - 1
        companion = face_cells.get((x, adjacent_row))
        lowered_sill = not upper and (x, adjacent_row) in lookout_sills
        if not lowered_sill and (companion is None or (companion[0] < 6) == upper):
            hit("face-missing-base" if upper else "base-missing-upper-face", i)
        trimmed = {
            transformed_offset(SIDE_OFFSETS[side], flags)
            for side in ("W", "", "E", "WE")[tile % 6]
        }
        for side in ("W", "E"):
            offset = SIDE_OFFSETS[side]
            dx, _ = offset
            adjacent = i + dx
            if not 0 <= x + dx < width:
                continue
            neighbor = face_cells.get((x + dx, y))
            same_course = neighbor is not None and (neighbor[0] < 6) == upper
            if same_course and offset in trimmed:
                hit(f"face-trim-on-join-{side}", i)
            elif not art[adjacent] and offset not in trimmed:
                hit(f"face-missing-end-trim-{side}", i)


def check_map(path: Path, *, watch_vault_geometry: bool = False) -> list[str]:
    root = ET.parse(path).getroot()
    width, height = int(root.get("width")), int(root.get("height"))
    size = width * height
    tilesets = sorted(
        (int(ts.get("firstgid")), Path(ts.get("source", ts.get("name", ""))).stem)
        for ts in root.findall("tileset")
    )
    watch_vault_geometry = watch_vault_geometry and any(
        stem in CAP_GEOMETRY for _, stem in tilesets
    )

    ground = [False] * size
    art = [False] * size
    collision = [False] * size
    sort_break = [False] * size
    wall: list[str | None] = [None] * size
    top_art = [-1] * size  # index of the highest layer with art in the cell
    top_wall = [-1] * size  # index of the highest layer with wall art in the cell
    sortable_wall = [False] * size  # that highest wall layer is sortable
    watch_vault_caps: dict[int, tuple[str, str, int]] = {}
    watch_vault_faces: dict[int, tuple[int, int]] = {}
    for index, (group, layer) in enumerate(tile_layers(root)):
        if group == "Game Logic":
            if layer.get("name") == "Collision":
                collision = [bool(gid) for gid in decode(layer)]
            elif layer.get("name") == "Sort Break":
                sort_break = [bool(gid) for gid in decode(layer)]
            continue
        sortable = layer.get("name", "").endswith("-sortable")
        for i, raw_gid in enumerate(decode(layer, mask=0xFFFFFFFF)):
            gid = raw_gid & FLIP_MASK
            if not gid:
                continue
            top_art[i] = index
            if group == "Ground":
                ground[i] = True
            else:
                art[i] = True
            first, stem = max(t for t in tilesets if t[0] <= gid)
            tile = gid - first
            found = next((name for name, ids in WALL_TILES.get(stem, {}).items() if tile in ids), None)
            if watch_vault_geometry:
                watch_vault_caps.pop(i, None)
                watch_vault_faces.pop(i, None)
                flags = raw_gid & ~FLIP_MASK
                if found == "cap" and stem in CAP_GEOMETRY:
                    edges, bevels = CAP_GEOMETRY[stem][tile]
                    watch_vault_caps[i] = (edges, bevels, flags)
                if stem == "wardens-vaults" and found == "face":
                    watch_vault_faces[i] = (tile, flags)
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

    if watch_vault_geometry:
        check_watch_vault_geometry(width, watch_vault_caps, watch_vault_faces, art, hit)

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


def stair_geometry(path: Path) -> tuple[set[tuple[int, int]], list[int], int]:
    """Center of the lower tread on each complete upright shared arch."""
    root = ET.parse(path).getroot()
    width = int(root.get("width"))
    firstgid = next((
        int(ts.get("firstgid")) for ts in root.findall("tileset")
        if Path(ts.get("source", "")).parts[-2:] == ("shared", "stairs.tsx")
    ), None)
    mouths = set()
    collision = []
    for group, layer in tile_layers(root):
        if group == "Game Logic" and layer.get("name") == "Collision":
            collision = decode(layer)
        if firstgid is None or group == "Game Logic" or layer.get("visible") == "0":
            continue
        cells = decode(layer, mask=0xFFFFFFFF)
        for i, gid in enumerate(cells):
            tile = gid - firstgid
            if tile not in (1, 10) or not 0 < i % width < width - 1:
                continue
            if all(
                cells[i + row * width - 1:i + row * width + 2]
                == list(range(gid - 1 + row * 3, gid + 2 + row * 3))
                for row in range(3)
            ):
                mouths.add((i % width, i // width + 2))
    return mouths, collision, width


def check_stair_portals(paths: list[Path]) -> list[str]:
    geometry_for = cache(stair_geometry)
    selected = {path.resolve() for path in paths}
    packages: dict[Path, set[Path]] = {}
    for path in selected:
        maps = next((parent for parent in path.parents if parent.name == "maps"), path.parent)
        packages.setdefault(maps, set()).add(path)
    findings = []
    for maps, requested in sorted(packages.items()):
        catalog = {
            path.stem: path
            for path in sorted(set(maps.glob("*.tmx")) | set(maps.glob("*/*.tmx")) | requested)
        }
        for path in sorted(catalog.values()):
            root = ET.parse(path).getroot()
            tile_w, tile_h = int(root.get("tilewidth")), int(root.get("tileheight"))
            for portal in root.findall(".//objectgroup[@name='portals']/object"):
                props = {prop.get("name"): prop.get("value") for prop in portal.findall("properties/property")}
                destination = catalog.get(props.get("target_map"))
                if not props or (path not in requested and destination not in requested):
                    continue
                label = f"{path.name}: portal {portal.get('name') or portal.get('id')}"
                x, y, w, h = (float(portal.get(attr, "0")) for attr in ("x", "y", "width", "height"))
                mouths, collision, width = geometry_for(path)
                for col, row in sorted(mouths):
                    cx, cy = (col + 0.5) * tile_w, row * tile_h
                    if abs(x + w / 2 - cx) > tile_w or not cy - 3 * tile_h <= y <= cy + tile_h:
                        continue
                    if not (
                        cx - tile_w / 2 <= x <= cx <= x + w <= cx + tile_w / 2
                        and cy <= y < y + h == cy + tile_h
                    ):
                        findings.append(f"{label}: stair trigger must meet the south edge of tread ({col}, {row})")
                    if collision and collision[row * width + col]:
                        findings.append(f"{label}: stair tread ({col}, {row}) is blocked")
                if destination is None:
                    continue
                try:
                    tx, ty = int(props.get("target_position_x", "")), int(props.get("target_position_y", ""))
                except (TypeError, ValueError):
                    continue  # The scenario validator reports malformed destination properties.
                mouths, collision, width = geometry_for(destination)
                for col, row in sorted(mouths):
                    if abs(tx - col) > 1 or not row - 2 <= ty <= row + 3:
                        continue
                    index = ty * width + tx
                    if tx != col or ty <= row or (collision and (not 0 <= index < len(collision) or collision[index])):
                        findings.append(f"{label}: stair landing ({tx}, {ty}) must be clear and south of tread ({col}, {row})")
                    if props.get("target_facing") != "down":
                        findings.append(f"{label}: stair exit requires target_facing=down")
    return findings


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Validate wall art in Tiled maps.")
    parser.add_argument("--watch-vault-geometry", action="store_true", help="review cap and brick geometry")
    parser.add_argument("--stair-portals", action="store_true", help="check stone stair triggers and arrivals")
    parser.add_argument("maps", nargs="*", type=Path)
    args = parser.parse_args(argv)
    paths = args.maps or sorted(ROOT.glob("assets/scenarios/*/media/maps/**/*.tmx"))
    findings = [line for p in paths for line in check_map(p, watch_vault_geometry=args.watch_vault_geometry)]
    if args.stair_portals:
        findings.extend(check_stair_portals(paths))
    print("\n".join(findings) if findings else f"walls OK ({len(paths)} maps)")
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
