#!/usr/bin/env python3
"""Compare triangle edge lengths of a skinned OBJ against the GLB's bind POSITION (ratio = posed/rest)."""
import json, math, struct, sys

def read_glb(path):
    b = open(path, 'rb').read(); off = 12; j = binb = None
    while off < len(b):
        n, t = struct.unpack_from('<II', b, off); d = b[off+8:off+8+n]; off += 8 + n
        if t == 0x4E4F534A: j = json.loads(d)
        elif t == 0x004E4942: binb = d
    return j, binb

def accessor(j, binb, i):
    a = j['accessors'][i]; bv = j['bufferViews'][a['bufferView']]
    o = bv.get('byteOffset', 0) + a.get('byteOffset', 0); n = a['count']
    comps = {'SCALAR':1,'VEC2':2,'VEC3':3,'VEC4':4}[a['type']]
    fmt = {5121:'B',5123:'H',5125:'I',5126:'f'}[a['componentType']]
    stride = bv.get('byteStride', struct.calcsize(fmt)*comps)
    return [struct.unpack_from('<'+fmt*comps, binb, o+k*stride) for k in range(n)]

def quantile(xs, q):
    s=sorted(xs); return s[min(len(s)-1, int(len(s)*q))]

glb, obj = sys.argv[1], sys.argv[2]
j, binb = read_glb(glb)
prim = j['meshes'][0]['primitives'][0]['attributes']
rest = accessor(j, binb, prim['POSITION'])
idx = [x[0] for x in accessor(j, binb, j['meshes'][0]['primitives'][0]['indices'])]
posed = []
for l in open(obj):
    if l.startswith('v '):
        posed.append(tuple(map(float, l.split()[1:4])))
print('rest', len(rest), 'posed', len(posed), 'indices', len(idx))
ratios = []
for k in range(0, len(idx), 3):
    for a, b in ((idx[k], idx[k+1]), (idx[k+1], idx[k+2]), (idx[k+2], idx[k])):
        r = math.dist(rest[a], rest[b])
        if r < 1e-5: continue
        ratios.append(math.dist(posed[a], posed[b]) / r)
print('n', len(ratios), 'median', round(quantile(ratios, .5),3), 'p95', round(quantile(ratios,.95),3), 'p99', round(quantile(ratios,.99),3), 'max', round(max(ratios),2))
