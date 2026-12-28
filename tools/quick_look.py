#!/usr/bin/env python3
"""Apply a canonical game outfit from the quick-look slider to the newest SARC0015 save.

    python3 tools/quick_look.py --character mandy [--outfit 1|id] [--saves DIR] [--dry] [--json]
    python3 tools/quick_look.py --list

Characters: Lucia (player_story000_00, 272 outfits), Mandy (cs_mandy, 9 outfits; default is
her bikini, outfit 1), Jason (player_story000_01, 232 outfits), Shirley (cs_shirley_baker,
10 outfits; default swimsuit plunge) and Celine (cs_hotel_widow, 6 outfits; default dress sun).
The outfit's kit ids come
from SixNG `ped-look` (`tools/look_outfits.json`, built by `build_look_outfits.py`; SixNG credited in CREDITS.md); the base
look is Lucia's/Jason's own look, save-garage's confirmed Mandy look, or the generated/
game presets `shirley_baker` / `hotel_widow`.  Clothes are written
through charlooks.apply using an outfit-only custom preset, so the look records and body
stay and the worn record gets the outfit's garment kits.
"""
import argparse, copy, glob, json, os, re, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOLS = os.path.expanduser('~/code/rage-tools-vi/cache/save-tools')
DEFAULT_SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves')
LOOKS = os.path.join(ROOT, 'tools/look_outfits.json')
sys.path.insert(0, os.path.join(TOOLS, 'GTA-6-Save-decrypt'))
sys.path.insert(0, os.path.join(TOOLS, 'save-garage', 'engine'))


def load_looks():
    return json.load(open(LOOKS))


def find_outfit(char_def, val=None):
    outfits = char_def.get('outfits') or []
    if val is None:
        val = char_def.get('default_outfit', 0)
    if isinstance(val, str):
        v = val.strip().lower()
        if v.isdigit():
            val = int(v)
        else:
            for i, o in enumerate(outfits):
                if o.get('id', '').lower() == v.lstrip('0x'):
                    return i, o
            for i, o in enumerate(outfits):
                if v in (o.get('label') or '').lower():
                    return i, o
            raise SystemExit(f'outfit not found: {val}')
    try:
        i = int(val)
    except (TypeError, ValueError):
        raise SystemExit(f'bad outfit index: {val}')
    if not 0 <= i < len(outfits):
        raise SystemExit(f'outfit index {i} out of range 0..{len(outfits) - 1}')
    return i, outfits[i]


def clean_look_records(jsav, who, base_id):
    """Drop stale non-body/face/hair kits (old clothes, body-hair, accessory leftovers that
    charlooks keeps because they have no group) from the look records, keeping the base look's
    own extra kits. Returns (new_jsav, removed_count)."""
    import charlooks as CL, featurelib as fl
    p = CL.PRESETS[(who, base_id)]
    keep_extra = {k for g in CL.GROUPS for k, _ in p.get(g) or []}
    s = fl.Save(jsav)
    t = s.text(CL.LOOKS)
    recs = CL.records(t, who)
    removed = 0
    for slot, (a, b), kits in sorted(recs, key=lambda x: -x[1][0]):
        if kits is None:
            continue
        new = []
        for k, st in kits:
            if CL.group_of(who, k) is not None or k in keep_extra:
                new.append((k, st))
            else:
                removed += 1
        if len(new) != len(kits):
            t = t[:a] + CL._text(new) + t[b:]
    if not removed:
        return jsav, 0
    s.set_text(CL.LOOKS, t)
    out = s.build()
    return out, removed


def apply_quick_look(jsav, char_id, outfit=None, looks=None):
    """Apply base look + outfit to decrypted JSAV bytes; returns (new_bytes, info)."""
    looks = looks or load_looks()
    if char_id not in looks:
        raise ValueError('unknown character ' + str(char_id))
    c = looks[char_id]
    idx, o = find_outfit(c, outfit)
    import charlooks
    who, base = c['who'], c['base']
    out, log1 = charlooks.apply(jsav, {'experimental': True, who: {
        'preset': base, 'parts': ['face', 'hair', 'body']}})
    kits = [[k, '44e21c90'] for k in o.get('kits') or []]
    pid = f"quick_{char_id}_{idx}"
    preset = {
        'id': pid, 'who': who, 'name': o.get('label') or 'Outfit', 'about': '',
        'model': c['model'], 'fit': 'mr1' if who == 'jason' else 'fr1',
        'src': 'save', 'confirmed': True, 'cw': True,
        'face': [], 'hair': [], 'body': [], 'outfit': kits, 'worn': kits,
    }
    charlooks.PRESETS[(who, pid)] = preset
    out, log2 = charlooks.apply(out, {'experimental': True, who: {
        'preset': pid, 'parts': ['outfit']}})
    out, cleaned = clean_look_records(out, who, base)
    info = {
        'ok': True, 'character': char_id, 'name': c['name'], 'who': who, 'model': c['model'],
        'outfit': idx, 'outfit_id': o.get('id', ''), 'label': o.get('label', ''),
        'kits': len(kits), 'cleaned': cleaned, 'log': log1 + log2,
    }
    return out, info


def newest_save(saves):
    dirs = sorted(glob.glob(os.path.join(saves, '*', '*', 'SARC0015~*')))
    if not dirs:
        raise SystemExit('no SARC0015 container under ' + saves)
    cont = dirs[0]
    vers = [(int(re.search(r'/v(\d+)$', d).group(1)), d) \
            for d in glob.glob(os.path.join(cont, 'v*')) if os.path.isfile(os.path.join(d, '0'))]
    if not vers:
        raise SystemExit('no complete v<N>')
    return max(vers)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--character', default='lucia', choices=tuple(load_looks().keys()))
    ap.add_argument('--outfit', default=None, help='outfit index or id from tools/look_outfits.json')
    ap.add_argument('--list', action='store_true', help='list characters/outfits')
    ap.add_argument('--saves', default=DEFAULT_SAVES)
    ap.add_argument('--dry', action='store_true')
    ap.add_argument('--json', action='store_true')
    a = ap.parse_args()
    looks = load_looks()
    if a.list:
        for cid, c in looks.items():
            if a.character and cid != a.character:
                continue
            print(f"{cid} ({c['name']}, {c['model']}): {len(c['outfits'])} outfits, default {c['default_outfit']}")
            for o in c['outfits'] if cid != 'lucia' else c['outfits'][:3]:
                print(f"  {o['index']:3d} {o['id']} {o['label']}")
        return
    ver, vdir = newest_save(a.saves)
    blob = os.path.join(vdir, '0')
    import gta6_save_tool as S
    import xboxsave
    orig = open(blob, 'rb').read()
    jsav, body, rep = S.decrypt_save(orig)
    try:
        out, info = apply_quick_look(jsav, a.character, a.outfit, looks)
    except Exception as e:
        msg = f'quick look failed: {type(e).__name__}: {e}'
        if a.json:
            print(json.dumps({'ok': False, 'error': msg}))
        else:
            sys.exit(msg)
        sys.exit(1)
    info['version'] = ver
    info['dry'] = bool(a.dry)
    if not a.dry:
        sarc, ok = S.encrypt_save(out, orig)
        if not ok:
            sys.exit('encrypt_save reported warnings')
        header = xboxsave.save_game_header(sarc)
        open(os.path.join(vdir, '0'), 'wb').write(sarc)
        open(os.path.join(vdir, '1'), 'wb').write(header)
        info['wrote'] = [f'v{ver}/0', f'v{ver}/1']
    if a.json:
        print(json.dumps(info))
    else:
        print(f"newest SARC0015 version: v{ver}")
        print(f"quick look: {info['name']} · outfit {info['outfit']} {info['outfit_id']} — {info['label']}")
        if info.get('cleaned'):
            print(f"cleaned {info['cleaned']} stale look-record kit(s)")
        print('parts:', [x.get('parts') for x in info['log']])
        if not a.dry:
            print(f"wrote v{ver}/0 and v{ver}/1 ({info['kits']} outfit kits)")

if __name__ == '__main__':
    main()
