# Rage Tools VI

A workbench for looking at — and editing — the contents of GTA VI: models, textures, tint palettes,
skeletons, animations. It reads the game's own archives and containers, draws them, and writes changes
back into the game's files.

Not a mod loader and not a game. The output is somebody's creation: a recoloured garment, a dressed
character, an animation to copy — and the tool's job is to show it honestly and save it verifiably.

## What works today

- **Archives.** RPF9 indexing, stream carving, and resource assembly, with every stream verified by
  re-inflation. Covers the whole corpus installed here (161 GB, 22 archives).
- **Models.** Drawable dictionaries → models → geometries → mesh blobs and meshlet triangles: positions,
  UVs, normals and skin streams, for world props and characters.
- **Materials and textures.** A drawable's shader group, its parameters and texture slots; the 64-bit
  keys those slots bind; the `RDS5` texture stores (`zlib` chunks, both console swizzles) and the block
  formats (BC1/3/4/5/6/7).
- **Clothing colour.** Ped garments don't store a colour: the albedo is a **tint mask**, and the colour
  comes from a palette row. Both are read, the palette rows can be walked live, and the bake matches the
  game's law.
- **Skeletons and skinning.** The humanoid skeleton (596 bones on the female body), a garment's own
  local bones, and the palette join — with the bones a skeleton doesn't name kept as rest-pose extras
  rather than given invented names.
- **Animations.** Clip dictionaries (names, durations, slices), and the channel walk behind them:
  static values, per-frame quantised fields, lookup tables and the class-10 delta curves.
- **Writing.** In-place stream and store writes that read themselves back, so a write either verifies
  or reports the exact byte that did not take.

- **Save dial (`tools/save_dial.py`, `tools/dial_run.py`).** `save_dial.py --item <hex|name>`
  (`--state auto`, `--from`, `--add-kit`, `--list tops|bottoms|shoes|...`) edits a row of the
  ActiveOutfitSlot record in the newest `SARC0015` autosave, re-encrypts it and rebuilds the 296-byte
  Save Game Header (`GTA-6-Save-decrypt` + `save-garage`). `dial_run.py` runs the whole loop in one
  command — dial, overlay, game to the bench route, F to go on foot, read `VICTORY_OUTFIT_DUMP`, print
  `PASS`/`FAIL` — and top, bottom, feet and glasses are dump-verified (`PASS: item … in dump`).
  The ped is built from that record's rows plus the PlayerAppearance look records: `tools/npc_look.py`
  (`charlooks.apply`, e.g. `--look mandy`) and `tools/hair.py` (`barber.apply`) both show in the dump
  once the dump has settled (it is written several times while loading). A save `PlayerPed` model value
  does not swap the model (an unknown value loads the other lead); use `CHANGE_PLAYER_PED` (ViceHook).
  See `docs/MODTOOL.md` for the rules and examples.

- **Mod tool (`tools/modtool.py`).** The front door over the save tools: `status` prints the worn outfit
  record with slot and name; `list <category>` the catalogue; `wear <item> [--from …] [--state auto]
  [--run]`; `add <kit> [--run]`; `own <item>`; `look <id>`. `--run` goes through `tools/dial_run.py`
  and ends with `PASS`/`FAIL` from the dump. Example: `modtool wear sweatshirtcrewneck --from hoodiepullover
  --run`.

## Look at something

```sh
# a garment from the archive, in its own textures and a palette row, in a window
apps/rage-view/target/release/rage-view handoff/meshes/hoodiezip_fr1_002_7d41d010.obj \
    --albedo hood-albedo.raw --normal hood-normal.raw \
    --tint-palette handoff/tint/palettes/ped_tint_vstation_generic.png \
    --tint-rows 69,69,69 --window
```

Drag to orbit, wheel to zoom. `1`-`3` pick a tint layer, `[` `]` step its row, `{` `}` step 16, `P`
walks the palette catalog (`--palette-dir`, default the folder beside `--tint-palette`), `R` clears the
tint. `F1` quiets the readout — render milliseconds and frames per second are measured from
the first frame, because a tool that won't say what it costs is lying to the person making the thing.

A character is several parts, each with its own paint. A scene file is one line per part:

```
model.obj<TAB>albedo.raw<TAB>normal.raw<TAB>palette.png<TAB>rows<TAB>stand-lift
```

The palette column takes a palette path or name, or a `#rrggbb` flat colour (a preset-only item's
`GarmentPreset` base colour, e.g. the hoodie's `#494b3e`).

```sh
apps/rage-view/target/release/rage-view --scene parts.tsv --window
```

`--catalog catalog.tsv` lists what a character can wear, grouped by slot; `tools/character_catalog.py`
builds that list from a wardrobe dump. With `--palette-dir` it also prints each tinted item's swatch
(`--palette-dir handoff/tint/palettes`: row 69 of `ped_tint_vstation_generic` is `#5e7b3a`, the olive
the mask bakes with).

## How it fits together

```
rage-rpf      archives: RPF9 index, stream carving, resource ranges
rage-formats  containers: drawables, textures, stores, materials, skeletons, skinning, animations
rage-scene    neutral meshes, and glTF for debugging
rage-cli      `rage`, the front door, and the pipelines the viewer calls
apps/rage-view the viewer: a rasterizer that writes PNGs and opens a window
```

Libraries first, command lines second, the viewer as a consumer. The viewer draws what the libraries
decoded; there is no second reading of the formats anywhere in the UI.

## Dials, palettes and the workbench

The product loop is **load → modify → save → in game**. `tools/save_dial.py` rewrites the
ActiveOutfitSlot record in the newest `SARC0015` save, with the row's state required to be one of the
item template's own states; `tools/dial_run.py` settles a `VICTORY_OUTFIT_DUMP` line and checks the id
in the running title; `tools/palette_patch.py` writes tint-palette rows in `textures.rpf@2263010` and
that loop is proven in the title too. `tools/workbench.py` serves the browser workbench over the same
save: slot rail, swatch cards, **interactive 3D preview** (Three.js/WebGL raster backup plus a WebGL2
ray-traced viewport over the same `/look.glb` textures with variable path-tracing hops (0–16),
ray-differential/ray-cone texture LOD, R2 QMC sampling, SVGF-style denoise, true game hair-colour
swatches, fine tapered strand hair (dense 0.6 mm ribbons, brows/lashes/beard, clean scalp, strand-tangent hair shading), render scale + FSR 1 EASU+RCAS or linear upscale; opens on a front 3/4 view of the **canonical default outfit**, with a
Look selector (`Default` / `Saved outfit`); **animation playback** on every Quick Look character (full character clip catalogue — 110 female
clips, 176 Jason clips — with a debounced searchable combobox, per-clip cached/compacted skinned
SixNG GLBs, Play/Pause, timeline scrub, Rest pose, strand hair attached to the animated head); drag orbit, Shift/right-drag pan, wheel zoom, double-click reset,
from `rage-view --web-glb`), **Quick Look character accordion**
(clickable filtered outfit lists — Lucia 272 canonical game outfits, Mandy 9 with her **bikini** as
the default on click, Jason 232, **Shirley 10** with her swimsuit plunge as the default, **Celine 6**
with her sun dress as the default; optimistic
selection + coalesced queue; `tools/quick_look.py` + `tools/look_outfits.json`), **skin complexion
tone**, **ambient fill** keeping cloth opaque in shadows, and `Shirley`/`Celine` playback on the shared
female clips; tint presets/custom colour,
persistent bottom-right loading status (plus a first-two-visits orbit hint), hair/barber slots, **35 body dials** (master Body weight + Weight/Muscle/Shape/Other sliders written into the look
records by `tools/body_dial.py` and baked into the preview with SixNG `--rig helpers`), and `Wear in
game`. Command reference and rules: [docs/MODTOOL.md](docs/MODTOOL.md).

`tools/check.sh --fast` runs the syntax, Rust, pixel, extraction and analysis checks; the full
`tools/check.sh` also builds the MkDocs site. The pose/skinning chain is fixed and measured against the
reference (hand edges median 1.000, p95 1.143 against 1.113): `inverse_bind × world_pose` with the
homogeneous `1` restored on the stored 4 × 3 inverse-bind matrices.

## Where it is going

- **Animation.** The channels decode, the pose composes and skins against the reference; the workbench
  plays the full character clip catalogue (110 female / 176 Jason clips, searchable debounced
  combobox, per-clip cached/compacted skinned GLBs) on the current look with hair following the
  head; native window playback is the next step.
- **Ray tracing** is in both viewers: native `trace.rs` and the workbench's WebGL2 path tracer with FSR 1 upscaling over the same GLB textures.
- **Editing.** Save dials and tint-palette writes are verified; texture re-encode (BCn) and geometry
  edits come after through the same verified write path.

## The archive work underneath

Before any of this, the repository was an extraction problem, and that part is still here and still
checked: 22 archives and 4,415,868 ranges indexed (161.3 GB), 188,298 entry boundaries across 14
archives, `core_bvh4`'s declared pack counts reproduced for 1,253 of 1,261 packs, 93,344 Opus + 1,818
XMA2 audio streams decoded with zero failures, and a name registry of 37,449 hash→name pairs where a
name counts only if `joaat(name)` is the stored hash.

`handoff/` holds **125 tables with an enforced manifest**: 115 generated by tools, 4 curated by hand, 5 legacy snapshots, and 0 unknown.

Details in [docs/COVERAGE.md](docs/COVERAGE.md) and [investigation.md](investigation.md); open work in
[plan.md](plan.md).

## Checks

```sh
tools/check.sh          # the full gate
tools/check.sh --fast   # skip the docs build
cargo test --offline    # the Rust crates
```

`rage` and the libraries are plain Rust with no network at build time. Tools run through **uv**
(`pyproject.toml`, `uv.lock`); anything needing the original archives reports `skipped` rather than
failing.

## Reference notes

- [docs/STATE.md](docs/STATE.md) — the live row-by-row state and next actions
- [docs/MODTOOL.md](docs/MODTOOL.md) — save dials, palette writes and the workbench
- [docs/reference/skinning.md](docs/reference/skinning.md) — the palette join, extra joints, rest checks, pose fix
- [docs/reference/ped-tinting.md](docs/reference/ped-tinting.md) — the tint mask law and the palettes
- [docs/reference/community-2026-12.md](docs/reference/community-2026-12.md) — what the community's tools
  established, and where our numbers agree or part company
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — how the crates relate
- [docs/explained.md](docs/explained.md) — the archive work from first principles

## Credits

The people whose research this builds on are named in [CREDITS.md](CREDITS.md). Licences are not a
constraint on this work; the credit is the point.
