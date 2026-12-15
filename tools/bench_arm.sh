#!/bin/bash
# One benchmark arm: launch the title on the mounted overlay, drive the route, press F to step out of
# the car, and keep the benchmark's own screenshot with a label.
#
#   tools/bench_arm.sh <label>
#
# The overlay at /tmp/gtav-merged must already be bound over /mnt/nvme/gta6-source (see the recipe in
# investigation.md) and the stream under test written into /tmp/gtav-upper/packs.rpf.
set -u
label=${1:?usage: bench_arm.sh <label>}
root=/home/lynxnathan/code/VIctory-xmem
keyfile=/tmp/vkeys.txt
log=/tmp/victory-arm-$label.log
: > "$keyfile"
start=$(date +%s)

as_user() {
  runuser -u lynxnathan -- env HOME=/home/lynxnathan DISPLAY=:0 \
    XAUTHORITY=/run/user/1000/.mutter-Xwaylandauth.FEIG03 XDG_RUNTIME_DIR=/run/user/1000 \
    WAYLAND_DISPLAY=wayland-0 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus bash -lc "$1"
}

before=$(ls -dt "$root"/local/benchmark/* 2>/dev/null | head -1)
as_user "cd $root && (setsid nohup env RUN_STALE=1 ./run.sh play VICTORY_BENCH=rt VICTORY_BENCH_MINUTES=1 \
  VICTORY_BENCH_ROUTE=downtown BENCH_NO_RESTART=1 VICTORY_KEYS_FILE=$keyfile > $log 2>&1 &)"

for _ in $(seq 1 40); do
  grep -aq "bench route: downtown: start" "$log" && break
  sleep 2
done
if ! grep -aq "bench route: downtown: start" "$log"; then
  echo "$label: route never started" >&2
  exit 1
fi

printf 'f' > "$keyfile"; sleep 1; : > "$keyfile"; sleep 1
printf 'f' > "$keyfile"; sleep 1; : > "$keyfile"

for _ in $(seq 1 60); do
  dir=$(ls -dt "$root"/local/benchmark/* 2>/dev/null | head -1)
  if [ -n "$dir" ] && [ "$dir" != "$before" ] && [ -f "$dir/screenshot.png" ]; then
    out=/tmp/arm-$label-$(date +%H%M%S).png
    cp "$dir/screenshot.png" "$out"
    echo "$label: $(date +%s | awk -v s="$start" '{print $1-s"s"}') -> $out"
    exit 0
  fi
  sleep 2
done
echo "$label: no screenshot" >&2
exit 1
