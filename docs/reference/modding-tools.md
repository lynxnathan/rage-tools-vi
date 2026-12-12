# The other modding tools, and what each is good for

Everything below reads the *RAGE* resource formats. None of them knows this title, but three of
them know the container (`RSC7`) and the gen9 (`G9`) structures this title's files are made of, and
one is in Rust and public domain. Read them as references; the licence column says what may be taken
by copying, which for the first one is nothing.

| Tool | Language | Licence | What it is |
|---|---|---|---|
| [CodeWalker](https://github.com/dexyfex/CodeWalker) | C# (.NET) | **none declared** | the reference implementation: RPF archives, RSC7, every `.y*` resource, XML round trips |
| [ragekit](https://github.com/RatPrez/ragekit) | C/C++ | NOASSERTION | a modern reimplementation with a documented coverage table per format (see `docs/codewalker-comparison.md`) |
| [VIRUXE/rage-formats](https://github.com/VIRUXE/rage-formats) | Rust + Python | **Unlicense** | RSC7 container, textures, drawables, fragments, collision; the closest thing to a library we may copy from |
| [Sollumz](https://github.com/Sollumz/Sollumz) | Python | GPL-3.0 | Blender import/export of drawables — the model of what a *writer* has to preserve |

## What CodeWalker settles for us, checked against this corpus

Read from `CodeWalker.Core/GameFiles/Resources/Drawable.cs` and verified on `data.rpf`:

1. **`VertexDeclarationG9`** (`grcFvf`) is the struct this corpus has at a geometry's `0x90`:
   52 `u32` offsets (`0x000`), 52 `u8` sizes (`0x0D0`), 52 `u8` element formats (`0x104`), then a
   `u64` at `0x138` whose bits are `0` SOA, `1` flag, `2..9` **vertex size**, `10..31`
   **vertex count**. On `0x9cc010` that word is `0x10071`: SOA set, size 28, count **64** — the
   same count the layout's own offsets give (512 ÷ 8 and 256 ÷ 4), and not the 72 the buffer
   structure beside it states.
2. **`VertexBuffer` / `IndexBuffer` (gen9, 64 bytes each)** share their shape: count `0x08`, a
   `u16` at `0x0C` (vertex stride vs index width), data `0x18`. Only the vertex buffer has a
   declaration pointer at `0x38`. That is what `rage-formats::drawable::classify` uses: a buffer
   is what it says it is, not what its offset suggests.
3. **`DrawableGeometry`** (GTA V, 152 bytes): vertex buffer `0x18`, index buffer `0x38`, indices
   count `0x58`, triangles count `0x5C`, vertices count `0x60` (`u16`), index size `0x62` = 3,
   bone ids `0x68`, stride `0x70`, vertex data `0x78`. This title moves the buffers again (both
   candidates sit at `0x08` and `0x40`), which is why the reading is by self-consistency.
4. **Element formats** (`VertexDeclarationG9ElementFormat`): `2` R32G32B32A32_FLOAT, `6`
   R32G32B32_FLOAT, `10` R16G16B16A16_FLOAT, `16` R32G32_TYPELESS, `24` D3DX_R10G10B10A2,
   `28` R8G8B8A8_UNORM, `30` R8G8B8A8_UINT, `34` R16G16_FLOAT. This corpus also uses `38` and
   `41`, which are **not in that enum** — VI's additions, still to be named.

## What ragekit's coverage table says about the shape of the work

Per format it lists read and write separately, and for the ones "done" the claim is byte-for-byte
round trips (`.ycd`: "every structure kept as read and written back"). That is the standard this
project should hold itself to for savers: a container is only decoded when its encoder reproduces
the bytes, and a format without an encoder is marked so.

## The lead that closes the page question

Both references describe the **RSC7 header**: 16 bytes at the front of the stored resource, with
version and the **system and graphics page counts/flags**. That is the declared size this project
has been inferring from where the pointers stop running. Codewalker's `RpfResourceFileEntry` keeps
those flags; the RPF9 entry this project already parses should have the same pair, and reading them
turns page assembly (`rage-formats::streams`) from a heuristic into an exact split.
