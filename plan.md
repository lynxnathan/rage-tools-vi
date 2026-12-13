# Plan

Live check/todo list. Evidence and failures go in [investigation.md](investigation.md) and
`handoff/`; this file says what is being done now and what "done" means.

## Where we stand (2026-12-13)

| what | state |
|---|---|
| archives, streams, pages | done: `rage scan` over any archive, leftovers named by offset |
| resource assembly | done: parse-as-check (`open_run_checked`), multi-stream graphics (`graphics_reach`) |
| drawable dictionaries | done: 14 found in `data.rpf`, trees read (LODs → models → geometries → `grcFvf`) |
| texture dictionaries | done: 1,341 = 97 % of `textures.rpf`; fields, formats, sizes verified |
| block decode (BC1/3/4/5, RGBA8) | done, tested; **pixels are console-tiled**, so no picture yet |
| glTF writer | done, tested; waiting for vertices |
| **mesh vertex data** | **not located**: no vertex buffer exists anywhere in the dictionary's system page (whole-segment scan: 0 candidates), and the declared arrays are not in the graphics segment |
| runtime capture (VIctory) | **works**: `VICTORY_GEOMETRY_BYTES` reads title memory via the kernel; stride-48 world meshes captured with `float3 pos, float3 pos, u32 normal, float2 uv` |
| runtime, GPU-driven path | most world draws bind **no vertex buffer**, only a root view — the mesh is read by shaders |
| skeleton, materials, viewer | untouched |

## Todo, in order

1. [x] **The model**: a plain geometry-pointer array at `0x08` with the count at `0x10` (u16 x3).
       14 dictionaries hold 53 geometries; the previous "pointer table" reading was a bad header.
2. [ ] **Characters live outside the repository's eight archives**: `data.rpf`'s 21,525 unread
       resources hold no dictionary with a consistent declaration, and `common.rpf` identifies
       none. `story000.rpf` (20 GB) is indexed and its scan is running; the target is a model with
       the skinned byte set at `0x31` and bone tags.
2. [ ] Live capture is set up (`VICTORY_GEOMETRY_ARM`, one launch, captures on demand): use it to
       collect a scene with props, not only street meshes.
2. [ ] **Match by index count**: capture a draw whose index count equals a decoded geometry's
       (480, 952, 1278, 1406) and compare its buffers with the archive's.
3. [ ] **Skeleton** (bones, names, bind pose) from the model structures beside the geometries.
4. [ ] **Materials** (shader group at `0x10`, parameter blocks) — enough to bind a diffuse.
5. [ ] **Texture tiling**: the console swizzle, or take the layout from the layer's copy
       footprint. Needed for any picture to appear.
6. [ ] **glTF with one mesh + one texture** out of an archive, viewed in Blender.
7. [ ] **Viewer** (`apps/rage-view`): archive → model → screen; the M1 milestone.

## Pillar 1 (parallel, lower priority now)

- [ ] coverage command is written (`rage scan`); extend it to packs and content types with a
      one-word reason per gap.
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

- [ ] **One coverage command** (`tools/coverage_report.py`): per archive → per pack → entries
      modelled / declared, ranges decoded / indexed, content type known / known-unknown, and a
      one-word *reason* per gap (`not-modelled`, `no-decoder`, `encrypted?`, `truncated`).
      Nothing in it may be a guess: a gap is either reproduced by a check or it is open.
- [ ] **Retest every "encrypted"/"opaque" classification.** For each, the test is the corpus's
      own oracle: an entry model that reproduces the declared count exactly, and a payload that
      inflates to its declared length. Anything that fails both is genuinely opaque and gets a
      minimum sample kept under `cache/`.
- [ ] **Content checks per decode path**, not just lengths: audio flatness/DC, image pixel
      stats (variance, palette, alpha use), video frames against declared counts, text
      plausibility for script tables. A stream that decodes to noise is not extracted.
- [ ] **The 1.7 M Opus backlog**: decode with the existing AWC/Opus path, count, and only then
      report completion.
- [ ] **The three unresolved big ones** as they stand: the script bytecode container, the
      331,728-byte `script.rpf` blob, the RPF9 per-entry table's content (206 single + 448
      composite packs). These are code-tracing tasks; each has its own note in the journal.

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

- [ ] **M0 — re-identify the 16 candidates against the published structs** (see the journal,
      2026-12-12): their stride of 4 does not fit a vertex buffer, so they may be bounds,
      particles or a block map rather than drawables. Cheap, and it decides whether M1 is done.
- [ ] **M1 — find the model containers.** Anchor on what is known: texture dictionaries
      (descriptor + graphics chunks) sit beside their drawables; the bone hashes and
      `script-bone-geometry.tsv` name the skeletons. Produce `handoff/models-census.tsv`:
      candidate container starts per archive, with the evidence that makes each a candidate.
- [ ] **M2 — decode one mesh, ported rather than reverse-engineered.** The Enhanced/Gen9 layout is
      published with offsets by `Kalmarv/rage-engine-formats` (GPL-3.0: facts yes, code no) and
      `VIRUXE/rage-formats` (Unlicense: usable), and both follow CodeWalker. Write our own reader
      from the documented facts, checking each offset against our bytes — **not** a from-scratch
      excavation, which is what the probe above had become. Vertices (position, normal, uv, colour), indices, skin weights
      and bone indices, material/shader reference. The output is a neutral file (glTF 2.0) plus
      a byte-exact re-encode check: decode → encode → compare, before any authoring.
- [ ] **M3 — one ped, end to end, in the title.** Replace a ped's mesh with a variant of itself
      (same vertex count, moved vertices) and see it move in game. This is the modding proof:
      the pipeline can write what the title reads.
- [ ] **M4 — author.** Blender (glTF) in, our importer out; then the reverse: a mesh that did
      not exist in the corpus. Skinning against an existing skeleton first, a new skeleton
      last.
- [ ] **M5 — the metadata**: `peds.meta`/`.ymt` equivalents, model names and JD (JOAAT) keys,
      streaming hints, so a *new* character exists rather than replacing one.

Gate for M2: a decoded mesh renders identically when re-encoded and re-decoded (per-vertex
distance 0), and its material references resolve to a known shader program.

## Carried over (still supply this plan)

- [ ] Locate the script bytecode container and the `script.rpf` blob (code tracing).
- [ ] The RPF9 per-entry table's content; the `Read` stream class is the unread link.
- [ ] Multi-mip texture tail: needs a dictionary with descriptor mip-count ≥ 2. Reopen only
      with one; do not infer a tail from the single-mip controls.
- [ ] The ~1.7 M Opus streams (Pillar 1) and the ACE1 trailer pairs.
- [ ] Name the remaining ped rig bones and weight hashes (feeds M1/M2).
- [ ] `bulk_extract`'s abort policy for a stream rejected by its indexed decoded length: decide
      count-and-skip or stop (Pillar 1's coverage command needs the answer).

## Not in this plan

The boot thread (running the title standalone) is parked: the title runs under the layer, and
the layer is where a mod is verified. Its checks stay in the journal for whoever resumes it.
