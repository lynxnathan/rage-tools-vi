#!/usr/bin/env python3
"""The workbench window on a terminal: pick a slot, step its catalogue, apply, preview.

    python3 tools/modtool_ui.py [--dump]

Keys:  up/down  pick a slot        left/right  step the item list for that slot
       enter    write the choice to the newest save (tools/save_dial.py)
       p        render the worn look to /tmp/modtool-ui-preview.png (tools/save_view.py)
       v        open the viewer window on the worn look (save_view.py --window)
       c        cycle the selected item's tint palette colour and write textures.rpf
       q / esc  quit
"""
import argparse, curses, json, os, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOLS = os.path.join(ROOT, 'tools')
MODEL = 'player_story000_00'
PARTS = os.path.join(ROOT, f'handoff/tint/ped-parts-{MODEL}.json')
PALETTES = os.path.join(ROOT, 'handoff/tint/palettes')
SLOTS = ('top', 'outer', 'bottom', 'feet', 'bag', 'bracelet', 'watch', 'necklace', 'glasses', 'hat')

def load_catalogue():
    p = json.load(open(PARTS)); p = p.get('set', p)
    by_slot, idx, tint = {}, {}, {}
    for part in p['parts']:
        slot = part.get('slot', '?')
        for v in part.get('variants', []):
            item = v['item']
            idx[item] = (slot, part['drawable'])
            by_slot.setdefault(slot, [])
            if item not in [x[0] for x in by_slot[slot]]:
                by_slot[slot].append((item, part['drawable']))
            t = v.get('tint') or {}
            if t.get('palette_name') and t.get('rows'):
                tint[item] = (t['palette_name'], t['rows'])
    return idx, by_slot, tint

def swatches(tint):
    """item -> (r,g,b) from its palette row 0 (the dark→light ramp sampled at 20)."""
    from PIL import Image
    cache, out = {}, {}
    for item, (name, rows) in tint.items():
        path = os.path.join(PALETTES, name + '.png')
        if name not in cache:
            try:
                cache[name] = Image.open(path).convert('RGB')
            except Exception:
                cache[name] = None
        im = cache[name]
        if im is not None and len(rows) == 3:
            out[item] = im.getpixel((20, rows[0] % im.height))
    return out

def worn():
    sys.path.insert(0, TOOLS)
    import save_view
    ver, kits = save_view.worn_kits('lucia')
    return ver, kits

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--dump', action='store_true')
    a = ap.parse_args()
    idx, by_slot, tint = load_catalogue()
    col = swatches(tint)
    ver, kits = worn()
    slots = [s for s in SLOTS if by_slot.get(s)]
    current = {}
    for k in kits:
        if k in idx:
            current[idx[k][0]] = k
    if a.dump:
        print(f'save v{ver}  worn: ' + ', '.join(f'{idx[k][0]}={k}' for k in kits if k in idx))
        for s in slots:
            print(f'  {s:9s} {len(by_slot[s]):3d} items  current={current.get(s, "-")}')
        return 0
    def run(cmd):
        r = subprocess.run([sys.executable] + cmd, capture_output=True, text=True)
        return (r.stdout.strip() + '\n' + r.stderr.strip()).strip()
    def rgb256(rgb):
        return 16 + 36 * (rgb[0] * 5 // 255) + 6 * (rgb[1] * 5 // 255) + (rgb[2] * 5 // 255)

    def ui(stdscr):
        nonlocal ver
        curses.start_color()
        try:
            curses.use_default_colors()
        except curses.error:
            pass
        pairs = {}
        def pair(n):
            if n in pairs: return pairs[n]
            pairs[n] = len(pairs) + 1
            try:
                curses.init_pair(pairs[n], n, -1)
            except curses.error:
                pass
            return pairs[n]
        curses.curs_set(0)
        stdscr.timeout(250)
        sel = 0
        pos = {}
        for s in slots:
            pos[s] = 0
            if s in current:
                ids = [x[0] for x in by_slot[s]]
                if current[s] in ids:
                    pos[s] = ids.index(current[s])
        msg = ''
        colour_idx = {}
        colour_rgbs = ('ff3b30', 'ff9500', 'ffd60a', '34c759', '00c7be', '007aff', 'af52de', 'ff2d92', 'f2f2f7', '1c1c1e')
        preview_dir = '/tmp/modtool-palettes'
        def apply_colour(item):
            if item not in tint:
                return 'item has no tint palette entry'
            palette, rows = tint[item]
            k = (colour_idx.get(item, -1) + 1) % len(colour_rgbs)
            colour_idx[item] = k
            rgb = colour_rgbs[k]
            src = '/tmp/gtav-upper/textures.rpf' if os.path.exists('/tmp/gtav-upper/textures.rpf') else '/mnt/nvme/gta6-source/textures.rpf'
            out = '/tmp/palette-ui-new.rpf'
            cmd = [os.path.join(TOOLS, 'palette_patch.py'), '--palette', palette, '--rows', ','.join(map(str, rows)),
                   '--rgb', rgb, '--source', src, '--out', out, '--preview-dir', preview_dir]
            import subprocess
            r = subprocess.run([sys.executable] + cmd, capture_output=True, text=True)
            if r.returncode != 0:
                return (r.stderr or r.stdout).strip()[-80:]
            if os.path.isdir('/tmp/gtav-upper'):
                import shutil
                shutil.copyfile(out, '/tmp/gtav-upper/textures.rpf')
                note = 'overlay'
            else:
                note = 'out only'
            return f'{palette} rows {rows} -> #{rgb} ({note}); p to preview'
        while True:
            stdscr.erase()
            h, w = stdscr.getmaxyx()
            title = f' RAGE MODTOOL  ·  Lucia  ·  save v{ver} '
            try:
                stdscr.attron(curses.color_pair(pair(curses.COLOR_CYAN)) | curses.A_BOLD)
                stdscr.addnstr(0, 0, title.ljust(w - 1), w - 1)
                stdscr.addnstr(0, max(0, w - len(title) - 14), 'the workbench', 13, curses.A_DIM)
                stdscr.attroff(curses.color_pair(pair(curses.COLOR_CYAN)) | curses.A_BOLD)
            except curses.error:
                pass
            left_w = max(30, w // 3)
            for i, s in enumerate(slots):
                cur = current.get(s)
                names = by_slot[s]
                p = pos[s]
                style = curses.A_REVERSE if i == sel else curses.A_NORMAL
                for col0, text in ((1, f'{s:9s}'), (11, f'{p+1}/{len(names)}')):
                    try:
                        stdscr.addnstr(2 + i, col0, text, left_w - col0 - 1, style if col0 == 1 else curses.A_DIM)
                    except curses.error:
                        pass
            if sel < len(slots):
                s = slots[sel]
                names = by_slot[s]
                x0 = left_w + 2
                top = 2
                rows = h - 6
                first = max(0, min(len(names) - (rows - 2), pos[s] - (rows - 2) // 2))
                try:
                    stdscr.attron(curses.A_BOLD)
                    stdscr.addnstr(top - 1, x0, f'── {s} '.ljust(max(1, w - x0 - 1), '─'), w - x0 - 1)
                    stdscr.attroff(curses.A_BOLD)
                except curses.error:
                    pass
                for r in range(rows - 2):
                    k = first + r
                    if k >= len(names): break
                    item, drawable = names[k]
                    y = top + r
                    is_cur = item == current.get(s)
                    is_sel = k == pos[s]
                    prefix = '▸ ' if is_sel else '  '
                    text = f'{prefix}{item}  {drawable[:max(10, w - x0 - 24)]}'
                    attr = curses.A_REVERSE if is_sel else (curses.A_BOLD if is_cur else curses.A_NORMAL)
                    try:
                        stdscr.addnstr(y, x0, text, w - x0 - 1, attr)
                        if item in col:
                            rgb = col[item]
                            try:
                                stdscr.addstr(y, w - 20, '████', curses.color_pair(pair(rgb256(rgb))))
                                stdscr.addstr(y, w - 15, f'#{rgb[0]:02x}{rgb[1]:02x}{rgb[2]:02x}')
                            except curses.error:
                                pass
                    except curses.error:
                        pass
            try:
                stdscr.attron(curses.A_DIM)
                stdscr.addnstr(h - 3, 1, '↑↓ slot  ←→ item  ⏎ apply  c colour  p preview  v viewer  q quit', w - 2)
                stdscr.attroff(curses.A_DIM)
                if msg:
                    stdscr.attron(curses.color_pair(pair(curses.COLOR_GREEN)))
                    stdscr.addnstr(h - 2, 1, msg, w - 2)
                    stdscr.attroff(curses.color_pair(pair(curses.COLOR_GREEN)))
            except curses.error:
                pass
            stdscr.refresh()
            ch = stdscr.getch()
            if ch in (ord('q'), 27):
                return 0
            if ch in (curses.KEY_UP, ord('k')):
                sel = (sel - 1) % len(slots); msg = ''
            elif ch in (curses.KEY_DOWN, ord('j')):
                sel = (sel + 1) % len(slots); msg = ''
            elif ch in (curses.KEY_LEFT, ord('h')):
                s = slots[sel]; pos[s] = (pos[s] - 1) % len(by_slot[s]); msg = ''
            elif ch in (curses.KEY_RIGHT, ord('l')):
                s = slots[sel]; pos[s] = (pos[s] + 1) % len(by_slot[s]); msg = ''
            elif ch in (ord('\n'), curses.KEY_ENTER, 13, 10):
                s = slots[sel]
                item = by_slot[s][pos[s]][0]
                old = current.get(s)
                args = [os.path.join(TOOLS, 'save_dial.py'), '--item', item]
                if old: args += ['--from', old]
                out = run(args + ['--state', 'auto'])
                if 'not in wearstates' in out or 'save_dial failed' in out:
                    out = run(args)
                ok = 'wrote' in out
                msg = f"applied {s} {item}: " + ('written' if ok else (out.splitlines()[-1][:70] if out else 'failed'))
                if ok:
                    ver, kits = worn()
                    for k in kits:
                        if k in idx: current[idx[k][0]] = k
            elif ch == ord('p'):
                args = [os.path.join(TOOLS, 'save_view.py'), '--out', '/tmp/modtool-ui-preview.png']
                if os.path.isdir(preview_dir): args += ['--palettes', preview_dir]
                out = run(args)
                msg = 'preview -> /tmp/modtool-ui-preview.png' if os.path.exists('/tmp/modtool-ui-preview.png') else out[-70:]
            elif ch == ord('v'):
                args = [sys.executable, os.path.join(TOOLS, 'save_view.py'), '--window', '--out', '/tmp/modtool-ui-preview.png']
                if os.path.isdir(preview_dir): args += ['--palettes', preview_dir]
                subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                msg = 'viewer window opened'
            elif ch == ord('c'):
                s = slots[sel]
                item = by_slot[s][pos[s]][0]
                msg = apply_colour(item)
    curses.wrapper(ui)
    return 0

if __name__ == '__main__':
    sys.exit(main())
