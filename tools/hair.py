#!/usr/bin/env python3
"""Change Lucia's (or Jason's) hairstyle / hair colour in the newest SARC0015 autosave.

    python3 tools/hair.py --list [--who lucia|jason]
    python3 tools/hair.py --style "Long Straight Ponytail" --colour "Jet Black" [--dry]
    python3 tools/hair.py --style 04978c49 --colour 09002d44

Uses save-garage's barber.apply on the decrypted JSAV (it writes the look records, the hairstyle row
and the worn record), then GTA-6-Save-decrypt encrypt_save and xboxsave.save_game_header.
Gate: VICTORY_OUTFIT_DUMP (hair style / colour item ids at mem[0xd0]) or the game's next save.
"""
import argparse, glob, os, re, sys

TOOLS = os.path.expanduser('~/code/rage-tools-vi/cache/save-tools')
sys.path.insert(0, os.path.join(TOOLS, 'GTA-6-Save-decrypt'))
sys.path.insert(0, os.path.join(TOOLS, 'save-garage', 'engine'))
DEFAULT_SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves')

def resolve(kind, val, who, offer):
    v = val.lower().removeprefix('0x')
    if len(v) == 8 and all(c in '0123456789abcdef' for c in v):
        return v
    hits = [o for o in offer[who].get(kind, []) if v in o['name'].lower()]
    if len(hits) == 1:
        return hits[0]['id']
    print(f'{len(hits)} {kind} options match {val!r}:', file=sys.stderr)
    for h in hits[:25]: print(' ', h['id'], h['name'], file=sys.stderr)
    sys.exit(1)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--style', default=None)
    ap.add_argument('--colour', default=None)
    ap.add_argument('--brows', default=None)
    ap.add_argument('--lashes', default=None)
    ap.add_argument('--beard', default=None)
    ap.add_argument('--beard-colour', dest='beard_colour', default=None)
    ap.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    ap.add_argument('--list', action='store_true')
    ap.add_argument('--saves', default=DEFAULT_SAVES)
    ap.add_argument('--dry', action='store_true')
    ap.add_argument('--run', action='store_true', help='after writing run the game and check the dump with run_dump.py')
    a = ap.parse_args()
    import barber
    offer = barber.OFFER
    if a.list:
        for kind in ('style', 'colour', 'brows', 'lashes', 'beard', 'beard_colour'):
            if kind in offer[a.who]:
                for o in offer[a.who][kind]:
                    print(f"{kind:7s} {o['id']} {o['name']}")
        return
    picks = {'style': a.style, 'colour': a.colour, 'brows': a.brows, 'lashes': a.lashes, 'beard': a.beard, 'beard_colour': a.beard_colour}
    picks = {k: v for k, v in picks.items() if v}
    if not picks:
        ap.error('--style/--colour/--brows/--lashes/--beard/--beard-colour (or --list)')
    pick = {k: resolve(k, v, a.who, offer) for k, v in picks.items() if k in offer[a.who]}
    if not pick: sys.exit('no such option for ' + a.who)
    for k in picks:
        if k not in pick: sys.exit(f'--{k} is not offered for {a.who}')
    dirs = sorted(glob.glob(os.path.join(a.saves, '*', '*', 'SARC0015~*')))
    vers = [(int(re.search(r'/v(\d+)$', d).group(1)), d) for d in glob.glob(os.path.join(dirs[0], 'v*')) if os.path.isfile(os.path.join(d, '0'))]
    ver, vdir = max(vers)
    blob = os.path.join(vdir, '0')
    print(f'newest SARC0015 version: v{ver}')
    import gta6_save_tool as S, xboxsave
    orig = open(blob, 'rb').read()
    jsav, body, rep = S.decrypt_save(orig)
    try:
        out, log = barber.apply(jsav, {a.who: pick})
    except Exception as e:
        sys.exit(f'barber.apply failed: {type(e).__name__}: {e}')
    for e in (log if isinstance(log, list) else [log]):
        if isinstance(e, dict) and e.get('what') == 'barber':
            print(f"  {e.get('kind')}: {e.get('from')} -> {e.get('to')} ({e.get('item')})")
    if a.dry: return
    sarc, ok = S.encrypt_save(out, orig)
    if not ok: sys.exit('encrypt_save reported warnings')
    header = xboxsave.save_game_header(sarc)
    open(os.path.join(vdir, '0'), 'wb').write(sarc)
    open(os.path.join(vdir, '1'), 'wb').write(header)
    print(f'wrote v{ver}/0 ({len(sarc)} B) and v{ver}/1 ({len(header)} B)')
    if a.run:
        import subprocess
        exp = []
        for x in (log if isinstance(log, list) else [log]):
            if isinstance(x, dict) and x.get('what') == 'barber' and x.get('item'):
                exp += ['--expect', x['item']]
        r = subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), 'run_dump.py')] + exp)
        sys.exit(r.returncode)

if __name__ == '__main__':
    main()
