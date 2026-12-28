#!/usr/bin/env python3
"""Show the worn look of the newest SARC0015 save in the workbench viewer (textured, composed).

    python3 tools/save_view.py [--who lucia|jason] [--model player_story000_00]
        [--parts handoff/tint/ped-parts-player_story000_00.json]
        [--size 1100x900] [--out /tmp/save-look.png] [--window]

Steps: read the ActiveOutfitSlot record's kits -> map them to drawables through SixNG `ped-parts` ->
`sixng outfit <model> --parts <drawables> --obj --tex png` -> split the OBJ by material, convert each
material's colour/normal PNG to `.raw` -> write a scene TSV -> `apps/rage-view --scene ... --y-up`.
"""
import argparse, atexit, glob, json, os, re, shutil, struct, subprocess, sys, tempfile
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOLS = os.path.expanduser('~/code/rage-tools-vi/cache/save-tools')
SIXNG = os.path.expanduser('~/code/rage-tools-vi/cache/sixng-bin/SixNG-v0.49.0-linux-x64/sixng')
WORK = os.path.expanduser('~/code/rage-tools-vi/cache/sixng-work')
GAME = '/mnt/nvme/gta6-source'
VIEWER = os.path.join(ROOT, 'apps/rage-view/target/release/rage-view')
SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves')
sys.path.insert(0, os.path.join(TOOLS, 'GTA-6-Save-decrypt'))

def worn_kits(who, active_only=False, saves=None):
    import gta6_save_tool as S
    dirs = sorted(glob.glob(os.path.join(saves or SAVES, '*', '*', 'SARC0015~*')))
    vers = [(int(re.search(r'/v(\d+)$', d).group(1)), d) for d in glob.glob(os.path.join(dirs[0], 'v*')) if os.path.isfile(os.path.join(d, '0'))]
    ver, vdir = max(vers)
    jsav, body, rep = S.decrypt_save(open(os.path.join(vdir, '0'), 'rb').read())
    t = body.decode('utf-8', 'replace')
    arr = t.find('"$0x32fe6867"'); pj = t.find('"$key":"0x072b3ff4"', arr); pl = t.find('"$key":"0xd058819f"', arr)
    sl = t[pl:] if who == 'lucia' else t[pj:pl]
    act = re.search(r'"\$0x6a7e136d":\{"\$data":"0x([0-9a-f]{8})"', sl).group(1)
    kits = []
    # the worn record plus the look records (face, hair, body): the ped is built from both
    slots_wanted = (act,) if active_only else (act, '3db5f65a', '2750d0b2', '13cbed55', 'a714bf1a')
    for slot in slots_wanted:
        m = re.search(r'"\$key":"0x%s","\$0xfb5bb20d":\[(.*?)\],"\$0x890aca98"' % slot, sl)
        if not m:
            continue
        for r in re.findall(r'"\$0x65121749":\{"\$data":"0x([0-9a-f]{8})"\},"\$0x3eaddcd7":\{"\$data":"0x([0-9a-f]{8})"\}', m.group(1)):
            if r[0] not in kits:
                kits.append(r[0])
    return ver, kits

BODY_SLIDER_CONTROLS = {
    'Butt: shape': 'gcbutt', 'Chest: height': 'gcchestheight', 'Hip: height': 'gchipheight',
    'Chest: lift': 'gccleavage', 'Chest: volume': 'gcbreasts',
    'Thigh: upper width': 'gcweightthigh',
}
# SixNG's rig names the oblique/muffin region `muffin`; bodysliders labels it "obliques".
for _part in ('back', 'belly', 'butt', 'calf', 'chest', 'forearm', 'hip', 'neck', 'obliques',
              'shoulder', 'thigh', 'upper arm'):
    _key = _part.replace(' ', '')
    _rig = 'muffin' if _key == 'obliques' else _key
    BODY_SLIDER_CONTROLS['Weight: ' + _part] = 'gcweight' + _rig
    BODY_SLIDER_CONTROLS['Muscle: ' + _part] = 'gcmuscle' + _rig
BODY_SLIDER_CONTROLS['Muscle: biceps'] = 'gcmusclebiceps'
BODY_SLIDER_CONTROLS['Muscle: triceps'] = 'gcmuscletriceps'
# The three "Other: control <hash>" sliders name their SixNG control by the joaat hash in the label.
BODY_SLIDER_CONTROLS.update({
    'Other: control 2651eb30': 'gcbreastspacing',
    'Other: control 7de8f05d': 'gcbellyround',
    'Other: control b0eae798': 'gcplasticbreasts',
})

def body_shape_arg(kits):
    path = os.path.join(TOOLS, 'save-garage', 'engine', 'bodysliders.json')
    if not os.path.exists(path):
        return ''
    data = json.load(open(path))
    by_kit = {}
    for sl in data.get('sliders', []):
        ctrl = BODY_SLIDER_CONTROLS.get(sl.get('name'))
        if not ctrl:
            continue
        for value, kit in sl.get('opts', []):
            by_kit[kit] = (ctrl, value)
    picked = {}
    for k in kits:
        if k in by_kit:
            ctrl, value = by_kit[k]
            picked[ctrl] = value
    return ','.join(f'{k}={v:g}' for k, v in picked.items())

# Linear RGB skin tones from the game's ped_decorations skin_tones table, keyed by the complexion
# kit in the character's look records (`ped-variations` tag 0d6de047).  The exporter writes raw
# skin textures without the game's complexion tone; multiplying skin diffuse by the tone restores
# the character's warm/healthy skin instead of the pale default (Mandy c9575610, Jason/Bailey
# 93a4f0ef, Vicki efa5445e, Valentina 35076946, Lucia own 6f55c0b9 / b061ee76).
COMPLEXION_TONES = {
    '14e0819e': (0.786317, 0.498730, 0.339061),   # c9575610 Mandy / Shirley / Kat
    '55a08b23': (0.794482, 0.508963, 0.351623),   # 93a4f0ef Jason / Bailey
    '3f39c350': (0.499009, 0.288770, 0.187584),   # efa5445e Vicki
    '69967828': (0.732871, 0.437807, 0.274869),   # 35076946 Valentina
    '10db4714': (0.590000, 0.350000, 0.230000),   # 6f55c0b9 Lucia own
    '6e06857a': (0.620000, 0.380000, 0.250000),   # b061ee76 Lucia alt
}
SKIN_TONE_GAIN = 1.35

def skin_factor_for_kits(kits):
    for k in kits:
        if k in COMPLEXION_TONES:
            return [c * SKIN_TONE_GAIN for c in COMPLEXION_TONES[k]]
    return None

def is_skin_material(mtl):
    base = mtl.split('_shader')[0]
    if 'eyes' in base or 'teeth' in base:
        return False
    return (base.startswith(('head_fr1_', 'head_mr1_', 'hand_fr1_', 'hand_mr1_', 'feet_fr1_', 'feet_mr1_'))
            or '_head_fr1_' in base or '_head_mr1_' in base)

HAIR_COLOURS_PATH = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'hair_colours.json')
_HAIR_COLOURS = None

def hair_colours():
    global _HAIR_COLOURS
    if _HAIR_COLOURS is None:
        try:
            _HAIR_COLOURS = json.load(open(HAIR_COLOURS_PATH)).get('items', {})
        except Exception:
            _HAIR_COLOURS = {}
    return _HAIR_COLOURS

def hair_rgb(name):
    # Prefer the game's own hair-colour swatches (tools/hair_colours.json, keyed by item id) for
    # the named swatch; fall back to a coarse hue class for names not in the Lucia list.
    n = (name or '').lower()
    for v in hair_colours().values():
        if (v.get('name') or '').lower() == n:
            return list(v['rgb'])
    if 'black' in n: return [18, 16, 17]
    if 'pink' in n or 'rose' in n: return [214, 132, 148]
    if 'lilac' in n or 'blue' in n: return [164, 146, 210]
    if 'copper' in n or 'orange' in n or 'red' in n: return [100, 67, 44]
    if 'blonde' in n or 'platinum' in n or 'bleach' in n: return [138, 120, 105]
    if 'ash' in n: return [100, 95, 88]
    if 'brown' in n: return [53, 39, 27]
    return [78, 62, 48]

def hair_stops_for_id(item_id, name=''):
    item = hair_colours().get(item_id)
    if item and item.get('stops'):
        return item['stops']
    rgb = hair_rgb(name)
    return [rgb[:], rgb[:]]

def hair_colour_from_kits(kits):
    try:
        engine = os.path.join(TOOLS, 'save-garage', 'engine')
        if engine not in sys.path:
            sys.path.insert(0, engine)
        import barber
        offer = {o['id']: o['name'] for o in barber.OFFER['lucia'].get('colour', [])}
        for k in kits:
            if k in offer:
                return hair_rgb(offer[k])
    except Exception:
        pass
    return hair_rgb('')

def hair_stops_from_kits(kits):
    try:
        engine = os.path.join(TOOLS, 'save-garage', 'engine')
        if engine not in sys.path:
            sys.path.insert(0, engine)
        import barber
        offer = {o['id']: o['name'] for o in barber.OFFER['lucia'].get('colour', [])}
        for k in kits:
            if k in offer:
                return hair_stops_for_id(k, offer[k])
    except Exception:
        pass
    return hair_stops_for_id('', '')


# --- Game hair strand tables (hair_tables.json, hair_dyes) ------------------------------------
HAIR_SLOTS = ('hair', 'brows', 'lashes', 'beard')
# The game's game-strand ribbons are ~0.25 mm wide, subpixel in the 0.67-scale web ray
# tracer (without the game's TAA/multiple-scatter resolve); widen the drawn ribbon for the
# viewer so the same strands read as hair rather than sparse speckle. Geometry/strand count
# and colours are still the game's tables (10x width is a viewer stand-in, like SixNG's --ribbons).
HAIR_RIBBON_SCALE = 4.0
SLOT_CATEGORY = {'hair': '864b03ae', 'brows': '7c50ad43', 'lashes': '83a664e7', 'beard': '44d2709f'}
SLOT_INDEX = {name: i for i, name in enumerate(HAIR_SLOTS)}
_HAIR_TABLES = None
_HAIR_DYES = None
_LOOK_SETS = {}

def hair_tables():
    """The game's strand colour/parameter tables (cache/sixng-work/index/hair_tables.json,
    written by SixNG from the packs RBF0 databases; None when the cache is absent)."""
    global _HAIR_TABLES
    if _HAIR_TABLES is None:
        try:
            _HAIR_TABLES = json.load(open(os.path.join(WORK, 'index', 'hair_tables.json')))
        except Exception:
            _HAIR_TABLES = {}
    return _HAIR_TABLES

def hair_dyes():
    """Barber hair-colour item id -> (category, colour set hash) from shops_v1.json `hair_dyes`."""
    global _HAIR_DYES
    if _HAIR_DYES is None:
        _HAIR_DYES = {}
        try:
            j = json.load(open(os.path.join(WORK, 'index', 'shops_v1.json')))
            for d in j.get('hair_dyes', []):
                if d.get('id') and d.get('colour_set'):
                    _HAIR_DYES[d['id']] = (d.get('category', ''), d['colour_set'])
        except Exception:
            pass
    return _HAIR_DYES

def look_strand_colours(model):
    """The default outfit's strand colour sets by slot category (`strand_colours` from ped-look)."""
    if model in _LOOK_SETS:
        return _LOOK_SETS[model]
    cache = os.path.join(ROOT, 'cache', 'save-view-hair', f'look-colours-{model}.json')
    out = {}
    try:
        out = json.load(open(cache))
    except Exception:
        pass
    if not out:
        try:
            r = subprocess.run([SIXNG, 'ped-look', model, '--game', GAME, '--work', WORK, '--quiet'],
                               capture_output=True, text=True)
            txt = r.stdout or ''
            j = json.loads(txt[txt.find('{'):])
            look = j.get('look', j)
            outfit = (look.get('outfits') or [{}])[0]
            out = {a: b for a, b in outfit.get('strand_colours', [])}
            os.makedirs(os.path.dirname(cache), exist_ok=True)
            json.dump(out, open(cache, 'w'))
        except Exception:
            out = {}
    _LOOK_SETS[model] = out
    return out

def hair_colour_sets(model, kits, story_default):
    """Resolve the five slot colour-set hashes for this look (barber dye kits override hair/beard)."""
    defaults = look_strand_colours(model)
    sets = {slot: defaults.get(cat, '') for slot, cat in SLOT_CATEGORY.items()}
    if not story_default:
        dyes = hair_dyes()
        for k in kits:
            if k in dyes:
                cat, cs = dyes[k]
                if cat == '864b03ae':
                    sets['hair'] = cs
                elif cat == '44d2709f':
                    sets['beard'] = cs
    return sets

def _curve10(c, x):
    """Evaluate a 10-point (x, y) cubic-Bezier curve at x, as the game's ramp curve does."""
    x = max(0.0, min(1.0, x))
    def bez(a, b, d, e, t):
        u = 1.0 - t
        return u*u*u*a + 3*u*u*t*b + 3*u*t*t*d + t*t*t*e
    for s in range(3):
        p0, p1, p2, p3 = c[3*s], c[3*s+1], c[3*s+2], c[3*s+3]
        if x > p3[0] and s < 2 and c[3*s+6][0] > p3[0]:
            continue
        lo, hi = 0.0, 1.0
        for _ in range(24):
            m = 0.5 * (lo + hi)
            if bez(p0[0], p1[0], p2[0], p3[0], m) < x: lo = m
            else: hi = m
        return bez(p0[1], p1[1], p2[1], p3[1], 0.5 * (lo + hi))
    return c[9][1]

def colour_ramp_at(ramp, t):
    """sRGB 0..1 of a hair_tables colour ramp at t (0 root, 1 tip)."""
    v = max(0.0, min(1.0, _curve10(ramp['curve'], t)))
    stops = ramp['colours']
    w = [max(0.0, min(1.0, 3.0*v)), max(0.0, min(1.0, 3.0*v - 1.0)), max(0.0, min(1.0, 3.0*v - 2.0))]
    rgb = []
    for c in range(3):
        def g(i):
            return max(0.0, float(stops[i][c])) ** 2.4
        x = g(0) + (g(1) - g(0)) * w[0]
        x = x + (g(2) - x) * w[1]
        x = x + (g(3) - x) * w[2]
        rgb.append(max(0.0, x) ** (1.0 / 2.4))
    return rgb

def hair_palette_raw(slot_sets, fallback_stops, out, height=64):
    """16 x 64 RGBA sRGB palette: column = slot*4 + variant (hair/brows/lashes/beard, 0..3),
    row = root (top) -> tip (bottom). Uses the game's colour sets when hair_tables has them."""
    tables = hair_tables()
    csets = tables.get('colour_sets') or {}
    ramps_tab = tables.get('colour_ramps') or {}
    byhash = {}
    for name, cs in csets.items():
        byhash[cs.get('hash')] = cs
    stops = fallback_stops or [[96, 62, 40], [96, 62, 40]]
    rows = []
    for y in range(height):
        t = y / max(1, height - 1)
        # fallback gradient from the legacy 16-stop swatch
        ft = t * (len(stops) - 1)
        fi = min(int(ft), len(stops) - 2) if len(stops) > 1 else 0
        ff = ft - fi if len(stops) > 1 else 0.0
        a, b = stops[fi], stops[min(fi + 1, len(stops) - 1)]
        fb = [(a[c] + (b[c] - a[c]) * ff) / 255.0 for c in range(3)]
        for slot in HAIR_SLOTS:
            cs = byhash.get(slot_sets.get(slot) or '')
            ramps = []
            if cs:
                for rname in cs.get('colours', []):
                    r = ramps_tab.get(rname)
                    ramps.append(r)
            if len(ramps) == 4 and all(ramps):
                for v in range(4):
                    rgb = colour_ramp_at(ramps[v], t)
                    rows.extend((max(0, min(255, round(x * 255))) for x in rgb))
                    rows.append(255)
            else:
                for _ in range(4):
                    rows.extend((max(0, min(255, round(x * 255))) for x in fb))
                    rows.append(255)
    with open(out, 'wb') as f:
        f.write(struct.pack('<II', 16, height))
        f.write(bytes(rows))
    return out

def hair_glb_meta(glb_path):
    """Per-slot colour/param sets from a SixNG curve hair GLB's mesh extras."""
    out = {}
    try:
        b = open(glb_path, 'rb').read()
        at = 12; doc = None
        while at + 8 <= len(b):
            n, t = struct.unpack_from('<II', b, at); data = b[at + 8:at + 8 + n]; at += 8 + n + ((-n) % 4)
            if t == 0x4E4F534A:
                doc = json.loads(data); break
        if not doc:
            return out
        for mesh in doc.get('meshes', []):
            ex = mesh.get('extras') or {}
            if ex.get('guides'):
                continue
            slot = ex.get('slot') or 'hair'
            item = out.setdefault(slot, {'colour_set': ex.get('colour_set'), 'param_set': ex.get('param_set'),
                                         'placeholder': ex.get('placeholder'), 'strands': 0, 'written': 0})
            item['strands'] = item.get('strands', 0) + int(ex.get('strands') or 0)
            item['written'] = item.get('written', 0) + int(ex.get('written') or 0)
            item['colour_set'] = item.get('colour_set') or ex.get('colour_set')
            item['param_set'] = item.get('param_set') or ex.get('param_set')
    except Exception:
        pass
    return out

def hair_glb_to_obj(glb_path, out_obj):
    """Turn SixNG's curve hair GLB (strands as LINES with POSITION, `_WIDTH`, `_VARIANT`,
    root UV and per-mesh extras `points_per_strand`/`slot`/`share`) into ribbon triangles for
    the scene OBJ. Width comes from `_WIDTH` through the same density-aware formula SixNG's
    ribbon exporter uses; UV u selects the strand variant column in the 16-column palette
    (slot*4 + _VARIANT), v runs root->tip in OBJ bottom-left convention (1 - t). Returns True
    when triangles were written. The curve GLB carries true per-strand variants even when the
    colour set has duplicate ramps, so this cached OBJ stays valid across hair colours."""
    b = open(glb_path, 'rb').read()
    if len(b) < 20 or b[:4] != b'glTF':
        return False
    at = 12; doc = None; binary = None
    while at + 8 <= len(b):
        n, t = struct.unpack_from('<II', b, at); data = b[at + 8:at + 8 + n]; at += 8 + n + ((-n) % 4)
        if t == 0x4E4F534A: doc = json.loads(data)
        elif t == 0x004E4942: binary = data
    if not doc or binary is None:
        return False
    def accessor(i):
        if i is None:
            return []
        a = doc['accessors'][i]
        if 'bufferView' not in a:
            return []
        bv = doc['bufferViews'][a['bufferView']]
        o = bv.get('byteOffset', 0) + (a.get('byteOffset') or 0)
        n = a['count']; comps = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4}[a['type']]
        fmt = {5121: 'B', 5123: 'H', 5125: 'I', 5126: 'f'}[a['componentType']]
        sz = struct.calcsize(fmt) * comps
        stride = bv.get('byteStride', sz)
        scale = (1.0 / 255.0 if fmt == 'B' else 1.0 / 65535.0) if a.get('normalized') else 1.0
        out = []
        for k in range(n):
            vals = struct.unpack_from('<' + fmt * comps, binary, o + k * stride)
            out.append(tuple(x * scale for x in vals) if scale != 1.0 else vals)
        return out
    verts = []; uvs = []; norms = []; faces = []
    def norm(v):
        l = (v[0]*v[0] + v[1]*v[1] + v[2]*v[2]) ** 0.5
        return (v[0]/l, v[1]/l, v[2]/l) if l > 1e-12 else (0.0, 0.0, 1.0)
    def cross(a, c):
        return (a[1]*c[2] - a[2]*c[1], a[2]*c[0] - a[0]*c[2], a[0]*c[1] - a[1]*c[0])
    def dot(a, c):
        return a[0]*c[0] + a[1]*c[1] + a[2]*c[2]
    for mesh in doc.get('meshes', []):
        ex = mesh.get('extras') or {}
        if ex.get('guides'):
            continue
        slot = ex.get('slot') or 'hair'
        slot_idx = SLOT_INDEX.get(slot, 0)
        k = int(ex.get('points_per_strand') or 0)
        if k < 2:
            continue
        share = max(0.02, float(ex.get('share') or 1.0))
        density_boost = max(1.0, min(4.5, (1.0 / share) ** 0.5))
        for prim in mesh.get('primitives', []):
            pa = prim['attributes'].get('POSITION')
            if pa is None:
                continue
            pts_all = accessor(pa)
            npts = len(pts_all)
            n = npts // k
            if n <= 0:
                continue
            widths = accessor(prim['attributes'].get('_WIDTH')) if prim['attributes'].get('_WIDTH') is not None else []
            variants = accessor(prim['attributes'].get('_VARIANT')) if prim['attributes'].get('_VARIANT') is not None else []
            # root centroid for consistent ribbon orientation and the surface normal at each root
            cx = sum(pts_all[s*k][0] for s in range(n)) / n
            cy = sum(pts_all[s*k][1] for s in range(n)) / n
            cz = sum(pts_all[s*k][2] for s in range(n)) / n
            for s in range(n):
                root = pts_all[s*k]
                root_n = norm((root[0]-cx, root[1]-cy, root[2]-cz))
                variant = int(round(variants[s*k][0])) & 3 if variants else 0
                ucol = (slot_idx * 4 + variant + 0.5) / 16.0
                strand_len = 0.0
                for j in range(1, k):
                    a = pts_all[s*k + j - 1]; c = pts_all[s*k + j]
                    strand_len += ((a[0]-c[0])**2 + (a[1]-c[1])**2 + (a[2]-c[2])**2) ** 0.5
                len_floor = max(strand_len * 0.06, 0.00018)
                len_cap = min(max(strand_len * 0.10, 0.00035), 0.0045)
                base = len(verts)
                prev_side = None
                for j in range(k):
                    pi = s*k + j
                    p = pts_all[pi]
                    t = j / (k - 1)
                    if j == 0:
                        nxt = pts_all[pi + 1]
                        d = (nxt[0]-p[0], nxt[1]-p[1], nxt[2]-p[2])
                    elif j + 1 == k:
                        prev = pts_all[pi - 1]
                        d = (p[0]-prev[0], p[1]-prev[1], p[2]-prev[2])
                    else:
                        prev = pts_all[pi - 1]; nxt = pts_all[pi + 1]
                        d = (nxt[0]-prev[0], nxt[1]-prev[1], nxt[2]-prev[2])
                    dl = (d[0]*d[0] + d[1]*d[1] + d[2]*d[2]) ** 0.5
                    dr = (d[0]/dl, d[1]/dl, d[2]/dl) if dl > 1e-6 else (0.0, 0.0, 1.0)
                    if prev_side is not None:
                        proj = dot(prev_side, dr)
                        side = (prev_side[0]-dr[0]*proj, prev_side[1]-dr[1]*proj, prev_side[2]-dr[2]*proj)
                    else:
                        rad = (root[0]-cx, root[1]-cy, root[2]-cz)
                        side = cross(dr, rad)
                        if dot(side, side) <= 1e-10:
                            alt = (1.0, 0.0, 0.0) if abs(dr[0]) < 0.85 else (0.0, 1.0, 0.0)
                            side = cross(dr, alt)
                    if dot(side, side) <= 1e-12:
                        alt = (1.0, 0.0, 0.0) if abs(dr[0]) < 0.85 else (0.0, 1.0, 0.0)
                        side = cross(dr, alt)
                    side = norm(side)
                    prev_side = side
                    nrm = norm(cross(side, dr))
                    taper = 1.0 - 0.72 * t
                    pt_w = widths[pi][0] if pi < len(widths) else 0.0006
                    base_hw = max(pt_w * 0.5, 0.00055)
                    base_hw = min(base_hw, len_floor)
                    hw = min(base_hw * density_boost * taper, len_cap) * HAIR_RIBBON_SCALE
                    lp = (p[0] - side[0]*hw, p[1] - side[1]*hw, p[2] - side[2]*hw)
                    rp = (p[0] + side[0]*hw, p[1] + side[1]*hw, p[2] + side[2]*hw)
                    verts.append(lp); verts.append(rp)
                    # root surface normal (the game's parameter/root normal): smooth head-side lighting
                    norms.append(root_n); norms.append(root_n)
                    # OBJ V is bottom-left: GLB t (root 0) becomes OBJ v = 1 - t
                    uvs.append((ucol, 1.0 - t)); uvs.append((ucol, 1.0 - t))
                for j in range(k - 1):
                    a = base + 2*j; b2 = a + 1; c2 = a + 2; d2 = a + 3
                    faces.append((a+1, b2+1, c2+1))
                    faces.append((b2+1, d2+1, c2+1))
    if not verts or not faces:
        return False
    with open(out_obj, 'w') as f:
        for v in verts:
            f.write(f'v {v[0]:.6f} {v[1]:.6f} {v[2]:.6f}\n')
        for uv in uvs:
            f.write(f'vt {uv[0]:.6f} {uv[1]:.6f}\n')
        for n in norms:
            f.write(f'vn {n[0]:.6f} {n[1]:.6f} {n[2]:.6f}\n')
        for a, b_, c in faces:
            f.write(f'f {a}/{a}/{a} {b_}/{b_}/{b_} {c}/{c}/{c}\n')
    return True

def solid_raw(rgb, out):
    with open(out, 'wb') as f:
        f.write(struct.pack('<II', 4, 4))
        f.write(bytes(rgb[:3] + [255]) * 16)
    return out

def gradient_raw(stops, out, height=64, width=4):
    """Vertical sRGB gradient raw (root/top at v=0 -> tip/bottom at v=1) for hair swatches."""
    if not stops:
        stops = [[96, 62, 40], [96, 62, 40]]
    rows = []
    for y in range(height):
        t = (y / max(1, height - 1)) * (len(stops) - 1)
        i = min(int(t), len(stops) - 2) if len(stops) > 1 else 0
        f = t - i if len(stops) > 1 else 0.0
        a = stops[i]; b = stops[min(i + 1, len(stops) - 1)]
        rgb = [max(0, min(255, round(a[k] + (b[k] - a[k]) * f))) for k in range(3)]
        rows.extend((rgb + [255]) * width)
    with open(out, 'wb') as f:
        f.write(struct.pack('<II', width, height))
        f.write(bytes(rows))
    return out



def compact_glb(path):
    """Drop unreferenced bufferViews from a SixNG animation GLB and compact its binary buffer.
    SixNG writes many extra bufferViews that no accessor references (the FiveM/export sidecars);
    the clip itself only needs the referenced accessors, so this shrinks a clip GLB ~4x and makes
    per-clip browser caching practical. Returns the new binary buffer length (0 if not a GLB)."""
    import struct
    try:
        b = open(path, 'rb').read()
        if len(b) < 20 or b[:4] != b'glTF':
            return 0
        version, total = struct.unpack_from('<II', b, 4)
        off = 12; jchunk = None; bchunk = b''
        while off + 8 <= min(total, len(b)):
            n, t = struct.unpack_from('<II', b, off)
            data = b[off + 8:off + 8 + n]
            if t == 0x4E4F534A: jchunk = data
            elif t == 0x004E4942: bchunk = data
            off += 8 + n + ((-n) % 4)
        if jchunk is None or not bchunk:
            return 0
        j = json.loads(jchunk)
        # Animation playback does not use the meta/facial morph shape keys SixNG bundles into
        # every skinned mesh; drop those targets (and their sparse accessors) before compaction.
        for mesh in j.get('meshes', []):
            for prim in mesh.get('primitives', []):
                prim.pop('targets', None)
        for node in j.get('nodes', []):
            node.pop('weights', None)
        used_acc = set()
        for mesh in j.get('meshes', []):
            for prim in mesh.get('primitives', []):
                for v in (prim.get('attributes') or {}).values():
                    if isinstance(v, int): used_acc.add(v)
                if isinstance(prim.get('indices'), int): used_acc.add(prim['indices'])
        for skin in j.get('skins', []):
            if isinstance(skin.get('inverseBindMatrices'), int): used_acc.add(skin['inverseBindMatrices'])
        for anim in j.get('animations', []):
            for smp in anim.get('samplers', []):
                if isinstance(smp.get('input'), int): used_acc.add(smp['input'])
                if isinstance(smp.get('output'), int): used_acc.add(smp['output'])
        accs = j.get('accessors', [])
        if used_acc and len(used_acc) < len(accs):
            order = sorted(i for i in used_acc if 0 <= i < len(accs))
            amap = {old: new for new, old in enumerate(order)}
            j['accessors'] = [accs[i] for i in order]
            for mesh in j.get('meshes', []):
                for prim in mesh.get('primitives', []):
                    if isinstance(prim.get('attributes'), dict):
                        prim['attributes'] = {k: amap.get(v, v) for k, v in prim['attributes'].items()}
                    if isinstance(prim.get('indices'), int):
                        prim['indices'] = amap.get(prim['indices'], prim['indices'])
            for skin in j.get('skins', []):
                if isinstance(skin.get('inverseBindMatrices'), int):
                    skin['inverseBindMatrices'] = amap.get(skin['inverseBindMatrices'], skin['inverseBindMatrices'])
            for anim in j.get('animations', []):
                for smp in anim.get('samplers', []):
                    if isinstance(smp.get('input'), int): smp['input'] = amap.get(smp['input'], smp['input'])
                    if isinstance(smp.get('output'), int): smp['output'] = amap.get(smp['output'], smp['output'])
        used = set()
        def walk(x):
            if isinstance(x, dict):
                if isinstance(x.get('bufferView'), int):
                    used.add(x['bufferView'])
                for v in x.values(): walk(v)
            elif isinstance(x, list):
                for v in x: walk(v)
        walk(j)
        bvs = j.get('bufferViews', [])
        if not used or len(used) == len(bvs):
            return len(bchunk)
        mapping = {}; new_bvs = []; chunks = []; cur = 0
        for old in sorted(used):
            if old < 0 or old >= len(bvs):
                continue
            bv = dict(bvs[old])
            start = int(bv.get('byteOffset', 0)); length = int(bv.get('byteLength', 0))
            pad = (-cur) % 4
            if pad:
                chunks.append(b'\0' * pad); cur += pad
            new_bv = dict(bv); new_bv['byteOffset'] = cur
            mapping[old] = len(new_bvs); new_bvs.append(new_bv)
            chunks.append(bchunk[start:start + length]); cur += length
        newbin = b''.join(chunks)
        def remap(x):
            if isinstance(x, dict):
                if isinstance(x.get('bufferView'), int):
                    x['bufferView'] = mapping.get(x['bufferView'], x['bufferView'])
                for v in x.values(): remap(v)
            elif isinstance(x, list):
                for v in x: remap(v)
        remap(j)
        j['bufferViews'] = new_bvs
        if j.get('buffers'):
            j['buffers'][0]['byteLength'] = len(newbin)
        else:
            j['buffers'] = [{'byteLength': len(newbin)}]
        js = json.dumps(j, separators=(',', ':')).encode()
        js += b' ' * ((-len(js)) % 4)
        out = bytearray(struct.pack('<4sII', b'glTF', 2, 0))
        out += struct.pack('<II', len(js), 0x4E4F534A) + js
        out += struct.pack('<II', len(newbin), 0x004E4942) + newbin + b'\0' * ((-len(newbin)) % 4)
        struct.pack_into('<I', out, 8, len(out))
        open(path, 'wb').write(out)
        return len(newbin)
    except Exception as e:
        print('compact_glb skipped:', e)
        return 0

def apply_skin_tone_png(path, factor):
    """Multiply an exported PNG's skin albedo by the look's complexion tone (linear RGB)."""
    import os
    from PIL import Image
    st = os.stat(path)
    key = os.path.abspath(path)
    marker = os.path.join(os.path.dirname(key), '.skin_tone.json')
    try:
        done = json.load(open(marker))
    except Exception:
        done = {}
    prev = done.get(key) or {}
    if prev.get('mtime_ns') == st.st_mtime_ns and prev.get('size') == st.st_size and prev.get('factor') == list(factor):
        return
    im = Image.open(path).convert('RGBA')
    r, g, b, a = im.split()
    chans = []
    for band, f in zip((r, g, b), factor):
        lut = [max(0, min(255, round((((v / 255.0) ** 2.2) * f) ** (1.0 / 2.2) * 255))) for v in range(256)]
        chans.append(band.point(lut))
    im = Image.merge('RGBA', (chans[0], chans[1], chans[2], a))
    im.save(path)
    st2 = os.stat(key)
    done[key] = {'mtime_ns': st2.st_mtime_ns, 'size': st2.st_size, 'factor': list(factor)}
    try:
        open(marker, 'w').write(json.dumps(done, separators=(',', ':')))
    except Exception:
        pass

def tone_anim_skin_textures(anim_glb, factor):
    """Apply the look's skin tone to the external PNGs of skin materials in an animated GLB."""
    import struct
    try:
        b = open(anim_glb, 'rb').read()
        if b[:4] != b'glTF':
            return 0
        jlen, jtype = struct.unpack_from('<II', b, 12)
        j = json.loads(b[20:20 + jlen])
        base = os.path.dirname(os.path.abspath(anim_glb))
        uris = set()
        for m in j.get('materials', []):
            if not is_skin_material(m.get('name', '')):
                continue
            pbr = m.get('pbrMetallicRoughness') or {}
            bt = pbr.get('baseColorTexture')
            if not bt:
                continue
            tex = j.get('textures', [])[bt.get('index', 0)]
            src = tex.get('source')
            if src is None:
                continue
            uri = j.get('images', [])[src].get('uri', '')
            if uri and not uri.startswith(('data:', 'http:', '/')):
                uris.add(os.path.join(base, uri))
        for path in sorted(uris):
            if os.path.exists(path):
                apply_skin_tone_png(path, factor)
        return len(uris)
    except Exception as e:
        print('skin tone animation textures failed:', e)
        return 0

def png_to_raw(path, out, factor=None):
    import struct
    im = Image.open(path).convert('RGBA')
    if factor:
        r, g, b, a = im.split()
        chans = []
        for band, f in zip((r, g, b), factor):
            lut = [max(0, min(255, round((((v / 255.0) ** 2.2) * f) ** (1.0 / 2.2) * 255))) for v in range(256)]
            chans.append(band.point(lut))
        im = Image.merge('RGBA', (chans[0], chans[1], chans[2], a))
    with open(out, 'wb') as f:
        f.write(struct.pack('<II', im.width, im.height))
        f.write(im.tobytes())
    return out

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    ap.add_argument('--model', default='player_story000_00')
    ap.add_argument('--parts', default=os.path.join(ROOT, 'handoff/tint/ped-parts-player_story000_00.json'))
    ap.add_argument('--size', default='1100x900')
    ap.add_argument('--out', default='/tmp/save-look.png')
    ap.add_argument('--window', action='store_true')
    ap.add_argument('--palettes', default=os.path.join(ROOT, 'handoff/tint/palettes'))
    ap.add_argument('--renderer', default='ray', choices=('ray', 'raster'))
    ap.add_argument('--bounces', type=int, default=1)
    ap.add_argument('--shadows', default='on')
    ap.add_argument('--spp', type=int, default=1)
    ap.add_argument('--fps-cap', dest='fps_cap', type=int, default=0)
    ap.add_argument('--work-dir', dest='work_dir', default='')
    ap.add_argument('--exclude-slots', dest='exclude_slots', default='',
                    help='comma list of ped-parts slots/items whose worn kits to leave out (audit base look)')
    ap.add_argument('--no-hair', dest='no_hair', action='store_true', help='skip strand hair (audit base look)')
    ap.add_argument('--story-default', dest='story_default', action='store_true',
                    help='render SixNG\'s default original-story look for the model instead of the save')
    ap.add_argument('--anim-glb', dest='anim_glb', default='',
                    help='also export a skinned animated GLB for the look with the clips in tools/anim_clips.json')
    ap.add_argument('--anim-clips', dest='anim_clips',
                    default=os.path.join(os.path.dirname(os.path.abspath(__file__)), 'anim_clips.json'),
                    help='clip table JSON (default female/Lucia clips; Jason uses anim_clips_jason.json)')
    ap.add_argument('--anim-clip', dest='anim_clip', action='append', default=[],
                    help='export this clip spec directly (repeatable; overrides --anim-clips for a single-clip GLB)')
    ap.add_argument('--anim-only', dest='anim_only', action='store_true',
                    help='export only the animated GLB (with --anim-glb) and skip the static render')
    ap.add_argument('--saves', default=SAVES, help='save root (default the VIctory saves)')
    ap.add_argument('--web-glb', dest='web_glb', default='', help='also write a self-contained GLB for the web 3D viewer')
    a = ap.parse_args()
    if a.story_default:
        ver, kits = 0, []
        body_shape = ''
        print('look: original story default (SixNG default outfit, story hair colour b9691420)')
    else:
        ver, kits = worn_kits(a.who, saves=a.saves)
        # Body-slider kits in the worn/look records -> SixNG --body-shape controls.
        body_shape = body_shape_arg(kits)
        if body_shape:
            print('body shape:', body_shape)
    pj = json.load(open(a.parts))
    pj = pj.get('set', pj)
    idx = {}
    drawable_tint = {}
    item_slot = {}
    hair_style_by_kit = {}
    for part in pj['parts']:
        for v in part.get('variants', []):
            idx[v['item']] = part['drawable']
            item_slot[v['item']] = part.get('slot', '')
            if part.get('slot') == 'hair':
                hair_style_by_kit.setdefault(v['item'], part['drawable'])
            t = v.get('tint') or {}
            if t.get('palette_name') and t.get('rows'):
                drawable_tint.setdefault(part['drawable'], (t['palette_name'], t['rows']))
    shop_drawable = {}
    hair_style = None
    shop_path = os.path.join(WORK, 'index', 'shops_v1.json')
    if os.path.exists(shop_path):
        try:
            for it in json.load(open(shop_path)).get('items', []):
                if it.get('id') and it.get('drawable'):
                    shop_drawable.setdefault(it['id'], it['drawable'])
                if it.get('slot') == 'Hair' and it.get('drawable'):
                    hair_style_by_kit[it['id']] = it['drawable']
        except Exception:
            pass
    skin_factor = skin_factor_for_kits(kits)
    if skin_factor is None and a.story_default:
        # Story-default path has no save kits: use the model's default complexion tone.
        if a.model in ('cs_mandy', 'cs_shirley_baker'):
            skin_factor = [c * SKIN_TONE_GAIN for c in COMPLEXION_TONES['14e0819e']]
        elif a.model in ('player_story000_01', 'cs_hotel_widow'):
            # Celine's hotel_widow base look carries the 55a08b23 complexion kit.
            skin_factor = [c * SKIN_TONE_GAIN for c in COMPLEXION_TONES['55a08b23']]
        elif a.model == 'player_story000_00':
            skin_factor = [c * SKIN_TONE_GAIN for c in COMPLEXION_TONES['10db4714']]
    drawables = []
    kit_tint = {}
    kit_tint_spec = {}
    excluded_slots = {x.strip() for x in a.exclude_slots.split(',') if x.strip()}
    for k in ([] if a.story_default else kits):
        if item_slot.get(k) in excluded_slots:
            print(f'kit {k}: excluded by slot {item_slot.get(k)}')
            continue
        if item_slot.get(k) in ('hair', 'brows', 'lashes', 'beard', 'body hair'):
            # SixNG writes these grooms as strand hair (and a placeholder triangle in --parts);
            # the solid outfit must not include the placeholder.
            continue
        d = idx.get(k) or shop_drawable.get(k)
        if d and d not in drawables:
            drawables.append(d)
        d = idx.get(k)
        if d:
            pj_parts = pj['parts']
            for part in pj_parts:
                if part['drawable'] != d: continue
                for v in part.get('variants', []):
                    if v['item'] == k:
                        t = v.get('tint') or {}
                        if t.get('palette_name') and t.get('rows'):
                            kit_tint[d] = (t['palette_name'], t['rows'])
                        if t.get('palette') and t.get('rows'):
                            kit_tint_spec[d] = t.get('spec') or f"{t['palette']}:{'.'.join(str(x) for x in t['rows'])}"
        elif not d:
            print(f'kit {k}: not in ped-parts')
    for k in ([] if a.story_default else kits):
        if k in hair_style_by_kit:
            hair_style = hair_style_by_kit[k]
            break
    if a.story_default:
        hair_style = 'story_default'
    print(f'v{ver}: {len(kits)} kits -> {len(drawables)} drawables')
    if skin_factor:
        print('skin tone:', ','.join(f'{c:.3f}' for c in skin_factor))
    if a.anim_glb:
        anim_cmd = [SIXNG, 'outfit', a.model, '--game', GAME, '--work', WORK, '--no-hair-under']
        if a.story_default:
            anim_cmd += ['--look', '0']
        else:
            anim_cmd += ['--parts', ','.join(drawables)]
            tint_args = [f'{d}={kit_tint_spec[d]}' for d in drawables if d in kit_tint_spec]
            if tint_args:
                anim_cmd += ['--tint', ','.join(tint_args)]
            if body_shape:
                anim_cmd += ['--body-shape', body_shape, '--rig', 'helpers']
        if a.anim_clip:
            clips = [{'label': c, 'clip': c} for c in a.anim_clip]
        else:
            clips = json.load(open(a.anim_clips))
        for c in clips:
            anim_cmd += ['--clip', c['clip']]
        anim_cmd += ['--tex', 'png', '--quiet', '-o', a.anim_glb]
        anim_dir = os.path.dirname(os.path.abspath(a.anim_glb))
        if anim_dir:
            os.makedirs(anim_dir, exist_ok=True)
        r = subprocess.run(anim_cmd, capture_output=True, text=True)
        if r.returncode != 0:
            sys.exit('sixng animated outfit failed: ' + (r.stderr or r.stdout)[-500:])
        compact_glb(a.anim_glb)
        print(f'animated glb: {a.anim_glb} ({len(clips)} clips)')
        if skin_factor:
            n_toned = tone_anim_skin_textures(a.anim_glb, skin_factor)
            if n_toned:
                print(f'animation skin tone: {n_toned} texture(s)')
        if a.anim_only:
            return
    if a.work_dir:
        work = a.work_dir
        os.makedirs(work, exist_ok=True)
    else:
        work = tempfile.mkdtemp(prefix='save-view-')
        # ~500 MB per render (textures/OBJs); the work dir is scratch unless the caller pinned one.
        atexit.register(shutil.rmtree, work, True)
    glb = os.path.join(work, 'look.glb')
    cmd = [SIXNG, 'outfit', a.model, '--game', GAME, '--work', WORK,
           '-o', glb, '--obj', '--tex', 'png', '--no-hair-under', '--quiet']
    if a.story_default:
        cmd[5:5] = ['--look', '0']
    else:
        cmd[5:5] = ['--parts', ','.join(drawables)]
    if body_shape:
        # `--rig native` keeps the body-shape pose in joint nodes only; the OBJ export then stays in
        # bind pose. `--rig helpers` bakes the active body-shape deformation into the rest geometry
        # (preserving SKEL/MH/RB/FB + active GM helpers), so the preview shows the dialled shape.
        cmd += ['--body-shape', body_shape, '--rig', 'helpers']

    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit('sixng outfit failed: ' + (r.stderr or r.stdout)[-500:])
    obj_path = os.path.join(work, 'look.obj')
    mtl_path = os.path.join(work, 'look.mtl')
    # materials
    mats = {}
    if os.path.exists(mtl_path):
        cur = None
        for line in open(mtl_path, errors='ignore'):
            p = line.split()
            if not p: continue
            if p[0] == 'newmtl': cur = p[1]; mats[cur] = {}
            elif cur and p[0] in ('map_Kd', 'map_Bump', 'Kd'):
                mats[cur][p[0]] = ' '.join(p[1:])
    V = []; VT = []; VN = []
    groups = {}   # mtl -> faces list
    cur = ''
    for line in open(obj_path, errors='ignore'):
        p = line.split()
        if not p: continue
        if p[0] == 'v': V.append(' '.join(p[1:]))
        elif p[0] == 'vt': VT.append(' '.join(p[1:]))
        elif p[0] == 'vn': VN.append(' '.join(p[1:]))
        elif p[0] == 'usemtl': cur = p[1]
        elif p[0] == 'f': groups.setdefault(cur, []).append(' '.join(p[1:]))
    # scene
    lines = []
    for i, (mtl, faces) in enumerate(sorted(groups.items())):
        m = mats.get(mtl, {})
        obj_out = os.path.join(work, f'part{i}.obj')
        with open(obj_out, 'w') as f:
            for v in V: f.write('v ' + v + '\n')
            for t in VT: f.write('vt ' + t + '\n')
            for n in VN: f.write('vn ' + n + '\n')
            for fc in faces: f.write('f ' + fc + '\n')
        albedo = ''; normal = ''; palette = ''; rows = ''
        kd = m.get('map_Kd') or m.get('Kd', '').strip()
        # the material name starts with the drawable name: find its tint (palette name + rows)
        drawable_here = next((d for d in drawables if mtl.startswith(d)), None)
        is_mask = '_g_tint_' in (kd or '')
        if os.environ.get('SAVE_VIEW_DEBUG'):
            print('MAT', mtl, 'kd=', kd, 'is_mask=', is_mask, 'tint=', kit_tint.get(drawable_here))
        if kd:
            png = os.path.join(os.path.dirname(obj_path), kd) if not os.path.isabs(kd) else kd
            if os.path.exists(png):
                factor = skin_factor if is_skin_material(mtl) else None
                albedo = png_to_raw(png, os.path.join(work, f'part{i}-albedo.raw'), factor)
                if is_mask and drawable_here in kit_tint:
                    palette, rws = kit_tint[drawable_here]
                    rows = f'{rws[0]},{rws[1]},{rws[2]}'
        bump = m.get('map_Bump', '')
        if bump:
            png = os.path.join(os.path.dirname(obj_path), bump) if not os.path.isabs(bump) else bump
            if os.path.exists(png):
                normal = png_to_raw(png, os.path.join(work, f'part{i}-normal.raw'))
        lines.append('\t'.join([obj_out, albedo, normal, palette, rows, '0']))
    if hair_style and not a.no_hair:
        cache_dir = os.path.join(ROOT, 'cache', 'save-view-hair')
        os.makedirs(cache_dir, exist_ok=True)
        safe_style = re.sub(r'[^A-Za-z0-9_.-]+', '_', hair_style)
        if a.story_default and a.model != 'player_story000_00':
            safe_style += '_' + re.sub(r'[^A-Za-z0-9_.-]+', '_', a.model)
        hair_obj = os.path.join(cache_dir, safe_style + ('_look0_fine_v8.obj' if a.story_default else '_fine_v8.obj'))
        hair_meta = hair_obj[:-4] + '.json'
        if not os.path.exists(hair_obj) or not os.path.exists(hair_meta):
            hair_glb_base = os.path.join(work, 'hair-only.glb')
            hair_cmd = [SIXNG, 'outfit', a.model, '--game', GAME, '--work', WORK,
                        '--hair', '--hair-no-guides', '--hair-density', '1.0', '--hair-max', '0',
                        '--hair-points', '8', '--hair-slots', 'hair,brows,lashes,beard',
                        '--no-hair-under', '-o', hair_glb_base, '--quiet']
            if a.story_default:
                hair_cmd[5:5] = ['--look', '0']
            else:
                hair_cmd[5:5] = ['--parts', hair_style, '--hair-style', hair_style.removesuffix('_full')]
            hr = subprocess.run(hair_cmd, capture_output=True, text=True)
            hair_glb = hair_glb_base[:-4] + '.hair.glb'
            if hr.returncode == 0 and os.path.exists(hair_glb):
                tmp_obj = hair_obj + '.tmp'
                if hair_glb_to_obj(hair_glb, tmp_obj):
                    os.replace(tmp_obj, hair_obj)
                    meta = hair_glb_meta(hair_glb)
                    try:
                        json.dump(meta, open(hair_meta, 'w'), separators=(',', ':'))
                    except Exception:
                        pass
        if os.path.exists(hair_obj):
            try:
                colors = hair_colour_sets(a.model, kits, a.story_default)
                if not colors.get('hair'):
                    stops = hair_stops_for_id('b9691420', 'Story dark') if a.story_default else hair_stops_from_kits(kits)
                else:
                    stops = hair_stops_for_id('b9691420', 'Story dark') if a.story_default else hair_stops_from_kits(kits)
                albedo = hair_palette_raw(colors, stops, os.path.join(work, 'part-hair.raw'))
                print('hair colours:', ' '.join(f'{slot}={colors.get(slot) or "fallback"}' for slot in HAIR_SLOTS))
            except Exception as e:
                stops = hair_stops_for_id('b9691420', 'Story dark') if a.story_default else hair_stops_from_kits(kits)
                albedo = gradient_raw(stops, os.path.join(work, 'part-hair.raw'))
                print('hair palette fallback:', e)
            # 7th scene column labels the material for the web viewers (hair shading + palette).
            lines.append('\t'.join([hair_obj, albedo, '', '', '', '0', 'hair']))
            print(f'hair: {hair_style} (cached v8 strand ribbons) -> {len(lines[-1].split(chr(9)))} scene row')
    scene = os.path.join(work, 'scene.tsv')
    open(scene, 'w').write('\n'.join(lines) + '\n')
    args = [VIEWER, '--scene', scene, '--y-up', '--palette-dir', a.palettes, '--size', a.size, '--out', a.out,
            '--renderer', a.renderer, '--bounces', str(a.bounces), '--shadows', a.shadows,
            '--spp', str(a.spp), '--fps-cap', str(a.fps_cap)]
    if a.web_glb:
        args += ['--web-glb', a.web_glb]
    if a.window: args.append('--window')
    r = subprocess.run(args, capture_output=True, text=True)
    print((r.stdout or r.stderr).strip())
    if r.returncode != 0: sys.exit(r.returncode)
    print('wrote', a.out)

if __name__ == '__main__':
    main()
