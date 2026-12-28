#!/usr/bin/env python3
"""RAGE Workbench server: a local web UI over save_dial.py / palette_patch.py / save_view.py.

    python3 tools/workbench.py [--port 8770] [--host 127.0.0.1]

Endpoints: GET / (the UI), GET /api/state, POST /api/apply {slot,item},
POST /api/colour {item,rgb}, POST /api/render, GET /api/status, GET /preview.png.
"""
import argparse, glob, hashlib, json, os, re, shutil, subprocess, sys, threading, time
from urllib.parse import urlparse, parse_qs
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOLS = os.path.join(ROOT, 'tools')
LUCIA_PARTS = os.path.join(ROOT, 'handoff/tint/ped-parts-player_story000_00.json')
PARTS = LUCIA_PARTS
LOOK_OUTFITS_PATH = os.path.join(TOOLS, 'look_outfits.json')
LOOK_OUTFITS = json.load(open(LOOK_OUTFITS_PATH))
PARTS_BY_CHAR = {cid: os.path.join(ROOT, c['parts']) for cid, c in LOOK_OUTFITS.items()}
look_state = {'character': 'lucia', 'outfit': LOOK_OUTFITS['lucia']['default_outfit']}
look_outfit_by_char = {cid: c['default_outfit'] for cid, c in LOOK_OUTFITS.items()}
PALETTES = os.path.join(ROOT, 'handoff/tint/palettes')
PREVIEW = '/tmp/workbench-preview.png'
LOOK_GLB = '/tmp/workbench-look.glb'
ANIM_DIR = '/tmp/workbench-anim'
ANIM_REV = 4  # bump when the per-clip animation export/cache (or compacted GLB) changes
ANIM_CLIPS = json.load(open(os.path.join(TOOLS, 'anim_clips.json')))
ANIM_CLIPS_JASON = json.load(open(os.path.join(TOOLS, 'anim_clips_jason.json')))
ANIM_CLIPS_BY_CHAR = {'lucia': ANIM_CLIPS, 'mandy': ANIM_CLIPS, 'jason': ANIM_CLIPS_JASON,
                      'shirley': ANIM_CLIPS, 'celine': ANIM_CLIPS}
# A catalog entry carries its stable index so the browser can keep the selected clip by spec
# while its character (and gender clip set) changes.
def _catalog_with_index(clips):
    return [{'index': i, 'label': x.get('label', x['clip']), 'clip': x['clip'],
             'group': x.get('group', ''), 'duration': x.get('duration', 0)} for i, x in enumerate(clips)]
ANIM_CATALOGS_BY_CHAR = {cid: _catalog_with_index(clips) for cid, clips in ANIM_CLIPS_BY_CHAR.items()}
def _anim_version(clips):
    return hashlib.sha1(json.dumps(clips, sort_keys=True, separators=(',', ':')).encode()).hexdigest()[:12]
ANIM_VERSION_BY_CHAR = {cid: _anim_version(clips) for cid, clips in ANIM_CATALOGS_BY_CHAR.items()}
def _key_hash(key):
    return hashlib.sha1(json.dumps(key, sort_keys=True, separators=(',', ':')).encode()).hexdigest()[:12]
def anim_paths(character, clip, key):
    cid = hashlib.sha1(clip.encode()).hexdigest()[:12]
    # Keep clip GLBs directly in ANIM_DIR: SixNG writes their external texture PNGs beside the
    # GLB (`textures/ttpf/…`), which the /textures/ route serves from ANIM_DIR.
    base = os.path.join(ANIM_DIR, f'clip-{character}-{cid}-{_key_hash(key)}')
    return base + '.glb', base + '.json'
def resolve_anim_clip(character, clip_spec=None):
    clips = ANIM_CLIPS_BY_CHAR.get(character) or []
    if not clips:
        raise ValueError('no animation catalog for ' + str(character))
    if not clip_spec:
        return clips[0]['clip']
    if clip_spec in {x['clip'] for x in clips}:
        return clip_spec
    # Allow a catalog label (case-insensitive) as a convenience for API callers.
    low = str(clip_spec).strip().lower()
    for x in clips:
        if x.get('label', '').lower() == low:
            return x['clip']
    raise ValueError('unknown animation clip: ' + str(clip_spec)[:120])
anim_lock = threading.Lock()
VENDOR_DIR = os.path.join(ROOT, 'tools/vendor')
PREVIEW_PALETTES = '/tmp/modtool-palettes'
# Source ped-parts slots grouped into workbench slots. Existing groups preserve the nine shared
# names (shades/specs/goggles -> glasses, neck -> necklace); the rest expose the remaining wardrobe
# accessories from ped-parts instead of hiding them behind the original 15-slot rail.
SLOT_GROUPS = {
    'piercing': ('piercing',),
    'mask': ('mask',),
    'wraps': ('wrapbalaclava', 'wrapbandana', 'wrapneckgaiter'),
    'gloves': ('gloves',),
    'socks': ('sockssports',),
    'belt': ('beltattachmentmilitary', 'apronwaist'),
    'rings': ('ringsassort',),
    'neckwear': ('neckweartie',),
    'headphones': ('headphonesinner', 'headphonesover'),
    'armor': ('armorarmswat', 'armortorsolaw', 'armortorsomilitary', 'armortorsoswat'),
    'fingernails': ('fingernailsnatural',),
    'toenails': ('toenailsnatural',),
    'anklets': ('ankletsprison',),
    'camera helmet': ('camerahelmet',),
    'sports light': ('lightssports',),
    'name tag': ('tagname',),
    'bodice': ('bodicebustier', 'bodicecorset'),
    'gilets': ('gilethivis', 'gilettactical'),
}
RAW_TO_GROUP = {raw: group for group, raws in SLOT_GROUPS.items() for raw in raws}
SLOTS = ('top', 'outer', 'bottom', 'feet', 'glasses', 'hat', 'bag', 'bracelet', 'watch', 'necklace') + tuple(SLOT_GROUPS) + (
         'body', 'hair', 'hair colour', 'brows', 'lashes')
BARBER_SLOTS = {'style': 'hair', 'colour': 'hair colour', 'brows': 'brows', 'lashes': 'lashes'}
BARBER_FLAGS = {'hair': '--style', 'hair colour': '--colour', 'brows': '--brows', 'lashes': '--lashes'}
BARBER_CACHE = {}

_HAIR_COLOURS = None

def hair_rgb(name):
    global _HAIR_COLOURS
    if _HAIR_COLOURS is None:
        try:
            _HAIR_COLOURS = json.load(open(os.path.join(TOOLS, 'hair_colours.json'))).get('items', {})
        except Exception:
            _HAIR_COLOURS = {}
    n = (name or '').lower()
    for v in _HAIR_COLOURS.values():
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

def load_barber():
    global BARBER_CACHE
    who = context()['who']
    if who in BARBER_CACHE:
        return BARBER_CACHE[who]
    sys.path.insert(0, os.path.join(ROOT, 'cache/save-tools/save-garage/engine'))
    out = {}
    try:
        import barber
        offer = barber.OFFER[who]
        for kind, slot in BARBER_SLOTS.items():
            out[slot] = []
            for o in offer.get(kind, []):
                if slot == 'hair colour':
                    rgb = hair_rgb(o['name'])
                elif slot == 'hair':
                    h = int(o['id'], 16)
                    rgb = [84 + h % 46, 66 + (h >> 8) % 40, 62 + (h >> 16) % 44]
                else:
                    rgb = [66, 56, 52]
                out[slot].append({'item': o['id'], 'drawable': o['name'], 'slot': slot,
                                  'colour_tag': '', 'palette': '', 'rows': [], 'rgb': rgb, 'barber': True})
    except Exception as e:
        print('[workbench] barber offer unavailable:', e, flush=True)
    BARBER_CACHE[who] = out
    return out
TAG_RGB = {'black': [34, 37, 43], 'white': [232, 230, 224], 'blue': [64, 110, 210], 'grey': [126, 132, 142],
           'brown': [132, 82, 48], 'red': [205, 56, 62], 'olive': [116, 124, 62], 'khaki': [176, 150, 96],
           'yellow': [240, 204, 64], 'orange': [242, 138, 48], 'navy': [32, 48, 98], 'pink': [236, 120, 160],
           'purple': [136, 82, 196], 'gold': [208, 168, 68], 'silver': [190, 194, 200], 'cream': [224, 214, 190]}

from hair_params import DEFAULT_HAIR_PARAM_SET, hair_shader_payload  # noqa: E402

lock = threading.Lock()
render_state = {'busy': False, 'pending': False, 'last': 0.0, 'error': '', 'preview_ts': 0.0, 'glb_ts': 0.0}
verify_state = {'busy': False, 'result': '', 'error': '', 'id': 0}
render_settings = {'renderer': 'ray', 'bounces': 1, 'shadows': True, 'spp': 1, 'fps_cap': 0, 'render_scale': 0.67, 'upscaler': 'fsr'}
# The default preview is the clean original-story look (SixNG outfit 0), not the save's worn/modded
# stack; any save edit or the "Saved outfit" selector switches back to the saved outfit.
preview_mode = 'story'

def set_preview_mode(mode):
    global preview_mode
    preview_mode = 'save' if mode == 'save' else 'story'


def look_def(cid=None):
    return LOOK_OUTFITS[cid or look_state['character']]

def context():
    c = look_def()
    return {'character': c['id'], 'name': c['name'], 'who': c['who'], 'model': c['model'],
            'parts': PARTS_BY_CHAR[c['id']], 'anim': True}

def quick_look_payload():
    c = look_def()
    idx = look_state['outfit']
    if not 0 <= idx < len(c['outfits']):
        idx = c['default_outfit']
    o = c['outfits'][idx]
    chars = []
    for cid, d in LOOK_OUTFITS.items():
        chars.append({
            'id': cid, 'name': d['name'], 'count': len(d['outfits']),
            'default_outfit': d['default_outfit'], 'model': d['model'], 'who': d['who'],
            'outfits': [{'index': x['index'], 'id': x['id'], 'label': x['label']} for x in d['outfits']],
            'anim_count': len(ANIM_CATALOGS_BY_CHAR[cid]),
            'anim_version': ANIM_VERSION_BY_CHAR[cid],
        })
    return {
        'character': c['id'], 'name': c['name'], 'outfit': idx,
        'outfit_id': o['id'], 'label': o['label'],
        'model': c['model'], 'who': c['who'],
        'outfits': [{'index': x['index'], 'id': x['id'], 'label': x['label']} for x in c['outfits']],
        'characters': chars,
    }


def load_catalogue():
    pj = json.load(open(context()['parts']))
    pj = pj.get('set', pj)
    from PIL import Image
    palette_cache = {}
    out = {}
    for part in pj['parts']:
        slot = part.get('slot', '?')
        if slot.startswith(('shades', 'specs')) or slot == 'gogglestactical':
            slot = 'glasses'
        elif slot == 'neck':
            slot = 'necklace'
        elif slot in RAW_TO_GROUP:
            slot = RAW_TO_GROUP[slot]
        for v in part.get('variants', []):
            item = v['item']
            t = v.get('tint') or {}
            pe = out.setdefault(slot, {}).setdefault(item, {
                'item': item, 'drawable': part['drawable'], 'slot': slot,
                'colour_tag': v.get('colour_tag', ''), 'palette': '', 'rows': [], 'rgb': None,
            })
            if pe['rgb'] is None:
                pe['rgb'] = TAG_RGB.get((v.get('colour_tag') or '').lower())
            if t.get('palette_name') and t.get('rows'):
                pe['palette'] = t['palette_name']
                pe['rows'] = t['rows']
                path = os.path.join(PALETTES, t['palette_name'] + '.png')
                try:
                    if t['palette_name'] not in palette_cache:
                        palette_cache[t['palette_name']] = Image.open(path).convert('RGB')
                    im = palette_cache[t['palette_name']]
                    r, g, b = im.getpixel((20, t['rows'][0] % im.height))
                    pe['rgb'] = [r, g, b]
                except Exception:
                    pass
    # Body-shape slider options: one kit option per slider value, grouped as slot `body`.
    slider_path = os.path.join(ROOT, 'cache/save-tools/save-garage/engine/bodysliders.json')
    if os.path.exists(slider_path):
        try:
            for sl in json.load(open(slider_path)).get('sliders', []):
                for value, kit in sl.get('opts', []):
                    out.setdefault('body', {}).setdefault(kit, {
                        'item': kit, 'drawable': f"{sl['name']} = {value:g}", 'slot': 'body',
                        'colour_tag': '', 'palette': '', 'rows': [], 'rgb': [92, 104, 122],
                        'slider': sl['id'],
                    })
        except Exception as e:
            print('[workbench] body sliders unavailable:', e, flush=True)
    return out


def body_dials_payload():
    """Current body-shape slider kits from the look records + dial definitions for the Body slot."""
    import body_dial as BD
    import save_view
    _, sliders, _ = BD.load_sliders()
    ver, vdir = BD.newest_save(save_view.SAVES)
    blob = os.path.join(vdir, '0')
    import gta6_save_tool as S
    jsav, _, _ = S.decrypt_save(open(blob, 'rb').read(), log=lambda *a, **k: None)
    shape = BD.read_shape(jsav, context()['who'])
    info = BD.parse_shape(shape, sliders)
    out = []
    for sl in sliders:
        cur = info.get(sl['id'])
        name = sl['name']
        group = ('Weight' if name.startswith('Weight: ') else
                 'Muscle' if name.startswith('Muscle: ') else
                 'Other' if name.startswith('Other: ') else 'Shape')
        amounts = [round(float(v), 4) for v, _ in sl['opts']]
        diffs = [round(b - a, 4) for a, b in zip(amounts, amounts[1:]) if b > a]
        out.append({
            'id': sl['id'], 'name': name, 'group': group,
            'min': amounts[0], 'max': amounts[-1], 'step': min(diffs) if diffs else 0.1,
            'opts': amounts,
            'current': None if cur is None else cur['amount'],
            'kit': None if cur is None else cur['kit'],
        })
    weights = [x for x in out if x['group'] == 'Weight']
    all_set = all(x['current'] is not None for x in weights)
    common = {x['current'] for x in weights}
    weight = next(iter(common)) if all_set and len(common) == 1 else None
    return {'sliders': out, 'weight': weight,
            'weight_default': all(x['current'] is None for x in weights)}


def worn_state():
    sys.path.insert(0, TOOLS)
    import save_view
    who = context()['who']
    ver, kits = save_view.worn_kits(who)
    _, active = save_view.worn_kits(who, active_only=True)
    return ver, kits, active


def state_payload():
    cat = load_catalogue()
    barber = load_barber()
    ver, kits, active = worn_state()
    idx = {}
    for slot, d in cat.items():
        for item, pe in d.items():
            idx.setdefault(item, []).append(pe)
    worn = []
    cur = {}
    for k in kits:
        for pe in idx.get(k, []):
            worn.append(pe)
    for k in active:
        for pe in idx.get(k, []):
            cur.setdefault(pe['slot'], pe['item'])
    for slot, items in barber.items():
        ids = {i['item']: i for i in items}
        for k in kits:
            if k in ids:
                cur.setdefault(slot, k)
                worn.append(ids[k])
                break
    slots = []
    for s in SLOTS:
        if s in barber:
            cur_item = cur.get(s, '')
            items = sorted(barber[s], key=lambda x: (x['item'] != cur_item, x['drawable'], x['item']))
            slots.append({'name': s, 'current': cur_item, 'items': items})
            continue
        if s not in cat:
            continue
        cur_item = cur.get(s, '')
        items = sorted(cat[s].values(), key=lambda x: (x['item'] != cur_item, x['drawable'], x['item']))
        slots.append({'name': s, 'current': cur_item, 'items': items})
    try:
        body_dials = body_dials_payload()
    except Exception as e:
        body_dials = {'error': str(e), 'sliders': [], 'weight': None, 'weight_default': True}
    c = context()
    return {
        'save_version': ver, 'character': c['name'], 'character_id': c['character'],
        'who': c['who'], 'model': c['model'], 'anim_available': c['anim'],
        'quick_look': quick_look_payload(),
        'slots': slots, 'worn': worn, 'worn_kits': len(kits),
        'preview': '/preview.png?t=' + str(int(render_state.get('preview_ts', 0) * 1000)),
        'glb_ready': os.path.exists(LOOK_GLB) and render_state.get('glb_ts', 0) >= 0,
        'rendering': render_state['busy'],
        'settings': render_settings,
        'hair_shader': hair_shader_payload(),
        'preview_mode': preview_mode,
        'animations': ANIM_CATALOGS_BY_CHAR[c['character']],
        'anim_version': ANIM_VERSION_BY_CHAR[c['character']],
        'body_dials': body_dials,
    }


def start_verify():
    with lock:
        if verify_state['busy']:
            return False
        verify_state['busy'] = True
        verify_state['result'] = ''
        verify_state['error'] = ''
        verify_state['id'] += 1
    def work():
        try:
            while True:
                with lock:
                    if not render_state['busy']:
                        break
                time.sleep(2)
            r = subprocess.run([sys.executable, os.path.join(TOOLS, 'run_dump.py'), '--timeout', '90'],
                               capture_output=True, text=True, timeout=260)
            out = (r.stdout + '\n' + r.stderr).strip()
            if r.returncode != 0:
                raise RuntimeError(out[-300:])
            last = next((l for l in reversed(out.splitlines()) if l.startswith('count=')), out[-200:])
            ids = last.split()[1:]
            try:
                _, _, active = worn_state()
            except Exception:
                active = []
            present = [k for k in active if k in ids]
            missing = [k for k in active if k not in ids]
            detail = f'{last.split()[0]} · {len(ids)} kits'
            if active:
                detail += f' · active {len(present)}/{len(active)}'
                if missing:
                    detail += ' (missing ' + ','.join(missing[:3]) + ')'
            with lock:
                verify_state['result'] = detail
        except Exception as e:
            with lock:
                verify_state['error'] = str(e)
        finally:
            with lock:
                verify_state['busy'] = False
    threading.Thread(target=work, daemon=True).start()
    return True

def start_render():
    with lock:
        if render_state['busy']:
            render_state['pending'] = True
            return True
        render_state['busy'] = True
        render_state['pending'] = False
        render_state['error'] = ''
    def one(c, settings, mode):
        args = [sys.executable, os.path.join(TOOLS, 'save_view.py'),
                '--out', PREVIEW, '--size', '1100x1100', '--web-glb', LOOK_GLB,
                '--who', c['who'], '--model', c['model'], '--parts', c['parts'],
                '--renderer', settings['renderer'],
                '--bounces', str(settings['bounces']),
                '--shadows', 'on' if settings['shadows'] else 'off',
                '--spp', str(settings['spp']),
                '--fps-cap', str(settings['fps_cap'])]
        if mode == 'story':
            args += ['--story-default']
        if os.path.isdir(PREVIEW_PALETTES):
            args += ['--palettes', PREVIEW_PALETTES]
        r = subprocess.run(args, capture_output=True, text=True)
        if r.returncode != 0:
            raise RuntimeError((r.stderr or r.stdout).strip()[-300:])
        fit = subprocess.run([sys.executable, os.path.join(TOOLS, 'preview_fit.py'),
                              '--in', PREVIEW, '--out', PREVIEW], capture_output=True, text=True)
        if fit.returncode != 0:
            raise RuntimeError((fit.stderr or fit.stdout).strip()[-300:])
        with lock:
            render_state['preview_ts'] = os.path.getmtime(PREVIEW)
            render_state['glb_ts'] = os.path.getmtime(LOOK_GLB) if os.path.exists(LOOK_GLB) else 0.0
    def work():
        try:
            while True:
                with lock:
                    c = context()
                    settings = dict(render_settings)
                    mode = preview_mode
                one(c, settings, mode)
                with lock:
                    if render_state.get('pending'):
                        render_state['pending'] = False
                        continue
                break
        except Exception as e:
            with lock:
                render_state['error'] = str(e)
                render_state['pending'] = False
        finally:
            with lock:
                render_state['busy'] = False
    threading.Thread(target=work, daemon=True).start()
    return True


def build_animation(clip=None):
    # Build/cache the skinned animated GLB for one clip of the current look. The key includes
    # mode, character, preview_ts, rev and the clip spec, so a finished clip file is immutable;
    # wait out an in-flight render and re-check context and preview_ts after building so a Quick
    # Look change during the build is never served as the old outfit. Returns (path, cache_hit).
    def current_key(clip_spec):
        c = context()
        return c, {'mode': preview_mode, 'character': c['character'],
                   'preview_ts': render_state.get('preview_ts'), 'rev': ANIM_REV, 'clip': clip_spec}
    hit = False
    glb_path = None
    for _ in range(4):
        t0 = time.time()
        while render_state.get('busy') and time.time() - t0 < 45:
            time.sleep(0.25)
        c = context()
        clip_spec = resolve_anim_clip(c['character'], clip)
        c, key = current_key(clip_spec)
        glb_path, key_path = anim_paths(c['character'], clip_spec, key)
        with anim_lock:
            try:
                old = json.load(open(key_path))
            except Exception:
                old = None
            if old == key and os.path.exists(glb_path):
                hit = True
            else:
                hit = False
                # Forget clip files from older export revisions (they are no longer served).
                for stale_js in glob.glob(os.path.join(ANIM_DIR, 'clip-*.json')):
                    try:
                        stale_key = json.load(open(stale_js))
                    except Exception:
                        stale_key = {}
                    if stale_key.get('rev') != ANIM_REV:
                        for stale in (stale_js, stale_js[:-5] + '.glb'):
                            try: os.remove(stale)
                            except OSError: pass
                os.makedirs(os.path.dirname(glb_path), exist_ok=True)
                args = [sys.executable, os.path.join(TOOLS, 'save_view.py'), '--anim-only', '--anim-glb', glb_path,
                        '--who', c['who'], '--model', c['model'], '--parts', c['parts'],
                        '--anim-clip', clip_spec]
                if preview_mode == 'story':
                    args.append('--story-default')
                r = subprocess.run(args, capture_output=True, text=True)
                if r.returncode != 0:
                    raise RuntimeError((r.stderr or r.stdout).strip()[-400:])
                try:
                    json.dump(key, open(key_path, 'w'))
                except Exception:
                    pass
                # Drop older preview versions of this same clip; keep the newly built pair.
                cid = hashlib.sha1(clip_spec.encode()).hexdigest()[:12]
                for stale in glob.glob(os.path.join(ANIM_DIR, f'clip-{c["character"]}-{cid}-*')):
                    if stale not in (glb_path, key_path):
                        try: os.remove(stale)
                        except OSError: pass
        c2 = context()
        if c2['character'] == c['character'] and preview_mode == key['mode'] \
                and render_state.get('preview_ts') == key['preview_ts']:
            return glb_path, hit
    return glb_path, hit


class Handler(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        print('[workbench] ' + fmt % args, flush=True)

    def send_json(self, obj, status=200, cache_control='no-store', headers=None):
        body = json.dumps(obj).encode()
        self.send_response(status)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(body)))
        self.send_header('Cache-Control', cache_control)
        for k, v in (headers or {}).items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(body)

    def send_file(self, path, ctype, cache_control='no-store', headers=None, etag=False):
        try:
            st = os.stat(path)
            data = open(path, 'rb').read()
        except OSError:
            self.send_error(404)
            return
        tag = f'"{st.st_mtime_ns:x}-{st.st_size:x}"'
        if etag and self.headers.get('If-None-Match') == tag:
            self.send_response(304)
            self.send_header('ETag', tag)
            self.send_header('Cache-Control', 'no-cache')
            self.end_headers()
            return
        self.send_response(200)
        self.send_header('Content-Type', ctype)
        self.send_header('Content-Length', str(len(data)))
        self.send_header('Cache-Control', cache_control)
        if etag:
            self.send_header('ETag', tag)
        for k, v in (headers or {}).items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        url = urlparse(self.path)
        path = url.path
        q = parse_qs(url.query)
        if path in ('/', '/index.html'):
            html = open(os.path.join(TOOLS, 'workbench.html')).read()
            try:
                st = json.dumps(state_payload())
                html = html.replace('__INITIAL_STATE__', st)
            except Exception as e:
                html = html.replace('__INITIAL_STATE__', 'null')
            data = html.encode()
            self.send_response(200)
            self.send_header('Content-Type', 'text/html; charset=utf-8')
            self.send_header('Content-Length', str(len(data)))
            self.send_header('Cache-Control', 'no-store')
            self.end_headers()
            self.wfile.write(data)
            return
        if path == '/api/state':
            try:
                return self.send_json(state_payload())
            except Exception as e:
                return self.send_json({'error': str(e)}, 500)
        if path == '/api/status':
            c = context()
            cdef = look_def()
            idx = look_state['outfit']
            if not 0 <= idx < len(cdef['outfits']):
                idx = cdef['default_outfit']
            o = cdef['outfits'][idx]
            with lock:
                st = {'rendering': render_state['busy'],
                    'preview_ts': render_state['preview_ts'], 'error': render_state['error'],
                    'glb_ready': os.path.exists(LOOK_GLB) and render_state.get('glb_ts', 0) >= 0,
                    'verify_busy': verify_state['busy'], 'verify_result': verify_state['result'],
                    'verify_error': verify_state['error'], 'verify_id': verify_state['id'],
                    'character_id': c['character'], 'character': c['name'], 'model': c['model'],
                    'who': c['who'], 'anim_available': c['anim'],
                    'quick_look': {'character': cdef['id'], 'outfit': idx, 'outfit_id': o['id'],
                                   'label': o['label']}}
            return self.send_json(st)
        if path == '/api/animations':
            cid = (q.get('character') or [look_state['character']])[0]
            if cid not in ANIM_CATALOGS_BY_CHAR:
                return self.send_json({'ok': False, 'error': 'unknown character'}, 404)
            ver = ANIM_VERSION_BY_CHAR[cid]
            payload = {'ok': True, 'character': cid, 'version': ver,
                       'count': len(ANIM_CATALOGS_BY_CHAR[cid]),
                       'animations': ANIM_CATALOGS_BY_CHAR[cid]}
            qv = (q.get('v') or [''])[0]
            cc = 'private, max-age=31536000, immutable' if qv == ver else 'no-store'
            return self.send_json(payload, cache_control=cc)
        if path == '/preview.png':
            return self.send_file(PREVIEW, 'image/png')
        if path == '/look.glb':
            if not os.path.exists(LOOK_GLB):
                return self.send_error(404)
            return self.send_file(LOOK_GLB, 'model/gltf-binary')
        if path == '/look-anim.glb':
            clip_q = (q.get('clip') or [''])[0] or None
            try:
                c = context()
                clip = resolve_anim_clip(c['character'], clip_q)
                anim_glb, hit = build_animation(clip)
            except ValueError as e:
                return self.send_json({'ok': False, 'error': str(e)}, 400)
            except Exception as e:
                return self.send_json({'ok': False, 'error': str(e)}, 500)
            if not os.path.exists(anim_glb):
                return self.send_error(404)
            immutable = bool(q.get('clip') and q.get('p') and q.get('rev'))
            return self.send_file(anim_glb, 'model/gltf-binary',
                                  cache_control='private, max-age=31536000, immutable' if immutable else 'no-store',
                                  headers={'X-Animation-Cache': 'hit' if hit else 'miss'})
        if path in ('/viewer.js', '/rtviewer.js'):
            return self.send_file(os.path.join(TOOLS, path.lstrip('/')), 'text/javascript; charset=utf-8')
        if path.startswith('/textures/'):
            rel = os.path.normpath(path[len('/textures/'):])
            if rel.startswith('..') or os.path.isabs(rel):
                return self.send_error(404)
            target = os.path.join(ANIM_DIR, 'textures', rel)
            if not os.path.isfile(target):
                return self.send_error(404)
            ctype = 'image/png' if target.endswith('.png') else 'application/octet-stream'
            return self.send_file(target, ctype, cache_control='no-cache', etag=True)
        if path.startswith('/vendor/'):
            rel = os.path.normpath(path[len('/vendor/'):])
            if rel.startswith('..') or os.path.isabs(rel):
                return self.send_error(404)
            target = os.path.join(VENDOR_DIR, rel)
            if not os.path.isfile(target):
                return self.send_error(404)
            ctype = 'text/javascript; charset=utf-8' if target.endswith('.js') else ('text/plain; charset=utf-8' if target.endswith('LICENSE') else 'application/octet-stream')
            return self.send_file(target, ctype)
        self.send_error(404)

    def do_POST(self):
        path = self.path.split('?')[0]
        n = int(self.headers.get('Content-Length', 0) or 0)
        try:
            body = json.loads(self.rfile.read(n) or b'{}')
        except Exception:
            return self.send_json({'ok': False, 'error': 'bad json'}, 400)
        if path == '/api/render':
            start_render()
            return self.send_json({'ok': True})
        if path == '/api/quick-look':
            cid = body.get('character') or look_state['character']
            if cid not in LOOK_OUTFITS:
                return self.send_json({'ok': False, 'error': 'unknown character'}, 400)
            cdef = LOOK_OUTFITS[cid]
            if body.get('outfit') is None:
                idx = look_outfit_by_char.get(cid, cdef['default_outfit'])
            else:
                try:
                    idx = int(body['outfit'])
                except (TypeError, ValueError):
                    return self.send_json({'ok': False, 'error': 'outfit must be an index'}, 400)
            if not 0 <= idx < len(cdef['outfits']):
                return self.send_json({'ok': False, 'error': f'outfit out of range 0..{len(cdef["outfits"]) - 1}'}, 400)
            r = subprocess.run([sys.executable, os.path.join(TOOLS, 'quick_look.py'),
                                '--character', cid, '--outfit', str(idx), '--json'],
                               capture_output=True, text=True)
            if r.returncode != 0:
                msg = (r.stderr or r.stdout or 'quick look failed').strip().splitlines()[-1]
                return self.send_json({'ok': False, 'error': msg[:400]}, 400)
            try:
                info = json.loads(r.stdout.strip().splitlines()[-1])
            except Exception:
                info = {'ok': True, 'character': cid, 'outfit': idx, 'label': cdef['outfits'][idx]['label']}
            look_state['character'] = cid
            look_state['outfit'] = idx
            look_outfit_by_char[cid] = idx
            set_preview_mode('save')
            if body.get('render', True):
                start_render()
            return self.send_json({'ok': True, 'character': cid, 'character_name': cdef['name'],
                                   'model': cdef['model'], 'who': cdef['who'],
                                   'anim_available': True, 'outfit': idx, 'quick_look': quick_look_payload(),
                                   'label': info.get('label') or cdef['outfits'][idx]['label'],
                                   'message': f"{cdef['name']} · outfit {idx + 1}/{len(cdef['outfits'])} — {info.get('label', '')}"})
        if path == '/api/preview-mode':
            mode = body.get('mode')
            if mode not in ('story', 'save'):
                return self.send_json({'ok': False, 'error': 'mode must be story or save'}, 400)
            set_preview_mode(mode)
            start_render()
            return self.send_json({'ok': True, 'preview_mode': preview_mode})
        if path == '/api/settings':
            renderer = body.get('renderer', render_settings['renderer'])
            if renderer not in ('ray', 'raster'):
                return self.send_json({'ok': False, 'error': 'renderer must be ray or raster'}, 400)
            render_settings['renderer'] = renderer
            render_settings['bounces'] = max(0, min(16, int(body.get('bounces', render_settings['bounces']))))
            render_settings['shadows'] = bool(body.get('shadows', render_settings['shadows']))
            render_settings['spp'] = 2 if int(body.get('spp', render_settings['spp'])) >= 2 else 1
            render_settings['fps_cap'] = max(0, int(body.get('fps_cap', render_settings['fps_cap'])))
            try:
                render_settings['render_scale'] = max(0.25, min(1.0, float(body.get('render_scale', render_settings.get('render_scale', 0.67)))))
            except (TypeError, ValueError):
                return self.send_json({'ok': False, 'error': 'render_scale must be a number'}, 400)
            upscaler = body.get('upscaler', render_settings.get('upscaler', 'fsr'))
            if upscaler not in ('fsr', 'linear'):
                return self.send_json({'ok': False, 'error': 'upscaler must be fsr or linear'}, 400)
            render_settings['upscaler'] = upscaler
            start_render()
            return self.send_json({'ok': True, 'settings': render_settings})
        if path == '/api/verify':
            return self.send_json({'ok': start_verify()})
        if path == '/api/body':
            action = body.get('action')
            who = context()['who']
            args = [sys.executable, os.path.join(TOOLS, 'body_dial.py'), '--who', who, '--json']
            if action == 'weight':
                if 'value' not in body:
                    return self.send_json({'ok': False, 'error': 'value required'}, 400)
                args += ['--weight', str(body['value'])]
            elif action == 'set':
                if not body.get('slider') or 'value' not in body:
                    return self.send_json({'ok': False, 'error': 'slider and value required'}, 400)
                args += ['--set', f"{body['slider']}={body['value']}"]
            elif action == 'reset':
                args += ['--reset']
            else:
                return self.send_json({'ok': False, 'error': 'action must be weight, set or reset'}, 400)
            r = subprocess.run(args, capture_output=True, text=True)
            if r.returncode != 0:
                msg = (r.stderr or r.stdout or 'body dial failed').strip().splitlines()[-1]
                return self.send_json({'ok': False, 'error': msg[:300]}, 400)
            try:
                result = json.loads(r.stdout.strip().splitlines()[-1])
            except Exception:
                result = {'ok': True}
            set_preview_mode('save')
            start_render()
            if action == 'weight':
                msg = f"Body weight dial set to {float(body['value']):g} — wrote {', '.join(result.get('records', []))} look record(s)"
            elif action == 'set':
                sdef = next((x for x in result.get('sliders', {}).values() if x.get('kit')), None)
                msg = f"Body dial set — wrote {', '.join(result.get('records', []))} look record(s)"
            else:
                msg = 'Body dials reset — slider kits removed'
            return self.send_json({'ok': True, 'message': msg, 'result': result})
        if path == '/api/apply':
            slot, item = body.get('slot'), body.get('item')
            if not slot or not item:
                return self.send_json({'ok': False, 'error': 'slot and item required'}, 400)
            ver, kits, active = worn_state()
            cat = load_catalogue()
            who = context()['who']
            if slot in BARBER_FLAGS:
                cmd = [sys.executable, os.path.join(TOOLS, 'hair.py'), BARBER_FLAGS[slot], item, '--who', who]
                r = subprocess.run(cmd, capture_output=True, text=True)
                out = (r.stdout + '\n' + r.stderr).strip()
                ok = r.returncode == 0 and 'wrote' in out
            else:
                current = ''
                for pe in cat.get(slot, {}).values():
                    if pe['item'] in active:
                        current = pe['item']
                        break
                if slot == 'body':
                    # Replace the active option of the same slider, then add the clicked option.
                    cat_body = load_catalogue().get('body', {})
                    chosen = cat_body.get(item, {})
                    sid = chosen.get('slider')
                    same = {k for k, pe in cat_body.items() if pe.get('slider') == sid}
                    old = [k for k in active if k in same]
                    if old == [item]:
                        ok = True
                        out = f'body slider already set to {chosen.get("drawable", item)}'
                    else:
                        log = []
                        for k in old:
                            r = subprocess.run([sys.executable, os.path.join(TOOLS, 'save_dial.py'),
                                                '--remove-kit', k, '--who', who], capture_output=True, text=True)
                            log.append(((r.stdout or '') + (r.stderr or '')).strip())
                        if item not in old:
                            r = subprocess.run([sys.executable, os.path.join(TOOLS, 'save_dial.py'),
                                                '--add-kit', item, '--who', who], capture_output=True, text=True)
                            log.append(((r.stdout or '') + (r.stderr or '')).strip())
                        out = '\n'.join(log).strip()
                        ok = 'wrote' in out
                elif not current:
                    args = [sys.executable, os.path.join(TOOLS, 'save_dial.py'), '--add-kit', item, '--who', who]
                    r = subprocess.run(args, capture_output=True, text=True)
                    out = (r.stdout + '\n' + r.stderr).strip()
                else:
                    args = [sys.executable, os.path.join(TOOLS, 'save_dial.py'), '--item', item, '--from', current, '--who', who]
                    r = subprocess.run(args + ['--state', 'auto'], capture_output=True, text=True)
                    out = (r.stdout + '\n' + r.stderr).strip()
                    if r.returncode != 0 or 'not in wearstates' in out or 'save_dial failed' in out:
                        r = subprocess.run(args, capture_output=True, text=True)
                        out = (r.stdout + '\n' + r.stderr).strip()
                ok = r.returncode == 0 and 'wrote' in out
            if ok:
                set_preview_mode('save')
                start_render()
            return self.send_json({'ok': ok, 'message': out.splitlines()[-1] if out else ''})
        if path == '/api/own':
            item = body.get('item')
            if not item:
                return self.send_json({'ok': False, 'error': 'item required'}, 400)
            r = subprocess.run([sys.executable, os.path.join(TOOLS, 'own_item.py'), '--item', item,
                                '--who', context()['who']], capture_output=True, text=True)
            out = (r.stdout + '\n' + r.stderr).strip()
            ok = r.returncode == 0 and 'wrote' in out
            return self.send_json({'ok': ok, 'message': out.splitlines()[-1] if out else ''})
        if path == '/api/colour-reset':
            for p in ('/tmp/gtav-upper/textures.rpf',):
                if os.path.exists(p):
                    os.remove(p)
            if os.path.isdir(PREVIEW_PALETTES):
                shutil.rmtree(PREVIEW_PALETTES, ignore_errors=True)
            set_preview_mode('save')
            start_render()
            return self.send_json({'ok': True, 'message': 'palette reset; re-rendering'})
        if path == '/api/remove':
            item = body.get('item')
            if not item:
                return self.send_json({'ok': False, 'error': 'item required'}, 400)
            r = subprocess.run([sys.executable, os.path.join(TOOLS, 'save_dial.py'),
                                '--remove-kit', item, '--who', context()['who']], capture_output=True, text=True)
            out = (r.stdout + '\n' + r.stderr).strip()
            ok = r.returncode == 0 and 'removed kit' in out
            if ok:
                set_preview_mode('save')
                start_render()
            return self.send_json({'ok': ok, 'message': out.splitlines()[-1] if out else ''})
        if path == '/api/colour':
            item, rgb = body.get('item'), (body.get('rgb') or '').lstrip('#')
            if not item or len(rgb) != 6:
                return self.send_json({'ok': False, 'error': 'item and 6-digit rgb required'}, 400)
            cat = load_catalogue()
            pe = next((p for d in cat.values() for p in d.values() if p['item'] == item and p['palette']), None)
            if not pe:
                return self.send_json({'ok': False, 'error': 'item has no tint palette'}, 400)
            src = '/tmp/gtav-upper/textures.rpf' if os.path.exists('/tmp/gtav-upper/textures.rpf') else '/mnt/nvme/gta6-source/textures.rpf'
            out = '/tmp/palette-ui-new.rpf'
            cmd = [sys.executable, os.path.join(TOOLS, 'palette_patch.py'), '--palette', pe['palette'],
                   '--rows', ','.join(map(str, pe['rows'])), '--rgb', rgb, '--source', src,
                   '--out', out, '--preview-dir', PREVIEW_PALETTES]
            r = subprocess.run(cmd, capture_output=True, text=True)
            if r.returncode != 0:
                return self.send_json({'ok': False, 'error': (r.stderr or r.stdout).strip()[-300:]})
            os.makedirs('/tmp/gtav-upper', exist_ok=True)
            shutil.copyfile(out, '/tmp/gtav-upper/textures.rpf')
            set_preview_mode('save')
            start_render()
            return self.send_json({'ok': True, 'message': (r.stdout or '').strip()[-160:]})


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--host', default='127.0.0.1')
    ap.add_argument('--port', type=int, default=8770)
    a = ap.parse_args()
    if not os.path.exists('/tmp/gtav-upper/textures.rpf') and os.path.isdir(PREVIEW_PALETTES):
        shutil.rmtree(PREVIEW_PALETTES, ignore_errors=True)
    if os.path.exists(PREVIEW):
        render_state['preview_ts'] = os.path.getmtime(PREVIEW)
    if os.path.exists(LOOK_GLB):
        render_state['glb_ts'] = os.path.getmtime(LOOK_GLB)
    elif os.path.exists('/tmp/wb-preview.png'):
        shutil.copyfile('/tmp/wb-preview.png', PREVIEW)
        render_state['preview_ts'] = os.path.getmtime(PREVIEW)
    srv = ThreadingHTTPServer((a.host, a.port), Handler)
    print(f'[workbench] http://{a.host}:{a.port}', flush=True)
    srv.serve_forever()


if __name__ == '__main__':
    main()
