#!/usr/bin/env python3
"""Browser test of the workbench Quick Look accordion (Lucia / Mandy / Jason / Shirley / Celine).

    python3 tools/workbench_look_test.py [port]   # workbench server must be running (default 8770)

Checks clickable character accordions with outfit lists (no range slider), Mandy defaulting to her
bikini, filtering Lucia's 272 outfits, immediate optimistic selection and coalesced queueing while
a selection is in flight, and animation controls/clip options enabled for every character. Quick
look requests are sent with render=false so the test does not wait for ray-traced re-renders; the
save is backed up first and restored byte-for-byte afterwards.
"""
from playwright.sync_api import sync_playwright
import glob, json, os, re, shutil, sys, tempfile, time, urllib.request

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8770
EXE = '/home/lynxnathan/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome'
SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves')
init_js = r'''(() => {
  window.__qlPosts = [];
  const of = window.fetch;
  window.fetch = (input, init) => {
    const url = typeof input === 'string' ? input : (input && input.url) || '';
    if (url.includes('/api/quick-look') && init && init.body) {
      try {
        const b = JSON.parse(init.body);
        window.__qlPosts.push({character: b.character, outfit: b.outfit});
        b.render = false;
        init = { ...init, body: JSON.stringify(b) };
      } catch (e) {}
    }
    return of(input, init);
  };
})();
'''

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
    initial_full = api('/api/state')
    initial = initial_full.get('quick_look') or {}
    failed = []
    def check(name, cond, detail=''):
        if cond:
            print('  ok   ', name, flush=True)
        else:
            print('  FAIL ', name, detail, flush=True)
            failed.append(name)
    def wait_status(pred, timeout=12):
        t0 = time.time(); last = None
        while time.time() - t0 < timeout:
            last = api('/api/status')
            if pred(last):
                return last
            time.sleep(0.15)
        return last
    try:
        with sync_playwright() as p:
            b = p.chromium.launch(executable_path=EXE, headless=True,
                                  args=['--no-sandbox', '--use-gl=angle', '--use-angle=swiftshader', '--enable-webgl'])
            page = b.new_page(viewport={'width': 1440, 'height': 900})
            errors = []
            page.on('console', lambda m: errors.append(m.type + ': ' + m.text) if m.type == 'error' else None)
            page.on('pageerror', lambda e: errors.append('pageerror: ' + str(e)))
            page.add_init_script(init_js)
            page.goto(f'http://127.0.0.1:{PORT}/', wait_until='load')
            page.wait_for_selector('#ql-acc .ql-sec', timeout=15000)
            page.wait_for_selector('#frame.viewer-ready', timeout=60000)
            page.wait_for_function("!document.getElementById('load-steps').classList.contains('show')", timeout=30000)
            page.wait_for_timeout(500)
            def snap():
                return page.evaluate("""() => {
                  const secs = [...document.querySelectorAll('.ql-sec')];
                  const active = document.querySelector('.ql-sec.active');
                  const ar = active ? active.querySelector('.ql-row.active') : null;
                  return {
                    sections: secs.map(s => ({
                      id: s.dataset.char, active: s.classList.contains('active'), open: s.classList.contains('open'),
                      meta: (s.querySelector('.ql-sec-meta') || {}).textContent || '',
                      rows: s.querySelectorAll('.ql-row').length,
                      visible: [...s.querySelectorAll('.ql-row')].filter(r => r.style.display !== 'none').length,
                      hasFilter: !!s.querySelector('.ql-filter')
                    })),
                    current: document.getElementById('ql-current').textContent,
                    activeLabel: ar ? ar.querySelector('.ql-txt').textContent : '',
                    activeIdx: ar ? ar.dataset.idx : null,
                    hasRange: !!document.querySelector('#quick-look input[type=range]'),
                    crumb: document.getElementById('crumb-name').textContent,
                    model: document.getElementById('crumb-model').textContent,
                    stage: document.getElementById('stage-name').textContent,
                    stageMode: document.getElementById('stage-mode').textContent,
                    animLabel: document.getElementById('anim-clip').value,
                    animCount: (document.getElementById('anim-combo') || {}).dataset.count || '',
                    animDisabled: document.getElementById('anim-play').disabled,
                    animStatus: document.getElementById('anim-status').textContent,
                    indicatorShow: document.getElementById('work-indicator').classList.contains('show'),
                    indicatorText: document.getElementById('work-indicator-text').textContent,
                    hintShow: !document.getElementById('stage-hint').classList.contains('hidden'),
                    visits: localStorage.getItem('rage-workbench-visits') || ''
                  };
                }""")
            def wait_for(pred, timeout=15):
                t0 = time.time()
                while time.time() - t0 < timeout:
                    page.wait_for_timeout(100)
                    s = snap()
                    if pred(s):
                        return s
                return snap()
            s0 = snap()
            check('character accordions with clickable outfit rows; no range slider',
                  [x['id'] for x in s0['sections']] == ['lucia', 'mandy', 'jason', 'shirley', 'celine']
                  and [x['rows'] for x in s0['sections']] == [272, 9, 232, 10, 6]
                  and not s0['hasRange'] and all(x['open'] == x['active'] for x in s0['sections']),
                  str(s0['sections']))
            check('first visit shows the orbit hint and idle hides the loading indicator',
                  s0['hintShow'] and s0['visits'] == '1' and not s0['indicatorShow'], str(s0))
            check('initial accordion matches server state and Lucia has its filter control',
                  s0['crumb'] == (initial.get('name') or 'Lucia')
                  and next(x for x in s0['sections'] if x['id'] == 'lucia')['hasFilter'] is True,
                  str((s0['crumb'], initial.get('character'))))
            if initial.get('character') != 'lucia':
                page.click('.ql-sec-head[data-char="lucia"]')
                wait_for(lambda s: s['crumb'] == 'Lucia', 5)
                wait_status(lambda d: d['character_id'] == 'lucia', 10)
                s0 = snap()
            # Mandy header click selects her bikini immediately (optimistic UI before reply)
            t_click = time.time()
            page.click('.ql-sec-head[data-char="mandy"]')
            s1 = wait_for(lambda s: s['crumb'] == 'Mandy' and 'bikini' in s['activeLabel'].lower(), 2)
            t_ui = round(time.time() - t_click, 2)
            check('clicking Mandy opens her accordion on the bikini immediately',
                  s1['crumb'] == 'Mandy' and s1['model'] == 'cs_mandy'
                  and 'bikini' in s1['activeLabel'].lower()
                  and any(x['id'] == 'mandy' and x['open'] and x['active'] for x in s1['sections'])
                  and t_ui < 1.0, f'{t_ui}s {s1}')
            check('loading indicator shows while the outfit is being applied/rendered',
                  s1['indicatorShow'] and any(k in s1['indicatorText'] for k in ('Applying', 'Processing', 'Loading')),
                  str((s1['indicatorShow'], s1['indicatorText'])))
            st1 = wait_status(lambda d: d['character_id'] == 'mandy' and d['quick_look']['outfit'] == 1)
            check('server applies Mandy bikini outfit (outfit 1, id 181b1544) with animation enabled',
                  st1['character_id'] == 'mandy' and st1['quick_look']['outfit'] == 1
                  and st1['quick_look']['outfit_id'] == '181b1544'
                  and st1['anim_available']
                  and s1['animLabel'] == 'Idle' and s1['animCount'] == '110'
                  and not s1['animDisabled'],
                  str((st1['character_id'], st1['quick_look'], st1['anim_available'], s1['animLabel'], s1['animCount'])))
            st1full = api('/api/state')
            check('Mandy bikini kits are in the saved worn record',
                  st1full['character_id'] == 'mandy'
                  and any(w['drawable'].startswith('brabikini') for w in st1full['worn'])
                  and st1full['anim_available'] and len(st1full['animations']) == 110,
                  str([w['drawable'] for w in st1full['worn'][:6]]))
            check('Quick Look cleanup drops stale look-record clothes/accessories',
                  not any(w['drawable'].startswith(('brabalcony', 'bodyhairgenitals'))
                          for w in st1full['worn']),
                  str([w['drawable'] for w in st1full['worn'] if w['drawable'].startswith(('brabalcony', 'bodyhairgenitals'))]))
            # Collapse and reopen the active accordion header without applying anything
            page.click('.ql-sec-head[data-char="mandy"]')
            sc = snap()
            check('clicking the active character header collapses its accordion',
                  not next(x for x in sc['sections'] if x['id'] == 'mandy')['open'], str(sc['sections']))
            page.click('.ql-sec-head[data-char="mandy"]')
            so = snap()
            check('clicking it again reopens the outfit list',
                  next(x for x in so['sections'] if x['id'] == 'mandy')['open'], str(so['sections']))
            # Rapid clicks while in flight: last selection wins, no wait for server response
            n_posts = page.evaluate('window.__qlPosts.length')
            page.click('.ql-row[data-char="mandy"][data-idx="0"]')
            t_rapid = time.time()
            page.click('.ql-row[data-char="mandy"][data-idx="1"]')
            sr = wait_for(lambda s: s['activeIdx'] == '1' and 'bikini' in s['activeLabel'].lower(), 1)
            t_rapid = round(time.time() - t_rapid, 2)
            check('rapid row clicks update selection immediately and coalesce to the last',
                  sr['activeIdx'] == '1' and 'bikini' in sr['activeLabel'].lower() and t_rapid < 1.0,
                  f'{t_rapid}s {sr["activeLabel"]}')
            st_rapid = wait_status(lambda d: d['character_id'] == 'mandy' and d['quick_look']['outfit'] == 1)
            check('coalesced burst saved the latest Mandy outfit',
                  st_rapid['quick_look']['outfit'] == 1 and st_rapid['quick_look']['outfit_id'] == '181b1544'
                  and page.evaluate('window.__qlPosts.length') - n_posts <= 2,
                  f'{page.evaluate("window.__qlPosts.length") - n_posts} requests')
            # Lucia accordion filter: 272 outfits narrowed by text, click selects one
            page.click('.ql-sec-head[data-char="lucia"]')
            sl = wait_for(lambda s: s['crumb'] == 'Lucia' and s['model'] == 'player_story000_00'
                          and any(x['id'] == 'lucia' and x['open'] for x in s['sections']), 3)
            filtered = page.evaluate("""() => {
              const inp = document.querySelector('.ql-filter[data-char="lucia"]');
              inp.value = 'hoodie'; inp.dispatchEvent(new Event('input', {bubbles: true}));
              const sec = document.querySelector('.ql-sec[data-char="lucia"]');
              const rows = [...sec.querySelectorAll('.ql-row')].filter(r => r.style.display !== 'none');
              return {visible: rows.length, total: sec.querySelectorAll('.ql-row').length,
                      labels: rows.slice(0, 5).map(r => r.querySelector('.ql-txt').textContent)};
            }""")
            check('Lucia 272-outfit filter narrows clickable rows',
                  filtered['total'] == 272 and 0 < filtered['visible'] < 272
                  and all('hoodie' in x.lower() for x in filtered['labels']), str(filtered))
            target_idx = page.evaluate("""() => [...document.querySelectorAll('.ql-sec[data-char="lucia"] .ql-row')]
                .find(r => r.style.display !== 'none').dataset.idx""")
            t_click = time.time()
            page.click('.ql-sec[data-char="lucia"] .ql-row[data-idx="%s"]' % target_idx)
            sl2 = wait_for(lambda s: s['crumb'] == 'Lucia' and s['activeIdx'] == target_idx, 1)
            check('clicking a filtered Lucia outfit selects it instantly',
                  sl2['activeIdx'] == target_idx and time.time() - t_click < 1.2
                  and any(x['id'] == 'lucia' and x['open'] and x['active'] for x in sl2['sections']),
                  str((target_idx, sl2['activeLabel'])))
            stl = wait_status(lambda d: d['character_id'] == 'lucia' and str(d['quick_look']['outfit']) == str(target_idx), 20)
            check('server applied the clicked Lucia outfit',
                  stl['character_id'] == 'lucia' and str(stl['quick_look']['outfit']) == str(target_idx),
                  str(stl['quick_look']))
            # Jason: model switch, 232 outfits, Jason male clip options enabled
            page.click('.ql-sec-head[data-char="jason"]')
            sj = wait_for(lambda s: s['crumb'] == 'Jason' and s['model'] == 'player_story000_01'
                          and s['animCount'] == '176', 8)
            stjs = wait_status(lambda d: d['character_id'] == 'jason' and d['quick_look']['outfit'] == 0, 20)
            check('Jason switches model and enables male animation clips',
                  sj['crumb'] == 'Jason' and sj['model'] == 'player_story000_01'
                  and any(x['id'] == 'jason' and x['open'] and x['rows'] == 232 for x in sj['sections'])
                  and sj['animLabel'] == 'Idle' and sj['animCount'] == '176'
                  and not sj['animDisabled'] and 'rest' in sj['animStatus'].lower()
                  and stjs['character_id'] == 'jason' and stjs['anim_available']
                  and stjs['quick_look']['outfit'] == 0,
                  str((sj['animLabel'], sj['animCount'], stjs['quick_look'])))
            # Shirley: 10 outfits, generated base look, female clips, default swimsuit plunge
            page.click('.ql-sec-head[data-char="shirley"]')
            ssh = wait_for(lambda s: s['crumb'] == 'Shirley' and s['model'] == 'cs_shirley_baker'
                           and s['animCount'] == '110', 8)
            stsh = wait_status(lambda d: d['character_id'] == 'shirley' and d['quick_look']['outfit'] == 0, 20)
            check('Shirley switches model, uses her 10 outfits and plays female clips',
                  ssh['crumb'] == 'Shirley' and ssh['model'] == 'cs_shirley_baker'
                  and any(x['id'] == 'shirley' and x['open'] and x['rows'] == 10 for x in ssh['sections'])
                  and 'swimsuit plunge' in ssh['activeLabel'].lower()
                  and ssh['animLabel'] == 'Idle' and ssh['animCount'] == '110'
                  and not ssh['animDisabled']
                  and stsh['character_id'] == 'shirley' and stsh['anim_available']
                  and stsh['quick_look']['outfit'] == 0 and stsh['quick_look']['outfit_id'] == '84d56da4',
                  str((ssh['crumb'], ssh['model'], ssh['activeLabel'], ssh['animLabel'], ssh['animCount'], stsh['quick_look'])))
            # Celine: 6 outfits, hotel_widow base look, female clips, default sun dress
            page.click('.ql-sec-head[data-char="celine"]')
            sce = wait_for(lambda s: s['crumb'] == 'Celine' and s['model'] == 'cs_hotel_widow'
                           and s['animCount'] == '110', 8)
            stce = wait_status(lambda d: d['character_id'] == 'celine' and d['quick_look']['outfit'] == 0, 20)
            check('Celine switches model, uses her 6 outfits and plays female clips',
                  sce['crumb'] == 'Celine' and sce['model'] == 'cs_hotel_widow'
                  and any(x['id'] == 'celine' and x['open'] and x['rows'] == 6 for x in sce['sections'])
                  and 'dress sun' in sce['activeLabel'].lower()
                  and sce['animLabel'] == 'Idle' and sce['animCount'] == '110'
                  and not sce['animDisabled']
                  and stce['character_id'] == 'celine' and stce['anim_available']
                  and stce['quick_look']['outfit'] == 0 and stce['quick_look']['outfit_id'] == 'c2aa81fd',
                  str((sce['crumb'], sce['model'], sce['activeLabel'], sce['animLabel'], sce['animCount'], stce['quick_look'])))
            check('no console errors', not errors, str(errors[:5]))
            # Third open: the orbit hint has retired after the first couple of visits
            page.evaluate("localStorage.setItem('rage-workbench-visits', '2')")
            page.reload(wait_until='load')
            page.wait_for_selector('#ql-acc .ql-sec', timeout=15000)
            page.wait_for_timeout(500)
            s3 = snap()
            check('orbit hint disappears after the first two visits',
                  not s3['hintShow'] and s3['visits'] == '3', str((s3['hintShow'], s3['visits'])))
            b.close()
    finally:
        for f in ('0', '1'):
            src = os.path.join(tmp, f)
            if os.path.exists(src):
                shutil.copy2(src, os.path.join(vdir, f))
        shutil.rmtree(tmp, ignore_errors=True)
    print(json.dumps({'checks_failed': failed, 'instant_select_s': t_ui if 't_ui' in locals() else None,
                      'initial': {k: initial.get(k) for k in ('character', 'outfit', 'label')}}))
    raise SystemExit(1 if failed else 0)

if __name__ == '__main__':
    main()
