#!/usr/bin/env python3
"""Browser click test: Wear in game on the workbench, wait for save + live re-render.

    python3 tools/workbench_apply_test.py   # server on 127.0.0.1:8786; backs up/restores the save
Requires Playwright + Chromium; the caller backs up the newest SARC0015 before running.
"""
from playwright.sync_api import sync_playwright
import json, os, shutil, glob, sys
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SAVES = os.path.expanduser('~/code/VIctory-xmem/local/data/7952987A/saves/0009000000000001')
EXE = os.path.expanduser('~/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome')
def main():
    port = 8786
    backup = '/tmp/saves-ui-apply-test'
    save_dir = glob.glob(SAVES + '/*/SARC0015~*')[0]
    shutil.rmtree(backup, ignore_errors=True); shutil.copytree(save_dir, backup)
    try:
        with sync_playwright() as p:
            b = p.chromium.launch(executable_path=EXE, headless=True, args=['--no-sandbox'])
            page = b.new_page(viewport={'width': 1440, 'height': 900})
            page.goto(f'http://127.0.0.1:{port}/?slot=top&item=996c190f', wait_until='load')
            page.wait_for_selector('.card.sel')
            page.locator('#btn-apply').click()
            page.wait_for_function("document.querySelector('#toast').textContent.includes('Wrote')", timeout=20000)
            page.wait_for_function("document.querySelector('#btn-apply').textContent.includes('Currently worn')", timeout=20000)
            page.wait_for_timeout(500)
            worn = page.locator('.worn-row .nm').all_inner_texts()
            page.wait_for_function("document.querySelector('#render-text').textContent === 'Live preview'", timeout=45000)
            page.wait_for_timeout(1200)
            page.screenshot(path='/home/lynxnathan/wb-apply-live.png')
            print(json.dumps({'has_sweatshirt': any('sweatshirt' in x for x in worn),
                              'button': page.locator('#btn-apply').inner_text(),
                              'render_text': page.locator('#render-text').inner_text()}))
            b.close()
    finally:
        shutil.rmtree(save_dir); shutil.copytree(backup, save_dir)
if __name__ == '__main__':
    main()
