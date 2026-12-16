#!/usr/bin/env python3
"""Run the game once to the bench route, go on foot (F), print the outfit dump's items, and clean up.

    python3 tools/run_dump.py [--timeout 120] [--keep] [--expect <item hex>]

Used after an arbitrary save edit made by hand or another script: it does not edit the save.
Exit 0 when --expect is given and present in the dump, or no --expect and a dump was read.
"""
import argparse, os, re, subprocess, sys, time

VICTORY = os.path.expanduser('~/code/VIctory-xmem')
OVERLAY = '/tmp/gtav-merged'
UPPER, WORK, LOWER = '/tmp/gtav-upper', '/tmp/gtav-work', '/mnt/nvme/gta6-source'
VKEYS = '/tmp/vkeys.txt'

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--timeout', type=int, default=120)
    ap.add_argument('--keep', action='store_true')
    ap.add_argument('--expect', action='append', default=[])
    a = ap.parse_args()
    for u in (f'umount -l {LOWER}', f'umount -l {OVERLAY}'):
        subprocess.run(u, shell=True, capture_output=True)
    for d in (OVERLAY, UPPER, WORK):
        os.makedirs(d, exist_ok=True)
    subprocess.run(f'mount -t overlay overlay -o lowerdir={LOWER},upperdir={UPPER},workdir={WORK} {OVERLAY}', shell=True, capture_output=True)
    subprocess.run(f'mount --bind {OVERLAY} {LOWER}', shell=True, capture_output=True)
    if not os.path.isfile(os.path.join(LOWER, 'game_scarlett_master.exe')):
        sys.exit('overlay bind failed')
    dump, log = '/tmp/outfit-rundump.jsonl', '/tmp/victory-rundump.log'
    for f in (dump, log):
        if os.path.exists(f): os.remove(f)
    open(VKEYS, 'w').close()
    envv = ['HOME=/home/lynxnathan', 'DISPLAY=:0', 'XAUTHORITY=/run/user/1000/.mutter-Xwaylandauth.FEIG03',
            'XDG_RUNTIME_DIR=/run/user/1000', 'WAYLAND_DISPLAY=wayland-0',
            'DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus']
    inner = (f'cd {VICTORY} && (setsid nohup env RUN_STALE=1 ./run.sh play VICTORY_BENCH=rt '
             f'VICTORY_BENCH_MINUTES=1 VICTORY_BENCH_ROUTE=downtown BENCH_NO_RESTART=1 '
             f'VICTORY_KEYS_FILE={VKEYS} VICTORY_OUTFIT_DUMP={dump} > {log} 2>&1 &)')
    subprocess.run(['runuser', '-u', 'lynxnathan', '--', 'env'] + envv + ['bash', '-lc', inner])
    t0 = time.time(); started = False
    while time.time() - t0 < a.timeout:
        if os.path.exists(log) and 'bench route: downtown: start' in open(log, errors='ignore').read():
            started = True; break
        time.sleep(2)
    if started:
        for _ in range(2):
            open(VKEYS, 'w').write('f'); time.sleep(1); open(VKEYS, 'w').close(); time.sleep(1)
    last = ''; prev = None; stable = 0
    while time.time() - t0 < a.timeout + 60:
        if os.path.exists(dump):
            lines = open(dump, errors='ignore').read().splitlines()
            if lines and lines[-1].startswith('count='):
                n = int(lines[-1].split()[0].split('=')[1]); last = lines[-1]
                if last == prev: stable += 2
                else: prev = last; stable = 0
                if (stable >= 6 and n >= 28) or time.time() - t0 > a.timeout: break
        time.sleep(2)
    ids = []
    if last:
        for m in re.finditer(r'(\d+):cat=([0-9a-f]+),d0=([0-9a-f]+),def=[0-9a-f]+,mem=([0-9a-f]+)', last):
            mem = bytes.fromhex(m.group(4)); ids.append('%08x' % int.from_bytes(mem[0xd0:0xd4], 'little'))
        print(last.split()[0], ' '.join(ids))
    else:
        print('no dump')
    if a.expect:
        wants = [w.lower().removeprefix('0x') for w in a.expect]
        missing = [w for w in wants if w not in ids]
        print(('PASS' if not missing else 'FAIL') + ': expect ' + ' '.join(wants)
              + ('' if not missing else ' missing ' + ' '.join(missing)))
        if missing: sys.exit(1)
    if not a.keep:
        subprocess.run(['runuser', '-u', 'lynxnathan', '--', 'env', 'HOME=/home/lynxnathan',
                        'XDG_RUNTIME_DIR=/run/user/1000',
                        'DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus',
                        'timeout', '15', 'systemctl', '--user', 'stop', 'um-play-*.scope'])
        subprocess.run(['pkill', '-TERM', '-f', r'victory\.exe run'])
        subprocess.run(f'umount -l {LOWER}', shell=True, capture_output=True)
        subprocess.run(f'umount -l {OVERLAY}', shell=True, capture_output=True)

if __name__ == '__main__':
    main()
