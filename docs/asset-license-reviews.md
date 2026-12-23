# Asset license reviews

Why the assets in [`asset-license-inventory.md`](asset-license-inventory.md) are approved
to ship. The inventory remains the source of truth for each file's status.

| Assets | License | Attribution ships in |
| --- | --- | --- |
| [Sound effects](#sound-effects) | MIT | repository `LICENSE` |
| [Victory SFX Woodland Flourish v02](#victory-sfx-woodland-flourish-v02--2026-11-29) | MIT | repository `LICENSE`, `media/audio/sfx/CREDIT` |
| [Harborgate BGM v06](#harborgate-bgm-v06--2026-11-29) | MIT | repository `LICENSE`, `media/audio/bgm/CREDIT` |
| [Frostholm v03 and Ruinwatch v04](#frostholm-v03-and-ruinwatch-v04--2026-11-29) | MIT | repository `LICENSE`, `media/audio/bgm/CREDIT` |
| [Ashenveil BGM v03](#ashenveil-bgm-v03--2026-11-29) | MIT | repository `LICENSE`, `media/audio/bgm/CREDIT` |
| [Sunken Cave BGM v06](#sunken-cave-bgm-v06--2026-11-29) | MIT | repository `LICENSE`, `media/audio/bgm/CREDIT` |
| [Field BGM loop editions](#field-bgm-loop-editions--2026-11-28) | MIT | repository `LICENSE`, `media/audio/bgm/CREDIT` |
| [LPC sprites](#lpc-sprites) | CC BY-SA 3.0, OGA-BY 3.0, and other per-layer licenses | `credits/` |
| [Fonts](#fonts) | SIL OFL 1.1 | `credits/Philosopher-OFL.txt`, `media/fonts/Philosopher-OFL.txt` |
| [Floor tileset](#floor-tileset) | MIT | `media/tilesets/shared/CREDITS-floor.txt` |

## Sound effects

Every sound effect in the tree is in-house synthesis, made at the author's
direction and encoded as MP3. The rows are home-grown and MIT. On 2026-11-28
the owner approved the replacements, including ice (`ALI-0235`) and thunder
(`ALI-0236`), and the unused pack files were deleted. No recording from the
earlier Leohpaz packs remains in the repository.

## Harborgate BGM v06 — 2026-11-29

Joji Doi approved the v06 preview's sound and loop and explicitly requested
its promotion into the game for in-game listening review. Codex composed
the revision and synthesized it locally with Python/numpy, then mastered
and encoded it with ffmpeg. No external recordings, instrument samples or
music-generation service were used. It remains an in-house MIT asset under
the repository's `LICENSE`, with attribution in `media/audio/bgm/CREDIT`.

`ALI-2004`: `assets/scenarios/rusted_kingdoms/media/audio/bgm/Harborgate_The_Quarantined_Tide.mp3`.
The game file is byte-identical to the approved
`temp/2026-11-29-001-harborgate-lute/mp3/03_Harborgate_The_Quarantined_Tide_v06.mp3`.
The destination filename and `town.harborgate` cue are retained, covering
Harborgate and its interiors without map or playback-code changes.

The new arrangement is a 36-second loop, twelve 4/4 bars at 80 BPM in
D mixolydian. It retains the familiar melody contours with warmer thirds,
flute and strings, gentle frame drums, low wooden taps and six bell touches.
No lute/piano or bright brushed shaker is generated. The v05 ringing knocks
are replaced by quieter 210 Hz taps with a softened attack and no 733 Hz
overtone. Bell accents fall at 0.12, 6.15, 12.15, 18.15, 24.15 and 30.15
seconds. Flute and string note events match v05. Releases and room reflections
wrap continuously, without a track-ending fade.

The approved MP3 is 48 kHz stereo / 320 kbps, decoding to exactly 1,728,000
frames; measured loudness is -10.26 LUFS and true peak is -1.20 dBTP.
Technical validation checks decoding, clipping, repeat-boundary continuity
and exact approved-file hashes. The owner will assess playback in the game.
The current production SHA-256 is recorded in the inventory. The earlier
v02 recording's hash was
`ad3c5ba53cdaa55dd8a7117cbfa441b483c43a6dc29c7bd24dd88e8bbd4b5240`.

## Frostholm v03 and Ruinwatch v04 — 2026-11-29

Joji Doi approved both listening previews and explicitly requested promotion.
Codex composed, arranged and synthesized the revisions locally with Python/numpy,
then mastered and encoded them with ffmpeg. No external recordings, samples or
music-generation services were used. Both remain in-house MIT assets under the
repository `LICENSE`, with attribution in `media/audio/bgm/CREDIT`.

The exact approved preview bytes replace the existing production filenames:

| Ledger ID | Production file under `media/audio/bgm/` | Approved preview |
| --- | --- | --- |
| ALI-2003 | `Frostholm_Three_Hundred_Winters.mp3` | `temp/2026-11-29-004-frostholm-winter-lift/mp3/02_Frostholm_Three_Hundred_Winters_v03.mp3` |
| ALI-2005 | `Ruinwatch_Bells_Among_Old_Stone.mp3` | `temp/2026-11-29-003-ruinwatch-town-dance/mp3/04_Ruinwatch_Town_Dance_v04.mp3` |

Frostholm v03 is a D-major winter dance, 32 bars of 6/8 at 108 dotted-quarter
BPM, with high flute, snow-bell answers, bowed strings and frame drums. It
decodes to 1,706,667 frames (35.5555625 s), measuring -9.81 LUFS / -1.51 dBTP.
Ruinwatch v04 is a G-major folk dance, sixteen 4/4 bars at 112 BPM, with
articulated flute, offbeat bowed chords, root/fifth bass and frame drums. It
decodes to 1,645,714 frames (34.2857083 s), measuring -9.82 LUFS / -1.21 dBTP.
Both are 48 kHz stereo / 320 kbps MP3 with circular releases and room reflections,
continuous final-bar support and no ending fade. Preview listening is approved;
in-game listening of the promoted revisions remains pending.

The existing `town.frostholm` and `town.ruinwatch` cues continue to cover their
towns and interiors. Current SHA-256 values are in the inventory, with stable
ledger IDs moved into the home-grown MIT table. Earlier v02 hashes were
`f10c4fd2c445a08492f205b73d712e3b2a56bdc46b6dece2c2eddd424f56bf6c`
(Frostholm) and
`62ce05b51c295fb12c31852b7ac08778b852125ae256517fb7dce12463e314f3`
(Ruinwatch).

## Ashenveil BGM v03 — 2026-11-29

Joji Doi approved the preview and explicitly requested promotion. Codex composed,
arranged and synthesized the revision locally with Python/numpy, then mastered
and encoded it with ffmpeg. No external recordings, samples or music-generation
services were used. It remains an in-house MIT asset under the repository
`LICENSE`, with attribution in `media/audio/bgm/CREDIT`.

`ALI-2006`: `assets/scenarios/rusted_kingdoms/media/audio/bgm/Ashenveil_An_Unfinished_Remembrance.mp3`.
The installed file is byte-identical to the approved preview
`temp/2026-11-29-005-ashenveil-town-lift/mp3/05_Ashenveil_An_Unfinished_Remembrance_v03.mp3`.
The existing filename and `town.ashenveil` cue continue to serve the town and
its interiors. The stable ledger ID is moved into the home-grown MIT table.

The revision is a 36-second F-major town waltz: 24 bars of 3/4 at 120 quarter-note
BPM, with a strong bowed-string melody, alternating flute replies, rhythmic
chord answers, frame drums and soft remembrance bells. It replaces the 48 BPM
mourning arrangement. The 48 kHz stereo / 320 kbps MP3 decodes to exactly
1,728,000 frames and measures -9.82 LUFS / -1.19 dBTP. Releases and room
reflections wrap across the repeat, with continuous final-bar support and no
ending fade. Preview listening is approved; in-game listening remains pending.

Current SHA-256 is recorded in the inventory. The earlier v02 recording hash was
`ae492da35a21aba2c3a06b95bb717319bcb4fa2a490701e5bc6409ae017387a2`.

## Sunken Cave BGM v06 — 2026-11-29

Joji Doi approved the v06 preview and explicitly requested promotion. Codex
composed, arranged and synthesized the original exploration theme locally
with Python/numpy, then mastered and encoded it with ffmpeg. No external
recordings, samples or music-generation services were used. It is an in-house
MIT asset under the repository `LICENSE`, with attribution in `media/audio/bgm/CREDIT`.

`ALI-2013`: `assets/scenarios/rusted_kingdoms/media/audio/bgm/Sunken_Cave_Lamplight_Below_the_Water.mp3`.
The installed file is byte-identical to the approved
`temp/2026-11-29-006-sunken-cave-lamplight/mp3/Sunken_Cave_Lamplight_Below_the_Water_v06.mp3`.
Only Sunken Cave's map changes from `zone.dark` to the dedicated
`zone.sunken_cave` cue. The shared dark recording remains installed for its
other maps; this composition is not derived from that recording.

The 40-second D-dorian loop has sixteen 4/4 bars at 96 BPM. Flute, flowing
bowed notes, hollow melodic reflections and synthesized water establish the
flooded cavern. A second expressive higher flute joins at 10 seconds and
eases down from 28 to 29 seconds. There is no added cello or horn. The approved
48 kHz stereo / 320 kbps MP3 decodes to exactly 1,920,000 frames, measuring
-9.14 LUFS / -1.00 dBTP. Note releases and room reflections wrap across the
repeat, without an ending fade. Technical checks verify the approved bytes,
decoding, clipping, boundary waveform and cue wiring. Preview listening is
approved; in-game listening remains pending. Current SHA-256 is in the inventory.

## Field BGM loop editions — 2026-11-28

Joji Doi explicitly approved all three v01 preview tracks and directed their
replacement of the game assets, with attribution to **Codex Sol**. The
approved loop editions were generated by Codex Sol at the owner's direction
from the corresponding existing author-directed AI music recordings. They
remain home-grown MIT assets under the inventory's existing classification;
the root `LICENSE` and `media/audio/bgm/CREDIT` carry the notices. The original
music generator is undocumented, and the Codex Sol credit applies to these
loop editions rather than claiming creation of the original compositions.

All three retain the source melody and pitch. Matched overlapping sections,
circular level adjustment capped at 3 dB, and ffmpeg's pitch-preserving
`atempo` produce 30-second loops. A final 40 ms circular splice joins the
time-stretched waveform; peak limiting leaves about 1.5 dB of headroom.
Production copies are byte-identical to the owner-approved v01 MP3 previews,
encoded at 48 kHz stereo / 320 kbps. Original destination filenames and cue
assignments are retained. The Hearth source was 64 kbps; higher-bitrate
encoding does not restore its lost detail.

Paths below are relative to `assets/scenarios/rusted_kingdoms/media/audio/bgm/`.
Source intervals are in seconds of the earlier recordings, before the
overlap and tempo adjustment. Source hashes preserve the provenance of the
recordings replaced by this promotion; current production hashes are in the
inventory.

| Ledger ID | File | Cue | Source interval | Overlap | Tempo factor | Earlier recording SHA-256 |
| --- | --- | --- | --- | --- | --- | --- |
| ALI-0232 | `Whispers_of_the_Alpine_Stream.mp3` | `zone.alpine` | 2.60–29.75 s | 0.80 s | 0.878333 | `829ceecab1f73d46bc46cb722eb5d05d9d288cfb02df0f61b8cc68adf74cebb4` |
| ALI-0231 | `Whispers_in_the_Unfolding_Dark.mp3` | `zone.dark` | 1.50–29.70 s | 2.00 s | 0.873333 | `4bf9658cec7509e1b6fe9a79db35d4d3cc64a77b5a921c94bc10008adafabb7f` |
| ALI-0226 | `Across_the_Sundered_Peaks_64.mp3` | `zone.hearth` | 1.50–30.50 s | 0.80 s | 0.940000 | `5910a7b194a72afc272835403ca75220db5ec28c7cdc49125f622548c6449909` |

## LPC sprites

The ledger identifies 53 shipped sprite PNGs as third-party LPC artwork.

**Terms.** The [generator's licensing guidance](https://github.com/LiberatedPixelCup/Universal-LPC-Spritesheet-Character-Generator#licensing-and-attribution-credits)
permits use under each layer's open license, including in public repositories and commercial
games. [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/) requires attribution,
license identification, and ShareAlike for adapted art.
[OGA-BY 3.0](https://static.opengameart.org/OGA-BY-3.0.txt) requires attribution and
identification of changes. Do not treat this art as MIT or assume every layer offers the same
choices.

**Attribution.** `credits/` holds a credit file for each party member and this notice:

- `LPC-CREDITS.csv` is the generator's unchanged `CREDITS.csv` at revision
  `86160e7507d6841259cff624a51a63c1d4847ee3`. The generator permits shipping this file in place
  of a composed attribution list.

**Limits.** The current generator list may differ from the version that made these sprites, so
the exact layers and license choice of each PNG are not independently established. The owner has approved release with these limits.

## Fonts

The release ships one font binary, `media/fonts/Philosopher-Regular.ttf`. Both copies of its
notice match the [official text](https://github.com/google/fonts/blob/main/ofl/philosopher/OFL.txt)
after whitespace normalization. The Quintessential OFL notice also ships, but there is no
Quintessential font binary.

**Terms.** The [OFL 1.1](https://openfontlicense.org/open-font-license-official-text/) and its
[FAQ, sections 1.2–1.4](https://openfontlicense.org/ofl-faq/) permit bundling and redistribution
with software and in online repositories. Keep the copyright and notice, keep the font under OFL,
do not sell it by itself, and observe any Reserved Font Name restrictions for modified versions.
The game code does not need to adopt OFL.

## Floor tileset

`media/tilesets/shared/floor.png` (`ALI-1109`) is project-authored artwork under the root MIT license.
The repository owner confirmed on 2026-10-29 that its tiles were AI-generated at the author's
direction and that no third-party artwork was downloaded for it. The layout is in the
[authoring guide](authoring.md#floor-tileset).

## Battle spell-group background — 2026-11-08

`ALI-1634`: generated at the repository owner's direction with the built-in OpenAI imagegen tool on 2026-11-08. The owner explicitly approved the final frame design and instructed Codex to apply it to the code and create a commit. Home-grown AI-generated artwork follows this repository's MIT policy; no third-party image was used as an input.

Destination: `assets/scenarios/rusted_kingdoms/media/images/ui/battle_spell_groups.png`. The 1030×1527 opaque PNG is copied unmodified from the accepted generator output.

Generation prompt:

Use case: stylized-concept
Asset type: one background illustration for a narrow vertical fantasy RPG spell-group selection frame, displayed at 190 x 282 pixels.
Primary request: a single coherent dark fantasy elemental tapestry representing seven disciplines: Fire, Water, Wind, Earth, Holy, Heal, and Utility. This is backdrop art behind translucent UI buttons, not a screenshot or a diagram.
Composition: portrait 2:3 aspect ratio, edge-to-edge continuous painted composition. Seven softly interwoven elemental motifs arranged loosely downward in a subtle zigzag: upper-left tiny ember and curling flame (Fire), upper-right swirling cool water (Water), left airy wind ribbons (Wind), middle-right ancient rock and roots (Earth), lower-left soft sacred golden light (Holy), lower-right jade healing aura around a small botanical sprout (Heal), bottom-left violet arcane wisps (Utility). The motifs should be legible at very small size without looking like seven separate icons. Blend them organically into one continuous scene.
Style: polished painterly fantasy game art, restrained texture, elegant atmospheric forms, dark charcoal and midnight slate foundation with muted elemental accents. Match an understated gold-trimmed dark RPG menu.
Lighting: dark, low contrast and low saturation throughout, sparse soft highlights at the edges of the motifs. The center band stays quiet so overlaid cream spell-group labels remain readable.
Constraints: one background only; no letters, no text, no labels, no runes resembling text, no buttons, no UI, no diamonds, no borders, no gold frame, no panels, no characters, no watermark. Opaque background. Keep all seven themes visible within the portrait crop.

## Zone 2 cave battle background — 2026-11-15

Generated at the repository owner's direction with the built-in OpenAI imagegen tool on 2026-11-15 to give both Open Plains cave maps their own battle image. No third-party image was supplied to the generator. Home-grown AI-generated artwork follows this repository's MIT policy.

Destination: `assets/scenarios/rusted_kingdoms/media/images/battle_bg/zone2-cave-bg-1280x468.webp` (`ALI-1839`). The generated opaque PNG was resized to 1280×468 and encoded as WebP at quality 92 with ImageMagick. The ground rectangle is restricted to the open foreground floor. Cave 01 references this background; Cave 02 has its own cliff-ravine background documented below.

Generation prompt:

```text
Use case: stylized-concept
Asset type: one ultrawide fantasy RPG battle background for the underground Open Plains caves in Zone 2 of Rusted Kingdoms.
Primary request: a dedicated dry natural cave interior with a broad unobstructed earthen and stone battle floor.
Style/medium: polished painterly fantasy game environment, realistic rock forms with softly painted detail, matching traditional illustrated RPG battle backdrops.
Composition/framing: panoramic 1280:468 aspect ratio (about 2.735:1), edge-to-edge opaque artwork. Camera at standing eye level looking slightly downward into a broad low-ceilinged cavern. Layered weathered brown-gray limestone walls, a dark winding tunnel receding in the rear, a few small stalactites overhead. The lower 40 percent is a continuous flat dusty tan-gray rocky floor, clearly visible and evenly lit across the central 85 percent of the frame, with enough empty floor for a group of enemy sprites. Keep boulders and stalagmites confined to the extreme sides and distant wall; no pillars obstructing the arena.
Lighting/mood: subdued underground atmosphere, soft reflected daylight filtering from an unseen entrance, warm earthy rock with cooler gray shadows, floor bright enough to read silhouettes. Distant tunnel stays dark, foreground floor stays readable.
Constraints: no characters, no creatures, no items, no treasure, no structures, no water, no shipwreck, no glowing crystals, no text, no UI, no borders, no watermark. One landscape image only. Fully underground; no visible sky or outdoor vista.
```

## Zone 2 Cave 02 battle background — 2026-11-15

Generated at the repository owner's direction with the built-in OpenAI imagegen tool on 2026-11-15 for Cave 02 in Zone 2. No third-party image was supplied as input. Home-grown AI-generated artwork follows this repository's MIT policy.

Destination: `assets/scenarios/rusted_kingdoms/media/images/battle_bg/zone2-cave-cliffs-bg-1280x468.webp` (`ALI-1840`). The opaque generated PNG was resized to 1280×468 and encoded as WebP at quality 92 with ImageMagick. Cave 02's battle ground rectangle covers the visible foreground floor, and its encounter document references this background.

Generation prompt:

```text
Use case: stylized-concept
Asset type: dedicated panoramic fantasy RPG battle background for the second Zone 2 cave in Rusted Kingdoms.
Primary request: a very dark subterranean rocky chasm battle arena, with sheer cliff faces instead of enclosed cave walls and a high shadowed ceiling.
Style/medium: polished painterly fantasy game environment, detailed natural stone, consistent with the approved Zone 2 cave battle backdrop.
Composition/framing: 1280:468 panoramic landscape, edge-to-edge opaque image. Ground-level camera looking slightly down across a broad clear rocky floor. Massive steep layered cliffs rise on both sides and taper into deep perspective, forming a narrow ravine-like cavern with a very high roof lost in shadow. Keep the distant view short: darkness and atmospheric haze close off the ravine within the middle distance, with no far vista. The upper half feels vertically vast and almost black; only faint charcoal rock contours reveal the high overhead darkness. Maintain enough soft local light on the central foreground floor so enemy silhouettes and feet remain clearly visible. Leave the center open for several enemy sprites; keep cliff debris tight to the side edges.
Lighting/mood: considerably darker and more enclosed than a sunlit ravine, deep charcoal and muted cool brown stone shadows, very sparse faint reflected light on the floor, a short pool of readable visibility around the battle area, distant background quickly disappearing into darkness.
Constraints: no ordinary vertical cave walls, no obvious low ceiling, no sky, no visible exterior, no characters or creatures, no objects, no ruins, no water, no crystals, no torches, no text, no UI, no border, no watermark. One opaque landscape image only.
```

## Victory SFX Woodland Flourish v02 — 2026-11-29

ALI-1996, `assets/scenarios/rusted_kingdoms/media/audio/sfx/battle/victory.mp3`.
Original composition and local procedural synthesis by Codex under the
repository owner's direction, using Python/NumPy and ffmpeg. No external
recordings, samples or music services. MIT under repository `LICENSE`;
`sfx/CREDIT` records attribution. The owner selected candidate 02, requested
a modest volume increase, then explicitly approved the +2 dB revision and
requested promotion.

Promoted byte-for-byte from
`temp/2026-11-29-011-victory-review/mp3/02_woodland_flourish_v02_plus2dB.mp3`.
Reproduction: `support/render.py --only 02_woodland_flourish --gain-db 2 --suffix _v02_plus2dB`
within that review folder. Warm G-major flute run, strings and a soft bell;
48 kHz stereo, 320 kbps MP3, decoded 1.80 seconds, -14.01 LUFS, -5.81 dBTP.
Existing victory cue path and reward timing are preserved. Listening-preview
approval is complete; in-game listening remains pending.

## Zone 8 Corrupted Forest map redesign — 2026-11-29

The owner approved the 80×80 POC and explicitly requested promotion.
`ALI-0340`, `media/maps/zone_08/zone_08_corrupted_forest.tmx`, was replaced byte-for-byte
with the approved `poc_zone_08_corrupted_forest.tmx`. The map uses existing
terrain-v7 (now terrain-v8) ground/edge families and existing outdoor, deadwood, marshland,
shrine, ruin-border and chest tilesets. No new third-party or generated image
assets were introduced; their existing attribution and licenses remain in force.
The layout and TMX authoring are author-directed work by Codex under the
repository MIT license.

Dry grass is traversable around solid objects and poisoned water. The northwest
cache has visible ruined walls and one canopy-covered entrance; a sealed-entry
reachability check proves the entrance cannot be bypassed from open grass.
Boss/chest object IDs, chest definitions, NPC identities/dialogue, encounters,
progression flags, and music settings are preserved. NPC positions were adapted
to the new layout. The cave's north return now arrives at (10, 77), and the
volcanic map's west return at (77, 49). Both are inset from the return triggers.

Review evidence and the archived POC are in
`temp/2026-11-29-010-zone08-corrupted-forest/`; promotion records the approved
SHA-256 in `promotion.json`. POC files were removed from the live map directory
to avoid duplicate gameplay content.

## Zone 09 Volcanic Region promotion — 2026-11-30

The owner approved the 80×80 red-magma POC and explicitly requested promotion
and a commit. ALI-0926 installs the latest owner-staged candidate, preserving four added
collision cells beneath the broken wagon and hiding the editor collision
overlay for production (SHA-256 `55d5ea8f27b9596182e8e006d9482d1cdc48b5969d6585c60ae1b57cb5552aee`).
The original red-magma review hash and the owner-staged input hash are
recorded separately in promotion.json; source backups preserve both versions.
The composition and TMX authoring are author-directed work by Codex under MIT.
Existing terrain-v7 (now terrain-v8), outdoor, ancient-ruins, storage and chest artwork retain
their existing attribution and licenses. The corrected deadwood includes the
owner's southwest examples with repeated middle rows and solid root footprints.

ALI-2016/ALI-2017 cover the new basalt PNG/TSX at
`assets/scenarios/rusted_kingdoms/media/tilesets/basalt-props.*`.
The production map references these tilesets under the media/tilesets directory.
The 320×256 transparent sheet contains a spire, overhanging basalt shelf,
short tooth and fused battlefield standard/wreckage. Generated at the owner's
direction using the built-in OpenAI imagegen tool, followed by one targeted
revision of the arch into a shelf. No external image was supplied; the edit
used the initially generated sheet. The final source PNG is retained at
`temp/2026-11-29-013-zone09-volcanic-redesign/basalt-source.png`, SHA-256
`7c95e8324496bae5d1c1ffe8c4de4a57b59a27e861ff3c845e7a12fe7946c72e`. `build_map.py` in that directory records RGBA object extraction,
downsampling and tile-aligned packing. The TSX was authored by Codex. These
assets follow the repository's home-grown MIT policy, with root LICENSE notice.
Owner visual approval and explicit promotion approval are recorded in this session.

NPC metadata is adapted to Hal (12,31) and Malc (73,40). Corrupted Forest's
eastern return and the volcanic fly anchor now arrive at (3,48); Marshal's
Camp's western return arrives at (76,43). Outgoing destinations remain Zone 8
(77,49) and Camp (1,11). Encounter balance, chest identity/reward, boss flag,
camp dialogue gate and camp encounter-free configuration are unchanged. The
conditional-portal feature remains a future task. The live duplicate POC is
archived, with backups and exact hashes under
`temp/2026-11-30-004-zone09-production/`; final review evidence is under
`temp/2026-11-30-002-zone09-red-magma/`.

Generation and targeted revision prompts:

```text
Use case: stylized-concept. Asset type: ONE small supplementary object sprite atlas for a top-down 32px-tile fantasy RPG volcanic wasteland. Transparent background, no floor plane, no text, no grid. Arrange exactly FOUR separate isolated complete objects in a 2x2 arrangement, each fully contained with wide transparent margins: top left a tall narrow cluster of jagged charcoal basalt spires, top right a wider broken basalt ridge with an overhanging lip and dark passable arch opening at its bottom center, bottom left a shorter triangular broken basalt tooth, bottom right a fused rusted battlefield wreck with a snapped dark red military standard, bent iron wheels and charcoal rubble. Top-down orthographic camera pitched 50 degrees, north facing objects, same camera for all. Match hand-painted detailed classic RPG sprites rendered down to 32px tiles: crisp textured shapes, muted dark gray/charcoal stone, warm gray highlights, tiny burnt orange cracks, dark rust red iron. No snow, no greenery, no lush moss, no cinematic perspective. Tall spire object will be 96px wide and 160px high at final game size; arch 160px wide 128px high; tooth 64px wide 96px high; wreck 96px wide 64px high. Strong readable silhouettes at that scale, restrained highlights, no glow or smoke, no ground shadow extending past object footprint. Light from upper left. This is a supplementary prop sheet, NOT a terrain tileset, no scenic background.


Revision prompt (built-in image_gen edit):
Use case: precise-object-edit. Edit this transparent RPG four-object prop atlas. Preserve EXACT canvas dimensions and placements and preserve the top-left spire, bottom-left tooth and bottom-right wreck without any changes. Change ONLY the top-right basalt arch. Replace its obvious visible architectural arch opening with a natural solid overhanging jagged basalt rock shelf. Keep its same outer bounding rectangle and rock style and color. It must appear like a fractured natural rock ridge with a wide flat dark stone lip leaning forward, hiding the passage behind it from this pitched top-down viewpoint. NO obvious round arch, doorway or visible tunnel opening. The left and right sides are grounded buttresses, the middle bottom edge hangs forward above a secret passable gap in the game. A player can pass behind that middle lip although the gap is concealed by the overhang viewed from above. Keep the whole object isolated on transparent background, complete outer silhouette, no floor, no text, consistent upper-left light and classic detailed 32px-tile RPG art.
```

## Final Stronghold terrain and Gothic masonry promotion (2026-12-01)

The owner approved the 88×77 two-layer terrain, then the generated gatehouse,
forecourt props, readable atlas, and foreground placement. ALI-0927 promotes
that composition. The only visible changes during gameplay integration are
the three existing chest sprites. ALI-2018 and ALI-2019 cover the atlas and
TSX. ALI-2020 and ALI-2021 cover the seam-backing PNG and TSX. The existing
terrain-v7 (now terrain-v8) tileset retains its attribution. The atlas uses original
author-directed OpenAI imagegen outputs. The gatehouse and props were
generated separately, cropped, scaled proportionally, and packed onto a
32×32 tile grid. These assets follow the repository's home-grown MIT policy.

The original generated PNGs are retained in
`temp/2026-12-01-004-zone10-generated-masonry/`. The pre-promotion maps and
the installed map render are retained in `temp/2026-12-01-005-zone10-promotion/`.
The production map loads these tilesets from
`media/tilesets/`. The three standalone POC TMXs were removed
from the game maps directory at the owner's request.

## Hearth Descent Floor 1 promotion

The owner approved Watch Vault on December 3 and Furnace Passage on December 4,
2026. ALI-2022 through ALI-2029 cover the procedural masonry, caps and props,
the Tiled atlases, and the two maps. The cap geometry was adapted from the
project's existing shop tiles. The art follows the repository's home-grown MIT
policy. The promotion preserves the approved playable layouts and removes the
Watch Vault reference stamps from the shipped map. Review sources and renders
are retained in `temp/2026-12-02-001-wardens-vaults/`.

The owner also approved the 88×72 main Warden’s Vaults. ALI-1002 covers the
installed map. Its approved terrain and collision were retained, with
reciprocal stairs to both wings, the existing Stronghold, and the existing
Floor 2 chamber. The shared cap atlas uses 14 pixel-distinct tiles with Tiled
rotations and reflections. The Ashen Warden and Elise dialogue retain their
existing identities.

## Burned Shrine promotion

The owner approved the 64×48 Hearth Descent Floor 2 layout on December 5,
2026. ALI-1003 covers the installed map. ALI-2031 and ALI-2032 cover the
procedurally drawn Burned Shrine atlas and its Tiled definitions. The masonry
and stairs derive from the project's Wardens' Vaults atlas (ALI-2022). The
tileset follows the repository's home-grown MIT policy. The packed tileset
groups each object together. The hearth uses repurposed shrine masonry, one
reusable translucent ash tile, and two unmodified transparent Terrain v7 tiles
referenced directly from the existing CC BY-SA 3.0 tileset. The Terrain v7
credits remain in the existing terrain credits file.

On December 11, 2026, the owner approved the author-directed ImageGen altar,
shrine table, and banner redesigns in ALI-2031 and the 11×4 atlas layout.
The original oval shadow moved to the shared shadow atlas (ALI-2035 and
ALI-2036).

## The Dig Crew promotion

The owner approved the 92×80 Hearth Descent Floor 3 layout on December 6,
2026. ALI-1004 covers the installed map and ALI-0989 its story metadata.
ALI-2033 and ALI-2034 cover the 33-tile Jep’s Shaft atlas and Tiled definitions.
The atlas combines in-house procedural wall caps, stairs, track and cracks,
brick faces adapted from Wardens’ Vaults (ALI-2022), and author-directed
ImageGen cart and hoist artwork. The cart uses Blender-rendered wheel details.
ALI-2035 and ALI-2036 cover the three procedural wall shadows extracted into
a reusable tileset with their original alpha. These additions follow the
repository’s home-grown MIT policy. Existing scenario tilesets, including
Terrain v7, are referenced directly and retain their existing credits.

## The Watch Unheld layout review

Floor 4 reuses the Wardens’ Vaults paving and masonry and the Watch Vault
cap tiles (ALI-2022 through ALI-2025).

## Ashen Crown battle backdrop

The owner approved the dedicated Hearth Core background (ALI-2062) on
December 12, 2026. It is an author-directed OpenAI ImageGen illustration
exported as a 1280×468 lossless WebP. The exact approved export is used by
the Ashen Crown encounter. It follows the repository's home-grown MIT policy.

## Victory SFX replacement — 2026-12-23

The approved three-second drum-led fanfare replaces Woodland Flourish at
the existing victory cue path (ALI-1996). Codex synthesized the recording
locally with NumPy and encoded it with ffmpeg. It contains no external
samples and uses the repository MIT license.
