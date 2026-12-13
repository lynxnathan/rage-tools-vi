# What the community has, as of 2026-12-13

Searched once more before continuing our own readers. Facts here are from each project's own
description; nothing in this repository is copied from them, and licences decide what can be used
even as a library.

| project | what it is | licence | useful to us as |
|---|---|---|---|
| **holdmysocks/SixNG** v0.49.0 (2026-12-11) | the most complete extractor: CLI + desktop, models to glTF, 75+ PBR shader classifications, physics preview, garment/hair baking | GPL-3.0 | facts only (its format spec and its GLBs are our ground truth) |
| **vicerpf** v0.3.3 (0x000NULL) | RPF9 explorer **and writer**, mod loader, XML editing of map data, glTF export | not stated on the page | its `FORMAT.txt` is a **219 KB decoded RPF9 document**, including the RDS5 store and the Gfx10 layouts; facts only |
| **ragetools/openrage** | Rust library + CLI + egui editor for GTA VI/V/Enhanced/RDR2, MIT | MIT | usable as a library or reference for RPF9 writing |
| **breadbbbb/rpf9-explorer** v1.4 | viewer + CLI, texture preview, OBJ export, DRP metadata by block | — | comparison of our RPF9 entry model |
| **dhannyell/chomp** | Rust RPF9 viewer, GLB/DDS/PNG/WAV/Opus/MP4 export | Apache-2.0 | GLB/DDS conventions |
| **reditec/SparkIV** 0.9.0-alpha.12 | GTA VI support, read-only for VI archives, CLI + window | — | entry listing/export cross-check |
| **cyberpulse2077/OpenSix** | Windows archive browser, FBX/GLB/DDS export | "Other" | — |

## What their documentation confirms of ours

From vicerpf's `FORMAT.txt` (2026-12-13):

* **RDS5 header**: `RDS5`, `u32 n` at `+0x04`, virtual size in the low 40 bits at `+0x08`, then `n`
  8-byte words at `+0x10`. Word 0 points at the `ETPF` index (`low32 × 256`); words 1..n-2 are the
  chunks; the last word is the file's end. **Ours matched by construction but by a different route**
  (we aligned `0x10 + 8n` up to `0x100`); the store reader now takes word 0's pointer, and its output
  is byte-identical on the three textures we have references for.
* **Chunk word**: file offset in bits 0-23 (×256), codec in 26-29, virtual start in bits 30-51, and
  padding in bits 52+. Our reader held the same fields split across two `u32`s with a `+0x1000` on
  both sides; both readings decode identically, and the reader now uses the documented single word.
* **Codecs**: 0 stored, 8 zlib, 1-7 BCPack (BC1/3/4/5/BC6H/BC7). Their corpus is 918,223 zlib chunks,
  102,725 BC1, 5,167 BC7 — so **BCPack chunks are a real population we do not read yet**. Every
  texture we have decoded from the ped stores is zlib or stored.
* **Layout by tile mode**: tile mode 0 is Gfx10's **64 KiB** swizzle, modes 1-3 the **4 KiB** one, and
  the tile mode alone decides in this build (their `d3` bits 19-20 are a redundant switch, unset on
  every tile-mode-0 texture). This is what we measured and implemented independently.
* **Level order**: smallest first, mip tail 0, level 0 last — ours.

## Where we differ, and the number

They state that with the game's level count **every** texture ends on a chunk boundary across all 57
stores. Our `ttdbcheck` says otherwise on this install: **4,763 of 6,419** laid-out textures in
`ttdb_peds_1_3.ttpf` end on a chunk start; 1,656 do not, and none of those end on another texture's
start either. The misses are concentrated in tile mode 2 with 6 mips (1,352 of 1,656).

The disagreement does **not** make our decode wrong: `0x8223D45137B449C4` is one of that class (512²,
BC7, tile 2, 6 mips) and our decode of it is byte-identical to SixNG's reference PNG after the
channel swap. So the level *offsets* are right and the chain is short only of trailing slack at the
end of the chunk. Two candidate explanations, both unchecked:

* this install's mip-count field differs from theirs (their `d1` bits 0-2 are 3 on most of our
  descriptors, which under their formula would give 50+ levels for a 512² texture — so their formula
  cannot hold here as written);
* their idea of "ends where a chunk ends" holds only for textures that fill their chunk.

`rage-formats ttdbcheck <store.ttpf>` is the instrument; `TTDBCHECK_ALT=1` (one more level, 64 KiB
padding) makes it much worse (1,454), so the padding rule is not the problem.

## What we should take

1. **BCPack chunks** (codec 1-7): a decoder for them is the one real gap their doc names in our path.
2. **RPF9 writing**: `openrage` (MIT) and `vicerpf` both write archives; vicerpf documents that
   writing a resource the wrong way makes the game refuse it, which is the Pitfall our M3 will hit.
3. **Shader classifications** (SixNG's 75+ PBR kinds): what our `material.rs` would grow into for
   knowing which texture slot is albedo, normal, or mask — the open question our own decode left.

## The fragment's name table, and what the armour slots are

The Leonida documentation (`leonida.atomgit.com/character_skeleton.html`, 2026-12) describes the piece
we were one step from, and our install confirms it to the byte:

| their measurement | ours, `packs.rpf 0x45449F70` |
|---|---|
| stored 17,434 bytes, 42,384 decompressed | **17,434 / 42,384** |
| `0x0008..0x7FF8` a 4,095-slot table of `u32 joaat32(name)`, `u32 boneIndex` | 3,788 non-zero slots |
| `0x8088..0xA57E` NUL-separated bone names, `skel` at `0xA57E` | 792 fields, of which **596 verify** by `joaat32` |
| 597 names, 596 hash entries | 596 names whose hash is in the table |

So a **separate stream**, next to the skeleton fragment (`0x45417010`), is the skeleton's *name
dictionary* — and it is where real bone names live. `handoff/bone-names-fragments.tsv` now holds the
596 verified ones (`SKEL_*`, `BM_*`, `MH_*`, `FB_*`, `PH_*`, `HH_*`, `OH_*`, `RB_*`, `SEC_*`), and
497 of them were new to the registry (the other 99 corroborated names we had recovered another way).

**And the 78 unmatched palette hashes are in that table zero times.** Their document says the same
thing in its own words: parts whose palette does not resolve are "mostly clothing with its own cloth
bones"; the humanoid table names 151 `MH_*` clothing/jewellery *anchors* (`MH_BraStrap`,
`MH_BeltLoop`, `MH_Necklace_*`) but not the garments' own cloth chains, and its exporter's answer is
`extend_joints` — every weighted bone the skeleton does not name becomes an **extra joint under the
skeleton root that keeps the rest pose**. Its own coverage table shows the same shape as our finding:
head 51/51, body 28/28, hands 198/199, feet 35/35, **jacket 107 → 0 resolved**, T-shirt 137 → 80.

Two more facts worth having, both consistent with our notes:

* the model palette is at `grmModel + 0x28` (they correct an earlier `+0x20`; ours has read `0x28`
  from the start), `local bone count` at `+0x14`, ascending;
* bind space puts the feet at `Z = −1.0 m` under `SKEL_ROOT`, while modular drawable bounds are in
  **stand space** with `SKEL_ROOT = (0, 0, +1.0 m)` — so aligning parts needs one `+1.0 m` shift, not a
  per-slot table, which is exactly what our plan already carries.

**The rule that follows, and that we adopt:** a palette hash that resolves to no skeleton bone is
**not** given an invented name and **not** bound to a guessed bone — it becomes an extra joint that
keeps the rest pose. `bone_0x…` is the name it gets.
