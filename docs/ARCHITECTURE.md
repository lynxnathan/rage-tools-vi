# Architecture

Everything here is a **library first and a command line second**, and the UIs are consumers of
the libraries. That is the whole shape; the rest of this page is the consequences.

```text
crates/
  rage-rpf/       RPF9: header, index, streams, ranges          lib + `rage-tools-vi`
  rage-formats/   the title's containers: textures, drawables,   lib + `rage-formats`
                  skeletons, audio, script tables
  rage-scene/     the neutral scene (meshes, materials, bones)   lib + `rage-scene`
                  and glTF 2.0 in and out
  rage-cli/       `rage`, the front door the viewer and the      bin only (composes)
                  scripts call
apps/
  rage-view/      the makepad viewer: archive → model → screen   own workspace member
tools/            the Python research layer (indexing, decoders, corpus passes)
tests/            the repository's own checks (Python; `cargo test` for the Rust side)
handoff/          generated tables, with a manifest
```

## The rules

1. **A crate is usable without its binary.** No `main.rs` logic: the binary is a shim over a
   public function (`rage_rpf::run`, `rage_scene::…`). The viewer calls the same functions, so
   anything the CLI can do, the UI can do.
2. **Dependencies point one way**: `rage-rpf` → `rage-formats` → `rage-scene` → consumer
   (`rage-cli`, `apps/rage-view`). `rage-scene` knows nothing about RPF9; `rage-formats` knows
   nothing about drawing. A format crate that needs a scene type says so in its API, it does not
   reach sideways.
3. **Every read has a check.** The corpus already works this way (declared entry counts, zlib
   checksums); the Rust side keeps it: a decode is not done until an encode reproduces the bytes
   it came from, or the container is marked `no-encoder` with the reason on file.
4. **Python stays where it earns its place**: corpus passes, statistical identification, the
   manifest. A format moves to Rust when it has a decoder *and* an encoder *and* a consumer.

## The viewer

`apps/rage-view` is a separate workspace member, not a default one: makepad needs system GL,
X11/Wayland and a long first build, and `cargo test` at the root must stay fast and offline.

- **Makepad is the reference and the starting UI**, not the destination: its forward 3D renderer
  and its glTF example are exactly the shape of an orbit viewer, and its live-editing loop is
  what makes an inspection tool pleasant. Where it does not fit — the title's shaders, its
  material model, a mesh with 200 bones — we write our own and keep makepad for the shell.
- **Milestone 1 is viewing one character model**: open an archive, find the model container,
  decode meshes + skeleton + textures into `rage-scene`, draw it, orbit it. The decode is
  proven by glTF export first (Blender is a second pair of eyes), then by the window.
- **Milestone 2 is editing**: the same scene, changed (vertices, materials, a bone), written back
  through the container's encoder into a copy of the archive, loaded by the title.

## The first thing to build

`rage-formats`' drawable/skeleton container, because nothing above it can exist without it:
identify the container (M1 in `plan.md`), decode one mesh byte-exactly (M2), export glTF, then
the viewer has something real to draw.

## What is not here any more

The old single-crate CLI (`src/`) is now `crates/rage-rpf`, unchanged in behaviour: same
subcommands, same output, same tests. The Python tools are untouched.
