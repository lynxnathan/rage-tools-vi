# State

One screen. A session opens here, reads the row that is unfinished, and runs the action in it.

| stage | last verified figure | next action | its gate |
|---|---|---|---|
| Archives, streams, resources | 22 archives · 4,415,868 ranges · every index tiles its archive | — | `tools/check.sh` |
| Drawables → meshes | 8 meshes · 35,207 v · 42,745 tri on the test dictionary | — | 0 dropped triangles |
| Materials, texture slots | 37 bound slots over 2 shaders | — | keys resolve in a store |
| Stores, block formats | 3 textures byte-identical to the reference extractor | — | re-decode equals reference |
| **Dials on NPCs** | `tools/dial_run.py` one-command dial→dump PASS/FAIL (waits for a settled dump line: unchanged 6 s, count≥28); **top/bottom/feet/glasses/hair** dump-verified; **NPC looks work**: `npc_look.py --look mandy` settles at count=37 with Mandy's kits (`7733f39e`, `bdee046e`, `18661102`…, earlier count=30 read was pre-look); saved-outfit `0x9DC7A0B3` + mirror PASS; `own_item.py` keeps wardrobe row; `modtool.py` front door (`status/list/wear/add/own/hair/look`) | **brows/lashes dump-verified 2026-12-16** (`ed030e9a`, `dc8c5595` at count=37); Jason beard save-verified (`6ce0ddaa` -> `6527af78`, model-swap dump reads Lucia count=37, `mmchar` swap settled-read ignored); body-slider dump blind (`2aa94b1d`: baseline and +slider both count=37; SixNG preview `--body-shape gcbutt=1` pixel-identical even with top/bottom removed; benchmark screenshot is rear-chase car, so gate needs a character camera shot) | dump (settled) shows the kit ids |
| Skeletons, palette join | 596 bones, bind 7.03e-6; hoodie 132 body + 9 own + 69 extras, rest 1.22e-6 | — | rest check < 1e-5 |
| Clip dictionaries | 400 dicts · 2,826 clips · 7,824/7,824 slices at their duration | — | slice duration equals clip duration |
| Animation channels | 116 tracks · descriptors 14,732/14,732 · class-10 gap 0 quanta | — | descriptors == `data_off`; anchors exact |
| Animation decode | ported SixNG's `anim.rs` whole (`anim_sixng.rs`); local rotations against the reference **median 0.0°, 109 of 109 within 5°** | — | identical to the reference |
| Skeleton choice | **closed:** `skin::with_helpers` merges the drawable 6 bone arrays (185 helpers: 159 roots by `parent_hash` + 26 children) with ambient 596 → 781-joint rig; hoodie `rage bind` **106/106 resolved, 0 extras**, rest 1.01e-6 m; `rage pose` clip 0x1ad94010 frame 0 **weight off skeleton 0.0%**, 8-influence sums 255, aggregate 11,667 edges median 0.998 **p95 1.232**, p99 1.420, max 2.5 (per-geometry p95 1.122–1.336) | — | gate p95 ≤ 1.3 met (1.232) |
| Character assembly | **closed:** 6 wear items posed; hoodie 781-joint helper merge resolves 106/106, 0.0% off skeleton, aggregate p95 1.232; hand/head 1.143/1.084; **all accessories audited** — 115 items / 44 raw slots / 81 drawables, 113 offered rendered (99 on-body, 14 small isolated) and 2 legacy cutscene pieces explicitly not offered (`handoff/accessory-audit.tsv` + 26 sheets + `overview.jpg`; 1100×1100 full previews); workbench now 33 slots incl. 18 new accessory groups; Playwright gloves apply wrote v1625 and restored | — | gate met: every accessory item has preview + status/reason (in-game dump not repeated per item; preview route used) |
| Skinning | every bone's own vertices move rigidly at ratio **1.00** (5,699 single-bone vertices); rest exact | — | ratio 1.00 |
| Facial rig | teeth/tongue/inner mouth parented under `FB_Jaw` and posed in code, not by clips; our seams are there | optional layer, not a blocker for edit-and-write-back | teeth follow the jaw |
| Pose | **fixed** (inverse-bind homogeneous `1`, matrix order `inverse × world`): hand clip frame 0 edges median **1.000**, p95 **1.143**, p99 1.289, max 2.5, 0 past box; reference hand 1.000 / 1.113 / 1.278 / 2.26; rest 1.000; joints 0.0 mm median; posed hand rendered (`handoff/meshes/pose-hand-view-0.png`, `-1.png`: 5168 tris, solid shape); **head rendered** (`handoff/meshes/pose-head-view-0/1.png`): edges 1.000 / p95 1.084 / 1.356 / max 1.9, 0 past box, 2,958 v, 51/51 bound, 0.0 % off skeleton; skin/tint the posed head and compare with SixNG reference | — | shape p95 within 1.30 (hand 1.143, head 1.084) |
| Viewer | parts composed by depth; **strand hair**; **web workbench** (33 slots incl. 438 body options and all accessory groups, Wear/Remove/Own/Verify/Reset, colour, hair, renderer panel, zoom/Export); **ray tracer** (`trace.rs` over MIT `bvh`) — primary visibility gate matches rasterizer, bounces/shadows/cost line, CLI/window keys `T/B/H/G/F`, UI renderer settings (`workbench-render-settings.png`); **refresh pacing** via sleep-before-present to `previous + 1/cap`, render ms vs presented fps separate in title + `RAGE_WINDOW_LOG` | — (all viewer/weight/accessory gates closed; next parked work: BC7 mode 0–5/7 & BC6H store path in Writing row) | primary visibility gate; cost line; UI settings screenshot; pacing PASS (`handoff/ui/window-pacing.tsv`: cap30 29.94 mean / 29.95 max / 30 max-per-s; cap120 37.72 / 38.49 <120); helper merge 106/106 + p95 1.232; accessory audit 113 PASS + 2 NOT_OFFERED |
| Writing | **palette loop proven in the title**; UI `c` cycles the selected item's 3 tint rows into `/tmp/gtav-upper/textures.rpf` + `/tmp/modtool-palettes/` preview; (green bra via `ped_tint_vstation_generic` rows 0/25) and **`tools/palette_patch.py`**: any palette/row(s) from `--copy-row` or `--rgb`, handles the 3-stream graphics split (`ped_tint_generic_clean` row 146 crosses into stream 2: 18412913/18412913, 729779/730429, 2516/2516), `--zero-rows` reclaims room, verifies readback; `.ttpf` store write padding fixed | **BC1/BC3/BC4/BC5/RGBA8/BC7 mode-6/BC6H mode-10 encoders** (`block::encode`, `encode_bc6h`; 49 rage-formats tests), BC3-alpha and BC6/BC7 BGRA decode fixes, `rage-formats bcencode` CLI; **`ttdbreplace`** writes a re-encoded level 0 into an RDS5 store copy — real 1024×1024 BC7 7-mip texture: level0 1,048,576 B, readback exact, decoded mean error 0.25; **multi-mip tail write verified** on the 7-mip BC7 store copy (`(tail from 3)`, all levels readback exact, level0 mean error 0.25; AMD/Gfx10 tail origins ported from SixNG `gfx10.rs`); next: BC7 modes 0-5/7 and BC6H store path | re-read equals written and the title draws the new colour; roundtrip tests pass |

## Reading order for a session

1. this table — take the first row that has a *next action*
2. `plan.md` — the step, its gate, its falsifier
3. the tail of `investigation.md` — what was just tried and why
4. `docs/reference/` — the law in play for that row
5. re-check one perishable fact (an offset, a version) before the first command

## How notes are written

Sentences about what happens, with numbers. A rule describes the behaviour; it does not describe the
failure it excludes, because a sentence that names a state loads that state. Where a rule can be
enforced by an artefact — a check, a test, a self-verifying write — the artefact carries it and the rule
says so.
