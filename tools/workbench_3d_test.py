#!/usr/bin/env python3
"""Browser test of the interactive 3D preview: load GLB, orbit, wheel zoom, Shift/right pan, reset.

    python3 tools/workbench_3d_test.py [port]   # workbench server must be running (default 8792)
Requires Playwright + Chromium. Writes /tmp/wb-3d-before.png and /tmp/wb-3d-after.png.
"""
from playwright.sync_api import sync_playwright
import json, sys, time
PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8792
EXE = '/home/lynxnathan/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome'
with sync_playwright() as p:
    b = p.chromium.launch(executable_path=EXE, headless=True,
                          args=['--no-sandbox', '--use-gl=angle', '--use-angle=swiftshader', '--enable-webgl'])
    page = b.new_page(viewport={'width': 1440, 'height': 900})
    errors = []
    page.on('console', lambda m: errors.append(m.type + ': ' + m.text) if m.type == 'error' else None)
    page.on('pageerror', lambda e: errors.append('pageerror: ' + str(e)))
    page.goto(f'http://127.0.0.1:{PORT}/?slot=body', wait_until='load')
    t0 = time.time()
    page.wait_for_selector('#frame.viewer-ready', timeout=60000)
    load_s = round(time.time() - t0, 2)
    page.wait_for_timeout(500)
    st0 = page.evaluate("window.__viewer.state()")
    page.screenshot(path='/tmp/wb-3d-before.png')
    box = page.locator('#viewport').bounding_box()
    cx, cy = box['x'] + box['width'] / 2, box['y'] + box['height'] / 2
    page.mouse.move(cx, cy); page.mouse.down(); page.mouse.move(cx + 130, cy + 45, steps=8); page.mouse.up()
    page.wait_for_timeout(200)
    orbit = page.evaluate("window.__viewer.state()")
    page.mouse.move(cx, cy); page.mouse.wheel(0, -420); page.wait_for_timeout(200)
    zoom = page.evaluate("window.__viewer.state()")
    page.keyboard.down('Shift'); page.mouse.move(cx, cy); page.mouse.down(); page.mouse.move(cx + 90, cy - 60, steps=6); page.mouse.up(); page.keyboard.up('Shift')
    page.wait_for_timeout(200)
    pan_shift = page.evaluate("window.__viewer.state()")
    page.mouse.move(cx, cy); page.mouse.down(button='right'); page.mouse.move(cx - 40, cy + 20, steps=4); page.mouse.up(button='right')
    page.wait_for_timeout(200)
    pan_right = page.evaluate("window.__viewer.state()")
    page.screenshot(path='/tmp/wb-3d-after.png')
    page.mouse.dblclick(cx, cy); page.wait_for_timeout(200)
    reset = page.evaluate("window.__viewer.state()")
    checks = {
        'glb_loaded': st0.get('loaded') is True,
        'orbit_changed': abs(orbit['theta'] - st0['theta']) > 0.1 and abs(orbit['phi'] - st0['phi']) > 0.05,
        'zoom_changed': zoom['radius'] < orbit['radius'] * 0.9 and zoom['zoom'] > 100,
        'shift_pan_changed': pan_shift['target'] != zoom['target'],
        'right_pan_changed': pan_right['target'] != pan_shift['target'],
        'double_click_reset': abs(reset['theta'] - st0['theta']) < 1e-3 and abs(reset['radius'] - st0['radius']) < 1e-3,
        'no_console_errors': not errors,
    }
    print(json.dumps({'load_s': load_s, 'errors': errors[:8], 'checks': checks,
                      'state': {'start': st0, 'orbit': orbit, 'zoom': zoom,
                                'pan_shift': pan_shift, 'pan_right': pan_right, 'reset': reset}}))
    b.close()
    raise SystemExit(0 if all(checks.values()) else 1)
