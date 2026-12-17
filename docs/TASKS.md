# Round 2 tasks (user feedback of 2026-12-15)

Rules for every task: claim it in HANDOFF ("In progress") and push before starting; push after each step; style only through helpers in `src/ui/theme.rs` (no inline colours or radii); every string in RU and EN in `strings.rs`; GUI check with `scripts/gui-test.sh` (pick lists near the bottom open upwards); `cargo fmt`, `clippy`, `cargo test` before the final commit.
Size guess (tokens an agent needs, rough): S ~30k, M ~70k, L ~150k. Start a task only if you have about double. A task you cannot finish: don't start it, leave it unclaimed.
Design rule: if how an element should look is not decided here, do not pick. Draw 3 variants (Visualizer mockups, or screenshots), ask the user with the ask tool, write the answer under Decisions.

## Design (blocked until the user picks a direction)
- **D1** done: direction C and switch variant 3 chosen (see Decisions in HANDOFF).
- **D2** [L] DONE (claude[1], claude[2], 2026-12-16). restyle. User: current design "stands out as if made to look unlike everything else", the Groove theme and the font look like a game ad. Target: a conventional modern app. Default system font (`Font::DEFAULT`, regular weight, no bundled font, body 13-14 px, no oversized titles), small radii (6-8 px), no brand gradients, one accent colour, light and dark following the system, translucency only subtle. Keep helper names in theme.rs so other tasks stay valid. Direction chosen by the user: C, soft like macOS (values under Decisions in HANDOFF).
- **D3** [M] animations (after D2). `iced::animation::Animation` plus a `window::frames()` subscription that runs only while something animates: slide of the segmented control, list rows appearing and leaving, eased progress bar, fading notices; hover fade only where cheap (styles are stateless, so it needs a hovered id in State). Subtle, up to 200 ms.

## Layout and window
- **U1** [S] window basics: minimum window size (about 860x560, `window::Settings::min_size`); the root fills the window and only the list and the editor scroll, never the whole page; every panel keeps rounded corners at any size, including the bottom bar. User saw it "like a website scrolled as a page". Check at the minimum and at 1180x780.
- **U2** [M] scrolling: smooth (eased) wheel scrolling in the list and the editor; scrollbar only visible while the cursor is over the pane or while dragging (fade). iced 0.14 scrolls instantly: check the scrollable source first (`scroll_by` driven by frames is one way). If it cannot be done without forking the widget, tell the user the options.
- **U10** [M] DONE (claude[4], 2026-12-16). window dragging on Wayland: some compositors give no title bar. (1) A header area (no buttons added) starts `window::drag` on press and maximises on double click. (2) Setting "draw window buttons in the app" (default off): `decorations: false` plus minimise/maximise/close and edge resizing (`window::drag_resize`). Check the iced 0.14 API names in the source. Wayland cannot be tested in the sandbox (Xvfb is X11): ask the user to test.

## Behaviour
- **U3** [S] settings must be reachable while yt-dlp is being installed or updated (now blocked by `state.updating` and `working()` in view.rs/mod.rs). Only the storage location control is disabled in that time, with a one-line note; the rest stays editable.
- **U4** [S] list buttons in the list panel: select all, deselect all, remove all (remove is disabled while a download runs).
- **U5** [S] new link: when a link resolves to an album or playlist, clear the current list first (not while a download runs); a single track is appended. Setting `clear_on_collection`, default on, in the settings screen (serde default, so old settings load).
- **U6** [S] button "get the track data again" in the editor: re-runs the detail lookup (`jobs::details` for YouTube, Spotify fetch for Spotify) and replaces title, artists, album, year, number, genre and cover with the source's; lyrics stay.
- **U7** [S] lyrics: show next to "Text" whether it is synced ("Synced (LRC)") or plain only ("Plain text, no timestamps"); the backend already has `Lyrics.synced`; for hand-edited text detect `[mm:ss.xx]` lines.

## Cover
- **U8** [M] DONE (claude[3], 2026-12-16). backend: `cover::prepare(data, crop)` with `Crop::{None, CenterSquare, Rect{x,y,w,h} normalised 0..1}`; today it takes `square: bool`. Keep behaviour, add tests.
- **U9** [L] crop UI (after U8): the user crops freely. Image with a movable and resizable rectangle (drag corners, edges, body), presets Square / Original / Free, live preview in the editor, applied when the file is written. The look of the handles is open: 3 variants, ask the user.

## Files
- **U11** [M] PCManFM shows no thumbnail for the downloaded files. Find out why: Opus (Ogg) stores the picture as METADATA_BLOCK_PICTURE, many thumbnailers read only ID3 (MP3), MP4 `covr` (M4A) or FLAC pictures; try `ffmpegthumbnailer`/tumbler in the sandbox (apt) on a file from each format; also ask the user which format they tried, whether MP3 files tagged by other programs show a cover, and which thumbnailer is installed. Fix what is in our hands (tag layout, extra `cover.jpg`, a setting) and write the finding in HANDOFF.

## Suggested split (each agent re-checks its own budget first)
- claude[1]: D1, then U3, U4, U5, U7; D2 if tokens remain after the user's pick.
- claude[2]: U1, U2, U6.
- claude[3]: U8, then U9 only with a full budget.
- claude[4]: U10, U11.
- D2, then D3: whoever is launched right after the user has chosen the direction and has the biggest budget.
