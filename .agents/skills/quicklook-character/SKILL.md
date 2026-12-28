---
name: quicklook-character
description: Add any in-game character to the Rage Tools VI workbench Quick Look accordion — find the ped model, read its canonical outfits with SixNG ped-look, wire its base look, ped-parts map, female/male animation clips and complexion tone, update tests and docs, and verify with a dry apply plus a headless render. Use when asked to add a character preset (Celine, Mandy, Shirley, Jason, Lucia, or any NPC/ped) to Quick Look.
---

# Add a character to Quick Look

Work from the repository root (`/home/lynxnathan/code/rage-tools-vi`). The worked example is
Celine (`cs_hotel_widow`, commit `f56c4e0`); use it as the reference diff:
`git show f56c4e0 --stat`.

## Inputs

```sh
SIX=~/code/rage-tools-vi/cache/sixng-bin/SixNG-v0.49.0-linux-x64/sixng
GAME=/mnt/nvme/gta6-source
WORK=cache/sixng-work
```

The SixNG index (`$WORK/index`) and the executable (`$GAME/game_scarlett_master.exe`) must exist.
`sixng ped-look` needs the `texture-users` index; it was built once by earlier sessions.

## 1. Find the model name

The display names are already extracted in `cache/sixng-work/index/ped_model_names.json`:

```sh
python3 - <<'EOF'
import json
d = json.load(open('cache/sixng-work/index/ped_model_names.json'))
for h, label in d['display'].items():
    if 'celine' in label.lower():          # the name the user gave you
        print(hex(int(h)), h, label, '->', d['names'].get(h, d['names'].get(int(h))))
EOF
```

Keys are decimal joaat hashes. `d['names'][str(hash)]` is the ped model name (`cs_hotel_widow` for
Celine, hash `0xb45f22c0`). If the display map has no entry, search `names` for a regex
(`grep -i`), or derive the model name from a normal RPF/name lookup and confirm with
`joaat(name) == hash`. Do **not** run `sixng ped-look '^'` to list everything — it sweeps every
ped and takes minutes; run it in the background with a log if a full sweep is really needed.

## 2. Read the canonical outfits

```sh
$SIX ped-look <model> --game $GAME --work $WORK --quiet > cache/pedlook-<slug>.json
python3 - <<'EOF'
import json
d = json.load(open('cache/pedlook-<slug>.json'))['look']
print(d['model'], d.get('fit'), len(d['outfits']))
for i, o in enumerate(d['outfits']):
    print(i, o['id'], '|', o['label'], '| parts', len(o.get('parts', [])))
EOF
```

Note the outfit count, the default (index 0 unless the character has a canonical default like
Mandy's bikini at index 1), the default outfit id and label, and `fit` (`fr1` female / `mr1` male).

## 3. Find the base look preset

Quick Look applies a base look (face/hair/body kits) first, then an outfit-only preset. Base looks
come from save-garage, which lives **outside the repo** in `cache/save-tools/save-garage/engine/`
(never commit it):

```sh
python3 - <<'EOF'
import sys
sys.path[:0] = ['cache/save-tools/save-garage/engine', 'cache/save-tools/GTA-6-Save-decrypt']
import charlooks as CL, save_view
for (who, pid), p in CL.PRESETS.items():
    if p.get('model') == '<model>':
        face = [k for k, _ in p.get('face') or []]
        print(who, pid, p.get('name'), p.get('src'),
              'face', len(face), 'hair', len(p.get('hair') or []),
              'body', len(p.get('body') or []), 'outfit', len(p.get('outfit') or []),
              'complexion', [k for k in face if k in save_view.COMPLEXION_TONES])
EOF
```

If a preset exists (`hotel_widow`, `shirley_baker`, `mandy`, `own` for `player_story000_00`/`_01`),
use its id as `base` and its `who` (`lucia` or `jason`) as the character's `who`. If none exists,
the character needs a save-garage preset derived from `ped-look` outfit 0's face/hair/body parts
(a separate change in `cache/save-tools`; stop and report that dependency rather than inventing
kits).

## 4. Generate the ped-parts map

```sh
$SIX ped-parts <model> --game $GAME --work $WORK --out cache/pedparts-tmp --quiet
cp cache/pedparts-tmp/<model>/parts.json handoff/tint/ped-parts-<model>.json
```

This is the texture/item catalogue the workbench uses for swatches and kit-to-drawable lookup.
The output file is ~20–40 KB; commit it.

## 5. Wire the character in

1. `tools/build_look_outfits.py` — add a `CHARACTERS` row and extend the docstring:

   ```python
   ('<id>', '<Display>', '<model>', '<who>', '<base preset>', 'handoff/tint/ped-parts-<model>.json', <default index>),
   ```

   Then rebuild the table (runs `sixng ped-look` for **every** character, ~5–30 s):

   ```sh
   python3 tools/build_look_outfits.py
   ```

   Confirm the rebuilt `tools/look_outfits.json` lists the new character with the right count,
   default index/id, `who`, `base` and parts path.

2. `tools/workbench.py` — map the new id to its animation clip set in `ANIM_CLIPS_BY_CHAR`:

   ```python
   ANIM_CLIPS_BY_CHAR = {'lucia': ANIM_CLIPS, 'mandy': ANIM_CLIPS, 'jason': ANIM_CLIPS_JASON,
                         'shirley': ANIM_CLIPS, 'celine': ANIM_CLIPS, '<id>': ANIM_CLIPS}
   ```

   Use `ANIM_CLIPS` (110 female clips from `tools/anim_clips.json`) unless the character is male
   and should use `ANIM_CLIPS_JASON` (`mega_male_character@jason@`, 176 clips) — then `who` is
   usually `jason` too.

3. `tools/save_view.py` — story-default skin tone. Find the preset's complexion kit from step 3 and
   add the model to the `elif a.model in (...)` branch for that kit in
   `skin_factor_for_kits is None and a.story_default` (kits: `14e0819e` Mandy/Shirley →
   `COMPLEXION_TONES['14e0819e']`; `55a08b23` Jason/Bailey/Celine → `['55a08b23']`;
   `10db4714` → `['10db4714']`; `6e06857a` → `['6e06857a']`).

4. `tools/quick_look.py` — update the docstring's character list. `fit` is derived from `who`
   (`mr1` only for `jason`), nothing else changes.

## 6. Update tests and docs

- `tests/test_mod_tools.py`: the `look_outfits` check (list order, outfit counts, model tuple), a
  character check (base, who, default index/id, label substring, parts file exists), the
  `quick_look_payload()` character tuple list, the `anim_count/anim_version` list, the
  `ANIM_CLIPS_BY_CHAR is ANIM_CLIPS` check, and the parts-files check.
- `tools/workbench_look_test.py`: the accordion `sections` order/rows lists, plus a click check
  modelled on the Shirley/Celine blocks (crumb, model, open rows count, default label, anim count
  110, `quick_look` outfit/id).
- Docs: `README.md` (Quick Look paragraph), `docs/MODTOOL.md` (command list, accordion paragraph,
  base looks, model list, `who`/model list, female clips list), `docs/STATE.md` (workbench row).
- Append a dated journal entry in `investigation.md` with the model hash, outfit count, preset and
  complexion kit, files changed and the verification numbers.

## 7. Verify, commit, report

Run each check and keep the numbers:

```sh
python3 tools/quick_look.py --character <id> --list
python3 tools/quick_look.py --character <id> --dry --json   # expect ok, base preset, outfit id, worn True
python3 tests/test_mod_tools.py                              # PASS
```

Restart the workbench so it reloads `look_outfits.json` (never use a `pkill -f` pattern that
matches the shell command itself):

```sh
pkill -f '[t]ools/workbench.py'; sleep 1
setsid nohup python3 tools/workbench.py --port 8770 > cache/workbench.log 2>&1 &
sleep 4; curl -s -m 40 http://127.0.0.1:8770/api/state | python3 -c "import sys,json; d=json.load(sys.stdin); print([(c['id'],c['count'],c['default_outfit'],c['model']) for c in d['quick_look']['characters']])"
```

Headless render of the default look (takes ~30–60 s; run in the background and poll the log, then
inspect the PNG with the image reader):

```sh
setsid nohup python3 tools/save_view.py --out cache/<id>-test.png --size 1100x1100 \
  --who <who> --model <model> --parts handoff/tint/ped-parts-<model>.json --story-default \
  > cache/<id>-view.log 2>&1 &
tail -f cache/<id>-view.log     # poll a few seconds at a time
```

Copy the render to `handoff/ui/<id>-look.png` and reference it in `docs/STATE.md`. If Python
`playwright` is available, also run `python3 tools/workbench_look_test.py 8770` (it backs up and
restores the active save); in this environment it is normally absent — say so in the report.

Commit with `feat(quick-look): add <Name> (<model>)` and push `main`.
