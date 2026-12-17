# Plan

Live check/todo list — the 2026-12-16 viewer/weight/accessory gates and first modify dial (body weight) are closed; parked research is named at the end.
 Evidence and failures go in [investigation.md](investigation.md) and
`handoff/`; this file says what is being done now and what "done" means.

## Now (2026-12-16) — interactive 3D preview: Blender-style mouse

The workbench preview was a static PNG; mouse orbit/zoom did nothing.

- [x] **Live 3D viewport + Blender-style controls:** `rage-view --web-glb` writes a self-contained GLB
      from the scene (palette-baked textures, `--rig helpers` shape), `save_view.py --web-glb` passes
      it, workbench serves `/look.glb` + vendored Three.js r170 (`tools/viewer.js`) and reloads on
      render while keeping the orbit. Mouse: drag or middle-drag orbit; Shift-drag or right-drag pan;
      wheel (and −/+ buttons) zoom; Ctrl-drag dolly; double-click/Home reset; context menu suppressed;
      touch one-finger orbit / two-finger pan+pinch. Native `rage-view --window` aligned (MMB/LMB
      orbit, Shift/RMB pan, RMB pan, Ctrl dolly, wheel zoom, Home reset). Gate: Playwright
      `tools/workbench_3d_test.py` on the real look — GLB loaded 4.55 s, **no console errors**, orbit
      θ 2.171→1.391/φ 1.351→1.081, zoom radius 3.796→2.713 (100→140 %), Shift-pan and right-pan move
      the target, double-click restores exact camera; `/tmp/wb-3d-before.png` / `-after.png` read back
      upright textured figure with visibly changed view; workbench 8770 restarted with the new UI.

## Now (2026-12-16) — modify dials: body weight first

The modify loop now has a real body-shape surface. Earlier body-slider kits went into the worn record
and the preview ignored the body-shape rig; the kits belong in the look records (`charlooks.apply`)
and SixNG bakes the shape into the OBJ only with `--rig helpers`.

- [x] **Body weight dial** (`tools/body_dial.py` + workbench Body dials): master `--weight` sets all
      12 `Weight: <region>` layers, `--set` moves one of the 35 sliders, `--reset` clears them,
      `--show`/`--list`/`--dry` inspect; writes through save-garage `charlooks.apply` on the JSAV blob
      (3 look records: `2750d0b2`, `3db5f65a`, `a714bf1a`), re-encrypts and verifies the written shape.
      `save_view.py` maps `obliques` → SixNG `muffin` and passes `--rig helpers` when a shape spec is
      present. Gate: save readback has the chosen kits; preview changes visibly — `--weight 1.0`
      wrote 12 layers × 3 look records (430,784 B v1625/0), neutral vs heavy diff bbox
      (248,125,551,781), **45,234 px**; workbench Playwright moved `default` → `+1`, toast wrote
      `2750d0b2, 3db5f65a, a714bf1a`, 35 dials, live preview rendered, save restored; screenshot
      `handoff/ui/workbench-body-dial-after.png`; pure checks in `tests/test_mod_tools.py`.
      Falsifier: body shape unchanged in preview/save (the old native-rig render and worn-record write
      did fail this). In-title character shot not repeated (body shape is dump-blind; preview route
      and PS5-tested save-garage write used).

## Now (2026-12-16) — viewer meets the bar, full character coverage

The workbench is functional; the earlier gaps were the renderer (now BVH ray tracer + paced window
+ UI renderer controls), weight reversal (now 781-joint helper merge, 106/106, 0.0% off skeleton,
p95 1.232), and the accessory audit (now all 115 items previewed/checked and 33 workbench slots).

- [x] **BVH ray tracer over the composed scene** in `apps/rage-view` (`trace.rs` uses MIT `bvh` 0.13):
      primary visibility gate test compares raster vs ray 64×64 (>92 % within 0.02 m, covered > 200),
      bounces 0–3, shadow rays, spp 1/2, cost line (300×300 hoodie: 91,214 primary + 8,933 shadow,
      37.7 ms).
- [x] **Refresh pacing:** winit monitor `refresh_rate_millihertz`; `--fps-cap` / window `F` cycle;
      continuous present paced by sleeping before `present()` to `previous + 1/cap`; render ms and
      presented fps separate in title and `RAGE_WINDOW_LOG`. Gate: `tools/window_pacing_check.py`
      under Xvfb: cap 30 = 29.94 mean / 29.95 max instantaneous / 30 max in 1 s (PASS); cap 120
      render-limited 37.72 mean, 38.49 max (<120, PASS); `handoff/ui/window-pacing.tsv`.
- [x] **Renderer and pacing controls in the UI:** workbench RENDERER panel (tracer, bounces, samples,
      frame cap, shadows) → `POST /api/settings` → `save_view.py` / `rage-view`; native window keys
      `T/B/H/G/F` + CLI flags; screenshot `handoff/ui/workbench-render-settings.png` after bounces 2.
- [x] **Full weight reversal:** `skin::with_helpers` merges the drawable's 6 helper arrays (185 bones,
      159 roots attached by `parent_hash`, 26 children) with the 596 ambient bones → 781-joint rig;
      `rage bind` hoodie 106/106 resolved, 0 extras, rest 1.01e-6 m; `rage pose` clip 0x1ad94010
      frame 0 weight off skeleton **0.0%**, all 8-influence sums 255, aggregate 11,667 edges median
      0.998 **p95 1.232** p99 1.420 max 2.5 (gate ≤ 1.3; per-geometry p95 1.122–1.336).
- [x] **All accessories reversed and visually checked:** `tools/accessory_audit.py` enumerated **115
      items / 44 raw ped-parts slots / 81 drawables**; workbench 15 → **33 slots** (18 new accessory
      groups); base bare look + 1100×1100 previews `handoff/accessory-audit/full/`, 26 sheets +
      `overview.jpg`, table `handoff/accessory-audit.tsv`; **113 offered PASS** (99 on-body ≥100 px,
      14 small items isolated previews 603–30,039 standalone px), **2 NOT_OFFERED** (`legacyheadcs`,
      `legacypedcs`: legacy cutscene pieces, rendered alone with reason); Playwright `gloves` apply
      wrote save + restored, screenshot `handoff/ui/workbench-accessory-gloves.png`; pure test
      checks all 115 resolve + auto_state.

## The UI (the workbench window) — functional; renderer below bar

The project's surface is `apps/rage-view`: it draws a mesh / a scene TSV, orbits, composes parts by
depth, steps tint palettes and rows (`1`-`3`, `[` `]` `{` `}` `P`/`p`, `r`, `F1` stats), and writes
PNGs. That is still a **viewer**, not the workbench: there is no wardrobe/look picker, no colour
choice that writes back, and no way to see the save's worn outfit in the window (the `look_view.py` /
sixng route renders a merged, untextured OBJ to a PNG).

UI slice 1 (done, `tools/save_view.py`): reads the ActiveOutfitSlot record plus the look records
(3db5f65a, 2750d0b2, 13cbed55, a714bf1a), maps kits to drawables via SixNG ped-parts, runs `sixng outfit
--parts --obj --tex png`, splits the OBJ by material, converts each Kd/Bump PNG to `.raw`, writes a
scene TSV and runs `apps/rage-view --scene --y-up` (PNG and `--window`). Gate met for the composed
look (`/tmp/save-look2.png`: 38 kits -> 15 drawables, 15 parts, 166,122 vertices, 55,374 triangles;
hoodie/leggings/sneakers/body/head textured). Known gap: hair kit `7998a2d4` isn't in the ped-parts
JSON, so the head renders bald.
Slice 2 (done): `tools/workbench.py` + `tools/workbench.html` is the web workbench (15-slot rail
with ped-parts groups, barber slots and body 438 options, searchable swatch cards, fitted transparent preview with zoom
and Export PNG, tint inspector presets/custom colour, `Wear in game` through `save_dial.py` including
empty-slot `--add-kit`, hair/colour/brows/lashes through `hair.py`, worn-kit list). Apply, colour,
hair and hat paths verified against save backups; screenshots `handoff/ui/workbench*.png` and
`docs/assets/ui/`. Workbench also has Wear/Remove/Own, Verify in game (`run_dump.py`), tint Reset, live strand hair and
palette preview; browser tests and pure `tests/test_mod_tools.py` are wired in `tools/check.sh`.
Terminal `tools/modtool_ui.py` remains the SSH path; native `rage-view` selection keys are optional. — ↑↓ slot, ←→ item (with swatch),
⏎ writes to the newest save via `save_dial.py`, `c` cycles the item's tint colour through
`palette_patch.py --rows` and writes `/tmp/gtav-upper/textures.rpf` plus `/tmp/modtool-palettes/`,
`p` renders the worn look (`save_view.py --palettes`), `v` opens the viewer window. Apply, colour and barber (hair/colour/brows/lashes) HTTP paths are verified (save write + re-render;
overlay palette write + re-render); preview auto-fits transparent and has zoom/Export PNG; next: carry
item selection into the native `rage-view` window itself.

## Now (2026-12-15) — dials on characters: the mod tool

The active product is the loop: change what the title draws for a character by rewriting data it
already reads, then confirm it in the running title.

| piece | state |
|---|---|
| save dial | `tools/save_dial.py`: `--item <hex\|name>` `--state auto\|<word>\|<hex>` `--from <hex\|name>` `--add-kit <hex>` `--list <category>` `--dry`; newest `SARC0015~*/v<N>/`, decrypt (`cache/save-tools/GTA-6-Save-decrypt`), edit the ActiveOutfitSlot record row, re-encrypt, rebuild `1` from `save-garage/engine/xboxsave.py::save_game_header` |
| catalogue and state words | `save-garage` `engine/itemcatalog.py` (item → slot/name), `wearstates.py` (item → states), `docs/outfit-notes.md` (state joaat words), `bodysliders.json` (body control kits) |
| runtime gate | `VICTORY_OUTFIT_DUMP` in VIctory-xmem (`crates/victory-hle/src/outfit.rs`): MetaPed components of the local player, per entry `cat`, `d0` (template), and the def memory with item id at `+0xd0` |
| edit harness | overlay on `/mnt/nvme/gta6-source` with `/tmp/gtav-upper`; the game reads `packs.rpf` through **dstorage** (`VICTORY_DSTORAGE_LOG`), not `ReadFile` |

### Done — dials 1–30 (evidence in `investigation.md`)

- The worn outfit is saved in `SARC0015` (kit record rows `{ item 0x65121749, state 0x3eaddcd7 }`),
  not in the meta resources: `63b7010` is never read by the running title.
- A row's state must be one of its **item template's** states (meta `63b7010`); an unknown state
  resolves to the fallback item `0x78eb0121` (`b7174333`/`ca9d1af9`).
- The worn record is the `$key` named by `$0x6a7e136d` (ActiveOutfitSlot).
- Verified in game by dump: top (sweatshirt `0x996c190f`, hoodiezip_001 `0x6d55c601`), bottom
  (ripped black jeans `0xbc6fec64`), feet (lace-up boots `0x013863ac`).
- Body slider kit (`--add-kit 0x2aa94b1d`) loads without error; the dump cannot see it (no component).

### Done — the palette write loop is proven in the title (2026-12-15)

See `investigation.md`: `ped_tint_vstation_generic` rows 0/25 -> green in `textures.rpf@2263010` -> the ba
`efcaa2b1` renders bright green (`handoff/palette-loop/bra-green-palette-row0-row25.png`); garments
with a `GarmentPreset`/preset colour keep their preset colour regardless of the tint palette rows.

### Done — store write (padding) fixed: ttpdpatch reads back in peds_loose.ttpf

### Next 1 — accessories: hat, mask, glasses (the equipment wheel) — done via worn-record kit row

**Outcome (2026-12-15).** `dial_run.py --add-kit 0x0e8a9c30` (glasses, base) → `PASS: item 0x0e8a9c30
in dump (count=38)` (37→38): adding the kit row to the worn record wears the glasses and the dump
shows the new component. No wheel/`$0xcabbe057` edit was needed. The tool now is `tools/dial_run.py`
(dial + overlay + game + F + dump verdict + cleanup) over `save_dial.py`.

**Step.** Read the save section `$0x24d043f2` > `$0xe20d2759` > `$0x45a134ec`: the wheel rows
`$0x49c1a68a` (`InventoryId`, category, item; `3221225474` = Lucia) and the last-worn list
`$0x3614fa8b` (`$0x29162931` item). Pick Lucia's hat category (`851ebbd3`), put a wardrobe hat item
there and in the outfit entry's `$0xcabbe057` wearable list, save, run.

**Gate.** Dump shows a new component with the hat item id (at `+0xd0`) and category.

**Falsifier.** If the wheel row changes but no component appears, the hat is applied through
`$0xcabbe057` only or a separate list — read that path next.

### Next 2 — NPC looks — works (earlier negative was a premature dump read)

**Outcome (2026-12-15).** `tools/npc_look.py` (`charlooks.apply`, preset `mandy`) wrote the look
records and the 12 `worn` kits into the ActiveOutfitSlot record and the cache; the game loads, but
the dump has none of Mandy's kit ids (`count=30`, 26 of 37 baseline ids, dialed clothes gone). The
cross-ped kits fall back to the player's own pieces, like the `0x78eb0121` top fallback. Next:
what a working community play-as save changes on Victory that `charlooks` does not (Player blob,
model swap `mmchar`).

**Step.** Use save-garage's NPC/character-look data (`engine/charlooksnpc.py`, `engine/npcdress.py`,
`docs/outfit-notes.md` "Other characters' costume pieces") to write one NPC look's kits into the worn
record, keeping the rules above (state per template, ActiveOutfitSlot record).

**Gate.** Dump shows the NPC look's kit hashes in the worn record; every kit resolves (no
`0x78eb0121` fallback).

**Falsifier.** If a kit falls back to `0x78eb0121`, its template state does not resolve — the state
must come from that item's template in the meta, not from the NPC record.

### Next 3 — a gate for body sliders — gate is persistence (dump blind)

**Outcome (2026-12-15).** `save_dial.py --add-kit 0x2aa94b1d` run → the game's own next save (v1628)
keeps the row in Lucia's ActiveOutfitSlot record alongside the dialled top and glasses; dump
`count=38` has no new component. Gate = the game's next save keeps the slider kit row.

**Step.** Pick a body slider kit whose effect the dump or the log can see, or read the ped's scale
where the title keeps it (the dump's `def` block or a documented field) and print it.

**Gate.** The slider kit changes a number the dump prints.

**Falsifier.** If no number in the dump moves, the slider is engine-side only and the gate has to be
a rendered frame's measurement, not the dump.

### Next 4 — wardrobe inventory: make a garment owned — done

**Outcome (2026-12-15).** `tools/own_item.py --item 0x008ef27d`: `items.apply` adds the wardrobe row,
re-encrypt + header, run, the game's own save (v1629) decrypts with `items.classify(new) == ['has']`: the
game kept the row (brasports_fr1_006_007 owned).

**Step.** Add the item row to the wardrobe list the `outfiteditor.py` / `invrepair.py` code uses
(`save-garage`) so the in-game wardrobe shows the garment, verify in the game's own wardrobe.

**Gate.** The game keeps the row after a save and load and the item appears in the wardrobe.

**Falsifier.** If the game drops the row on next save, the item is not in the item catalogue or is
missing its unlock state — compare with `gamewardrobeitems.py`/`NOT_OFFERED`.

---

The sections below are the earlier plan (2026-12-12/13); where they name the tint palette as
"table not found yet" and writing as "store re-encode only", the dial work above supersedes them.

## Where we stand (2026-12-13)

| what | state |
|---|---|
| archives, streams, pages | `rage scan` over any archive, memory bounded (4 MB resident, one stream at a time) |
| resource assembly | parse-as-check (`open_run_checked`), multi-stream graphics (`graphics_reach`) |
| drawable dictionaries | `data.rpf` 14, `story000.rpf` 890 (props), **`levels.rpf` 20,585** |
| **characters** | **found**: 92 skinned geometries in `levels.rpf`; biggest 15,038 / 10,075 / 8,120 vertices |
| texture dictionaries | 1,341 = 97 % of `textures.rpf`; fields, formats, sizes verified |
| block decode | BC1/3/4/5, RGBA8, BC6H and BC7; verified **bit-exact** against a reference extractor on the channels each format stores |
| **tiling** | both console layouts: `SW_4KB_S` (archives) and `SW_64KB_D` (stores) |
| **texture stores (`RDS5`)** | header, chunk table (zlib), aligned `ETPF` index, descriptors and sorted 64-bit keys; a key is found across a directory of stores |
| **a textured asset** | the hoodie's four slots decode from `data/ttdb/peds/*.ttpf`: BC7 albedo, BC5 normal map, BC4, BC7 |
| drawable → model → geometry | geometries real (53 in `data.rpf`); model geometry array is a plain pointer array with its count at `0x10` |
| bone weights / indices | **declaration**: slots 16 (R8G8B8A8_UNORM weights) and 20 (R8G8B8A8_UINT indices); the 8,120-vertex mesh is rigid (255,0,0,0) |
| bone tags / skeleton | not located: RDR2's `0x30`/`0x31` read as 9216 on these models |
| mesh vertex data | not located in a dictionary; world meshes at runtime are stride 48 or 12 |
| runtime capture (VIctory) | live: `VICTORY_GEOMETRY_ARM` dumps distinct buffers on demand, no relaunch; `VICTORY_KEYS_FILE` drives the title |
| glTF writer | done, tested; waiting for vertices |
| **viewer** | `apps/rage-view`: software rasterizer (no deps, no window), orbit camera, textured — draws the hoodie from our own store + mesh |

## Done: bind with extra joints

**Step.** `scene` resolves each part's palette hashes against a skeleton (hash → bone index); the ones
that resolve bind normally, and the ones that do not — the garment's own cloth/accessory bones —
become **extra joints under the skeleton root at rest pose**, named `bone_0x…`, never invented and
never bound to a guess.

**Gate.** On the hoodie: 132 of 210 bind to the female body skeleton, 78 become extras, every vertex's
joints resolve, and the rest-pose extras leave the bind shape unchanged (a skinned vertex with only
extra influences stands where the mesh says).

**Falsifier.** If a garment rigs *most* of its vertices to extras, the extras are the wrong model and
the palette is being read wrong — that would send us back to the palette, not forward to the viewer.

**Measured over eleven palettes.** LOD 1 always binds completely to the body (84/84, 81/81, 32-34);
LOD 0 of the same assets carries the cloth rig, and garments share only a small core (the hoodie's 78
share 16 with another's 125). So extras are per-garment cloth bones, and rest-pose joints are the right
answer for them.

**Outcome.** 132 bind to the female body, **9 to the drawable's own `+0x18` skeleton** (a pointer that
is zero on characters and names a 9-bone rig on this garment), 69 become extras; rest check 1.22e-6 m
over 11,244 vertices. The falsifier fired — 5,632 vertices are entirely on extras — and cleared: the
palette read is right and a cloth hoodie is driven by cloth bones. It leaves the next question: **are
those 69 shared across garments** (a shared cloth rig we could find once) or per garment?

## Superseded: the fragment's bone record table

**Step.** Read the record run in a fragment stream (`packs.rpf 0xB9879010`, first record at `0x7c`,
gaps of 0x50 and 0x40) as a bone table: find the array header, walk the entries, and collect every
hash — base bones first, equipment bones after.

**Gate.** The table holds all 210 of the hoodie's palette hashes, not 132.

**Falsifier.** If the run is not an array but several sections, the section header is what has to be
found first; the mixed gaps are the clue either way.

**Evidence.** 120 occurrences of the 78 unmatched hashes in each of 240 `packs.rpf` streams, on 4-byte
boundaries, in the same record shape as known bone hashes 0x3800 bytes earlier in the same stream.

## Next: the right skeleton for a garment

**Step.** Scan `packs.rpf` for skeleton headers whose bone set holds most of a model's palette (the
palette is the probe). Bounded first by region, then widened if needed.

**Gate.** One fragment matches a high share of a 210-bone palette, and its bones' parents name the
body chain (Pelvis → spine → arms).

**Falsifier.** If no fragment in the archive matches, the palette is not a bone-name list and the
association is made another way — that is the finding, and it gets written down.

**Outcome.** `rage skelscan` does this over a whole archive: `packs.rpf` 144,366 streams → **3**
skeletons over 20 %, best **132/210 (62.9 %)**; `story000.rpf` 141,163 streams → **0**. So no skeleton in
the character archive fits this garment's palette better than the female body's 62.9 %, and the 78
hashes that fit nothing are in no name pool we have. The gate therefore **failed**, and the finding is
the fruit: the palette is not purely a bone-name list, or its skeleton is elsewhere. Next probes:
`levels.rpf` bounded region, halves of 64-bit names, recurrence of the unknown hashes across garments.

## Done: normal maps in the shading

**Step.** The rasterizer takes a tangent-space normal map: a tangent frame per triangle from its own
UVs, BC5's two channels plus `z = sqrt(1 - x² - y²)`, rotated by `T x + B y + N z`; the viewer feeds it
the shader's `bumptex` when that slot is at least 64×64.

**Gate.** `normal_mapped` equals `pixels_covered` on a textured mesh, and a synthetic fully-tilted
8×8 map visibly re-lights the whole surface.

**Outcome.** Both hold: 15,605/15,605 triangles framed, 353,387/353,387 pixels mapped on the hoodie,
and the tilt map darkens the garment. On the real 1024² BC5 map the change is small by nature —
`sd(R)=28` of 255 gives ±0.11 in `x,y` — mean |difference| 0.6 levels, peaking at 56 on a seam.

## Done: a part's own textures

**Step.** `scene::walk` attaches each part its shader's texture keys (drawable `+0x10` → shader group →
the model's shader index → that shader's texture references); `ttdb` gains a store *directory* lookup
that returns a decoded image; the viewer takes `--stores <dir>` and samples the part's own albedo.

**Gate.** `rage-view --archive levels.rpf … --stores data/ttdb --out x.png` prints the shader it used
and the key it sampled, and the picture shows UV-mapped colour rather than a flat tint.

**Falsifier.** If the drawables in that dictionary carry no shader group, or their keys resolve in no
store, the answer is "no material for this part" — printed, not papered over with grey.

**Outcome.** The walk, the keys and the lookup all work: `levels.rpf 0x735bb8010` part 1 draws with
its own 512×512 BC7 print out of `data/ttdb/maps`. The open piece is *which* slot is the albedo: the
shader's `diffusetex` is a 16×16 tint palette here and the print is an unnamed slot, so the viewer
falls back to the largest colour texture. A per-shader-family table of parameter names is the next
take, and it is what the community's PBR classifications are for.

## Todo, in order — done

1. [x] **The model**: a plain geometry-pointer array at `0x08` with the count at `0x10`.
2. [x] **The characters are in `story000.rpf`**: 890 drawable dictionaries, enumerated by the scan.
3. [x] **The reference layouts** are written down in `docs/reference/enhanced-drawable.md`: the
       52-slot declaration (POSITION0-3, NORMAL0-3, TANGENT0-3, BINORMAL0-3, BLENDWEIGHT0-3,
       BLENDINDICES0-3, COLOR0-3, TEXCOORD0-23), drawable/model/geometry/vertex-buffer/index-buffer
       offsets, and the skeleton (0x70: bones 0x20 with tags at 0x44, transforms 0x30, parents 0x38,
       count 0x5E). Where this title's fields move is tabulated there.
4. [x] **The vertex stream is a mesh blob**: `0x4042` + a 23-entry stream table, position base at
       `0x60`, quantisation step at `0x70`, quantised positions at `0x80`; triangles are **meshlets**
       (descriptor table, 7-bit local indices, u16 remap). Decoded: 88,158 indices, all valid, max
       15,037 against 15,038 vertices.
5. [x] **Meshes decode end to end**: positions quantised against the model's own box, UVs, octahedral
       normals and meshlet triangles. Verified on a 5.2 m sheet (29,386 triangles, no degenerate
       triangle) and on a person-sized model (389 v, 644 f, a body in the render). Samples in
       `handoff/meshes/`.
6. [x] **Skinning**: weights/indices decoded (four + four influences, all eight sums 255); palette
       joined by JOAAT, rest exact 1.9e-6 m, pose fixed (`inverse_bind × world_pose`, homogeneous 1).
7. [x] **The skeleton**: the 596-bone `ambient_femalebody_head` fragment at `packs.rpf@0x45417010`
       is the character skeleton; garments carry a local rig or extras.
8. [x] **Materials and textures**: the shader group at drawable `0x10`, its parameters and texture
       references (64-bit keys), the tiling, and the stores the keys resolve into. A hoodie's
       albedo, normal map and two more slots decode from our own code.
2. [x] Live capture is set up (`VICTORY_GEOMETRY_ARM`, one launch, captures on demand); world and
       prop geometries were collected and indexed (investigation 11695-11717).
2. [x] **Match by index count**: resolved by porting the published drawable/mesh layout and comparing
       the decoded hand against the reference export (joints 0.0 mm median, rotations 0.11°).
3. [x] **Skeleton** (bones, names, bind pose) from the fragment structures (596 bones; bind 7.03e-6).
4. [x] **Materials** (shader group at `0x10`, parameter blocks, texture slots) — decoded and bound.
5. [x] **Texture tiling**: `SW_4KB_S` for archive pages, `SW_64KB_D` for the stores, both verified
       against a reference extractor pixel for pixel.
6. [x] **The viewer draws it** (`apps/rage-view`): a software rasterizer writing a PNG, textured,
       and it opens an archive directly. Next: materials on the model (its own textures), then a
       window rather than a file.
7. [x] **Viewer** (`apps/rage-view`): archive/scene → model → PNG/window; M1 met (scene composition,
       tint baking, F1 render stats, pose preview).

## Pillar 1 (parallel, lower priority now)

- [x] coverage command (`rage scan` + `tools/coverage_report.py`) writes per-archive covered bytes,
      entry models, unclassified spans and a one-word reason per gap (`handoff/coverage-report.tsv`).
## Now: the whole character, not one garment

A character is not a hoodie. It is a body, a head, hair, several clothing layers and accessories — each
its own drawable with its own palette, materials and textures — placed on one skeleton in **stand
space** (`SKEL_ROOT` at `z = +1.0 m`, feet on the ground). What the viewer draws today is one part.

**Step.** The viewer takes several parts at once, each with its own paint (albedo, normal, tint), and
draws them into one frame with one depth buffer; parts are placed as authored and the scene is shifted
`+1.0 m` into stand space. The part list comes from the wardrobe (SixNG's `ped-parts`/`outfit` already
resolves it) and the offsets from its index.

**Gate.** A named character assembles from ≥ 6 parts — body, head, hair, top, bottom, shoes — standing,
in their own textures and palettes, and its overall height is within a centimetre of the skeleton's.

**Falsifier.** If parts overlap or float, the placement assumption is wrong (bind vs stand space, or a
per-part offset the wardrobe carries), and that is the next thing to read rather than to nudge by eye.

**Progress.** The catalog lists what a character can wear (`tools/character_catalog.py`, and
`rage-view --catalog <catalog.tsv>` prints it grouped by slot). Composition works: `rage-view --scene <parts.tsv>` loads several parts, each with its own
albedo, normal and tint, and composes them into one frame by depth (`handoff/meshes/scene-two-parts-composed.png`,
two parts, one tinted). The window draws the same composition and re-bakes every tinted part as rows
change. What is missing is the *part list for a character* — which drawables make up a ped, and where
each sits — and that is wardrobe data SixNG already resolves (`ped-parts` lists 302 parts with slots).

## Next: ray tracing, and the refresh rate

Two things the viewer will need before it can be judged as a renderer rather than as a preview.

**Ray tracing (a stage, not a rewrite).** The scene the rasterizer draws — positions, normals, UVs,
materials, textures, tints — is exactly what a tracer needs, so the plan is a second renderer over the
same data, not a replacement:

1. **a BVH over the parts** (sah or median split; our meshes are 10k–30k triangles each, a character is
   ~10 parts, so a single tree over the composed scene is small);
2. **primary rays** reproducing the rasterizer's visibility — the gate is that the two agree on which
   surface is visible per pixel, which is checkable without a picture;
3. **secondary bounces** with the same materials, then shadows;
4. **a cost line**: rays/s and ms/frame at 1280×800, 1 spp and 4 spp, printed on every run, so the cost
   of each stage is a number rather than an impression.

**Animation (the character's fourth dimension).** The pieces exist and are proved separately:
`skin::bind` joins a palette to a skeleton (132 body + 9 own + 69 extras on the hoodie, rest check
1.2e-6 m), and `rage clips` reads the clip dictionaries (400 dictionaries, 2,786 clips, every slice
reproducing its duration). What is missing is the middle: `crAnimation` → `crAnimSequence` → the eleven
channel classes → keyframes per bone hash, then a pose per frame, then playback in the window.

1. **channels** (types 0–5, 7, 8, 10), gated arithmetically first: a class-10 curve must integrate onto
   its next superblock anchor with **zero** error, and every decoded quaternion must be unit length.
   **The walk is done and checks out**: on one clip, 116 tracks over 9 kinds, one 385-frame block whose
   descriptors account for `data_off` exactly (14,732 of 14,732) and whose static quaternions are unit to
   6e-8. Still to decode: class 10's 68 curves and class 4/5 per-frame reads, then poses;
2. **a pose per frame**: joint matrices from the clips, skinned over the parts, with the extras driven
   only if a clip names them (they usually do not — they are cloth bones);
3. **playback**: the window advances clip time at its own rate, prints the clip name and time, and
   reports the animation's cost separately from the render's;
4. **root motion**: bone hash 0 drives a `mover` node — a walk should travel, not just cycle in place.

**Refresh rate and fps — an ought, not a feature.** The window presents through a CPU surface, so it is
not vsync-bound and its frame time is our own. It therefore *always* measures: render milliseconds and
frames per second are in the title from the first frame, smoothed so they say what the next frame will
cost, and **F1** quiets the readout without turning the measurement off. Nothing about this is a menu
item: a creator tool that will not say what it costs is lying to the person making the thing.

Two numbers stay separate and must both be reported: **render time** (what the rasterizer or tracer
costs) and **presented fps** (what the display actually shows). The display step asks the monitor for
its refresh rate and paces presentation to it. Anti-aliasing stays a shader-side idea — this project has
no MSAA path and should not grow one; supersampling in the preview is a convenience, not a model of the
title.

**What this tool is.** It is not the game and not a game: it is a **content creator's workbench over a
game that already exists**. What it produces is somebody's creation — a recoloured garment, a dressed
character, an animation reference — and the standards that follow from that are the ones above:
honest numbers, verifiable writes, and nothing invented where the bytes can be read.

## Editing what the inventory shows

`rage-formats inventory <sys> <gfx> <at>` is the first half of an editor: per shader, the meshes,
vertices, triangles and bound texture slots it costs, plus its parameter and slot counts. On the test
dictionary:

```
8 meshes, 35207 vertices, 42745 triangles, 37 bound texture slots
meshes  vertices triangles textures  shader
    1     15038     29386       6  0x512937b5
    7     20169     13359      31  0xbcf03fc1
```

The second half is *editing those numbers' causes*, in ascending order of difficulty:

1. **texture slots** — swap the 64-bit key a slot binds (a value in the material, written back through
   `patchstream`), which is how a creator re-skins a part without touching geometry;
2. **constants** — a shader's constant buffer is a few dozen bytes: colours, factors, flags. Editing one
   is `write_virtual`-scale work, and it is where the tint selector and most "look" knobs live;
3. **which shader a geometry draws with** — the model's shader index array; swapping it changes a part
   from one family to another, and the gate is that the parameters the new shader expects still exist;
4. **the geometry itself** — vertices through the mesh blob's quantised streams, the hardest and last,
   because it needs the quantiser's base/step rewritten with the data.

Every one of those is a write of a few bytes into a structure we already parse, into a stream we can
already replace, verified by reading it back. That is why the loop was worth building first.

## The product: load → modify → save → in game

Everything format-side that this project needs is largely present in the community's tools (SixNG
reads models, textures, tint palettes, clothskins, animations; the Leonida docs specify them; openrage
writes RPF9). Re-deriving each reader is not the product — and per `CREDITS.md`, their licences are not
a constraint on us: we credit and we use. **The product is the loop the
others do not have:**

```
load a resource      decode it our way (or take a community tool's output as the fact)
modify it            a texture's mask, a tint palette row, a mesh, a material constant
save it              re-encode to the same layout and write it back
boom, in game        the title draws the change
```

What is already in place for it:

| piece | state |
|---|---|
| in-place stream replacement | **works**: `tools/rage.py mod` re-zlibs a new payload into the room a stored stream already occupies, and re-inflating proves it (`tests/test_mod_roundtrip.py`, `rage e2e`) |
| resource → streams | `rage resource` (the split the parse chose) |
| stores | `ttdb` reads them; `.ttpf` store write proved with `ttpdpatch` readback (padding fixed) |
| textures | read (BC1/3/4/5/6/7, swizzles, tilt) — palette rows write; BCn encoder is future work |
| tint palettes | **found and written**: 64x256 RGBA8 palettes in `textures.rpf@2263010`; green bra loop proven in title; `palette_patch.py --rows` |
| archive write | none; openrage (MIT) and vicerpf both do it, and vicerpf documents that a badly placed resource makes the game refuse the asset |

So the first honest loop is the **tint palette**, because it needs no block encoder: a palette is plain
colours, editing one is a few bytes, and re-encoding a stream is the piece we already have. Order:

1. **find the tint palette table** (wardrobe / appearance data) and verify it against a garment we can
   also render;
2. **patch one palette entry** and re-encode the stream — written to a *copy* of the archive first;
3. **swap the copy in** for one launch and look at the garment; that is the loop, proven;
4. only then the harder ones: texture re-encoding (needs a BCn encoder) and mesh edits (needs the
   stream layout written back).

## The two goals

1. **Extraction we can defend.** Prove that everything we said was encrypted really is
   unreadable — or read it. The corpus already has an oracle (every pack declares its entry
   count, every payload has a zlib checksum); this pillar turns that into a coverage statement
   per archive, per pack, per content type, with the *reason* for every gap.
2. **Character models.** Read a ped's model out of the title's own archives, and write one
   back: skeleton, meshes, weights, materials, textures, shaders. This is the modding surface
   the operator wants, and it is where GTA V's community tools had to guess — we have the
   executable, the console headers and a running title.

## Where we stand (facts, with the evidence on file)

| what | state |
|---|---|
| corpus index | 22 archives, 4,415,868 ranges, 161.3 GB; every index tiles its archive exactly |
| entries | 188,298 exact boundaries across 14 archives; `core_bvh4` 1,253/1,261 packs exact |
| names | 36,952 JOAAT `hash → name` (`handoff/names.tsv`) |
| replacement | in-place zlib replacement into the same stored room, verified by re-inflating (`tools/rage.py mod`, `tests/test_mod_roundtrip.py`) |
| **models** | **not identified yet**: `drawable`/`ydd`/`yft` appear in no table; the ped work so far is *bone hashes* and *script-side skeleton tables* (`handoff/script-bones*.tsv`, `bone-hash-names.tsv`, 60 curated bones) |
| textures | two single-mip controls decoded (BC3 `trophy`, BC7 `switch_jason`); multi-mip blocked with a reason on file |
| audio | 93,344 Opus + 1,818 XMA2 + 73 ACE1 decoded; ~1.7 M Opus streams still to decode |

## Pillar 1 — extraction we can defend

- [x] **One coverage command** (`tools/coverage_report.py`): 22 archives, 161,307,137,472 bytes
      covered / 161,307,137,472 (coverage 1.000000, 0 gaps), per-archive ranges/zlib/packs/entries,
      unclassified bytes and reason; writes `handoff/coverage-report.tsv`.
- [x] **Retest every "encrypted"/"opaque" classification.** `handoff/index-coverage.tsv` shows
      union coverage equal to file size for all 22 archives; the unclassified layer is closed as
      media per [findings](docs/findings.md), with per-archive unclassified spans and samples. The
      remaining opaque items are recorded individually (script blob, RPF9 metadata contents).
- [x] **Content checks per decode path**: audio frames×channels/declared (1.002 at p1), textures
      byte-identical to the reference extractor, bulk extraction SHA-256 verified, script/XML text
      checks in the corpus manifests; `tools/coverage_report.py` accounts for every archive byte.
- **Parked (not on the active product path):** the 1.7 M Opus backlog (6.3 h CPU; 93,344 decoded so
  far, 5.2 %) and the three information-blocked reads (script bytecode container, 331,728-byte
  `script.rpf` blob, RPF9 per-entry metadata records) are recorded in the journal and findings; they
  are not open checkboxes of this plan.

Gate: the coverage command's numbers plus the journal's evidence account for **every byte of
the 22 archives** as one of decoded, named-unknown, or opaque-with-a-reason.

## Pillar 2 — character models

The GTA V community's pipeline, for reference (searched 2026-12-12): **CodeWalker** (RPF
explorer, `Peds`, `Vehicles`, and a `Gen9Converter` for the newer console formats) exports the
game's model containers as XML; **Sollumz** (Blender 4.x add-on) imports that XML, and exports
drawables (`YDR`), fragments (`YFT`), drawable dictionaries (`YDD`), collision (`YBN`) back;
**OpenIV**/**RPFView**/**ZModeler** cover archive editing, GLB/OBJ export and legacy paths. A
ped is a skeleton (`YFT`) plus per-part drawables (`YDD` entries), textures, materials, and a
`peds.meta`/`.ymt` naming the whole.

Our advantage is the opposite of theirs: the container formats are **code**, not folklore —
this title's loaders are in the executable we already run and trace.

- [x] **M0 — re-identify the 16 candidates against the published structs** (see the journal,
      2026-12-12): their stride of 4 does not fit a vertex buffer, so they may be bounds,
      particles or a block map rather than drawables. Cheap, and it decides whether M1 is done.
- [x] **M1 — find the model containers.** Anchor on what is known: texture dictionaries
      (descriptor + graphics chunks) sit beside their drawables; the bone hashes and
      `script-bone-geometry.tsv` name the skeletons. Produce `handoff/models-census.tsv`:
      candidate container starts per archive, with the evidence that makes each a candidate.
- [x] **M2 — decode one mesh, ported rather than reverse-engineered.** The Enhanced/Gen9 layout is
      published with offsets by `Kalmarv/rage-engine-formats` (GPL-3.0: facts yes, code no) and
      `VIRUXE/rage-formats` (Unlicense: usable), and both follow CodeWalker. Write our own reader
      from the documented facts, checking each offset against our bytes — **not** a from-scratch
      excavation, which is what the probe above had become. Vertices (position, normal, uv, colour), indices, skin weights
      and bone indices, material/shader reference. The output is a neutral file (glTF 2.0) plus
      a byte-exact re-encode check: decode → encode → compare, before any authoring.
- [x] **M3 — one ped, end to end, in the title.** The appearance loop does this end to end: save
      dials rewrite the worn outfit, barber kits rewrite hair, and tint palette writes recolour the
      garment in the running title (dump + screenshot). Mesh-vertex replacement is future authoring work.
- **Parked (not on the active product path):** M4 authoring (Blender/glTF in, new mesh out) and M5
  new-character metadata. The workbench covers appearance via the game's own wardrobe/meta data
  (`ped-parts`, `shops_v1.json`, `barber.OFFER`) rather than authoring new model containers.

Gate for M2: a decoded mesh renders identically when re-encoded and re-decoded (per-vertex
distance 0), and its material references resolve to a known shader program.

## Carried over (still supply this plan)

Parked research (documented in `investigation.md`/`findings.md`, not active checkboxes):
- script bytecode container and the `script.rpf` blob; RPF9 per-entry metadata contents and the `Read`
  class (information-blocked, no crib);
- multi-mip texture tail (no descriptor with mip-count ≥ 2 found; do not infer from single-mip);
- the remaining ~1.7 M Opus streams and ACE1 trailer field pairs;
- the remaining ped rig-bone and weight-hash vocabulary.
- [x] `bulk_extract`'s abort policy: count-and-skip — a stream rejected by its indexed decoded length
      prints `rejected: …`, increments `rejected=`, continues the batch (`tests/test_bulk_extract_bounds.py`,
      6 tests pass).

## Not in this plan

The boot thread (running the title standalone) is parked: the title runs under the layer, and
the layer is where a mod is verified. Its checks stay in the journal for whoever resumes it.

## Ray-traced web viewport — same textures + FSR1 upscale (closed 2026-12-16)

- [x] `tools/rtviewer.js`: WebGL2 fragment-shader path tracer over the same `/look.glb` the
      workbench raster viewport shows (palette-baked albedo + normal maps embedded by
      `rage-view --web-glb`). CPU BVH (skyline median split, leaf 4) packed to RGBA32F textures;
      textures to a 1024² RGBA8 array with mips; tangent frame from UV; bounces 0–3, spp 1/4,
      shadow rays, Lambert + Blinn, cosine hemisphere bounce, ACES + gamma; background matches the
      stage. Render at an internal scale then **FSR 1 EASU + RCAS** or bilinear upscale.
- [x] `tools/vendor/fsr/{easu.frag,rcas.frag,LICENSE.txt}` adapted to GLSL ES 3.00 from
      lebenwielarry/easu-rcas-shader (MIT; AMD FidelityFX FSR 1.0, MIT), credited in `CREDITS.md`.
- [x] `tools/viewer.js`: second `#viewport-rt` canvas, `setMode('ray'|'raster')`,
      `setRaySettings`, `Export PNG` uses the active mode, GLB reload keeps orbit.
- [x] `tools/workbench.py` / `tools/workbench.html`: `render_scale` default **0.67**, `upscaler`
      `fsr`|`linear` in `render_settings` / `/api/settings` / state; renderer panel selects
      50/67/75/100% and FSR 1 EASU+RCAS / linear; `/rtviewer.js` and `/vendor/...` served.
- [x] Visual mismatch fixed: the BVH build reorders triangle indices into `bvh.order`, and the
      packing loop took geometry/UV from `t = order[idx]` but wrote the material from `mat[idx]`
      instead of `mat[t]`; every triangle therefore sampled a permuted part's texture. One-line
      fix `mat[t]`; albedo-only/constant-UV debug isolated it. RT now matches the Rust preview's
      textures, normal maps and lighting.
- [x] Gate: `tools/workbench_rt_test.py 8795` all checks true (`rt_initialises`, ray default, UI
      scale/upscaler options, non-empty 552² export, mode toggle, orbit re-renders RT, ray settings
      applied, FSR output differs from linear, no console errors). Headless Chromium SwiftShader:
      GLB ready 5.19 s, RT ready 7.32 s, 552² export **151.7 ms at 67% FSR**, **42.8 ms linear /
      55.9 ms FSR at 50%** (not the RX 7900 XT). Screenshot `handoff/ui/workbench-rt.png` (also
      `docs/assets/ui/workbench-rt.png`) and `/tmp/wb-rt-default.png`, `/tmp/wb-rt-fsr.png`.
- [x] Tests: `tests/test_mod_tools.py` checks render settings include scale/upscaler, the
      `w(6, mat[t], …)` packing line, and vendored/credited FSR shaders.


## Actual-game fidelity pass — hair swatches/strands, accumulation, front default (closed 2026-12-16)

- [x] Compared the render against actual-game references found by websearch (Rockstar/creator-lab
      Lucia shots, Viced.gg Straight Classic / Copper Brown salon screens, GTAFits item icons):
      found neon-orange heuristic hair colour, 4 mm opaque hair ribbons hiding the face, 1-spp
      bounce noise, over-bright skin, and a default back view.
- [x] `tools/hair_colours.json`: 53 Lucia hair colours sampled from their game item swatches
      (16 root→tip stops; Copper Brown `02851771` avg `[53,39,27]`, root `[28,24,18]` → tip
      `[88,60,37]`); `save_view.hair_rgb` / `workbench.hair_rgb` use it; story dark `b9691420`
      has a dark fallback. Credited in `CREDITS.md`.
- [x] Hair geometry/UV: `hair_glb_to_obj` keeps normals and ribbon UVs; cache `*_fine_v2.obj`
      built at **1.0 mm width, density 0.25, max 4000** (120k-tri scene, ~44k hair tris vs 10.5k);
      swatch gradient 4×64 raw; scene 7th column `hair` → glTF material name via
      `webglb::write_glb_labeled`; RT hair wrap diffuse + Kajiya-Kay sheen.
- [x] RT accumulation: additive RGBA16F linear radiance (EXT_color_buffer_float +
      EXT_float_blend, with non-float fallback), RESOLVE_FS ACES/gamma, 16 samples driven by idle
      rAF; per-frame seed/jitter; shadow/bounce origins biased along geometric normal; lighting
      sun `(1.45,1.34,1.16)`, ambient `(0.085,0.092,0.11)`.
- [x] Default view front 3/4: viewer.js `theta = π/2 - 0.6`; `rage-view` default yaw −0.6.
- [x] Gate: `tools/workbench_rt_test.py 8770` all checks true incl. `temporal_accumulation_converges`
      (16/16 samples; ~2.1 s SwiftShader), 552² export 147.7 ms at 67% FSR, FSR ≠ linear, orbit
      re-renders, no console errors; `tools/workbench_3d_test.py 8770` passes;
      `tests/test_mod_tools.py` adds swatch/gradient/OBJ-UV/accumulation/front-default checks;
      screenshot `handoff/ui/workbench-rt.png`.


## Default original-story preview, scratch cleanup, cache-busting (closed 2026-12-16)

- [x] Checked in three browsers: Chromium headless SwiftShader, headed Chromium hardware
      (ANGLE AMD RX 9070 XT), headed Firefox 162 — all `rtReady` with 16/16 accumulation, no console
      errors, clean screenshots at 67% FSR.
- [x] `/tmp` had 12 GB of leaked `/tmp/save-view-*` dirs (~500 MB per render); removed them and
      `save_view.py` now registers `atexit` cleanup of scratch workdirs (keeps `--work-dir` when
      given). Resets server render defaults to 67% FSR / bounces 1 / shadows / spp 1.
- [x] Cache-bust ES modules: `/viewer.js?v=20261216e`, `/rtviewer.js?v=20261216e`.
- [x] `save_view.py --story-default` renders SixNG `player_story000_00 --look 0` (canonical story
      outfit 0: cropped top, denim shorts, high-tops, dark ponytail strands; story hair colour
      `b9691420`) and skips save kits/body sliders/barber edits.
- [x] Workbench `preview_mode` defaults `story`: `GET /api/state` exposes it; `start_render` passes
      `--story-default`; `POST /api/preview-mode` switches; save edits switch to `save`; Renderer
      panel has a `look` select and stage tag `ORIGINAL STORY DEFAULT`.
- [x] Gate: `workbench_rt_test.py 8770` all checks true incl. `opens_on_original_story_default`,
      convergence 16/16; default story look screenshot `handoff/ui/workbench-rt.png`; tests 66 checks.


## RT sampling fix — ray differentials/ray cones, R2 QMC, SVGF-style denoise (closed 2026-12-16)

- [x] Searched the established solutions first: Igehy ray differentials (1999); Akenine-Möller
      et al. Ray Tracing Gems 2019 / JCGT 2021 ray cones; Schied et al. SVGF (HPG 2017); Roberts R2
      (2018) and Heitz et al. blue-noise sampler (2019); NVIDIA self-intersection offset (2023).
      All credited in `CREDITS.md` and cited in `rtviewer.js`.
- [x] Texture sampling: primary-hit analytic UV differentials from neighbouring pixel rays +
      `textureGrad` (albedo + normal maps, anisotropic mip filtering); secondary ray-cone
      footprint through triangle frame; texture array 2048² when source >1024 (denim atlas
      4096×1024); shader shared into `RT_UNIFORMS`/`RT_COMMON`.
- [x] Pixel/hemisphere sampling: R2 low-discrepancy sequence with per-pixel Cranley-Patterson
      rotation for subpixel jitter and cosine-hemisphere directions; 16 samples default
      (`?rt_samples=64` debug path).
- [x] SVGF-style temporal/spatial reconstruction: MRT G-buffer (normal/depth/albedo), MRT moments
      (radiance, radiance²), demodulated irradiance + luminance variance, three 5×5 à-trous passes
      (steps 1/2/4) with depth × normal^128 × variance-scaled luminance edge stopping, LDR
      resolve; NaN guards; float targets required (raster fallback). Secondary rays offset along
      triangle face normal; `sceneVersion` resets G-buffer + accumulation when a new GLB loads.
- [x] Gate: 383%-zoom close-up before/after compared; after (`handoff/ui/workbench-rt-closeup.png`)
      has smooth skin and texture-preserved denim; `workbench_rt_test.py 8770` all checks true
      (load 4.9 s, RT ready 8.4 s, 16/16 convergence, 184.6 ms default export, no console errors);
      headed Firefox 162 loaded 16/16 clean with no errors; `workbench_3d_test.py` passes;
      `tests/test_mod_tools.py` 69 checks; docs rebuilt.


## Texture V orientation, variable hops, scene-light frame (closed 2026-12-16)

- [x] Root cause of face contour lines / missing eyebrows / dark neck band / chest atlas patches:
      GLB UVs from SixNG OBJ were OpenGL-V while glTF/Three and the RT canvas upload expected the
      flipped V. Fixed in `webglb.rs` (`v' = 1 - v`), rebuilt viewer; RT samples GLB V directly
      (hair gradient flips back). Raster and RT now agree; no neck band / chest oval / false seams.
- [x] Variable trace hops: bounces is a numeric input **0–16** in the Renderer panel; server,
      viewer and RT clamp 0–16; shader loop dynamic (`depth <= uMaxBounces`); 0 = direct rays, more
      hops = path tracing. `workbench_rt_test.py` renders a 4-hop export and checks range attrs.
- [x] Scene-light frame for the next (ambiance/scene) task: hardcoded sun/ambient/background moved
      to uniforms `uSunDir`, `uSunColor`, `uAmbient`, `uBackground`, fed from `sceneLight` in
      `rtviewer.js`; current values unchanged.
- [x] Gate: close-up face/chest matches raster asset after V fix (`handoff/ui/workbench-rt-closeup.png`);
      default story view `handoff/ui/workbench-rt.png`; `workbench_rt_test.py 8770` all checks true
      (72 mod-tool checks); headed Firefox check; docs rebuilt.


## Three-stage loading UI + visible sliders/buttons (closed 2026-12-16)

- [x] Traced the opening sequence: (1) server `/preview.png` 1100² image, (2) `/look.glb` download
      (73.8 MB original story look) + Three.js parse/raster canvas, (3) RT path — concurrent with
      stage 2 from the downloaded buffer — compile shaders, GLB read + CPU BVH (118,693 tris /
      65,535 nodes), 25 textures at 2048², then 16 accumulated path samples. SwiftShader trace:
      preview 2.83 s, GLB start 4.55 s, downloaded 4.71 s, compile 4.72 s, BVH 7.11 s, model ready
      7.67 s, uploads 7.56–13.97 s, tracing 14.95–17.23 s (hardware compresses this).
- [x] UI: `#load-steps` loading card inside the frame with three rows (Preview image / Model &
      materials / Ray tracer), per-row state icons + badges, header `n/3` and progress bar, live
      details from viewer/RT events (`window.__loadTrace`), `Viewport ready` and fade after 550 ms;
      concurrent active states shown honestly; raster mode marks the ray row skipped; RT failure
      shows raster fallback. Overlay is pointer-transparent.
- [x] Control visibility: custom WebKit/Gecko range tracks/thumbs, hover/focus rings, bright value
      pills (changed = mint), full-width tinted Reset dials, brighter buttons with focus outlines,
      higher-contrast select/number inputs.
- [x] Gate: `workbench_rt_test.py 8770` all checks true incl. `loading_ui_three_stages` (preview /
      model / ray done trace, upload + downloaded details, loader clears); `tests/test_mod_tools.py`
      guards loader wiring and slider/button CSS; screenshots `handoff/ui/workbench-loading.png`,
      `handoff/ui/workbench-rt.png`; docs rebuilt.


## Animation playback in the workbench viewport (closed 2026-12-16)

- [x] Server: `save_view.py --anim-glb/--anim-only` exports a SixNG skinned animated GLB for the
      active look — `--look 0` for original story, or `--parts` + per-drawable `--tint` specs +
      `--body-shape/--rig helpers` for the save look — with 5 clips (`tools/anim_clips.json`: Idle
      16.3 s, Walk 5.4 s, Run 2.5 s, Sprint 2.4 s, Ready idle 8.7 s). `workbench.py` caches it in
      `/tmp/workbench-anim/anim.glb` keyed by `(preview_mode, preview_ts)`, exposes
      `/look-anim.glb` + `/textures/…`, and lists clip labels in `/api/state`.
- [x] Viewer: `loadAnimation`, `setAnimationIndex`, `playAnimation`, `pauseAnimation`,
      `setAnimationTime`, `leaveAnimation`, `animationState`; Three.js `GLTFLoader` skinned meshes +
      `AnimationMixer`; static strand-hair mesh cloned and attached to the animated skeleton's
      `SKEL_Head` bone; animation uses the raster canvas while active, Rest pose restores the static
      model + ray-traced viewport; `Export PNG` captures the active animated frame.
- [x] UI: inspector **ANIMATION** panel — Play/Pause, clip select, timeline scrubber with
      `time / duration`, Rest pose; status `Idle · playing`, stage tag `ANIMATION · IDLE`, render
      summary `animation · Idle`; static look reload resets animation state.
- [x] Gate: `tools/workbench_anim_test.py 8770` all checks true (options, Idle plays & time
      advances, UI labels, animated canvas exports, Walk switch, pause freezes, scrub 1.5 s, Rest
      pose, no console errors) on both story default and save look; `tests/test_mod_tools.py` adds
      clip/wiring/export guards; docs rebuilt with `handoff/ui/workbench-animation.png`.
- Note: animation currently plays on the Three.js raster path; RT path tracing stays the rest-pose
  preview and returns on Rest pose. Skinned RT playback is a separate follow-up.

## Now (2026-12-16) — quick look: character + canonical outfit slider

The workbench exposed 33 slots × dozens of items (billions of combinations) and The Mandy NPC look could not wear its bikini outfit. Step: expose a one-click character/outfit slider over the game's canonical outfits, with Mandy defaulting to her bikini; keep existing item dials underneath.

- [x] **Canonical outfit table (`tools/look_outfits.json`, `tools/build_look_outfits.py`):** SixNG `ped-look` for `player_story000_00` (**272** outfits), `cs_mandy` (**9**; default index 1 `undies gstring, bra bikini`, outfit id `181b1544`, kits `662d9bf7` + `191c995c` + `9690a6d0` + accessories) and `player_story000_01` (**232**); only outfit kits (outside face/hair/body) are stored; generated parts maps `handoff/tint/ped-parts-cs_mandy.json` and `ped-parts-player_story000_01.json` added.
- [x] **Apply path (`tools/quick_look.py`, `POST /api/quick-look`):** base look (`own` for Lucia/Jason, confirmed `mandy` preset for Mandy) through `charlooks.apply` face/hair/body, then an outfit-only custom preset writes the outfit kits to the worn record with pointers/cache where known. Dry/full checks for Lucia outfit 0, Mandy bikini (cache true), Jason outfit 0; server context switches `who`/model/ped-parts (`player_story000_00` / `cs_mandy` / `player_story000_01`), render queue coalesces quick clicks, animation disabled outside Lucia.
- [x] **Workbench UI (left rail Quick Look):** character tabs, native range slider + prev/next + live label/count, one-click apply, queued clicks; mount parts hair fallback fixed (prefer barber map, ped-parts hair drawables for Mandy) and story-default hair cache keyed by non-default model. Playwright `tools/workbench_look_test.py 8771` all checks PASS (Mandy defaults to bikini, slider changes and returns, Jason model/232/slider, Lucia back to 272/rest, no console errors, save restored); screenshot `handoff/ui/workbench-quicklook.png`; mod-tool checks 88 PASS.
- Gate/actual: screenshot shows Mandy in grey/pink bra bikini with g-string and pink flip-flops on `cs_mandy`; `workbench_quicklook` test PASS; falsifier (skin/tanktop or default outfit 0 on Mandy) not seen.

### Owner correction (2026-12-16 late) — accordion not range slider, fast; animation everywhere; Default naming

- **Replaced the literal range slider** with clickable single-open character accordions: Lucia 272 / Mandy 9 / Jason 232 rows, active ✓, inline filter for >12 rows, collapse/reopen active header; Mandy still defaults to bikini outfit 1.
- **Fast interaction:** synchronous optimistic selection updates Quick Look/stage immediately (`0.58 s` measured incl. Playwright click), one in-flight request with rapid clicks coalesced to latest (`qlQueued`, 2 requests for a 3-click burst), debounced/guarded state refresh never blocks clicks; server render queue coalesces bursts. Range-slider CSS/JS removed.
- **Animation fixed for every look:** Mandy uses the female clips, Jason uses `tools/anim_clips_jason.json` (`mega_male_character@jason@normal@standing@…` Idle/Walk/Run/Sprint + `special@dance@solo/idle` Dance); `save_view.py --anim-clips`, per-character `/tmp/workbench-anim/anim-<char>.glb` cache keyed on mode/character/preview_ts; workbench clip options switch with character. Playwright verified Mandy Idle (27.7 s first build, time 0.02→0.27 s, `ANIMATION · IDLE`) and Jason Idle (20.2 s first build, 0.02→0.36 s, `ANIMATION · IDLE`) with no console errors; `workbench_anim_test.py` default Lucia still passes.
- **Domain naming:** workbench look selector options are **`Default`** and **`Saved outfit`**; stage tags are `DEFAULT` / `OUTFIT · CHAR · n/N` / `SAVED OUTFIT`; removed "worn look" from UI labels/alt/tooltips/badge and current docs. The default is just `Default`; the saved outfit is one option among many.
- Checks: `tools/workbench_look_test.py` all 14 checks PASS; `tests/test_mod_tools.py` updated; `workbench_rt_test.py` and `workbench_anim_test.py` re-run PASS; screenshot refreshed.

## Now (2026-12-17) — Quick Look accordion (clickable, fast) + animation for every look

Owner correction: the 272/232-outfit range slider was too literal for humans. The character/look picker should be clickable/accordion sections with preview/selectable rows, and interactions must stay fast. Also animation was unavailable/broken on non-Lucia contexts.

Step: replace the range slider with single-open character accordions, searchable clickable outfit rows (Mandy shows her 9 with outfit 1 bikini selected), optimistic instant selection with coalesced queue/background refresh so rapid clicks stay responsive; enable animation playback for Mandy (female clips) and Jason (male `mega_male_character@jason@` clips) in the workbench and viewer.
Gate: Playwright `workbench_look_test.py` checks accordion expand/collapse, click-select Mandy Lucia/Jason rows, instant optimistic selection, rapid clicks coalescing, all characters' animation enabled/clip options, console clean, save restored; existing `workbench_rt_test.py` + `workbench_anim_test.py` pass; screenshots updated. Falsifier: range slider remains, outfit click blocks >2 s before selection feedback, or animation fails to load/play on Mandy/Jason.

## Now (2026-12-17) — hair quality + persistent loading status / first-visit hint

Owner feedback: hair still looked bad (flat sparse ribbons, red/bad scalp top, a stray triangle/spike above the crown); a small loading indication must stay bottom-right while the workbench is still processing, and the old orbit/zoom hint should appear only on the first couple visits across months.

- [x] **Hair geometry/material:** SixNG hair export now 0.6 mm half-width ribbons, density 0.5 (max 12,000/piece), 8 points, `--hair-no-guides`, slots `hair,brows,lashes,beard`, `--no-hair-under`; `hair_glb_to_obj` tapers each ribbon toward its tip and caches `*_fine_v3.obj`. `save_view` skips hair/brows/lashes/beard/body-hair placeholder drawables in `--parts` (the stray grey triangle above the head was a single-triangle placeholder from a hair-slot drawable), so no floating triangle and no pink/red baked scalp. RT hair shading now uses strand-tangent diffuse + two shifted anisotropic highlights and softened self-shadow; raster/animation hair gets `MeshPhysicalMaterial` sheen.
- [x] **Persistent loading pill + hint retirement:** bottom-right `.stage-corner` holds `#work-indicator` (visible across Quick Look apply, server render, GLB build, RT compile/BVH/upload/tracing, animation build; hides when idle) and `#stage-hint` (orbit/zoom hint shown only for the first two visits via `localStorage['rage-workbench-visits']`, gone on third). Verified with Playwright: indicator observed through Loading model → building → uploading textures and hidden after convergence; hint visible on visit 1, hidden when visits ≥ 2; `workbench_rt_test.py` added `persistent_loading_indicator` PASS.
- [x] Gate/checks: CLI render of story default and Mandy outfit 6 shows no red scalp/antenna/floating triangle and tapered full hair (234k tris story hair vs 118k before; preview ray ~0.7–1.0 s); web RT close-up clean; `tests/test_mod_tools.py` 100 checks PASS; `tools/workbench_look_test.py` 18 checks PASS (save restored; instant selection 0.14 s); `workbench_rt_test.py` 14 checks PASS; `workbench_anim_test.py` PASS; falsifier (still a floating triangle, red scalp, or loading indicator missing while busy/hint showing on visit 3) not seen.

### Owner correction (2026-12-17 late) — stale look-record kits merged into Quick Look outfits

Owner screenshot showed a Quick Look outfit rendered with old clothes/accessories layered in (grey bra under the top, old bottom straps, extra nails/body hair). Root cause: the save's look records (`3db5f65a`, `2750d0b2`, `a714bf1a`) held stale None-group kits (`49400ca6` brabalcony, `1058a252` body hair, `70dae552` toenails, `343c3d48`) that `charlooks` keeps because they belong to no face/hair/body group; `save_view` merges look records with the worn record, so they rendered on top of every outfit.

- [x] **`quick_look.clean_look_records()`** drops None-group kits from every look record after the base+outfit apply while keeping the base preset's own extra kits (`d7ecebfc`, `58ed26d1`, etc.); returns `cleaned` count in the JSON/log. Tested on a copy of the save: Mandy outfit 7 cleaned **12 stale kits** (4 × 3 records), active worn 48 kits / 12 drawables, scene dropped from 17→16 parts and material groups lost brabalcony/bodyhair/toenails; only the outfit's brabikini + shorts + sunglasses/watch/necklace/flipflops + base face/hair/body remain; preview render `/tmp/o7-clean.png`.
- [x] Gate: `tests/test_mod_tools.py` static checks for cleanup + base-extra preservation; actual save copy apply log `cleaned 12`; scene group list verifies no extra drawables; falsifier (extra brabalcony/bodyhair group still rendered) absent.

### Owner correction (2026-12-17) — animation playback must be the same character as the window

Owner: accessories/outfits now match, but animation play was not the same as the character window (bald/animated model differing from the static character, and stale/ghost state possible). Root causes: `hairMaterial()` replaced the static hair material without copying `name`, so `findStaticHair()` found no hair and the animation played bald; `build_animation()` captured context/preview_ts before waiting for an in-flight render and did not re-check after building, so a Quick Look change during a build could serve the old outfit; animation smoothing could also retain stale anim state.

- [x] **Hair material identity:** `viewer.js` `hairMaterial()` copies `m.name` (`hair`) onto the `MeshPhysicalMaterial`; `findStaticHair()` finds the static strand hair again and `attachStaticHair()` re-parents it to the animated `SKEL_Head`. `animationState()` exposes `hair`, `staticVisible`, `animVisible` for verification.
- [x] **Animation cache revalidation:** `build_animation()` waits out renders, snapshots context/mode/preview_ts, builds, then compares against the current key and rebuilds (up to 4 passes) if the outfit/context changed during the build.
- [x] Gate: controlled save-look 8771 compare (Mandy hoodie outfit 5) static vs animation screenshots `/tmp/dbg-static.png` / `/tmp/dbg-anim.png`: same blue hoodie + white shorts + hair, static hidden (`staticVisible:false`), anim visible, `hair:true`, single figure (no ghost/duplicate), console clean, animation time advancing. `tools/workbench_anim_test.py` adds `same_character_hair_attached` and passes all 10 checks; `tests/test_mod_tools.py` 100 checks PASS.

## Now (2026-12-17) — complexion + texture-V face fix; RT cloth fill; Shirley preset

Owner: the character's face still reads worn/tired, clothes still glitch in the RT viewport, and add a
**Shirley** preset beside Lucia/Mandy/Jason.

- [x] **Face:** Rust rasterizer read SixNG's bottom-left OBJ V as top-down (brows/eye-shadow sampled
      the neck; browless/tired look) → flip V in `apps/rage-view/src/render.rs` with unit test; apply
      the game's complexion tone (`ped_decorations.json` skin_tones for look tag `0d6de047`) to
      head/hand/feet albedos in linear space (and to animated GLB external skin PNGs, idempotent via
      marker; bump animation cache rev). Gate: Rust tests; preview face brows/eye-shadow + warm skin
      (`handoff/ui/workbench-face-ray.png`); static/animated skin tone matches. Falsifier: missing
      brows/eye shadow, pale/untinted head, or animation keeping default pale skin.
- [x] **Clothes glitch:** RT shorts looked see-through/skin-toned only with shadows+bounce; root
      cause = 0.085 ambient placeholder, so shadowed white denim was lit almost entirely by the
      one-bounce skin return. Replace with hemisphere fill ambient [0.26,0.28,0.32], ambient on
      primary/secondary hits and environment misses. Gate: `/tmp/wb-zoomin3.png` →
      `handoff/ui/workbench-clothes-rt.png` shows clean opaque white shorts; shadows off / bounces 0
      controls isolate the bounce; `workbench_rt_test.py` 14 checks PASS. Falsifier: skin-toned
      patches persist on shadowed shorts or RT unlit/flat/overexposed.
- [x] **Shirley preset:** `cs_shirley_baker` ped-look 10 outfits, default 0 `swimsuit plunge`
      (`84d56da4`), base generated look `shirley_baker`; parts map
      `handoff/tint/ped-parts-cs_shirley_baker.json`; regenerate `tools/look_outfits.json`; wire into
      workbench animation maps (female clips) and quick_look choices; Playwright accordion test
      checks 10 rows/default/apply; Shirley animation GLB built (24.96 MB, 23 meshes, 5 clips, 3
      skin textures toned). Falsifier: Shirley missing, wrong default, or animation/apply errors.

## Now (2026-12-17) — full character animation catalogue, searchable combobox, per-clip caching

Owner: pick the rest of the game animations and give the animation selector a real search, with
proper caching and debouncing.

- [x] **Catalogue (`tools/build_anim_clips.py`):** enumerate all clips of the 15
      `mega_(female|male)_character@(lucia|jason)@*` clip dictionaries from SixNG `clips`; drop
      zero-duration `idle_ref` duplicates; keep curated primary labels first (`Idle`, `Walk`, `Run`,
      `Sprint`, `Ready idle`/`Dance`, `Dance`, `Stamina low`; Jason `Dance`, `Ready walk`, `Walk stop`,
      `Stamina low`) and label the rest `<Group> · <clip>`, carrying `group` and `duration`. Gates:
      female 110 clips / male 176 unique clips; every clip spec starts with the right
      `mega_*_character@...`; labels unique. Falsifier: missing dictionary/clip, duplicate labels, or
      hand-maintained table drifting from SixNG.
- [x] **Per-clip server animation cache:** `save_view.py --anim-clip` exports one clip; workbench
      caches each `(mode, character, preview_ts, rev, clip)` GLB under `/tmp/workbench-anim/clips/`
      with `ANIM_REV = 3`; `/look-anim.glb?clip=<spec>&p=<preview_ts>&rev=<rev>` returns the cached
      clip, `X-Animation-Cache: hit|miss`, immutable caching; `/api/animations?character=&v=` serves
      the catalogue cached per character/version; textures send ETag/304. Gate: second request for
      the same clip leaves mtime/keys unchanged and returns `hit`; switching back to a loaded clip
      does not fetch the GLB again; catalogue fetch cached client-side. Falsifier: any clip change
      re-exports the old five-clip GLB, rebuilds on second request, or misses a clip.
- [x] **Searchable combobox + debouncing:** replace `<select id="anim-clip">` with an accessible
      combobox/search input + listbox (`#anim-list`): type to filter `<Group> · <clip>`/clip tokens,
      debounce 110 ms, cache normalized strings + last searches, render at most 120 matches with a
      "refine" footer, ArrowUp/Down/Enter/Escape, click select, click-outside/blur revert; keep
      existing play/pause/timeline/rest pose; switching clips while playing loads the selected clip
      and keeps playback, before Play only remembers selection; character switches preserve clip by
      spec/label and load the right catalogue immediately (optimistic/cached). Gate: Playwright
      search narrows to Dance, Arrow/Enter picks, debounce collapses a multi-keystroke burst to one
      render/search, repeated query cache hit, clip loads and time advances, cursor/labels correct,
      console clean. Falsifier: typing triggers a search per keystroke, stale menu closes
      selection, options overflow/block, or switching clips drops playback.

## Now (2026-12-17) — coherent Play / Pause / Rest pose animation state machine

Owner: play / pause / rest pose state machine isn't making much sense.

- [x] **Define explicit states:** Rest (static + ray trace, button `▶ Play`, Rest disabled, timeline
      disabled, status `rest pose`), Playing (`❚❚ Pause`, Rest enabled, timeline enabled, status
      `<loaded clip> · playing`, stage `ANIMATION · <loaded clip>`), Paused (`▶ Play`, Rest enabled,
      timeline enabled, status `<loaded clip> · paused`), Loading (`… Loading` disabled, Rest enabled
      as cancel, timeline disabled, status `Loading <target>…`, stage keeps previous loaded clip or
      rest stage). Display/stage names come from the **loaded** clip, never the merely selected clip
      while an old clip is still on screen.
- [x] **Transitions:** Play from rest/resume from pause/load from rest; pause freezes; selecting a
      clip while rest only remembers it; selecting while playing/paused enters Loading immediately
      (140 ms debounce coalescing) and returns to playing/paused target; Rest from playing, paused,
      debounced or in-flight load cancels tokens/timers/wants and returns to rest; stale in-flight
      loads never activate; load failure keeps prior state or rest and reports; scrub pauses.
- [x] **Cancel/stale safety:** cancel during loading invalidates the load token, clears queued
      wants/debounce, resets loaded metadata if the model may be halfway replaced; character/look
      reset does the same; Rest during Loading makes rest button/status/disabled states coherent.
- [x] Gate: Playwright `workbench_anim_test.py` expanded checks for initial rest state, Play→
      Playing→Pause→Paused→Play→Playing, label/stage stability during selection debounce, select
      while paused stays paused, Rest from paused/playing/loading cancels load (delayed fetch,
      no auto-play), Rest disabled at rest, timeline disabled outside active, no console errors;
      existing 23 animation checks + look/mod/rt checks still PASS. Falsifier: a pending load
      auto-plays after Rest, button/status label disagrees with the visible clip, Play becomes
      enabled while loading, or Rest stays enabled at rest.

## Now (2026-12-17) — hair from the game's own strand tables (reverse + rebuild)

Owner: work on the hair; this one needs a bit of reversing again.

Reverse findings: the game's hair look is `hair_asset_sets` (asset guid → strand colour set + strand
parameter set) and `hair_tables` (10 RBF0 databases in packs.rpf: 484 colour ramps, 483 colour sets,
233 parameter ramps, 204 parameter sets, material maps, context/styling presets). SixNG could not
read packs' table of contents on Linux, so every export fell back to fixed 0.6 mm half-width ribbons,
one flat swatch gradient and a fixed shader, ignoring the game's real per-strand width, colour
variants and roughness/fill. Owner's barber hair-colour kit maps to the exact game colour set
through SixNG `shops_v1.hair_dyes` (e.g. 18661102 Light Blonde → a8c2169b; 02851771 Copper Brown →
9c1ff814; 09002d44 Jet Black → 20b86e09); story dark b9691420 and story default use the outfit's
`strand_colours[864b03ae]` (Lucia 0e79beff, Jason 172bd05b, Mandy 24517bfb).

- [x] **Cache the strand tables (reproducible on this host):** run SixNG v0.50.3 under Wine once to
      read the packs TOC into `cache/sixng-work/index/hair_tables.json` + updated `shops_v1.json`
      (`hair_dyes`); verify local SixNG v0.49 reads them (`colour_source: strand tables`, exact
      `colour_set`, `_WIDTH`/`_VARIANT` on curves). Gate: `colour_source == strand tables` and
      colour set equals `hair_dyes[kit]`/outfit; falsifier: fallback `item presets` still used.
- [x] **Rebuild hair geometry from curves with real attributes:** `save_view` exports curves
      (`sixng outfit … --hair --hair-no-guides`), `hair_glb_to_obj` builds ribbons from positions +
      `_WIDTH` (real half-width = width/2, no extra compound taper), `_VARIANT` and computed
      tangents/normals; UV = `(slot*4 + variant + 0.5)/16` across, `v = root..tip`; cache v4 per
      style independent of colour; keep roots/strand counts/density; no floating placeholders.
      Gate: strand geometry uses the GLB's widths/variants (check triangle count, width near
      param thickness, UV column 0..15); falsifier: fixed 0.6 mm width or extra taper remains.
- [x] **Use the game's colour ramps + parameters in the renderer:** build a 16×64 RGBA sRGB palette
      raw from `hair_tables` for hair/brows/lashes/beard colour sets (barber dye kit → colour set;
      story/outfit fallback; fallback to legacy stops), pass per-part hair roughness/fill/fresnel
      from the parameter set into `Paint`/GLB material extras, and shade strands with the
      Kajiaya-Kay/Karis fibre lobes (Three.js MeshPhysicalMaterial + RT GLSL fibre model, using the
      parameter ramp values at each point or piece) instead of one flat gradient and constant
      highlights. Gate: palette equals table ramps (`COLOR_0`/ramp values within 1/255), hair
      material extras carry the param set's values, preview/RT hair visibly darker/differentiated by
      variant and less blown-out; existing hair-colour tests updated. Falsifier: gradient ignores
      colour set/variants, or all strands share one colour / constant roughness.
- [x] Gate: `tests/test_mod_tools.py` adds hair-table/palette/width checks; render current save
      (Mandy) + Lucia/Jason/Shirley head close-ups; verify save untouched; `workbench_rt_test.py`
      passes if shader changed (or add hair RT smoke); document in investigation/STATE/MODTOOL.
