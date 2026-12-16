#!/usr/bin/env python3
"""Measure the native viewer's presented frame rate against its selected cap.

    python3 tools/window_pacing_check.py [--caps 30,120] [--seconds 2.5]

Runs apps/rage-view --window under Xvfb with RAGE_WINDOW_LOG set, then computes the presented
fps from the present timestamps the window itself logs (timestamp_ms, rendered_ms, render_ms,
presented_fps, cap). Gate: frames in any one-second window and the maximum instantaneous rate
never exceed the cap, while render_ms is reported separately from the presented rate.
"""
import argparse, csv, os, signal, subprocess, sys, tempfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(ROOT, 'apps/rage-view/target/release/rage-view')
OBJ = os.path.join(ROOT, 'handoff/meshes/levels-char3-person-389v.obj')


def run_once(cap, seconds, display=':97'):
    fd, log = tempfile.mkstemp(prefix=f'pace-{cap}-', suffix='.log')
    os.close(fd)
    os.unlink(log)
    xvfb = subprocess.Popen(['Xvfb', display, '-screen', '0', '1280x720x24'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(0.6)
    env = dict(os.environ, DISPLAY=display, RAGE_WINDOW_LOG=log)
    app = subprocess.Popen([EXE, OBJ, '--window', '--renderer', 'raster', '--fps-cap', str(cap)],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=env)
    try:
        time.sleep(seconds)
    finally:
        app.terminate()
        try: app.wait(timeout=2)
        except subprocess.TimeoutExpired: app.kill()
        xvfb.terminate()
        try: xvfb.wait(timeout=2)
        except subprocess.TimeoutExpired: xvfb.kill()
    rows = []
    if os.path.exists(log):
        for line in open(log):
            parts = line.strip().split(',')
            if len(parts) == 5:
                rows.append([float(x) for x in parts])
        os.unlink(log)
    return rows, cap


def summarise(rows, cap):
    if len(rows) < 2:
        return {'cap': cap, 'frames': len(rows), 'seconds': 0.0, 'mean_fps': 0.0,
                'max_instant_fps': 0.0, 'max_1s': 0, 'render_ms_mean': 0.0,
                'render_ms_max': 0.0, 'pass': False}
    ts = [r[0] for r in rows]
    deltas = [b - a for a, b in zip(ts, ts[1:]) if b > a]
    instant = [1000.0 / d for d in deltas]
    span = (ts[-1] - ts[0]) / 1000.0
    max_1s = max(sum(1 for t in ts if s <= t < s + 1000.0) for s in ts)
    render = [r[2] for r in rows]
    row = {
        'cap': cap, 'frames': len(rows), 'seconds': round(span, 3),
        'mean_fps': round(len(deltas) / span, 2),
        'max_instant_fps': round(max(instant), 2),
        'max_1s': max_1s,
        'render_ms_mean': round(sum(render) / len(render), 2),
        'render_ms_max': round(max(render), 2),
    }
    row['pass'] = row['max_instant_fps'] <= cap + 0.01 and max_1s <= cap
    return row


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--caps', default='30,120')
    ap.add_argument('--seconds', type=float, default=2.5)
    ap.add_argument('--out', default='')
    a = ap.parse_args()
    out = []
    for text in a.caps.split(','):
        cap = int(text)
        rows, cap = run_once(cap, a.seconds)
        out.append(summarise(rows, cap))
    for row in out:
        print('cap {cap:3d}  frames {frames:4d}  {seconds:5.2f}s  mean {mean_fps:6.2f} fps  max instant {max_instant_fps:6.2f}  max/1s {max_1s:3d}  render {render_ms_mean:5.1f} ms (max {render_ms_max:5.1f})  {verdict}'.format(
            verdict='PASS' if row['pass'] else 'FAIL', **row))
    if a.out:
        os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
        with open(a.out, 'w', newline='') as f:
            w = csv.DictWriter(f, fieldnames=list(out[0].keys()), delimiter='\t')
            w.writeheader(); w.writerows(out)
    return 0 if all(r['pass'] for r in out) else 1


if __name__ == '__main__':
    raise SystemExit(main())
