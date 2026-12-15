#!/usr/bin/env python3
"""Put an NPC look on the player character in the newest SARC0015 (autosave) of a VIctory save.

    python3 tools/npc_look.py --look mandy [--who lucia] [--saves DIR] [--dry]
    python3 tools/npc_look.py --list

Uses save-garage's charlooks.apply on the decrypted JSAV (head, hair, body, outfit kits and the render
cache), then GTA-6-Save-decrypt's encrypt_save and xboxsave.save_game_header for the 296-byte header.
Gate: VICTORY_OUTFIT_DUMP shows the look's kit hashes in the worn record.
"""
import argparse, glob, os, re, sys, tempfile

TOOLS = os.path.expanduser('~/code/rage-tools-vi/cache/save-tools')
sys.path.insert(0, os.path.join(TOOLS, 'GTA-6-Save-decrypt'))
sys.path.insert(0, os.path.join(TOOLS, 'save-garage', 'engine'))
DEFAULT_SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves')

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--look', default=None, help='look id from save-garage charlooksdata presets (e.g. mandy, vicki)')
    ap.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    ap.add_argument('--model', default=None, help='also swap the ped model (PlayerPed e528fe31) to this name or joaat hex')
    ap.add_argument('--list', action='store_true')
    ap.add_argument('--saves', default=DEFAULT_SAVES)
    ap.add_argument('--dry', action='store_true')
    a = ap.parse_args()
    import charlooksdata as C
    if a.list:
        for p in C.PRESETS:
            if p['who'] == a.who:
                print(p['id'], '|', p.get('name'), '|', p.get('about', ''))
        return
    if not a.look and not a.model:
        ap.error('--look or --model is required (or --list)')
    dirs = sorted(glob.glob(os.path.join(a.saves, '*', '*', 'SARC0015~*')))
    if not dirs:
        sys.exit('no SARC0015 container under ' + a.saves)
    cont = dirs[0]
    vers = [(int(re.search(r'/v(\d+)$', d).group(1)), d) for d in glob.glob(os.path.join(cont, 'v*')) if os.path.isfile(os.path.join(d, '0'))]
    if not vers:
        sys.exit('no complete v<N>')
    ver, vdir = max(vers)
    blob = os.path.join(vdir, '0')
    print(f'newest SARC0015 version: v{ver}')

    import gta6_save_tool as S
    import charlooks, xboxsave
    orig = open(blob, 'rb').read()
    jsav, body, rep = S.decrypt_save(orig)
    out = jsav
    if a.look:
        try:
            out, log = charlooks.apply(out, {'experimental': True, a.who: {'preset': a.look}})
        except Exception as e:
            sys.exit(f'charlooks.apply failed: {type(e).__name__}: {e}')
        print('look log:', log if not isinstance(log, list) else log[:3])
    if a.model:
        import mmchar, featurelib as fl
        hx = a.model if re.fullmatch(r'(0x)?[0-9a-fA-F]{8}', a.model) else '%08x' % fl.joaat(a.model)
        try:
            out, mlog = mmchar.apply(out, {'experimental': True, 'model': hx})
        except Exception as e:
            sys.exit(f'mmchar.apply failed: {type(e).__name__}: {e}')
        print('model log:', mlog)
    if a.dry:
        return
    sarc, ok = S.encrypt_save(out, orig)
    if not ok:
        sys.exit('encrypt_save reported warnings')
    header = xboxsave.save_game_header(sarc)
    open(os.path.join(vdir, '0'), 'wb').write(sarc)
    open(os.path.join(vdir, '1'), 'wb').write(header)
    print(f'wrote v{ver}/0 ({len(sarc)} B) and v{ver}/1 ({len(header)} B)')

if __name__ == '__main__':
    main()
