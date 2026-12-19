#!/bin/bash
# fake yt-dlp for GUI tests
args="$*"
case "$args" in
  *--version*) echo 2099.01.01; exit 0;;
  *" -U"*) echo "yt-dlp is up to date"; exit 0;;
esac
last="${@: -1}"
if [[ "$args" == *"-J"* ]]; then
  if [[ "$last" == *"music.youtube.com/search"* ]]; then
    # the "Videos" section finds the clip of aaa111, the "Songs" section finds the song
    [[ "$last" == *"#videos" ]] && hit=clipclip001 || hit=aaa111
    echo "{\"_type\":\"playlist\",\"title\":\"search\",\"entries\":[{\"id\":\"$hit\",\"title\":\"hit\",\"url\":\"https://music.youtube.com/watch?v=$hit\"}]}"
  elif [[ "$last" == *"list="* && -n "$FAKE_TRACKS" ]]; then
    # long album for scripts/perf.sh: FAKE_TRACKS=300
    echo '{"_type":"playlist","title":"Album - Test Album","entries":['
    for ((i = 1; i <= FAKE_TRACKS; i++)); do
      [ "$i" -gt 1 ] && echo ,
      printf ' {"id":"t%04d","title":"Track %d","url":"https://music.youtube.com/watch?v=t%04d"}' "$i" "$i" "$i"
    done
    echo ']}'
  elif [[ "$last" == *"list="* ]]; then
    cat <<J
{"_type":"playlist","title":"Album - Test Album","entries":[
 {"id":"aaa111","title":"First Song","url":"https://music.youtube.com/watch?v=aaa111"},
 {"id":"bbb222","title":"Second Song","url":"https://music.youtube.com/watch?v=bbb222"}]}
J
  else
    id="${last##*v=}"; id="${id%%&*}"
    if [ "$id" = clipclip001 ]; then
      # a clip is a plain video: no artists, no album, its own picture
      echo "{\"id\":\"$id\",\"title\":\"Artist One - First Song (official clip)\",\"webpage_url\":\"https://music.youtube.com/watch?v=$id\",\"duration\":3.0,\"thumbnail\":\"http://127.0.0.1:8765/b.jpg\"}"
      exit 0
    fi
    case "$id" in
      aaa111) t="First Song"; a='["Artist One","Artist Two"]'; img=a;;
      bbb222) t="Second Song"; a='["Artist Three"]'; img=b;;
      t[0-9][0-9][0-9][0-9]) n=$((10#${id#t})); t="Track $n"; a="[\"Artist $((n % 7))\"]"; img=$([ $((n % 2)) = 0 ] && echo b || echo a);;
      *) t="Some Track"; a='["Some Artist"]'; img=a;;
    esac
    echo "{\"id\":\"$id\",\"title\":\"$t\",\"webpage_url\":\"https://music.youtube.com/watch?v=$id\",\"artists\":$a,\"album\":\"Test Album\",\"release_year\":2020,\"track_number\":1,\"genres\":[\"Pop\"],\"duration\":3.0,\"thumbnail\":\"http://127.0.0.1:8765/$img.jpg\"}"
  fi
  exit 0
fi
# download
out=""; fmt=opus
while [ $# -gt 0 ]; do case "$1" in -P) out="$2"; shift;; --audio-format) fmt="$2"; shift;; esac; shift; done
id="${last##*v=}"; id="${id%%&*}"
for p in 0 25 50 75 100; do echo "YTMDL $((p*1000)) 100000 NA"; sleep 0.4; done
mkdir -p "$out"; ffmpeg -loglevel error -y -f lavfi -i "sine=frequency=440:duration=3" "$out/$id.$fmt"
