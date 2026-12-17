#!/usr/bin/env python3
"""Browser test of the ray-traced workbench viewport (WebGL2 path tracer + FSR1 upscaler).

    python3 tools/workbench_rt_test.py [port]   # workbench server must be running (default 8792)

Requires Playwright + Chromium. Writes /tmp/wb-rt-default.png, /tmp/wb-rt-fsr.png and
/tmp/wb-rt-export.png; checks ray readiness, mode toggle, orbit re-render, ray settings
(render scale + FSR/linear), export PNG, and console errors.
"""
from playwright.sync_api import sync_playwright
import base64, json, sys, time
PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8792
EXE = '/home/lynxnathan/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome'

def png_dims(data_url):
    raw = base64.b64decode(data_url.split(',', 1)[1])
    if raw[:8] != b'\x89PNG\r\n\x1a\n':
        return 0, 0
    return int.from_bytes(raw[16:20], 'big'), int.from_bytes(raw[20:24], 'big')

with sync_playwright() as p:
    b = p.chromium.launch(executable_path=EXE, headless=True,
                          args=['--no-sandbox', '--use-gl=angle', '--use-angle=swiftshader', '--enable-webgl'])
    page = b.new_page(viewport={'width': 1440, 'height': 900})
    page.add_init_script("window.__indicatorSeen=false; setInterval(() => { const el=document.getElementById('work-indicator'); if (el && el.classList.contains('show')) window.__indicatorSeen=true; }, 20);")
    errors = []
    page.on('console', lambda m: errors.append(m.type + ': ' + m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: errors.append('pageerror: ' + str(e)))
    page.goto(f'http://127.0.0.1:{PORT}/?slot=body', wait_until='load')
    loader_visible_at_start = page.evaluate("document.getElementById('load-steps').classList.contains('show')")
    t0 = time.time()
    page.wait_for_selector('#frame.viewer-ready', timeout=60000)
    load_s = round(time.time() - t0, 2)
    rt_ready_s = None
    while time.time() - t0 < 45:
        st = page.evaluate("window.__viewer.state()")
        if st.get('rtReady') or st.get('rtFailed'):
            rt_ready_s = round(time.time() - t0, 2)
            break
        page.wait_for_timeout(200)
    st0 = page.evaluate("window.__viewer.state()")
    tconv = time.time()
    while time.time() - tconv < 20:
        stc = page.evaluate("window.__viewer.state()")
        if stc.get('rtSamples', 0) >= stc.get('rtMaxSamples', 0) and stc.get('rtSamples', 0) > 0:
            break
        page.wait_for_timeout(200)
    st0 = page.evaluate("window.__viewer.state()")
    page.wait_for_function("!document.getElementById('load-steps').classList.contains('show')", timeout=5000)
    page.wait_for_timeout(400)
    indicator_after_ready = page.evaluate("document.getElementById('work-indicator').classList.contains('show')")
    indicator_seen = page.evaluate("window.__indicatorSeen")
    load_trace = page.evaluate("window.__loadTrace || []")
    load_steps = page.evaluate("""() => [...document.querySelectorAll('.load-step')].map(el => ({step: el.dataset.step, state: el.dataset.state}))""")
    page.wait_for_timeout(100)
    page.screenshot(path='/tmp/wb-rt-default.png')
    options = page.evaluate("""() => ({
        scale: [...document.querySelectorAll('#set-scale option')].map(o => o.value),
        upscaler: [...document.querySelectorAll('#set-upscaler option')].map(o => o.value),
        look: [...document.querySelectorAll('#set-look option')].map(o => o.value),
        lookValue: document.querySelector('#set-look') ? document.querySelector('#set-look').value : '',
        stageMode: (document.querySelector('#stage-mode') || {}).textContent || '',
        bouncesTag: (document.querySelector('#set-bounces') || {}).tagName || '',
        bouncesMin: (document.querySelector('#set-bounces') || {}).min || '',
        bouncesMax: (document.querySelector('#set-bounces') || {}).max || '',
    })""")

    def export():
        url, ms = page.evaluate(
            "(() => { const t = performance.now(); const u = window.__viewer.exportPNG(); return [u, performance.now() - t]; })()")
        return url, round(ms, 1)

    png_default, ms_default = export()
    with open('/tmp/wb-rt-export.png', 'wb') as f:
        f.write(base64.b64decode(png_default.split(',', 1)[1]))

    page.evaluate("window.__viewer.setMode('raster')")
    page.wait_for_timeout(150)
    st_raster = page.evaluate("window.__viewer.state()")
    page.evaluate("window.__viewer.setMode('ray')")
    page.wait_for_timeout(150)
    st_ray = page.evaluate("window.__viewer.state()")

    box = page.locator('#viewport').bounding_box()
    cx, cy = box['x'] + box['width'] / 2, box['y'] + box['height'] / 2
    png_before = page.evaluate("window.__viewer.exportPNG()")
    page.mouse.move(cx, cy); page.mouse.down(); page.mouse.move(cx + 130, cy + 45, steps=8); page.mouse.up()
    page.wait_for_timeout(300)
    st_orbit = page.evaluate("window.__viewer.state()")
    png_orbit = page.evaluate("window.__viewer.exportPNG()")

    page.evaluate("window.__viewer.setRaySettings({bounces: 4})")
    b4 = page.evaluate("window.__viewer.state()")
    b4_png_len = page.evaluate("window.__viewer.exportPNG().length")
    page.evaluate("window.__viewer.setRaySettings({bounces: 1, shadows: true, spp: 1, render_scale: 0.5, upscaler: 'linear'})")
    page.wait_for_timeout(150)
    png_linear, ms_linear = export()
    st_linear = page.evaluate("window.__viewer.state()")
    page.evaluate("window.__viewer.setRaySettings({render_scale: 0.5, upscaler: 'fsr'})")
    tfsr = time.time()
    while time.time() - tfsr < 20:
        stc = page.evaluate("window.__viewer.state()")
        if stc.get('rtSamples', 0) >= stc.get('rtMaxSamples', 0) and stc.get('rtSamples', 0) > 0:
            break
        page.wait_for_timeout(200)
    page.wait_for_timeout(150)
    png_fsr, ms_fsr = export()
    st_fsr = page.evaluate("window.__viewer.state()")
    page.screenshot(path='/tmp/wb-rt-fsr.png')

    w, h = png_dims(png_default)
    checks = {
        'rt_initialises': bool(st0.get('rtReady')) and not st0.get('rtFailed'),
        'temporal_accumulation_converges': st0.get('rtCanAccumulate') is True
            and st0.get('rtMaxSamples') == 16 and st0.get('rtSamples') == 16,
        'starts_in_ray_mode': st0.get('mode') == 'ray',
        'ui_has_scale_and_upscaler': options['scale'] == ['0.5', '0.67', '0.75', '1']
            and options['upscaler'] == ['fsr', 'linear'],
        'opens_on_original_story_default': options['look'] == ['story', 'save']
            and options['lookValue'] == 'story' and options['stageMode'].strip().upper() == 'DEFAULT',
        'bounces_variable_0_to_16': options['bouncesTag'] == 'INPUT' and options['bouncesMin'] == '0'
            and options['bouncesMax'] == '16' and b4.get('rt', {}).get('bounces') == 4 and b4_png_len > 5000,
        'persistent_loading_indicator': indicator_seen and not indicator_after_ready,
        'loading_ui_three_stages': loader_visible_at_start
            and all(any(e.get('step') == st and e.get('status') == 'done' for e in load_trace)
                    for st in ('preview', 'model', 'ray'))
            and all(s['state'] in ('done','skip') for s in load_steps)
            and any(e.get('step') == 'ray' and e.get('status') == 'active' and str(e.get('detail','')).startswith('Uploading textures') for e in load_trace)
            and any(e.get('step') == 'model' and e.get('status') == 'active' and str(e.get('detail','')).startswith('Downloaded') for e in load_trace),
        'export_png_nonempty': w >= 100 and h >= 100 and len(png_default) > 5000,
        'mode_toggle': st_raster.get('mode') == 'raster' and st_ray.get('mode') == 'ray',
        'orbit_rerenders_rt': abs(st_orbit['theta'] - st_raster['theta']) > 0.1 and png_orbit != png_before,
        'ray_settings_applied': st_linear.get('rt', {}).get('render_scale') == 0.5
            and st_linear.get('rt', {}).get('upscaler') == 'linear'
            and st_fsr.get('rt', {}).get('upscaler') == 'fsr',
        'fsr_differs_from_linear': png_fsr != png_linear,
        'no_console_errors': not errors,
    }
    print(json.dumps({
        'load_s': load_s, 'rt_ready_s': rt_ready_s,
        'export_ms_swiftshader': {'default': ms_default, 'linear_50': ms_linear, 'fsr_50': ms_fsr},
        'png_dims': [w, h], 'options': options, 'errors': errors[:8], 'checks': checks,
        'state': {'default': st0, 'raster': st_raster, 'ray': st_ray, 'orbit': st_orbit,
                  'linear': st_linear['rt'], 'fsr': st_fsr['rt']},
    }))
    b.close()
    raise SystemExit(0 if all(checks.values()) else 1)
