#!/usr/bin/env python3
"""Extract the game's four hair-lighting lookup tables as half-float WebGL data.

SixNG's `ttpf --float` decodes the graphics texture store's 3D float tables:
  M 32x32x32 RGBA  strand lobes by (sin light, sin view, roughness)
  N 32x64x32 RGBA  azimuth/view-crossing term (32x64 per slice, 32 slices)
  A 256x2   RGBA  reflectance and path length by sin^2(view)
  P 256x32x8 R    per-channel factor (colour, transmission, 1 - g0)
Writes tools/vendor/hair/hair_tables.bin (RGBA16F layouts) and hair_tables.json.
The tables are game data: generated locally, not hand-edited.  Credits: SixNG.
"""
import json, os, struct, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT_DIR = os.path.join(ROOT, 'tools', 'vendor', 'hair')
SIXNG = os.environ.get('SIXNG', os.path.join(ROOT, 'cache/sixng-bin/SixNG-v0.49.0-linux-x64/sixng'))
GAME = os.environ.get('SIXNG_GAME', '/mnt/nvme/gta6-source')
WORK = os.environ.get('SIXNG_WORK', os.path.join(ROOT, 'cache/sixng-work'))
# (name, full hash, w, h, d, channels)
TABLES = [
    ('M', 'a08990fd0ae2b38e', 32, 32, 32, 4),
    ('N', '325a463e5738bef9', 32, 64, 32, 4),
    ('A', 'e928838e4c2cb253', 256, 2, 1, 4),
    ('P', 'fd954c597b21d41c', 256, 32, 8, 1),
]

def to_half_rgba(vals, ch, n):
    out = bytearray(n * 8)
    for i in range(n):
        for c in range(4):
            x = vals[i * ch + c] if c < ch else (1.0 if c == 3 else 0.0)
            struct.pack_into('<e', out, (i * 4 + c) * 2, float(x))
    return bytes(out)

def main():
    os.makedirs(OUT_DIR, exist_ok=True)
    with tempfile.TemporaryDirectory() as td:
        args = [SIXNG, 'ttpf', 'data/ttdb/graphics/ttdb_graphics.ttpf',
                '--hash', ','.join(t[1] for t in TABLES), '--float', '--out', td]
        env = dict(os.environ, SIXNG_GAME=GAME, SIXNG_WORK=WORK)
        r = subprocess.run(args, env=env, capture_output=True, text=True)
        if r.returncode != 0:
            print((r.stderr or r.stdout)[-2000:]); sys.exit(1)
        blob = bytearray(); layers = []
        for name, h, w, hh, d, ch in TABLES:
            n = w * hh * d
            raw = open(os.path.join(td, h + '_m0.f32'), 'rb').read()
            vals = struct.unpack('<%df' % (len(raw) // 4), raw)
            if len(vals) != n * ch:
                raise SystemExit(f'{name}: got {len(vals)} floats, expected {n*ch} for {w}x{hh}x{d}x{ch}')
            lo = min(vals); hi = max(vals)
            enc = to_half_rgba(vals, ch, n)
            layers.append({'name': name, 'hash': h, 'width': w, 'height': hh, 'depth': d, 'channels': ch,
                           'offset': len(blob), 'bytes': len(enc), 'min': lo, 'max': hi})
            blob += enc
            print(f'{name} {w}x{hh}x{d} ch{ch}: range {lo:.4g}..{hi:.4g}, {len(enc)} bytes')
        binp = os.path.join(OUT_DIR, 'hair_tables.bin')
        open(binp, 'wb').write(blob)
        man = {'format': 'RGBA16F little-endian half floats, slices then rows top-down, channels interleaved',
               'source': 'data/ttdb/graphics/ttdb_graphics.ttpf via SixNG 0.49 ttpf --float',
               'bytes': len(blob), 'tables': layers}
        json.dump(man, open(os.path.join(OUT_DIR, 'hair_tables.json'), 'w'), indent=1)
        print('wrote', binp, len(blob), 'bytes')

if __name__ == '__main__':
    main()
