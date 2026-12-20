#!/bin/bash
# Runs the debug build on a virtual screen with a fake yt-dlp (the sandbox cannot reach YouTube).
# Needs: Xvfb, xdotool, imagemagick (import), ffmpeg, python3, and `cargo build` done.
# Usage: [PRESET=1] [BIN=path] [BOOT=secs] scripts/gui-test.sh '<actions>'   e.g. 'click 64 352; shot a'  -> /tmp/a.png
# Actions: click X Y | shot NAME | any xdotool command; $W is the window.
# Fake link for an album: https://music.youtube.com/playlist?list=OLAK5uy_test
# Windows must be focused with `xdotool windowfocus $W`, or typing is ignored.
ROOT=$(cd "$(dirname "$0")/.." && pwd)
export DISPLAY=:99 HOME=/tmp/h LANG=ru_RU.UTF-8
D=$HOME/.local/share/ytm-downloader
rm -rf "$HOME/.config" "$HOME/Music"; mkdir -p "$D/yt-dlp" "$D/deno" /tmp/covers
# PRESET=1 skips the first-run screen (default settings in the system folders)
[ -n "$PRESET" ] && mkdir -p "$HOME/.config/ytm-downloader" && echo '{}' > "$HOME/.config/ytm-downloader/settings.json"
# SETTINGS='{"smooth_scroll":false}' puts other settings into the file (needs PRESET=1)
[ -n "$PRESET" ] && [ -n "$SETTINGS" ] && echo "$SETTINGS" > "$HOME/.config/ytm-downloader/settings.json"
cp "$ROOT/scripts/fake-yt-dlp.sh" "$D/yt-dlp/yt-dlp"; printf '#!/bin/bash\necho deno 2.0.0\n' > "$D/deno/deno"
chmod +x "$D/yt-dlp/yt-dlp" "$D/deno/deno"
ffmpeg -loglevel error -y -f lavfi -i "color=c=0x2a6fdb:s=480x270,drawbox=x=100:y=60:w=280:h=150:color=0xffd23f:t=fill" -frames:v 1 /tmp/covers/a.jpg
ffmpeg -loglevel error -y -f lavfi -i "color=c=0xd23f6e:s=480x270,drawbox=x=0:y=0:w=240:h=135:color=0x3fd28a:t=fill" -frames:v 1 /tmp/covers/b.jpg
Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 & X=$!
python3 -m http.server 8765 --directory /tmp/covers >/dev/null 2>&1 & S=$!
sleep 1
T0=$(date +%s%N)  # start of the app, in ns: scripts/perf.sh measures from here
"${BIN:-$ROOT/target/debug/ytm-downloader}" >/tmp/app.log 2>&1 & A=$!
sleep "${BOOT:-5}"
W=$(xdotool search --sync --onlyvisible --pid $A | head -1)
xdotool windowmove "$W" 0 0; xdotool windowfocus "$W"
shot(){ sleep 1; import -window root "/tmp/$1.png"; }
click(){ xdotool mousemove "$1" "$2" click 1; sleep 0.7; }
eval "$1"
kill $A $S $X 2>/dev/null
