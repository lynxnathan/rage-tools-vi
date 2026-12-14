#!/bin/sh
# Assemble a character from wardrobe drawables and pose every part with one clip.
#
#   ./tools/assemble.sh <dict-start> <clip> <frame> <out.obj> name:archive:resource-offset[:drawable] ...
#
# Each resource offset is cut to system/graphics pages with `rage resource`, its drawable offset read
# from `rage-formats scene`, then posed at the clip's frame; the OBJs are merged into one file.
set -e
dict=$1; clip=$2; frame=$3; out=$4; shift 4
work=$(mktemp -d)
: > "$work/merge.obj"
for spec in "$@"; do
    name=$(echo "$spec" | cut -d: -f1)
    archive=$(echo "$spec" | cut -d: -f2)
    offset=$(echo "$spec" | cut -d: -f3)
    drawable=$(echo "$spec" | cut -d: -f4)
    ./target/release/rage resource "$archive" cache/index/packs.rpf.ranges.tsv "$offset" "$work/$name-sys.bin" "$work/$name-gfx.bin" >/dev/null
    if [ -z "$drawable" ]; then
        drawable=$(./target/release/rage-formats scene "$work/$name-sys.bin" "$work/$name-gfx.bin" 0x0 "$work/$name.obj" 2>&1 | sed -n 's/.*drawable at //p' | head -1)
    fi
    ( cd "$work" && /home/lynxnathan/code/rage-tools-vi/target/release/rage pose /mnt/nvme/gta6-source/anim.rpf cache/index/anim.rpf.ranges.tsv "$dict" "$clip" "$frame" /tmp/frag.bin "$work/$name-sys.bin" "$work/$name-gfx.bin" "$drawable" >/dev/null 2>&1 || true )
    for f in "$work"/pose-p*-f*.obj; do
        [ -e "$f" ] || continue
        python3 - "$f" "$work/merge.obj" <<'PY'
import sys
src, dst = sys.argv[1], sys.argv[2]
verts, faces = [], []
for line in open(src):
    if line.startswith('v '):
        verts.append(line[2:])
    elif line.startswith('f '):
        faces.append([int(t.split('/')[0]) for t in line.split()[1:]])
base = sum(1 for _ in open(dst) if _.startswith('v ')) + 1
with open(dst, 'a') as out:
    for v in verts:
        out.write('v ' + v)
    for f in faces:
        out.write('f ' + ' '.join(str(i + base - 1) for i in f) + '\n')
PY
    done
    echo "$name: posed"
done
cp "$work/merge.obj" "$out"
echo "$out: $(grep -c '^v ' "$out") vertices"
rm -rf "$work"
