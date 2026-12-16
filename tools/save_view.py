#!/usr/bin/env python3
"""Show the worn look of the newest SARC0015 save in the workbench viewer (textured, composed).

    python3 tools/save_view.py [--who lucia|jason] [--model player_story000_00]
        [--parts handoff/tint/ped-parts-player_story000_00.json]
        [--size 1100x900] [--out /tmp/save-look.png] [--window]

Steps: read the ActiveOutfitSlot record's kits -> map them to drawables through SixNG `ped-parts` ->
`sixng outfit <model> --parts <drawables> --obj --tex png` -> split the OBJ by material, convert each
material's colour/normal PNG to `.raw` -> write a scene TSV -> `apps/rage-view --scene ... --y-up`.
"""
import argparse, glob, json, os, re, subprocess, sys, tempfile
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOLS = os.path.expanduser('~/code/rage-tools-vi/cache/save-tools')
SIXNG = os.path.expanduser('~/code/rage-tools-vi/cache/sixng-bin/SixNG-v0.49.0-linux-x64/sixng')
WORK = os.path.expanduser('~/code/rage-tools-vi/cache/sixng-work')
GAME = '/mnt/nvme/gta6-source'
VIEWER = os.path.join(ROOT, 'apps/rage-view/target/release/rage-view')
SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves')
sys.path.insert(0, os.path.join(TOOLS, 'GTA-6-Save-decrypt'))

def worn_kits(who, active_only=False):
    import gta6_save_tool as S
    dirs = sorted(glob.glob(os.path.join(SAVES, '*', '*', 'SARC0015~*')))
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
for _part in ('back', 'belly', 'butt', 'calf', 'chest', 'forearm', 'hip', 'neck', 'obliques',
              'shoulder', 'thigh', 'upper arm'):
    _key = _part.replace(' ', '')
    BODY_SLIDER_CONTROLS['Weight: ' + _part] = 'gcweight' + _key
    BODY_SLIDER_CONTROLS['Muscle: ' + _part] = 'gcmuscle' + _key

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

def png_to_raw(path, out):
    import struct
    im = Image.open(path).convert('RGBA')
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
    a = ap.parse_args()
    ver, kits = worn_kits(a.who)
    # Body-slider kits in the worn/look records -> SixNG --body-shape controls.
    body_shape = body_shape_arg(kits)
    if body_shape:
        print('body shape:', body_shape)
    pj = json.load(open(a.parts))
    pj = pj.get('set', pj)
    idx = {}
    drawable_tint = {}
    for part in pj['parts']:
        for v in part.get('variants', []):
            idx[v['item']] = part['drawable']
            t = v.get('tint') or {}
            if t.get('palette_name') and t.get('rows'):
                drawable_tint.setdefault(part['drawable'], (t['palette_name'], t['rows']))
    shop_drawable = {}
    shop_path = os.path.join(WORK, 'index', 'shops_v1.json')
    if os.path.exists(shop_path):
        try:
            for it in json.load(open(shop_path)).get('items', []):
                if it.get('id') and it.get('drawable'):
                    shop_drawable.setdefault(it['id'], it['drawable'])
        except Exception:
            pass
    drawables = []
    kit_tint = {}
    for k in kits:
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
        elif not d:
            print(f'kit {k}: not in ped-parts')
    print(f'v{ver}: {len(kits)} kits -> {len(drawables)} drawables')
    work = tempfile.mkdtemp(prefix='save-view-')
    glb = os.path.join(work, 'look.glb')
    cmd = [SIXNG, 'outfit', a.model, '--game', GAME, '--work', WORK, '--parts', ','.join(drawables),
           '-o', glb, '--obj', '--tex', 'png', '--quiet']
    if body_shape:
        cmd += ['--body-shape', body_shape]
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
        if kd:
            png = os.path.join(os.path.dirname(obj_path), kd) if not os.path.isabs(kd) else kd
            if os.path.exists(png):
                albedo = png_to_raw(png, os.path.join(work, f'part{i}-albedo.raw'))
                if is_mask and drawable_here in kit_tint:
                    palette, rws = kit_tint[drawable_here]
                    rows = f'{rws[0]},{rws[1]},{rws[2]}'
        bump = m.get('map_Bump', '')
        if bump:
            png = os.path.join(os.path.dirname(obj_path), bump) if not os.path.isabs(bump) else bump
            if os.path.exists(png):
                normal = png_to_raw(png, os.path.join(work, f'part{i}-normal.raw'))
        lines.append('\t'.join([obj_out, albedo, normal, palette, rows, '0']))
    scene = os.path.join(work, 'scene.tsv')
    open(scene, 'w').write('\n'.join(lines) + '\n')
    args = [VIEWER, '--scene', scene, '--y-up', '--palette-dir', a.palettes, '--size', a.size, '--out', a.out]
    if a.window: args.append('--window')
    r = subprocess.run(args, capture_output=True, text=True)
    print((r.stdout or r.stderr).strip())
    if r.returncode != 0: sys.exit(r.returncode)
    print('wrote', a.out)

if __name__ == '__main__':
    main()
