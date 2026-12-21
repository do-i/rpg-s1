"""Static eventual reachability from the manifest spawn for Rusted Kingdoms.

Use four-way collision regions and directed TMX exits. A portal touching an
open tile can be approached. Bosses in reached regions can be defeated.
This does not simulate pixel movement, moving actors or battle difficulty.
"""
import argparse
import math
import xml.etree.ElementTree as ET
from collections import defaultdict
from pathlib import Path

import yaml

PACKAGE = Path(__file__).resolve().parents[1] / "assets/scenarios/rusted_kingdoms"


def read(path):
    return yaml.safe_load(path.read_text(encoding="utf8"))


def cells(layer):
    width = int(layer.get("width"))
    values = layer.findtext("data").strip().rstrip(",").split(",")
    if len(values) != width * int(layer.get("height")):
        raise ValueError("Unexpected layer size")
    for i, value in enumerate(values):
        yield (i % width, i // width), int(value)


def neighbors(x, y):
    return (x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)


def regions(name, doc):
    free = {p for p, gid in cells(doc.find(".//layer[@name='Collision']")) if not gid}
    result = {}
    while free:
        seed = free.pop()
        stack = [seed]
        while stack:
            x, y = stack.pop()
            result[x, y] = (name, seed)
            for adj in neighbors(x, y):
                if adj in free:
                    free.remove(adj)
                    stack.append(adj)
    return result


def span(obj, axis, size, tile):
    start = float(obj.get(axis))
    first = math.floor(start / tile)
    end = math.ceil((start + float(obj.get(size, 0))) / tile)
    return range(first, max(first + 1, end))


def check(package):
    manifest = read(package / "manifest.yaml")
    data = package / "data"
    paths = {p.stem: p for p in (package / "media/maps").glob("*/*.tmx")}
    maps = {p.stem: read(p) for p in (data / "maps").glob("*.yaml")}
    docs = {name: ET.parse(paths[name]).getroot() for name in maps}
    areas = {name: regions(name, doc) for name, doc in docs.items()}
    errors = []
    required = set()
    edges = []
    rewards = defaultdict(set)

    def landing(name, pos):
        region = areas[name].get(tuple(pos))
        if region is None:
            errors.append(f"{name}: blocked landing {pos}")
        else:
            required.add(region)
        return region

    start = manifest["start"]
    spawn = landing(start["map"], start["position"])
    reached = {spawn}
    if start.get("intro_dialogue"):
        intro = read(package / start["intro_dialogue"])
        warp = intro.get("on_complete", {}).get("transition")
        if warp:
            edges.append(({spawn}, landing(warp["map"], warp["position"]), {}))
    flags = set(manifest["bootstrap_flags"])
    for name, doc in docs.items():
        tile = int(doc.get("tilewidth"))
        area = areas[name]
        meta = maps[name]
        for obj in doc.findall(".//objectgroup[@name='portals']/object"):
            props = {p.get("name"): p.get("value") for p in obj.findall("properties/property")}
            if not props:  # Unlinked up/down markers in Ardel House 01
                continue
            pos = tuple(int(props["target_position_" + axis]) for axis in "xy")
            dest = landing(props["target_map"], pos)
            sources = {
                area[x, y]
                for x in span(obj, "x", "width", tile)
                for y in span(obj, "y", "height", tile)
                if (x, y) in area
            }
            rule = meta.get("portal_rules", {}).get(obj.get("name"), {})
            edges.append((sources, dest, rule))
        boss = doc.find(".//objectgroup[@name='boss_enemy']/object")
        if boss is not None:
            pos = tuple(int(float(boss.get(a)) // tile) for a in "xy")
            if pos not in area:
                errors.append(f"{name}: blocked boss {pos}")
            else:
                required.add(area[pos])
                encounter = read(data / "encount" / f"{name}.yaml")
                flag = encounter["boss"].get("on_complete", {}).get("set_flag")
                if flag:
                    rewards[area[pos]].add(flag)
        for layer in doc.findall(".//layer[@name='spawn_tile']"):
            for pos, gid in cells(layer):
                if not gid:
                    continue
                if pos not in area:
                    errors.append(f"{name}: blocked enemy {pos}")
                else:
                    required.add(area[pos])
        for npc in meta.get("npcs", []):
            if not npc.get("dialogue"):
                continue
            dialogue = read(data / "dialogue" / (npc["dialogue"] + ".yaml"))
            for entry in dialogue.get("entries", []):
                warp = entry.get("on_complete", {}).get("transition")
                if warp:
                    x, y = npc["position"]
                    sources = {area[p] for p in neighbors(x, y) if p in area}
                    dest = landing(warp["map"], warp["position"])
                    edges.append((sources, dest, npc.get("present", {})))

    # Retain all regions visited en route, including before one-way transitions.
    while True:
        before = len(reached), len(flags)
        for sources, dest, rule in edges:
            if (sources & reached and flags.issuperset(rule.get("requires", []))
                    and flags.isdisjoint(rule.get("excludes", [])) and dest):
                reached.add(dest)
        for region in reached:
            flags.update(rewards[region])
        if before == (len(reached), len(flags)):
            break
    visited = {r[0] for r in reached if r}
    errors.extend(f"{name}: unreachable map" for name in sorted(maps.keys() - visited))
    errors.extend(f"{name}: unreachable region containing {pos}"
                  for name, pos in sorted(required - reached) if name in visited)
    return errors


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path, nargs="?", default=PACKAGE)
    problems = check(parser.parse_args().package)
    print("\n".join(problems) or "All maps, landing regions and enemy spawns reachable")
    raise SystemExit(bool(problems))
