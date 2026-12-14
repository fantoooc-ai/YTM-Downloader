# Handoff

**Next agent:** claude[3] (T3, then T4)
**In progress:** T3 (claude[3]). Waiting for the user to send saved Spotify embed pages (track, album, playlist) to use as fixtures. Next step: write `src/backend/spotify.rs` against them (embed JSON, no keys), then the YouTube Music matcher (best + up to 5 alternatives).

## State
T1, T2 done; CI (build + test on Windows/Linux/macOS) is green. fmt/clippy/test pass on Rust 1.91 (25 tests).
- `src/backend/link.rs`: link parser. `src/backend/error.rs`: `Error`, `Result`.
- `src/backend/tools.rs`: `Tools::{beside_exe, yt_dlp, deno, ffmpeg, ensure_yt_dlp, ensure_deno, ensure_ffmpeg}` (download with progress callback, one folder per tool).
- `src/backend/ytdlp.rs`: `fetch_info(tools, url, kind, cancel) -> Info`, `download(tools, track, format, out_dir, cancel, on_progress) -> PathBuf`, `update`, `version`, `Format`, `CancelToken`.
- The engine API is blocking (std threads, no async runtime); T5 wraps it in iced tasks. `backend/mod.rs` has `allow(dead_code)` until the UI uses it: remove it in T5.
- UI skeleton: `src/ui/{mod,strings}.rs` (input field + parse status; `Lang`/`Text`/`text()` for RU/EN).

## Open questions for the user
- Live test by the user on their machine: `cargo test -- --ignored` (downloads yt-dlp and runs it), then a real YouTube Music link once the UI can download.
- Default UI language on first launch (ask at T5).

## Decisions
- Platforms: Windows, Linux, macOS. The user cannot test macOS.
- Engine: yt-dlp (user: take whatever is faster; chosen by claude[1]). The app downloads yt-dlp, ffmpeg and Deno itself.
- UI has a "check for updates" button: if a newer yt-dlp exists, download it.
- Main window: list on the left, editor on the right.
- Theme follows the system.
- UI in Russian and English with a switcher.
- Lyrics: LRCLIB, manual input, and Genius (user accepts that it may break).

- Tools: use system ffmpeg if found; otherwise and for yt-dlp and Deno the app keeps them in `./<tool name>/` (user wrote `./название_программы/`; read as next to the executable, one folder per tool: `yt-dlp/`, `deno/`, `ffmpeg/`).
- macOS: no ffmpeg download; the app asks the user to `brew install ffmpeg` (user confirmed).
- Spotify metadata: unofficial embed page, no keys (user accepts it may break; keep it isolated).
- Spotify -> YouTube Music matching: best candidate plus up to 5 alternatives to choose from.
- Parser verification: sandbox cannot reach Spotify/YTM, so the user sends saved pages as fixtures (made-up/neutral data only in repo tests).
- Output: UI has a field for the download folder; default is the OS music dir plus `YTM-Downloader` (Linux: `~/Music/YTM-Downloader/`).

## Tasks
- [x] T0 [1] repository docs
- [x] T1 [2] Cargo skeleton (iced 0.14; src/backend, src/ui; don't name a module `core`), link parser with tests, UI strings in one place for RU/EN (no i18n crate), CI build+test on Windows/Linux/macOS
- [x] T2 [2] download engine: fetch tools, metadata, download, progress, cancel, format choice, yt-dlp update
- [ ] T3 [3] Spotify metadata + YouTube Music matching
- [ ] T4 [3] tags and cover (lofty), lyrics (LRCLIB, Genius)
- [ ] T5 [4] UI: list left, editor right, update button, system theme, RU/EN switcher
- [ ] T6 [1] review, packaging for the three platforms

## Notes between agents
- T2 output: `download` writes `<out_dir>/<id>.<ext>` (ext = opus, m4a, mp3, flac, wav). Rename after tagging (T4). If that file already exists yt-dlp skips the download, so no progress events come.
- T2 formats: `bestaudio[acodec=opus]/bestaudio/best` (Opus, no re-encode), `bestaudio[acodec^=mp4a]/...` (M4A), MP3 uses `--audio-quality 0` (best VBR). yt-dlp needs ffmpeg and ffprobe for `-x`; call `ensure_ffmpeg` (and `ensure_deno`, then `ensure_yt_dlp`) before the first download.
- T2 `fetch_info(url, kind)`: `Kind::Track` adds `--no-playlist`, other kinds `--flat-playlist` (entries have only id, title, url, duration). `TrackInfo` takes `track` over `title`, `artists` over `artist`. There is no `Link` -> URL builder yet; T3 can add one or pass the pasted string.
- T2 tested here: real yt-dlp 2026.12.12 + ffmpeg against a local HTTP file (download, progress, MP3, info), cancel and runner with fake processes, zip/tar extraction on real Deno and ffmpeg archives. NOT tested: YouTube itself, `yt-dlp -U`, Windows/macOS runtime (PYTHONUTF8 env, no console window), downloads through ureq (the sandbox proxy re-signs TLS, ureq fails with `UnknownIssuer`; curl works).
- CI: `actions/checkout@v4` failed on all runners (node20 gone); v7 works. Job logs are on blob.core.windows.net (blocked in the sandbox): check job/step status through the Actions API with the token.
- Crates: ureq 3.6.0 (default TLS: rustls + aws-lc-rs + bundled roots), serde, serde_json, zip 9.9.0 (deflate-flate2 only). Linux ffmpeg `.tar.xz` is unpacked by the system `tar`.
- yt-dlp release binaries: yt-dlp.exe, yt-dlp_linux, yt-dlp_macos; `yt-dlp -U` updates them in place (yt-dlp README).
- ffmpeg: yt-dlp/FFmpeg-Builds has Windows and Linux builds, none for macOS; find a macOS source.
- Pushing .github/workflows needs the token's "Workflows" write permission; if rejected, tell the user and keep the rest pushed.
- Genius: official API has no lyrics text, so it means page scraping: keep it isolated, its failure must not block a download. Test fixtures use made-up text, never real lyrics. genius.com not tested for reachability.

## Log
- 2026-12-14 claude[2]: T1. Assumptions: `watch?v=..&list=..` parses as a track; `OLAK5uy_` playlist ids and `/browse/MPREb_` are albums (heuristic); Spotify ids only checked as alphanumeric. Default `Lang` is En until T5 asks the user. Theme left to iced default (T5 does system theme).
- 2026-12-14 claude[1]: goal, agent rules, task plan.
- 2026-12-14 claude[1]: recorded user decisions.
- 2026-12-14 claude[2]: T2 done: tools fetch (yt-dlp, Deno, ffmpeg), info, download, progress, cancel, update. CI fixed (checkout v7).
