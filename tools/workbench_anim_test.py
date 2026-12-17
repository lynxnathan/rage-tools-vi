#!/usr/bin/env python3
"""Browser test of the workbench animation state machine, catalogue/search and cache.

    python3 tools/workbench_anim_test.py [port]   # workbench must be running (default 8770)

Checks the explicit animation states and transitions:
  Rest -> Play -> Playing -> Pause -> Paused -> Play -> Playing -> Rest
  select while Rest only remembers; select while playing/paused enters Loading (debounced) and
  returns to the same playing/paused target; Rest from playing/paused/loading cancels and returns
  to Rest (stale in-flight loads never auto-play).
Also exercises the searchable combobox (110 ms debounce, cached searches, 120 cap, keyboard,
no-match), the server per-clip cache (`X-Animation-Cache`, immutable, compact GLB, stable mtimes),
the per-version catalogue cache, one-fetch-per-clip loading, browser byte-cache reuse, timeline
scrub, hair attached to SKEL_Head and console cleanliness.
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

INIT_JS = r'''(() => {
  window.__animFetches = [];
  window.__animHold = false;
  window.__animHoldQueue = [];
  const of = window.fetch;
  window.fetch = (input, init) => {
    const u = typeof input === 'string' ? input : (input && input.url) || '';
    if (u.includes('/look-anim.glb')) {
      window.__animFetches.push(u);
      if (window.__animHold) {
        return new Promise((resolve, reject) => {
          window.__animHoldQueue.push(() => of(input, init).then(resolve, reject));
        });
      }
    }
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

    # Server catalog + per-clip cache: same Idle clip twice; second must hit, immutable; compact.
    idle_clip = by_label['Idle']['clip']
    idle_url = ('/look-anim.glb?clip=' + urllib.parse.quote(idle_clip, safe='')
                + f'&p=1&rev={version}')
    _, h1, b1 = http_get(idle_url)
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

    def wait_state(pred, timeout=60):
        t0 = time.time()
        s = state()
        while time.time() - t0 < timeout:
            if pred(s):
                return s
            page.wait_for_timeout(250)
            s = state()
        return s

    def snap():
        return page.evaluate("""() => ({
            state: document.getElementById('anim-combo').dataset.state || '',
            count: document.getElementById('anim-combo').dataset.count || '',
            input: document.getElementById('anim-clip').value,
            playText: document.getElementById('anim-play').textContent.trim(),
            playDisabled: document.getElementById('anim-play').disabled,
            restDisabled: document.getElementById('anim-rest').disabled,
            timeDisabled: document.getElementById('anim-time').disabled,
            status: document.getElementById('anim-status').textContent,
            stage: document.getElementById('stage-mode').textContent,
            clock: document.getElementById('anim-clock').textContent,
            menuHidden: document.getElementById('anim-list').hidden
        })""")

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

    # --- Initial Rest state ----------------------------------------------------------------
    s0 = snap()
    checks['initial_rest_state'] = (s0['state'] == 'rest' and s0['input'] == 'Idle'
                                    and s0['count'] == str(expected_n)
                                    and s0['playText'] == '▶ Play' and not s0['playDisabled']
                                    and s0['restDisabled'] and s0['timeDisabled']
                                    and s0['status'] == 'rest pose' and s0['clock'] == '0.00 s')
    page.click('#anim-clip')
    page.wait_for_timeout(200)
    opts0 = options()
    checks['combobox_initial'] = (len(opts0) == min(expected_n, 120) and opts0[0]['label'] == 'Idle')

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
    search('walk')
    cache_before = page.evaluate('window.__animMetrics.cacheHits')
    page.fill('#anim-clip', 'dance')
    page.wait_for_timeout(280)
    cache_after = page.evaluate('window.__animMetrics.cacheHits')
    checks['search_cache_hit'] = cache_after > cache_before and options()[0]['label'] == 'Dance'
    search('zzzzzz')
    no_match = page.locator('#anim-list .anim-empty').inner_text()
    checks['search_empty_message'] = 'No animations match' in no_match and 'zzzzzz' in no_match
    page.keyboard.press('Escape')

    # Selecting a clip while Rest only remembers it: stays Rest.
    search('dance')
    clicked = click_label('Dance')
    page.wait_for_timeout(200)
    s_sel = snap()
    checks['select_in_rest_only_remembers'] = (clicked and s_sel['input'] == 'Dance' and s_sel['state'] == 'rest'
                                               and s_sel['playText'] == '▶ Play' and s_sel['restDisabled']
                                               and s_sel['status'] == 'rest pose' and anim_fetches(page) == 0)

    # Play from Rest: Loading -> Playing (one clip fetch), hair attached, time advances.
    fetches_before = anim_fetches(page)
    page.click('#anim-play')
    loading_seen = False
    t0 = time.time()
    while time.time() - t0 < 5:
        ss = snap()
        if ss['state'] == 'loading':
            loading_seen = (ss['playText'] == '… Loading' and ss['playDisabled'] and not ss['restDisabled']
                            and ss['timeDisabled'] and 'Loading Dance' in ss['status'])
            break
        page.wait_for_timeout(30)
    st1 = wait_state(lambda s: s.get('active') and s.get('playing'), 60)
    page.wait_for_timeout(500)
    st2 = state()
    durl = urllib.parse.quote(by_label['Dance']['clip'], safe='')
    s_play = snap()
    checks['play_from_rest'] = (clicked and st1.get('active') and st1.get('playing')
                                and st1.get('duration', 0) > 4 and durl in st1.get('url', '')
                                and s_play['state'] == 'playing' and s_play['playText'] == '❚❚ Pause'
                                and not s_play['playDisabled'] and not s_play['restDisabled']
                                and not s_play['timeDisabled'] and s_play['status'] == 'Dance · playing'
                                and 'ANIMATION' in s_play['stage'].upper() and 'DANCE' in s_play['stage'].upper())
    checks['loading_state_ui'] = loading_seen
    checks['plays_time_advances'] = st2.get('time', 0) > st1.get('time', 0)
    checks['same_character_hair_attached'] = (st2.get('hair') is True
                                              and st2.get('staticVisible') is False
                                              and st2.get('animVisible') is True)
    checks['one_clip_fetch'] = anim_fetches(page) - fetches_before == 1

    # Pause freezes and Paused -> Play resumes without refetch.
    page.click('#anim-play')
    page.wait_for_timeout(250)
    p1 = state(); sp = snap()
    pt = p1.get('time', 0)
    page.wait_for_timeout(450)
    p2 = state()
    checks['pause_freezes'] = (p1.get('playing') is False and abs(p2.get('time', -1) - pt) < 0.02
                               and sp['state'] == 'paused' and sp['playText'] == '▶ Play'
                               and not sp['restDisabled'] and not sp['timeDisabled']
                               and sp['status'] == 'Dance · paused' and 'DANCE' in sp['stage'].upper())
    page.click('#anim-play')
    page.wait_for_timeout(300)
    r1 = state(); sr = snap()
    page.wait_for_timeout(400)
    r2 = state()
    checks['resume_from_paused'] = (r1.get('playing') is True and r2.get('time', 0) > r1.get('time', 0)
                                    and sr['state'] == 'playing' and sr['playText'] == '❚❚ Pause'
                                    and sr['status'] == 'Dance · playing')

    # Keyboard selection while Playing: Sprint loads and plays, one fetch.
    search('sprint')
    fetches_before = anim_fetches(page)
    page.keyboard.press('Enter')
    page.wait_for_timeout(200)
    sprint_sel = page.input_value('#anim-clip')
    sprint_dur = urllib.parse.quote(by_label['Sprint']['clip'], safe='')
    st_sp = wait_state(lambda s: s.get('active') and s.get('playing') and sprint_dur in s.get('url', ''), 60)
    page.wait_for_timeout(500)
    st_sp2 = state()
    s_sp = snap()
    checks['keyboard_enter_switches_clip'] = (sprint_sel == 'Sprint' and st_sp.get('playing')
                                              and st_sp2.get('time', 0) > st_sp.get('time', 0)
                                              and s_sp['state'] == 'playing' and s_sp['input'] == 'Sprint'
                                              and s_sp['status'] == 'Sprint · playing'
                                              and 'SPRINT' in s_sp['stage'].upper())
    checks['one_clip_fetch_sprint'] = anim_fetches(page) - fetches_before == 1

    # Selection debounce: Run then Sprint 30 ms later; Sprint already loaded -> 0 fetches.
    fetches_before = anim_fetches(page)
    page.evaluate("window.chooseAnimIndex(2)")   # Run
    page.wait_for_timeout(30)
    page.evaluate("window.chooseAnimIndex(3)")   # Sprint
    page.wait_for_timeout(500)
    s_deb = snap()
    checks['selection_debounced'] = (anim_fetches(page) - fetches_before == 0
                                     and s_deb['input'] == 'Sprint' and s_deb['state'] == 'playing')

    # Return to already loaded Dance: byte cache means no new fetch, clip plays.
    dance_idx = next(c['index'] for c in clips if c['label'] == 'Dance')
    f0 = anim_fetches(page)
    page.evaluate(f'window.chooseAnimIndex({dance_idx})')
    st_back = wait_state(lambda s: s.get('active') and s.get('playing') and durl in s.get('url', ''), 10)
    page.wait_for_timeout(500)
    st_back2 = state()
    checks['browser_cache_return_clip'] = (anim_fetches(page) == f0
                                           and st_back.get('playing')
                                           and st_back2.get('time', 0) > st_back.get('time', 0))

    # Selecting another clip while Paused enters Loading, keeps Pause target (no auto-play).
    page.click('#anim-play')                     # pause Dance
    page.wait_for_timeout(250)
    f_before = anim_fetches(page)
    sprint_idx = by_label['Sprint']['index']
    page.evaluate(f'window.chooseAnimIndex({sprint_idx})')
    s_load = snap()                              # choose enters Loading synchronously
    checks['paused_switch_loading_state'] = (s_load['state'] == 'loading' and s_load['playDisabled']
                                             and s_load['playText'] == '… Loading'
                                             and not s_load['restDisabled'] and s_load['timeDisabled']
                                             and s_load['input'] == 'Sprint'
                                             and s_load['status'] == 'Loading Sprint…')
    st_p = wait_state(lambda s: s.get('active') and not s.get('playing')
                      and sprint_dur in s.get('url', ''), 20)
    page.wait_for_timeout(300)
    s_paused = snap()
    checks['paused_clip_switch_stays_paused'] = (st_p.get('active') is True and st_p.get('playing') is False
                                                 and anim_fetches(page) == f_before
                                                 and s_paused['state'] == 'paused'
                                                 and s_paused['playText'] == '▶ Play'
                                                 and not s_paused['restDisabled']
                                                 and not s_paused['timeDisabled']
                                                 and s_paused['status'] == 'Sprint · paused'
                                                 and 'SPRINT' in s_paused['stage'].upper())
    page.click('#anim-play')                     # resume paused Sprint
    page.wait_for_timeout(350)
    ps1 = state(); page.wait_for_timeout(400); ps2 = state()
    checks['paused_clip_resume'] = ps1.get('playing') is True and ps2.get('time', 0) > ps1.get('time', 0)

    # Scrub sets time and pauses; Rest returns to Rest state (Play enabled, Rest disabled).
    page.evaluate("""() => { const el = document.getElementById('anim-time');
        el.value = '1.5'; el.dispatchEvent(new Event('input', { bubbles: true })); }""")
    page.wait_for_timeout(180)
    sc = state(); s_sc = snap()
    checks['scrub_sets_time'] = (abs(sc.get('time', -1) - 1.5) < 0.06 and sc.get('playing') is False
                                 and s_sc['state'] == 'paused' and s_sc['playText'] == '▶ Play')
    page.click('#anim-rest')
    page.wait_for_timeout(300)
    rest = state(); s_rest = snap()
    stage_after_rest = s_rest['stage'].upper()
    checks['rest_pose_state'] = (rest.get('active') is False and rest.get('ready') is True
                                 and s_rest['state'] == 'rest' and s_rest['playText'] == '▶ Play'
                                 and not s_rest['playDisabled'] and s_rest['restDisabled']
                                 and s_rest['timeDisabled'] and s_rest['status'] == 'rest pose'
                                 and s_rest['clock'] == '0.00 s'
                                 and 'ANIMATION' not in stage_after_rest)

    # Replay from Rest uses the loaded Sprint clip (no refetch).
    f1 = anim_fetches(page)
    page.click('#anim-play')
    page.wait_for_timeout(500)
    replay = state()
    checks['replay_from_rest_no_fetch'] = (replay.get('active') and replay.get('playing')
                                           and anim_fetches(page) == f1)

    # Rest cancels an in-flight load: hold the fetch, Play -> Loading, Rest -> Rest, release the
    # stale fetch and verify it never auto-plays; next Play recovers from cache.
    page.click('#anim-rest')
    page.wait_for_timeout(250)
    idle_idx = by_label['Idle']['index']
    page.evaluate(f'window.chooseAnimIndex({idle_idx})')
    page.wait_for_timeout(200)
    s_idle_sel = snap()
    checks['select_in_rest_after_rest'] = (s_idle_sel['state'] == 'rest' and s_idle_sel['input'] == 'Idle'
                                           and s_idle_sel['status'] == 'rest pose')
    page.evaluate("window.__animHold = true; window.__animHoldQueue = [];")
    f_hold = anim_fetches(page)
    page.click('#anim-play')
    page.wait_for_timeout(150)
    s_loading = snap()
    checks['loading_state_while_held'] = (s_loading['state'] == 'loading'
                                          and s_loading['playText'] == '… Loading'
                                          and s_loading['playDisabled'] and not s_loading['restDisabled']
                                          and s_loading['timeDisabled']
                                          and s_loading['status'] == 'Loading Idle…')
    page.click('#anim-rest')
    page.wait_for_timeout(200)
    s_cancel = snap()
    checks['rest_cancels_loading_ui'] = (s_cancel['state'] == 'rest' and s_cancel['playText'] == '▶ Play'
                                         and not s_cancel['playDisabled'] and s_cancel['restDisabled']
                                         and s_cancel['timeDisabled'] and s_cancel['status'] == 'rest pose')
    page.evaluate("""() => { window.__animHold = false;
        (window.__animHoldQueue || []).forEach(f => f()); window.__animHoldQueue = []; }""")
    page.wait_for_timeout(1200)
    st_stale = state(); s_stale = snap()
    checks['rest_cancels_loading_no_autoplay'] = (st_stale.get('active') is False
                                                  and s_stale['state'] == 'rest'
                                                  and s_stale['status'] == 'rest pose'
                                                  and anim_fetches(page) - f_hold == 1)
    f_rec = anim_fetches(page)
    page.click('#anim-play')
    rec = wait_state(lambda s: s.get('active') and s.get('playing'), 20)
    s_rec = snap()
    checks['recover_play_after_cancelled_load'] = (rec.get('active') is True and rec.get('playing') is True
                                                   and anim_fetches(page) == f_rec
                                                   and s_rec['state'] == 'playing'
                                                   and s_rec['status'] == 'Idle · playing')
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
