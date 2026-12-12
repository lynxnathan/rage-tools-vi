# Coverage: how much of an archive the readers explain

`rage scan <archive> <ranges.tsv>` walks the archive's stored streams as runs and asks
`rage_formats::open::open_run` what each run is. The range table is the Python layer's
(`tools/stream_index.py`); the readers are this project's; the number moves when a reader is
added, and it is never a claim — every resource it counts carries the evidence it was counted on.

```
rage scan data.rpf cache/index/data.rpf.ranges.tsv
```

## data.rpf, this pass

| | |
|---|---|
| stored streams | 28,509 |
| **resources identified** | **14**, all `DrawableDictionary` |
| streams those consumed | 36 |
| streams that start like a resource but parse under no reader | 21,600 |
| streams that do not start like a resource | 6,873 |
| decoded bytes not explained | 1,400,007,637 |
| explained | 0.1 % |

Runtime: 4 m 13 s (each stream decoded once; the 21,600 unread ones are probed, not parsed).

The 14 dictionaries are the ones with evidence: an object array at `0x30` whose items resolve,
objects that parse as drawables, and at least one of them carrying a LOD model. Two more
resources the earlier Python census called dictionaries (`0x11b2d010`, `0x11c02010`) are **not**
read by this criterion: their structure puts a pointer at `0x08` and a count at `0x18`, and what
it points at is not a drawable. They are counted as unread, not as explained.

## What the number means

0.1 % is the honest figure for two implemented readers (drawables and, through them, geometry
metadata). `data.rpf` is mostly texture dictionaries and parameter blocks, for which there is no
reader yet — the 21,600 unread streams are mostly those, and each one is named by its offset in
`handoff/coverage/data.rpf.txt` so the next reader has work to do rather than a mystery.

The three ways a stream can end up not explained, kept apart on purpose:

1. **starts like a resource, no reader**: the interesting one — a kind to learn, listed by offset.
2. **does not start like a resource**: graphics segments and the insides of a resource that was
   taken as a run.
3. **a run that parses but claims nothing**: not counted at all; `identify_report` would show
   `parsed=0` or `with_models=0`.
