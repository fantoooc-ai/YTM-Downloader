#!/bin/bash
# R9c: times the yt-dlp calls the app makes, so slow links can be understood.
# Run it on your PC (the sandbox cannot reach YouTube) and paste r9c-result.txt to the next agent.
# Usage: scripts/r9c-measure.sh [ALBUM_URL]
#   ALBUM_URL looks like https://music.youtube.com/playlist?list=OLAK5uy_... (the link you give the app)
# Uses the yt-dlp and Deno the app downloaded (system storage); for another place: DATA=/path/to/data-dir.
DATA=${DATA:-${XDG_DATA_HOME:-$HOME/.local/share}/ytm-downloader}
YTDLP=${YTDLP:-$DATA/yt-dlp/yt-dlp}
[ -x "$YTDLP" ] || YTDLP=$(command -v yt-dlp)
[ -n "$YTDLP" ] || { echo "no yt-dlp found: set YTDLP=/path/to/yt-dlp"; exit 1; }
export PATH="$DATA/deno:$PATH"
TRACK=${TRACK:-https://music.youtube.com/watch?v=uCxJWGQId_U}
ALBUM=${1:-}
OUT=r9c-result.txt
TMP=$(mktemp)

# which of the fields the app needs are in the answer
fields() {
  grep -oE '"(artists|album|release_year|thumbnail)": *("[^"]{0,40}|\[[^]]{0,40}|[0-9]+)' "$TMP" | head -4 | tr '\n' ' '
}

run() { # label, then the yt-dlp arguments
  local label=$1 start end code
  shift
  start=$(date +%s.%N)
  "$YTDLP" -J "$@" > "$TMP" 2> "$TMP.err"
  code=$?
  end=$(date +%s.%N)
  awk -v s="$start" -v e="$end" -v l="$label" -v c="$code" -v f="$(fields)" \
    'BEGIN { printf "%s: %.1f s, exit %s, fields: %s\n", l, e - s, c, f }'
}

{
  echo "yt-dlp $("$YTDLP" --version), $(uname -sm), deno: $(command -v deno || echo none)"
  echo "track: $TRACK"
  run "1 track, default client" --no-playlist "$TRACK"
  run "2 track, web_music" --no-playlist --extractor-args "youtube:player_client=web_music" "$TRACK"
  run "3 track, android_vr" --no-playlist --extractor-args "youtube:player_client=android_vr" "$TRACK"
  echo "--- steps of call 1 (-v):"
  "$YTDLP" -J --no-playlist -v "$TRACK" 2>&1 > /dev/null | grep -iE "deno|challenge|player|Downloading" | cut -c1-140 | head -20
  if [ -n "$ALBUM" ]; then
    echo "album: $ALBUM"
    run "5 album, flat list" --flat-playlist "$ALBUM"
  else
    echo "5 album: skipped (give the album link as the first argument)"
  fi
} 2>&1 | tee "$OUT"
rm -f "$TMP" "$TMP.err"
echo "written to $OUT"
