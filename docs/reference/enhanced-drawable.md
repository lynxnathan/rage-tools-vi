# The Enhanced (gen9) drawable layout, from the reference implementation

Source: `rage-engine-formats` (docs.rs), module `drawable`, whose doc comment states the layouts
outright and whose `read_geometry` enforces them. It is for GTA V Enhanced, not for this title, but
it is the closest published description of the 52-slot declaration this corpus also uses.

## The structures

```
drawable (0xA8)   header 16, shader group 0x10, skeleton 0x18, centre+radius 0x20,
                  box min 0x30, box max 0x40, model lists high/med/low/vlow 0x50..0x70,
                  LOD distances 0x70, render masks 0x80, joints 0x90, models block 0xA0
model (0x30)      geometry pointer array 0x08, counts 0x10 and 0x12 (must agree),
                  bounds 0x18 (one box, or count+1 with the whole first),
                  shader mapping 0x20 (u16 per geometry), skeleton binding 0x28,
                  render mask 0x2C, third count 0x2E
geometry (0x98)   vertex buffer 0x18, index buffer 0x38, indices 0x58, triangles 0x5C,
                  vertex count 0x60, indices-per-primitive 0x62 (3), vertex stride 0x70,
                  bone palette 0x68 (u16 ids), palette count 0x72
vertex buffer (0x40)  vertex count 0x08, stride 0x0C, data 0x18, declaration 0x38
index buffer (0x40)   count 0x08, index size 0x0C (=2), indices 0x18
skeleton (0x70)   bones 0x20 (0x50 each, tag at 0x44), transforms 0x30 (4x4 row-vector per bone),
                  inverse 0x28, parents 0x38 (i16, -1 root), bone count 0x5E
```

## The declaration (0x140 = 320 bytes)

52 slots, one table entry each: **offsets 52 × u32 at 0**, **per-slot stride 52 bytes at 208**,
**formats 52 bytes at 260**, and a packed word at 312 whose bits 2–9 are the vertex stride and whose
bit 0 must be **clear**. The semantics, in slot order:

```
0-3 POSITION0-3   4-7 NORMAL0-3    8-11 TANGENT0-3   12-15 BINORMAL0-3
16-19 BLENDWEIGHT0-3   20-23 BLENDINDICES0-3   24-27 COLOR0-3   28-51 TEXCOORD0-23
```

`read_geometry` requires every element's offset + size to fit inside the stride, and every slot's
per-slot stride to equal the vertex stride: **the vertices are interleaved, in offset order**. A
declaration with bit 0 set (SOA) is an error there.

## Where this title differs (measured on its files)

| field | Enhanced | this corpus (`levels.rpf` character, `data.rpf` props) |
|---|---|---|
| vertex buffer pointer | geometry `0x18` | zero; a buffer sits at `0x08` with count 0x08 / u16 0x0C |
| index buffer pointer | geometry `0x38` | zero; a second buffer sits at `0x40` |
| inline data / palette | `0x68` palette, `0x72` count | `0x68` is a graphics pointer (`0x60000000`), `0x72` zero |
| vertex count / stride | `0x60` u16 / `0x70` u16 | `0x60` = `0x1601`, `0x70` = 0 |
| declaration | interleaved, SOA bit clear | SOA bit **set**, offsets far apart (128, 65088, …), sizes summing to `count × stride` |

So the same 52-slot declaration is used for a **structure-of-arrays** layout here, and the geometry's
counts come from the declaration's packed word (bits 10–31 count, 2–9 stride) rather than `0x60`/`0x70`.

The one thing that has not been made to work: the bytes at the arrays' offsets do not read as
floats, half-floats or quantised integers under any stride tried. Whether this title stores the
vertex stream compressed — the packed word's `0x1601` and the eight-byte first slot are the hints —
is the open question.
