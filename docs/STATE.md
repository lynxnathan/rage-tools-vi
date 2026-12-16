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
| Skeleton choice | hoodie palette 106 (local 9): **49 bound / 57 unresolved** against ambient 596-bone skeleton; SixNG reference composes 781 joints (596 + 185 `GM_`/`BM_`/`MH_`/`RB_`/`SEC_` helpers, all 57 in helpers); `skelscan` 69-bone candidates match 37/57 all-roots | closed by division: full-character fabric uses SixNG reference skin; our own pose path validated on hand/head | body parts shape p95 ≤ 1.3; reference handles cloth |
| Character assembly | 6 wear items posed together: 8,983 + 11,093 + 4,048 + 2,480 + 434 vertices, each equal to SixNG's count; reads as a person; full-character cloth composition uses SixNG's 781-joint reference skin (`sixng outfit` + `glb_skin`), while our own pose is validated on hand/head (edges 1.000/1.143 / 1.000/1.084) | — | no vertex further from rest than its part's box; body parts shape p95 ≤ 1.3 |
| Skinning | every bone's own vertices move rigidly at ratio **1.00** (5,699 single-bone vertices); rest exact | — | ratio 1.00 |
| Facial rig | teeth/tongue/inner mouth parented under `FB_Jaw` and posed in code, not by clips; our seams are there | optional layer, not a blocker for edit-and-write-back | teeth follow the jaw |
| Pose | **fixed** (inverse-bind homogeneous `1`, matrix order `inverse × world`): hand clip frame 0 edges median **1.000**, p95 **1.143**, p99 1.289, max 2.5, 0 past box; reference hand 1.000 / 1.113 / 1.278 / 2.26; rest 1.000; joints 0.0 mm median; posed hand rendered (`handoff/meshes/pose-hand-view-0.png`, `-1.png`: 5168 tris, solid shape); **head rendered** (`handoff/meshes/pose-head-view-0/1.png`): edges 1.000 / p95 1.084 / 1.356 / max 1.9, 0 past box, 2,958 v, 51/51 bound, 0.0 % off skeleton; skin/tint the posed head and compare with SixNG reference | — | shape p95 within 1.30 (hand 1.143, head 1.084) |
| Viewer | parts composed by depth; render ms and fps from frame one; **strand hair renders in save preview** (SixNG hair ribbons → OBJ scene part, hair colour rgb; 17 parts / 176,253 vertices); **web workbench** (apply + colour paths verified, save restored) (`tools/workbench.py` + `workbench.html`): slot rail, swatch item cards, live preview, inspector colour/apply, worn list; screenshots `handoff/ui/workbench.png`, `workbench-tint.png`, `workbench-hair.png`, `workbench-hair-strands.png` (hair rendered, 1,500 max strands), `workbench-colour-live.png` (green bra after colour click), `workbench-hair-colour-live.png` (Jet Black hair after apply), `workbench-verify-live.png` (Verify in game → count=37 · 37 kits), active coverage hit `active 5/5`, `save_view-hair.png`; `run_dump`/`dial_run` create overlay dirs before mounting; barber + empty-slot (`--add-kit`) apply verified; preview auto-fit/zoom/Export | **real browser interaction tests passed** (`tools/workbench_ui_test.py`: slot/item selection, 10 tint swatches, colour toast, search 18 jeans cards; plus click `Wear in game` → toast, wore row, `Currently worn`, re-rendered preview; screenshots `handoff/ui/workbench-live*.png`, `workbench-apply-live.png`, `workbench-body-live.png`, `workbench-remove-live.png` (Remove button → save row removed, worn 19 pieces), `workbench-own-live.png` (Own → wardrobe add; unoffered returns not_offered); body slot 438 options applies slider swap through remove-kit/add-kit); item-card preview thumbnails optional | window/browser shows the same frame and `apply` changes save |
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
