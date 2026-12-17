#!/usr/bin/env python3
"""Browser test of workbench animation: Play idle, time advances, clip switch, pause/scrub, Rest pose.

    python3 tools/workbench_anim_test.py [port]   # workbench must be running (default 8770)
Requires Playwright + Chromium; the server lazily builds /look-anim.glb on first request.
Writes /tmp/wb-anim-idle.png and /tmp/wb-anim-walk.png from the active viewport canvas.
"""
from playwright.sync_api import sync_playwright
import base64, json, sys, time
PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8770
EXE = '/home/lynxnathan/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome'

def save_export(page, path):
    url = page.evaluate("window.__viewer.exportPNG()")
    open(path, 'wb').write(base64.b64decode(url.split(',', 1)[1]))
    return len(url)

with sync_playwright() as p:
    b = p.chromium.launch(executable_path=EXE, headless=True,
                          args=['--no-sandbox', '--use-gl=angle', '--use-angle=swiftshader', '--enable-webgl'])
    page = b.new_page(viewport={'width': 1440, 'height': 900})
    errors = []
    page.on('console', lambda m: errors.append(m.type + ': ' + m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: errors.append('pageerror: ' + str(e)))
    page.goto(f'http://127.0.0.1:{PORT}/?slot=top', wait_until='load')
    page.wait_for_function("document.getElementById('frame').classList.contains('viewer-ready')", timeout=60000)
    page.wait_for_function("!document.getElementById('load-steps').classList.contains('show')", timeout=30000)
    options = page.evaluate("[...document.querySelectorAll('#anim-clip option')].map(o => o.textContent)")
    t0 = time.time()
    page.click('#anim-play')
    while time.time() - t0 < 45:
        st = page.evaluate("window.__viewer.animationState()")
        if st.get('ready') and st.get('active') and st.get('playing'):
            break
        page.wait_for_timeout(250)
    t_load = round(time.time() - t0, 2)
    page.wait_for_timeout(600)
    st1 = page.evaluate("window.__viewer.animationState()")
    export_len1 = save_export(page, '/tmp/wb-anim-idle.png')
    page.wait_for_timeout(700)
    st2 = page.evaluate("window.__viewer.animationState()")
    status_playing = page.locator('#anim-status').inner_text()
    stage_mode = page.locator('#stage-mode').inner_text()
    play_label = page.locator('#anim-play').inner_text()
    page.select_option('#anim-clip', '1')
    page.wait_for_timeout(700)
    st3 = page.evaluate("window.__viewer.animationState()")
    export_len2 = save_export(page, '/tmp/wb-anim-walk.png')
    page.click('#anim-play')
    page.wait_for_timeout(250)
    st4 = page.evaluate("window.__viewer.animationState()")
    paused_time = st4.get('time')
    page.wait_for_timeout(300)
    st4b = page.evaluate("window.__viewer.animationState()")
    page.evaluate("""() => { const el = document.getElementById('anim-time'); el.value = '1.5'; el.dispatchEvent(new Event('input', { bubbles: true })); }""")
    page.wait_for_timeout(150)
    st5 = page.evaluate("window.__viewer.animationState()")
    page.click('#anim-rest')
    page.wait_for_timeout(500)
    st6 = page.evaluate("window.__viewer.animationState()")
    status_rest = page.locator('#anim-status').inner_text()
    checks = {
        'clip_options': options == ['Idle', 'Walk', 'Run', 'Sprint', 'Ready idle'],
        'plays_idle': st2.get('active') is True and st2.get('playing') is True and st2.get('index') == 0
            and st2.get('duration', 0) > 10 and st2.get('time', 0) > st1.get('time', 0),
        'ui_playing': 'playing' in status_playing.lower() and 'ANIMATION' in stage_mode.upper()
            and 'Pause' in play_label,
        'same_character_hair_attached': st2.get('hair') is True and st2.get('staticVisible') is False
            and st2.get('animVisible') is True,
        'canvas_export_nonempty': export_len1 > 5000 and export_len2 > 5000 and export_len1 != export_len2,
        'clip_switch_walk': st3.get('index') == 1 and 'walk' in st3.get('clip', '') and st3.get('playing') is True,
        'pause_freezes': st4.get('playing') is False and abs(st4b.get('time', -1) - paused_time) < 0.02,
        'scrub_sets_time': abs(st5.get('time', -1) - 1.5) < 0.05,
        'rest_pose': st6.get('active') is False and st6.get('ready') is True and 'rest' in status_rest.lower(),
        'no_console_errors': not errors,
    }
    print(json.dumps({'anim_load_s': t_load, 'errors': errors[:6], 'checks': checks,
                      'state': {'idle1': st1, 'idle2': st2, 'walk': st3, 'paused': st4, 'scrub': st5, 'rest': st6}}))
    b.close()
    raise SystemExit(0 if all(checks.values()) else 1)
