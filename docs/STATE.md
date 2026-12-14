# State

One screen. A session opens here, reads the row that is unfinished, and runs the action in it.

| stage | last verified figure | next action | its gate |
|---|---|---|---|
| Archives, streams, resources | 22 archives · 4,415,868 ranges · every index tiles its archive | — | `tools/check.sh` |
| Drawables → meshes | 8 meshes · 35,207 v · 42,745 tri on the test dictionary | — | 0 dropped triangles |
| Materials, texture slots | 37 bound slots over 2 shaders | — | keys resolve in a store |
| Stores, block formats | 3 textures byte-identical to the reference extractor | — | re-decode equals reference |
| Tint palettes | 21 palettes, one mask → three rows → three garments | wire palette choice into the window's catalog | baked colour matches the item's tag |
| Skeletons, palette join | 596 bones, bind 7.03e-6; hoodie 132 body + 9 own + 69 extras, rest 1.22e-6 | — | rest check < 1e-5 |
| Clip dictionaries | 400 dicts · 2,826 clips · 7,824/7,824 slices at their duration | — | slice duration equals clip duration |
| Animation channels | 116 tracks · descriptors 14,732/14,732 · class-10 gap 0 quanta | — | descriptors == `data_off`; anchors exact |
| Pose | five bugs fixed; influences byte-identical; bind positions vs reference **0.0 mm**, bind local rotations **median 0.0°**; tear sits at ear/teeth bones; **43 joints rest at exactly 90°** (`HH_*`, `BM_Stomach*`, `BM_Waist*`) — a quarter turn between stored inverse bind and composed bind that a position check cannot see; shape p95 **15.97** against the reference's **1.17** | fix the 90° family: read what makes those 43 bones' inverse binds a quarter turn from their bind (a rotation convention in their records), then re-run the rest gate to 0 joints over 1° | rest orientation: 0 joints over 1°, and shape p95 within 1.30 of 1.17 |
| Viewer | parts composed by depth; render ms and fps from frame one | — | window shows the same frame as the PNG |
| Writing | store chunk re-encode into existing room, read back exact | write a palette row, swap a copy in, launch | re-read equals written |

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
