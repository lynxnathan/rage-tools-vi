#!/usr/bin/env python3
"""Build the workbench animation catalogues from SixNG's `clips` listing.

    python3 tools/build_anim_clips.py [--game DIR] [--work DIR] [--sixng PATH] [--check]

Every clip dictionary of the playable character animations
(`mega_female_character@lucia@*` for Lucia/Mandy/Shirley, `mega_male_character@jason@*` for
Jason) is listed once with SixNG (`sixng clips <dict>`, cached in <work>/index).  The curated
primary clips keep their hand-given labels (`Idle`, `Walk`, `Run`, `Sprint`, `Ready idle`,
`Dance`, `Stamina low`, `Ready walk`) and come first; every remaining clip is listed as
`<Group> · <clip>` so the workbench search can reach the non-loop transitions and dance/cheer
variants too.  Zero-duration `*_ref` placeholders and duplicate names inside one dictionary are
dropped.  Output: tools/anim_clips.json (female) and tools/anim_clips_jason.json (male).
SixNG is credited in CREDITS.md.
"""
import argparse, json, os, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SIXNG = os.path.join(ROOT, 'cache/sixng-bin/SixNG-v0.49.0-linux-x64/sixng')
GAME = '/mnt/nvme/gta6-source'
WORK = os.path.join(ROOT, 'cache/sixng-work')
OUT = {
    'female': ('mega_female_character@lucia@', os.path.join(ROOT, 'tools/anim_clips.json')),
    'male': ('mega_male_character@jason@', os.path.join(ROOT, 'tools/anim_clips_jason.json')),
}
# suffix after mega_<sex>_character@<char>@ -> (group, primary clip name or None, primary label)
GROUPS = {
    'normal@standing@idle': ('Idle', 'idle', 'Idle'),
    'normal@standing@pa@walk@neutral': ('Walk', 'move', 'Walk'),
    'normal@standing@pa@run@neutral': ('Run', 'move', 'Run'),
    'normal@standing@pa@sprint@neutral': ('Sprint', 'move', 'Sprint'),
    'ready@standing@idle': ('Ready idle', 'idle', 'Ready idle'),
    'special@dance@solo': ('Dance', 'idle', 'Dance'),
    'ready@standing@pa@walk': ('Ready walk', 'move', 'Ready walk'),
    'normal@standing@pa@walk@stop@neutral': ('Walk stop', None, 'Walk stop'),
    'stamina@low': ('Stamina low', 'idle', 'Stamina low'),
}

def pretty(name):
    return name.replace('_', ' ').strip()

def build(sex, prefix, game, work, sixng):
    idx = json.load(open(os.path.join(work, 'index/anim.clipdicts.json')))
    names = [x['name'] for x in idx if x['name'].startswith(prefix)]
    order = [s for s in GROUPS if (prefix + s) in names]
    order += sorted(n[len(prefix):] for n in names if n[len(prefix):] not in GROUPS)
    primaries, extras = [], []
    for suffix in order:
        dict_name = prefix + suffix
        group, primary, label = GROUPS.get(suffix, (pretty(suffix).split('@')[-1].replace('@', ' '), None, None))
        if suffix not in GROUPS:
            group = suffix.split('@')[0] if '@' in suffix else pretty(suffix)
        r = subprocess.run([sixng, 'clips', dict_name, '--game', game, '--work', work, '--quiet'],
                           capture_output=True, text=True)
        if r.returncode != 0:
            sys.exit(f'sixng clips {dict_name} failed: ' + (r.stderr or r.stdout)[-300:])
        clips = json.loads(r.stdout).get('clips', [])
        seen = {}
        for c in clips:
            nm = c.get('name') or ''
            dur = float(c.get('duration') or 0)
            if not nm or dur <= 0 or nm.endswith('_ref'):
                continue
            seen.setdefault(nm, dur)
        if primary and primary in seen:
            primaries.append({'label': label, 'clip': f'{dict_name}/{primary}',
                              'group': group, 'duration': round(seen[primary], 3)})
        for nm in sorted(seen):
            if primary and nm == primary:
                continue
            extras.append({'label': f'{group} · {pretty(nm)}', 'clip': f'{dict_name}/{nm}',
                           'group': group, 'duration': round(seen[nm], 3)})
    entries = primaries + extras
    labels = [x['label'] for x in entries]
    if len(set(labels)) != len(labels):
        dup = sorted({x for x in labels if labels.count(x) > 1})
        sys.exit(f'duplicate labels in {sex}: {dup[:10]}')
    return entries

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--game', default=GAME)
    ap.add_argument('--work', default=WORK)
    ap.add_argument('--sixng', default=SIXNG)
    ap.add_argument('--check', action='store_true')
    a = ap.parse_args()
    ok = True
    for sex, (prefix, out) in OUT.items():
        entries = build(sex, prefix, a.game, a.work, a.sixng)
        text = json.dumps(entries, separators=(',', ':')) + '\n'
        current = open(out).read() if os.path.exists(out) else ''
        if a.check:
            if current != text:
                print(f'{out}: differs from what SixNG clips gives ({len(entries)} clips)')
                ok = False
            else:
                print(f'{out}: ok ({len(entries)} clips)')
        else:
            os.makedirs(os.path.dirname(out), exist_ok=True)
            open(out, 'w').write(text)
            print(f'wrote {out}: {len(entries)} clips '
                  f'({sum(1 for x in entries if " · " not in x["label"])} primary)')
    if a.check and not ok:
        raise SystemExit(1)

if __name__ == '__main__':
    main()
