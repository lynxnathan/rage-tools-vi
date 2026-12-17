#!/usr/bin/env python3
"""Browser test of workbench animation: searchable catalogue, per-clip loading, caching, debounce.

    python3 tools/workbench_anim_test.py [port]   # workbench must be running (default 8770)

Exercises the whole animation workflow: catalogue/search combobox (type-to-filter, 110 ms
debounce, cached searches, keyboard Enter, no-match message), Play/Pause/timeline/Rest pose,
clip switching while playing with a debounced selection, browser byte-cache reuse when returning
to a loaded clip, hair attachment to SKEL_Head, and server per-clip cache headers/size.
Verifies canvas export while animated; reports metrics/catalog/cache headers.
"""
from playwright.sync_api import sync_playwright
import base64, glob, json, os, sys, time, urllib.parse, urllib.request

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8770
EXE = '/home/lynxnathan/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome'
BASE = f'http://127.0.0.1:{PORT}'

def http_json(path):
    return json.load(urllib.request.urlopen(BASE + path))

def http_get(path):
    r = urllib.request.urlopen(BASE + path)
    return r.status, r.headers, r.read()

def save_export(page, path):
    url = page.evaluate("window.__viewer.exportPNG()")
    open(path, 'wb').write(base64.b64decode(url.split(',', 1)[1]))
    return len(url)

INIT_JS = r'''(() => {
  window.__animFetches = [];
  const of = window.fetch;
  window.fetch = (input, init) => {
    const u = typeof input === 'string' ? input : (input && input.url) || '';
    if (u.includes('/look-anim.glb')) window.__animFetches.push(u);
    return of(input, init);
  };
})();'''

def anim_fetches(page):
    return page.evaluate('window.__animFetches.length')

with sync_playwright() as p:
    status = http_json('/api/status')
    char = status['character_id']
    cat = http_json(f'/api/animations?character={char}')
    clips = cat['animations']
    version = cat['version']
    n_all = cat['count']
    female = status['model'] != 'player_story000_01'
    expected_n = 110 if female else 176
    by_label = {c['label']: c for c in clips}
    checks = {}

    # Server catalog + per-clip cache: request the same Idle clip twice; second must be a hit,
    # cached GLB immutable and compacted, and catalogue response cacheable by version.
    idle_clip = by_label['Idle']['clip']
    idle_url = ('/look-anim.glb?clip=' + urllib.parse.quote(idle_clip, safe='')
                + f'&p=1&rev={version}')
    _, h1, b1 = http_get(idle_url)
    t_after_first = time.time()
    glbs = glob.glob('/tmp/workbench-anim/clip-*.glb')
    mtimes = {f: os.path.getmtime(f) for f in glbs}
    sk, h2, b2 = http_get(idle_url)
    mtimes2 = {f: os.path.getmtime(f) for f in glbs}
    checks['server_catalog_counts'] = n_all == expected_n and cat['ok'] and cat['character'] == char
    checks['server_clip_cache_hit'] = (h2.get('X-Animation-Cache') == 'hit'
                                       and sk == 200 and len(b2) == len(b1) > 100000
                                       and all(mtimes.get(f) == mtimes2.get(f) for f in glbs)
                                       and h2.get('Cache-Control') == 'private, max-age=31536000, immutable')
    checks['server_clip_compact'] = bool(glbs) and all(0 < os.path.getsize(f) < 15_000_000 for f in glbs)
    _, ha, _ = http_get(f'/api/animations?character={char}&v={version}')
    checks['server_catalog_cache'] = ha.get('Cache-Control') == 'private, max-age=31536000, immutable'

    if True:
        b = p.chromium.launch(executable_path=EXE, headless=True,
                               args=['--no-sandbox', '--use-gl=angle', '--use-angle=swiftshader', '--enable-webgl'])
        page = b.new_page(viewport={'width': 1440, 'height': 900})
        errors = []
        page.on('console', lambda m: errors.append(m.type + ': ' + m.text) if m.type == 'error' else None)
        page.on('pageerror', lambda e: errors.append('pageerror: ' + str(e)))
        page.add_init_script(INIT_JS)
        page.goto(f'{BASE}/?slot=top', wait_until='load')
        page.wait_for_function("document.getElementById('frame').classList.contains('viewer-ready')", timeout=60000)
        page.wait_for_function("!document.getElementById('load-steps').classList.contains('show')", timeout=40000)
        page.wait_for_timeout(400)

        def state():
            return page.evaluate('window.__viewer.animationState()')

        def wait_anim(pred, timeout=60):
            t0 = time.time()
            s = state()
            while time.time() - t0 < timeout:
                if pred(s):
                    return s
                page.wait_for_timeout(250)
                s = state()
            return s

        def search(q):
            page.click('#anim-clip')
            page.wait_for_timeout(60)
            page.fill('#anim-clip', q)
            page.wait_for_timeout(260)

        def options():
            return page.evaluate("""[...document.querySelectorAll('#anim-list .anim-option')].map(b => ({
                label: b.querySelector('.anim-opt-label').textContent,
                dur: b.querySelector('.anim-dur').textContent,
                idx: Number(b.dataset.idx)
            }))""")

        def click_label(label):
            return page.evaluate("""label => {
                const b = [...document.querySelectorAll('#anim-list .anim-option')]
                    .find(x => x.querySelector('.anim-opt-label').textContent === label);
                if (b) b.click();
                return !!b;
            }""", label)

        page.wait_for_timeout(300)
        inp0 = page.input_value('#anim-clip')
        count0 = page.evaluate("document.getElementById('anim-combo').dataset.count")
        diffs0 = page.evaluate("({opts: document.querySelectorAll('#anim-list .anim-option').length, open: !document.getElementById('anim-list').hidden})")
        page.click('#anim-clip')
        page.wait_for_timeout(200)
        opts0 = options()
        checks['combobox_initial'] = (inp0 == 'Idle' and count0 == str(expected_n)
                                      and len(opts0) == min(expected_n, 120)
                                      and opts0[0]['label'] == 'Idle'
                                      and not diffs0['open'])

        # Search debounce: a fast keystroke burst schedules exactly one search compute/render.
        m_before = page.evaluate('Object.assign({}, window.__animMetrics)')
        page.keyboard.type('dance', delay=12)
        page.wait_for_timeout(320)
        m_dance = page.evaluate('Object.assign({}, window.__animMetrics)')
        dance_opts = options()
        checks['search_debounced_burst'] = (m_dance['searches'] - m_before['searches'] == 1
                                           and m_dance['renders'] - m_before['renders'] == 1
                                           and len(dance_opts) > 0
                                           and all('dance' in o['label'].lower() for o in dance_opts)
                                           and dance_opts[0]['label'] == 'Dance')

        # Cached search: repeating a query hits the cache without a new search compute.
        search('walk')
        cache_before = page.evaluate('window.__animMetrics.cacheHits')
        page.fill('#anim-clip', 'dance')
        page.wait_for_timeout(280)
        cache_after = page.evaluate('window.__animMetrics.cacheHits')
        checks['search_cache_hit'] = cache_after > cache_before and options()[0]['label'] == 'Dance'

        # No-match state.
        search('zzzzzz')
        no_match = page.locator('#anim-list .anim-empty').inner_text()
        checks['search_empty_message'] = 'No animations match' in no_match and 'zzzzzz' in no_match
        page.keyboard.press('Escape')

        # Pick Dance and Play: loads one clip, plays it, hair follows the animated head.
        search('dance')
        clicked = click_label('Dance')
        page.wait_for_timeout(200)
        selected = page.input_value('#anim-clip')
        menu_hidden = page.evaluate("document.getElementById('anim-list').hidden")
        fetches_before = anim_fetches(page)
        page.click('#anim-play')
        st1 = wait_anim(lambda s: s.get('active') and s.get('playing'), 60)
        page.wait_for_timeout(500)
        st2 = state()
        durl = urllib.parse.quote(by_label['Dance']['clip'], safe='')
        checks['select_dance_play'] = (clicked and selected == 'Dance' and menu_hidden and st1.get('active')
                                       and st1.get('playing') and st1.get('duration', 0) > 4
                                       and durl in st1.get('url', ''))
        checks['plays_time_advances'] = st2.get('time', 0) > st1.get('time', 0)
        checks['same_character_hair_attached'] = (st2.get('hair') is True
                                                  and st2.get('staticVisible') is False
                                                  and st2.get('animVisible') is True)
        checks['one_clip_fetch'] = anim_fetches(page) - fetches_before == 1
        stage_dance = page.locator('#stage-mode').inner_text()
        status_playing = page.locator('#anim-status').inner_text()
        checks['ui_dance_playing'] = 'ANIMATION' in stage_dance.upper() and 'DANCE' in stage_dance.upper() \
            and 'playing' in status_playing.lower() and 'Pause' in page.locator('#anim-play').inner_text()

        # Keyboard selection while playing: search "sprint", Enter picks first match and loads it.
        search('sprint')
        fetches_before = anim_fetches(page)
        page.keyboard.press('Enter')
        page.wait_for_timeout(200)
        sprint_sel = page.input_value('#anim-clip')
        sprint_dur = urllib.parse.quote(by_label['Sprint']['clip'], safe='')
        st_sp = wait_anim(lambda s: s.get('active') and s.get('playing') and sprint_dur in s.get('url', ''), 60)
        page.wait_for_timeout(500)
        st_sp2 = state()
        checks['keyboard_enter_switches_clip'] = (sprint_sel == 'Sprint' and st_sp.get('playing')
                                                  and st_sp2.get('time', 0) > st_sp.get('time', 0))
        checks['one_clip_fetch_sprint'] = anim_fetches(page) - fetches_before == 1

        # Selection debounce: choosing Run then Sprint 30 ms later only fetches Sprint.
        fetches_before = anim_fetches(page)
        page.evaluate("window.chooseAnimIndex(2)")   # Run
        page.wait_for_timeout(30)
        page.evaluate("window.chooseAnimIndex(3)")   # Sprint
        page.wait_for_timeout(450)
        page.wait_for_timeout(300)
        checks['selection_debounced'] = (anim_fetches(page) - fetches_before == 0
                                         and page.input_value('#anim-clip') == 'Sprint')

        # Return to the already loaded Dance: browser byte cache serves it without a new fetch.
        dance_idx = next(c['index'] for c in clips if c['label'] == 'Dance')
        f0 = anim_fetches(page)
        page.evaluate(f'window.chooseAnimIndex({dance_idx})')
        st_back = wait_anim(lambda s: s.get('active') and s.get('playing') and durl in s.get('url', ''), 10)
        page.wait_for_timeout(500)
        st_back2 = state()
        checks['browser_cache_return_clip'] = (anim_fetches(page) == f0
                                               and st_back.get('playing')
                                               and st_back2.get('time', 0) > st_back.get('time', 0))

        # Pause freezes; timeline scrub pauses; Rest returns to the static ray preview.
        page.click('#anim-play')
        page.wait_for_timeout(250)
        p1 = state()
        pt = p1.get('time', 0)
        page.wait_for_timeout(450)
        p2 = state()
        page.evaluate("""() => { const el = document.getElementById('anim-time');
            el.value = '1.5'; el.dispatchEvent(new Event('input', { bubbles: true })); }""")
        page.wait_for_timeout(180)
        p3 = state()
        checks['pause_freezes'] = p1.get('playing') is False and abs(p2.get('time', -1) - pt) < 0.02
        checks['scrub_sets_time'] = abs(p3.get('time', -1) - 1.5) < 0.06
        page.click('#anim-rest')
        page.wait_for_timeout(400)
        rest = state()
        checks['rest_pose'] = rest.get('active') is False and rest.get('ready') is True \
            and 'rest' in page.locator('#anim-status').inner_text().lower()

        # Play again from rest uses the already loaded clip (no refetch).
        f1 = anim_fetches(page)
        page.click('#anim-play')
        page.wait_for_timeout(500)
        replay = state()
        checks['replay_from_rest_no_fetch'] = replay.get('active') and replay.get('playing') \
            and anim_fetches(page) == f1

        idle_len = save_export(page, '/tmp/wb-anim-idle.png') if False else 0
        checks['canvas_export_nonempty'] = len(page.evaluate("window.__viewer.exportPNG()")) > 5000
        checks['no_console_errors'] = not errors

        page.click('#anim-rest')
        print(json.dumps({'checks': checks, 'failed': [k for k, v in checks.items() if not v],
                          'errors': errors[:6], 'fetches': page.evaluate('window.__animFetches'),
                          'metrics': page.evaluate('Object.assign({}, window.__animMetrics)'),
                          'catalog': {'character': char, 'count': n_all, 'version': version},
                          'idle_first_headers': {k: h1.get(k) for k in ('X-Animation-Cache', 'Cache-Control')},
                          'idle_second_headers': {k: h2.get(k) for k in ('X-Animation-Cache', 'Cache-Control')},
                          'clip_mtimes_stable': all(mtimes.get(f) == mtimes2.get(f) for f in glbs)}))
        b.close()
        raise SystemExit(0 if all(checks.values()) else 1)
