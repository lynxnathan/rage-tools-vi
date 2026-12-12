# Modding plan (proposed 2026-12-12, from the VIctory pivot)

The layer now runs the title well enough that most remaining work there is shader detail. The
operator's original intent is **modding**, so this is the plan for that: change what the title
loads, prove it in the game, and only then widen.

Everything below is built on what this repository has already proven. Each rung names what it
proves, what it costs, and what would make it fail — a rung that cannot fail is not a rung.

## What the toolbox can already do (evidence in handoff/ and docs/)

| capability | state |
|---|---|
| index every archive | 22 archives, 4,415,868 ranges, 161.3 GB, every index tiles its archive exactly |
| entry boundaries | 188,298 entries across 14 archives; `core_bvh4` 1,253/1,261 packs exact |
| names | 36,952 JOAAT `hash → name` pairs (`handoff/names.tsv`) |
| **in-place replacement** | `tools/rage.py mod`: re-compress a payload into the *same* stored room, verify by re-inflating; `tests/test_mod_roundtrip.py` and `rage.py e2e` prove the round trip |
| known texture controls | `trophy` 64×64 **BC3** (`textures.rpf` 0x9160010..0x916006b + 0x9160070..0x91603ae) and `switch_jason` 172×172 **BC7**, both single-mip, descriptors laid out |
| decoders | BC1/BC3/BC7 → RGBA (`tools/texture_decode.py`), Opus/XMA2/AWC/ACE1 audio |
| encoders | **none yet** — this is the one real gap for pixel work |

That last row decides the order: a rung that needs a *codec* is expensive, a rung that needs a
*constant block* or *existing bytes* is cheap.

## The ladder

**R1 — a texture we can see, with no new codec.**
Replace `trophy`'s graphics range with a constant colour: BC3 encodes a uniform block
*exactly* (two equal endpoints, zero indices; alpha block likewise), so this needs a ~20-line
block writer and no compressor. Repack both ranges with `pack_replacement` (the demoted stream
is smaller and pads), keep the archive size identical, load the game, open the place the trophy
icon appears.
*Proves:* locate → edit → repack → load, end to end, on a real asset.
*Fails if:* the icon does not change — then the range is not what is drawn (the descriptor or
the swizzle is wrong) and the whole ladder needs that answered first.

**R2 — audio without an encoder.**
Take an existing stream of the same class and put it into another's room (AWC framing is
documented in `handoff/audio-awc-*`), re-padding to the stored length.
*Proves:* the framing can be rewritten, not only replaced byte-for-byte.
*Fails if:* the game rejects a stream whose frame lengths differ — then a re-framer is needed
before any audio mod.

**R3 — a value, not a picture.**
Pick one decoded stream whose content is *numbers with a known meaning* (a table in `data.rpf`,
a script table once R4 lands) and change one number in place.
*Proves:* content-level editing on a format we can read as data.
*Fails if:* no decoded stream has a meaning we can name — then this repository's next job is
identification, not modding.

**R4 — the script container.**
`plan.md` still has "locate the script bytecode container" and "place the 331,728-byte
script.rpf blob" open, both code-tracing. Without them no script-level mod exists.
*Proves:* the modding surface the community actually wants.

**R5 — multi-mip textures and shaders.**
Both blocked for known reasons (`handoff/texture-mip-tail-blocker.md`: no multi-mip control
exists in the corpus to learn from; shaders: the loader's table is unread). Reopen only with a
new source of either.

## First work, in order

1. **A loader for a mod session**: `tools/mod_asset.py` — pick an archive, a range set, and a
   replacement payload; refuse when the payload does not fit; write to a *copy* of the archive,
   never the source; verify by re-inflating and by re-indexing the affected pack. `rage.py mod`
   is the seed; this makes it usable on a range *set* (trophy is two ranges).
2. **A BC3 constant-colour writer** (`tools/bc3_constant.py`), with a test that decodes its own
   output back through `texture_decode.py` and checks every pixel.
3. **R1 end to end**: copy `textures.rpf`, replace both trophy ranges, boot the title, look.
4. Only then R2.

## Where things go

- checks and the live todo: `plan.md` (merge this file into it when approved);
- evidence, measurements and failures: `investigation.md`, appended;
- generated tables: `handoff/`, through the manifest;
- mod artefacts (copies, patched archives): untracked `cache/`, never committed.
