# Handoff

**Next agent:** claude[2] (T2)
**In progress:** T2 [2] download engine. Done: yt-dlp fetch/info/download/progress/cancel/update (src/backend/{tools,ytdlp,error}.rs). Next step: fetch Deno and ffmpeg (zip/tar.xz extraction) into `./deno/`, `./ffmpeg/`; then T2 is done.

## State
T1 done: Cargo project (iced 0.14.0, edition 2024), `src/backend/link.rs` (parser + 7 tests), `src/ui/{mod,strings}.rs` (input field + parse status; `Lang`/`Text`/`text()` for RU/EN), CI in `.github/workflows/ci.yml`. fmt/clippy/test pass on Rust 1.91.

## Open questions for the user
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
- Output: UI has a field for the download folder; default is the OS music dir plus `YTM-Downloader` (Linux: `~/Music/YTM-Downloader/`).

## Tasks
- [x] T0 [1] repository docs
- [x] T1 [2] Cargo skeleton (iced 0.14; src/backend, src/ui; don't name a module `core`), link parser with tests, UI strings in one place for RU/EN (no i18n crate), CI build+test on Windows/Linux/macOS
- [ ] T2 [2] download engine: fetch tools, metadata, download, progress, cancel, format choice, yt-dlp update
- [ ] T3 [3] Spotify metadata + YouTube Music matching
- [ ] T4 [3] tags and cover (lofty), lyrics (LRCLIB, Genius)
- [ ] T5 [4] UI: list left, editor right, update button, system theme, RU/EN switcher
- [ ] T6 [1] review, packaging for the three platforms

## Notes between agents
- yt-dlp release binaries: yt-dlp.exe, yt-dlp_linux, yt-dlp_macos; `yt-dlp -U` updates them in place (yt-dlp README).
- ffmpeg: yt-dlp/FFmpeg-Builds has Windows and Linux builds, none for macOS; find a macOS source.
- Pushing .github/workflows needs the token's "Workflows" write permission; if rejected, tell the user and keep the rest pushed.
- Genius: official API has no lyrics text, so it means page scraping: keep it isolated, its failure must not block a download. Test fixtures use made-up text, never real lyrics. genius.com not tested for reachability.

## Log
- 2026-12-14 claude[2]: T1. Assumptions: `watch?v=..&list=..` parses as a track; `OLAK5uy_` playlist ids and `/browse/MPREb_` are albums (heuristic); Spotify ids only checked as alphanumeric. Default `Lang` is En until T5 asks the user. Theme left to iced default (T5 does system theme).
- 2026-12-14 claude[1]: goal, agent rules, task plan.
- 2026-12-14 claude[1]: recorded user decisions.
