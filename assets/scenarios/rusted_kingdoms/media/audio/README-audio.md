# Sound effects

Every sound effect in this tree is in-house synthesis, made at the author's
direction. They are MIT, the same terms as the repository `LICENSE`.
`sfx/CREDIT` is the notice.

## Field chest loot — 2026-12-23

Field chests play the approved C (Warm) clip on the loot reveal through
`world.chest_open`. It plays at 200% volume; other field interaction sounds
stay at 60%.

## Level-up and rank-up — 2026-12-23

Both reward screens use the approved Brass Finish through `battle.level_up`.
The 10-second cue is mastered for the existing 250% playback volume. Continue
stays hidden until it ends; Back (Esc) stops it and moves on.

## Party sword strikes — 2026-12-22

`battle.atk_slash` now uses B (Soft Cut) in place of the V3 slash.
The short swish and cutting impact leave room for the enemy hurt and
KO sounds. Enemy sword attacks use a separate rotation.

## Enemy KO — 2026-12-22

`battle.enemy_death` uses the approved A (Dissolve) mix. Its descending
tail follows the enemy's 0.45-second fade. The game triggers this cue
alongside the killing blow.

## Warm confirm, menu, encounter and hit SFX — 2026-12-22

`confirm`, `pause`, `unpause`, `contact_sting`, `encounter` and every physical
attack and hurt cue (25 files) were re-synthesized by Claude under author
direction with Python/NumPy and ffmpeg, without external samples, under MIT.
The five UI and encounter cues retain that V2 mix. For the 20 combat cues,
Codex layered the original in-house sounds with V2 using NumPy and ffmpeg.
V3 adds blade resonance and shorter impacts. The pre-encode peak targets
are -6.5 dBFS for attacks and -9 dBFS for hurt reactions so they can overlap.
The author is testing this mix in game.

## Victory SFX — 2026-12-23

`battle.victory` uses the approved three-second drum-led fanfare. It starts
on the final blow, and the next Confirm stops it.

# BGM

## Boss battle — 2026-12-23

`battle.boss` uses `Sentence_of_the_Fallen.mp3` in place of
`Crimson_Storm_s_Echo.mp3`. Approved by the owner after in-game testing.
`bgm/CREDIT` lists its provenance.

## Locally composed replacement score (2026-11-28)

The initial eleven instrumental tracks were composed and synthesized locally by Codex at
Joji Doi's direction, reviewed in-game-style loops by the owner, and approved
on 2026-11-28. No music service, external samples or recordings were used.
Harborgate was subsequently revised to v06 and approved for in-game review
on 2026-11-29. Frostholm v03 and Ruinwatch v04 were subsequently approved
and promoted on 2026-11-29, followed by Ashenveil v03. Their current versions
are documented below. A dedicated Sunken Cave v06 cue was approved and
promoted on 2026-11-29.
These are in-house MIT assets; `bgm/CREDIT` lists the tracks and provenance.
All files are 48 kHz stereo / 320 kbps MP3, mastered near the approved
-9.8 LUFS reference. Gameplay tracks loop continuously; credits plays once
and resolves to silence. The initial score uses the lost-flame motif D-C-A-G-D, with transposed or
incomplete statements appropriate to each scene. The later Frostholm and
Ruinwatch revisions, and Ashenveil v03, introduce brighter town dance melodies.

| Cue | Track | Approved version | Duration |
| --- | --- | --- | --- |
| `zone.volcanic` | `Cinder_Marshal_Embers_at_the_Gate.mp3` | v02 | 90 s |
| `town.millhaven` | `Millhaven_Wheels_That_Never_Rest.mp3` | v02 | 80 s |
| `town.frostholm` | `Frostholm_Three_Hundred_Winters.mp3` | v03 (2026-11-29) | 35.56 s |
| `town.harborgate` | `Harborgate_The_Quarantined_Tide.mp3` | v06 (2026-11-29) | 36 s |
| `town.ruinwatch` | `Ruinwatch_Bells_Among_Old_Stone.mp3` | v04 (2026-11-29) | 34.29 s |
| `town.ashenveil` | `Ashenveil_An_Unfinished_Remembrance.mp3` | v03 (2026-11-29) | 36 s |
| `zone.starting_forest` | `Starting_Forest_The_Wardens_Green_Road.mp3` | v01 | 80 s |
| `zone.marsh` | `Marshland_Five_Steps_Into_the_Reeds.mp3` | v01 | 80 s |
| `zone.open_plains` | `Open_Plains_Where_the_Road_Opens.mp3` | v01 | 80 s |
| `zone.sunken_cave` | `Sunken_Cave_Lamplight_Below_the_Water.mp3` | v06 (2026-11-29) | 40 s |
| `zone.ruins` | `Ancient_Ruins_The_Stone_Remembers.mp3` | v01 | 90 s |
| `credits.default` | `Credits_What_Remains_of_the_Flame.mp3` | v01 | 120 s |

Town themes retain the reviewed palette of flute, strings, soft plucks and
iron bell. Millhaven has a wheel rhythm; Frostholm has a bright, lilting winter dance;
Harborgate has a warmer flute-led harbor pulse; Ruinwatch has a lively folk dance;
Ashenveil has a warm remembrance waltz. The field batch deliberately varies
lead voice, meter and harmony: lilting forest flute in G, marsh low reed in
5/4, a broad ascending plains horn in C, and slow E-minor ruins counterpoint
on bowed viol. Credits develops D minor into D major before its final coda.
The Marshal's slow march carries horn, low strings, iron and embers.

### Harborgate v06 — approved for in-game review, 2026-11-29

Codex revised and synthesized Harborgate at Joji Doi's direction. The owner
approved the removal of the recurring metallic percussion and requested
promotion of the reviewed v06 file into the game. The exact preview is now
installed under the existing filename and `town.harborgate` cue.

The 36-second loop is twelve 4/4 bars at 80 BPM, with warmer D-mixolydian
harmony, a forward flute and the familiar melody contours. The piano-like
lute and bright brushed shaker are absent; ringing knocks are replaced by
soft 210 Hz wooden taps. Bell accents occur approximately every six seconds.
The flute and string note events are unchanged from v05. Releases and room
reflections wrap around the repeat, with no ending fade. The 48 kHz stereo /
320 kbps MP3 measures -10.26 LUFS and -1.20 dBTP. This remains an in-house
procedural composition under MIT, with no external samples or music service.
See `bgm/CREDIT` and `docs/asset-license-reviews.md` for the approval record.

### Frostholm v03 and Ruinwatch v04 — approved and promoted, 2026-11-29

Codex composed and synthesized these revisions at Joji Doi's direction. The
owner approved both listening previews and requested promotion. The exact
approved MP3 bytes replace the existing files and town cues, including interiors.

- Frostholm v03: D major, 32 bars of 6/8 at 108 dotted-quarter BPM, 35.5555625 s.
  A stronger high flute melody, sparse snow-bell answers and rhythmic bowed
  strings retain the winter palette over a buoyant frame-drum pulse.
  Measured -9.81 LUFS / -1.51 dBTP; 1,706,667 decoded stereo frames.
- Ruinwatch v04: G major, sixteen 4/4 bars at 112 BPM, 34.2857083 s.
  Articulated flute, offbeat bowed chords, root/fifth bass and frame drums
  replace the earlier sparse arrangement. Measured -9.82 LUFS / -1.21 dBTP;
  1,645,714 decoded stereo frames.

Both are 48 kHz stereo / 320 kbps MP3, synthesized with Python/numpy and
encoded with ffmpeg, with circular releases and room reflections and no
ending fade. No external recordings, samples or music services were used.
They remain in-house MIT assets. Preview listening is approved; playback
of these promoted revisions in the game has not yet been reviewed.
See `bgm/CREDIT` and `docs/asset-license-reviews.md` for provenance.

### Ashenveil v03 — approved and promoted, 2026-11-29

Codex composed, arranged and synthesized this revision at Joji Doi's direction.
The owner approved the preview and requested promotion. The exact approved MP3
is installed under `Ashenveil_An_Unfinished_Remembrance.mp3` and `town.ashenveil`.

A 36-second F-major town waltz, 24 bars of 3/4 at 120 quarter-note BPM,
replaces the 48 BPM mourning arrangement. A strong bowed-string melody,
alternating flute replies, short rhythmic chord answers, frame drums and
soft remembrance bells give the town a brighter lift. The 48 kHz stereo /
320 kbps MP3 decodes to 1,728,000 frames, measuring -9.82 LUFS / -1.19 dBTP.
Releases and room reflections wrap around the loop; there is no ending fade.
Original local Python/numpy synthesis and ffmpeg encoding; no external
recordings, samples or music services. This remains an in-house MIT asset.
Preview listening is approved; in-game listening of the revision is pending.
See `bgm/CREDIT` and `docs/asset-license-reviews.md` for provenance.

### Sunken Cave v06 — approved and promoted, 2026-11-29

Codex composed, arranged and synthesized this dedicated field theme at Joji
Doi's direction. The owner approved v06 and requested promotion. The exact
preview bytes are installed as `Sunken_Cave_Lamplight_Below_the_Water.mp3`.
Sunken Cave now uses `zone.sunken_cave`; the other `zone.dark` maps retain
their existing music.

The 40-second D-dorian exploration loop has sixteen 4/4 bars at 96 BPM,
with clear flute, a moving bowed current, hollow melodic reflections and
subtle synthesized water. A second expressive higher flute enters at
10 seconds and eases down from 28 to 29 seconds. The earlier cello and horn
experiments are absent. The 48 kHz stereo / 320 kbps MP3 decodes to 1,920,000
frames, measuring -9.14 LUFS / -1.00 dBTP. Releases and room reflections wrap
around the repeat, with no ending fade. Original local Python/numpy synthesis
and ffmpeg encoding; no external recordings, samples or music services.
This remains an in-house MIT asset. Preview listening is approved; playback
of the promoted revision in the game has not yet been reviewed.
See `bgm/CREDIT` and `docs/asset-license-reviews.md` for provenance.

## Approved field loop editions generated by Codex Sol (2026-11-28)

Joji Doi reviewed and approved all three v01 loop editions and directed their
production promotion on 2026-11-28. Codex Sol generated these editions from
the existing author-directed AI music recordings, retaining their melodies
and pitch. Matched crossfades, circular level adjustment (at most 3 dB), and
pitch-preserving tempo adjustment replace the abrupt restarts. All three
decode to exactly 30 seconds, at 48 kHz stereo / 320 kbps MP3.

| Cue | Production file | Approved version | Duration | Tempo factor |
| --- | --- | --- | --- | --- |
| `zone.alpine` | `Whispers_of_the_Alpine_Stream.mp3` | loop v01 | 30 s | 0.878333 |
| `zone.dark` | `Whispers_in_the_Unfolding_Dark.mp3` | loop v01 | 30 s | 0.873333 |
| `zone.hearth` | `Across_the_Sundered_Peaks_64.mp3` | loop v01 | 30 s | 0.940000 |

These are source-derived loop edits, not new compositions. The original music
service/model is undocumented. Re-encoding the Hearth source at 320 kbps does
not recover the detail lost in its earlier 64 kbps recording. The filenames
are retained to preserve existing map cues; `_64` describes the old source.
`bgm/CREDIT` names Codex Sol for this batch. The MIT records, source hashes,
processing details and owner approval are in `docs/asset-license-inventory.md`
and `docs/asset-license-reviews.md`.

### Earlier music prompts

The entries below preserve the earlier author-directed AI music prompts.
The Alpine and Dark prompts describe the source recordings used for the
approved loop editions above. No prompt or generator is recorded for the
Hearth source (`Across_the_Sundered_Peaks_64.mp3`). Title, Ardel and battle
music retain their earlier recordings.


## Whiteveil_Streets
BGM: Town (Big Town with shops in market)

**Request**
中世ヨーロッパの石畳の賑やかな街のイメージ。行き交う人に活気がある。真昼で太陽が眩しく、青空が広がる。躍動感のあるリュートとフルートが響く、活気溢れるケルト風フォークソング。唄無しで。

**Source**
https://www.youtube.com/watch?v=kDwZaYTKr9I

## Whispers_of_the_Alpine_Stream
BGM: World Map (Hidden Valley)

**Request**
Few-Shot: Forest bath

使用している楽器と音要素のリストして
透き通るような感じの音質。爽やかな渓流の音。唄無しで。

**Response**
- フィールドレコーディング: 高音質な渓流のせせらぎ、森の環境音
- アナログ・シンセサイザー: 柔らかく広がりのあるパッド音（Major 7th / Add9コード）
- エレクトリック・ピアノ: 空間に溶け込むような、透明感のある単音ノート
- エフェクト: 大規模なホールリバーブ、ヴィンテージ・テープループ（揺らぎの付加）


## Whispers_in_the_Unfolding_Dark
BGM: Dungeon

**Request**
サスペンスな暗い感じで静かでゆっくりなサウンド。唄無しで。真夜中の静寂の中で忍び寄る恐怖を表現した不穏なアンビエント曲。出口のない迷宮に閉じ込められた絶望感を与える重苦しい質感。ループ再生しても継ぎ目が目立たない構成にして。


## Crimson_Storm_s_Echo
BGM: World Map | Boss Battle (replaced for boss battles 2026-12-23)

三味線と尺八

## Pixelated_Crusade
BGM: Battle

8-bit style, upbeat
