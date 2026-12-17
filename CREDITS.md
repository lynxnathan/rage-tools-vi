# Credits

This project reads and writes Rockstar's own file formats, and a lot of what is known about them was
worked out in public first. Where a fact or an algorithm came from someone else's work, it is credited
here and cited at the point of use.

**Project decision (2026-12-13):** other projects' licences are **not** a constraint on this work. We
credit the people whose research and code we use; their licence choice does not gate what this project
implements, links or ports. This file exists so the credit is not lost — not as a legal analysis.

## Research and tools we build on

| who | what | how we use it |
|---|---|---|
| **holdmysocks / SixNG** | the most complete GTA VI asset reader: models, textures, tint palettes, clothskins, animations, RPF9, hair strand tables/grooms | facts, sample outputs, and code where porting is faster than re-deriving (Gfx10 mip-tail placement from `gfx10.rs`; hair `RBF0` colour/parameter ramps, `hair_tables.json`/`hair_dyes`, curve-groom export and the viewer's `hair_game`/`hair_light` transcription + hair lighting LUT extraction via `ttpf --float`) |
| **Leonida docs** (`leonida.atomgit.com`, `rage9-re`) | skeleton/skinning laws, clip dictionaries, the tint-mask formula, the clean-room `anim.rpf` specification | the layout facts our readers are checked against |
| **Ahmet-Dedeler / rage9-re** | RAGE9 `anim.rpf` and `script.rpf` decoders with a clean-room format spec | the channel-class encodings, verified against our bytes |
| **cyberpulse2077 / rpf9-explorer**, **hexm.net**, **breadbbbb** | RPF9 entry models, bone-tag tables, DRP metadata | cross-checks for our own entry model |
| **ragetools / openrage** | a Rust RPF9 library that reads, edits and saves | the write-back path, if we do not write our own archive writer |
| **0x000NULL / vicerpf** | the 219 KB decoded RPF9 document | confirms the RDS5 store layout and that a mis-placed resource makes the game refuse an asset |
| **OxideAV / oxideav-dds** (`MagicalTux`, commit 9d53e55) | BC7 mode-6 + BC6H mode-10 block encoders (public BC7/KHR/BC6H layouts, furthest-point endpoints, p-bits, anchor swap) | ported to `crates/rage-formats/src/bc7_enc.rs` |
| **Sven-Hendrik Haase / `bvh` crate** (MIT) | SAH BVH over triangles, ray/AABB traversal | `apps/rage-view/src/trace.rs` layers primary/shadow/bounce rays over it |
| **Three.js (three.js authors, MIT)** | WebGL scene renderer + glTF loader | `tools/vendor/three/` (r170) loaded by `tools/viewer.js` for the workbench 3D viewport |
| **AMD FidelityFX FSR 1.0 (MIT) / lebenwielarry `easu-rcas-shader` (MIT)** | EASU edge-adaptive spatial upscale + RCAS contrast-adaptive sharpen shaders | `tools/vendor/fsr/{easu.frag,rcas.frag}` adapted to GLSL ES 3.00 and run in `tools/rtviewer.js` after the ray-traced pass (render scale + FSR/linear setting) |
| **GTAFits item database (gtafits.com)** | GTA VI hair-colour item swatch icons keyed by item hash | sampled into `tools/hair_colours.json` (16 root-to-tip stops per Lucia hair colour) for accurate preview colour and swatch cards; compared against official Rockstar screenshots when checking the preview |
| **Homan Igehy** | "Tracing Ray Differentials", SIGGRAPH 1999 | primary-ray UV differentials for ray-traced texture filtering in `tools/rtviewer.js` |
| **Tomas Akenine-Möller, Jim Nilsson et al. (NVIDIA)** | "Texture Level of Detail Strategies for Real-Time Ray Tracing", Ray Tracing Gems 2019; "Improved Shader and Texture Level of Detail Using Ray Cones", JCGT 2021 | propagated ray-cone footprint for secondary texture LOD in `tools/rtviewer.js` |
| **Manuel Schied et al. (NVIDIA / Falcor)** | "Spatiotemporal Variance-Guided Filtering" (SVGF), HPG 2017 | demodulated irradiance, temporal variance moments and edge-stopping à-trous spatial filter in `tools/rtviewer.js` |
| **Martin Roberts; Eric Heitz et al.** | "The Unreasonable Effectiveness of Quasirandom Sequences" (R2, 2018); "A low-discrepancy sampler that distributes Monte Carlo errors as a blue noise in screen space" (SIGGRAPH 2019) | R2 low-discrepancy sequence with per-pixel Cranley-Patterson rotation for subpixel and hemisphere sampling in `tools/rtviewer.js` |
| **James T. Kajiya, Timothy L. Kay; Stephen R. Marschner et al.** | "Rendering Fur with Three Dimensional Textures", SIGGRAPH 1989; "Light Scattering from Human Hair Fibers", SIGGRAPH 2003 | strand-tangent hair shading (anisotropic highlights) in `tools/rtviewer.js` and sheen material in `tools/viewer.js` |
| **Dirk van Antwerpen (NVIDIA)** | "Solving Self-Intersection Artifacts in DirectX Raytracing", NVIDIA Technical Blog 2023 | triangle-face-normal offset for secondary rays in `tools/rtviewer.js` |
| **CodeWalker / Sollumz / OpenIV** | the GTA V lineage, and the names it gave these structures | name tables (`handoff/names.tsv`) and vocabulary |
