# RDR2 resource layouts, as the reference for this title

The engine this title runs is the **RDR2** line, not GTA V's Enhanced ("Gen9") one. That matters
because the two disagree exactly where our probe got stuck: an RDR2 `grmGeometry` keeps its vertex
buffer at `0x08` and its index buffer at `0x10`, where Enhanced has `0x18` and `0x38`.

The source is **[RedM Forge — RDR2 file formats](https://www.redm-forge.com/docs/)**, a reference
worked out on RDR2's own files ("nothing below is taken over from GTA V without being checked on
RDR2 files"), with statuses per type. Everything quoted here is from that page; the reading of it
against *our* bytes is in `investigation.md`.

## The parts we need

**Pointers.** A resource pointer is a `u64` whose bits 28–31 are the segment: `0x5` is the virtual
(system) segment, `0x6` the physical one (`.gfx`, which also holds embedded texture pixels), and
the low 28 bits are the offset. That is why every pointer we found was `0x5000_xxxx` or
`0x6000_xxxx`.

**`pgArray` / `pgObjectArray`** (16 bytes, the header every list and dictionary shares):

| offset | type | content |
|---|---|---|
| 0x00 | `u64` | items: `pgArray` → `T[]`, `pgObjectArray` → `u64[]` of pointers |
| 0x08 | `u16` | count |
| 0x0A | `u16` | capacity |

**Drawable (`.ydr` root, `rmcDrawable`/`gtaDrawable`):**

| offset | type | content |
|---|---|---|
| 0x10 | `ShaderGroup*` | materials |
| 0x18 | `Skeleton*` | null for static models |
| 0x20 | `Vec4` | bounding sphere centre |
| 0x30 | `Vec4` | bounds min |
| 0x40 | `Vec4` | bounds max |
| 0x50 | `pgObjectArray*` | models of LOD high |
| 0x58 / 0x60 / 0x68 | `pgObjectArray*` | LOD medium / low / very low |
| 0xA8 | `char*` | name |

**Model (`grmModel`):**

| offset | type | content |
|---|---|---|
| 0x08 | `pgObjectArray` | geometries, one per material |
| 0x20 | `u16*` | shader index per geometry |
| 0x28 | `u16*` | bone tags used by the geometries |
| 0x30 | `u8` | number of those bone tags |
| 0x31 | `u8` | flag (1 on skinned models) |

The blend indices of the vertices index the **model's bone tag list**, not the skeleton: vertex
index `i` means bone tag `tags[i]`. An index at or past the count names no bone — such a vertex is
moved by the cloth simulation.

**Geometry, vertex and index buffers:**

| structure | offset | content |
|---|---|---|
| `grmGeometry` | 0x08 | `VertexBuffer*` |
| | 0x10 | `IndexBuffer*` |
| `VertexBuffer` | 0x08 | vertex count `u32` |
| | 0x0C | stride `u16` |
| | 0x18 | data `*` (physical segment) |
| | 0x38 | layout `*` |
| `IndexBuffer` | 0x08 | index count `u32` |
| | 0x0C | index size `u16` (2 or 4) |
| | 0x18 | data `*` (physical segment) — triangle list |

**Vertex layout (`grcFvf`):**

| offset | content |
|---|---|
| 0x000 | `u32 offset[52]` — byte offset of every semantic |
| 0x0D0 | `u8 size[52]` |
| 0x104 | `u8 format[52]` — DXGI format number |
| 0x138 | `u32` bitfield: bit 0 = SOA, bits 2–9 = stride |

With SOA set every attribute is its own array (offset = start, element size = the format's); without
it the vertex is interleaved (offset within the stride).

**Semantic slots in use:** 0 position, 4 normal, 16/17 blend weights (`R8G8B8A8_UNORM`, two sets of
four = up to eight influences), 20/21 blend indices (`R8G8B8A8_UINT`), 28 texture coordinate 0.

**Formats seen** (DXGI): 2 `R32G32B32A32_FLOAT`, 6 `R32G32B32_FLOAT`, 10 `R16G16B16A16_FLOAT`,
11/13 the UNORM/SNORM forms, 16 `R32G32_FLOAT`, 22/24 `R10G10B10A2` signed/normalised, 28
`R8G8B8A8_UNORM`, 30 `R8G8B8A8_UINT`, 31 `R8G8B8A8_SNORM`, 34/35 `R16G16` float/UNORM.
