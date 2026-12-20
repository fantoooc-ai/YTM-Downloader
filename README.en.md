# YTM-Downloader

[Русский](README.md) · [English](README.en.md)

A desktop program that downloads music from YouTube Music, YouTube and Spotify links. No account is needed: paste a link, edit the tags and the cover if you want to, and press "Download selected".

![Main window: the track list on the left, the editor on the right](docs/img/en-main.png)

## What it does

- Takes a link to a track, an album or a playlist.
- Shows the tracks on the left and an editor on the right. Before downloading you can change the title, artists, album, year, track number and genre.
- Cover: replace it with your own picture (a file or a link), crop it (square, original or a free frame), or pick a frame from the song's music video.
- Lyrics: a search in LRCLIB and Genius; you can also paste your own and edit them by hand.
- Format and quality are set per track or for all tracks at once.
- Writes the tags and the cover into the file, names it "Artist - Title" and never overwrites an existing file (it adds " (2)").
- Dark and light theme (it follows the system), the interface is in Russian and English.

## Download

The ready files are on the [Releases](https://github.com/fantoooc-ai/YTM-Downloader/releases) page. Versions marked Pre-release are preliminary. The program is not signed, so your system will warn about an unknown publisher.

| System | File | How to start it |
|---|---|---|
| Windows | `YTM-Downloader-windows-x64.exe` | Run it as it is. If SmartScreen warns you: "More info", "Run anyway". |
| Linux | `YTM-Downloader-linux-x64.tar.gz` | Unpack it (`tar xzf`) and run `./ytm-downloader`. It needs glibc 2.39 or newer (for example Ubuntu 24.04, Fedora 40, Debian 13). |
| macOS (Apple Silicon) | `YTM-Downloader-macos-arm64.tar.gz` | Unpack it, remove the quarantine flag with `xattr -d com.apple.quarantine ytm-downloader`, run `./ytm-downloader`. Not tried on a real Mac. |

## First start

1. The program asks where to keep its settings and tools: in the system folders, next to the program (portable) or in a folder of your own.
2. It needs three tools: yt-dlp (gets the audio and the track details), ffmpeg (converts the audio to the chosen format and writes the tags and the cover) and Deno (runs the scripts YouTube requires before it gives the audio). Each one is downloaded once, on first use, into the program's data folder. ffmpeg and Deno are taken from the system if they are already there. On macOS you have to install ffmpeg yourself: `brew install ffmpeg`.

## How to use it

1. Paste a link into the field at the top and press "Add". An album or a playlist adds all of its tracks.
2. Pick a track in the list: the editor opens on the right. Change the tags.
3. Cover:
   - "Clip frame" searches YouTube Music for the song's music videos and opens a window with the variants: you pick the frame yourself, the best match is marked, and you can keep the current cover too;
   - "Crop…" opens a window with a frame: "Square", "Original" or "Free", and the result is shown next to it at once;
   - in the "Image file path or URL" field you can give your own file or picture address and press "Apply".
4. Lyrics: the "LRCLIB" and "Genius" buttons search for the text, and you can paste and edit it yourself in the field.
5. Format and quality are chosen in the editor for this track, and with the "For all tracks" bar at the bottom for all of them. Opus is the best choice by default.
6. Press "Download selected". The files appear in the download folder from the settings.

![The cover crop window](docs/img/en-crop.png)

## Formats

| Format | What it is |
|---|---|
| **Opus (best)** | The original YouTube audio without re-encoding, about 130–160 kbps. A good choice almost always. |
| M4A (AAC) | The original YouTube audio, 128 kbps, without re-encoding. Fits Apple devices and old players. |
| MP3 | Re-encoding (320, 192 or 128 kbps). The sound will not get better than the original 130–160 kbps; use it only if your device cannot read the others. |
| FLAC, WAV | Re-encoded from compressed audio: a bigger file, the same quality. |

## Links it understands

- YouTube Music, YouTube and `youtu.be`: a track, an album, a playlist. A track link with a `list=` parameter counts as a link to one track.
- Spotify (`open.spotify.com` or `spotify:`): a track, an album, a playlist. The tags come from Spotify and the audio comes from YouTube Music: the program looks for the same track there by title and artists. Audio is never downloaded from Spotify itself: it is protected by DRM, and the program does not bypass it.
- A link to a music video with no song data: the program looks for the song on YouTube Music and takes the tags from it. The audio still comes from the video.

## Settings

The gear button at the top right:

- where to keep the settings and the tools, the download folder;
- the default format and quality, the interface language;
- what to do with tracks already downloaded in this session: ask, download again or skip;
- rendering: "Graphics card" (smoother in a big window) or "CPU" (light on memory);
- whether to replace the list when an album or a playlist is opened, smooth scrolling, moving the window by any empty place (for desktops without a window title bar, such as Hyprland), and window buttons drawn inside the app.

The "Check for updates" button at the top updates yt-dlp: if YouTube has changed and downloads stopped working, start with it.

![Settings](docs/img/en-settings.png)

## Limits

- The main work and testing were done on Linux. The Windows and macOS builds are made and tested automatically, but the program has not been run on a real Mac.
- Everything depends on yt-dlp and on how YouTube works. If YouTube changes, a new yt-dlp is needed (the "Check for updates" button), and sometimes a new version of the program.
- Matching a song to its video, a video to its song and a Spotify track to YouTube Music is done by a search on title and artists, so it can be wrong or find nothing.
- Lyrics from Genius are read from the site's page, with no official API, and may stop being found.
- Download only what you have the right to download. You are responsible for what you download.

## Building from source

1. Install Rust ([rustup.rs](https://rustup.rs)). Tried on 1.91.
2. In the repository folder: `cargo run --release`. A release build takes longer than usual: link-time optimization is on.
3. Checks: `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test`.

## Thanks

| What | Used for | Licence |
|---|---|---|
| [yt-dlp](https://github.com/yt-dlp/yt-dlp) | audio and track details | Unlicense |
| [FFmpeg](https://ffmpeg.org) (builds from [yt-dlp/FFmpeg-Builds](https://github.com/yt-dlp/FFmpeg-Builds)) | conversion, tags, cover | GPL |
| [Deno](https://deno.com) | scripts YouTube needs | MIT |
| [LRCLIB](https://lrclib.net) | lyrics | a free service |
| [Genius](https://genius.com) | lyrics | a website, no official API |
| [iced](https://github.com/iced-rs/iced) | the interface | MIT |
| [lofty](https://github.com/Serial-ATA/lofty-rs) | writing tags and covers | MIT or Apache-2.0 |
| [image](https://github.com/image-rs/image), [ureq](https://github.com/algesten/ureq), [serde](https://serde.rs), [dirs](https://github.com/dirs-dev/dirs-rs), [sys-locale](https://github.com/1Password/sys-locale) | pictures, network, settings, folders, system language | MIT or Apache-2.0 |
| [zip](https://github.com/zip-rs/zip2) | unpacking the tools | MIT |

The program itself is under the MIT licence, see [LICENSE](LICENSE).

## Made with AI

This program was written by an AI: the code, the build and the documentation were made by several instances of Claude (Anthropic) under the direction of the repository owner. The owner set the tasks and checked the result by hand. Automatic checks (formatting, linter, tests) run on every change, but mistakes are possible, as in any program.
