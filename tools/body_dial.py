#!/usr/bin/env python3
"""Character body-shape dials: write save-garage body-slider kits into the look records.

    python3 tools/body_dial.py --show
    python3 tools/body_dial.py --list
    python3 tools/body_dial.py --weight 1.0 [--dry] [--json]
    python3 tools/body_dial.py --set "Weight: back=0.5" [--set "Butt: shape=1.0"] [--dry]
    python3 tools/body_dial.py --reset [--dry] [--saves DIR]

Body-slider kits live in the character's **look records** (every record holding a head kit, e.g.
3db5f65a / 2750d0b2 / a714bf1a for Lucia), not in the worn-outfit record. save-garage's
charlooks.apply() writes the pick there in layer order, ahead of barber hair/beard kits and checking
the result. `--weight` is the overall Body weight dial: it sets all twelve Weight: <region> layers to
the nearest offered amount (the same mapping SixNG's `allweight` uses); `--set` moves one control and
`--reset` removes every body-shape kit. The newest SARC0015 autosave is decrypted with
GTA-6-Save-decrypt, edited through charlooks.apply on the JSAV blob, re-encrypted, and the Save Game
Header (file `1`) rebuilt with save-garage xboxsave.save_game_header.
"""
import argparse, glob, json, os, re, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOLS = os.path.join(ROOT, 'cache/save-tools')
ENGINE = os.path.join(TOOLS, 'save-garage', 'engine')
DECRYPT = os.path.join(TOOLS, 'GTA-6-Save-decrypt')
for p in (ENGINE, DECRYPT):
    if p not in sys.path:
        sys.path.insert(0, p)

DEFAULT_SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves')
SAVETOOL = os.path.join(DECRYPT, 'gta6_save_tool.py')


def load_sliders():
    import charlooks as L
    return L, L.SLIDERS, L.SHAPE_LAYER


def find_slider(sliders, key):
    key = str(key).strip()
    low = key.lower()
    for s in sliders:
        if s['id'] == low or s['name'].lower() == low:
            return s
    for s in sliders:
        if low in s['name'].lower():
            return s
    raise SystemExit(f'body_dial: unknown slider {key!r} (try --list)')


def pick_kit(slider, amount):
    """Nearest offered kit for a slider amount; `none`/`clear` clears the layer."""
    if isinstance(amount, str):
        text = amount.strip().lower()
        if text in ('none', 'clear', 'off', '-'):
            return '', None
        try:
            amount = float(text)
        except ValueError:
            raise SystemExit(f'body_dial: bad amount {amount!r} for {slider["name"]}')
    amount = float(amount)
    if amount < slider['opts'][0][0] - 0.051 or amount > slider['opts'][-1][0] + 0.051:
        raise SystemExit(f'body_dial: {slider["name"]} amount {amount:g} out of range '
                         f'{slider["opts"][0][0]:g}..{slider["opts"][-1][0]:g}')
    best = min(slider['opts'], key=lambda o: (abs(o[0] - amount), abs(o[0])))
    return best[1], best[0]


def weight_pick(sliders, amount):
    """Overall weight dial: every `Weight: <region>` layer gets its nearest offered kit."""
    out = {}
    weight_sliders = [s for s in sliders if s['name'].startswith('Weight: ')]
    if not weight_sliders:
        raise SystemExit('body_dial: bodysliders table has no Weight: sliders')
    for s in weight_sliders:
        kit, _ = pick_kit(s, amount)
        out[s['id']] = kit
    return out


def parse_set(sliders, specs):
    out = {}
    for spec in specs:
        if '=' not in spec:
            raise SystemExit(f'body_dial: --set expects NAME=AMOUNT, got {spec!r}')
        name, amount = spec.split('=', 1)
        s = find_slider(sliders, name)
        kit, _ = pick_kit(s, amount)
        out[s['id']] = kit
    return out


def parse_shape(shape, sliders):
    by_id = {s['id']: s for s in sliders}
    out = {}
    for layer, kit in (shape or {}).items():
        s = by_id.get(layer)
        if not s:
            continue
        amount = None
        for v, k in s['opts']:
            if k == kit:
                amount = v
                break
        out[layer] = {'name': s['name'], 'kit': kit, 'amount': amount}
    return out


def newest_save(saves):
    dirs = sorted(glob.glob(os.path.join(saves, '*', '*', 'SARC0015~*')))
    if not dirs:
        raise SystemExit('body_dial: no SARC0015 container under ' + saves)
    cont = dirs[0]
    vers = [(int(re.search(r'/v(\d+)$', d).group(1)), d)
            for d in glob.glob(os.path.join(cont, 'v*'))
            if os.path.isfile(os.path.join(d, '0'))]
    if not vers:
        raise SystemExit('body_dial: no complete v<N>')
    return max(vers)


def read_shape(jsav, who):
    import charlooks as L
    report = L.read(jsav, lazy=True)
    ch = report.get('characters', {}).get(who, {})
    if ch.get('problem'):
        raise SystemExit(f'body_dial: save look layout refused: {ch["problem"]}')
    return ch.get('shape') or {}


def show(sliders, shape):
    info = parse_shape(shape, sliders)
    if not info:
        print('body shape: no slider kits set (defaults)')
        return
    for layer, v in sorted(info.items(), key=lambda kv: kv[1]['name']):
        amount = '?' if v['amount'] is None else f'{v["amount"]:g}'
        print(f'{v["name"]}: {amount} (kit {v["kit"]}, layer {layer})')


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    ap.add_argument('--saves', default=DEFAULT_SAVES)
    ap.add_argument('--show', action='store_true', help='print the look records’ current body sliders and exit')
    ap.add_argument('--list', action='store_true', help='list the offered sliders and their amounts and exit')
    ap.add_argument('--weight', default=None, help='overall Body weight dial: all 12 Weight: regions = amount (or none)')
    ap.add_argument('--set', action='append', default=[], metavar='SLIDER=AMOUNT',
                    help='set one body slider by name/id (e.g. "Weight: back=0.5"; amount "none" clears it)')
    ap.add_argument('--reset', action='store_true', help='remove every body-shape slider kit from the look records')
    ap.add_argument('--dry', action='store_true')
    ap.add_argument('--json', action='store_true')
    a = ap.parse_args()
    L, sliders, shape_layer = load_sliders()
    if a.list:
        for s in sliders:
            vals = ', '.join(f'{v:g}' for v, _ in s['opts'])
            print(f'{s["id"]}\t{s["name"]}\t{vals}')
        return 0

    ver, vdir = newest_save(a.saves)
    blob = os.path.join(vdir, '0')
    import gta6_save_tool as S
    raw = open(blob, 'rb').read()
    jsav, body_json, rep = S.decrypt_save(raw, log=lambda *args, **kw: None)
    current = read_shape(jsav, a.who)
    if a.show:
        if a.json:
            print(json.dumps({'version': ver, 'who': a.who, 'shape': current,
                              'sliders': parse_shape(current, sliders)}))
        else:
            print(f'newest SARC0015 v{ver} ({vdir}) — {a.who}')
            show(sliders, current)
        return 0

    pick = {}
    if a.reset:
        if not current and a.weight is None and not a.set:
            if a.json:
                print(json.dumps({'ok': True, 'version': ver, 'who': a.who, 'shape': {}, 'sliders': {}, 'log': []}))
            else:
                print('body dial: no slider kits set; nothing to reset')
            return 0
        # clear the slider layers currently present (plus any cleared by the newer pick below)
        for layer in current:
            pick[layer] = ''
    if a.weight is not None:
        pick.update(weight_pick(sliders, a.weight))
    if a.set:
        pick.update(parse_set(sliders, a.set))
    if not pick:
        ap.error('give --weight, --set or --reset (or use --show / --list)')

    out_jsav, log = L.apply(jsav, {'experimental': True, a.who: {'shape': pick}})
    after = read_shape(out_jsav, a.who)
    after_info = parse_shape(after, sliders)
    changed = sum(int(x.get('to', 0)) - int(x.get('from', 0)) for x in log)
    result = {
        'ok': True, 'version': ver, 'who': a.who, 'dry': bool(a.dry),
        'requested': {s['name']: parse_shape({s['id']: pick[s['id']]}, [s]).get(s['id'], {}).get('amount') for s in sliders if s['id'] in pick},
        'shape': after, 'sliders': after_info,
        'log': log, 'records': log[0].get('records', []) if log else [],
    }
    if a.dry:
        if a.json:
            print(json.dumps(result, indent=1))
        else:
            print(f'v{ver} dry: would write {len(pick)} slider layer(s) to {len(result["records"])} look records')
            show(sliders, after)
        return 0

    tmp = tempfile.mkdtemp(prefix='body-dial-')
    jsav_path = os.path.join(tmp, 'edit.jsav')
    new0 = os.path.join(tmp, 'new0')
    open(jsav_path, 'wb').write(out_jsav)
    r = subprocess.run([sys.executable, SAVETOOL, 'encrypt', jsav_path, blob, new0],
                       capture_output=True, text=True)
    if r.returncode != 0 or not os.path.isfile(new0):
        raise SystemExit('body_dial: encrypt failed:\n' + (r.stdout + r.stderr)[-600:])
    import xboxsave
    data = open(new0, 'rb').read()
    header = xboxsave.save_game_header(data)
    # verify the written container decrypts back to the edited JSAV body shape
    check, _, _ = S.decrypt_save(data, log=lambda *args, **kw: None)
    check_shape = read_shape(check, a.who)
    if check_shape != after:
        raise SystemExit('body_dial: verify failed: written save shape differs')
    open(os.path.join(vdir, '0'), 'wb').write(data)
    open(os.path.join(vdir, '1'), 'wb').write(header)
    result['wrote'] = f'v{ver}/0 ({len(data)} B) and v{ver}/1 ({len(header)} B)'
    result['net_kits'] = changed
    if a.json:
        print(json.dumps(result))
    else:
        print(f'body dial: {a.who} v{ver}: wrote {len(pick)} slider layer(s) to look records '
              f'{", ".join(result["records"])} -> {len(data)} B; net kits {changed:+d}')
        show(sliders, after)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
