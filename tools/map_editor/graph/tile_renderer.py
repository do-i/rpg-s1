"""Flat TMX rendering for editor thumbnails.

This replaces the `engine.world.tile_map.TileMap` the editor used while it lived in the
`agentic-rpg` checkout. That class loaded a map's collision grid, portal list, enemy spawn
tiles and boss marker on construction, and pulled three more engine modules in behind it --
none of which the thumbnail path ever read. It only wanted the pixel size and a composited
image.

Rendering visible tile layers and tile objects is the whole job. The editor now has no
dependency on any game engine, Python or Rust: it reads TMX and scenario YAML, and nothing else.
"""

from __future__ import annotations

from pathlib import Path
from xml.etree import ElementTree as ET

import pygame
import pytmx


class TileRenderer:
    """A TMX file's visible tiles and tile objects, composited once."""

    def __init__(self, tmx_path: str | Path) -> None:
        self._tmx = pytmx.load_pygame(str(tmx_path), pixelalpha=True)
        self.tile_width: int = self._tmx.tilewidth
        self.tile_height: int = self._tmx.tileheight
        self.width: int = self._tmx.width
        self.height: int = self._tmx.height
        # PyTMX appends object groups after tile layers and ignores group visibility;
        # retain the TMX document order and group-hidden layers explicitly.
        self._layer_order, self._group_hidden = _layer_order(ET.parse(tmx_path).getroot())

    @property
    def width_px(self) -> int:
        return self.width * self.tile_width

    @property
    def height_px(self) -> int:
        return self.height * self.tile_height

    def render(self, surface: pygame.Surface) -> None:
        """Composite layers in authored order, including chest tile objects."""
        layers = (layer for layer in self._tmx.visible_layers
                  if str(getattr(layer, "id", "")) not in self._group_hidden)
        for layer in sorted(layers, key=lambda layer: self._layer_order.get(str(layer.id), 0)):
            if isinstance(layer, pytmx.TiledTileLayer):
                for x, y, image in layer.tiles():
                    surface.blit(image, (x * self.tile_width, y * self.tile_height))
            elif isinstance(layer, pytmx.TiledObjectGroup):
                objects = layer
                if getattr(layer, "draworder", "topdown") == "topdown":
                    objects = sorted(layer, key=lambda obj: obj.y + obj.height)
                for obj in objects:
                    if obj.visible and obj.image is not None:
                        # PyTMX has already converted tile anchors to top-left.
                        surface.blit(obj.image, (obj.x, obj.y))


def _layer_order(root: ET.Element) -> tuple[dict[str | None, int], set[str | None]]:
    """Document order of tile and object layers, including those nested in layer groups,
    and the ids of layers hidden by an enclosing group (the engine hides those too)."""
    order: dict[str | None, int] = {}
    hidden: set[str | None] = set()

    def walk(node: ET.Element, visible: bool) -> None:
        for child in node:
            if child.tag == "group":
                walk(child, visible and child.get("visible", "1") != "0")
            elif child.tag in ("layer", "objectgroup"):
                order[child.get("id")] = len(order)
                if not visible:
                    hidden.add(child.get("id"))

    walk(root, True)
    return order, hidden
