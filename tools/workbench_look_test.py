#!/usr/bin/env python3
"""Browser test of the workbench Quick Look outfit slider (Lucia / Mandy / Jason).

    python3 tools/workbench_look_test.py [port]   # workbench server must be running (default 8770)

Checks the character selector, Mandy defaulting to her bikini, the range slider changing
outfits, Jason's model switch and the disabled animation panel outside Lucia.  The request
is sent with render=false so the test does not wait for a full ray-traced re-render; the save
is backed up first and restored byte-for-byte afterwards.
"""
from playwright.sync_api import sync_playwright
import glob, json, os, re, shutil, sys, tempfile, time, urllib.request

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8770
EXE = '/home/lynxnathan/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome'
SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves')

def api(path, data=None):
    url = f'http://127.0.0.1:{PORT}{path}'
    if data is None:
        return json.load(urllib.request.urlopen(url))
    req = urllib.request.Request(url, data=json.dumps(data).encode(),
                                 headers={'Content-Type': 'application/json'})
    return json.load(urllib.request.urlopen(req))

def newest_vdir():
    dirs = sorted(glob.glob(os.path.join(SAVES, '*', '*', 'SARC0015~*')))
    vers = [(int(re.search(r'/v(\d+)$', d).group(1)), d)
            for d in glob.glob(os.path.join(dirs[0], 'v*')) if os.path.isfile(os.path.join(d, '0'))]
    return max(vers)[1]

def main():
    vdir = newest_vdir()
    tmp = tempfile.mkdtemp(prefix='wb-look-test-')
    for f in ('0', '1'):
        if os.path.exists(os.path.join(vdir, f)):
            shutil.copy2(os.path.join(vdir, f), os.path.join(tmp, f))
    initial = api('/api/state').get('quick_look') or {}
    failed = []
    def check(name, cond, detail=''):
        if cond:
            print('  ok   ', name, flush=True)
        else:
            print('  FAIL ', name, detail, flush=True)
            failed.append(name)
    try:
        with sync_playwright() as p:
            b = p.chromium.launch(executable_path=EXE, headless=True,
                                  args=['--no-sandbox', '--use-gl=angle', '--use-angle=swiftshader', '--enable-webgl'])
            page = b.new_page(viewport={'width': 1440, 'height': 900})
            errors = []
            page.on('console', lambda m: errors.append(m.type + ': ' + m.text) if m.type == 'error' else None)
            page.on('pageerror', lambda e: errors.append('pageerror: ' + str(e)))
            def quiet(route):
                req = route.request
                data = json.loads(req.post_data or '{}')
                data['render'] = False
                route.continue_(post_data=json.dumps(data))
            page.route('**/api/quick-look', quiet)
            page.goto(f'http://127.0.0.1:{PORT}/', wait_until='load')
            page.wait_for_selector('#quick-look .ql-char', timeout=15000)
            def snap():
                return page.evaluate("""() => ({
                  chars: [...document.querySelectorAll('.ql-char')].map(x => [x.dataset.char, x.textContent, x.classList.contains('active')]),
                  label: document.getElementById('ql-label').textContent,
                  count: document.getElementById('ql-count').textContent,
                  slider: [document.getElementById('ql-slider').min, document.getElementById('ql-slider').max, document.getElementById('ql-slider').value],
                  crumb: document.getElementById('crumb-name').textContent,
                  model: document.getElementById('crumb-model').textContent,
                  stage: document.getElementById('stage-name').textContent,
                  stageMode: document.getElementById('stage-mode').textContent,
                  animDisabled: document.getElementById('anim-play').disabled,
                  animStatus: document.getElementById('anim-status').textContent,
                  quick: document.getElementById('quick-look') ? true : false
                })""")
            def wait_for(pred, timeout=20):
                t0 = time.time()
                while time.time() - t0 < timeout:
                    page.wait_for_timeout(150)
                    s = snap()
                    if pred(s):
                        return s
                return snap()
            s0 = snap()
            check('quick look panel present with character choices',
                  s0['quick'] and [c[0] for c in s0['chars']] == ['lucia', 'mandy', 'jason']
                  and [c[1] for c in s0['chars']] == ['Lucia', 'Mandy', 'Jason'],
                  str(s0['chars']))
            check('initial quick look matches server state',
                  s0['crumb'] == (initial.get('name') or 'Lucia') and s0['count'].endswith('/' + str(len(initial.get('outfits') or []))),
                  str((s0['crumb'], initial)))
            # Mandy defaults to her bikini outfit (index 1 of 9)
            page.click('.ql-char[data-char="mandy"]')
            s1 = wait_for(lambda s: s['crumb'] == 'Mandy' and 'bikini' in s['label'].lower())
            check('Mandy quick look opens on her bikini outfit',
                  s1['crumb'] == 'Mandy' and s1['model'] == 'cs_mandy'
                  and 'bikini' in s1['label'].lower() and s1['count'] == '2/9'
                  and s1['slider'] == ['0', '8', '1']
                  and any(c[0] == 'mandy' and c[2] for c in s1['chars']), str(s1))
            st1 = api('/api/state')
            check('server context is Mandy and save holds the bikini look',
                  st1['character_id'] == 'mandy' and st1['model'] == 'cs_mandy'
                  and st1['quick_look']['outfit'] == 1 and st1['quick_look']['outfit_id'] == '181b1544'
                  and any(w['drawable'].startswith('brabikini') for w in st1['worn']),
                  str([w['drawable'] for w in st1['worn'][:8]]))
            # range slider change to Mandy outfit 0 then back to 1
            page.evaluate("""() => { const el = document.getElementById('ql-slider'); el.value = '0';
                                     el.dispatchEvent(new Event('input', {bubbles:true}));
                                     el.dispatchEvent(new Event('change', {bubbles:true})); }""")
            s2 = wait_for(lambda s: s['count'] == '1/9' and 'shorts jeans' in s['label'].lower()
                          and '1/9' in s['stageMode'], 25)
            check('slider changes Mandy outfit and applies it',
                  s2['count'] == '1/9' and 'shorts jeans' in s2['label'].lower()
                  and '1/9' in s2['stageMode']
                  and api('/api/state')['quick_look']['outfit'] == 0, str(s2))
            page.evaluate("""() => { const el = document.getElementById('ql-slider'); el.value = '1';
                                     el.dispatchEvent(new Event('input', {bubbles:true}));
                                     el.dispatchEvent(new Event('change', {bubbles:true})); }""")
            s3 = wait_for(lambda s: s['count'] == '2/9' and 'bikini' in s['label'].lower()
                          and '2/9' in s['stageMode'], 25)
            check('slider returns to the bikini outfit',
                  s3['count'] == '2/9' and 'bikini' in s3['label'].lower()
                  and '2/9' in s3['stageMode'] and api('/api/state')['quick_look']['outfit'] == 1, str(s3))
            # Jason: male model, 232 outfits, animation panel disabled
            page.click('.ql-char[data-char="jason"]')
            s4 = wait_for(lambda s: s['crumb'] == 'Jason' and s['slider'][1] == '231', 25)
            check('Jason switches the model and outfit slider range',
                  s4['crumb'] == 'Jason' and s4['model'] == 'player_story000_01'
                  and s4['count'] == '1/232' and s4['slider'] == ['0', '231', '0']
                  and s4['animDisabled'] and 'Lucia' in s4['animStatus'], str(s4))
            stj = api('/api/state')
            check('server state is Jason with animation unavailable',
                  stj['character_id'] == 'jason' and stj['model'] == 'player_story000_01'
                  and stj['anim_available'] is False and stj['animations'] == []
                  and any(w['drawable'] == 'shorts_cargo_mr1' or 'cargo' in w['drawable'] for w in stj['worn']),
                  str([w['drawable'] for w in stj['worn'][:8]]))
            # Lucia: story model, 272 outfits, animation available again
            page.click('.ql-char[data-char="lucia"]')
            s5 = wait_for(lambda s: s['crumb'] == 'Lucia' and s['slider'][1] == '271', 25)
            check('Lucia switches back to the story model and 272-outfit slider',
                  s5['crumb'] == 'Lucia' and s5['model'] == 'player_story000_00'
                  and s5['count'] == '1/272' and s5['slider'] == ['0', '271', '0']
                  and not s5['animDisabled'] and 'rest' in s5['animStatus'].lower(), str(s5))
            check('no console errors', not errors, str(errors[:5]))
            b.close()
    finally:
        # put the save back exactly as it was before this test
        for f in ('0', '1'):
            src = os.path.join(tmp, f)
            if os.path.exists(src):
                shutil.copy2(src, os.path.join(vdir, f))
        shutil.rmtree(tmp, ignore_errors=True)
    print(json.dumps({'checks_failed': failed,
                      'initial': {k: initial.get(k) for k in ('character', 'outfit', 'label')}}))
    raise SystemExit(1 if failed else 0)

if __name__ == '__main__':
    main()
