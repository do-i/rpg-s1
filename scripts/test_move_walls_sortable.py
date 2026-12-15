import unittest

from scripts.move_walls_sortable import convert
from scripts.test_check_wall_faces import SHRINE, layer


def two_layer_map(flat: str, sortable: str = ".../.../.../...", above: str = "") -> str:
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<map width="3" height="4" tilewidth="32" tileheight="32">
 <tileset firstgid="1" source="{SHRINE}"/>
 <group name="Game Logic">{layer("Collision", "xxx/.../.../...")}</group>
 <group name="Ground">{layer("Base", "xxx/xxx/xxx/xxx")}</group>
 <group name="Environment">{layer("Structures", flat)}</group>
 <group name="Occlusion">{layer("Structures-sortable", sortable)}{above}</group>
</map>
"""


def rows(text: str, name: str) -> list[str]:
    from scripts.move_walls_sortable import layer_body

    return layer_body(text, name).group(2).split("\n")


class MoveWallsTest(unittest.TestCase):
    def test_walls_move_and_floor_stays(self):
        text, moved, kept = convert(two_layer_map("cx./f../.../..."))
        self.assertEqual((moved, kept), (2, 0))
        self.assertEqual(rows(text, "Structures")[:2], ["0,1,0,", "0,0,0,"])
        self.assertEqual(rows(text, "Structures-sortable")[:2], ["8,0,0,", "4,0,0,"])

    def test_backing_brick_under_other_art_stays_flat(self):
        door = layer("Overlaps-sortable", "x../.../.../...")
        text, moved, kept = convert(two_layer_map("c../f../.../...", above=door))
        self.assertEqual((moved, kept), (1, 1))
        self.assertEqual(rows(text, "Structures")[0], "8,0,0,")

    def test_taken_sortable_cell_keeps_the_flat_wall(self):
        _, moved, kept = convert(two_layer_map("c../.../.../...", sortable="f../.../.../..."))
        self.assertEqual((moved, kept), (0, 1))

    def test_game_logic_is_untouched(self):
        text, _, _ = convert(two_layer_map("c../.../.../..."))
        self.assertEqual(rows(text, "Collision")[0], "1,1,1")

    def test_map_without_target_layer_is_refused(self):
        text = two_layer_map("c../.../.../...").replace("Structures-sortable", "Walls")
        with self.assertRaisesRegex(ValueError, "no Structures-sortable"):
            convert(text)


if __name__ == "__main__":
    unittest.main()
