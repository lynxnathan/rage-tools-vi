#!/usr/bin/env python3
"""Patch a row of a tint palette texture inside a copy of textures.rpf.

    python3 tools/palette_patch.py --palette ped_tint_vstation_generic --row 8 --copy-row 76 \
        --out /tmp/textures.rpf [--source /mnt/nvme/gta6-source/textures.rpf] [--zero-rows 248-254]

    python3 tools/palette_patch.py --palette ped_tint_generic_clean --row 146 --rgb 00ff00 --out ...

Tint palettes are 64x256 RGBA8 swizzled (`SW_4KB_S`) textures in `textures.rpf@2263010`; their bytes
live in the three graphics streams (33,554,432 + 1,507,328 + 28,672 decoded bytes), which the patch
decodes, edits and recompresses with libdeflate (each must fit the stored room: 18,412,913 / 730,429 /
2,516 bytes; `--zero-rows` clears unused rows to reclaim compressed bytes). Writes a copy to `--out`
and verifies by re-reading.
"""
import argparse, json, os, shutil, struct, subprocess, sys, tempfile
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SIXNG = os.path.expanduser('~/code/rage-tools-vi/cache/sixng-bin/SixNG-v0.49.0-linux-x64/sixng')
WORK = os.path.expanduser('~/code/rage-tools-vi/cache/sixng-work')
GAME = '/mnt/nvme/gta6-source'
ENTRY = 'textures.rpf@2263010'
SRC_DEFAULT = '/mnt/nvme/gta6-source/textures.rpf'
ZLIBPACK = os.path.join(ROOT, 'target/release/rage-formats')

def swizzle4(src, w, h, to_tiles):
    pattern = [(True, 0), (True, 1), (False, 0), (False, 1), (False, 2), (True, 2), (False, 3), (True, 3), (False, 4), (True, 4)]
    lut = []
    for e in range(1024):
        x = y = 0
        for b, (isx, t) in enumerate(pattern):
            if (e >> b) & 1:
                if isx: x |= 1 << t
                else: y |= 1 << t
        lut.append((x, y))
    txn = (w + 31) // 32; tyn = (h + 31) // 32
    out = bytearray(w * h * 4)
    for ty in range(tyn):
        for tx in range(txn):
            tile = (ty * txn + tx) * 1024 * 4
            for e, (lx, ly) in enumerate(lut):
                x = tx * 32 + lx; y = ty * 32 + ly
                if x >= w or y >= h: continue
                lin = (y * w + x) * 4; til = tile + e * 4
                fr, to = (lin, til) if to_tiles else (til, lin)
                out[to:to + 4] = src[fr:fr + 4]
    return bytes(out)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--palette', required=True)
    ap.add_argument('--row', type=int, default=None)
    ap.add_argument('--rows', default=None, help='comma list of rows (same edit on each)')
    ap.add_argument('--copy-row', type=int, default=None)
    ap.add_argument('--rgb', default=None, help='rrggbb ramp for the row')
    ap.add_argument('--preview-dir', default=None, help='write the patched 64x256 palette PNG here')
    ap.add_argument('--zero-rows', default=None, help='A-B or comma list of rows to zero')
    ap.add_argument('--source', default=SRC_DEFAULT)
    ap.add_argument('--out', required=True)
    a = ap.parse_args()
    r = subprocess.run([SIXNG, 'inspect', ENTRY, '--game', GAME, '--work', WORK, '--quiet'], capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit('sixng inspect failed: ' + (r.stderr or r.stdout)[-300:])
    entry = json.loads(r.stdout)['entry']
    streams = entry['streams']  # [sys, gfx0, gfx1, gfx2]
    assert len(streams) == 4, streams
    gfx = streams[1:]
    tex = next((t for t in entry['textures'] if t.get('name') == a.palette), None)
    if tex is None:
        names = [t.get('name') for t in entry['textures'] if str(t.get('name', '')).startswith('ped_tint') or str(t.get('name', '')).startswith('animal_tint')]
        sys.exit(f'no texture {a.palette}; palettes: ' + ', '.join(sorted(n for n in names if n)))
    if tex['width'] != 64 or tex['height'] != 256 or tex['dxgi_format'] != 29:
        sys.exit(f"{a.palette}: expected 64x256 RGBA8, got {tex['width']}x{tex['height']} fmt {tex['dxgi_format']}")
    import zlib
    source = open(a.source, 'rb')
    decs = []
    for off, cs, us in gfx:
        source.seek(off); d = zlib.decompress(source.read(cs)); assert len(d) == us
        decs.append(d)
    g = bytearray(b''.join(decs))
    off = tex['data_off']
    lin = bytearray(swizzle4(g[off:off + 65536], 64, 256, False))
    if a.rows:
        rows = [int(v) for v in a.rows.split(',') if v.strip()]
    elif a.row is not None:
        rows = [a.row]
    else:
        sys.exit('--row or --rows is required')
    if a.copy_row is not None:
        src_row = bytes(lin[a.copy_row * 256:(a.copy_row + 1) * 256])
        for row in rows:
            lin[row * 256:(row + 1) * 256] = src_row
    elif a.rgb:
        rgb = bytes.fromhex(a.rgb)
        for row in rows:
            for x in range(64):
                if x < 2 or x >= 56:
                    px = bytes(lin[row * 256 + x * 4:row * 256 + x * 4 + 4])
                else:
                    t = (x - 2) / 53.0
                    px = bytes(int(round(c * (0.25 + 0.75 * t))) for c in rgb) + b'\xff'
                lin[row * 256 + x * 4:row * 256 + x * 4 + 4] = px
    else:
        sys.exit('one of --copy-row / --rgb is required')
    if a.zero_rows:
        rows = []
        for part in a.zero_rows.split(','):
            if '-' in part:
                lo, hi = map(int, part.split('-')); rows += list(range(lo, hi + 1))
            else:
                rows.append(int(part))
        for row in rows:
            lin[row * 256:(row + 1) * 256] = bytes(256)
    g[off:off + 65536] = swizzle4(lin, 64, 256, True)
    # compress and fit each graphics stream's room
    tmp = tempfile.mkdtemp(prefix='palette-patch-')
    pos = 0; blobs = []
    for i, (off_f, cs, us) in enumerate(gfx):
        part = os.path.join(tmp, f'g{i}.bin'); open(part, 'wb').write(g[pos:pos + us]); pos += us
        r = subprocess.run([ZLIBPACK, 'zlibpack', part, part + '.z'], capture_output=True, text=True)
        if r.returncode != 0:
            sys.exit(r.stderr.strip())
        z = open(part + '.z', 'rb').read()
        if len(z) > cs:
            sys.exit(f'graphics stream {i} recompresses to {len(z)} > room {cs} ({len(z)-cs} over); try --zero-rows')
        blobs.append(z)
    if os.path.exists(a.out):
        os.remove(a.out)
    shutil.copyfile(a.source, a.out)
    with open(a.out, 'r+b') as f:
        for (off_f, cs, us), z in zip(gfx, blobs):
            f.seek(off_f); f.write(z + bytes(cs - len(z)))
    # verify from the written file
    with open(a.out, 'rb') as f:
        check = []
        for off_f, cs, us in gfx:
            f.seek(off_f); check.append(zlib.decompress(f.read(cs)))
    gl = b''.join(check)
    back = swizzle4(gl[off:off + 65536], 64, 256, False)
    # compare to linear (swizzle round-trip is identity)
    assert back == bytes(lin), 'readback mismatch'
    if a.preview_dir:
        os.makedirs(a.preview_dir, exist_ok=True)
        im = Image.frombytes('RGBA', (64, 256), bytes(lin))
        im.save(os.path.join(a.preview_dir, a.palette + '.png'))
    print(f"{a.palette} rows {rows} patched from {a.copy_row if a.copy_row is not None else a.rgb}; "
          f"streams " + ', '.join(f'{len(z)}/{cs}' for (_, cs, _), z in zip(gfx, blobs)) + f'; wrote {a.out}')

if __name__ == '__main__':
    main()
