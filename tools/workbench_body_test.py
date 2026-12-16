#!/usr/bin/env python3
"""Browser test: move the Body weight dial to +1 on the workbench, wait for save write + live re-render.

    python3 tools/workbench_body_test.py   # server on 127.0.0.1:8790; backs up/restores the save
Requires Playwright + Chromium. The caller may back up the save first; this script restores it.
"""
from playwright.sync_api import sync_playwright
import glob, json, os, shutil, sys, time
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves/0009000000000001')
EXE = os.path.expanduser('~/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome')
PORT = 8790
def main():
    backup = '/tmp/saves-workbench-body-test'
    save_dir = glob.glob(SAVES + '/*/SARC0015~*')[0]
    shutil.rmtree(backup, ignore_errors=True); shutil.copytree(save_dir, backup)
    try:
        with sync_playwright() as p:
            b = p.chromium.launch(executable_path=EXE, headless=True, args=['--no-sandbox'])
            page = b.new_page(viewport={'width': 1440, 'height': 900})
            page.goto(f'http://127.0.0.1:{PORT}/?slot=body', wait_until='load')
            page.wait_for_selector('#dial-weight')
            before = page.locator('#val-weight').inner_text()
            page.screenshot(path='/home/lynxnathan/wb-body-dial-before.png')
            page.evaluate("""() => {
              const el = document.getElementById('dial-weight');
              el.value = '1'; el.dispatchEvent(new Event('input', {bubbles: true}));
              el.dispatchEvent(new Event('change', {bubbles: true}));
            }""")
            page.wait_for_function("document.querySelector('#toast').textContent.includes('Body weight dial set')", timeout=20000)
            page.wait_for_function("typeof state!=='undefined' && state.body_dials && state.body_dials.weight === 1", timeout=20000)
            t0 = time.time(); status = {}
            while time.time() - t0 < 45:
                status = page.evaluate("fetch('/api/status').then(r=>r.json())")
                if not status.get('rendering'):
                    break
                time.sleep(1.5)
            page.wait_for_timeout(800)
            after = page.locator('#val-weight').inner_text()
            dials = page.locator('input[data-dial]').count()
            page.screenshot(path='/home/lynxnathan/wb-body-dial-after.png')
            print(json.dumps({'before': before, 'after': after, 'dials': dials,
                              'toast': page.locator('#toast').inner_text(),
                              'status': status, 'weight_slider': page.locator('#dial-weight').input_value()}))
            b.close()
    finally:
        shutil.rmtree(save_dir); shutil.copytree(backup, save_dir)
if __name__ == '__main__':
    main()
