#!/usr/bin/env python3
"""Move wall tiles onto the `Structures-sortable` layer.

Every wall tile belongs on a sortable layer (see check_wall_faces.py).  For each
wall tile (a tileset listed in check_wall_faces.WALL_TILES) on a flat art layer
this moves it to `Structures-sortable` in the same cell, unless

  * other art is drawn over it (backing brick behind a door or arch stays flat:
    two sortable tiles with the same footing draw in no fixed order), or
  * the `Structures-sortable` cell is already taken.

Game Logic layers and `-sortable` layers are never touched.  Without --write it
only reports.  With --write it renders the map before and after with
tmxrasterizer and refuses to save unless the pixels are identical, then you
refresh the ledger with scripts/update_asset_hashes.py --write.

Usage: scripts/move_walls_sortable.py [--write] map.tmx [...]
Exit status is 1 when a map cannot be converted.
"""

from __future__ import annotations

import re
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from check_wall_faces import FLIP_MASK, WALL_TILES, tile_layers  # noqa: E402

TARGET = "Structures-sortable"
HIDDEN = ("Collision", "Sort Break")


def layer_body(text: str, name: str) -> re.Match:
    pattern = r'(<layer [^>]*name="%s"[^>]*>\s*<data encoding="csv">\n)(.*?)(\n\s*</data>)' % re.escape(name)
    match = re.search(pattern, text, re.S)
    if match is None:
        raise ValueError(f"layer {name!r} is not CSV encoded")
    return match


def convert(text: str) -> tuple[str, int, int]:
    """Return (new text, tiles moved, wall tiles kept flat)."""
    root = ET.fromstring(text.encode())
    width, height = int(root.get("width")), int(root.get("height"))
    tilesets = sorted(
        (int(ts.get("firstgid")), Path(ts.get("source", ts.get("name", ""))).stem)
        for ts in root.findall("tileset")
    )

    def is_wall(gid: int) -> bool:
        gid &= FLIP_MASK
        if not gid:
            return False
        first, stem = max(t for t in tilesets if t[0] <= gid)
        return any(gid - first in ids for ids in WALL_TILES.get(stem, {}).values())

    layers = [(group, layer.get("name")) for group, layer in tile_layers(root)]
    names = [name for _, name in layers]
    if TARGET not in names:
        raise ValueError(f"no {TARGET} layer")
    if len(set(names)) != len(names):
        raise ValueError("layer names are not unique")
    grids = {name: [row.rstrip(",").split(",") for row in layer_body(text, name).group(2).split("\n")]
             for group, name in layers if group != "Game Logic"}
    target = grids[TARGET]

    moved = kept = 0
    for index, (group, name) in enumerate(layers):
        if group == "Game Logic" or name.endswith("-sortable"):
            continue
        grid = grids[name]
        above = [n for g, n in layers[index + 1:] if g != "Game Logic" and n != TARGET]
        for y in range(height):
            for x in range(width):
                if not is_wall(int(grid[y][x])):
                    continue
                if any(grids[n][y][x] != "0" for n in above) or target[y][x] != "0":
                    kept += 1
                    continue
                target[y][x], grid[y][x] = grid[y][x], "0"
                moved += 1

    for name, grid in grids.items():
        match = layer_body(text, name)
        body = "\n".join(",".join(row) + ("," if y < height - 1 else "") for y, row in enumerate(grid))
        text = text[:match.start(2)] + body + text[match.end(2):]
    return text, moved, kept


def render(text: str, map_dir: Path, out: Path) -> None:
    """Rasterize map text away from assets/: tileset paths are made absolute."""
    text = re.sub(r'source="([^"]+\.tsx)"', lambda m: f'source="{(map_dir / m.group(1)).resolve()}"', text)
    tmx = out.with_suffix(".tmx")
    tmx.write_text(text)
    hide = [arg for name in HIDDEN for arg in ("--hide-layer", name)]
    subprocess.run(["tmxrasterizer", *hide, str(tmx), str(out)], check=True, capture_output=True)


def same_pixels(before: str, after: str, map_dir: Path) -> bool:
    with tempfile.TemporaryDirectory() as tmp:
        a, b = Path(tmp) / "before.png", Path(tmp) / "after.png"
        render(before, map_dir, a)
        render(after, map_dir, b)
        result = subprocess.run(["magick", "compare", "-metric", "AE", str(a), str(b), "null:"],
                                capture_output=True, text=True)
        return result.stderr.split()[0] in ("0", "0 (0)") if result.stderr else result.returncode == 0


def main(argv: list[str]) -> int:
    write = "--write" in argv
    paths = [Path(a) for a in argv if a != "--write"]
    if not paths:
        print(__doc__)
        return 2
    if write and not (shutil.which("tmxrasterizer") and shutil.which("magick")):
        print("--write needs tmxrasterizer and magick for the pixel check", file=sys.stderr)
        return 2
    failed = 0
    for path in paths:
        before = path.read_text()
        try:
            after, moved, kept = convert(before)
        except ValueError as error:
            print(f"{path.name}: skipped, {error}")
            failed += 1
            continue
        status = f"{path.name}: moved {moved}, kept flat {kept}"
        if write and moved:
            if not same_pixels(before, after, path.parent):
                print(f"{status}; NOT written, pixels changed")
                failed += 1
                continue
            path.write_text(after)
            status += "; written, pixels identical"
        print(status)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
