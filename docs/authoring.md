# Authoring guide

How to make content for a scenario package: maps, things placed on maps, sprites,
and battle effects. Paths are relative to `assets/scenarios/rusted_kingdoms/`.

- [Map layers](#map-layers)
- [Conditional portals](#conditional-portals)
- [Collision](#collision)
- [Placing art](#placing-art)
- [Buildings and doorways](#buildings-and-doorways)
- [Occlusion and Y-sorting](#occlusion-and-y-sorting)
- [Treasure boxes](#treasure-boxes)
- [Signs](#signs)
- [NPCs](#npcs)
- [Floor tileset](#floor-tileset)
- [Enemy battler sheets](#enemy-battler-sheets)
- [Haste, Slow, and Regen](#haste-slow-and-regen)
- [Testing edits with hot reload](#testing-edits-with-hot-reload)

## Map layers

Every playable map and the editor template use this grouped layout, shown **top to
bottom as in Tiled's Layers panel**. TMX stores it in reverse (first element drawn
first). Any layer or group may be absent, but whatever is present must sit at this
path and in this order; the loader rejects anything else.

```text
Occlusion             group
├── Structures-sortable    tile layer
└── Overlaps-sortable      optional tile layer
Environment           group
├── item_boxes        object layer
├── Decorations       tile layer
├── Structures        tile layer
└── Shadows           tile layer
Ground                group
├── Details           tile layer
├── Features          tile layer
├── Variation         tile layer
└── Base              tile layer
Game Logic            group
├── Bridges           optional object layer, hidden
├── Collision         tile layer, hidden
├── Sort Break        optional tile layer, hidden
├── Stairs            optional object layer, hidden
├── Triggers          group
│   └── portals       object layer
└── Spawn Points      group
    ├── spawn_tile    tile layer, hidden
    └── boss_enemy    object layer
```

| Layer | Rendering | Movement |
| --- | --- | --- |
| `Structures-sortable` | Visible art sorts relative to actors at its footing | Does not block |
| `item_boxes` | Chest tile objects below overhead art | Paint collision beneath each chest's center tile |
| `Decorations` | Below characters; candles, signs, low objects, and object bases | Does not block |
| `Structures` | Below Decorations; walls, buildings, and fixed supporting surfaces | Does not block |
| `Shadows` | Cast shadows above the ground, below structures | Does not block |
| `Details` | Flat ground scatter (flowers, pebbles) that must stay under structures | Does not block |
| `Features` | Paths and terrain overlays, where needed | Does not block |
| `Variation` | Base-floor variation | Does not block |
| `Base` | Base floor or landscape | Does not block |
| `Collision` | Hidden (`visible="0"`); solid footprints only | Every nonzero tile blocks movement |
| `portals` | Object layer for transition triggers | Defines map connections |
| `spawn_tile` | Hidden encounter markers, where needed | Does not block |
| `boss_enemy` | Optional object layer for boss markers | Defines boss encounters |

Group and layer names are exact and case-sensitive, and each appears at most once per
map. **New layer or group names require the owner's explicit permission.** Discuss a
layout that cannot fit these layers before adding one.

- `Decorations` draws above `Structures` so signs and cookware can sit on walls and
  counters. `Details` is for new ground scatter that must stay *under* structures, not
  for decoration.
- `item_boxes` lives in `Environment` after `Decorations`, so chests draw above the floor
  and below `Occlusion`.
- Groups may set only `id`, `name`, `visible` and `locked`. The loader rejects offsets,
  opacity, tint and parallax on a group rather than ignoring them.
- Visibility is inherited: a layer renders only if it and every enclosing group are
  visible, so saving a map with a group hidden hides it in game too. Keep `Collision`
  and `spawn_tile` hidden and everything else visible.
- Code looks layers up by role (`TmxLayerRole` in `rpg-content`), never by a literal
  name, and searches nested groups for object layers (Python:
  `root.iter("objectgroup")`, not `root.findall("objectgroup")`).

The runtime finds map transitions by the plural name `portals`. Objects and object
groups may use Tiled's `visible="0"` to hide their editor markers; this does not
disable portal triggers or other gameplay objects.

Editor-only map templates live in `media/map_templates`, outside the playable
`media/maps` directory. They keep placeholder portal properties for authors to
replace and are excluded from release payloads.

Playable maps are grouped by town or zone number: `town_01_ardel_house_02` lives at
`media/maps/town_01/town_01_ardel_house_02.tmx` and `zone_10_hearth_descent_03` at
`media/maps/zone_10/zone_10_hearth_descent_03.tmx`. The folder comes from the map id, so a
new map goes in the folder its id names; ids outside the `town_NN_` and `zone_NN_` pattern stay
in `media/maps` itself. Tileset paths inside a grouped map start with `../../`.

## Conditional portals

Keep portal rectangles and the three required destination properties (`target_map`,
`target_position_x`, `target_position_y`) in TMX. The optional string `target_facing`
sets the arrival direction to `up`, `down`, `left`, or `right`. With no override, the
actor keeps the approach direction. To restrict walking through one
exit, give its object a unique name in the `portals` group and add an optional rule
in the same-stem `data/maps/<map_id>.yaml`:

```yaml
portal_rules:
  exit_zone_09_marshal_camp:
    requires: [boss_zone09_defeated]
```

This example uses the flag the Blackhorn Chief already sets on victory. Rule keys
match the exact, case-sensitive TMX **object name**, even when several exits share
a destination. Scenario validation and map-sweep report unmatched or ambiguous
names. A map without `portal_rules`, or a portal without a rule, stays open.

For the shared 3×3 stone stairs, align the trigger to the south edge of the
center tile on the bottom row. Use a clear landing south of the destination
stair and set the incoming portal's `target_facing` to `down`. Run
`python scripts/check_wall_faces.py --stair-portals path/to/map.tmx` to check the
map's incoming and outgoing connections.

Dialogue uses the same flags. For example, on the actual permission-granting branch
of a chief's dialogue (after accepting, if the player can refuse):

```yaml
on_complete:
  set_flag: chief_basement_permission
```

Then in that town's map metadata, using its basement portal's object name:

```yaml
portal_rules:
  enter_basement:
    requires: [chief_basement_permission]
```

All `requires` flags must be set. Optional `excludes: [bridge_broken]` blocks entry
when any listed flag is set. Both lists default to empty; use lists, not scalar or
null shorthand. There is no `condition:` wrapper or per-rule message field.

A locked exit shows “This route is locked. You cannot pass yet.” once per approach,
before any fade, door sound, or destination load. Leave the trigger to hear from it
again. If the flags unlock it while you still touch it, it transitions after the
message or other overlay closes. Conditions always read the current saved story
flags; no save migration is needed.

Rules restrict walking through that particular portal. They do not lock the
destination globally or change Fly, Sail, Warp, or dialogue-driven arrivals. Keep
separate physical NPC gates, such as the Cinder Marshal, where authored.

## Collision

Use the single 32×32 opaque red (`#FF0000`) tile from `collision.tsx` to paint blocked
cells. Select it from the `collision` tileset rather than assuming it has GID 1,
because global IDs vary by map. Show the layer in Tiled to edit it, and hide the art
layers above it or use layer isolation to see the mask clearly.

Keep `visible="0"` when saving. The game blocks on any nonzero tile ID, regardless of
color or visibility. A visible `Collision` layer still blocks; move any artwork on it
into a visible art layer before hiding it.

## Placing art

Keep map tileset TSX files beside their atlas images in a subdirectory of
`media/tilesets/`. Name themed folders for their location using underscores,
such as `ancient_ruins/`. Use `shared/` for general-purpose sets and
`stamps/` for editor stamps.

- Put terrain artwork in `Features` and its opaque backing in `Base`. Keep
  structural tiles in `Structures`, above terrain on every map.
- Keep wall tiles in `Structures` and candles or signs in `Decorations`. Their
  transparent pixels reveal the wall beneath, so an inn sign can share a cell with
  its building wall.
- Fixed surfaces can support decoration in the same cell: a kitchen counter belongs
  in `Structures` when separate cookware occupies `Decorations` above it.
  Freestanding low furniture and fallen logs stay in `Decorations`. Older maps
  may use the equivalent `Objects` layer.
- Continue interior floor tiles beneath separated furniture to avoid transparent gaps.

Keep every complete object instance on one art layer. When two instances overlap,
move the whole rear instance to a secondary layer so it stays together.

**Tall objects:** put the full artwork on a sortable layer, and paint the solid
footprint in `Collision`. Trees, columns, and other props can share
`Occlusion / Structures-sortable` wherever their artwork occupies different
cells. Put whole rear objects on `Occlusion / Overlaps-sortable` when they share
cells with front objects. Place it directly below `Structures-sortable` in Tiled. Keep fixed, low props in `Decorations` and place static
overhead art in an unsuffixed layer under `Occlusion`.

## Buildings and doorways

Follow the `town_05_ashenveil` layout: leave the topmost roof row walkable so
characters can walk behind it, while the remaining roof and wall footprint stays
solid. Every lower door tile must be free of collision.

Place each building entrance portal in a thin strip inside the bottom of the lower
door tile, spanning both tiles for a double door. In all towns, inset the strip four
pixels from each side, start it 24 pixels down the tile, and make it six pixels tall.
Leave a gap above the pavement: portal contact includes edges, so extending the
trigger to the tile boundary would also catch sideways passersby. Verify sideways
passage and walking north into every entrance with the player's foot rectangle.

Regional map-edge transitions and interior exits keep their separately authored
positions.

## Occlusion and Y-sorting

Unsuffixed tile layers under `Occlusion` draw at a fixed depth in front of
Aric. Unsuffixed art under `Ground` and `Environment` draws at a fixed depth
behind him. Append the exact suffix `-sortable` to an art layer in any of
those three groups to sort its tiles against Aric's feet.

For example, Pattern 11 puts the wall cap, face, and base artwork together
in `Occlusion / Structures-sortable`. Keep fixed and sortable artwork in separate
layers when they occur in the same group. Put the visible tiles of trees, walls,
and buildings that Aric can walk around on sortable layers, so he can pass
behind and in front of the whole object. Red `Collision` tiles still control
movement.

The engine derives each sortable tile's footing from the map itself. It walks
down the tile's column through the object's art to the first `Collision` cell,
and the bottom edge of that cell is the footing. Aric draws in front of the
tile when his collision centre is below that line, and behind it otherwise. A
tile with no collision below it sorts at its own bottom edge.

Collision belongs to the sortable layer whose object ends on it. A tree root
on `Overlaps-sortable` behind a roof on `Structures-sortable` is the tree's
footing, not the roof's.

When one object's top cell shares a row with the object above it on the same
layer, such as a spiral wall's cap sitting on the previous wall's base, paint
that cell in the hidden `Game Logic / Sort Break` tile layer. A painted cell
starts a new object: the art above it is one object, and the painted cell and
the art below it are the next. A map has at most one `Sort Break` layer, shared
by every sortable layer.

Maps and tile sheets carry no other sorting data. Tile sheets may not have
custom properties. Map objects may only carry `target_map`,
`target_position_x`, `target_position_y`, `target_facing` and `item_box_id`, and
tile layers none.

To walk Pattern 11 in game, run
`scripts/map-pattern-test.sh 11-one-tile-spiral` after building the debug game.

## Bridges

Aric can walk on a bridge and under it. Draw one tile-aligned rectangle per deck in
`Game Logic / Bridges`, covering the deck art between the two terraces. A bridge is one
tile wide: its long side gives the direction of travel, and the cell just past each short
end is a landing.

- Stepping onto the deck from a landing puts Aric on top. Only the side rails stop him
  there, so Collision is ignored on the deck.
- Entering the rectangle from a long side puts him under the deck. Collision applies, and
  both landings act as walls.
- Collision under a deck describes the floor only. Leave the passage open and block any
  cliff face the deck crosses. Landings must be open.
- Keep the deck art on a sortable layer. Inside the rectangle it sorts at the deck's south
  edge, so it covers anyone under the deck and stays below Aric when he is on top.

Portals, NPC talk and enemy contact are off while Aric is on a deck. Pattern 19
(`map_patterns/19-island-bridges.tmx`) shows both orientations, each joining two terraces of
the same level.

## Stairs

A stair is a lane: Aric gets on and off only at its ends, never part-way down. Draw one
tile-aligned rectangle per stair run in `Game Logic / Stairs`, covering every step from
the head to the foot. Stairs always run north to south, at any width; the full-width row
just north of the rectangle and the one just south are its landings.

- Stepping in from a landing puts Aric on the stair. While his centre is on it, both
  sides are walls for his whole feet rectangle, so he can turn back but not hop off.
- Stepping in from either side is blocked. That leaves the cells beside a stair cut free
  to stay walkable, so cliff edges along a stair need no extra Collision.
- Collision still applies on a stair: keep the steps and both landings open.
- Two stairs may share a landing row, but a stair's steps may not cover another stair or
  its landings, nor any bridge deck or bridge landing.
- The lane rule is Aric's only: NPC and enemy movement ignores it, so keep their wander
  areas on one level, clear of stairs.

Pattern 19 shows stairs of every width on island tiers whose upper levels sit flush with
the level below on the back and both sides, so only the south-facing ledges are walkable.

## Treasure boxes

Chests are tile objects in the `item_boxes` object layer inside `Environment`, below
`Occlusion` so canopies and roofs can cover them. Each object has a **Name** unique within its map,
which identifies the physical chest in saves, and a string property `item_box_id`,
which selects a reusable contents definition. Objects on any map may share a definition
while opening independently.

```yaml
# data/item_boxes.yaml, selected by manifest refs.item_boxes
item_boxes:
  supplies:
    loot:
      items:
        - id: potion
          qty: 2
```

Definitions contain loot, optional traps, and optional `present` flag conditions.
Editing a shared definition affects every placement.

To add a chest in Tiled:

1. Select the `item_boxes` object layer.
2. Select the closed tile in the `item_box` tileset and press **T** (Insert Tile).
3. Place a 32×32 tile object, unscaled and unrotated, with a unique Name. The next tile
   after the closed image is its opened frame.
4. Add the string property `item_box_id` with a key from the contents catalog.
5. Paint a `Collision` tile at the tile containing the image's center. Keep an adjacent
   standing tile open so the player can interact.

Tile objects use Tiled's bottom-left anchor, so a default object's center is at
`(x + offsetx + 16, y + offsety - 16)` in map pixels. That center tile is used for both
interaction and collision, and collision stays after opening.

Renaming an object makes it a new chest for save purposes, because names are the
opened-box keys in saves. Changing only `item_box_id` keeps
the opened state. Packages without `refs.item_boxes` use the older per-map YAML format.

## Signs

Signs are visible decoration; their tileset IDs identify interactions. Each board can
use `data/dialogue/sign_<map_id>_<x>_<y>.yaml`, where `x,y` are its zero-based tile
coordinates and the dialogue ID matches the filename. Boards without that file use
`sign_<map_id>.yaml`. Moving a board also means moving or rewriting its dialogue file.
Restart after adding files so the scenario inventory discovers them.

Give every entry a `title:`; it appears on the name line, above `lines:`. The painting
beside the text is the map's `sign_portrait: media/images/sign_portraits/<area>.webp`,
256×256 and shared by every sign in that town or zone. A test fails without either.

## NPCs

**Position.** `position: [x, y]` in map YAML is the tile the NPC stands on, as shown in
Tiled. Its 20×18 collision box is centered on that tile, and its 64×64 sprite rises above
it, the same as the player. Choose a tile without collision, except for a keeper behind a
counter. A wandering NPC starts there and stays within its `range`.

To let the player reach an NPC only from the south, put a wall or pillar behind it and a
small prop with Collision on each side, such as the candles in `zone_10_hearth_descent_01`.

**Portrait.** `portrait: media/images/npc_portraits/<area>_<name>.webp` is the painted face
shown beside the NPC's dialogue: 256×256, head and shoulders, looking at the player. Every
person needs one, and there is no fallback; a test fails without it. Give each person their
own, designed from their job and lines rather than from the sprite, and reuse it wherever
they appear. Objects that talk use `media/images/sign_portraits/object_<name>.webp`. Party members
use their own `media/images/<id>_profile.png` (256×256); `<id>_profile_small.png` (104×104) is
the same picture for spots under about 100 px. Shops and services show a
placeholder letter instead of a face.

**Appearance.** Every NPC needs a visible face, so no full-face helmets. Prefer a
sprite no other NPC on the map uses.

- Town NPCs should use unarmed civilian sprites, such as
  `village_female_person_apron_keeper` and `village_male_person_plain_dark_hair`.
- NPCs on `zone_*` maps outside towns must carry weapons and wear armor, including in
  caves, ruins, and the final story areas. Use the sword fighters, the axe fighter,
  `knight_01`, `plate_knight_mace_knight`, or `plate_knight_open_helmet`. The
  `female_sword_fighter_armored_katana` sheet has no visible weapon, so it does not
  qualify. Hearth Descent memories use these armed appearances too.

These sprites in `media/sprites/npc/` are reserved for their shop maps:

| Sprite | Role |
| --- | --- |
| `merchant_base` | Item shopkeeper |
| `merchant_wealthy_bowler` | Magic Core shopkeeper |
| `male_blond_01` | Weapon shopkeeper |
| `farmer_male_base` | Armor shopkeeper |
| `female_wiz_01` | Apothecary |
| `merchant_traveling_merchant` | Reserved merchant appearance |

## Floor tileset

`media/tilesets/shared/floor.png` uses 32×32 tiles, 16 columns and 12 rows. IDs are zero-based
Tiled local IDs; rows and columns are one-based. ID 191 is empty and is used for
transparent floor cells.

| Group | IDs | Layout |
| --- | --- | --- |
| Frequently used wood | 2 | Row 1, column 3 |
| Other wood textures | 3–6 | Row 1; columns 1–2 and 8–13 are empty |
| Nave flagstones | 16, 17, 32, 33 | 2×2, rows 2–3, columns 1–2 |
| Aisle flagstones | 18, 19, 34, 35 | 2×2, rows 2–3, columns 3–4 |
| Sanctuary flagstones | 20, 21, 36, 37 | 2×2, rows 2–3, columns 5–6 |
| Sandy ground | 22 | Row 2, column 7 |
| White hex-circle | 39–41, 55–57, 71–73 | 3×3 from row 3, column 8 |
| Cyan hex-circle | 42–44, 58–60, 74–76 | 3×3 from row 3, column 11 |
| Rope bridge | 45–47, 61–63, 77–79 | 3×3 from row 3, column 14 |
| Vertical rope bridge | 93–95, 109–111, 125–127 | 3×3 from row 6, column 14 |
| Bordered cave ground | 80–82, 96–98, 112–114 | 3×3, rows 6–8, columns 1–3 |
| Rock object with rubble base | 83–85, 99–101, 115–117, 131–133 | 3×4, rows 6–9, columns 4–6 |
| Blue stepping stones | 88, 89, 104, 105 | 2×2, rows 6–7, columns 9–10 |
| Additional cave ground | 128–130 | Row 9, columns 1–3 |

The floor atlas holds no pre-shaded tiles. Paint the plain floor tile and put the shadow
on the `Shadows` layer with `shadow.tsx`; a wall on the left casts tile 1.

Place the rock object and rope bridges as complete blocks, and author their collision
separately. Repeat the row `109 110 111` to extend the vertical bridge. The stamps
`stamps/bridge_short.stamp` and `stamps/bridge_long.stamp` place the horizontal bridge.

## Item icons and gendered body armor

Item icons live under `media/images/icons/items/`, named `{item id}.png`:

| Folder | Holds |
| --- | --- |
| `equipment/` | Weapons, shields, helmets, accessories, and co-ed body armor |
| `equipment/male/`, `equipment/female/` | Body armor only that gender can wear |
| `non_equipment/` | Everything else |

The folder decides the gender, so moving an icon is the whole change. `scripts/build.sh`
and `scripts/run.sh` then run `scripts/sync_item_icons.py --write`, which sets `gender:` in
the item's YAML, repoints its [ledger](asset-license-inventory.md) row, and stages the moved
icon. Do not edit `gender:` by hand; CI runs `--check` and fails if it disagrees with the
folder. Gender folders accept body armor only.

Armor already worn in an older save stays on until taken off. A party member may not start
in `party.yaml` wearing armor for another gender; `validate-scenario` reports that.

## Enemy battler sheets

Every enemy needs a v2 status sheet at `media/sprites/enemies/v2/{id}-status.tsx`;
`validate-scenario` reports one that is missing. The `{id}-attack.tsx` sheet is optional.
Field enemies are never drawn, so they have no world sheet. Each v2 tile is 256×256. Poses share one scale, set by the widest pose, and
feet sit 4 pixels above the bottom of the cell. Sheets are transparent, with no labels
or grid lines.

Work on sheets under `temp/`, which git ignores. Copy approved sheets into `v2/`, and give
every copied PNG and TSX a row in the [asset ledger](asset-license-inventory.md).

To re-roll poses of a shipped enemy (`scripts/imggen ID 1 --overwrite POSE...`), every pose
is edited from `raw/ready.jpg` in the stage folder. If that file is missing or no longer
matches the shipped art, make it from tile 0 of the status sheet: a 1024×1024 flat magenta
canvas with the figure centred, about 80% of the canvas height.

**Status sheet:** 1024×1024, 4 columns, 16 tiles. `index = row * 4 + col`.

| Index | Pose | Engine value |
| ---: | --- | --- |
| 0 | Ready | no status |
| 1 | Poison | `StatusEffect::Poison` |
| 2 | Sleep | `StatusEffect::Sleep` |
| 3 | Stun | `StatusEffect::Stun` |
| 4 | Silence | `StatusEffect::Silence` |
| 5 | Burn | `StatusEffect::Burn` |
| 6 | Freeze | `StatusEffect::Freeze` |
| 7 | Knockback | `StatusEffect::Knockback` |
| 8 | Taunt | `StatusEffect::Taunt` |
| 9 | Guard | `StatusEffect::DamageReduction` |
| 10 | Cover | `StatusEffect::RedirectDamage` |
| 11 | Haste | `StatusEffect::Haste` |
| 12 | Slow | `StatusEffect::Slow` |
| 13 | Regen | `StatusEffect::Regen` |
| 14 | KO | knocked out, not a `StatusEffect` |
| 15 | empty | unused |

`AttackModifier`, `DefenseModifier`, `MagicResistanceModifier`, and `HitChanceModifier`
stay on tile 0, because their badges already carry the sign.

When several statuses are active, the first match wins: KO if health is 0, then Freeze,
Sleep, Stun, Burn, Poison, Silence, Knockback, Cover, Taunt, Guard, Slow, Haste, Regen.

**Attack sheet:** 512×256, 2 columns, 1 row. `index = col`.

| Index | Pose | When it plays |
| ---: | --- | --- |
| 0 | Thrust: a one-hand downward chop | basic attack, `AttackKind::Thrust` |
| 1 | Lunge: a wide step, both hands on the sword, point toward the viewer's right | the lunge ability, `AttackKind::Spellcast` |

## Haste, Slow, and Regen

These timed effects work on living party members and enemies. They are battle-only,
cleared by knockout, and never copied to the party's persistent field statuses.

| Effect | Tuning | Timing |
| --- | --- | --- |
| Haste | 1.5 times turn-priority speed | Begins next round, lasts 3 full rounds |
| Slow | 0.5 times turn-priority speed | Begins next round, lasts 3 full rounds |
| Regen | 5% maximum HP per recipient turn | Heals at the end of the recipient's next 3 turns |

- Turn order is rebuilt between rounds. Every actor still gets one turn per round.
- Speed modifiers do not change the DEX used for accuracy, critical chance, or fleeing.
- Reapplying replaces strength and refreshes duration; it does not stack. Haste and Slow
  replace each other. Cure removes all three. Constructs are immune to Slow.
- Regen rounds down to whole HP with a minimum of 1, caps at maximum HP, and never
  revives. Damage-over-time resolves first, so a lethal tick prevents healing.

Tuning belongs on the individual skill or enemy move, not in `data/balance.yaml`.

```yaml
# Player skill. Haste uses type: buff; Slow uses type: debuff, target: single_enemy,
# and modifier: 0.50.
effect:
  target: single_ally
  stat: speed
  modifier: 1.50
  duration_turns: 3
```

```yaml
# Player skill, type: buff.
effect:
  target: single_ally
  regen_hp_pct: 0.05
  duration_turns: 3
```

```yaml
# Enemy move. Targets are relative to the caster: party means its allies and
# all_enemies means its opponents. An effect move deals no incidental attack damage.
- action: ability
  id: regen
  weight: 20
  effect: { target: self, regen_hp_pct: 0.05, duration_turns: 3 }
```

Speed multipliers must be positive and finite: below 1 is Slow, 1 or above is Haste.
Regen must be above 0 and at most 1. Durations must be positive integers. Invalid or
mixed mappings fail YAML loading.

## Testing edits with hot reload

Set `RPG_S1_HOT_RELOAD` to reload scenario files without rebuilding Rust:

```sh
RPG_S1_HOT_RELOAD=1 cargo run -- play rusted_kingdoms
```

The game polls the package for YAML, TMX, TSX, PNG/WebP, audio, and font changes every
0.5 seconds while the world is idle. Reload waits until overlays, dialogue, battle, and
map transitions have finished, so close menus to pick up an edit.

- **Applied at once:** maps, collision, sprites, NPCs, chests, and catalogs. A changed
  BGM restarts after the reload; a changed SFX applies the next time it plays.
- **Not applied:** session progress is kept, so party and bootstrap YAML only affect the
  next new game. Changing scenario identity needs a restart.
- **Invalid edits:** the replacement is rejected and the previous state is restored. The
  recovery screen offers `Esc` to resume, `R` to retry, and `T` to return to title. A
  further file edit also retries. Finish a group of related edits before resuming, since
  a partly saved group may be rejected.

Hot reload checks only what the runtime needs. Run `validate-scenario` for the full
cross-reference check.

## Battle spell deck

The fixed battle canvas keeps its 468px battlefield. Below it, the five party
cards and command row share the remaining height with a 190px group frame and
280px spell/item list. Spell groups follow Fire, Water, Wind, Earth, Holy, Heal,
Utility; healing, revival, status recovery, and regeneration go under Heal before
checking an element. Battle-ineligible abilities do not enable a group.

Choosing Spell resets to the first enabled group. Up/Down follows the staggered
groups and skips disabled ones; Right or Enter enters the spell list. Left returns
to groups, then Escape returns to commands. Commands also accept Left/Right.
The spell and item lists reuse the shared menu scroll arrows and scrollbar.

`L` cycles the borderless log overlay through left, right, and hidden without
losing history. `LOG_OVERLAY_OPACITY` in `battle/ui/deck.rs` calibrates its 60%
background opacity; `DIAMOND_OPACITY` calibrates the neutral 50% diamond fills.

For a session-only full-party UI review with all learned-class spells and Reiya
acting first, run `scripts/run.sh -- play --seed 23 --battle-fixture spell-groups`.
This fixture does not change saves or the authored ability catalog.

## Ability ranks

Class abilities rank up through Bronze, Silver, Gold and Mastered as the member casts
them in battle; an ability starts unranked, with no badge. Every cast
counts once, however many targets or hits it has, and whether the battle is won,
lost or fled. Field casts never count. An ability that cannot be cast in battle,
such as Teleport, stays unranked. Casts are saved per member as `ability_uses`, and
a save without them loads with every ability unranked.

A rank takes effect at the start of the next battle. The battle deck and the field
spellbook show Bronze to Mastered as a badge on the spell icon (one, two and three diamonds, then a star). The spellbook's detail panel
shows the battle uses toward the next rank, and the victory screen lists every
rank reached.

The rank bonus is the same for every ability and is set in `data/balance.yaml`. The
group is optional, and each missing key falls back to the default shown here:

```yaml
ability_ranks:
  uses_per_rank:        [8, 25, 50, 90]  # cumulative casts for ranks II, III, IV, V
  power_bonus_per_rank: 0.10   # added per rank above I to damage and heal power (V = 1.4x)
  mp_discount_rank:     3      # from this rank, MP cost is 1 lower (never below 1)
  status_chance_rank:   4      # from this rank, every side-effect chance rises...
  status_chance_bonus:  0.15   # ...by this much, up to 1.0
```

Power scales `damage_coeff`, `spell_coeff` and `heal_coeff`. A `heal_pct` heal scales
too, up to 1.0. Buff and debuff strength, durations, revive HP and target shapes do
not change. `uses_per_rank` must list four strictly increasing positive numbers. Both
rank keys must be from 2 to 5.
