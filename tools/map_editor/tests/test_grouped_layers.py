"""Grouped Tiled layer layout: the editor must see layers nested in groups as the engine does."""

import tempfile
import unittest
from pathlib import Path
from xml.etree import ElementTree as ET

from tools.map_editor.edit import tmx_writer
from tools.map_editor.graph.tile_renderer import _layer_order
from tools.map_editor.service.portal_validation import PortalValidationError, validate_destination


def _csv(cells: list[int], width: int) -> str:
    rows = [",".join(str(cell) for cell in cells[i:i + width]) for i in range(0, len(cells), width)]
    return ",\n".join(rows)


def grouped_map(
    collision: list[int], *, foreground_visible: bool = True, portals: bool = True
) -> str:
    hidden = "" if foreground_visible else ' visible="0"'
    portal_layer = """   <objectgroup id="5" name="portals">
    <object id="1" name="exit" x="0" y="0" width="32" height="32"/>
   </objectgroup>""" if portals else ""
    zeros = _csv([0] * 4, 2)
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<map version="1.10" orientation="orthogonal" renderorder="right-down" width="2" height="2"
     tilewidth="32" tileheight="32" infinite="0" nextlayerid="20" nextobjectid="2">
 <group id="10" name="Game Logic">
  <layer id="1" name="Collision" width="2" height="2" visible="0"><data encoding="csv">
{_csv(collision, 2)}
</data></layer>
  <group id="11" name="Triggers">
{portal_layer}
  </group>
 </group>
 <group id="12" name="Ground">
  <layer id="2" name="Base" width="2" height="2"><data encoding="csv">
{zeros}
</data></layer>
 </group>
 <group id="13" name="Foreground"{hidden}>
  <layer id="3" name="Overhead" width="2" height="2"><data encoding="csv">
{zeros}
</data></layer>
 </group>
</map>
"""


class GroupedLayerTests(unittest.TestCase):
    def setUp(self) -> None:
        self._dir = tempfile.TemporaryDirectory()
        self.path = Path(self._dir.name) / "grouped.tmx"

    def tearDown(self) -> None:
        self._dir.cleanup()

    def test_layer_order_walks_groups_and_inherits_hidden_groups(self) -> None:
        root = ET.fromstring(grouped_map([0] * 4, foreground_visible=False))
        order, hidden = _layer_order(root)
        self.assertEqual(order, {"1": 0, "5": 1, "2": 2, "3": 3})
        self.assertEqual(hidden, {"3"})

    def test_destination_uses_game_logic_collision(self) -> None:
        self.path.write_text(grouped_map([0, 0, 0, 7]), encoding="utf-8")
        validate_destination(self.path, (0, 0))
        with self.assertRaises(PortalValidationError):
            validate_destination(self.path, (1, 1))

    def test_portals_are_found_and_added_inside_triggers(self) -> None:
        self.path.write_text(grouped_map([0] * 4), encoding="utf-8")
        new_id = tmx_writer.create_portal(self.path, (32, 0, 32, 32), "elsewhere", (1, 1))
        self.assertEqual(new_id, 2)
        root = ET.parse(self.path).getroot()
        self.assertIsNone(root.find("objectgroup"), "no flat portals group appears")
        portals = root.find("group[@name='Game Logic']/group[@name='Triggers']/objectgroup")
        self.assertEqual([obj.get("id") for obj in portals.findall("object")], ["1", "2"])
        tmx_writer.delete_portal(self.path, 1)
        portals = ET.parse(self.path).getroot().find(".//objectgroup[@name='portals']")
        self.assertEqual([obj.get("id") for obj in portals.findall("object")], ["2"])

    def test_missing_portals_group_is_created_inside_triggers(self) -> None:
        self.path.write_text(grouped_map([0] * 4, portals=False), encoding="utf-8")
        tmx_writer.create_portal(self.path, (0, 0, 32, 32), "elsewhere", (1, 1))
        root = ET.parse(self.path).getroot()
        self.assertIsNone(root.find("objectgroup"))
        self.assertIsNotNone(
            root.find("group[@name='Game Logic']/group[@name='Triggers']/objectgroup[@name='portals']")
        )

    def test_missing_game_logic_group_is_created_before_ground(self) -> None:
        root = ET.fromstring(grouped_map([0] * 4))
        root.remove(root.find("group[@name='Game Logic']"))
        root.insert(0, ET.Element("tileset", firstgid="1", source="tiles.tsx"))
        self.path.write_bytes(ET.tostring(root))
        tmx_writer.create_portal(self.path, (0, 0, 32, 32), "elsewhere", (1, 1))
        root = ET.parse(self.path).getroot()
        self.assertEqual([child.get("name") or child.tag for child in root],
                         ["tileset", "Game Logic", "Ground", "Foreground"])
        self.assertIsNotNone(
            root.find("group[@name='Game Logic']/group[@name='Triggers']/objectgroup[@name='portals']")
        )


if __name__ == "__main__":
    unittest.main()
