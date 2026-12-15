#!/usr/bin/env python3
"""Preview the worn look of the newest SARC0015 save in our viewer (no game run).

    python3 tools/look_view.py [--model cs_mandy|player_story000_00] [--parts parts.json]
        [--out /tmp/look-view.png] [--who lucia|jason]

Reads the ActiveOutfitSlot record's kits from the decrypted save, maps each kit id to its drawable
through SixNG `ped-parts` output (`--parts`; default handoff/tint/ped-parts-player_story000_00.json),
exports those drawables with `sixng outfit <model> --parts ... -o look.glb --obj`, and renders a PNG
with `apps/rage-view`. Needs `cash/save-tools` and the SixNG binary + work index (see tools/character.sh).
"""
import argparse, glob, json, os, re, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOLS = os.path.expanduser('~/code/rage-tools-vi/cache/save-tools')
SIXNG = os.path.expanduser('~/code/rage-tools-vi/cache/sixng-bin/SixNG-v0.49.0-linux-x64/sixng')
WORK = os.path.expanduser('~/code/rage-tools-vi/cache/sixng-work')
GAME = '/mnt/nvme/gta6-source'
VIEWER = os.path.join(ROOT, 'apps/rage-view/target/release/rage-view')
SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves')
sys.path.insert(0, os.path.join(TOOLS, 'GTA-6-Save-decrypt'))

def worn_kits(who):
    import gta6_save_tool as S
    dirs = sorted(glob.glob(os.path.join(SAVES, '*', '*', 'SARC0015~*')))
    vers = [(int(re.search(r'/v(\d+)$', d).group(1)), d) for d in glob.glob(os.path.join(dirs[0], 'v*')) if os.path.isfile(os.path.join(d, '0'))]
    ver, vdir = max(vers)
    jsav, body, rep = S.decrypt_save(open(os.path.join(vdir, '0'), 'rb').read())
    t = body.decode('utf-8', 'replace')
    arr = t.find('"$0x32fe6867"'); pj = t.find('"$key":"0x072b3ff4"', arr); pl = t.find('"$key":"0xd058819f"', arr)
    sl = t[pl:] if who == 'lucia' else t[pj:pl]
    act = re.search(r'"\$0x6a7e136d":\{"\$data":"0x([0-9a-f]{8})"', sl).group(1)
    m = re.search(r'"\$key":"0x%s","\$0xfb5bb20d":\[(.*?)\],"\$0x890aca98"' % act, sl)
    rows = re.findall(r'"\$0x65121749":\{"\$data":"0x([0-9a-f]{8})"\},"\$0x3eaddcd7":\{"\$data":"0x([0-9a-f]{8})"\}', m.group(1))
    return ver, act, [r[0] for r in rows]

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--model', default='player_story000_00')
    ap.add_argument('--parts', default=os.path.join(ROOT, 'handoff/tint/ped-parts-player_story000_00.json'))
    ap.add_argument('--out', default='/tmp/look-view.png')
    ap.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    ap.add_argument('--size', default='1100x800')
    a = ap.parse_args()
    ver, act, kits = worn_kits(a.who)
    p = json.load(open(a.parts))
    p = p.get('set', p)
    idx = {}
    for part in p['parts']:
        for v in part.get('variants', []):
            idx[v['item']] = part['drawable']
    drawables = []
    for k in kits:
        d = idx.get(k)
        if d and d not in drawables:
            drawables.append(d)
        else:
            print(f'kit {k}: ' + (f'duplicate {d}' if d else 'not in ped-parts'))
    print(f'v{ver} active 0x{act}: {len(kits)} kits -> {len(drawables)} drawables')
    if not drawables:
        sys.exit('no drawables resolved')
    glb = '/tmp/look-preview.glb'
    cmd = [SIXNG, 'outfit', a.model, '--game', GAME, '--work', WORK, '--parts', ','.join(drawables),
           '-o', glb, '--obj', '--quiet']
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit('sixng outfit failed: ' + (r.stderr or r.stdout)[-400:])
    obj = '/tmp/look-preview.obj'
    r = subprocess.run([VIEWER, obj, '--y-up', '--size', a.size, '--views', '1', '--out', a.out], capture_output=True, text=True)
    print(r.stdout.strip().splitlines()[-1] if r.stdout.strip() else r.stderr[-200:])
    out0 = re.sub(r'(\.png)$', r'-0\1', a.out)
    print('wrote', out0 if os.path.exists(out0) else a.out)

if __name__ == '__main__':
    main()
