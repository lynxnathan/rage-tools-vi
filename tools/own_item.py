#!/usr/bin/env python3
"""Add one catalogue item to a character's inventory (wardrobe) in the newest SARC0015 autosave.

    python3 tools/own_item.py --item <hex|name-part> [--who lucia|jason] [--dry]

Uses save-garage's items.apply on the decrypted JSAV, then GTA-6-Save-decrypt encrypt_save and
xboxsave.save_game_header. Gate: after the game runs and saves, items.classify on its save answers
'has' (the game kept the wardrobe row).
"""
import argparse, glob, os, re, sys

TOOLS = os.path.expanduser('~/code/rage-tools-vi/cache/save-tools')
sys.path.insert(0, os.path.join(TOOLS, 'GTA-6-Save-decrypt'))
sys.path.insert(0, os.path.join(TOOLS, 'save-garage', 'engine'))
DEFAULT_SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves')

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--item', required=True, help='item hash (hex) or part of its garment name')
    ap.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    ap.add_argument('--saves', default=DEFAULT_SAVES)
    ap.add_argument('--dry', action='store_true')
    a = ap.parse_args()
    import itemcatalog as ic
    v = a.item.lower().removeprefix('0x')
    if len(v) == 8 and all(c in '0123456789abcdef' for c in v):
        item = v
    else:
        w = 'L' if a.who == 'lucia' else 'J'
        hits = [r for r in ic.ITEMS if isinstance(r, dict) and r.get('l') == 4 and r.get('n') and v in r['n'].lower() and w in r.get('c', '')]
        if len(hits) != 1:
            print(f'{len(hits)} catalogue items match {a.item!r}:', file=sys.stderr)
            for h in hits[:25]: print(' ', h['id'], h.get('n'), file=sys.stderr)
            sys.exit(1)
        item = hits[0]['id']
    dirs = sorted(glob.glob(os.path.join(a.saves, '*', '*', 'SARC0015~*')))
    if not dirs: sys.exit('no SARC0015 container under ' + a.saves)
    vers = [(int(re.search(r'/v(\d+)$', d).group(1)), d) for d in glob.glob(os.path.join(dirs[0], 'v*')) if os.path.isfile(os.path.join(d, '0'))]
    if not vers: sys.exit('no complete v<N>')
    ver, vdir = max(vers)
    blob = os.path.join(vdir, '0')
    print(f'newest SARC0015 version: v{ver}')
    import gta6_save_tool as S, items, xboxsave
    orig = open(blob, 'rb').read()
    jsav, body, rep = S.decrypt_save(orig)
    choice = {'add': [{'owner': a.who, 'item': item}]}
    try:
        cls = items.classify(jsav, choice)
        print('classify:', cls)
        if cls[1] == ['add'] or cls[1] == ['has']:
            out, log = items.apply(jsav, choice)
            print('apply:', log if not isinstance(log, list) else log[:2])
        else:
            sys.exit('classify refused: ' + str(cls))
    except Exception as e:
        sys.exit(f'items.apply failed: {type(e).__name__}: {e}')
    if a.dry: return
    sarc, ok = S.encrypt_save(out, orig)
    if not ok: sys.exit('encrypt_save reported warnings')
    header = xboxsave.save_game_header(sarc)
    open(os.path.join(vdir, '0'), 'wb').write(sarc)
    open(os.path.join(vdir, '1'), 'wb').write(header)
    print(f'wrote v{ver}/0 ({len(sarc)} B) and v{ver}/1 ({len(header)} B)')

if __name__ == '__main__':
    main()
