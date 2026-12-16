# Findings

A summary of the verified results, written for a reader who has not followed the
journal. Each claim links to the page or artifact that proves it; the append-only
evidence lives in `investigation.md`.

## The container

RPF9 is a 0x60-byte header followed by three metadata regions and a payload:

| Region | Bounds | State |
| --- | --- | --- |
| Header | `0x00..0x60` | mapped, 24 words |
| Buffer A | `0x00..+0x04` | read verbatim; 0x40-byte header + four sections + one record per entry |
| Buffer B | `+0x08..+0x04` | read verbatim; fixed-stride per-entry table (`align16(N × stride)`) |
| Payload | Front B end .. trailer | zlib chains, opaque spans, zero runs |
| Trailer | `end - +0x0c .. end` | content unidentified; pack-independent length |

The header fields are known well enough to predict sizes without decoding:
`+0x0c` is the trailer length in all 4,373 headers censused, and Front B is
`align16(9N)` or `align16(10N)` exactly — selected by a count-driven tag — for
all 2,908 mode-family-1 headers. Every payload stream is located by scanning and
checksum verification, not by the table.

## Coverage

All 22 source archives are indexed: **4,415,868 ranges / 161.3 GB stored /
365.0 GB decoded**, and every index tiles its archive exactly, with no gap and no
overlap. Six archives plus `levels` carry bulk extraction manifests covering
2,190,635 zlib ranges; each extraction is SHA-256 verified.

The unclassified layer is **closed**: every large span is media. 38.1 GB of AWC
audio, 13.4 GB of Bink/Bink2 video, ~1.2 GB of fragments. There is no unexplained
game payload left in it.

## Entry identity from the payload

The index table's records are unidentified, so entries are identified from the payload instead:

| Archive | Unit | Packs verified | Entries |
| --- | --- | ---: | ---: |
| `core_bvh4` | pairs | **1,253 / 1,261** | 109,301 |
| `navmeshes` | chains | 14 / 28 | 23,530 |
| `packs` | pairs | 20 / 59 | 15,983 |
| `levels` | pairs | 728 / 2,044 | 29,117 |
| `anim` | chains | 125 / 235 | 5,826 |
| `data` | chains | 16 / 40 | 2,063 |
| `textures` | pairs | 17 / 20 | 1,326 |

**188,298 entries** with exact, payload-derived boundaries and an independent
check against the declared count, across **14 archives**; the table above shows the
largest. Every pack contributed only when its entry count verified exactly, and the
full per-archive table is [the corpus pass](extraction/corpus.md).

## Naming

Archive **entry** names are a different function: Murmur3 x64-128 with a lower-casing
substitution table, resolved to a 16-bit id from a runtime dictionary
([the executable](reference/executable.md)). JOAAT below refers to content names.


Every identifier encountered in the object graph, bones and weight arrays is
`JOAAT(lowercase name)`. That single fact turned hash tables into readable rigs:

- **99 of 612** class-0 bone-table hashes and **21 of 252** weight hashes resolve
  through the `skel_` / `mh_` / `rb_` families (skeleton, muscle helpers, ragdoll).
- One rig is fully decoded: root `0x48dcbb01`, 34/34 bones — a two-sided
  hand/forearm rig with four three-segment finger chains.
- The 16 skeleton families carry readings: a hand rig, a genital rig, large
  animals, and a small-prop population that still holds an unnamed 330-hash
  universe.

## Audio

`audio.rpf`'s 23.5 GB of AWC containers decode completely: **93,344 Opus, 1,818
XMA2 and 73 ACE1** streams with zero failures. The check that makes it trustworthy
is `frames × channels / declared`, which is **1.002 at the 1st percentile** — the
declared count is interleaved across channels, so a naive `frames / declared` halves
every stereo stream.

`story000` turned out to hold a second, larger audio archive: 9.56 GB of AWC in a
different container variant, decoded to **196,350 Opus streams / 148.3 hours**.

The three container variants share one record format (`type:8 | size:28 | offset:28`)
but not one table position. `0xff02` computes it; `0xff21`/`0xff61` carry it as the
longest valid 8-byte-aligned suffix before the data offset, which a scan finds
every time (`tools/awc_chunk_table.py`).

## Script schema

`script.rpf` records are a chunk chain, not bytecode, and the chain was recovered
from the writer in the executable rather than inferred. `PSIN` holds a flat array
of 16-byte rows `(property, key, value, type)`: **63,288 rows** across 1,012
records, of which **42 % now name their property** (164 distinct properties,
14,530 distinct keys). The type word is the last field of the row; an earlier
extractor was misaligned by 8 bytes and paired every value with the next row's
property, which is why coverage looked like 4 % before.

`PSIN` itself is a general envelope — **≈18,637 records across ten archives** — but
the property array is a single-file feature: scanning every body at every byte offset
finds rows only in `script.rpf` (plus 28 rows in two `packs.rpf` records). Three
layouts carry the envelope, and the other two hold different payloads.

The same container appears in `levels.rpf`, where streams carry the identical
section sequence but a different payload: a bag of tagged sections rather than one
typed table. Over the first 400 records there are **209 distinct section tags** and
the descriptor count varies from 2 to 17+, because a level only carries the
sections it needs. Two of those sections hold NUL-padded ASCII resource paths —
**3,697 distinct paths** harvested from 6,982 records, e.g.
`acaidreams_protectedarea/all.pso.meta`.

`LSNS` is a table container, not a cipher: framing validates on **1,012 of 1,012**
records, 58,697 sixteen-byte records. Each table is `[path of ≤10 × 128-bit
levels][per-script tail]`, and the path is a trie — 853 tables share level 1, 381
share all ten — so it encodes a hierarchy of script kinds while its labels stay
opaque.

## The save is the outfit dial

The worn outfit is not taken from meta resources at run time: it lives in the newest `SARC0015`
autosave. `VICTORY_OUTFIT_DUMP` prints the active outfit record (the `$key` named by
`ActiveOutfitSlot` `$0x6a7e136d`), whose rows are `{ item $0x65121749, state $0x3eaddcd7 }`; the
in-game overlay harness proved the running title reads the overlay copy, and dstorage (`packs.rpf` via
`CreateFileMapping`/streaming) is the path, not `ReadFile`.

One rule governs every edit: **the row's state must be one of the item template's own states** in the
item meta; an unknown state silently resolves to the fallback garment `0x78eb0121`
(`b7174333`/`ca9d1af9`). The edit + dump harness (`tools/dial_run.py` + `tools/save_dial.py`) waits for
a **settled dump line** (unchanged 6 s, count ≥ 28); two earlier contradictory findings came from
reading a dump while it was still being written. With the settled read:

| dial | verified in the title |
| --- | --- |
| top | sweatshirt `0x996c190f`; hoodie zip `0x6d55c601` state `0x47dd78c2` |
| bottom | ripped black jeans `0xbc6fec64` (base state) |
| feet | lace-up boots `0x013863ac` |
| accessory | glasses `0x0e8a9c30` added with `--add-kit` (count 37 → 38) |
| saved outfit | `0x9DC7A0B3` active + mirrored `0x9D26590D` row passes |
| wardrobe | `tools/own_item.py` adds a row the game keeps in its next save |
| NPC look | `npc_look.py --look mandy` settles at count 37 with Mandy's kits |
| barber | style `04978c49` + colour `09002d44` appear in the dump and next save |
| empty slot | hat `78b79ccd` added via `--add-kit` becomes a new active kit |

The body-slider kit `0x2aa94b1d` is kept in the game's next save, but the dump has no component for
it: its gate is persistence, not a dump line. The save's `PlayerPed` model swap (`$0x4e97df33`) loads
the other lead's look, not a replacement model; the native `CHANGE_PLAYER_PED` native is the route.

## The palette write loop is proven in the title

Tint palettes are **64 × 256 RGBA8 swizzled textures inside `textures.rpf@2263010`**, not `.ttpf`
stores. The container has a 20,960-byte system stream and three graphics streams
(33,554,432 / 1,507,328 / 28,672 decoded; rooms 18,412,913 / 730,429 / 2,516). `palette_patch.py`
decodes those streams, un-swizzles a palette, edits rows (`--copy-row`, `--rgb`, multiple `--rows`),
re-swizzles, libdeflates each stream back under its stored room, and verifies the readback byte for
byte.

Patching `ped_tint_vstation_generic` rows 0 and 25 to green in a copy of `textures.rpf` and dialling
the bra `efcaa2b1` produced a **bright green bra in the title's screenshot**
(`handoff/palette-loop/bra-green-palette-row0-row25.png`). Garments that name a `GarmentPreset`
(jeans `bc6fec64` preset `7efc5bdc`, henley `f4e74838`) keep the preset colour regardless of palette
rows — the reason earlier palette tests looked inert. The workbench writes the same patched row set to
the overlay copy and feeds the patched PNGs to the preview. See
[Ped tinting palettes](reference/ped-tinting.md).

## Texture encoder and BC3 alpha fix

`block::encode` now writes BC1, BC3, BC4, BC5 and raw RGBA8 blocks (min/max endpoints + nearest
palette indices; BC6H/BC7 return `None`). Roundtrip tests cover solids, alpha ramps and single-channel
gradients; the BC3 test exposed that the BC3 decoder overwrote the separately decoded alpha with 255
inside its BC1 colour half — `bc1(..., four_colour=true)` now preserves alpha. `cargo test --offline
-p rage-formats` is **47 passed**. BC7 mode-6 and BC6H mode-10 encoders complete the transport set; `ttdbreplace <store> <key> <out> <raw.rgba>` writes a re-encoded level 0 through `Store::write_virtual` — a real 1024×1024 BC7 7-mip store texture read back exactly (1,048,576 B level 0, decoded mean error 0.25).

## Skinning and pose: the two matrix corrections

The skinned character is a 596-bone skeleton (`packs.rpf@0x45417010`, `ambient_femalebody_head`),
with the drawable's 198-bone palette joined by JOAAT. Rest check: `1.9e-6 m` over 5,821 hand vertices.

Two bugs kept the posed mesh torn:

1. `skin_with` multiplied `world × inverse_bind`; in row-vector convention the vertex needs
   `p × inverse_bind × world_pose`, so the product is **`inverse_bind × world_pose`**. The wrong order
   is the identity at rest, which is why rest checks and single-bone ratio tests missed it.
2. The inverse-bind matrices are stored **4 × 3** (D3D row-vector) and their 16th float is unused; the
   4 × 4 product needs the homogeneous `inverse[3][3] = 1.0`, or the product drops the world
   translation and shrinks the mesh.

After both fixes, hand clip `0x1ad94010` clip 0 frame 0 against the reference export
(`sixng outfit` + `tools/glb_skin.py`, measured by `tools/glb_edge_ratio.py`):

| ratio | reference | ours |
| --- | ---: | ---: |
| median | 1.000 | **1.000** |
| p95 | 1.113 | **1.143** |
| p99 | 1.278 | **1.289** |
| max | 2.26 | **2.5** |

Rest edges 1.000; 0 vertices past the box; joints vs reference **median 0.0 mm, worst 7.8 mm**; local
rotations max 0.11°. All 5,821 hand vertices' eight weight sets sum to 255. The earlier "weights do
not sum to 255" scare checked only the first four bytes; `joints2`/`weights2` are the second four
influences, not a bad pair. See [Skinning and posing](reference/skinning.md).

## The workbench

`apps/rage-view` is the 3D check surface; `tools/workbench.py` + `tools/workbench.html` is the
browser workbench over the same save: slot rail (top, outer, bottom, feet, glasses, hat, bag, bracelet,
watch, necklace, hair, hair colour, brows, lashes), searchable swatch item cards, fitted transparent
preview with zoom and Export PNG, inspector with tint palette presets/custom colour, `Wear in game`,
and the worn-kit list. Hair/colour/brows/lashes come from `barber.OFFER`, mapped through
`shops_v1.json` when a kit is absent from `ped-parts`.

HTTP paths verified end to end: `POST /api/apply` (slot replace and empty-slot `--add-kit`), `POST
/api/colour` (palette row write + overlay copy), `POST /api/render`, `GET /api/state`, `/api/status`,
`/preview.png`; saves were restored from backups after each write test. The current save is v1625:
38 kits, 12 slots, 16 drawables, 166,125 vertices. Hair styles are strand grooms exported by
`sixng outfit --hair` (the hair drawable itself is 3 vertices / 1 triangle), so the preview's bald head
is the viewer's groom gap, not a missing kit.

![Web workbench](assets/ui/workbench.png)

![Workbench tint inspector](assets/ui/workbench-tint.png)

![Workbench hair slots](assets/ui/workbench-hair.png)

See [Mod tool & workbench](MODTOOL.md) and [Current state](STATE.md).

## What is not solved

- The metadata record contents are unidentified. The loader copies both buffers
  verbatim, so a transform would have to live in the stream's `Read`; the sizes
  are known and the contents are not. That is measured rather than assumed: 36,952 known
  names hashed with seven functions in twenty path normalizations produce a flat
  ~560 matches per function against 7.4 million front-region words, which is
  exactly the chance rate — no hash function, including the game's own joaat,
  shows any excess. The read→mount→entry-walk path contains no cipher call.
  Four metadata questions are blocked on key material or a
  crib, not on effort.
- The remaining 330-hash universe is a vocabulary problem: the names are not in
  the corpora harvested so far.
- `core_bvh4` reproduces the declared count for **1,253 of 1,261 packs**; the rest,
  and most of `levels`, have one to four entries per pack whose descriptor is not
  where the stream window says it should be.

See [plan.md](https://github.com/lynxnathan/rage-tools-vi/blob/main/plan.md) for the live list.
