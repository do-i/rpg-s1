#!/usr/bin/env python3
"""Run Linux sweeps beside a staged rpg-s1 and write per-file usage evidence to stdout.

Stage assets with package_release_assets.py first. An open is evidence of file
access during a check, never proof of a rendered frame or a reason to prune.
"""
import argparse
import csv
import ctypes
import os
import re
from pathlib import Path
import struct
import subprocess
import sys
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict

import yaml


def observed(stage, assets):
    libc = ctypes.CDLL(None, use_errno=True)
    fd = libc.inotify_init1(os.O_NONBLOCK | os.O_CLOEXEC)
    if fd < 0:
        raise OSError(ctypes.get_errno(), "inotify_init1")
    directories = {}
    opened = defaultdict(set)
    try:
        for directory in sorted({path.parent for path in assets}):
            watch = libc.inotify_add_watch(fd, os.fsencode(directory), 0x20)  # IN_OPEN
            if watch < 0:
                raise OSError(ctypes.get_errno(), str(directory))
            directories[watch] = directory
        for command in ("validate-scenario", "map-sweep", "dialogue-sweep", "encounter-sweep"):
            subprocess.run([stage / "rpg-s1", command, "rusted_kingdoms"], cwd=stage,
                           env={**os.environ, "BEVY_ASSET_ROOT": str(stage)},
                           check=True, stdout=sys.stderr)
            while True:
                try:
                    data = os.read(fd, 65536)
                except BlockingIOError:
                    break
                offset = 0
                while offset < len(data):
                    watch, mask, _, length = struct.unpack_from("iIII", data, offset)
                    offset += 16
                    if mask & 0x4000:
                        raise RuntimeError("inotify queue overflow")
                    name = os.fsdecode(data[offset:offset + length].rstrip(b"\0"))
                    offset += length
                    if not mask & 0x40000000:
                        opened[directories[watch] / name].add(command)
            if not any(command in seen for seen in opened.values()):
                raise RuntimeError(f"{command} did not open staged files")
    finally:
        os.close(fd)
    return opened


def references(root, assets):
    refs = defaultdict(set)
    engine = Path(__file__).resolve().parents[1] / "crates/rpg-engine/src"
    for source in engine.rglob("*.rs"):
        if "tests" in source.parts or source.stem == "tests":
            continue
        production = source.read_text().split("#[cfg(test)]")[0]
        for literal in re.findall(r'"(media/[^"{}]+)"', production):
            refs[root / literal].add("rust-literal")
    refs[root.parents[1] / "settings.yaml"].add("engine-config")
    for member in yaml.safe_load((root / "data/party.yaml").read_text())["party"]:
        refs[root / f"media/images/party_portraits_large/{member['id']}_status_portrait.webp"].add("party-id")
        refs[root / f"media/images/{member['id']}_profile_small.png"].add("party-id")
    icons = root / "media/images/icons"
    for rank in ("bronze", "silver", "gold", "mastered"):
        refs[icons / f"ranks/{rank}.png"].add("rank-name")
    for folder, catalog, key in (("items", "items", None), ("spells", "classes", "abilities")):
        ids = set()
        for path in (root / "data" / catalog).glob("*.yaml"):
            data = yaml.safe_load(path.read_text())
            ids.update(row["id"] for row in (data[key] if key else data))
        for path in (icons / folder).rglob("*.png"):
            if path.stem in ids:
                refs[path].add("catalog-id")
    for path in assets:
        if path.suffix in (".tsx", ".tmx"):
            for element in ET.parse(path).iter():
                if "source" in element.attrib:
                    refs[(path.parent / element.attrib["source"]).resolve()].add("tiled")
    for path in (root / "data/enemies").glob("enemies_rank_*.yaml"):
        for enemy in yaml.safe_load_all(path.read_text()):
            base = root / "media/sprites/enemies"
            for pose in ("attack", "status"):
                refs[base / f"v2/{enemy['id']}-{pose}.tsx"].add("sprite-id")
            if enemy.get("boss"):
                refs[base / f"standee/{enemy['id']}.png"].add("boss-id")

    def visit(value, prefix, kind):
        if isinstance(value, dict):
            for child in value.values():
                visit(child, prefix, kind)
        elif isinstance(value, list):
            for child in value:
                visit(child, prefix, kind)
        elif isinstance(value, str) and "/" in value and len(value) < 240:
            refs[prefix / value].add(kind)

    for path in assets:
        if path.suffix == ".yaml":
            audio = path.parent == root / "data/audio"
            for doc in yaml.safe_load_all(path.read_text()):
                visit(doc, root / "media/audio" if audio else root, path.stem if audio else "yaml")
    return refs


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", type=Path)
    stage = parser.parse_args().stage.resolve()
    assets = sorted(p for p in (stage / "assets").rglob("*") if p.is_file())
    opened = observed(stage, assets)
    refs = references(stage / "assets/scenarios/rusted_kingdoms", assets)
    writer = csv.writer(sys.stdout)
    writer.writerow(["path", "bytes", "role", "evidence", "references", "opened_by"])
    totals = Counter()
    for path in assets:
        role = "runtime candidate"
        parts = path.relative_to(stage).parts
        if (path.suffix in (".tiled-project", ".md", ".txt", ".stamp")
                or path.name == "CREDIT" or {"credits", "map_patterns"}.intersection(parts)):
            role = "authoring or documentation"
        elif {"v2", "standee", "icons"}.intersection(parts):
            role = "optional art"
        evidence = "opened" if opened[path] else "referenced" if refs[path] else "unconfirmed"
        size = path.stat().st_size
        totals[role, evidence] += size
        writer.writerow([path.relative_to(stage), size, role, evidence,
                         " ".join(sorted(refs[path])), " ".join(sorted(opened[path]))])
    for (role, evidence), size in sorted(totals.items()):
        print(role, evidence, size, file=sys.stderr)


if __name__ == "__main__":
    main()
