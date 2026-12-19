import tempfile
import unittest
from pathlib import Path

from scripts.check_wall_faces import ROOT, check_map, check_stair_portals

PATTERNS = ROOT / "assets/scenarios/rusted_kingdoms/media/maps/map_patterns"
SHRINE = "../tilesets/burned_shrine/burned-shrine.tsx"
GID = {"c": 1 + 7, "f": 1 + 3, "x": 1, ".": 0}  # burned-shrine cap 7, face 3, floor 0


def grid(rows: str) -> str:
    """'/'-separated rows of GID letters as Tiled CSV."""
    return "\n".join(",".join(str(GID[ch]) for ch in row) for row in rows.split("/"))


def layer(name: str, rows: str) -> str:
    return f'<layer name="{name}" width="3" height="4"><data encoding="csv">\n{grid(rows)}\n</data></layer>'


def tiny_map(walls: str, layer_name: str = "Structures-sortable", logic: str = "", above: str = "") -> str:
    """A 3x4 map with floor everywhere and `walls` painted on `layer_name`.

    `logic` adds Game Logic layers (Collision / Sort Break); `above` adds a door layer
    drawn over the walls, standing in for an arch over backing brick.
    """
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<map width="3" height="4" tilewidth="32" tileheight="32">
 <tileset firstgid="1" source="{SHRINE}"/>
 <group name="Game Logic">{logic}</group>
 <group name="Ground">{layer("Base", "xxx/xxx/xxx/xxx")}</group>
 <group name="Occlusion">{layer(layer_name, walls)}{above}</group>
</map>
"""


class WallFacesTest(unittest.TestCase):
    def check(self, walls: str, **kwargs) -> list[str]:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "m.tmx"
            path.write_text(tiny_map(walls, **kwargs))
            return check_map(path)

    def test_reference_patterns_are_clean(self):
        for path in sorted(PATTERNS.glob("*.tmx")):
            with self.subTest(path.name):
                self.assertEqual(check_map(path), [])

    def test_cap_with_face_below_passes(self):
        self.assertEqual(self.check("ccc/fff/.../..."), [])

    def test_cap_directly_on_floor_is_reported(self):
        self.assertEqual(self.check(".../cc./.../..."), ["m.tmx: cap-over-floor at y=1 x=0-1"])

    def test_wall_on_a_flat_layer_is_reported(self):
        self.assertEqual(
            self.check("c../f../.../...", layer_name="Structures"),
            ["m.tmx: wall-not-sortable at y=0 x=0", "m.tmx: wall-not-sortable at y=1 x=0"],
        )

    def test_backing_brick_behind_a_door_may_stay_flat(self):
        door = layer("Door-sortable", "x../x../.../...")
        self.assertEqual(self.check("c../f../.../...", layer_name="Structures", above=door), [])

    def test_stacked_walls_with_unbroken_collision_need_a_sort_break(self):
        collision = layer("Collision", "x../x../x../x..")
        self.assertEqual(
            self.check("c../f../c../f..", logic=collision),
            ["m.tmx: missing-sort-break at y=2 x=0"],
        )

    def test_sort_break_on_the_lower_cap_passes(self):
        logic = layer("Collision", "x../x../x../x..") + layer("Sort Break", ".../.../x../...")
        self.assertEqual(self.check("c../f../c../f..", logic=logic), [])

    def test_collision_gap_between_stacked_walls_needs_no_sort_break(self):
        collision = layer("Collision", "x../x../.../x..")
        self.assertEqual(self.check("c../f../c../f..", logic=collision), [])

    def check_watch_vault(self, cells: list[list[int]], cap_atlas: str = "watch-vault-wall-top") -> list[str]:
        csv = "\n".join(",".join(str(gid) for gid in row) for row in cells)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "m.tmx"
            path.write_text(f"""<map width="{len(cells[0])}" height="{len(cells)}" tilewidth="32" tileheight="32">
 <tileset firstgid="1" source="{cap_atlas}.tsx"/>
 <tileset firstgid="15" source="wardens-vaults.tsx"/>
 <group name="Occlusion">
  <layer name="Structures-sortable"><data encoding="csv">{csv}</data></layer>
 </group>
</map>
""")
            return check_map(path, watch_vault_geometry=True)

    def test_watch_vault_cap_turn_with_flipped_end_pieces_passes(self):
        corner, end = 1 + 4, 1 + 13
        horizontal, vertical, diagonal = 0x80000000, 0x40000000, 0x20000000
        self.assertEqual(self.check_watch_vault([
            [corner, end | horizontal, 0],
            [end | diagonal | vertical, 0, 0],
            [0, 0, 0],
        ]), [])

    def test_watch_vault_detects_spurious_trim_and_missing_exposed_trim(self):
        # A north-and-east corner used as fill between two cap ends.
        end, wrong_fill = 1 + 13, 1 + 6
        self.assertEqual(self.check_watch_vault([
            [0, 0, 0],
            [end, wrong_fill, end | 0x80000000],
            [0, 0, 0],
        ]), [
            "m.tmx: cap-trim-on-join-E at y=1 x=1",
            "m.tmx: cap-untrimmed-edge-S at y=1 x=1",
        ])

    def test_watch_vault_detects_missing_inside_bevel_and_brick_course(self):
        wall_side, end, base = 1 + 9, 1 + 13, 15 + 9
        findings = self.check_watch_vault([
            [wall_side, end | 0x80000000, 0],
            [end | 0x60000000, 0, 0],
            [0, 0, base],
        ])
        self.assertIn("m.tmx: cap-missing-inside-bevel-SE at y=0 x=0", findings)
        self.assertIn("m.tmx: base-missing-upper-face at y=2 x=2", findings)

    def test_watch_vault_recognizes_a_lowered_lookout_sill(self):
        cap_end, cap_sill = 1 + 7, (1 + 6) | 0x20000000
        brick_left, brick_right = 15, 17
        base = 15 + 7
        west_end = cap_end | 0x80000000
        for width in (1, 2, 3):
            with self.subTest(width=width):
                self.assertEqual(self.check_watch_vault([
                    [west_end, cap_end] + [0] * width + [west_end, cap_end],
                    [brick_left, brick_right] + [cap_sill] * width + [brick_left, brick_right],
                    [base] * (width + 4),
                ], cap_atlas="hearth-fort-wall-top"), [])

    def test_stair_portals_check_tread_trigger_and_arrival_facing(self):
        def map_xml(target: str, trigger_y: int, facing: str) -> str:
            return f"""<map width="3" height="4" tilewidth="32" tileheight="32">
 <tileset firstgid="1" source="../shared/stairs.tsx"/>
 <group name="Game Logic">
  <objectgroup name="portals">
   <object id="1" x="32" y="{trigger_y}" width="32" height="32"><properties>
     <property name="target_map" value="{target}"/>
     <property name="target_position_x" value="1"/>
     <property name="target_position_y" value="3"/>
     {facing}
   </properties></object>
  </objectgroup>
 </group>
 <group name="Environment">
  <layer name="Structures"><data encoding="csv">1,2,3,4,5,6,7,8,9,0,0,0</data></layer>
 </group>
</map>"""
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "source.tmx"
            target = Path(tmp) / "target.tmx"
            down = '<property name="target_facing" value="down"/>'
            source.write_text(map_xml("target", 32, ""))
            target.write_text(map_xml("source", 64, down))
            self.assertEqual(check_stair_portals([target]), [
                "source.tmx: portal 1: stair trigger must meet the south edge of tread (1, 2)",
                "source.tmx: portal 1: stair exit requires target_facing=down",
            ])
            source.write_text(map_xml("target", 64, down))
            self.assertEqual(check_stair_portals([target]), [])


if __name__ == "__main__":
    unittest.main()
