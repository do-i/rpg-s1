import tempfile
import unittest
from pathlib import Path

from scripts.check_wall_faces import ROOT, check_map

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


if __name__ == "__main__":
    unittest.main()
