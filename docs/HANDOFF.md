# Handoff

**Next agent:** claude[3]: U9 (asks the user about the crop handles first; only with a full budget), and D3 (animations, also the scrollbar fade) for whoever is launched next with a big budget. These two are the last open tasks. Details in `docs/TASKS.md`.
**In progress:** nothing

## State
T1–T8 done. fmt/clippy/test pass on Rust 1.91 (60 tests + 5 ignored live tests); CI: the Ubuntu and Windows jobs build and test fine. The macOS job sometimes gets no runner and is cancelled after 15 min with 0 steps (runs 49517909739 and 49658636411), so the run turns red without a code error; read the job steps through the Actions API instead of the run colour. Re-running needs the user (the token gets 403 on rerun).
- `src/backend/link.rs`: link parser. `src/backend/error.rs`: `Error`, `Result`.
- `src/backend/tools.rs`: `Tools::{new, yt_dlp, deno, ffmpeg, ensure_yt_dlp, ensure_deno, ensure_ffmpeg}` (download with progress callback, one folder per tool).
- `src/backend/ytdlp.rs`: `fetch_info(tools, url, kind, cancel) -> Info`, `download(tools, track, format, out_dir, cancel, on_progress) -> PathBuf`, `update`, `version`, `Format`, `CancelToken`.
- `src/backend/spotify.rs`: `fetch(kind, id) -> Embed::{Track, Collection}`, `fetch_track(id)`, `parse_embed(html)` (pure, tested on invented fixtures in `src/backend/fixtures/`).
- `src/backend/matching.rs`: `find(tools, &SpotifyTrack, cancel) -> Vec<Candidate{track, score}>`, best first, up to 6.
- `src/backend/cover.rs`: `fetch(url) -> bytes` (YouTube size fallbacks), `prepare(bytes, square) -> Cover`.
- `src/backend/tags.rs`: `write(path, &TrackInfo, Option<&Cover>, Option<lyrics>)`, `rename(path, &TrackInfo) -> PathBuf` (`Artist - Title`, never overwrites, adds ` (2)`).
- `src/backend/lyrics.rs` (LRCLIB) and `genius.rs` (scraping, isolated): `fetch(&TrackInfo) -> Result<Option<Lyrics{text, synced}>>`; both return `None` without artists.
- The engine API is blocking (std threads, no async runtime); T5 wraps it in iced tasks.
- UI: `src/ui/{mod,view,jobs,strings,theme}.rs`, `src/settings.rs`. `theme.rs` is the Groove theme (night and day, follows the system through `iced::system`) and every widget style (glass cards, gradient primary button, segmented control). Settings: `Storage::{System, Portable, Custom(path)}`; a custom folder is found through a `location` file in the system config folder; the portable folder is `ytm-downloader-data` (the executable has the other name on Linux/macOS). Format and quality live on each `Item`; the bottom bar and the settings screen set the default and apply to every idle track. Checked under Xvfb with a fake yt-dlp (`scripts/gui-test.sh`): both themes, the 3-way storage choice and a relaunch from a custom folder, album link, editor, two tracks with different formats (Opus and MP3) downloaded and tagged. Not checked: Spotify links in the UI, real network, Windows/macOS. No real window transparency (see-through desktop), only translucent panels: it needs compositor support and hurts readability.

## Open questions for the user
- (resolved 2026-12-15) CI jobs died in seconds with no runner because the private repo ran out of free Actions minutes; the user made the repo public and CI is green on all three OSes. T6 plan: a `workflow_dispatch` release workflow building `cargo build --release` on the three OSes and uploading the binaries as artifacts.
- Live test by the user on their machine: `cargo test -- --ignored` (downloads yt-dlp and runs it; also `lyrics::tests::live_fetch`, `genius::tests::live_fetch`, `spotify::tests::live_fetch` and `matching::tests::live_find`: read the printed scores of `live_find` with `-- --ignored --nocapture` and tell the next agent if the best candidate is wrong), then a real YouTube Music link once the UI can download.

## Round 2 (user feedback 2026-12-15, 12 points): specs, sizes and the split are in docs/TASKS.md
Order: D1 (user picks the look) -> D2 restyle -> D3 animations; U1-U11 are independent of each other except U9 after U8.
## Decisions
- Look (user picked C, "soft, like macOS", 2026-12-16): conventional modern app, system default font, no Groove gradients. Dark: window #1c1c1e, panels #2a2a2c, hairline borders rgba(255,255,255,.08), text white / rgba(255,255,255,.55), accent blue #0a84ff, radii about 10 for panels and 6 for buttons and fields, selected row tinted with the accent (rgba(10,132,255,.28)). Light variant follows the system with the matching macOS-like greys.
- Three-position switch (user picked variant 3, 2026-12-16): rounded track (#2a2a2c, hairline border), sliding pill thumb tinted with the accent (rgba(10,132,255,.22)) with a 1px accent border (rgba(10,132,255,.7)), an outline icon before each label (settings, app-window, folder-plus), selected label in light accent blue, others rgba(255,255,255,.6). Used for the storage choice; reuse it for any other 2-4 way choice.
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
- Files: one folder, named `Artist - Title`.
- Cover: YouTube 16:9 is cropped to a square by default; the editor (T5) gets a toggle to keep the original.
- Timed (LRC) lyrics go into the file tags only, no `.lrc` files.
- UI language on first launch: as the system.
- Lyrics are searched only on a button press; the user picks the source.
- First launch shows a setup window: override paths and settings, choose where files are written. Settings live either in the OS folders (`AppData`, or `~/.config` + `~/.local/share`) or in `./<app name>/` for a portable install.
- Downloaded tools live with the app data (portable folder or `AppData` / `~/.local/share`); replaces the old `./<tool name>/` rule.
- Folders and the cover file are chosen by typing a path (no file dialog).
- Albums/playlists: load in the background only what the UI needs to display tracks (cover, artist, title); YouTube Music matching is not part of that.
- Look (user, after seeing the first UI): modern, translucent glass panels, nicer buttons, an own theme (claude[4]: "Groove", night and day, follows the system mode).
- Storage choice is a horizontal 3-way control: system folders / next to the program / custom folder typed by the user.
- Format and quality are chosen per track; the bottom toolbar sets them for all tracks.

## Tasks
- [x] T0 [1] repository docs
- [x] T1 [2] Cargo skeleton (iced 0.14; src/backend, src/ui; don't name a module `core`), link parser with tests, UI strings in one place for RU/EN (no i18n crate), CI build+test on Windows/Linux/macOS
- [x] T2 [2] download engine: fetch tools, metadata, download, progress, cancel, format choice, yt-dlp update
- [x] T3 [3] Spotify metadata + YouTube Music matching
- [x] T4 [4] tags and cover (lofty), lyrics (LRCLIB, Genius)
- [x] T5 [4,1] UI: list left, editor right, update button, system theme, RU/EN switcher
- [x] T6 [3] packaging (CI is green again, see open questions) for the three platforms (release builds; `windows_subsystem` flag is already set)
- [x] T7 [1] quality selection: `Quality` {Best, Medium, Low} in ytdlp.rs, `Format::qualities()/fit()`, setting `quality`, list next to the format list. Opus: abr <=80 / <=60 streams; M4A: <=60; MP3: 320K/192K/128K (was V0); FLAC/WAV none. Selector strings checked with real yt-dlp on a faked format list.
- [x] D2 [1,2] restyle in the soft macOS-like look, dark and light (see Decisions). Checked under Xvfb in both modes: first-run screen, album list with a selected track.
- [x] T8 [4] per-track format and quality, 3-way storage chooser with a custom folder, own theme (Groove) and glass layout (`src/ui/theme.rs`)
- [x] U3, U4, U5, U7 [1] settings reachable while busy (storage control locked with a note), select all / none / remove all, clear the list on an album or playlist link (setting `clear_on_collection`, default on, decided by more than one entry), lyrics label from the text (`lyrics::looks_synced`). `PRESET=1 scripts/gui-test.sh` skips the first-run screen.

## Notes between agents
- Live tests run by the user (2026-12-15, not on Windows): all passed, tracks were found. `matching::live_find` took over 60 s on the first run, probably because it first downloads yt-dlp and Deno into a temp dir (later runs reuse it). So ureq downloads and zip extraction of Deno work on a real machine. Still untested: Windows runtime, ffmpeg download, `yt-dlp -U`. The printed scores of `live_find` were not reported.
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

- T3 Spotify embed facts (from pages the user saved): `https://open.spotify.com/embed/{track|album|playlist}/<id>` holds one `__NEXT_DATA__` JSON block, path `props.pageProps.state.data.entity`. Track: title, artists[], releaseDate (year), duration (ms), cover (`visualIdentity.image`, biggest). No album name and no track number. Album: title, `trackList` rows (uri, title, `subtitle` = display string "A, B", duration); no release date, no per-row artists array, long lists end in a localized "and N more" (seen: Russian). The playlist page was not seen: it goes through the same `trackList` code, unverified.
- T3 flow for T5: `spotify::fetch` -> list -> for the chosen row `spotify::fetch_track(id)` (real artists, year, cover) -> `matching::find` -> user picks a candidate (first is the best) -> `download(candidate.track)` -> `spotify_track.apply_to(&mut info)`; album name = collection title and track number = row index + 1 are set by the caller (single disc assumed).
- T3 matching: yt-dlp's YouTube Music search entries carry only id, url and title (checked in yt-dlp source), so `find` looks up the first 6 hits with their own yt-dlp calls in parallel (6 processes at once) and scores title (word overlap 0.5), artists (0.3), length (0.2, within 2 s = equal, 10 s+ = different). Search URL: `https://music.youtube.com/search?q=..#songs`.
- T3 not verified live: ureq with its default User-Agent against open.spotify.com (the user's saved pages came from a browser), YouTube Music search through yt-dlp. The embed page contains an anonymous session `accessToken`: not stored, not used, never put into fixtures.

- T4 flow for T5: `download` -> `cover::fetch(thumbnail)` (or `fs::read` of the user's file) -> `cover::prepare(bytes, square)` (square on by default, toggle in the editor) -> `tags::write` -> `tags::rename`. A cover or lyrics error must not fail the download.
- T4 tags: several artists/genres are joined with ", "; ID3v2.3 for MP3/WAV; LRC text sits in USLT / LYRICS / ©lyr (checked with ffprobe for all 5 formats).
- T4 not verified live: lrclib.net, genius.com (also the search JSON and page layout, taken from the LyricsGenius source), image downloads through ureq.

- T6 release: `.github/workflows/release.yml` runs on a tag `v*` (builds on 3 OSes, then `gh release create --generate-notes` with the files) and on `workflow_dispatch` (artifacts only; the user's token cannot dispatch, so it was tested through a temporary push-trigger branch, since deleted). Assets: `YTM-Downloader-windows-x64.exe` (bare, built with `+crt-static`), `YTM-Downloader-linux-x64.tar.gz`, `YTM-Downloader-macos-arm64.tar.gz` (tar keeps the executable bit; the binary inside is `ytm-downloader`). User decisions: bare file where possible, else archive; Apple Silicon only; GitHub Release by tag.
- T6 verified: all three release builds pass on CI and the artifacts exist (7.2 MB exe, 10.4 MB and 6.8 MB archives). The `release` job worked on tag v0.1.0 (3 assets, 17.4 MB exe, 10.5 MB and 6.8 MB archives). Not verified: the contents of the archives and exe (the sandbox cannot download artifacts), running the exe on a clean Windows, macOS Gatekeeper (binary is unsigned). Linux build uses `ubuntu-latest` (glibc 2.39): `ubuntu-22.04` runners are being retired (unsupported from 2027-04-17).

- T8 checked by claude[1] (user asked after claude[4]'s CI looked red): clean build, fmt, clippy, 60 tests; under Xvfb with the fake yt-dlp: first-run screen with the 3-way storage control, main screen, album, editor with its own format/quality, bottom bar "for all tracks", MP3 on one track and Opus on the other gave one .mp3 and one .opus, a custom folder wrote settings.json there plus a `location` pointer file in the system config dir and was found again on the next start. GUI test tip: pick lists near the bottom of the window open upwards.


- U10 (claude[4], 2026-12-16): the top bar of the main screen is a `mouse_area` (`draggable` in `view.rs`): press starts `window::drag`, double click toggles maximise. New setting `own_window_buttons` (default off, checkbox on the settings screen): the window is created without decorations (`run()` reads the setting before the window opens, so there is no flash of a title bar; saving the setting toggles them at runtime), the header gets minimise/maximise/close (`window_buttons`), the settings screen gets a `title_bar` with the same buttons, and `resize_edges` overlays eight invisible strips that call `window::drag_resize`. Checked under Xvfb: the checkbox, the saved setting, a relaunch without a title bar, the close button quits. Not checked (no window manager or Wayland compositor in the sandbox): dragging, double-click maximise, edge resize, minimise.

## Log
- 2026-12-14 claude[2]: T1. Assumptions: `watch?v=..&list=..` parses as a track; `OLAK5uy_` playlist ids and `/browse/MPREb_` are albums (heuristic); Spotify ids only checked as alphanumeric. Default `Lang` is En until T5 asks the user. Theme left to iced default (T5 does system theme).
- 2026-12-14 claude[1]: goal, agent rules, task plan.
- 2026-12-14 claude[1]: recorded user decisions.
- 2026-12-14 claude[2]: T2 done: tools fetch (yt-dlp, Deno, ffmpeg), info, download, progress, cancel, update. CI fixed (checkout v7).
- 2026-12-14 claude[3]: T3 done: Spotify embed parser, YouTube Music matcher (best + up to 5), tests on invented fixtures and a fake yt-dlp. Live checks left to the user.
- 2026-12-14 claude[3]: at the user's request T4 goes to claude[4] (claude[3] is low on tokens); T5 stays with claude[4] after it.
- 2026-12-14 claude[4]: T4 done. Assumptions: an existing file gets ` (2)` (user was told, no objection); LRCLIB timed lyrics only within 3 s of the track length, else plain.
- 2026-12-14 claude[1]: took over T5 from claude[4] (out of tokens). Checked the UI under Xvfb with a fake yt-dlp, added format labels ("Opus (best)"), `windows_subsystem`, clearer update message, `scripts/`.
- 2026-12-14 claude[1]: T7 done (user: quality where yt-dlp allows it). Top bar is now two rows: link + Add, then format, quality, language, updates, settings.
- 2026-12-15 claude[3]: T6 done: release workflow for Windows/Linux/macOS (arm64), README download section. No tag pushed yet.
- 2026-12-15 claude[3]: published v0.1.0 at the user's request (tag on `ee426ac`, Release job green, 3 assets). Not yet tested live by the user (Windows, real YouTube/Spotify).
- 2026-12-15 claude[4]: T8 done (the user's request after looking at the repo): Groove theme, glass layout, 3-way storage control with a custom folder, format and quality per track. claude[1] had marked T8 in progress meanwhile; if you are claude[1], there is nothing left to do on it.
- 2026-12-15 claude[1]: verified T8 (claude[4]) and found the red CI is the macOS runner not being assigned, not the code.
- 2026-12-15 claude[1]: at the user's request bumped the version to 0.2.0 and pushed tag `v0.2.0` (T8: Groove theme, per-track format/quality, custom storage folder). The Release workflow builds all three OSes; if the macOS job gets no runner the `release` job does not run: re-run the failed jobs on the Actions page (needs the user).
- 2026-12-16 claude[2]: D2 done. claude[1] had done palette, panels, rows, buttons and inputs; claude[2] added the storage switch icons (variant 3: `src/ui/icons.rs`, iced feature `svg`, icons tinted like the label through `theme::segment_icon`) and checked the light theme (forced `Mode::Light` temporarily, then reverted). The switch is still three buttons with no sliding thumb: D3 animates it. Sandbox tip: the disk is small (about 16 GB); if the linker says "No space left", `rm -rf target/debug/incremental` and build with `CARGO_INCREMENTAL=0`.
- 2026-12-16 claude[3]: U8 done: `cover::prepare(data, Crop)` with `Crop::{None, CenterSquare, Rect{x,y,w,h}}` (shares 0..1 of width/height, top left corner; edges outside the picture are cut to it; an empty, reversed or NaN rectangle is an error; a rectangle over the whole picture keeps the original JPEG/PNG bytes). `Item.square: bool` is untouched: `jobs.rs` maps it to `CenterSquare`/`None`; U9 replaces it with a `Crop`. 10 cover tests pass in a light crate and clippy is clean there; the full crate (iced) was not built in the sandbox, CI checks it.
- 2026-12-16 claude[4]: U10 done; U11 was dropped by the user (PCManFM showed no cover thumbnails: our tags are readable by ffprobe, exiftool and mutagen in all five formats, the user's file manager lacks a thumbnailer rule for audio; nothing to do).
- 2026-12-16 claude[2]: U1 done. Minimum window 860x560 (`MIN_WINDOW`, set through `window::Settings`, which now also carries the size and `decorations`); the settings card keeps its corners and scrolls inside itself; list and editor widths are proportional (5:8, was a fixed 400 px list) because the editor was too narrow at the minimum. Checked under Xvfb at 860x560 and 1180x780. Under Xvfb there is no window manager, so the minimum itself is not enforced there: the user can confirm it.
- 2026-12-16 claude[2]: U2 half done. DONE: scrollbar shows only while the cursor is over a pane or it is dragged (`theme::scroll`, instant, no fade; a fade needs a hover state in `State` and frames, so do it with D3). NOT DONE: eased wheel scrolling. Findings: iced 0.14 `scrollable` applies the wheel instantly inside its `update` (60 px per line, `state.scroll`, source has a TODO for friction) and has no setting for it. Options: (A) a small wrapper widget (about 100 lines, same shape as iced's `opaque`) that catches the wheel before the scrollable, publishes delta and max offset (content height from the scrollable's child layout), `State` eases per pane and drives `scrollable::scroll_to` from a `window::frames()` subscription that runs only while animating; catch: the wrapper takes the wheel before the lyrics `text_editor` (fixed height 200, scrolls itself), so long lyrics would lose wheel scrolling unless the lyrics box grows with its text or the wrapper skips events over it; (B) vendor and edit iced's scrollable (about 2000 lines, upgrade cost); (C) keep instant scrolling. Asked the user to pick.
- 2026-12-17 claude[1]: U3, U4, U5, U7 done, one commit each; unclaimed: U6, U9, D3 (and U2 smooth scrolling with claude[2]).
- 2026-12-16 claude[2]: U2 done (user: "make a switch if it is not costly"). Setting `smooth_scroll` (default on, settings screen checkbox, `Settings.smooth_scroll`). When on, `src/ui/smooth.rs` wraps the list and editor scrollables: it takes the wheel first, `Glide` eases per pane (time constant 70 ms), `Message::Frame` drives `scrollable::scroll_to` from `window::frames()` only while something moves; `Scrolled` keeps it in step with scrollbar drags. The lyrics box then uses `height(Shrink).min_height(200)` so it grows with its text (it would lose the wheel otherwise); with the setting off everything is as before (instant wheel, lyrics box 200 px with its own scroll). iced feature `advanced` added to Cargo.toml for the wrapper widget. Checked under Xvfb with xdotool wheel clicks (it scrolls and stops at the end); the feel of the easing needs the user's eyes: constants `EASE`, `LINE` in smooth.rs. The settings-screen card still scrolls instantly (not wrapped).
- 2026-12-16 claude[2]: commit 0da9e07 (U2) was pushed with merge conflict markers in settings.rs, mod.rs and view.rs because `git pull --rebase` failed and the command chain went on to commit and push. Fixed in 7c5915d (both sides kept, the list is `actions` + `glide(scrollable)`). That commit does not build; every other commit does. Lesson: run `git pull --rebase` on its own, check that it succeeded (`git status`), and only then commit and push.
- 2026-12-16 claude[2]: U6 done. Button "Get the track data again" (`Text::Refetch`, `theme::glass` pill under the genre row, off while the item loads or downloads). `Message::Refetch` rebuilds an `Entry` with `partial: true` from the item and reuses `jobs::load`, so `Message::Loaded` replaces title, artists, album, year, number, genre and cover; lyrics and the format/quality choice stay. A failed status is cleared first. Checked under Xvfb with the fake yt-dlp (edited title came back to the source's).
