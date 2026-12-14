#!/bin/sh
# A whole character, posed, through the reference decoder.
#
#   ./tools/character.sh <character> <clip> [frame-seconds] [out.obj]
#
# Runs SixNG's `outfit` (their composed rig, their skinning) to a GLB, skins it at the given time with
# `tools/glb_skin.py`, and merges the meshes into one OBJ for the viewer. This is the working path: the
# rig composition and skinning are theirs, and this repository's job is the viewer, the edits and the
# write-back -- not a second derivation of a pipeline that already exists.
set -e
character=${1:?character prefix, e.g. player_story000_00}
clip=${2:?clip, e.g. ambient@ai_react@.../breakout_quick_backleft}
time=${3:-0.0}
out=${4:-/tmp/character.obj}
work=${TMPDIR:-/tmp}/character-$$
mkdir -p "$work"
/tmp/SixNG-v0.49.0-linux-x64/sixng outfit "$character" \
    --game /mnt/nvme/gta6-source --work /tmp/sixng-work \
    --clip "$clip" -o "$work/character.glb" --quiet > "$work/outfit.json"
python3 "$(dirname "$0")/glb_skin.py" "$work/character.glb" "$work/mesh" "$time" 0 > "$work/skin.log"
python3 - "$work" "$out" <<'PY'
import glob, sys
work, out = sys.argv[1], sys.argv[2]
handle = open(out, "w")
base, total = 1, 0
for path in sorted(glob.glob(work + "/mesh-*.obj")):
    verts = [line[2:] for line in open(path) if line.startswith("v ")]
    faces = [[int(t.split("/")[0]) for t in line.split()[1:]] for line in open(path) if line.startswith("f ")]
    for v in verts:
        handle.write("v " + v)
    for f in faces:
        handle.write("f " + " ".join(str(i + base - 1) for i in f) + "\n")
    base += len(verts)
    total += len(verts)
handle.close()
print(f"{out}: {total} vertices")
PY
rm -rf "$work"
