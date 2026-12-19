#!/bin/bash
# Measures start-up, memory, idle and scrolling cost on a virtual screen with a long fake album.
# Xvfb has no GPU and the sandbox has one core: the numbers mean "CPU rendering", not "your PC".
# Needs what scripts/gui-test.sh needs and a finished build.
# Usage: [BIN=target/release/ytm-downloader] [N=300] scripts/perf.sh     (prints key: value lines)
# Times come from 20 ms polling (a root pixel check costs about 50 ms): trust the CPU numbers more.
ROOT=$(cd "$(dirname "$0")/.." && pwd)
export FAKE_TRACKS=${N:-300} PRESET=1 BOOT=0 BIN=${BIN:-$ROOT/target/debug/ytm-downloader}
echo "binary: $BIN ($(stat -c %s "$BIN") bytes), tracks: $FAKE_TRACKS, cores: $(nproc)"
"$ROOT/scripts/gui-test.sh" "$(cat <<'ACTIONS'
now(){ echo $(( ($(date +%s%N) - T0) / 1000000 )); }
cpu(){ awk '{print $14 + $15}' /proc/$A/stat; }  # utime+stime of the app, 1/100 s
mem(){ awk -v k="$1:" '$1 == k {print $2}' /proc/$A/status; }
# idle = at most 1 tick of CPU in a second (gives up after 90 s)
settle(){ local p c n=0; p=$(cpu); while sleep 1; c=$(cpu); n=$((n + 1)); [ $((c - p)) -gt 1 ] && [ $n -lt 90 ]; do p=$c; done; }
echo "window_ms: $(now)"
until [ "$(import -window root -crop 1x1+300+300 -depth 8 txt:- | grep -c '#000000')" = 0 ]; do sleep 0.02; done
echo "first_paint_ms: $(now)  (cpu until then: $(( $(cpu) * 10 )) ms)"
settle; echo "rss_empty_kb: $(mem VmRSS)"
t=$(now); c=$(cpu)
click 500 85; xdotool type --delay 5 "https://music.youtube.com/playlist?list=OLAK5uy_test"; click 1106 85
sleep 1; settle
echo "load_wall_ms: $(( $(now) - t ))  (includes about 3 s of typing, clicks and the idle check)"
echo "load_cpu_ms: $(( ($(cpu) - c) * 10 ))"
echo "rss_loaded_kb: $(mem VmRSS)  peak_kb: $(mem VmHWM)"
c=$(cpu); sleep 3; echo "idle_cpu_ms_per_s: $(( ($(cpu) - c) * 10 / 3 ))"
xdotool mousemove 236 400; c=$(cpu); t=$(now)
xdotool click --repeat 60 --delay 30 5; settle
echo "scroll_60_steps_cpu_ms: $(( ($(cpu) - c) * 10 ))  per_step: $(( ($(cpu) - c) * 10 / 60 ))"
xdotool click --repeat 60 --delay 30 4; settle
c=$(cpu); click 411 192; settle
echo "remove_row_cpu_ms: $(( ($(cpu) - c) * 10 ))  (animation included)"
echo "rss_end_kb: $(mem VmRSS)  peak_kb: $(mem VmHWM)"
shot perf  # /tmp/perf.png: look at it once to be sure the album really loaded
ACTIONS
)"
