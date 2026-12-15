# Ped clothing tinting: the albedo is a mask, not a colour

Measured 2026-12-13. The law below is the community's, read out of their code and issue discussions;
the *verification* against our own bytes is ours, and it is the reason this page exists: it closes the
"which channel order is the albedo" question properly rather than by opinion.

## The law

For `ped_standard*` and non-preset `ped_standard_muv*` garments, the `diffusetex` slot is a **tint
mask**, and the colour the game draws is computed per texel against a **tint palette** held in the
wardrobe / appearance data:

```
col = palette[G][r0]                        # the row the green channel selects
col = lerp(col, palette[G][r1], R)          # the red channel blends toward a second row
col = lerp(col, palette[G][r2], B)          # the blue channel blends toward a third
```

So `G` is a **palette row index**, `R` and `B` are **blend weights** between three rows — not colour
channels at all. The three rows `r0`, `r1`, `r2` come from the item's wardrobe entry; the palette
itself (`rows × colours`) comes with it.

Source: SixNG `pedtint::bake_tint_3row` (PR #814, "3-row direct-UV palette tinting … matching
`PS_DeferredPedTexturedNC`"), with the palette rows resolved from the wardrobe (`clothskin`, PR #812,
scanning `packs.rpf`'s wardrobe PSO catalogue and `0x7a` items for `Albedo`, `Normal`, `Material`,
`GarmentPreset`, flat colours and **tint palettes**).

## Verified on our own texture

The hoodie's `diffusetex` (key `0xAD0216AE93DAEEB6`, 1024² BC7):

| channel | behaviour | what it means |
|---|---|---|
| `G` | 71.8 % of pixels at 127–129, remainder in scattered values | a *row index*, neutral (≈0.5) over most of the fabric |
| `R` | 107 … 211, smooth | a blend weight |
| `B` | 0 … 189, smooth | a blend weight |

A colour texture does not look like that: three independent, wide channels. This one has a tensor-like
channel that sits at a constant and two that vary — exactly what a two-weight, one-index mask is.

It also explains the two things that looked wrong before:

* **the hue we were seeing was the mask itself** — teal, olive or anything else was a property of how
  our viewer displayed a mask, never of the garment;
* **red↔blue "channel order"** changes the mask's two *weights*, so one of the two orders looks like a
  plausible fabric and the other like its negative. Neither is "the colour".

## What is still missing

The palette. It is not in the material — `tintpaletteselector` is a constant-buffer parameter whose
buffer is empty on this asset, so the selection and the rows both live in the **wardrobe / appearance
data**. Three steps from here:

1. find the wardrobe resource that names this drawable (the community's `clothskin` index does it by
   scanning `packs.rpf`'s wardrobe PSO catalogue and `0x7a` items);
2. read its tint palette (rows × colours) and the three row indices per item;
3. bake `col = palette[G][r0] → lerp by R → lerp by B` per texel, and the viewer shows the garment as
   the game does.

The body-shape deformation the operator pointed at is separate and comes after: the same UVs move with
the wearer, so a garment's fit is a function of the character, not of the texture.

## The palette, named and located — from SixNG's own output

Running SixNG's CLI against this install (`index packs`, `texture-users`, `ped-parts`) hands us the
tint data per wardrobe item, and it verifies our hash function on the way:

```
{"default_palette": true, "from_item": "9d37f3ef",
 "palette": "05317603", "palette_name": "ped_tint_vstation_generic",
 "rows": [8, 47, 6], "spec": "05317603:8.47.6"}
```

`joaat("ped_tint_vstation_generic") = 0x05317603` — **exactly** the stored palette hash, so our
`joaat` and their name recovery agree, and the palette naming is now known to us:
`ped_tint_<tone>_<variant>_generic`.

Why our earlier guess list found nothing: we had tried `ped_tint_generic_clean`, `ped_tint`,
`tint_palette` and friends — none exist in these stores. The real names are these.

`handoff/tint/ped-parts-player_story000_00.json` is the evidence for one character (157 items with a
tint):

| palette | items |
|---|---|
| `ped_tint_vstation_generic` (`0x05317603`) | 101 |
| `0xfcef23e3` (unnamed) | 23 |
| `ped_tint_generic_clean` | 13 |
| `ped_tint_vstation_special` | 7 |
| `ped_tint_vstation_generic_desat` | 6 |
| `ped_tint_generic_desaturated` / `_vibrant` / `ped_tint_garment_clean` | 1 each |

97 distinct `[r0, r1, r2]` row triples across those 157 items — i.e. **the rows are the per-item
colour, and the palette is shared**. That is the customisation axis exactly as the operator described:
one palette texture per tone family, and an item picks three rows out of it.

## Where the palette pixels are (and are not)

The palettes are **not in the stores**: a census of all 356,461 textures across the eleven `.ttpf`
directories finds **zero** one-row textures, and the small ones are 4×4 block icons, not ramps. So the
palette images are **embedded in the wardrobe resources themselves** — which matches SixNG's reader,
whose palette sampling (`Palette { w, h, rgba }`, `sample_direct(row, u)`) takes pixels decoded from an
embedded texture, and whose notes say one-row textures are stored **linear** (no swizzle).

Next: read one embedded palette (start from the wardrobe item that names `0x05317603`), and the bake
becomes ours: `col = palette[G][r0]`, then lerp toward `[r1]` by `R`, then toward `[r2]` by `B`.

## The palettes themselves: 64 × 256, and their structure verified

They are **not** in the `.ttpf` stores (no one-row textures among 356,461) — they are texture
dictionaries in **`textures.rpf`**, 21 of them, and SixNG's texture export puts them next to the rest.
`handoff/tint/palettes/` holds all 21.

```
animal_tint_desaturated · animal_tint_generic · animal_tint_generic_1 · animal_tint_vibrant
animal_tint_vibrant_1 · ped_tint_garment_clean · ped_tint_garment_desaturated
ped_tint_garment_vibrant · ped_tint_generic_clean · ped_tint_generic_desaturated
ped_tint_generic_vibrant · ped_tint_hair · ped_tint_vstation_generic
ped_tint_vstation_generic_desat · ped_tint_vstation_master1 .. 4
ped_tint_vstation_special · ped_tint_vstation_special_desat · proxytint_palette
```

Their shape, read off `ped_tint_vstation_generic` (64 × 256 RGBA8):

| region | content |
|---|---|
| texels 0–1 | constant border, `(0,0,0)` |
| texels 2–55 | **the colour** of that row as a dark→light ramp |
| texels 56–63 | one grey ramp `(26…239)`, identical in every row |
| row 255 | magenta `(255,0,255)` — sentinel, unused |

So **one row is one colour**, and the wardrobe item's three bytes choose three rows. Sampled at
`x = 2 + round(G · 53/255)` and `y = row`, that gives the garment's colour at each texel of the mask —
which is the bake this project will implement.

## The hoodie's own entry

From the same wardrobe (`packs.rpf@0x7112010`):

```
drawable    hoodiezip_fr1_002_regular_c_hd_long_full
item        5b630c44
colour_tag  olive
tint        (none — this item sets no rows, so its colour comes from its layer/preset)
```

Two useful facts: the item's own **colour tag is `olive`**, and an item may legitimately carry *no*
tint — so a correct reader reports "no stored colour" rather than inventing one, exactly as SixNG's
notes say (only 39 % of tagged items resolve a tint at all).

## Baked, on screen, in the window

`apps/rage-view` bakes the mask against a palette and shows the result live:

```
rage-view hoodiezip_fr1_002_7d41d010.obj --albedo hood-albedo.raw \
          --tint-palette handoff/tint/palettes/ped_tint_vstation_generic.png \
          --tint-rows 69,69,69 --window
```

One mask, three palette rows, three garments — `handoff/tint/tint-rows-olive-red-blue.png`:

| rows | palette colour | garment |
|---|---|---|
| `69,69,69` | `(94,123,58)` | olive |
| `120,120,120` | `(162,62,53)` | red |
| `180,180,180` | `(31,160,202)` | blue |
| `22,22,18` | `(236,216,194)` cream | the cream try (a different item's rows) |

The mask never changed: only which row of the palette each texel samples. That is the whole
customisation model in one picture, and it is now the viewer's default path when a palette and rows are
given.

Two notes on what the viewer is and is not: it is a **rasterizer preview**, so lighting is a
placeholder (real-time ray tracing is a later stage that will reuse the same scene), and its
**supersampling is not the game's anti-aliasing** — the title resolves in shaders (temporal and
upscalers), which is why it carries no MSAA setting at all.

## The bake SixNG ships, ported whole (2026-12-14)

SixNG's `crates/sixng-core/src/pedtint.rs` (fetched from `holdmysocks/SixNG`) is the reference, and
reading it corrected our own bake:

* **Palette sampling is hardware-direct, not a 2..=55 remap.** `Palette::sample_direct` samples the
  64-wide palette at `u = G / 255` across the **whole width** (clamp-to-edge bilinear) and converts
  sRGB → linear per texel. The 2..=55 ramp sampler is for the *shade map* (`R = 255` grey-shade
  garments); 3-channel tint masks use the direct one.
* **The blend is in linear RGB, then back to sRGB.** `bake_tint_3row` builds a 256-entry LUT per row
  (`palette(G, r0)`, plus r1 unless `r1 == 255 || r1 == r0`, plus r2), lerps toward r1 by `R/255` and
  toward r2 by `B/255`, and writes `linear_to_srgb`.
* **The colour tag is a word, not a row.** `COLOUR_WORDS` holds 18 words (`black` (28,28,30) …
  `beige` (212,196,164)); `nearest_word` maps an sRGB colour back to one. SixNG measured row tint 0 at
  mid shade against the colour tags of 48 K tagged items in `packs.rpf`: **61 %** agree (68 % for
  `ped_tint_vstation_generic`).
* **Where the tints live.** A wardrobe item (`f795e8ba`) names a palette by the joaat of its texture
  name (`5ecf9331`) and three tint bytes (`c4d75d79`, `f4fb3dec`, `ab5d2a85`); the first item in the
  `TemplateName` (`080eec39`) chain whose bytes are not 255,255,255 (inherit) or 0,0,0 (unset) gives
  the rows, with `ped_tint_vstation_generic` as the default palette.

`apps/rage-view` now ports `sample_direct`, `bake_tint_3row`, `nearest_word` and `COLOUR_WORDS` into
`tint.rs` (credited to SixNG). The swatch for the documented triptych rows moves by 1–2 levels:

| rows | ramp sample (old) | hardware direct (ported) |
|---|---|---|
| `69,69,69` | `#5e7b3a` (94,123,58) | `#5f7c3c` (95,124,60) |
| `120,120,120` | `#a23e35` (162,62,53) | `#a34138` (163,65,56) |
| `180,180,180` | `#1fa0ca` (31,160,202) | `#23a2cb` (35,162,203) |

`rage-view --catalog <tsv> --palette-dir handoff/tint/palettes` prints the swatch and, for tagged
items, the nearest word: on `player_story000_00`'s 106 tinted-and-tagged items **32 match (30 %)** —
this character's sample, not SixNG's 48 K corpus.

## Where a preset-only item gets its colour (SixNG's `materials`, 2026-12-14)

205 of the 302 items of `player_story000_00` store no tint bytes but do store a `GarmentPreset` hash.
SixNG's `sixng materials` decodes the layered-material PSO libraries in `data.rpf` (root struct
`8419ab01`) into `<work>/index/material_presets.json`:

```
data.rpf@1b95b000  7994 base materials  13071 presets
data.rpf@1cab4000   556 base materials   2635 presets
total 15705 presets
```

A preset is **8 sub-materials × 4 colour entries**, each `rrggbbaa` sRGB, entry 0 the base colour.
The hoodie's preset `50b0ef8e` gives `494b3e` (73,75,62) — nearest colour word **brown**, not the
`olive` its tag names (one of the 45 % that disagree). The same preset also carries the layered
`tintmasktint`/`tiletint` colours (e.g. `#4c6260`, `#809290`, `#4e6b66`), three `tintmaskmap` texture
keys and the tiled detail materials.

With `--presets material_presets.json`, `tools/character_catalog.py` fills the base colour for every
preset-only item (205 rows) and `rage-view --catalog` counts the nearest colour word against the tag:

| source | tagged items | word matches tag |
|---|---|---|
| tint rows (swatch at mid shade) | 106 | 32 (30 %) |
| preset base colour | 192 | 105 (55 %) |
| all tinted or preset rows | 298 | 137 (46 %) |

SixNG's own figure for tint rows over its 48 K-tagged corpus is 61 %; on this character's 106 it is
30 %. The preset base colour is the better predictor of the tag (55 % vs 30 %).

## The preset's layered look, baked in the viewer

`tools/preset_look.py <preset-dump.json> <hash>` turns SixNG's `materials --preset` dump into the
base colour and the three tint-mask layers:

```
base 494b3e
layer cb1b504b7779ea4c 300 300 0        0.215 60624c
layer 49c716756f15508c 50  100 0        0.111 909280
layer 5675c4dbace93bc9 100 100 1.5708   1.0   666b4e
```

`rage-view --preset-look <tsv> --stores <dir>` reads the mask textures from the ped stores (they are
there: `cb1b504b7779ea4c` is a 256² BC1 in `peds_loose.ttpf`), samples them at scale/rotation with
wrap, and bakes base → tint by mask × opacity into a 1024² albedo. Gate in tests: mask 0 gives the
base exactly, mask 255 at opacity 1 gives the tint exactly, opacity 0.5 gives the midpoint. On preset
`50b0ef8e`: **5 % of texels stay at the base; the mean is `#4b4d3f`** (base `#494b3e`), so the three
layers at these opacities shift the colour by 2–3 levels. The next step is the preset's tiled detail
and the specular/curvature stages (SixNG's `fabric.rs`, 3,144 lines), which this preview does not yet
apply.


## The palette write loop, proven in the title (2026-12-15)

`textures.rpf@2263010` is the palette container: a 20,960-byte system stream plus three graphics
streams (33,554,432 / 1,507,328 / 28,672 decoded bytes; rooms 18,412,913 / 730,429 / 2,516).
`tools/palette_patch.py` reads that entry through SixNG's descriptor, decodes the three streams,
un-swizzles the 64 × 256 RGBA8 palette (`SW_4KB_S`), edits one or more rows (`--copy-row` or
`--rgb`, `--rows a,b,c` for an item's three channels), re-swizzles, recompresses each stream with
libdeflate under its stored room, and verifies the readback byte for byte. `--zero-rows` clears unused
rows when a recompressed stream needs room; `--preview-dir` writes the patched PNG for the viewer.

Proven loop: rows 0 and 25 of `ped_tint_vstation_generic` set to green in a copy of `textures.rpf`,
placed in `/tmp/gtav-upper/textures.rpf` for the overlay, bra item `efcaa2b1` dialled in the save →
the title's screenshot shows the **bright green bra**
(`handoff/palette-loop/bra-green-palette-row0-row25.png`). Garments with a `GarmentPreset` (jeans
`bc6fec64` preset `7efc5bdc`, henley `f4e74838`) keep the preset colour regardless of palette rows;
those items require editing the preset colours, not the palette texture.

The workbench (`tools/workbench.py`) wraps the same patch: `POST /api/colour {item,rgb}` patches the
item's three rows, installs `/tmp/gtav-upper/textures.rpf`, writes `/tmp/modtool-palettes/` for the
preview and re-renders `save_view.py`. Patching rows 8,8,23 for `bc6fec64` to `00c7be` returned
18,412,880/18,412,913, 730,429/730,429, 2,516/2,516 and advanced the preview timestamp.
