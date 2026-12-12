# Coverage: how much of an archive the readers explain

`rage scan <archive> <ranges.tsv>` walks an archive's stored streams as runs and asks
`rage_formats::open::open_run` what each run is. The range table is the Python layer's
(`tools/stream_index.py`); the readers are this project's. The number moves when a reader is
added, and it is never a claim: every resource counted carries the evidence it was counted on.

```
tools/stream_index.py data.rpf     --out cache/index/data.rpf.ranges.tsv
tools/stream_index.py textures.rpf --out cache/index/textures.rpf.ranges.tsv
rage scan data.rpf     cache/index/data.rpf.ranges.tsv
rage scan textures.rpf cache/index/textures.rpf.ranges.tsv
```

## The two archives, this pass

| | data.rpf | textures.rpf |
|---|---|---|
| stored streams | 28,509 | 2,749 |
| **resources identified** | **89** | **1,341** |
| — drawable dictionaries | 14 | 0 |
| — texture dictionaries | 75 | 1,341 |
| streams those consumed | 231 | 2,666 |
| streams that start like a resource, no reader | 21,525 | 41 |
| decoded bytes unexplained | 1,090,102,013 | 387,860,320 |
| **explained** | **0.8 %** | **97.0 %** |
| runtime | 3 m 50 s | 24 s |

Both archives' full reports, including every unread resource by offset, are in
`handoff/coverage/`.

## What each reading means

A resource is counted only when its objects hold up: for a drawable dictionary, objects that
parse with at least one LOD model; for a texture dictionary, objects with a power-of-two size,
a known element format, a legal level count, and a data pointer that lands in the graphics
segment. `identify_report` returns those three counts beside the kind, so a caller can see how
much of the claim was checked.

The 89 resources in `data.rpf` are 0.8 % of its streams because that archive is mostly
parameter data — collision, meta tables, script tables — for which there is no reader yet. The
21,525 unread resource-like streams are the work list, each named by offset.

## The three leftovers, kept apart

1. **starts like a resource, no reader**: a kind to learn, listed by offset.
2. **does not start like a resource**: graphics segments, and the interiors of runs already taken.
3. **a run that parses but claims nothing**: not counted; `identify_report` shows `convincing=0`.
