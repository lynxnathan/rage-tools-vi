# Mod tool — what works and how to use it

The save dial edits a character's worn outfit in a VIctory save (`SARC0015~…/v<N>/0`) and verifies it
in the running title with `VICTORY_OUTFIT_DUMP` (MetaPed definitions of the local player, item id at
`mem[0xd0]`).

## Commands

```sh
python3 tools/modtool.py status [--who lucia|jason]     # worn record: item, state, slot, name
python3 tools/modtool.py list glasses                    # catalogue items (tops, bottoms, shoes, hats,
                                                         # glasses, jewellery, piercings, bags, ...)
python3 tools/modtool.py wear 0x6d55c601 --from 0x996c190f --state 0x47dd78c2 --run
python3 tools/modtool.py add 0x0e8a9c30 --run            # append a kit row (glasses, slider kit)
python3 tools/save_dial.py --remove-kit 0x2aa94b1d         # remove a worn kit row (slider swap)
python3 tools/modtool.py own 0x008ef27d                  # wardrobe item (kept by the game's next save)
python3 tools/modtool.py hair --style 04978c49 --colour 09002d44   # hairstyle / colour (dump-verified)
python3 tools/hair.py --brows "Angled brows" --lashes "Cat-eye lashes"   # also --beard/--beard-colour (Jason)
python3 tools/body_dial.py --show                       # current body slider kits from the look records
python3 tools/body_dial.py --weight 1.0                 # overall Body weight dial (all 12 Weight regions)
python3 tools/body_dial.py --set "Weight: back=0.5" --dry
python3 tools/body_dial.py --reset                      # remove every body-shape slider kit
python3 tools/modtool.py look mandy                      # save-garage character look (see limits below)
python3 tools/quick_look.py --character mandy             # canonical game outfit (default Mandy = her bikini, outfit 1)
python3 tools/quick_look.py --character lucia --outfit 10 # any of Lucia's 272 / Mandy's 9 / Jason's 232 / Shirley's 10 / Celine's 6 outfits
python3 tools/quick_look.py --character shirley          # cs_shirley_baker, default swimsuit plunge (outfit 0)
python3 tools/quick_look.py --character celine           # cs_hotel_widow, default sun dress (outfit 0)
python3 tools/build_look_outfits.py                      # rebuild tools/look_outfits.json from SixNG ped-look
python3 tools/look_view.py --model cs_mandy --parts /tmp/mandy-parts/cs_mandy/parts.json  # preview the current outfit in apps/rage-view
python3 tools/save_view.py --out /tmp/save-look.png [--window]   # the save's outfit + look records, textured, composed
```

`wear` / `add` alone edit the newest save; with `--run` they call `tools/dial_run.py`, which mounts the
overlay, starts `run.sh play VICTORY_BENCH=rt … BENCH_NO_RESTART=1`, waits for
`bench route: downtown: start`, presses `f` (on foot), reads the dump and prints
`PASS: item 0x… in dump` or `FAIL` (naming the `0x78eb0121` fallback when present), then stops the
game and unmounts.

## Palette write (`tools/palette_patch.py`)

```sh
python3 tools/palette_patch.py --palette ped_tint_vstation_generic --row 8 --copy-row 76 \
    --out /tmp/textures.rpf [--zero-rows 248-254]
python3 tools/palette_patch.py --palette ped_tint_generic_clean --row 146 --rgb 00ff00 --out ...
```
Copies `textures.rpf` to `--out`, decodes the three graphics streams of `textures.rpf@2263010`, un-swizzles
the 64x256 RGBA8 palette (`SW_4KB_S`), patches the row, re-swizzles, recompresses each stream with
libdeflate and fits the stored room (fails and names the overrun; `--zero-rows` reclaims bytes), then
verifies by re-reading. Only items whose `preset` is empty take their colour from palette rows (see
`handoff/tint/ped-parts-*.json`); preset garments (jeans, henley) keep the preset colour.

## Interactive workbench

`python3 tools/modtool_ui.py` opens the terminal workbench: ↑↓ pick a slot (top, outer, bottom, feet, bag,
bracelet, watch, necklace, glasses, hat), ←→ step the slot's catalogue items with their drawable and
palette swatch, ⏎ writes the choice to the newest save (`save_dial.py`), `p` renders the current outfit to
`/tmp/modtool-ui-preview.png` (`save_view.py`), `v` opens the viewer window on it, `c` cycles the
selected item's tint colour (`palette_patch.py --rows` on its three rows, writes
`/tmp/gtav-upper/textures.rpf` when the overlay is present and a preview palette into
`/tmp/modtool-palettes/`), `q` quits. `--dump`
prints the slots and counts without a terminal.

## Saved outfit preview (`tools/save_view.py`)

`save_view.py --out pic.png [--window]` renders the save's outfit + look records in `apps/rage-view`:
SixNG `outfit --parts ... --obj --tex png` exports the parts; materials whose `map_Kd` is a
`*_g_tint_<palette>_<row>.png` mask are passed to the viewer as mask + palette name + rows (from the
worn item's `tint` in `ped-parts`), so the viewer bakes them and the window's `1`-`3`, `[` `]`, `P`/`p`
stepping recolours those garments live; fabric/preset materials pass their baked texture. `s` writes the
palette/rows back into the scene TSV.

## Web workbench (`tools/workbench.py`)

`python3 tools/workbench.py --port 8770` serves the illustrated workbench at
`http://127.0.0.1:8770/`: slot rail (**33 slots**: core clothes + six accessory slots + 18 accessory groups — `piercing`, `mask`, `wraps`, `gloves`, `socks`, `belt`, `rings`, `neckwear`, `headphones`, `armor`, `fingernails`, `toenails`, `anklets`, `camera helmet`, `sports light`, `name tag`, `bodice`, `gilets` — plus `body`, which opens the **35 body dials** — a master **Body weight** slider (all 12 Weight regions) and grouped Weight/Muscle/Shape/Other sliders with Reset; the legacy 438-option catalogue stays in state data) and searchable item cards with colour swatches, the live outfit
preview stage (`save_view.py`, re-rendered after edits), inspector with tint palette presets and
custom colour, `Wear in game` / `Remove` / `Own` (`save_dial.py`, including empty-slot `--add-kit` and `--remove-kit`; `own_item.py` for wardrobe), and the worn-kit list, hair/hair-colour/brows/lashes slots from the barber offer (`hair.py`), preview
auto-fit/zoom/Export PNG. `POST /api/apply` `{slot,item}`, `POST /api/colour` `{item,rgb}`,
`POST /api/render`, `POST /api/colour-reset` (removes overlay + preview palettes, re-renders), `POST /api/verify` (runs the title via `run_dump.py` and reports `In game: count=… · N kits · active P/A` (missing active kit ids named)); `GET /api/state`, `/api/status`, `/preview.png`.

**Quick Look accordion (character + outfit list).** The top of the left rail replaces combination
browsing with clickable accordion sections — **Lucia (272 outfits)**, **Mandy (9)**, **Jason (232)**,
**Shirley (10)** and **Celine (6)** — backed by SixNG `ped-look` (`tools/look_outfits.json`, built by
`tools/build_look_outfits.py`; parts maps for `player_story000_00`, `cs_mandy`,
`player_story000_01`, `cs_shirley_baker` and `cs_hotel_widow` under `handoff/tint/`). Clicking a
character header opens its outfit list and selects that character's remembered/default outfit;
Mandy defaults to outfit 1 **`undies gstring, bra bikini`** (`181b1544`, kits `662d9bf7` bra bikini +
`191c995c` g-string + `9690a6d0` flip-flops/necklace/nails), so one click on **Mandy** lands on her
bikini. Each outfit is a clickable row (number + label, active ✓); lists over 12 rows get an inline
`Filter N outfits…` box so 272/232 entries stay scannable, and clicking the active character header
collapses/reopens it. Selecting a row updates the Quick Look UI and stage immediately (optimistic,
measured 0.58 s incl. Playwright round-trip) and queues `POST /api/quick-look {character,outfit}` →
`tools/quick_look.py`: save-garage `charlooks.apply` writes the character base (`own` look for
Lucia/Jason, confirmed `mandy` look for Mandy, generated `shirley_baker` look for Shirley, game
`hotel_widow` look for Celine) to the
look records, then an outfit-only custom preset
writes the outfit's kits to the worn record (pointers/cache where known). After the apply,
`clean_look_records()` purges stale kits from every look record that have no face/hair/body group
(old clothes, body hair, accessory leftovers — the reason outfits used to render over a grey bra,
old bottom straps or extra nails) while keeping the base preset's own body/skin extras. The browser
queue sends at most one request in flight and coalesces rapid clicks to the latest selection
(`qlQueued`); state
refreshes debounce (280 ms) and are guard-checked against the selection sequence, so clicks never
block on the ~2.6 s `/api/state` or on rendering; `render:false` is accepted for tests. The workbench
context switches `who` (`lucia`/`jason`), render model (`player_story000_00` / `cs_mandy` /
`player_story000_01` / `cs_shirley_baker` / `cs_hotel_widow`) and ped-parts catalogue with the
character. Shirley's default swimsuit plunge (`84d56da4`) includes the playable ped's hat, jewellery
and swimsuit; Celine's default `dress sun, undies swimming` (`c2aa81fd`) is the turquoise sun dress
with sandals, rings and necklace from `cs_hotel_widow` (the Y hotel widow). Animation playback works on every
character (`tools/workbench_anim_test.py`, plus Mandy 27.7 s first build / Jason 20.2 s first build
verified with time advancing, `Mandy`, `Shirley` and `Celine` use the female clips, `Jason` uses
`mega_male_character@jason@` clips in `tools/anim_clips_jason.json`), cached per character under
`/tmp/workbench-anim/`; the generated Shirley GLB is 24.96 MB with 23 meshes, 47 images and 5 clips.
`tools/workbench_look_test.py [port]` checks the accordion (no range slider), clickable rows,
Mandy's bikini default, filter on Lucia's 272, instant optimistic selection, coalesced rapid clicks,
Jason model/male clips, Shirley model/10-outfit list/swimsuit default/female clips, Celine model/6-outfit list/sun-dress default/female clips, console
cleanliness and restores the save. Screenshot:
`handoff/ui/workbench-quicklook.png`.

**Persistent loading status + first-visit hint.** A compact status pill sits bottom-right over the
stage's orbit/zoom hint (`#work-indicator` inside `.stage-corner`) and stays visible the whole time
the workbench is still working: applying a Quick Look outfit (`Applying outfit…`), server rendering
(`Processing · rendering outfit…`), loading/building the GLB (`Loading · model & materials…` /
`Loading · building model…`), compiling the path tracer / building the BVH / uploading textures / ray
tracing (`Ray tracing · n/16`), or loading animation (`Loading · animation…`); it disappears when all
work is done. The orbit/zoom hint itself (`drag orbit · shift / right-drag pan · wheel zoom ·
double-click reset`) is onboarding only: `localStorage['rage-workbench-visits']` counts opens and the
hint is hidden from the third visit onwards, while the loading pill always appears whenever work is
in progress.

Preview image for the current save is `handoff/ui/workbench.png` (copied into the docs
site as `docs/assets/ui/workbench.png`).

![Workbench](assets/ui/workbench.png)

![Quick Look accordion — Mandy bikini](assets/ui/workbench-quicklook.png)

![Tint inspector](assets/ui/workbench-tint.png)

![Hair slots](assets/ui/workbench-hair.png)

![Accessory slots](assets/ui/workbench-accessory-gloves.png)

Apply paths verified against a backup of the current save (restored afterwards): `top 996c190f`,
`hair 04978c49` (`hair.py --style`), `hat 78b79ccd` (`--add-kit` empty slot) all wrote `v1625/0` +
`v1625/1` and re-rendered the preview; `POST /api/colour` patched rows into the overlay copy and
re-rendered. Hair styles are strand grooms (`sixng outfit --hair`), so the preview's bald head is the
viewer's groom gap rather than a missing kit.

## Body dials (`tools/body_dial.py`)

Body-shape slider kits are the game's 35 body controls (`cache/save-tools/save-garage/engine/bodysliders.json`:
12 `Weight: <region>`, 14 `Muscle` incl. biceps/triceps, 5 Shape + `Thigh: upper width`, 3 Other). They live in
the character's **look records** (for Lucia `3db5f65a`, `2750d0b2`, `a714bf1a` — every record holding a head),
not the worn-outfit record: `charlooks.apply` removes the chosen layer's old kit and inserts the new kit after
the last body-shape kit, ahead of barber hair/beard kits. `body_dial.py` decrypts JSAV, applies the pick, re-encrypts
and rebuilds the Save Game Header, then re-decrypts to verify the shape.

- `--weight 1.0` sets all 12 `Weight:` layers to their nearest kit; `--set "Weight: back=0.5"` moves one control;
  `--reset` removes all slider kits; `--show` prints current kits; `--list` prints the 35 controls/amounts; `--dry`
  plans without writing; `--json` returns the result for the workbench.
- Preview: `save_view.py` reads body-slider kits from the look records and passes SixNG `--body-shape` **plus
  `--rig helpers`** (native OBJ stays in bind pose). `obliques` maps to SixNG's `muffin` region name.
- Workbench: the `body` slot renders 35 range dials with a prominent master **Body weight** (thin −1 to heavy +1)
  and Reset; moving a dial writes the kit(s) and re-renders the live preview (`POST /api/body`: `weight`, `set`,
  `reset`). Browser check: `tools/workbench_body_test.py` (`default → +1`, 12 sliders set, toast names the three
  look records, preview re-rendered, save restored). Screenshot:
  `handoff/ui/workbench-body-dial-after.png` (copied to `docs/assets/ui/`).

![Body dials](assets/ui/workbench-body-dial-after.png)

## Accessory audit (`tools/accessory_audit.py`)

```sh
python3 tools/accessory_audit.py --no-export --base-dir /tmp/audit-base-bare --workers 4
```

Enumerates the 115 non-core accessory items over the ped-parts 44 raw slots (81 drawables), maps them
to the 18 new workbench groups, exports each drawable alone with SixNG `outfit --parts <drawable> --obj
--tex png` (cached in `cache/accessory-audit/meshes`), composites on a bare base look
(`save_view.py --exclude-slots <all accessory + top/outer/bottom/feet> --no-hair --work-dir
/tmp/audit-base-bare`) and renders 1100×1100 previews in `apps/rage-view`. Artifacts:
`handoff/accessory-audit.tsv`, `handoff/accessory-audit/full/<group>__<item>.jpg` (115 full-res),
26 per-group contact sheets + `overview.jpg`. Result: 113 offered PASS (99 on-body, 14 small pieces
— toenails, piercings, bracelets, inner headphones, pendant, name tag — with isolated previews) and
2 NOT_OFFERED (`legacyheadcs`, `legacypedcs`: legacy cutscene pieces). `save_dial.auto_state(who,
item)` picks the first wearstates state or falls back to `base 44e21c90` for items no outfit uses
yet; `tests/test_mod_tools.py` checks every accessory item resolves and has a state. Current save
apply of `245e8b26` (gloves) through the workbench was verified in Playwright and restored.

## Interactive 3D preview

The workbench stage is a live Three.js WebGL viewport (`tools/viewer.js`, Three.js r170 vendored under
`tools/vendor/three/`; MIT, credited in `CREDITS.md`). `save_view.py --web-glb /tmp/workbench-look.glb`
makes `rage-view` write a self-contained GLB from the same scene and palette-baked textures it draws
(the viewer's `--web-glb`). The server serves `/look.glb`, `/viewer.js` and `/vendor/three/...`; when a
render finishes the browser reloads the GLB while keeping the user's orbit. The handoff reports the
workbench URL and commit for the owner to open in their own browser; verification runs headless.

Controls (Blender-style):

- **drag** (left) or **middle-drag**: orbit; drag right orbits right, drag down raises the camera
- **Shift+drag** or **right-drag**: pan in the view plane (Ctrl+drag / Ctrl+middle-drag dollies)
- **wheel** (or the top −/+ buttons): zoom; the top percentage is relative to the fitted view
- **double-click** on the viewport: frame/reset the camera to the default view
- touch: one-finger orbit, two-finger pan + pinch zoom
- **Export PNG** downloads the canvas at the current view; the server-rendered `/preview.png` remains
  the fallback image while the GLB loads or if WebGL is unavailable.

`tools/workbench_3d_test.py [port]` is the Playwright check: it loads the GLB, orbits, zooms, pans
with Shift and right-drag, double-clicks to reset, checks the camera state and reports console errors.

### Ray-traced viewport and FSR 1 upscale

The same `/look.glb` can be rendered by a WebGL2 GPU path tracer (`tools/rtviewer.js`) instead of the
Three.js raster pass; **Ray traced** is the workbench default. JavaScript parses the GLB, builds a
CPU BVH (skyline median split, leaf size 4) packed into RGBA32F textures, uploads the embedded albedo
and normal PNG images to a 2048² RGBA8 texture array when the source exceeds 1024 (else 1024²),
with mips, and draws fullscreen triangles. The fragment shader traces primary rays, shadow rays and
cosine-weighted bounces (0–16 hops, 1 or 2×2 samples, shadows on/off) with tangent-space normal
maps, hair strand sheen, Lambert + Blinn lighting and ACES/gamma. The bounce count is a numeric
field **0–16** (0 = primary rays + direct light, 1+ = path tracing with more hops; clamps in the
server, viewer and RT). Sun direction/colour, ambient and background are uniforms
(`uSunDir`, `uSunColor`, `uAmbient`, `uBackground`) fed from the `sceneLight` block — the seam for the
next scene/ambiance work.

GLB UVs are converted to glTF's V convention by `webglb` (`v' = 1 - v`) so RT, the Three.js raster
fallback and the Rust preview all sample textures upright; the RT shader flips V back only for the
top-down hair swatch gradient. The earlier flipped sampling showed as dark contour lines on the
face, a brown neck band, missing eyebrows and chest/denim atlas patches.

The Rust rasterizer (`apps/rage-view/src/render.rs`) was still reading SixNG's bottom-left UVs as
top-down rows, so its head render sampled Mandy's brows/eye-shadow from the neck and looked worn and
browless; `Image::sample` now flips the V row (unit test `sample_reads_obj_bottom_left_uvs_from_top_down_rows`).
Skin textures from SixNG carry the raw ped diffuse without the game's complexion tone: `save_view.py`
reads the skin-tone tag (`ped-variations` `0d6de047` → `ped_decorations.json` `skin_tones`) for the
active look's complexion kit (`14e0819e` Mandy/Shirley → `c9575610`, `55a08b23` Jason/Bailey,
`10db4714`/`6e06857a` Lucia, Vicki/Valentina) and multiplies head/hand/feet albedos in linear space by
`COMPLEXION_TONES × 1.35` (Mandy/Shirley factor `1.062, 0.673, 0.458`); eyes/teeth are excluded. The
same LUT is applied to the external PNGs of skin materials in animated GLBs
(`tone_anim_skin_textures`, idempotent via a `.skin_tone.json` marker) and `ANIM_REV = 4` invalidates
the old cache. Face close-up: `handoff/ui/workbench-face-ray.png` (brows/eye shadow restored, warm skin).

Ambient fill is now a hemisphere-style fill (`sceneLight.ambient = [0.26, 0.28, 0.32]`, applied on
primary and secondary hits; secondary environment misses use `uAmbient * 1.15`) rather than the old
0.085 placeholder. That stops white denim shadowed by the body from being lit almost solely by the
one-bounce skin return (which read as transparent/skin-toned shorts in the RT viewport); compare
`handoff/ui/workbench-clothes-rt.png` — the white shorts stay opaque and neutral, with only soft
shadow. The full sky/ground environment is still the next ambiance step.

Ray-traced **sampling** follows the established literature (credited in `CREDITS.md`): texture
sampling uses analytic primary-ray UV differentials (**Igehy 1999**) and a propagated ray-cone
footprint for secondary hits (**Akenine-Möller et al., Ray Tracing Gems 2019 / JCGT 2021**) with
`textureGrad` anisotropic mip filtering on both albedo and normal maps; subpixel and hemisphere
samples use the **R2 low-discrepancy sequence** with per-pixel Cranley-Patterson rotation
(**Roberts 2018; Heitz et al. 2019**); 16 temporal samples are accumulated as linear radiance and
radiance² moments, then reconstructed with **SVGF-style** albedo demodulation, luminance variance
and three edge-stopping à-trous passes (normal/depth/variance weights; **Schied et al. 2017**).
Secondary rays spawn along the triangle face normal (**NVIDIA 2023** self-intersection avoidance),
and the G-buffer/accumulation reset when a new GLB loads. RT needs WebGL2 float render targets and
blending (`EXT_color_buffer_float` + `EXT_float_blend`); without them the viewport falls back to
the raster renderer. It renders at an internal **render scale** and upscales to the canvas with
**FSR 1 EASU + RCAS** (`tools/vendor/fsr/`, adapted to GLSL ES 3.00 from lebenwielarry/easu-rcas-shader,
MIT / AMD FidelityFX FSR 1.0, MIT; credited in `CREDITS.md`) or a plain bilinear filter.

Hair now comes from the game's own strand data (reverse-engineered via SixNG under Wine for the
packs table of contents; Linux SixNG cannot read packs.rpf's TOC, so without the cached tables every
export fell back to fixed ribbons and one flat gradient). `cache/sixng-work/index/hair_tables.json`
(10 `rage__crsmHair*` RBF0 databases: **484 colour ramps / 483 colour sets / 233 parameter ramps /
204 parameter sets**) and `shops_v1.json.hair_dyes` (113 barber hair-colour items → colour-set hash)
resolve each slot's real colour set and parameter set; the story/canonical defaults come from
`ped-look` `strand_colours` (Mandy `24517bfb`, Lucia story dark, Jason, Shirley `6150f526`). A
barber dye kit overrides hair/beard by `hair_dyes` (e.g. `09002d44` Jet Black → `20b86e09`). The
16×64 palette raw is built from the four game colour ramps of the colour set (root dark → tip light,
4 variants; fallback to the legacy `hair_colours.json` swatches). `save_view.hair_glb_to_obj` builds
the ribbon geometry from SixNG's curve hair GLB (`--hair --hair-no-guides --hair-density 1.0
--hair-max 0 --hair-points 8 --hair-slots hair,brows,lashes,beard --no-hair-under`): strand points,
per-point `_WIDTH` through the density-aware SixNG formula (`min(max(w/2,0.55mm), len_floor) *
density_boost * taper`), `_VARIANT` → palette column `(slot*4 + variant + 0.5)/16`, root-UV normal
for head-side lighting. Because the source ribbon is ~0.25 mm and subpixel at the 67% web render
scale (no game TAA), the drawn ribbon is widened by `HAIR_RIBBON_SCALE = 4.0` for the viewer (a
stand-in like SixNG's `--ribbons`; strand count and colours are real). SixNG's baked `hair-under`
scalp/brow layer stays skipped (`--no-hair-under`) because its dark scalp overlay produced speckles
between the blonde strands; hair/brows/lashes/beard placeholder triangles in `--parts` are dropped
from the solid outfit.

The ray tracer now shades hair with the game's own hair-lighting program ported from SixNG's viewer
transcription: four fresh float lookup tables decoded from `data/ttdb/graphics/ttdb_graphics.ttpf`
(`tools/build_hair_luts.py` → `tools/vendor/hair/hair_tables.bin`, ~1.3 MB RGBA16F, M 32³, N
32×64×32, A 256×2, P 256×32×8; artifact-of-the-game-derived, generated locally) sampled at mip 0
with clamp/linear filtering, plus `hairAmbientFactor`, the Karis/SixNG `hair_light` fallback when
the tables are missing, and per-accumulation-frame tube-normal jitter (`ign`). `tools/hair_params.py`
resolves the parameter set's `Roughness`/`Translucency`/`BinormalRoughness` curves at mid-strand
into `g0/e/y` (`Long_HighGloss_000`: g0 0.328, e 1.0, y 0.86); `/api/state.hair_shader` carries them
to `viewer.setHairParams()` → `rtviewer.setHairParams()`. The raster/animation material gets a
`MeshPhysicalMaterial` sheen, with its hair swatch map left **un-mipmapped** (`LinearFilter`,
clamp) so the 16 variant columns do not blend into dark speckles; the RT hair swatch also samples
mip 0 for the same reason. Caches are `*_look0_fine_v8.obj` / `*_fine_v8.obj` (+ `.json` slot
meta), independent of colour. Credits: SixNG's groom growth, RBF0 strand tables and viewer hair
shader transcription (holdmysocks / SixNG), Karis 2016 hair fit, Kajiya & Kay 1989, Marschner et al.
2003. ![Workbench hair from the game's strand tables and LUT shading](assets/ui/workbench-hair-luts.png)

The workbench and native viewer open on a **front 3/4 view** (theta π/2 − 0.6 in the web
viewer, yaw −0.6 in `rage-view`), and the scene's 7th column labels the hair material so the web
loader can mark it for that shading.

Renderer panel controls: **Look** (`Default` / `Saved outfit`), **Renderer** (`Ray
traced` / `Raster`), **Bounces** (numeric 0–16 hops), **Samples** (1, 2×2), **Shadows**, **Render scale** (50%, 67%
default, 75%, 100%) and **Upscaler** (FSR 1 EASU+RCAS default / linear); the summary chip reads e.g.
`ray · b1 · sh · g1 · 67% FSR`. **Default** is the clean canonical outfit (SixNG outfit 0 for the
active character; save kit edits, body sliders and barber edits are ignored) — the stage tag reads
`DEFAULT`. Selecting **Saved outfit** or making any edit (Wear/Remove/colour/body dial/Quick Look row)
switches the preview to the saved outfit and re-renders; when a Quick Look outfit is active the
stage tag shows `OUTFIT · <CHARACTER> · n/N`. Settings
go through `POST /api/settings` and `GET /api/state`; `viewer.setMode()` toggles the raster canvas and
`viewer.setRaySettings()` applies scale/bounces/samples/shadows/upscaler without a server render.
`Export PNG` runs the active mode at the current orbit. The server-rendered `/preview.png` remains the
fallback while the GLB/tracer loads. Orbit, pan, zoom and double-click reset work in ray mode; the
camera is re-read for each traced frame.

`tools/workbench_rt_test.py [port]` is the Playwright check (headless Chromium SwiftShader on this
machine): it waits for RT readiness and temporal convergence (`rtSamples == rtMaxSamples == 16`),
verifies the renderer panel options and that the look selector defaults to `Default`, exports a 552²
PNG, toggles raster/ray, orbits and confirms the traced image changes, switches scale/upscaler and
confirms linear and FSR outputs differ, and reports console errors. Checked separately in headed
Chromium on the RX 9070 XT (ANGLE AMD GPU) and headed Firefox 162: all reached 16/16 accumulation
with no console errors. Measured 2026-12-16 SwiftShader: GLB ready ~5 s, RT ready ~7 s, convergence
~2 s, default 552² export ~185 ms at 67% FSR. Screenshot: `handoff/ui/workbench-rt.png` (original
story default, front 3/4, clean accumulated frame) and the 383%-zoom close-up
`handoff/ui/workbench-rt-closeup.png` (face/chest close-up after the texture-V fix, ray-differential
texture LOD, R2 sampling and SVGF-style à-trous reconstruction; raster-matching brows/skin/denim).

![Ray-traced preview](assets/ui/workbench-rt.png)

### Loading stages UI and control visibility

Opening (or re-rendering) the workbench viewport runs **three real loading stages**, sometimes
overlapping:

1. **Preview image** — the server's `/preview.png` (1100² render) appears first in the frame.
2. **Model & materials** — `/look.glb` downloads (73.8 MB for the original story look), then
   Three.js parses it into the raster scene/canvas.
3. **Ray tracer** — starts as soon as the GLB buffer arrives, concurrently with stage 2: compile
   RT shaders, read the GLB and build the CPU BVH (118,693 triangles / 65,535 nodes for the story
   look), upload 25 textures at 2048², then path trace 16 samples. When ready the RT canvas replaces
   the raster canvas.

A bottom-centre loading card (`#load-steps`) makes that sequence explicit: three rows with
state icons/badges (active, ready, raster/fallback, error), a header count (`2/3`) and a progress
bar. Its text follows the actual events emitted by `viewer.js` and `rtviewer.js` (`glb:start`,
`glb:downloaded`, `model:ready`, `rt:compile`, `rt:parse`, `rt:bvh`, `rt:upload n/25`,
`rt:ready`, `rt:samples n/16`): e.g. `Downloaded 73.8 MB · building meshes` → `Raster view ready`
for the model, and `BVH · 118,693 tris · 65,535 nodes` → `Uploading textures 6/25 · 2048²` →
`Tracing 3/16 samples` → `Converged · 16/16 samples` for the ray tracer. When all rows are
ready the card shows `Viewport ready` and fades out after ~550 ms; the overlay is pointer-transparent
so orbiting stays live. Raster mode marks the ray row `Raster view selected`; a missing/failed RT
shows `Raster fallback active`. `window.__loadTrace` keeps the event/detail log for tests
(`workbench_rt_test.py` checks the three stages and the UI clears).

Body-dial sliders and buttons are high-contrast controls: custom 6 px range tracks and 15 px
pink/white thumbs for WebKit and Gecko, hover/focus rings, bright value pills (changed values turn
mint), full-width tinted **Reset dials**, brighter inspector buttons with focus outlines, and
higher-contrast select/number fields. Loading screenshot: `handoff/ui/workbench-loading.png`.

![Loading stages](assets/ui/workbench-loading.png)

### Animation playback

The workbench plays the character's animation clips on the current look. The catalogue is built
by `tools/build_anim_clips.py` from SixNG `clips` over every `mega_female_character@lucia@*`
(female: Lucia/Mandy/Shirley) and `mega_male_character@jason@*` dictionary: **110** female and
**176** Jason clips, zero-duration `*_ref` placeholders and duplicate names dropped. Curated
primaries come first (`Idle`, `Walk`, `Run`, `Sprint`, `Ready idle`, `Dance`, `Stamina low`; Jason
also `Ready walk`), every remaining variant/transition is searchable as `<Group> · <clip>` with
its duration (`Dance · cheering idle a`, `Walk stop · stop fwd lf 0`, `Stamina low · turn r2`, …).
The catalogues live in `tools/anim_clips.json` and `tools/anim_clips_jason.json`.

Server-side, the workbench lazily exports **one clip per request** with SixNG from the same look
parts as the static preview — `--look 0` for the default look, or `--parts` + per-drawable
`--tint` specs + `--body-shape`/`--rig helpers` for the saved outfit; `save_view.py --anim-clip
<spec>` builds a one-clip GLB. `compact_glb()` drops the unused facial/morph shape-key targets
and unreferenced bufferViews SixNG bundles into each export (a clip shrinks from ~27 MB to ~6 MB)
and the skin-tone LUT is applied to its external texture PNGs. Each clip is cached under
`/tmp/workbench-anim/clip-<character>-<clipHash>-<keyHash>.glb` + `.json`, keyed by preview mode,
character, preview timestamp, `ANIM_REV` (4) and clip spec; old revisions and older preview
versions of the same clip are pruned. `/look-anim.glb?clip=<spec>&p=<ts>&rev=<rev>&mode=<mode>`
returns that clip with `X-Animation-Cache: hit|miss` and `Cache-Control: private, max-age=31536000,
immutable`; textures are served under `/textures/…` from `/tmp/workbench-anim/textures/` with ETag
/304 revalidation. `/api/animations?character=<id>&v=<version>` serves the cached catalogue and
`/api/state` includes `animations` + `anim_version` for the active character.

In the browser, `viewer.js` loads the graded skinned GLB with Three.js `GLTFLoader` and drives its
`AnimationMixer`; the static preview's strand-hair mesh is cloned and attached to the animated
skeleton's `SKEL_Head` bone so the custom hair follows the head. The **Animation** panel in the
inspector has Play/Pause (`anim-play`), a **searchable combobox** (`#anim-clip` input + `#anim-list`
listbox), a timeline scrubber with `time / duration` (`anim-time`, `anim-clock`) and **Rest pose**
(`anim-rest`).

The panel is an explicit four-state machine (exposed as `#anim-combo[data-state]`):

| state | viewport | Play button | Rest button | timeline | status / stage |
|---|---|---|---|---|---|
| `rest` | static model, ray-traced | `▶ Play` | disabled | disabled | `rest pose` / normal stage tag |
| `playing` | raster skinned clip moving | `❚❚ Pause` | enabled | enabled | `<loaded clip> · playing` / `ANIMATION · <LOADED CLIP>` |
| `paused` | raster skinned clip frozen | `▶ Play` | enabled | enabled | `<loaded clip> · paused` / same stage tag |
| `loading` | previous loaded clip (if any) stays | `… Loading` (disabled) | enabled — cancels | disabled | `Loading <target>…` / stage stays previous or rest |

Status and stage name the **loaded** clip, never the merely selected one. Selecting a clip while
`rest` only remembers it (still `rest`); selecting while `playing`/`paused` enters `loading`
immediately (Play disabled, Rest available as cancel), debounces the one-clip fetch 140 ms so rapid
choices coalesce to the latest, then returns to the same target: playing continues playing, paused
stays paused (active at time 0). Play from rest loads then plays; Pause freezes; Play resumes the
paused loaded clip without refetching; scrubbing sets the time and enters `paused`; **Rest pose**
from playing, paused, debounced or in-flight loading clears timers/queue, invalidates the load token
and returns to `rest` — a stale in-flight GLB resolving later never auto-plays. Changing the Quick
Look outfit/character resets the animation to `rest`. Returning to a clip hits the viewer's 6-entry
byte LRU or the immutable HTTP cache (no new fetch). Typing filters `<Group> · <clip>`/clip tokens
after a 110 ms debounce; normalized rows and recent queries are cached in memory, up to 120 matches
are rendered with a "type to refine" footer, and ArrowUp/Down, Enter, Escape, click and click-outside
work; the selected clip is preserved by clip spec then label when the character/catalogue changes.
The viewport switches to the raster skinned view while animated (RT stays the rest-pose preview) and
changing clips keeps the orbit.

`tools/workbench_anim_test.py [port]` is the Playwright check (34 checks): catalogue counts and
searchable combobox (debounced keystroke burst = one search/render, repeated query cache hit,
no-match message, Enter selection), server per-clip cache hit + immutable header + compact GLB
size + stable mtimes, catalogue immutable caching, one fetch per clip, selection debounce, browser
cache return without refetch, time advances, hair attached to `SKEL_Head`, the full state machine
(initial Rest button/timeline/status, Rest select-only, Loading UI, Playing→Pause→Paused→Play→
Playing, pause freeze, select-while-paused stays paused, scrub sets time and pauses, Rest from
playing, replay from Rest without refetch, Rest cancels a held in-flight load and stale load never
auto-plays, recovery Play uses the cached bytes), no console errors. Server `build_animation()`
re-checks character/mode/preview timestamp after waiting/build, so switching Quick Look outfits
during a build never serves an old outfit; verify separately with Mandy/Jason/Shirley playback
(Shirley: `anim-shirley.glb` 23 meshes / 5 clips before the per-clip split, 3 skin textures toned,
hair attached; `handoff/ui/workbench-shirley-anim.png`). Screenshots:
`handoff/ui/workbench-animation-search.png` and `handoff/ui/workbench-animation.png`.

![Animation playback](assets/ui/workbench-animation.png)

![Shirley canonical swimsuit look](assets/ui/shirley-look.png)

![Ray-traced cloth after ambient fill](assets/ui/workbench-clothes-rt.png)

![Searchable animation combobox](assets/ui/workbench-animation-search.png)

## Viewer window keys

`apps/rage-view` (PNG or `--window`): drag/middle-drag orbits, Shift+drag or right-drag pans, Ctrl+drag dollies, wheel zooms, Home resets, `1`-`3` pick a tint layer, `[` `]` step
its row, `{` `}` step 16, `P`/`p` walk the palette catalog, `r` resets rows, `s` writes the tint
palette/rows back into the scene TSV it was opened from (`--scene`), `F1` toggles the stats readout,
`Esc` closes. The title bar lists the keys.

## Rules learned on Victory (game 1.0.2.1 build, 2026-12-12/15)

- The worn outfit lives in the **ActiveOutfitSlot record** of the character's PlayerAppearance entry
  (`$0x32fe6867`: Jason `0x072b3ff4` first, Lucia `0xd058819f` second; the slot key is named by
  `$0x6a7e136d`). Rows are `{ $0x65121749: item, $0x3eaddcd7: state }`.
- A row's state must be one of the **item template's** states in the meta; an unknown state does not
  error — the game falls back to item `0x78eb0121` (category `b7174333`, template `0xca9d1af9`).
  `--state auto` takes the first state from save-garage `wearstates.py`; state words (`base`,
  `hooddown`, `hoodup`, …) are in `docs/outfit-notes.md` of save-garage.
- The ped is built from the ActiveOutfitSlot record's rows plus the PlayerAppearance look records:
  `barber.apply` (`tools/hair.py` / `modtool hair`) changes the dump's hair ids and the game keeps them
  in its own next save; **charlooks presets work too** (`tools/npc_look.py --look mandy`: dump settles
  at `count=37` with Mandy's look kits, `story_d5a7889f` face at `count=28`). The dump writes several
  states while loading and applying the look (30 → 29 → 28 or 30 → 37) — judge only after it has
  stayed the same for a few seconds (`dial_run.py` and `run_dump.py` do).
- A PlayerPed `model` save value is not the ped model key: writing cs_vicki's 32-bit joaat made the
  game load the other lead's (Jason's) look; the working model swap is the native `CHANGE_PLAYER_PED`
  (ViceHook).
- When a **saved outfit** is active the game re-applies `0x9DC7A0B3` over `0x9D26590D`
  (radicle fursuit commit): write both records and point `ActiveOutfitSlot`/`PreferredActiveOutfitSlot`
  at the saved slot. `save_dial.py` mirrors into `0x9d26590d` when the active record is another slot.
- The game's own next save keeps worn rows (clothing, glasses, body slider kits) and keeps wardrobe
  rows added through `own_item.py` (`items.classify` = `has`).
- Model swap by save (`PlayerPed` `$0x4e97df33`) is ignored; the title swaps ped only through the
  native `CHANGE_PLAYER_PED` `0x0AB768C90340657C` (handler `0x44FCEA0` → `0x451BC50` → `0x284A940`:
  park own ped, spawn a ped of the model, call the native, wait for `PLAYER_PED_ID()`; tested under
  VIctory by ViceMenu).

## Files

- `tools/save_dial.py` — edit/add a row, name/list lookup, encrypt, Save Game Header (`1`).
- `tools/hair_params.py` — resolve `hair_tables.json` parameter-set ramps into the viewer's hair shader constants.
- `tools/build_hair_luts.py` — extract the game's four hair-lighting float LUTs (M/N/A/P) to `tools/vendor/hair/` RGBA16F for the web RT.
- `tools/body_dial.py` — body-shape dials (`--weight`, `--set`, `--reset`, `--show`, `--list`) through save-garage look records.
- `tools/workbench_body_test.py` — browser Body weight dial test (Playwright, backups/restores the save).
- `tools/dial_run.py` — one-command dial + game + dump verdict.
- `tools/own_item.py` — wardrobe inventory item (`save-garage` `items.apply`).
- `tools/npc_look.py` — `charlooks.apply` look preset and `mmchar.apply` model swap (see limits above).
- `tools/modtool.py` — front door (`status`, `list`, `wear`, `add`, `own`, `look`).
- `cache/save-tools/` — community tools used: `GTA-6-Save-decrypt`, `save-garage`,
  `gta6-save-to-anything`, `GTA6-Save-Forge`.
