# The character skeleton and skin, as the community has it

From the GTA6-Asset-Info / leonida notes (GPL-3.0 documentation; facts recorded here, nothing
copied): the shared humanoid skeleton lives in a **fragment** (`.#ft`), not in a world drawable.

## The skeleton header (the drawable's `+0x18` pointer)

| offset | meaning |
|---|---|
| `+0x28` | pointer to the `0x50`-byte bone records |
| `+0x30` | pointer to one 64-byte inverse bind matrix per bone |
| `+0x40` | pointer to a `u16` parent per bone (`0xFFFF` root) |
| `+0x6C`, `+0x6E` | bone count, `u16` twice |

A record: `+0x00` rotation quaternion `(x,y,z,w)`, `+0x10` translation, `+0x1C` `joaat32` of the
lowercased bone name, `+0x20` scale, `+0x30` name pointer, `+0x46` parent, `+0x48` own index.

## The model side

`grmModel + 0x28` is a `u32` bone-hash array of `local bone count` entries (`+0x14`), sorted
ascending; a vertex's blend index is into that array, and its hash maps into the skeleton's 597-name
table. Skin streams: weights at semantic 16/17 (`R8G8B8A8_UNORM`), indices at 20/21
(`R8G8B8A8_UINT`, or packed `R32G32B32A32_UINT` with the bone in bits 0–11); rigid meshes carry one
`R8_UINT` index and no weights.

## Standing space

In bind space the feet sit near `z = −1.0 m` below `SKEL_ROOT`, while modular drawable bounds are
authored with `SKEL_ROOT` at `(0, 0, +1.0 m)`. A model assembled from parts lines up by translating
it `+1.0 m`; a world drawable does not need it.

## Measured here

`packs.rpf 0x45417010` (`ambient_femalebody_head.#ft`, 131,072 bytes) holds the skeleton header at
`0x1F1C0`:

```
596 bones, 16 roots, records 0x110, inverse bind matrices 0x15050, parents 0x1E550
bone 0: SKEL_ROOT        hash 0x6686685C  parent root  translation (0, 0, -0.0317)
bone 1: SKEL_Pelvis      hash 0x8133DE19  parent 0
bone 2: SKEL_L_Thigh     hash 0x3314F242  parent 1  translation (0.0615, 0.0040, -0.0916)
```

The hashes match the published names and the hierarchy reads correctly. `Skeleton::binds` — the
check that composing the default transforms reproduces the inverse bind matrices — is not yet
agreeing (it reports metres, not the reference's microns), so the composition convention is the one
open detail in `skeleton.rs`.
