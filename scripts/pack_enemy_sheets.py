#!/usr/bin/env python3
"""Pack approved enemy pose cutouts into production v2 battler sheets.

    python3 -I scripts/pack_enemy_sheets.py ID CUTOUTS_DIR OUT_DIR [--tile 256]
    python3 -I scripts/pack_enemy_sheets.py ID CUTOUTS_DIR OUT_DIR --overwrite BASE_DIR --poses P1,P2,... [--name NAME]

CUTOUTS_DIR holds the accepted 1k cutouts: ready.png and ID-NN-<pose>.png (scripts/imggen step 2
keeps them in STAGE/ID/ID/). They are read in place, never copied.

Writes into OUT_DIR:
  ID-status.png/.tsx   4x4 tiles, index order from docs/authoring.md, tile 15 empty
  ID-attack.png/.tsx   2x1 tiles (thrust, lunge)
Layout matches shipped sheets: one shared scale (widest pose fits), feet 4px above the
cell bottom, centered on each pose's bounding box, transparent, no labels. Needs ImageMagick.
Does not touch assets/ or the ledger.

--overwrite BASE_DIR: start from the existing ID-status/-attack sheets in BASE_DIR and replace only
the tiles named by --poses; every other tile is copied unchanged. Needs ready.png plus the named
cutouts. Their scale makes the ready cutout as tall as BASE_DIR's ready tile, so a new pose keeps
the size of the shipped ones (clamped so it still fits the cell). --name NAME: the sheets in BASE_DIR
and OUT_DIR are NAME-status/-attack (default ID), e.g. cutouts of a re-roll stage ID_r2 onto ID's sheets.
"""
import argparse, os, re, shutil, subprocess, sys, glob

STATUS = ["ready","poison","sleep","stun","silence","burn","freeze","knockback",
          "taunt","guard","cover","haste","slow","regen","ko"]
ATTACK = ["attack-thrust","attack-lunge"]

def run(*a):
    return subprocess.run(a, check=True, capture_output=True, text=True).stdout

def bbox(p):
    m = re.match(r"(\d+)x(\d+)\+(\d+)\+(\d+)", run("magick", p, "-format", "%@", "info:"))
    w, h, x, y = map(int, m.groups()); return x, y, w, h

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("id"); ap.add_argument("cutouts_dir"); ap.add_argument("out_dir")
    ap.add_argument("--tile", type=int, default=256)
    ap.add_argument("--overwrite", metavar="BASE_DIR")
    ap.add_argument("--poses", default="")
    ap.add_argument("--name")
    ap.add_argument("--ready", help="--overwrite: ready cutout to scale by (default CUTOUTS_DIR/ready.png)")
    a = ap.parse_args()
    if a.overwrite: return overwrite(a)
    T = a.tile
    out = a.out_dir; os.makedirs(out, exist_ok=True)

    src = {}
    for f in glob.glob(os.path.join(a.cutouts_dir, f"{glob.escape(a.id)}-[0-9][0-9]-*.png")):
        m = re.search(r"-\d\d-(.+)\.png$", os.path.basename(f))
        if m: src[m.group(1)] = f
    ready = os.path.join(a.cutouts_dir, "ready.png")
    if os.path.isfile(ready): src["ready"] = ready
    miss = [p for p in STATUS + ATTACK if p not in src]
    if miss: sys.exit("missing poses: " + ", ".join(miss))

    # one shared scale across every pose; widest (or tallest) pose just fits
    bb = {p: bbox(src[p]) for p in STATUS + ATTACK}
    scale = min((T - 10) / max(b[2] for b in bb.values()),
                (T - 8) / max(b[3] for b in bb.values()))
    print("shared scale %.4f" % scale)

    def tile_args(p, col, row):
        x, y, w, h = bb[p]
        tw, th = max(1, round(w * scale)), max(1, round(h * scale))
        px = col * T + (T - tw) // 2
        py = row * T + (T - 4 - th)
        return ["(", src[p], "-crop", f"{w}x{h}+{x}+{y}", "+repage",
                "-filter", "Lanczos", "-resize", f"{tw}x{th}!", ")",
                "-geometry", f"+{px}+{py}", "-composite"]

    def sheet(name, poses, cols, rows):
        png = os.path.join(out, f"{a.id}-{name}.png")
        cmd = ["magick", "-size", f"{cols*T}x{rows*T}", "xc:none", "-gravity", "NorthWest"]
        for i, p in enumerate(poses): cmd += tile_args(p, i % cols, i // cols)
        subprocess.run(cmd + ["-depth", "8", png], check=True)
        tsx = os.path.join(out, f"{a.id}-{name}.tsx")
        open(tsx, "w").write(
            '<?xml version="1.0" encoding="UTF-8"?>\n'
            f'<tileset version="1.10" tiledversion="1.12.1" name="{a.id}-{name}" tilewidth="{T}" tileheight="{T}" tilecount="{cols*rows}" columns="{cols}">\n'
            f' <image source="{a.id}-{name}.png" width="{cols*T}" height="{rows*T}"/>\n</tileset>\n')
        print("wrote", png)

    sheet("status", STATUS, 4, 4)
    sheet("attack", ATTACK, 2, 1)

def overwrite(a):
    T = a.tile
    poses = [p for p in a.poses.split(",") if p]
    bad = [p for p in poses if p not in STATUS + ATTACK]
    if bad or not poses: sys.exit("--overwrite needs --poses from: " + ", ".join(STATUS + ATTACK))
    need = sorted(set(poses) | {"ready"})
    src = {}
    for p in need:
        if p == "ready": f = a.ready or os.path.join(a.cutouts_dir, "ready.png")
        else:
            i = (STATUS[1:] + ATTACK).index(p) + 1
            f = os.path.join(a.cutouts_dir, f"{a.id}-{i:02d}-{p}.png")
        if not os.path.isfile(f): sys.exit("missing cutout: " + f)
        src[p] = f
    name_ = a.name or a.id
    base = {k: os.path.join(a.overwrite, f"{name_}-{k}.png") for k in ("status", "attack")}
    for f in base.values():
        if not os.path.isfile(f): sys.exit("no existing sheet: " + f)
    # scale: the ready cutout as tall as the existing ready tile (tile 0 of the status sheet)
    m = re.match(r"(\d+)x(\d+)", run("magick", base["status"], "-crop", f"{T}x{T}+0+0", "+repage", "-format", "%@", "info:"))
    ready_h = int(m.group(2))
    bb = {p: bbox(src[p]) for p in src}
    scale = ready_h / bb["ready"][3]
    fit = min((T - 10) / max(bb[p][2] for p in poses), (T - 8) / max(bb[p][3] for p in poses))
    if fit < scale: print("scale %.4f clamped to %.4f so every new pose fits" % (scale, fit)); scale = fit
    print("overwrite scale %.4f (existing ready tile %dpx tall)" % (scale, ready_h))
    out = a.out_dir; os.makedirs(out, exist_ok=True)
    for name, order, cols in (("status", STATUS, 4), ("attack", ATTACK, 2)):
        png = os.path.join(out, f"{name_}-{name}.png")
        tsx = f"{name_}-{name}.tsx"
        open(os.path.join(out, tsx), "w").write(open(os.path.join(a.overwrite, tsx)).read())
        if not any(p in order for p in poses):
            shutil.copyfile(base[name], png); print("kept", png); continue
        cmd = ["magick", base[name]]
        for p in poses:
            if p not in order: continue
            k = order.index(p); col, row = k % cols, k // cols
            x, y, w, h = bb[p]
            tw, th = max(1, round(w * scale)), max(1, round(h * scale))
            px, py = col * T + (T - tw) // 2, row * T + (T - 4 - th)
            cmd += ["(", "-size", f"{T}x{T}", "xc:none", ")", "-geometry", f"+{col*T}+{row*T}",
                    "-compose", "Copy", "-composite", "-compose", "Over",
                    "(", src[p], "-crop", f"{w}x{h}+{x}+{y}", "+repage",
                    "-filter", "Lanczos", "-resize", f"{tw}x{th}!", ")",
                    "-geometry", f"+{px}+{py}", "-composite"]
        # no -depth: the base sheet's bit depth is kept, so untouched tiles stay pixel-identical
        subprocess.run(cmd + [png], check=True)
        print("wrote", png)

main()
