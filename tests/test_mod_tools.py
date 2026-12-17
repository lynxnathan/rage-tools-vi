"""Smoke tests for the mod-tool and preview helpers (no game, no save required)."""
import csv
import json
import struct
import sys
import tempfile
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
FAILED = []

def check(name, condition, detail=""):
    if condition:
        print(f"  ok    {name}")
    else:
        print(f"  FAIL  {name} {detail}")
        FAILED.append(name)

def main():
    # save_view: hair colour names, body-slider argument mapping, hair GLB -> OBJ
    import save_view
    check("save_view hair_rgb jet black (game swatch)", save_view.hair_rgb("Jet Black") == [17, 17, 17])
    check("save_view hair_rgb copper brown (game swatch)", save_view.hair_rgb("Copper Brown") == [53, 39, 27])
    check("save_view hair_rgb light blonde (game swatch)", save_view.hair_rgb("Light Blonde") == [72, 62, 45])
    stops = save_view.hair_stops_for_id('02851771', 'Copper Brown')
    check("save_view hair swatch has root->tip gradient",
          len(stops) == 16 and sum(stops[0]) < sum(stops[-1]))
    with tempfile.TemporaryDirectory() as tmp:
        raw = Path(tmp) / 'hair.raw'
        save_view.gradient_raw(stops, str(raw))
        b = raw.read_bytes()
        w, h = struct.unpack_from('<II', b, 0)
        top = list(b[8:11]); bot = list(b[8 + (h - 1) * w * 4: 8 + (h - 1) * w * 4 + 3])
        check("save_view gradient_raw 4x64 root dark tip light",
              (w, h) == (4, 64) and len(b) == 8 + w * h * 4 and top == stops[0] and bot == stops[-1],
              f"{(w, h)} {top} {bot}")
    check("save_view hair colour table covers Lucia's 53 colours",
          len(save_view.hair_colours()) == 53
          and all(len(v.get('stops', [])) == 16 for v in save_view.hair_colours().values()))
    tone = save_view.skin_factor_for_kits(['14e0819e'])
    check("save_view applies the game complexion tone to skin materials only",
          tone and abs(tone[0] - 0.786317 * save_view.SKIN_TONE_GAIN) < 1e-4
          and abs(tone[2] - 0.339061 * save_view.SKIN_TONE_GAIN) < 1e-4
          and save_view.is_skin_material('head_fr1_cau_150_y_full_shader00_x')
          and save_view.is_skin_material('hand_fr1_000_nude_cull_shader00_x')
          and save_view.is_skin_material('feet_fr1_000_nude_cull_shader00_x')
          and not save_view.is_skin_material('head_fr1_cau_150_y_eyes_full_shader00_x')
          and not save_view.is_skin_material('teethmodular_fr1_000_regular_ws00_full_shader00_x'))
    with tempfile.TemporaryDirectory() as tmp:
        from PIL import Image
        png = Path(tmp) / 'skin.png'
        Image.new('RGBA', (2, 2), (255, 255, 255, 255)).save(png)
        save_view.apply_skin_tone_png(str(png), tone)
        first = Image.open(png).convert('RGB').getpixel((0, 0))
        save_view.apply_skin_tone_png(str(png), tone)
        second = Image.open(png).convert('RGB').getpixel((0, 0))
        check("apply_skin_tone_png warms skin once without compounding",
              first[0] > first[1] > first[2] and first == second, f"{first} {second}")
    with tempfile.TemporaryDirectory() as tmp:
        engine = Path(tmp) / 'save-garage' / 'engine'
        engine.mkdir(parents=True)
        (engine / 'bodysliders.json').write_text(json.dumps({'sliders': [
            {'id': 'c3f0ff7d', 'name': 'Butt: shape', 'opts': [[1.0, '2aa94b1d']]},
            {'id': 'x', 'name': 'Weight: back', 'opts': [[0.5, 'deadbeef']]},
            {'id': 'y', 'name': 'Other: control z', 'opts': [[1.0, 'cafebabe']]},
        ]}))
        old = save_view.TOOLS
        save_view.TOOLS = tmp
        try:
            arg = save_view.body_shape_arg(['2aa94b1d', 'deadbeef', 'cafebabe', 'unknown'])
        finally:
            save_view.TOOLS = old
        check("save_view body_shape_arg maps sliders", arg == 'gcbutt=1,gcweightback=0.5', arg)

    # synthetic hair GLB: one triangle with normal + UV -> OBJ keeps v/vt/vn and face indices
    with tempfile.TemporaryDirectory() as tmp:
        doc = {
            'asset': {'version': '2.0'},
            'buffers': [{'byteLength': 104}],
            'bufferViews': [
                {'buffer': 0, 'byteOffset': 0, 'byteLength': 36},
                {'buffer': 0, 'byteOffset': 36, 'byteLength': 24},
                {'buffer': 0, 'byteOffset': 60, 'byteLength': 36},
                {'buffer': 0, 'byteOffset': 96, 'byteLength': 6},
            ],
            'accessors': [
                {'bufferView': 0, 'componentType': 5126, 'count': 3, 'type': 'VEC3'},
                {'bufferView': 1, 'componentType': 5126, 'count': 3, 'type': 'VEC2'},
                {'bufferView': 2, 'componentType': 5126, 'count': 3, 'type': 'VEC3'},
                {'bufferView': 3, 'componentType': 5123, 'count': 3, 'type': 'SCALAR'},
            ],
            'meshes': [{'name': 'hair_x', 'primitives': [{'attributes': {'POSITION': 0, 'TEXCOORD_0': 1, 'NORMAL': 2},
                                                         'indices': 3}]}],
        }
        jb = json.dumps(doc).encode()
        jb += b' ' * ((4 - len(jb) % 4) % 4)
        bb = (struct.pack('<9f', 0, 0, 0, 1, 0, 0, 0, 1, 0)
              + struct.pack('<6f', 0, 0, 1, 0, 0, 1)
              + struct.pack('<9f', 0, 0, 1, 0, 0, 1, 0, 0, 1)
              + struct.pack('<3H', 0, 1, 2))
        bb += b'\0' * ((4 - len(bb) % 4) % 4)
        glb = struct.pack('<III', 0x46546C67, 2, 12 + 8 + len(jb) + 8 + len(bb))
        glb += struct.pack('<II', len(jb), 0x4E4F534A) + jb
        glb += struct.pack('<II', len(bb), 0x004E4942) + bb
        gpath = Path(tmp) / 'hair.glb'
        gpath.write_bytes(glb)
        opath = Path(tmp) / 'hair.obj'
        ok = save_view.hair_glb_to_obj(str(gpath), str(opath))
        lines = opath.read_text().splitlines() if opath.exists() else []
        check("save_view hair GLB -> OBJ keeps v/vt/vn/uv",
              ok and sum(l.startswith('v ') for l in lines) == 3
              and sum(l.startswith('vt ') for l in lines) == 3
              and sum(l.startswith('vn ') for l in lines) == 3
              and any(l.startswith('f 1/1/1 2/2/2 3/3/3') for l in lines), '\n'.join(lines[:6]))

    # palette_patch: swizzle4 roundtrip
    import palette_patch
    raw = bytes((i * 37 + (i >> 5) * 11) & 0xFF for i in range(64 * 256 * 4))
    with tempfile.TemporaryDirectory() as tmp:
        tiled = palette_patch.swizzle4(raw, 64, 256, True)
        back = palette_patch.swizzle4(tiled, 64, 256, False)
        check("palette swizzle4 roundtrip", back == raw)

    # join_zlib_streams: two synthetic streams joined in offset order
    import join_zlib_streams
    with tempfile.TemporaryDirectory() as tmp:
        p1 = b'hello-' * 20; p2 = b'world' * 30
        z1, z2 = zlib.compress(p1), zlib.compress(p2)
        data = b'prefix' + z2 + b'gap' + z1
        arch = Path(tmp) / 'a.bin'; arch.write_bytes(data)
        ranges = Path(tmp) / 'r.tsv'
        ranges.write_text(
            'kind\tstart\tend\tstored_bytes\tdecoded_bytes\n'
            f'zlib\t0x{6 + len(z2) + 3:x}\t0x{6 + len(z2) + 3 + len(z1):x}\t{len(z1)}\t{len(p1)}\n'
            f'zlib\t0x6\t0x{6 + len(z2):x}\t{len(z2)}\t{len(p2)}\n')
        out = Path(tmp) / 'joined.bin'
        old_argv = sys.argv
        try:
            sys.argv = ['join_zlib_streams.py', str(arch), str(ranges), '0x0', '2', str(out)]
            join_zlib_streams.main()
        finally:
            sys.argv = old_argv
        check("join_zlib_streams joins in offset order", out.read_bytes() == p2 + p1)

    # coverage_report: synthetic handoff artifacts produce rows and gap reason
    import coverage_report
    with tempfile.TemporaryDirectory() as tmp:
        t = Path(tmp)
        (t / 'cov.tsv').write_text('archive\tsize\tunion_covered\tsides\nok\t100\t100\t-\nbad\t100\t60\t-\n')
        (t / 'corpus.tsv').write_text('archive\tranges\tzlib\tpacks\texact_packs\tentries\nok\t2\t1\t0\t0\t3\n')
        (t / 'unclass.tsv').write_text('archive\tranges\tbytes\tlargest_span\tlargest_start\n')
        out = t / 'out.tsv'
        old_argv = sys.argv
        try:
            sys.argv = ['coverage_report.py', '--coverage', str(t / 'cov.tsv'),
                        '--corpus', str(t / 'corpus.tsv'), '--unclassified', str(t / 'unclass.tsv'),
                        '--tsv', str(out)]
            coverage_report.main()
        finally:
            sys.argv = old_argv
        rows = list(csv.DictReader(out.open(), delimiter='\t'))
        check("coverage_report marks a gap", rows[1]['gap_bytes'] == '40' and rows[1]['reason'] == 'not-covered',
              str(rows))

    # preview_fit: dark background trimmed, transparent corner, 1100 square
    from PIL import Image
    import preview_fit
    with tempfile.TemporaryDirectory() as tmp:
        im = Image.new('RGB', (200, 200), (10, 10, 10))
        for y in range(50, 150):
            for x in range(75, 125):
                im.putpixel((x, y), (200, 100, 50))
        src = Path(tmp) / 'in.png'; dst = Path(tmp) / 'out.png'
        im.save(src)
        old_argv = sys.argv
        try:
            sys.argv = ['preview_fit.py', '--in', str(src), '--out', str(dst)]
            preview_fit.main()
        finally:
            sys.argv = old_argv
        fitted = Image.open(dst).convert('RGBA')
        check("preview_fit writes 1100 square", fitted.size == (1100, 1100))
        check("preview_fit keeps transparent margin and figure", fitted.getpixel((0, 0))[3] == 0 and fitted.getpixel((550, 550))[3] > 200)

    # workbench hair colour helper + slots include body
    import workbench
    check("workbench hair_rgb matches", workbench.hair_rgb("Copper Brown") == save_view.hair_rgb("Copper Brown"))
    check("renderers open on the front 3/4 view",
          'theta: Math.PI / 2 - 0.6' in (ROOT / 'tools/viewer.js').read_text()
          and 'look.yaw.unwrap_or(-0.6)' in (ROOT / 'apps/rage-view/src/main.rs').read_text())
    old_mode = workbench.preview_mode
    workbench.set_preview_mode('save')
    save_mode = workbench.preview_mode == 'save'
    workbench.set_preview_mode('story')
    check("workbench preview defaults to original story and toggles",
          old_mode == 'story' and save_mode and workbench.preview_mode == 'story')
    wb_src = (ROOT / 'tools/workbench.py').read_text()
    html_src = (ROOT / 'tools/workbench.html').read_text()
    sv_src = (ROOT / 'tools/save_view.py').read_text()
    check("workbench story-default preview wiring",
          '/api/preview-mode' in wb_src and '--story-default' in wb_src
          and 'preview_mode' in wb_src and 'set-look' in html_src and 'stage-mode' in html_src)
    check("workbench modules cache-busted and story default CLI present",
          '/viewer.js?v=' in html_src and '/rtviewer.js?v=' in (ROOT / 'tools/viewer.js').read_text()
          and '--story-default' in sv_src)
    check("save_view removes its scratch work dir", 'atexit.register(shutil.rmtree, work, True)' in sv_src)
    check("workbench slots include body", "body" in workbench.SLOTS)
    check("workbench render settings include FSR scale/upscaler",
          workbench.render_settings.get('render_scale') == 0.67
          and workbench.render_settings.get('upscaler') == 'fsr')
    rt_src = (ROOT / 'tools/rtviewer.js').read_text()
    check("rtviewer packs BVH-reordered triangle materials", "w(6, mat[t], tx, ty, tz)" in rt_src)
    check("rtviewer accumulates linear radiance and shades hair strands",
          'LDR_FS' in rt_src and 'MAX_SAMPLES' in rt_src and 'hair > 0.5' in rt_src)
    check("rtviewer marks hair material from glTF name", "/^hair$/i.test(m.name" in rt_src)
    check("webglb writes glTF V convention; RT flips only hair gradient",
          '[c.uv[0], 1.0 - c.uv[1]]' in (ROOT / 'apps/rage-view/src/webglb.rs').read_text()
          and "vec2(uv.x, 1.0 - uv.y)" in rt_src and "textureGrad(uImg, vec3(texUV" in rt_src)
    check("rtviewer scene-light frame uniforms ready for ambiance",
          'uSunDir' in rt_src and 'uSunColor' in rt_src and 'uAmbient' in rt_src and 'uBackground' in rt_src)
    check("rtviewer ambient fill keeps shadowed clothes from turning skin-toned",
          'ambient: [0.26, 0.28, 0.32]' in rt_src
          and 'else rad += tp * uAmbient * 1.15' in rt_src
          and 'else rad += tp * albedo * ambCol * 0.35' in rt_src)
    wb_html = (ROOT / 'tools/workbench.html').read_text()
    check("workbench has three-stage loading UI wired to viewer/RT events",
          all(k in wb_html for k in ['load-steps', 'handleViewerStage', 'prepareLookLoad', 'rt:samples', 'rt:upload', 'glb:downloaded'])
          and 'onStage: handleViewerStage' in wb_html)
    check("workbench sliders/buttons are high-contrast controls",
          '::-webkit-slider-thumb' in wb_html and '::-moz-range-thumb' in wb_html
          and 'width:100%;height:32px' in wb_html and 'border-color:#55627a' in wb_html)
    clips = json.load(open(ROOT / 'tools/anim_clips.json'))
    clips_jason = json.load(open(ROOT / 'tools/anim_clips_jason.json'))
    check("animation catalog: female 110 / male 176 clips with curated primaries first",
          len(clips) == 110 and len(clips_jason) == 176
          and [c['label'] for c in clips[:7]] == ['Idle', 'Walk', 'Run', 'Sprint', 'Ready idle', 'Dance', 'Stamina low']
          and [c['label'] for c in clips_jason[:7]] == ['Idle', 'Walk', 'Run', 'Sprint', 'Dance', 'Ready walk', 'Stamina low']
          and all(c['clip'].startswith('mega_female_character@lucia@') for c in clips)
          and all(c['clip'].startswith('mega_male_character@jason@') for c in clips_jason),
          (len(clips), len(clips_jason)))
    check("animation catalog labels unique, durations positive and transitions searchable",
          len({c['label'] for c in clips}) == len(clips)
          and len({c['label'] for c in clips_jason}) == len(clips_jason)
          and all(c.get('duration', 0) > 0 and c.get('group') for c in clips + clips_jason)
          and any('Walk stop · stop fwd' in c['label'] for c in clips_jason)
          and any('Dance · cheering idle a' in c['label'] for c in clips)
          and (ROOT / 'tools/build_anim_clips.py').is_file())
    viewer_src = (ROOT / 'tools/viewer.js').read_text()
    check("workbench animation wiring (lazy skinned GLB + clips + hair attach)",
          'loadAnimation' in viewer_src and 'AnimationMixer' in viewer_src and 'SKEL_Head' in viewer_src
          and '/look-anim.glb' in wb_src and "'animations'" in wb_src
          and all(k in wb_html for k in ['id="anim-play"', 'id="anim-clip"', 'id="anim-time"', 'id="anim-rest"'])
          and 'onAnimation: updateAnimUI' in wb_html)
    sav_src = (ROOT / 'tools/save_view.py').read_text()
    check("save_view exports skinned animated GLB for story and save look",
          '--anim-glb' in sav_src and '--anim-only' in sav_src and '--clip' in sav_src and '--tint' in sav_src)
    check("variable path hops wired 0..16",
          'Math.min(16' in (ROOT / 'tools/viewer.js').read_text()
          and 'min="0" max="16"' in (ROOT / 'tools/workbench.html').read_text()
          and 'min(16' in (ROOT / 'tools/workbench.py').read_text())
    check("rtviewer uses ray differentials/ray cones + textureGrad",
          'textureGrad' in rt_src and 'uvGrad' in rt_src and 'dDdx' in rt_src and 'ray-cone' in rt_src.lower())
    check("rtviewer uses R2 QMC sampling and SVGF-style denoise",
          'r2seq' in rt_src and 'hash22' in rt_src and 'ATROUS_FS' in rt_src
          and 'DEMOD_FS' in rt_src and 'uStep' in rt_src)
    check("rtviewer keys G-buffer/accumulation on scene version",
          'sceneVersion' in rt_src and 'const key = [sceneVersion' in rt_src)
    check("FSR shaders vendored and credited",
          all((ROOT / 'tools/vendor/fsr' / f).is_file() for f in ('easu.frag', 'rcas.frag', 'LICENSE.txt'))
          and 'easu-rcas-shader' in (ROOT / 'CREDITS.md').read_text())
    for group in ('piercing', 'mask', 'wraps', 'gloves', 'socks', 'belt', 'rings', 'neckwear', 'headphones'):
        check(f"workbench slot {group}", group in workbench.SLOTS)
    cat = workbench.load_catalogue()
    accessory_items = 0
    for raw, group in [('piercing', 'piercing'), ('mask', 'mask'), ('wrapbalaclava', 'wraps'),
                       ('gloves', 'gloves'), ('sockssports', 'socks'),
                       ('beltattachmentmilitary', 'belt'), ('apronwaist', 'belt'),
                       ('ringsassort', 'rings'), ('neckweartie', 'neckwear'),
                       ('headphonesinner', 'headphones'), ('headphonesover', 'headphones'),
                       ('armorarmswat', 'armor'), ('fingernailsnatural', 'fingernails'),
                       ('toenailsnatural', 'toenails'), ('ankletsprison', 'anklets'),
                       ('camerahelmet', 'camera helmet'), ('lightssports', 'sports light'),
                       ('tagname', 'name tag'), ('bodicebustier', 'bodice'),
                       ('gilethivis', 'gilets')]:
        check(f"workbench groups {raw}->{group}", workbench.RAW_TO_GROUP.get(raw) == group and group in cat)
    # every accessory item in the ped-parts catalogue resolves to a workbench slot and a drawable
    pj = json.load(open(ROOT / 'handoff/tint/ped-parts-player_story000_00.json'))
    pj = pj.get('set', pj)
    core_slots = {'top', 'outer', 'bottom', 'feet', 'full', 'head', 'eyes', 'teeth', 'hair',
                  'brows', 'lashes', 'body upper', 'body lower', 'body hair'}
    pj_slots = {}
    for part in pj['parts']:
        pj_slots.setdefault(part.get('slot', '?'), set()).update(v['item'] for v in part.get('variants', []))
    missing = []
    for raw, items in pj_slots.items():
        if raw in core_slots:
            continue
        for item in items:
            if raw == 'neck':
                group = 'necklace'
            elif raw.startswith(('shades', 'specs')) or raw == 'gogglestactical':
                group = 'glasses'
            else:
                group = workbench.RAW_TO_GROUP.get(raw, raw)
            found = any(item in cat.get(group, {}) for _ in (0,))
            if not found:
                missing.append((raw, group, item))
            else:
                accessory_items += 1
    check("every ped-parts accessory item resolves in workbench", not missing,
          str(missing[:5]) + f" ({accessory_items} items)")
    import save_dial
    check("save_dial auto_state known", save_dial.auto_state('lucia', '0e8a9c30')[0] == '44e21c90')
    check("save_dial auto_state base fallback", save_dial.auto_state('lucia', '1f0413a1')[0] == '44e21c90')
    accessory_ids = sorted({it for raw, items in pj_slots.items() if raw not in core_slots for it in items})
    check("save_dial auto_state for every accessory item",
          all(len(save_dial.auto_state('lucia', it)[0]) == 8 for it in accessory_ids),
          f"{len(accessory_ids)} items")
    # body dials: 35 sliders, master weight -> all 12 Weight: layers, obliques maps to SixNG muffin
    import body_dial
    _, sliders, shape_layer = body_dial.load_sliders()
    check("body_dial 35 sliders", len(sliders) == 35 and len(shape_layer) > 300, str(len(sliders)))
    wpick = body_dial.weight_pick(sliders, 1.0)
    wsliders = [x for x in sliders if x['name'].startswith('Weight: ')]
    check("body_dial master weight covers 12 regions", len(wpick) == 12 and len(wsliders) == 12,
          f"{len(wpick)} layers")
    check("body_dial master weight kits are the 1.0 kits",
          all(wpick[x['id']] == dict((round(v, 4), k) for v, k in x['opts'])[1.0] for x in wsliders))
    check("body_dial pick_kit snaps and clears",
          body_dial.pick_kit(wsliders[0], 0.46)[0] == dict((round(v, 4), k) for v, k in wsliders[0]['opts'])[0.5]
          and body_dial.pick_kit(wsliders[0], 'none')[0] == '')
    setp = body_dial.parse_set(sliders, ['Weight: obliques=0.5', 'Butt: shape=1.0'])
    check("body_dial --set parses names", len(setp) == 2 and setp[body_dial.find_slider(sliders, 'Butt: shape')['id']]
          == dict((round(v, 4), k) for v, k in body_dial.find_slider(sliders, 'Butt: shape')['opts'])[1.0])
    check("save_view obliques maps to SixNG muffin",
          save_view.BODY_SLIDER_CONTROLS.get('Weight: obliques') == 'gcweightmuffin'
          and save_view.BODY_SLIDER_CONTROLS.get('Muscle: obliques') == 'gcmusclemuffin')
    # every one of the 35 body slider names has a preview control mapping; Other hashes are bcrypt names
    mapped = {x['name'] for x in sliders}
    check("save_view maps every body slider", all(n in save_view.BODY_SLIDER_CONTROLS for n in mapped),
          str([n for n in mapped if n not in save_view.BODY_SLIDER_CONTROLS][:5]))
    check("save_view Other controls map to SixNG names",
          save_view.BODY_SLIDER_CONTROLS.get('Other: control 2651eb30') == 'gcbreastspacing'
          and save_view.BODY_SLIDER_CONTROLS.get('Other: control 7de8f05d') == 'gcbellyround'
          and save_view.BODY_SLIDER_CONTROLS.get('Other: control b0eae798') == 'gcplasticbreasts')

    # quick-look accordion: canonical outfits from SixNG ped-look for Lucia/Mandy/Jason/Shirley
    looks = json.load(open(ROOT / 'tools/look_outfits.json'))
    check("look_outfits: Lucia, Mandy, Jason, Shirley canonical outfits",
          list(looks) == ['lucia', 'mandy', 'jason', 'shirley']
          and len(looks['lucia']['outfits']) == 272 and len(looks['mandy']['outfits']) == 9
          and len(looks['jason']['outfits']) == 232 and len(looks['shirley']['outfits']) == 10
          and all(c['model'] in ('player_story000_00', 'cs_mandy', 'player_story000_01', 'cs_shirley_baker') for c in looks.values()),
          str([(k, len(v['outfits'])) for k, v in looks.items()]))
    check("Shirley quick-look uses her generated base look and swimsuit outfit",
          looks['shirley']['base'] == 'shirley_baker' and looks['shirley']['default_outfit'] == 0
          and 'swimsuit' in looks['shirley']['outfits'][0]['label'].lower()
          and (ROOT / looks['shirley']['parts']).is_file()
          and (ROOT / 'handoff/tint/ped-parts-cs_shirley_baker.json').is_file())
    check("Mandy quick-look defaults to her bikini outfit (outfit 1)",
          looks['mandy']['default_outfit'] == 1
          and 'bikini' in looks['mandy']['outfits'][1]['label'].lower()
          and looks['mandy']['outfits'][1]['id'] == '181b1544'
          and any(k == '662d9bf7' for k in looks['mandy']['outfits'][1]['kits'])
          and any(k == '191c995c' for k in looks['mandy']['outfits'][1]['kits']))
    check("look_outfits part files exist and outfits carry hex kits",
          all((ROOT / c['parts']).is_file() for c in looks.values())
          and all(all(len(k) == 8 and all(ch in '0123456789abcdef' for ch in k)
                      for k in o['kits']) for c in looks.values() for o in c['outfits'][:20]))
    import quick_look
    ci, co = quick_look.find_outfit(looks['mandy'], 'bikini')
    check("quick_look resolves outfit by label/id and default",
          ci == 1 and co['id'] == '181b1544'
          and quick_look.find_outfit(looks['mandy'])[0] == 1
          and quick_look.find_outfit(looks['mandy'], '181b1544')[0] == 1)
    check("quick_look uses base look + outfit-only custom preset",
          'charlooks.apply' in (ROOT / 'tools/quick_look.py').read_text()
          and "'parts': ['face', 'hair', 'body']" in (ROOT / 'tools/quick_look.py').read_text()
          and "'parts': ['outfit']" in (ROOT / 'tools/quick_look.py').read_text())
    old_look = dict(workbench.look_state)
    workbench.look_state.update({'character': 'mandy', 'outfit': 1})
    ctx = workbench.context()
    check("workbench context switches character/model/parts for quick look",
          ctx['character'] == 'mandy' and ctx['name'] == 'Mandy' and ctx['who'] == 'lucia'
          and ctx['model'] == 'cs_mandy' and ctx['parts'].endswith('ped-parts-cs_mandy.json')
          and ctx['anim'] is True)
    ql_payload = workbench.quick_look_payload()
    check("workbench quick-look payload carries active outfit and characters",
          ql_payload['character'] == 'mandy' and ql_payload['outfit'] == 1
          and 'bikini' in ql_payload['label'].lower() and len(ql_payload['outfits']) == 9
          and [(c['id'], c['count'], c['default_outfit']) for c in ql_payload['characters']]
          == [('lucia', 272, 0), ('mandy', 9, 1), ('jason', 232, 0), ('shirley', 10, 0)]
          and all(len(c.get('outfits') or []) == c['count'] for c in ql_payload['characters'])
          and [(c['anim_count'], c['anim_version'] == workbench.ANIM_VERSION_BY_CHAR[c['id']])
               for c in ql_payload['characters']] == [(110, True), (110, True), (176, True), (110, True)]
          and workbench.ANIM_VERSION_BY_CHAR['lucia'] == workbench.ANIM_VERSION_BY_CHAR['mandy']
          and workbench.ANIM_VERSION_BY_CHAR['lucia'] == workbench.ANIM_VERSION_BY_CHAR['shirley']
          and workbench.ANIM_VERSION_BY_CHAR['lucia'] != workbench.ANIM_VERSION_BY_CHAR['jason'])
    workbench.look_state.update(old_look)
    check("workbench quick-look endpoint, render flag and accordion UI present",
          '/api/quick-look' in wb_src and "'quick_look'" in wb_src and "context()['parts']" in wb_src
          and "body.get('render', True)" in wb_src
          and all(k in wb_html for k in ['id="quick-look"', 'id="ql-acc"', 'id="ql-current"',
                                         'chooseQuickLook', 'pumpQuickLook', 'updateQuickLookUI',
                                         'ql-sec', 'ql-row', 'ql-filter', 'scheduleStateRefresh',
                                         'id="stage-name"', 'id="stage-sub"'])
          and 'ql-slider' not in wb_html and 'applyQuickLook' not in wb_html)
    check("quick-look accordion is clickable with filter and fast optimistic queue",
          'role="option"' in wb_html and 'No outfits match that filter' in wb_html
          and 'qlMemory[character] = outfit' in wb_html and 'qlQueued = { character, outfit, seq: qlSeq }' in wb_html
          and 'async function chooseQuickLook' not in wb_html)
    check("workbench naming says Default / saved outfit, not worn look",
          '>Default</option>' in wb_html and 'Saved outfit' in wb_html
          and 'ORIGINAL STORY DEFAULT' not in wb_html and 'WORN LOOK' not in wb_html
          and 'worn look' not in wb_html.lower())
    sv_render = (ROOT / 'apps/rage-view/src/render.rs').read_text()
    check("rage-view rasterizer samples OBJ bottom-left V from top-down rows",
          'let v = 1.0 - (v - v.floor());' in sv_render
          and 'sample_reads_obj_bottom_left_uvs_from_top_down_rows' in sv_render)
    check("animated skin textures receive the same complexion tone as the static look",
          'tone_anim_skin_textures' in sv_src and "ANIM_REV = 4" in wb_src
          and 'tone_anim_skin_textures(a.anim_glb, skin_factor)' in sv_src)
    check("animation GLB compaction strips unused morph/buffer data",
          'compact_glb(a.anim_glb)' in sv_src
          and "prim.pop('targets', None)" in sv_src
          and 'bufferViews' in sv_src and 'used_acc' in sv_src)
    check("animation works for every character with male clips for Jason",
          all(x['clip'].startswith('mega_female_character@lucia@') for x in workbench.ANIM_CLIPS)
          and all(x['clip'].startswith('mega_male_character@jason@') for x in workbench.ANIM_CLIPS_JASON)
          and workbench.ANIM_CLIPS_BY_CHAR['mandy'] is workbench.ANIM_CLIPS
          and workbench.ANIM_CLIPS_BY_CHAR['shirley'] is workbench.ANIM_CLIPS
          and workbench.ANIM_CLIPS_BY_CHAR['jason'] is workbench.ANIM_CLIPS_JASON
          and workbench.resolve_anim_clip('jason', 'Dance') == 'mega_male_character@jason@special@dance@solo/idle'
          and workbench.resolve_anim_clip('lucia', '') == workbench.ANIM_CLIPS[0]['clip']
          and '--anim-clip' in (ROOT / 'tools/save_view.py').read_text()
          and (ROOT / 'tools/anim_clips_jason.json').is_file())
    check("per-clip animation cache keyed by character/preview/clip; no five-clip export",
          'def anim_paths(character, clip, key)' in wb_src
          and "'clip': clip_spec" in wb_src
          and "'--anim-clip', clip_spec" in wb_src
          and "X-Animation-Cache" in wb_src
          and 'private, max-age=31536000, immutable' in wb_src
          and '/api/animations' in wb_src
          and '--anim-clip' in sv_src)
    check("animation search combobox is wired with debouncing, cache and keyboard control",
          all(k in wb_html for k in ['id="anim-combo"', 'id="anim-clip"', 'id="anim-list"',
                                     'role="combobox"', 'scheduleAnimSearch', 'animSearchCache',
                                     'renderAnimMenu', 'chooseAnimIndex', 'openAnimMenu',
                                     'ArrowDown', 'Escape', '110)', 'id="anim-time"', 'id="anim-rest"'])
          and 'select id="anim-clip"' not in wb_html
          and 'requestAnimCatalog' in wb_html and 'animCatalogCache' in wb_html
          and 'animByteCache' in (ROOT / 'tools/viewer.js').read_text()
          and "cache: 'force-cache'" in (ROOT / 'tools/viewer.js').read_text()
          and 'window.__animMetrics' in wb_html)
    check("animation state machine exposes rest/loading/playing/paused and cancels stale loads",
          all(k in wb_html for k in ["animIntent = 'rest'", "animLoadedLabel", "cancelAnimLoad",
                                     "dataset.state", "Loading ${selectedLabel}…", "… Loading",
                                     "rest pose", 'st.playing ? "❚❚ Pause" : "▶ Play"'.replace('"', "'")])
          and 'animWanted || animSelectTimer' in wb_html)
    check("save_view hair fallback maps ped-parts hair drawables and prefers barber map",
          "if part.get('slot') == 'hair':" in sv_src
          and "hair_style_by_kit[it['id']] = it['drawable']" in sv_src)
    check("workbench supports cs_mandy, Jason and Shirley parts files",
          (ROOT / 'handoff/tint/ped-parts-cs_mandy.json').is_file()
          and (ROOT / 'handoff/tint/ped-parts-player_story000_01.json').is_file()
          and (ROOT / 'handoff/tint/ped-parts-cs_shirley_baker.json').is_file())

    # hair quality pass + persistent loading indicator / first-visit hint
    sv_src = (ROOT / 'tools/save_view.py').read_text()
    rt_src = (ROOT / 'tools/rtviewer.js').read_text()
    vw_src = (ROOT / 'tools/viewer.js').read_text()
    check("save_view hair strands: denser fine tapered ribbons, brows/lashes, no hair-under",
          all(k in sv_src for k in ["'--hair-no-guides'", "'--hair-ribbons', '0.6'", "'--hair-density', '0.5'",
                                    "'--hair-max', '12000'", "'--hair-points', '8'",
                                    "'--hair-slots', 'hair,brows,lashes,beard'", "'--no-hair-under'",
                                    "_fine_v3.obj"]))
    check("save_view skips hair placeholder triangles and tapers ribbon tips",
          "('hair', 'brows', 'lashes', 'beard', 'body hair')" in sv_src
          and "SixNG writes these grooms as strand hair" in sv_src
          and 'shrink around its' in sv_src.lower())
    check("RT hair uses Kajiya-Kay tangent diffuse + two anisotropic highlights",
          'float sinTL' in rt_src and 'float spec1' in rt_src and 'float lightVis' in rt_src
          and 'Kajiya-Kay' in rt_src and 'lightVis' in rt_src)
    check("raster hair gets a physical sheen material",
          'function hairMaterial' in vw_src and 'MeshPhysicalMaterial' in vw_src
          and 'sheenRoughness' in vw_src and 'prepareMaterials' in vw_src)
    check("workbench persistent loading indicator + first-two-visit hint",
          all(k in wb_html for k in ['id="work-indicator"', 'id="work-indicator-text"', 'id="stage-hint"',
                                     'updateWorkIndicator', 'initStageHint', 'rage-workbench-visits',
                                     'Loading · model & materials', 'Processing · rendering outfit',
                                     'Applying outfit…', 'Ray tracing ·', 'stage-corner'])
          and 'visits >= 2' in wb_html and 'visits + 1' in wb_html)
    check("loading indicator is wired to stage/poll/queue/animation state",
          'updateWorkIndicator();' in wb_html and 'renderBusy = busy' in wb_html
          and 'renderBusy = true' in wb_html and 'updateWorkIndicator()' in wb_html)

    # quick look purges stale clothes/accessories kept in the look records
    ql_src = (ROOT / 'tools/quick_look.py').read_text()
    check("quick_look cleans non-body/face/hair kits from look records",
          'def clean_look_records' in ql_src and 'CL.records(t, who)' in ql_src
          and 'group_of(who, k) is not None or k in keep_extra' in ql_src
          and 'CL._text(new)' in ql_src
          and 'out, cleaned = clean_look_records(out, who, base)' in ql_src
          and "'cleaned': cleaned" in ql_src)
    check("quick_look cleanup keeps the base preset's own body/skin extras",
          'keep_extra = {k for g in CL.GROUPS for k, _ in p.get(g) or []}' in ql_src
          and 'if CL.group_of(who, k) is not None or k in keep_extra:' in ql_src)

    wb_src = (ROOT / 'tools/workbench.py').read_text()
    check("animation build re-checks context/preview key after wait/build",
          'def current_key(clip_spec):' in wb_src
          and "render_state.get('preview_ts') == key['preview_ts']" in wb_src
          and 'while render_state.get(\'busy\') and time.time() - t0 < 45' in wb_src)
    check("viewer hair material keeps its name so animation can clone static hair",
          'pm.name = m.name' in vw_src and 'hair: !!animHair' in vw_src
          and 'staticVisible: model ? !!model.visible : null' in vw_src
          and 'same_character_hair_attached' in (ROOT / 'tools/workbench_anim_test.py').read_text())

    if FAILED:
        print(f"FAIL: {len(FAILED)} check(s)")
        sys.exit(1)
    print("PASS")

if __name__ == '__main__':
    main()
