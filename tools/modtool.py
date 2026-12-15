#!/usr/bin/env python3
"""The mod tool's front door: inspect and change what a character wears in the newest SARC0015 autosave.

    modtool status [--who lucia|jason]         the worn outfit record: item hash, name, slot
    modtool list <category>                    catalogue items for the character (tops, bottoms, shoes, hats,
                                               glasses, jewellery, piercings, bags, underwear, other)
    modtool wear <item> [--from <item>] [--state auto|<word>|<hex>] [--run]
                                               replace a row in the worn record; --run also launches the game,
                                               waits for the bench route / F, and prints PASS/FAIL from the dump
    modtool add <kit> [--run]                  append a kit row (body slider kit) to the worn record
    modtool own <item>                         add an item to the wardrobe inventory (kept by the game)
    modtool hair --style <id|name> --colour <id|name> [--list] [--dry]
                                               hairstyle / hair colour (save-garage barber)
    modtool look <id> [--list]                 apply a save-garage character look (charlooks)
    modtool palette --palette <name> --row <n> --copy-row <m>|--rgb rrggbb --out <textures.rpf> [--zero-rows A-B]
                                               patch a tint palette row in a textures.rpf copy

<item> is a hash or part of a garment name. All the save work calls the community tools under
~/code/rage-tools-vi/cache/save-tools (GTA-6-Save-decrypt, save-garage) via tools/save_dial.py,
tools/dial_run.py, tools/own_item.py and tools/npc_look.py.
"""
import argparse, glob, os, re, subprocess, sys

ROOT = os.path.dirname(os.path.abspath(__file__))
TOOLS = os.path.expanduser('~/code/rage-tools-vi/cache/save-tools')
sys.path.insert(0, os.path.join(TOOLS, 'GTA-6-Save-decrypt'))
sys.path.insert(0, os.path.join(TOOLS, 'save-garage', 'engine'))
SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves')

def newest0():
    dirs = sorted(glob.glob(os.path.join(SAVES, '*', '*', 'SARC0015~*')))
    vers = [(int(re.search(r'/v(\d+)$', d).group(1)), d) for d in glob.glob(os.path.join(dirs[0], 'v*')) if os.path.isfile(os.path.join(d, '0'))]
    ver, vdir = max(vers)
    return ver, os.path.join(vdir, '0')

def status(who):
    import gta6_save_tool as S, itemcatalog as ic, charlookshash as ch
    ver, blob = newest0()
    jsav, body, rep = S.decrypt_save(open(blob, 'rb').read())
    t = body.decode('utf-8', 'replace')
    arr = t.find('"$0x32fe6867"'); pj = t.find('"$key":"0x072b3ff4"', arr); pl = t.find('"$key":"0xd058819f"', arr)
    sl = t[pl:] if who == 'lucia' else t[pj:pl]
    act = re.search(r'"\$0x6a7e136d":\{"\$data":"0x([0-9a-f]{8})"', sl).group(1)
    names = {r['id']: r for r in ic.ITEMS if isinstance(r, dict) and 'id' in r}
    found = None
    try:
        import garmentdata
        found = garmentdata.FOUND
    except Exception:
        pass
    m = re.search(r'"\$key":"0x%s","\$0xfb5bb20d":\[(.*?)\],"\$0x890aca98"' % act, sl)
    rows = re.findall(r'"\$0x65121749":\{"\$data":"0x([0-9a-f]{8})"\},"\$0x3eaddcd7":\{"\$data":"0x([0-9a-f]{8})"\}', m.group(1))
    print(f'v{ver}  {who}  worn record 0x{act}  ({len(rows)} rows)')
    for h, st in rows:
        r = names.get(h) or {}
        nm = r.get('n') or (found.get(int(h, 16), [None])[0] if found else None) or r.get('t') or ''
        slot = ch.SLOTS.get(r.get('s', ''), '')
        print(f'  {h}  {st}  {slot:22s} {nm}')

def call(tool, args):
    sys.exit(subprocess.call([sys.executable, os.path.join(ROOT, tool)] + args))

def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest='cmd', required=True)
    p = sub.add_parser('status'); p.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    p = sub.add_parser('list'); p.add_argument('category')
    p.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    p = sub.add_parser('wear'); p.add_argument('item'); p.add_argument('--from', dest='src', default=None)
    p.add_argument('--state', default='auto'); p.add_argument('--run', action='store_true'); p.add_argument('--dry', action='store_true')
    p.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    p = sub.add_parser('add'); p.add_argument('kit'); p.add_argument('--run', action='store_true'); p.add_argument('--dry', action='store_true')
    p.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    p = sub.add_parser('own'); p.add_argument('item'); p.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    p.add_argument('--dry', action='store_true')
    p = sub.add_parser('look'); p.add_argument('id', nargs='?'); p.add_argument('--list', action='store_true')
    p.add_argument('--who', default='lucia', choices=('lucia', 'jason')); p.add_argument('--dry', action='store_true')
    p = sub.add_parser('palette'); p.add_argument('--palette', required=True); p.add_argument('--row', type=int, required=True)
    p.add_argument('--copy-row', type=int, default=None); p.add_argument('--rgb', default=None)
    p.add_argument('--out', required=True); p.add_argument('--zero-rows', dest='zero_rows', default=None)
    p.add_argument('--source', default=None)
    p = sub.add_parser('hair'); p.add_argument('--style', default=None); p.add_argument('--colour', default=None)
    p.add_argument('--brows', default=None); p.add_argument('--lashes', default=None)
    p.add_argument('--beard', default=None); p.add_argument('--beard-colour', dest='beard_colour', default=None)
    p.add_argument('--list', action='store_true'); p.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    p.add_argument('--dry', action='store_true'); p.add_argument('--run', action='store_true')
    a = ap.parse_args()
    if a.cmd == 'status':
        return status(a.who)
    if a.cmd == 'list':
        call('save_dial.py', ['--list', a.category, '--who', a.who])
    if a.cmd == 'wear':
        args = ['--item', a.item, '--state', a.state, '--who', a.who] + (['--from', a.src] if a.src else []) + (['--dry'] if a.dry else [])
        call('dial_run.py' if a.run else 'save_dial.py', args)
    if a.cmd == 'add':
        args = ['--add-kit', a.kit, '--who', a.who] + (['--dry'] if a.dry else [])
        call('dial_run.py' if a.run else 'save_dial.py', args)
    if a.cmd == 'own':
        args = ['--item', a.item, '--who', a.who] + (['--dry'] if a.dry else [])
        call('own_item.py', args)
    if a.cmd == 'hair':
        args = ['--who', a.who] + (['--list'] if a.list else []) + (['--style', a.style] if a.style else []) \
            + (['--colour', a.colour] if a.colour else []) + (['--brows', a.brows] if a.brows else []) \
            + (['--lashes', a.lashes] if a.lashes else []) + (['--beard', a.beard] if a.beard else []) \
            + (['--beard-colour', a.beard_colour] if a.beard_colour else []) \
            + (['--dry'] if a.dry else []) + (['--run'] if a.run else [])
        call('hair.py', args)
    if a.cmd == 'palette':
        args = ['--palette', a.palette, '--row', str(a.row), '--out', a.out]
        if a.copy_row is not None: args += ['--copy-row', str(a.copy_row)]
        if a.rgb: args += ['--rgb', a.rgb]
        if a.zero_rows: args += ['--zero-rows', a.zero_rows]
        if a.source: args += ['--source', a.source]
        call('palette_patch.py', args)
    if a.cmd == 'look':
        if a.list or not a.id:
            call('npc_look.py', ['--list', '--who', a.who])
        args = ['--look', a.id, '--who', a.who] + (['--dry'] if a.dry else [])
        call('npc_look.py', args)

if __name__ == '__main__':
    main()
