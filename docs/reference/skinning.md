# Skinning: binding a palette to a skeleton, and what to do with the bones that are left

Measured on the Xbox Series 1.0.2.1 package, 2026-12-13. Every figure here comes from our own readers
(`rage bind`, `rage-formats palette`, `bones`, `scene`), and the community's documentation is cited
where it agrees or where it reached the same place first.

## What a part names, and how

A skinned drawable carries, per model (`grmModel`):

| offset | meaning |
|---|---|
| `+0x08` | plain pointer array to the geometries (count at `+0x10`, `u16`) |
| `+0x14` | local bone count |
| `+0x18` | the model's **bounding box** — a pointer, not a field |
| `+0x28` | the **palette**: `local bone count × u32`, `joaat32` per bone, ascending |

A vertex's blend index is into that palette, not into any skeleton. So a mesh is bound by joining
palette hashes to bone hashes — and that join is where the interesting cases live.

## Three tables answer, in this order

1. **The skeleton the character uses**, from its fragment (`.#ft`): 596 bones on the female body
   (`packs.rpf 0x45417010`), 560 on the male. Bind error in our reader: `7.03e-6 m`.
2. **The drawable's own `+0x18` skeleton.** Characters leave that pointer **zero**; a garment does not.
   The hoodie (`packs.rpf 0x7D41D010`, drawable `0x6850`) names a **9-bone** local rig this way, bind
   error `7.15e-7 m`, and all nine are palette entries the body does not have.
3. **Nothing** — and then the entry becomes an **extra joint**, see below.

## The extra-joint rule

A weighted bone that neither table names becomes an **extra joint under the skeleton root that keeps
the rest pose**. It is never given an invented name (it is reported as `bone_0x…`) and never bound to a
guessed bone. At rest, `pose × inverse_bind` is the identity for every bone and identity for an extra,
so a correctly bound mesh does not move: `skin::check_rest` skins every vertex at rest and compares with
the stored positions, and that number is the gate everything else has to pass.

```
hoodie (drawable 0x6850), 11,244 vertices, 210-bone palette
  132  bind to the female body skeleton (596 bones)
    9  bind to the drawable's own skeleton (9 bones)
   69  extras — the garment's cloth rig
  rest check: worst 1.22e-6 m over all 11,244 vertices
```

## Why the extras exist, measured

Eleven palettes from the drawables near the hoodie in `packs.rpf`:

| drawable | palette | to the body | to its own | extras | LOD |
|---|---|---|---|---|---|
| hoodie `0x6850` | 210 | 132 | 9 | 69 | 0 |
| `0xd180` | 128 | 3 | 0 | 125 | 0 |
| `0xd180` | 84 | 84 | 0 | **0** | 1 |
| `0xe500` | 117 | 11 | 0 | 106 | 0 |
| `0x8a50` | 174 | 109 | 8 | 57 | 0 |
| `0x8a50` | 81 | 81 | 0 | **0** | 1 |
| `0x63f0`, `0xb120`, `0x83f0` | 32–34 | all | 0 | **0** | 0 |

Two rules come out of that table:

* **The LOD decides.** Every LOD 1 palette binds completely to the body; the same asset's LOD 0 carries
  the cloth bones. A garment's simulated bones exist only where the cloth is simulated.
* **They are per garment.** The hoodie's 78 share only **16** with a second garment's 125 — a small
  common core, not one rig reused across garments.

So an extra is not a reader failure. It is the simulation rig of a specific garment, and it has no
humanoid name to have.

## Rest checks are arithmetic, not naming

`0xd180`'s 128-bone palette is **98 % extras** (3 bind to the body) and its rest check is `4.2e-7 m`.
A binding can be entirely right about *where* a vertex goes while being unable to say *what* the bone is
called. Those are two separate claims and this project keeps them apart.

## What the community found

* `docs/reference/character-skeleton.md` — the skeleton header, the `0x50`-byte records, the streams.
* `docs/reference/community-2026-12.md` — the Leonida pages (`character_skeleton.html`) and SixNG's
  export path. Their coverage table has the same shape as ours: head 51/51, body 28/28, hands 198/199,
  feet 35/35, **jacket 107 → 0 resolved**, T-shirt 137 → 80; and their exporter's `extend_joints` gives
  the unresolved weighted bones rest-pose joints — the same rule, reached independently.
* Their names for the clothing *anchors* are in the skeleton itself: 151 `MH_*` bones including
  `MH_BraStrap`, `MH_BeltLoop`, `MH_Necklace_*` — anchors, not cloth chains.

## Open

1. **The 16 shared hashes.** If a common cloth core exists, it is the only place a name could come from
   for those. Next probe: check them against the name tables of the other four master skeletons
   (female `574`, male `560`, malebb `552`, kid `454`) — we have read only the female `596`.
2. **Whether a garment's extras ever appear in another resource** (a shared cloth rig table), which the
   16-of-125 figure argues against but does not exclude.
3. **Rendering a posed mesh.** The binding is ready (`skin::bind`, `check_rest`); what is missing is a
   clip. The community's path is `anim.rpf`: clip dictionaries, decoded as
   dictionary → clips → packs → animations → sequences → channels, with channel types 0–5, 7, 8 and the
   GTA VI type 10 (second-order delta coding); `0x98e1750C` is `joaat32("bonerotation")`; a clip entry
   maps animation time `t` to `(t − start) / rate`; and a track's bone hash names the joint it drives
   (hash 0 drives a `mover` root-motion node). Their counts: 60,778 dictionaries / 310,878 clips. A
   Rust decoder for `anim.rpf` with a glTF exporter exists under **MIT OR Apache-2.0**
   (`Ahmet-Dedeler/rage9-re`), which makes it usable as a library rather than only as a reference.

## Reproduce

```
rage resource packs.rpf cache/index/packs.rpf.ranges.tsv 0x7d41d010 hood-sys.bin hood-gfx.bin
rage bind packs.rpf cache/index/packs.rpf.ranges.tsv 0x45417010 hood-sys.bin hood-gfx.bin 0x0
```

`rage bind` prints, per part: the palette size, how many entries bind to the body skeleton, to the
drawable's own, how many become extras, and the rest-pose error over every vertex.

## The albedo's colour is not in the albedo — and that closes a question

An earlier note here asked which channel order the albedo uses (ours as stored, or the reference
extractor's red↔blue-swapped PNG). **That question was ill-posed**, and the material says why:

* the hoodie's shader carries a parameter named **`tintpaletteselector`** (constant buffer 0, 8 bytes) —
  garments are recoloured through a *tint palette*, so the base texture is a pattern, not a colour;
* the character's **body shape deforms the garment**, so the same texture is sampled through UVs that
  move with the wearer.

So neither a still picture nor a reference PNG can settle the channel order: the shipped colour is a
runtime product of pattern × tint palette × shape. Settling it means reading the **runner**: the tint
palette table, and the shader's sample-and-tint path. In this material the constant-buffer array holds
**one buffer whose first word is null** — i.e. no palette is selected on the asset itself; selection
happens in the appearance/ped data at draw time.

That is the next reversing target, and it is the same kind of work as everything else here: find the
table, check it against the bytes, then render with it.

> **Correction, same day.** The channel-order question raised below was closed by
> `docs/reference/ped-tinting.md`: the `diffusetex` slot of a `ped_standard*` garment is a **tint mask**
> (green = palette row, red and blue = blend weights), so its hue carries no colour at all. Everything
> below stands as the reasoning that led there, and the "open" item is now answered.
