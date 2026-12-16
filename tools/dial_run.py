#!/usr/bin/env python3
"""One command: apply a save dial, run the game to the bench route, press F to go on foot, and read the
outfit dump to say whether the worn item is the one dialled.

    python3 tools/dial_run.py --item <hex|name> [--state auto|<word>|<hex>] [--from <hex|name>]
        [--who lucia|jason] [--timeout 120] [--keep]

Steps: save_dial.py (newest SARC0015 edit), overlay mount + bind on /mnt/nvme/gta6-source (guard: the
game exe), run.sh play VICTORY_BENCH=rt VICTORY_BENCH_MINUTES=1 VICTORY_BENCH_ROUTE=downtown
BENCH_NO_RESTART=1 with VICTORY_OUTFIT_DUMP, wait for "bench route: downtown: start", write 'f' into
the keys file, wait until the dump has a line with count >= 30, parse the MetaPed definitions (item id
at mem[0xd0]) and report PASS (item id present) or FAIL (not present; names the fallback 0x78eb0121 if
found). Then stops the game scope and unmounts unless --keep.
"""
import argparse, glob, os, re, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VICTORY = os.path.expanduser('~/code/VIctory-xmem')
OVERLAY = '/tmp/gtav-merged'
UPPER, WORK, LOWER = '/tmp/gtav-upper', '/tmp/gtav-work', '/mnt/nvme/gta6-source'
VKEYS = '/tmp/vkeys.txt'
FALLBACK = '78eb0121'

def sh(cmd, **kw):
    return subprocess.run(cmd, shell=isinstance(cmd, str), capture_output=True, text=True, **kw)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--item', default=None)
    ap.add_argument('--state', default=None)
    ap.add_argument('--from', dest='src', default=None)
    ap.add_argument('--who', default='lucia', choices=('lucia', 'jason'))
    ap.add_argument('--timeout', type=int, default=120)
    ap.add_argument('--add-kit', dest='add', default=None)
    ap.add_argument('--keep', action='store_true')
    a = ap.parse_args()

    dial = [sys.executable, os.path.join(ROOT, 'tools', 'save_dial.py'), '--who', a.who]
    if a.item: dial += ['--item', a.item]
    if a.state: dial += ['--state', a.state]
    if a.src: dial += ['--from', a.src]
    if a.add: dial += ['--add-kit', a.add]
    r = subprocess.run(dial, capture_output=True, text=True)
    print(r.stdout.strip())
    if r.returncode != 0:
        sys.exit('save_dial failed:\n' + (r.stderr or '')[-500:])
    if a.item:
        m = re.search(r'-> item 0x([0-9a-f]+) state 0x([0-9a-f]+)', r.stdout)
        want = m.group(1)
    else:
        want = a.add.lower().removeprefix('0x')

    # overlay
    for u in (f'umount -l {LOWER}', f'umount -l {OVERLAY}'):
        sh(u)
    for d in (OVERLAY, UPPER, WORK):
        os.makedirs(d, exist_ok=True)
    sh(f'mount -t overlay overlay -o lowerdir={LOWER},upperdir={UPPER},workdir={WORK} {OVERLAY}')
    sh(f'mount --bind {OVERLAY} {LOWER}')
    if not os.path.isfile(os.path.join(LOWER, 'game_scarlett_master.exe')):
        sys.exit('overlay bind failed: game_scarlett_master.exe not visible')

    dump = '/tmp/outfit-dialrun.jsonl'
    log = '/tmp/victory-dialrun.log'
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
    t0 = time.time()
    started = False
    while time.time() - t0 < a.timeout:
        if os.path.exists(log) and 'bench route: downtown: start' in open(log, errors='ignore').read():
            started = True
            break
        time.sleep(2)
    if started:
        with open(VKEYS, 'w') as f: f.write('f')
        time.sleep(1)
        open(VKEYS, 'w').close()
        time.sleep(1)
        with open(VKEYS, 'w') as f: f.write('f')
        time.sleep(1)
        open(VKEYS, 'w').close()
    # wait for dump with player state
    last = ''
    prev = None
    stable = 0
    while time.time() - t0 < a.timeout + 60:
        if os.path.exists(dump):
            lines = open(dump, errors='ignore').read().splitlines()
            if lines and lines[-1].startswith('count='):
                n = int(lines[-1].split()[0].split('=')[1])
                last = lines[-1]
                if last == prev:
                    stable += 2
                else:
                    prev = last; stable = 0
                # the game writes several states while loading and after the look applies: wait until the
                # line has been the same for 6 s and has the full component count
                if (stable >= 6 and n >= 28) or time.time() - t0 > a.timeout:
                    break
        time.sleep(2)
    verdict = 'FAIL (no dump)'
    if last:
        ids = []
        for mm in re.finditer(r'(\d+):cat=([0-9a-f]+),d0=([0-9a-f]+),def=[0-9a-f]+,mem=([0-9a-f]+)', last):
            mem = bytes.fromhex(mm.group(4))
            ids.append('%08x' % int.from_bytes(mem[0xd0:0xd4], 'little'))
        if want in ids:
            verdict = f'PASS: item 0x{want} in dump ({last.split()[0]})'
        elif FALLBACK in ids:
            verdict = f'FAIL: item 0x{want} not in dump; fallback {FALLBACK} present ({last.split()[0]})'
        else:
            verdict = f'FAIL: item 0x{want} not in dump ({last.split()[0]})'
    print(verdict)
    if not a.keep:
        subprocess.run(['runuser', '-u', 'lynxnathan', '--', 'env', 'HOME=/home/lynxnathan',
                        'XDG_RUNTIME_DIR=/run/user/1000',
                        'DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus',
                        'timeout', '15', 'systemctl', '--user', 'stop', 'um-play-*.scope'])
        sh(['pkill', '-TERM', '-f', r'victory\.exe run'])
        sh(f'umount -l {LOWER}')
        sh(f'umount -l {OVERLAY}')
    sys.exit(0 if verdict.startswith('PASS') else 1)

if __name__ == '__main__':
    main()
