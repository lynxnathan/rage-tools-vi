#!/usr/bin/env python3
"""Browser-level smoke test of the web workbench (slot click, item select, tint swatch, search).

    python3 tools/workbench_ui_test.py   # expects the workbench server on 127.0.0.1:8784
Requires Playwright + Chromium (`uv run --with playwright python tools/workbench_ui_test.py`).
"""
from playwright.sync_api import sync_playwright
import json, time
EXE = '/home/lynxnathan/.cache/ms-playwright/chromium-1248/chrome-linux64/chrome'
with sync_playwright() as p:
    b = p.chromium.launch(executable_path=EXE, headless=True, args=['--no-sandbox'])
    page = b.new_page(viewport={'width':1440,'height':900})
    page.goto('http://127.0.0.1:8784/', wait_until='load')
    page.wait_for_selector('.slot')
    # click Hair slot, then an item, then a colour, then search
    page.locator('.slot[data-slot="hair"]').click()
    page.wait_for_timeout(300)
    title = page.locator('#items-title').inner_text()
    first = page.locator('.card').first
    first_name = page.locator('.card .nm').first.inner_text()
    first.click()
    insp = page.locator('#item-name').inner_text()
    # switch to bottom and select bc6fec64 to show tint swatches, click first swatch
    page.locator('.slot[data-slot="bottom"]').click()
    page.wait_for_timeout(200)
    page.locator('.card[data-item="bc6fec64"]').click()
    page.wait_for_timeout(200)
    swatches = page.locator('#swatches .sw').count()
    page.locator('#swatches .sw').nth(3).click()
    page.wait_for_timeout(500)
    toast = page.locator('#toast').inner_text()
    # search filter
    page.fill('#search', 'jeans')
    page.wait_for_timeout(200)
    count = page.locator('.card').count()
    page.fill('#search', '')
    page.locator('.slot[data-slot="bottom"]').click()
    page.wait_for_timeout(200)
    page.locator('.card[data-item="bc6fec64"]').click()
    page.wait_for_timeout(300)
    page.screenshot(path='/home/lynxnathan/wb-live-click.png')
    result = {'hair_title': title, 'first_hair': first_name, 'inspector': insp,
              'swatches': swatches, 'toast_after_colour': toast, 'search_jeans_cards': count,
              'render_text': page.locator('#render-text').inner_text()}
    print(json.dumps(result))
    b.close()
