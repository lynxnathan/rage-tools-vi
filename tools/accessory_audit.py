#!/usr/bin/env python3
"""Audit every accessory item in the ped-parts catalogue: map, check and render on the worn look.

    python3 tools/accessory_audit.py [--workers 4] [--size 1100x1100] [--no-export]

Outputs:
  handoff/accessory-audit.tsv                 one row per accessory item
  handoff/accessory-audit/full/<group>__<item>.jpg   full-resolution preview on the base look
  handoff/accessory-audit/<group>.jpg         per-slot contact sheet
  handoff/accessory-audit/overview.jpg        all accessory items contact sheet

The base look is the current save with every accessory ped-parts slot excluded, built once by
save_view.py. Each accessory drawable is exported alone with SixNG `outfit --parts <drawable> --obj
--tex png` (cached under cache/accessory-audit/meshes) and composited onto that base scene in
apps/rage-view at the requested full resolution. `changed_px` is the pixel difference from the base
frame; an offered item with no visible pixels or a legacy cutscene body piece is marked explicitly.
"""
import argparse, concurrent.futures, csv, json, os, re, subprocess, sys, time
from collections import defaultdict
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
import save_view, workbench

PARTS = ROOT / 'handoff/tint/ped-parts-player_story000_00.json'
PALETTES = ROOT / 'handoff/tint/palettes'
SIXNG = save_view.SIXNG
WORK = save_view.WORK
GAME = save_view.GAME
VIEWER = save_view.VIEWER
CACHE = ROOT / 'cache/accessory-audit'
OUT = ROOT / 'handoff/accessory-audit'
TSV = ROOT / 'handoff/accessory-audit.tsv'
BASE_DEFAULT = '/tmp/audit-base'
CORE_SLOTS = {'top', 'outer', 'bottom', 'feet', 'full', 'head', 'eyes', 'teeth', 'hair',
              'brows', 'lashes', 'body upper', 'body lower', 'body hair'}
NOT_OFFERED_REASON = {
    'legacyheadcs': 'legacy cutscene head piece, not a wearable save slot',
    'legacypedcs': 'legacy cutscene full-body ped piece, not a wearable save slot',
}


def group_for(raw):
    if raw == 'neck':
        return 'necklace'
    if raw.startswith(('shades', 'specs')) or raw == 'gogglestactical':
        return 'glasses'
    return workbench.RAW_TO_GROUP.get(raw, raw)


def load_items():
    pj = json.load(open(PARTS))
    pj = pj.get('set', pj)
    slots, kits = defaultdict(set), {}
    variants_by_item = defaultdict(list)
    tint_by_drawable = {}
    for part in pj['parts']:
        raw = part.get('slot', '?')
        if raw in CORE_SLOTS:
            continue
        for v in part.get('variants', []):
            item = v['item']
            slots[raw].add(item)
            variants_by_item[item].append({'raw_slot': raw, 'group': group_for(raw),
                                           'drawable': part['drawable'],
                                           'tint': v.get('tint') or {}})
            t = v.get('tint') or {}
            if t.get('palette_name') and t.get('rows'):
                tint_by_drawable.setdefault(part['drawable'], (t['palette_name'], t['rows'][:3]))
    rows = []
    try:
        import wearstates
        G = wearstates.GAME['lucia']
    except Exception:
        G = {}
    for item, vars_ in sorted(variants_by_item.items()):
        raw = vars_[0]['raw_slot']
        group = vars_[0]['group']
        drawables = []
        for v in vars_:
            if v['drawable'] not in drawables:
                drawables.append(v['drawable'])
        preferred = next((d for d in drawables if '_full' in d), drawables[0])
        rec = G.get(int(item, 16))
        evidence = f'{rec[0]}: ' + ','.join(f'{s:08x}' for s in rec[1]) if rec else 'none -> base 44e21c90'
        offered = group in workbench.SLOTS and raw not in NOT_OFFERED_REASON
        rows.append({
            'raw_slot': raw, 'group': group, 'item': item, 'drawables': ';'.join(drawables),
            'drawable': preferred, 'state_evidence': evidence,
            'offered': 'yes' if offered else 'no', 'preview': '', 'changed_px': '',
            'status': '', 'notes': NOT_OFFERED_REASON.get(raw, ''),
            'tint': next((v['tint'] for v in vars_ if v['tint']), None),
            'alone': raw in NOT_OFFERED_REASON,
        })
    return rows, slots, tint_by_drawable


def ensure_base(base_dir, size, exclude_slots):
    base = Path(base_dir)
    scene = base / 'scene.tsv'
    png = base / 'base.png'
    if scene.exists() and png.exists():
        return scene, png
    base.mkdir(parents=True, exist_ok=True)
    cmd = [sys.executable, str(ROOT / 'tools/save_view.py'), '--out', str(png),
           '--renderer', 'raster', '--size', size, '--work-dir', str(base),
           '--exclude-slots', ','.join(sorted(exclude_slots))]
    print('[audit] building base look:', ' '.join(cmd[:4]), '...', flush=True)
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit('base look failed: ' + (r.stderr or r.stdout)[-500:])
    print(r.stdout.strip().splitlines()[-3:], flush=True)
    return scene, png


def parse_single_obj(obj_path, mtl_path, drawable, out_dir):
    mats = {}
    if os.path.exists(mtl_path):
        cur = None
        for line in open(mtl_path, errors='ignore'):
            p = line.split()
            if not p:
                continue
            if p[0] == 'newmtl':
                cur = p[1]; mats[cur] = {}
            elif cur and p[0] in ('map_Kd', 'map_Bump', 'Kd'):
                mats[cur][p[0]] = ' '.join(p[1:])
    V, VT, VN = [], [], []
    groups = {}
    cur = ''
    for line in open(obj_path, errors='ignore'):
        p = line.split()
        if not p:
            continue
        if p[0] == 'v': V.append(' '.join(p[1:]))
        elif p[0] == 'vt': VT.append(' '.join(p[1:]))
        elif p[0] == 'vn': VN.append(' '.join(p[1:]))
        elif p[0] == 'usemtl': cur = p[1]
        elif p[0] == 'f': groups.setdefault(cur, []).append(' '.join(p[1:]))
    rows, bounds = [], None
    for i, (mtl, faces) in enumerate(sorted(groups.items())):
        m = mats.get(mtl, {})
        obj_out = os.path.join(out_dir, f'part{i}.obj')
        if faces:
            with open(obj_out, 'w') as f:
                for v in V: f.write('v ' + v + '\n')
                for t in VT: f.write('vt ' + t + '\n')
                for n in VN: f.write('vn ' + n + '\n')
                for fc in faces: f.write('f ' + fc + '\n')
            for v in V:
                xyz = [float(x) for x in v.split()[:3]]
                if bounds is None: bounds = [xyz[:], xyz[:]]
                else:
                    for k in range(3):
                        bounds[0][k] = min(bounds[0][k], xyz[k])
                        bounds[1][k] = max(bounds[1][k], xyz[k])
        kd = m.get('map_Kd') or m.get('Kd', '').strip()
        is_mask = '_g_tint_' in (kd or '')
        albedo = ''
        if kd:
            png = os.path.join(os.path.dirname(obj_path), kd) if not os.path.isabs(kd) else kd
            if os.path.exists(png):
                albedo = save_view.png_to_raw(png, os.path.join(out_dir, f'part{i}-albedo.raw'))
        bump = m.get('map_Bump', '')
        normal = ''
        if bump:
            png = os.path.join(os.path.dirname(obj_path), bump) if not os.path.isabs(bump) else bump
            if os.path.exists(png):
                normal = save_view.png_to_raw(png, os.path.join(out_dir, f'part{i}-normal.raw'))
        rows.append({'obj': obj_out, 'albedo': albedo, 'normal': normal, 'mask': is_mask})
    if not rows:
        raise RuntimeError('no material groups in ' + str(obj_path))
    if bounds:
        print(f'[audit] {drawable}: bounds {[[round(x,3) for x in b] for b in bounds]}', flush=True)
    return rows


def export_drawable(drawable):
    out = CACHE / 'meshes' / drawable
    meta = out / 'mesh.json'
    if meta.exists():
        try:
            return json.loads(meta.read_text())
        except Exception:
            pass
    out.mkdir(parents=True, exist_ok=True)
    glb = out / 'one.glb'
    cmd = [SIXNG, 'outfit', 'player_story000_00', '--game', GAME, '--work', WORK,
           '--parts', drawable, '-o', str(glb), '--obj', '--tex', 'png', '--quiet']
    r = subprocess.run(cmd, capture_output=True, text=True)
    obj = out / 'one.obj'
    mtl = out / 'one.mtl'
    if r.returncode != 0 or not obj.exists():
        raise RuntimeError(f'{drawable}: sixng failed: ' + ((r.stderr or r.stdout)[-300:]))
    rows = parse_single_obj(str(obj), str(mtl), drawable, str(out))
    meta.write_text(json.dumps(rows, indent=1))
    return rows


def tint_for(row, tint_by_drawable):
    t = row.get('tint') or {}
    if t.get('palette_name') and t.get('rows'):
        return t['palette_name'], t['rows'][:3]
    return None


def render_item(row, base_scene_rows, base_img, tint_by_drawable, size, out_dir):
    rows = export_drawable(row['drawable'])
    palette_rows = tint_for(row, tint_by_drawable) or tint_by_drawable.get(row['drawable'])
    lines = []
    if not row['alone']:
        lines.extend(base_scene_rows)
    for r in rows:
        palette, prows = '', ''
        if r.get('mask') and palette_rows:
            palette = palette_rows[0]
            prows = ','.join(str(x) for x in palette_rows[1])
        lines.append('\t'.join([r['obj'], r['albedo'], r['normal'], palette, prows, '0']))
    work = os.path.join(out_dir, 'tmp', str(row['item']))
    os.makedirs(work, exist_ok=True)
    scene = os.path.join(work, 'scene.tsv')
    with open(scene, 'w') as f:
        f.write('\n'.join(lines) + '\n')
    png = os.path.join(work, 'preview.png')
    cmd = [VIEWER, '--scene', scene, '--y-up', '--palette-dir', str(PALETTES),
           '--size', size, '--out', png, '--renderer', 'raster']
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0 or not os.path.exists(png):
        raise RuntimeError('viewer failed: ' + ((r.stderr or r.stdout)[-300:]))
    im = Image.open(png).convert('RGB')
    diff = 0
    if base_img.size == im.size:
        grey = ImageChops.difference(base_img, im).convert('L').point(lambda v: 255 if v > 8 else 0)
        diff = grey.histogram()[255]
    # Small accessories (earrings, nails, pendant, chain, inner headphones, shirt tag) can change
    # fewer than 100 pixels on a full-body 1100x1100 frame. Render those alone as an isolated
    # full-resolution preview so the item itself is visible, and record the on-body delta.
    isolated_note = ''
    if row['offered'] == 'yes' and diff < 100 and not row['alone']:
        work2 = os.path.join(work, 'isolated')
        os.makedirs(work2, exist_ok=True)
        scene2 = os.path.join(work2, 'scene.tsv')
        with open(scene2, 'w') as f:
            f.write('\n'.join(lines[len(base_scene_rows):]) + '\n')
        png2 = os.path.join(work2, 'preview.png')
        r2 = subprocess.run([VIEWER, '--scene', scene2, '--y-up', '--palette-dir', str(PALETTES),
                             '--size', size, '--out', png2, '--renderer', 'raster'],
                            capture_output=True, text=True)
        if r2.returncode == 0 and os.path.exists(png2):
            im2 = Image.open(png2).convert('RGB')
            bg = im2.getpixel((0, 0))
            grey = ImageChops.difference(im2, Image.new('RGB', im2.size, bg)).convert('L').point(lambda v: 255 if v > 10 else 0)
            standalone = grey.histogram()[255]
            if standalone >= 200:
                im = im2
                isolated_note = f'isolated preview (on-body delta {diff} px; standalone {standalone} px)'
            else:
                isolated_note = f'isolated preview too small ({standalone} px)'
    safe_group = re.sub(r'[^A-Za-z0-9]+', '_', row['group'])
    full_path = Path(out_dir) / 'full' / f'{safe_group}__{row["item"]}.jpg'
    os.makedirs(os.path.dirname(full_path), exist_ok=True)
    im.save(full_path, quality=88)
    row['changed_px'] = diff
    row['preview'] = str(full_path.relative_to(ROOT))
    if isolated_note:
        row['notes'] = (row['notes'] + '; ' + isolated_note).strip('; ')
    row['_image'] = im
    return row


def make_sheets(rows):
    font = ImageFont.load_default()
    by_group = defaultdict(list)
    for row in rows:
        by_group[row['group']].append(row)
    for group, items in sorted(by_group.items()):
        items.sort(key=lambda r: (r['raw_slot'], r['item']))
        cols = min(4, len(items))
        tw, th, label_h = 300, 300, 30
        halo = 0 if group not in ('legacyheadcs', 'legacypedcs') else 1
        rows_n = (len(items) + cols - 1) // cols
        sheet = Image.new('RGB', (cols * tw, rows_n * (th + label_h)), (10, 12, 16))
        dr = ImageDraw.Draw(sheet)
        for i, row in enumerate(items):
            im = row['_image'].resize((tw, th), Image.Resampling.LANCZOS)
            x, y = (i % cols) * tw, (i // cols) * (th + label_h)
            sheet.paste(im, (x, y))
            label = f"{row['item']} {row['drawable'].split('_')[0]} {'PASS' if row['status']=='PASS' else row['status']}"
            dr.text((x + 5, y + th + 7), label[:46], fill=(220, 224, 232), font=font)
        safe_group = re.sub(r'[^A-Za-z0-9]+', '_', group)
        sheet.save(OUT / f'{safe_group}.jpg', quality=88)
    # overview: all items, 12 columns
    cols, tw, th, label_h = 12, 180, 180, 22
    allrows = sorted(rows, key=lambda r: (r['group'], r['item'], r['raw_slot']))
    rows_n = (len(allrows) + cols - 1) // cols
    sheet = Image.new('RGB', (cols * tw, rows_n * (th + label_h)), (10, 12, 16))
    dr = ImageDraw.Draw(sheet)
    for i, row in enumerate(allrows):
        im = row['_image'].resize((tw, th), Image.Resampling.LANCZOS)
        x, y = (i % cols) * tw, (i // cols) * (th + label_h)
        sheet.paste(im, (x, y))
        dr.text((x + 3, y + th + 4), row['item'], fill=(205, 210, 220), font=font)
    sheet.save(OUT / 'overview.jpg', quality=86)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--workers', type=int, default=4)
    ap.add_argument('--size', default='1100x1100')
    ap.add_argument('--base-dir', default=BASE_DEFAULT)
    ap.add_argument('--no-export', action='store_true')
    ap.add_argument('--only-export', action='store_true')
    a = ap.parse_args()
    rows, slots, tint_by_drawable = load_items()
    CACHE.mkdir(parents=True, exist_ok=True)
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / 'full').mkdir(parents=True, exist_ok=True)
    if not a.only_export:
        base_scene, base_png = ensure_base(a.base_dir, a.size, set(slots.keys()))
    drawables = sorted({r['drawable'] for r in rows})
    print(f'[audit] {len(rows)} accessory items over {len(slots)} raw slots, {len(drawables)} drawables; base={a.base_dir}', flush=True)
    if not a.no_export:
        t0 = time.time()
        def work(d):
            try:
                export_drawable(d)
                return d, None
            except Exception as e:
                return d, str(e)
        with concurrent.futures.ThreadPoolExecutor(max_workers=a.workers) as pool:
            for i, (d, err) in enumerate(pool.map(work, drawables), 1):
                if err:
                    print(f'[audit] export {i}/{len(drawables)} {d}: FAIL {err}', flush=True)
                elif i % 10 == 0 or i == len(drawables):
                    print(f'[audit] exported {i}/{len(drawables)} drawables ({time.time()-t0:.1f}s)', flush=True)
        if a.only_export:
            return 0
    base_rows = [l.rstrip('\n') for l in open(Path(a.base_dir) / 'scene.tsv') if l.strip()]
    base_img = Image.open(Path(a.base_dir) / 'base.png').convert('RGB')
    t0 = time.time()
    def render_one(row):
        try:
            render_item(row, base_rows, base_img, tint_by_drawable, a.size, str(CACHE))
            if row['offered'] == 'yes':
                row['status'] = 'PASS' if (int(row['changed_px']) >= 100 or 'standalone' in row['notes']) else 'REVIEW'
            else:
                row['status'] = 'NOT_OFFERED'
            if row['status'] == 'REVIEW':
                row['notes'] = (row['notes'] + '; no visible changed pixels vs base').strip('; ')
        except Exception as e:
            row['status'] = 'FAIL'
            row['notes'] = str(e)[-200:]
        return row
    with concurrent.futures.ThreadPoolExecutor(max_workers=a.workers) as pool:
        for i, row in enumerate(pool.map(render_one, rows), 1):
            if i % 10 == 0 or i == len(rows):
                print(f'[audit] rendered {i}/{len(rows)} ({time.time()-t0:.1f}s) last={row["item"]} {row["group"]} {row["status"]} px={row["changed_px"]}', flush=True)
    make_sheets(rows)
    fields = ['group', 'raw_slot', 'item', 'drawable', 'drawables', 'state_evidence',
              'offered', 'preview', 'changed_px', 'status', 'notes']
    with open(TSV, 'w', newline='') as f:
        w = csv.DictWriter(f, fieldnames=fields, delimiter='\t', extrasaction='ignore')
        w.writeheader(); w.writerows(rows)
    counts = defaultdict(int)
    for r in rows:
        counts[r['status']] += 1
    print(f'[audit] wrote {TSV} ({len(rows)} rows) and {OUT} — {dict(counts)}', flush=True)
    return 0 if all(r['status'] in ('PASS', 'NOT_OFFERED') for r in rows) else 1


if __name__ == '__main__':
    raise SystemExit(main())
