#!/usr/bin/env python3
"""Change the worn top in the newest SARC0015 (autosave) of a VIctory save.

    python3 tools/save_dial.py --item 0x996c190f --state 0x44e21c90 [--from 0x7ed8f429]
        [--saves DIR] [--dry]

Steps (all community tools, nothing reimplemented):
  1. newest SARC0015~*/v<N>/ folder is the live autosave
  2. GTA-6-Save-decrypt/gta6_save_tool.py decrypt  -> JSAV JSON
  3. edit the worn kit's row: $0x65121749 (item) / $0x3eaddcd7 (state)
  4. gta6_save_tool.py encrypt body original new
  5. save-garage xboxsave.save_game_header(new) -> the 296-byte "Save Game Header" (file 1)
  6. write 0 and 1 into the newest v<N>
"""
import argparse, glob, os, re, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
TOOLS = os.path.expanduser('~/code/rage-tools-vi/cache/save-tools')
SAVETOOL = os.path.join(TOOLS, 'GTA-6-Save-decrypt', 'gta6_save_tool.py')
SAVEGARAGE = os.path.join(TOOLS, 'save-garage', 'engine')
sys.path.insert(0, SAVEGARAGE)

# StateName words (save-garage docs/outfit-notes.md): the state a garment is worn in.
STATES = {
    'base': '44e21c90', 'down': '026594cd', 'raised': 'ebfd59b5',
    'hooddown': '9ed83011', 'hoodup': 'a03cdd16', 'open': '9c783318',
    'tucked_short_tshirt': 'cf0f312f', 'tucked_long_tshirt': '7374b376',
    'tucked_mid_tshirt': 'f8a80346', 'no_belt': '0ca9532a',
    'holster_right_alt': '89d84801', 'gloves_alt': '30f6ae8b',
    'var_001': 'fa6fcbe5', 'var_002': '07b2e66b', 'var_003': 'f4fa40f6',
    'var_007': 'cc446f8f', 'state_002': 'e5b8a1a9', 'up_helmet': 'b84fc004',
}
DEFAULT_SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves')

CAT_SETUP = {'tops', 'bottoms', 'shoes', 'hats', 'glasses', 'underwear', 'jewellery', 'other', 'piercings', 'bags', 'gear'}

def _who_letter(who):
    return 'L' if who == 'lucia' else 'J'

def auto_state(who, item):
    """First known state for `item` from save-garage's wearstates, else `base`.

    Returns (state_hex, record_or_None); wearstates covers the states the game's outfits use, and
    for a wardrobe/accessory item no outfit wears yet BASE is the fallback the workbench writes."""
    from wearstates import GAME
    rec = GAME[who].get(int(str(item).lower().removeprefix('0x'), 16))
    if rec and rec[1]:
        return '%08x' % rec[1][0], rec
    return STATES['base'], None

def resolve(val, who):
    """hex id, or a substring of an item's internal garment name in save-garage's catalogue."""
    v = val.lower().removeprefix('0x')
    if len(v) == 8 and all(c in '0123456789abcdef' for c in v):
        return v
    import itemcatalog as ic
    w = _who_letter(who)
    hits = [r for r in ic.ITEMS if r.get('l') == 4 and r.get('n') and v in r['n'].lower() and w in r.get('c', '')]
    if len(hits) == 1:
        print(f'name {val!r} -> 0x{hits[0]["id"]} {hits[0]["n"]}')
        return hits[0]['id']
    if not hits:
        sys.exit(f'no catalogue item matching {val!r} for {who}')
    print(f'{len(hits)} catalogue items match {val!r}:')
    for h in hits[:25]:
        print(' ', h['id'], h.get('n'))
    sys.exit(1)

def list_items(what, who):
    import itemcatalog as ic, charlookshash as ch
    w = _who_letter(who)
    rows = [r for r in ic.ITEMS if r.get('l') == 4 and w in r.get('c', '')]
    what = what.lower()
    if what in CAT_SETUP:
        rows = [r for r in rows if r.get('cat') == what]
    else:
        sel = [s for s, n in ch.SLOTS.items() if what in n.lower() or s.startswith(what)]
        rows = [r for r in rows if r.get('s') in sel]
    for r in rows[:400]:
        print(r['id'], ch.SLOTS.get(r.get('s'), r.get('s')), r.get('n') or f'[{r.get("cat")}]')
    print(f'{len(rows)} items')

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--item', default=None, help='item hash (hex) or part of its garment name')
    ap.add_argument('--list', default=None, help='list catalogue items in a category (tops, bottoms, shoes, hats, ...) or slot')
    ap.add_argument('--state', default=None, help="state name (base, hooddown, ...), hex, or 'auto' (save-garage wearstates)")
    ap.add_argument('--who', default='lucia', choices=('lucia', 'jason'), help='character for --state auto')
    ap.add_argument('--from', dest='src', default=None, help='only replace the row carrying this item (hex)')
    ap.add_argument('--saves', default=DEFAULT_SAVES)
    ap.add_argument('--add-kit', dest='add', default=None, help='also add a kit row (body slider kit, hex) at the end of the worn record')
    ap.add_argument('--remove-kit', dest='remove', default=None, help='remove rows carrying this kit (body slider kit, hex) from the worn record')
    ap.add_argument('--dry', action='store_true')
    a = ap.parse_args()
    if a.list:
        list_items(a.list, a.who)
        return
    if not a.item and not a.add and not a.remove:
        ap.error('--item is required (or use --list / --add-kit / --remove-kit)')
    item = resolve(a.item, a.who) if a.item else None
    state = None
    if a.state and item:
        st = a.state.lower()
        if st == 'auto':
            state, rec = auto_state(a.who, item)
            if rec:
                print(f'auto state for 0x{item}: 0x{state} (kind {rec[0]}, {len(rec[1])} state(s))')
            else:
                print(f'auto state for 0x{item}: 0x{state} (base; not in wearstates)')
        elif st in STATES:
            state = STATES[st]
        elif st.removeprefix('0x').isalnum() and all(c in '0123456789abcdef' for c in st.removeprefix('0x')):
            state = st.removeprefix('0x')
        else:
            sys.exit('unknown state %r; known: %s' % (a.state, ', '.join(sorted(STATES))))
    src = resolve(a.src, a.who) if a.src else None

    dirs = sorted(glob.glob(os.path.join(a.saves, '*', '*', 'SARC0015~*')))
    if not dirs:
        sys.exit('no SARC0015 container under ' + a.saves)
    cont = dirs[0]
    vers = [(int(re.search(r'/v(\d+)$', d).group(1)), d) for d in glob.glob(os.path.join(cont, 'v*')) if os.path.isfile(os.path.join(d, '0'))]
    if not vers:
        sys.exit('no complete v<N>')
    ver, vdir = max(vers)
    blob = os.path.join(vdir, '0')
    print(f'newest SARC0015 version: v{ver} ({vdir})')

    tmp = tempfile.mkdtemp(prefix='save-dial-')
    js = os.path.join(tmp, 'body.json')
    r = subprocess.run([sys.executable, SAVETOOL, 'decrypt', blob, js], capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit('decrypt failed:\n' + r.stdout[-400:] + r.stderr[-400:])
    body = open(js, encoding='utf-8').read()
    # only the chosen character's PlayerAppearance entry: both entries share the same ActiveOutfitSlot value, so
    # their worn records have the same $key and must be told apart by which entry they sit in
    arr = body.find('"$0x32fe6867"')
    pj = body.find('"$key":"0x072b3ff4"', arr) if arr >= 0 else -1
    pl = body.find('"$key":"0xd058819f"', arr) if arr >= 0 else -1
    if pj < 0 or pl < 0:
        sys.exit(f'no PlayerAppearance entries in the save ({pj}, {pl})')
    # in the K_PLAYERS array Jason's entry comes before Lucia's
    pstart, pend = (pl, len(body)) if a.who == 'lucia' else (pj, pl)

    row_re = re.compile(r'\{"\$0x65121749":\{"\$data":"0x([0-9a-fA-F]+)"\},"\$0x3eaddcd7":\{"\$data":"0x([0-9a-fA-F]+)"\}\}')
    rows = list(row_re.finditer(body))
    # the worn record is the one whose "$key" ActiveOutfitSlot ($0x6a7e136d) names
    active = set(x.lower() for x in re.findall(r'"\$0x6a7e136d":\{"\$data":"0x([0-9a-fA-F]{8})"\}', body[pstart:pend]))
    cand = []
    if item:
        for x in rows:
            if not (pstart <= x.start() < pend):
                continue
            if src is not None and x.group(1).lower() != src:
                continue
            k = body.rfind('"$key":"0x', 0, x.start())
            key = body[k + len('"$key":"0x'):k + len('"$key":"0x') + 8].lower() if k >= 0 else ''
            if key in active:
                cand.append(x)
                globals()['_lastkey'] = key
        if not cand:
            sys.exit('no worn-kit row in the ActiveOutfitSlot record' + (f' with item {src}' if src else '') + f' ({len(rows)} rows total, active {sorted(active)})')
        if len(cand) > 1:
            sys.exit(f'{len(cand)} rows in the worn record match' + ('' if src is None else f' item {src}'))
    else:
        for x in rows:
            if not (pstart <= x.start() < pend):
                continue
            k = body.rfind('"$key":"0x', 0, x.start())
            kv = body[k+len('"$key":"0x'):k+len('"$key":"0x')+8].lower() if k >= 0 else ''
            if kv in active:
                cand.append(x); globals()['_lastkey'] = kv; globals()['_rowstart'] = x.start(); break
        if not cand:
            sys.exit('no worn record to add a kit to')
    if item:
        m = cand[0]
        key_used = globals().get('_lastkey','')
        old_state = m.group(2).lower()
        new = f'{{"$0x65121749":{{"$data":"0x{item}"}},"$0x3eaddcd7":{{"$data":"0x{state or old_state}"}}}}'
        print(f'row at {m.start()}: item 0x{m.group(1)} state 0x{old_state} -> item 0x{item} state 0x{state or old_state}')
        body = body[:m.start()] + new + body[m.end():]
    else:
        m = None
        key_used = globals().get('_lastkey','')
    # when a saved outfit is worn (ActiveOutfitSlot != 0x9d26590d) the game re-applies it over the current-
    # appearance record 0x9d26590d (fursuit commit): mirror the same change there as well
    if item and key_used != '9d26590d':
        cur = body.find('"$key":"0x9d26590d"', pstart)
        if 0 <= cur < pend:
            rend = body.find('],"$0x890aca98"', cur)
            oldrow = f'{{"$0x65121749":{{"$data":"0x{m.group(1).lower()}"}},"$0x3eaddcd7":{{"$data":"0x{old_state}"}}}}'
            if oldrow in body[cur:rend]:
                body = body[:cur] + body[cur:rend].replace(oldrow, new, 1) + body[rend:]
                print('mirrored the row into the 0x9d26590d current-appearance record')
    if a.remove:
        rem = a.remove.lower().removeprefix('0x')
        row_re2 = re.compile(r'\{"\$0x65121749":\{"\$data":"0x' + re.escape(rem) + r'"\},"\$0x3eaddcd7":\{"\$data":"0x[0-9a-fA-F]{8}"\}\}')
        targets = list(active)
        if '9d26590d' not in targets:
            targets.append('9d26590d')
        removed = 0
        for key in targets:
            k_at = body.find('"$key":"0x' + key + '"', pstart, pend)
            if k_at < 0:
                continue
            end_at = body.find('],"$0x890aca98"', k_at, pend)
            if end_at < 0:
                continue
            seg = body[k_at:end_at]
            while True:
                mm = row_re2.search(seg)
                if not mm:
                    break
                a0, b0 = mm.span()
                if a0 > 0 and seg[a0 - 1] == ',':
                    seg = seg[:a0 - 1] + seg[b0:]
                elif b0 < len(seg) and seg[b0] == ',':
                    seg = seg[:a0] + seg[b0 + 1:]
                else:
                    seg = seg[:a0] + seg[b0:]
                removed += 1
            if removed:
                body = body[:k_at] + seg + body[end_at:]
        if removed:
            print(f'removed kit 0x{rem} ({removed} row(s)) from the worn record')
        else:
            print(f'kit 0x{rem} not present in the worn record')
    if a.add:
        addkit = a.add.lower().removeprefix('0x')
        # the row's own record: from the nearest "$key" before the row to its list end
        rs = m.start() if m else globals().get('_rowstart', 0)
        k = body.rfind('"$key":"0x', 0, rs)
        end = body.find('],"$0x890aca98"', rs)
        if k < 0 or end < 0:
            sys.exit('cannot find the worn record end for --add-kit')
        if '"$0x65121749":{"$data":"0x' + addkit + '"}' in body[k:end]:
            print(f'kit 0x{addkit} already in the worn record; not added')
        else:
            row = f',{{"$0x65121749":{{"$data":"0x{addkit}"}},"$0x3eaddcd7":{{"$data":"0x{STATES["base"]}"}}}}'
            body = body[:end] + row + body[end:]
            print(f'add kit 0x{addkit} (state base) at {end}')
            if key_used != '9d26590d':
                cur = body.find('"$key":"0x9d26590d"', pstart)
                if 0 <= cur < pend:
                    cend = body.find('],"$0x890aca98"', cur)
                    if cend > 0 and '"$0x65121749":{"$data":"0x' + addkit + '"}' not in body[cur:cend]:
                        body = body[:cend] + row + body[cend:]
                        print('mirrored the kit into the 0x9d26590d current-appearance record')
    if a.dry:
        return
    open(js, 'w', encoding='utf-8').write(body)

    newblob = os.path.join(tmp, 'new0')
    r = subprocess.run([sys.executable, SAVETOOL, 'encrypt', js, blob, newblob], capture_output=True, text=True)
    if r.returncode != 0 or not os.path.isfile(newblob):
        sys.exit('encrypt failed:\n' + r.stdout[-400:] + r.stderr[-400:])
    print(r.stdout.strip().splitlines()[-1])

    sys.path.insert(0, SAVEGARAGE)
    import xboxsave
    data = open(newblob, 'rb').read()
    header = xboxsave.save_game_header(data)
    open(os.path.join(vdir, '0'), 'wb').write(data)
    open(os.path.join(vdir, '1'), 'wb').write(header)
    print(f'wrote v{ver}/0 ({len(data)} B) and v{ver}/1 ({len(header)} B)')

if __name__ == '__main__':
    main()
