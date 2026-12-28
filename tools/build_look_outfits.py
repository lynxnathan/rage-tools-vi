#!/usr/bin/env python3
"""Build the quick-look outfit table from SixNG `ped-look` (game outfit definitions; SixNG credited in CREDITS.md).

    python3 tools/build_look_outfits.py [--game DIR] [--work DIR] [--out tools/look_outfits.json]

Each playable character has the canonical outfits SixNG reads from its model's ped definition:
Lucia (player_story000_00, 272), Mandy (cs_mandy, 9 — index 1 is her bikini), Jason
(player_story000_01, 232), Shirley (cs_shirley_baker, 10) and Celine (cs_hotel_widow, 6 — the
Y hotel courier).  Only the outfit parts (everything outside the face/hair/body base)
are kept: the quick-look slider swaps the clothes on top of the character's base look.
"""
import argparse, json, os, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SIXNG = os.path.expanduser('~/code/rage-tools-vi/cache/sixng-bin/SixNG-v0.49.0-linux-x64/sixng')
GAME = '/mnt/nvme/gta6-source'
WORK = os.path.join(ROOT, 'cache/sixng-work')
CORE_SLOTS = {'hair', 'head', 'eyes', 'teeth', 'brows', 'lashes', 'beard', 'body upper', 'body lower'}
CHARACTERS = [
    # id, display name, model, save who, base look preset, parts file, default outfit index
    ('lucia', 'Lucia', 'player_story000_00', 'lucia', 'own', 'handoff/tint/ped-parts-player_story000_00.json', 0),
    ('mandy', 'Mandy', 'cs_mandy', 'lucia', 'mandy', 'handoff/tint/ped-parts-cs_mandy.json', 1),
    ('jason', 'Jason', 'player_story000_01', 'jason', 'own', 'handoff/tint/ped-parts-player_story000_01.json', 0),
    ('shirley', 'Shirley', 'cs_shirley_baker', 'lucia', 'shirley_baker', 'handoff/tint/ped-parts-cs_shirley_baker.json', 0),
    ('celine', 'Celine', 'cs_hotel_widow', 'lucia', 'hotel_widow', 'handoff/tint/ped-parts-cs_hotel_widow.json', 0),
]

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--game', default=GAME)
    ap.add_argument('--work', default=WORK)
    ap.add_argument('--out', default=os.path.join(ROOT, 'tools/look_outfits.json'))
    a = ap.parse_args()
    out = {}
    for cid, name, model, who, base, parts, default in CHARACTERS:
        r = subprocess.run([SIXNG, 'ped-look', model, '--game', a.game, '--work', a.work, '--quiet'],
                           capture_output=True, text=True)
        if r.returncode != 0:
            sys.exit(f'ped-look {model} failed: ' + (r.stderr or r.stdout)[-300:])
        look = json.loads(r.stdout)['look']
        outfits = []
        for idx, o in enumerate(look.get('outfits', [])):
            kits = []
            for p in o.get('parts', []):
                if p.get('slot') in CORE_SLOTS or not p.get('item'):
                    continue
                if p['item'] not in kits:
                    kits.append(p['item'])
            outfits.append({'index': idx, 'id': o.get('id', ''), 'label': o.get('label', '') or 'outfit',
                            'kits': kits})
        out[cid] = {'id': cid, 'name': name, 'model': model, 'who': who, 'base': base, 'parts': parts,
                    'default_outfit': default, 'default_outfit_id': outfits[default]['id'] if outfits else '',
                    'outfits': outfits}
        print(f'{cid}: {name} ({model}) — {len(outfits)} outfits; default {default} '
              f'{outfits[default]["label"] if outfits else "-"}', flush=True)
    os.makedirs(os.path.dirname(a.out), exist_ok=True)
    with open(a.out, 'w') as f:
        json.dump(out, f, separators=(',', ':'))
    print('wrote', a.out, f'({os.path.getsize(a.out) / 1024:.1f} KB)')

if __name__ == '__main__':
    main()
