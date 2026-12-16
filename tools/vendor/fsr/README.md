# FSR 1 EASU + RCAS shaders

Adapted for GLSL ES 3.00 by `tools/rtviewer.js` from `lebenwielarry/easu-rcas-shader`
(https://github.com/lebenwielarry/easu-rcas-shader), which implements AMD FidelityFX
Super Resolution 1.0's EASU (edge-adaptive spatial upscaling) and RCAS (robust
contrast-adaptive sharpening) passes.

- Upstream licence: MIT (`LICENSE.txt` in this folder as fetched from upstream; the
  upstream copy carries the template placeholder `Your Name`).
- Algorithm: AMD FidelityFX Super Resolution 1.0, MIT —
  https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK (FSR 1.0).

Used in the workbench's ray-traced viewport (`tools/rtviewer.js`): the scene renders at
`render_scale` (default 67%) and EASU + RCAS upscale it to the canvas; `upscaler=linear`
selects bilinear instead. Credited in `CREDITS.md`.
