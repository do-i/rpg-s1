---
name: wall-layer-pass
description: Move a map's wall tiles to Structures-sortable and validate them. Use when converting maps to the all-walls-sortable rule, fixing wall-not-sortable / cap-over-floor / missing-sort-break findings, or adding a wall tileset to the wall checker.
---

# Wall layer pass

Rule: every wall tile on every map sits on `Structures-sortable`. South walls draw
over Aric, north walls behind him, and bumpy walls need both. The one exception
is backing brick under a door or arch, which stays flat: two sortable tiles with
the same footing z-fight. Never add collision to hide a walk-behind spot.

## Steps, per batch of maps that share a tileset

1. **Classify the tileset** if it is not already in `WALL_TILES` in
   `scripts/check_wall_faces.py`. List its cap (top) and face (brick and base)
   tile ids; props, doors and braziers stay unlisted. Then run
   `python3 -m unittest scripts/test_check_wall_faces.py`; the map_patterns
   reference maps must stay clean.
2. **Dry run**: `scripts/move_walls_sortable.py <maps>` prints moved and kept-flat
   counts. A map without a `Structures-sortable` layer is skipped: ask the owner
   to add the layer in Tiled, under the Occlusion group.
3. **Write**: `scripts/move_walls_sortable.py --write <maps>`. It renders each
   map before and after and saves only when the pixels are identical.
4. **Check the walls**: `scripts/check_wall_faces.py <maps>`. Fix what it reports:
   - `cap-over-floor`: the wall is missing its face rows. Paint brick and base
     under the cap; ask the owner if the layout is unclear.
   - `missing-sort-break`: paint the lower wall's cap cell on the `Sort Break`
     layer (collision.tsx tile; the layer is hidden with tint `#3d8bff`).
   - `wall-not-sortable`: the tile was kept flat. Look at why before moving it.
5. **Refresh the ledger**: `scripts/update_asset_hashes.py --write`.
6. **Game checks**: `cargo run -q --bin rpg-s1 -- validate-scenario` (0 errors)
   and `cargo run -q --bin rpg-s1 -- map-sweep` (all pass).
7. **Show the owner** a render of anything that changed beyond a layer move, in
   `temp/<dated dir>/NNN_name.png`, then launch the map for an in-game check:
   `cargo run -q --bin rpg-s1 -- play rusted_kingdoms --party-preset solo
   --start-map <map_id> --start-position X,Y` with `RPG_S1_SAVE_DIR` and
   `RPG_S1_CONFIG_DIR` pointed at a temp dir.

Commit scripts and maps separately, one-line messages.
