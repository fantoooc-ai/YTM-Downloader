# YTM-Downloader

English | [Русский](README.ru.md)

A desktop app that downloads music from YouTube Music, YouTube and Spotify links. No account needed.

![Main window](docs/img/en-main.png)

Paste a link, fix the tags and the cover if you want, press Download. Albums and playlists work too, and every track can have its own format and quality.

## Features

- Tracks, albums and playlists from YouTube Music, YouTube and Spotify links
- Edit title, artists, album, year, track number and genre before downloading
- Cover: your own image, free cropping, or a frame from the song's music video
- Lyrics from LRCLIB and Genius, or paste your own
- Opus, M4A, MP3, FLAC or WAV, per track or for all tracks at once
- Tags and cover are written into the file
- Light and dark theme (follows the system), English and Russian interface

A Spotify link gives the tags only. The audio is found on YouTube Music by title and artist. Nothing is taken from Spotify itself and no DRM is bypassed.

## Download

Builds are on the [Releases](https://github.com/fantoooc-ai/YTM-Downloader/releases) page. They are not code-signed.

- **Windows:** `YTM-Downloader-windows-x64.exe`. If SmartScreen complains, choose More info, then Run anyway.
- **Linux:** `YTM-Downloader-linux-x64.tar.gz`. Unpack and run `./ytm-downloader`. Needs glibc 2.39 or newer.
- **macOS (Apple Silicon):** `YTM-Downloader-macos-arm64.tar.gz`. Unpack, run `xattr -d com.apple.quarantine ytm-downloader`, then `./ytm-downloader`. Install ffmpeg yourself (`brew install ffmpeg`).

On the first start the app asks where to keep its settings: system folders, next to the program, or a folder you choose. It downloads what it needs: yt-dlp, Deno and ffmpeg (the last two are taken from the system if they are already installed).

## Formats

Opus is the best choice: it keeps YouTube's original audio (about 130-160 kbit/s) without re-encoding. M4A is the original 128 kbit/s stream too, for Apple devices and old players. MP3, FLAC and WAV are re-encoded, so they cannot sound better than the source. FLAC and WAV only make bigger files.

## Notes

- Mostly tested on Linux. The Windows and macOS builds are compiled and tested automatically, but the program has never been run on a real Mac.
- It all depends on yt-dlp and on how YouTube works. If downloads stop working, press "Check for updates" (it updates yt-dlp).
- Matching a clip to its song, a song to its clip, and a Spotify track to YouTube Music is done by search. It can pick the wrong one or find nothing.
- Genius lyrics are read from its web pages and may stop working.
- Download only what you have the right to download.

## Building

Install Rust ([rustup.rs](https://rustup.rs)) and run `cargo run --release`. Tested with Rust 1.91.

## Credits

Built with [iced](https://github.com/iced-rs/iced) and [lofty](https://github.com/Serial-ATA/lofty-rs). Downloads and uses [yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org) and [Deno](https://deno.com). Lyrics from [LRCLIB](https://lrclib.net) and [Genius](https://genius.com).

## Made with AI

This program was made with a neural network. The code and the docs were written by several instances of Claude (Anthropic) under the owner's direction, and the owner tested it by hand.

## License

MIT, see [LICENSE](LICENSE).
