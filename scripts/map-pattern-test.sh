#!/usr/bin/env bash
set -euo pipefail

if (( $# < 1 || $# > 2 )) || [[ ! "$1" =~ ^[a-zA-Z0-9_-]+$ ]]; then
    echo "Usage: scripts/map-pattern-test.sh MAP_ID [X,Y]" >&2
    exit 2
fi

repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
scenario="$repo_root/assets/scenarios/rusted_kingdoms"
pattern="$scenario/media/maps/map_patterns/$1.tmx"
game="$repo_root/target/debug/rpg-s1"

if [[ ! -f "$pattern" ]]; then
    echo "Unknown pattern map: $1" >&2
    exit 2
fi
if [[ ! -x "$game" ]]; then
    echo "Build the debug game first with cargo build --bin rpg-s1." >&2
    exit 1
fi

preview=$(mktemp "$scenario/media/maps/poc-pattern-test-XXXXXXXX.tmx")
map_id=${preview##*/}
map_id=${map_id%.tmx}
metadata="$scenario/data/maps/$map_id.yaml"
trap 'rm -f -- "$preview" "$metadata"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

position=$(python3 - "$pattern" "$preview" "${2:-}" <<'PY'
import os
from pathlib import Path
import sys
import xml.etree.ElementTree as ET

source, destination = map(Path, sys.argv[1:3])
document = ET.parse(source)
root = document.getroot()
width, height = int(root.attrib["width"]), int(root.attrib["height"])
collision = root.find(".//layer[@name='Collision']/data")
if collision is None or collision.get("encoding") != "csv":
    sys.exit(f"{source.name}: expected a CSV Collision layer.")
cells = [int(value) for value in collision.text.split(",") if value.strip()]
if len(cells) != width * height:
    sys.exit(f"{source.name}: Collision layer size does not match the map.")

def walkable(x, y):
    return 0 <= x < width and 0 <= y < height and cells[y * width + x] == 0

if sys.argv[3]:
    try:
        x, y = map(int, sys.argv[3].split(","))
    except ValueError:
        sys.exit("Start tile must be X,Y.")
    if not walkable(x, y):
        sys.exit(f"Start tile {x},{y} is blocked or outside the map.")
else:
    columns = sorted(range(width), key=lambda x: (abs(2 * x - width + 1), x))
    candidates = [(x, y) for y in range(height - 1, -1, -1)
                  for x in columns if walkable(x, y)]
    entrance = next(((x, y) for x, y in candidates
                     if walkable(x, y - 1) and walkable(x, y - 2)), None)
    if not candidates:
        sys.exit(f"{source.name}: no walkable start tile.")
    x, y = entrance or candidates[0]

for tileset in root.findall("tileset[@source]"):
    tileset_path = source.parent / tileset.attrib["source"]
    tileset.set("source", os.path.relpath(tileset_path, destination.parent))
document.write(destination, encoding="utf-8", xml_declaration=True)
print(f"{x},{y}")
PY
)
printf 'id: %s\nname: Pattern walkaround\n' "$map_id" > "$metadata"

cd -- "$repo_root"
"$game" play rusted_kingdoms --start-map "$map_id" \
    --start-position "$position" --party-preset solo
