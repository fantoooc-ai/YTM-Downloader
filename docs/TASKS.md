# Round 2 tasks (user feedback of 2026-12-15)

Rules for every task: claim it in HANDOFF ("In progress") and push before starting; push after each step; style only through helpers in `src/ui/theme.rs` (no inline colours or radii); every string in RU and EN in `strings.rs`; GUI check with `scripts/gui-test.sh` (pick lists near the bottom open upwards); `cargo fmt`, `clippy`, `cargo test` before the final commit.
Size guess (tokens an agent needs, rough): S ~30k, M ~70k, L ~150k. Start a task only if you have about double. A task you cannot finish: don't start it, leave it unclaimed.
Design rule: if how an element should look is not decided here, do not pick. Draw 3 variants (Visualizer mockups, or screenshots), ask the user with the ask tool, write the answer under Decisions.

## Design (blocked until the user picks a direction)
- **D1** done: direction C and switch variant 3 chosen (see Decisions in HANDOFF).
- **D2** [L] DONE (claude[1], claude[2], 2026-12-16). restyle. User: current design "stands out as if made to look unlike everything else", the Groove theme and the font look like a game ad. Target: a conventional modern app. Default system font (`Font::DEFAULT`, regular weight, no bundled font, body 13-14 px, no oversized titles), small radii (6-8 px), no brand gradients, one accent colour, light and dark following the system, translucency only subtle. Keep helper names in theme.rs so other tasks stay valid. Direction chosen by the user: C, soft like macOS (values under Decisions in HANDOFF).
- **D3** [M] DONE (claude[1], 2026-12-18; claude[4] did the notices and appearing rows). animations (after D2). `iced::animation::Animation` plus a `window::frames()` subscription that runs only while something animates: slide of the segmented control, list rows appearing and leaving, eased progress bar, fading notices; hover fade only where cheap (styles are stateless, so it needs a hovered id in State). Subtle, up to 200 ms.

## Layout and window
- **U1** [S] window basics: minimum window size (about 860x560, `window::Settings::min_size`); the root fills the window and only the list and the editor scroll, never the whole page; every panel keeps rounded corners at any size, including the bottom bar. User saw it "like a website scrolled as a page". Check at the minimum and at 1180x780.
- **U2** [M] DONE (claude[2], 2026-12-16). scrolling: smooth (eased) wheel scrolling in the list and the editor; scrollbar only visible while the cursor is over the pane or while dragging (fade). iced 0.14 scrolls instantly: check the scrollable source first (`scroll_by` driven by frames is one way). If it cannot be done without forking the widget, tell the user the options.
- **U10** [M] DONE (claude[4], 2026-12-16). window dragging on Wayland: some compositors give no title bar. (1) A header area (no buttons added) starts `window::drag` on press and maximises on double click. (2) Setting "draw window buttons in the app" (default off): `decorations: false` plus minimise/maximise/close and edge resizing (`window::drag_resize`). Check the iced 0.14 API names in the source. Wayland cannot be tested in the sandbox (Xvfb is X11): ask the user to test.

## Behaviour
- **U3** [S] settings must be reachable while yt-dlp is being installed or updated (now blocked by `state.updating` and `working()` in view.rs/mod.rs). Only the storage location control is disabled in that time, with a one-line note; the rest stays editable.
- **U4** [S] list buttons in the list panel: select all, deselect all, remove all (remove is disabled while a download runs).
- **U5** [S] new link: when a link resolves to an album or playlist, clear the current list first (not while a download runs); a single track is appended. Setting `clear_on_collection`, default on, in the settings screen (serde default, so old settings load).
- **U6** [S] DONE (claude[2], 2026-12-16). button "get the track data again" in the editor: re-runs the detail lookup (`jobs::details` for YouTube, Spotify fetch for Spotify) and replaces title, artists, album, year, number, genre and cover with the source's; lyrics stay.
- **U7** [S] lyrics: show next to "Text" whether it is synced ("Synced (LRC)") or plain only ("Plain text, no timestamps"); the backend already has `Lyrics.synced`; for hand-edited text detect `[mm:ss.xx]` lines.

## Cover
- **U8** [M] DONE (claude[3], 2026-12-16). backend: `cover::prepare(data, crop)` with `Crop::{None, CenterSquare, Rect{x,y,w,h} normalised 0..1}`; today it takes `square: bool`. Keep behaviour, add tests.
- **U9** [L] DONE (claude[3], 2026-12-18). crop UI (after U8): the user crops freely. Image with a movable and resizable rectangle (drag corners, edges, body), presets Square / Original / Free, live preview in the editor, applied when the file is written. The look of the handles is open: 3 variants, ask the user.


## Suggested split (each agent re-checks its own budget first)
- claude[1]: D1, then U3, U4, U5, U7; D2 if tokens remain after the user's pick.
- claude[2]: U1, U2, U6.
- claude[3]: U8, then U9 only with a full budget.
- claude[4]: U10 (done). U11 (PCManFM thumbnails) was dropped by the user.
- D2, then D3: whoever is launched right after the user has chosen the direction and has the biggest budget.


# Round 3 tasks (user feedback of 2026-12-18, 6 points)

Same rules as round 2 (claim in HANDOFF and push first, strings in RU and EN, theme helpers only, fmt/clippy/test before the last commit). Sizes use the round 2 scale (S ~30k, M ~70k, L ~150k tokens; start only with about double). The old L task "cover source" is cut in two M tasks (R5a backend, R5b UI) so no agent has to carry it alone.

- **R1** [S] list scrollbar over the remove buttons. The list scrollbar floats on top of the x buttons of the rows (`list` in view.rs, `theme::scroll`). iced_widget 0.14.2 has `Scrollable::spacing(px)`: it embeds the bar (takes layout space, always laid out; our scroller is transparent while idle, so nothing new is drawn). Or pad the rows on the right. Take the smaller visual change. Check at 860x560 with an album link (enough rows to scroll); look at the editor pane too.
- **R2** [M] DONE (claude[4], 2026-12-18). download of an already downloaded track asks first. Decided by the user (2026-12-18): "already downloaded" means only a track marked `Status::Done` in this session's list (a Done item is unchecked by `Message::Finished`, so it counts when the user checks it again); no file lookup on disk. When `Message::Download` finds checked Done items and the setting says Ask, show a confirm window over the app (same scrim and no-close-outside as the crop window): the track names, buttons Skip / Download again, a checkbox "Do not ask next time" (off by default). Skip leaves the Done tracks out and downloads the rest (nothing starts if only Done tracks were checked); Download again queues all. New setting `redownload: Redownload {Ask, Again, Skip}` (serde default Ask) as a sliding-thumb switch on the settings screen; a ticked box stores the pressed button (Download again -> Again, Skip -> Skip). With Skip in force, skipped tracks give a one-line notice. A download that goes ahead keeps today's behaviour: the new file gets ` (2)` (`tags::rename`). The user said "Cancel", the label "Skip" is the implementer's choice because Cancel also skips only the Done tracks: tell the user.
- **R3** [M] move the window by any empty area (Linux only; Hyprland and other compositors without a title bar). `mouse_area` in iced_widget 0.14.2 returns early when `shell.is_event_captured()`, so one `mouse_area(root).on_press(Message::DragWindow)` fires only where no widget took the press (buttons, checkboxes, inputs, pick lists, scrollbars). Check that `Cropper` (crop.rs) and `text_editor` capture their presses, and that a drag inside a text field still selects text. Setting `drag_anywhere` (serde default true on Linux: assumption, tell the user), checkbox on the settings screen only under `cfg!(target_os = "linux")`; on Windows and macOS neither the setting nor the behaviour. Keep the header's `draggable` (double click maximises). Not testable here (Xvfb has no compositor): ask the user to try it on Hyprland.
- **R4** [S] list rows: the select checkbox and the x button as tall as the track button of the row, and the rows a bit lower. A `row` that shrinks in height gives `height(Fill)` children the height of its tallest child, so `.height(Fill)` plus centred content on both should do; then reduce `THUMB` and the track button padding by about 15-20% (pick the numbers, show a screenshot, the user judges). `collapse` and `appear` must keep working (leave a removed row, add a row).
- **R5a** [M] backend: cover sources. Blocked until the user sends saved `yt-dlp -J --no-playlist "<link>"` output for about three tracks (a song with a music video, an auto-generated "Topic" track, an album track), since the sandbox cannot reach YouTube. Today only `thumbnail` is read (ytdlp.rs); parse `thumbnails` too. Give `Info`/`TrackInfo` a `CoverChoices { album, track, video }`, each an optional URL and the picture size if known: album = the square album art (YouTube Music: the square googleusercontent entry if present; Spotify: the cover of `SpotifyTrack`), track = what is used today, video = the `maxresdefault` frame only if it exists and is larger than the others (`cover::fetch` already knows the size fallbacks and the 4:3 black bars). Never invent URL patterns: take them from the fixture. Tests on the fixtures (made-up or neutral data only).
- **R5b** [M] UI: after R5a. In the editor next to the `Crop...` button, a sliding-thumb switch (`segmented()`, as decided for 2-4 way choices) with the sources that exist (2-way when one is missing, none when there is one). `Item.cover_source`; a change fetches the picture again (`jobs`), keeps the crop only if the picture size is the same (`Item::set_cover` already does this), updates the list and editor previews, and the chosen source is what the file gets (`jobs.rs` where `request.track.thumbnail` is read today). Default source: the track preview (as today).
- **R6** [S] settings button as an icon. The settings (gear) outline icon already exists in `src/ui/icons.rs` (storage switch): reuse it in a square button of the same height as its neighbours in the second header row (`theme::ghost` or `theme::glass`), with a tooltip holding the old label (`iced::widget::tooltip`; keep `Text::Settings` for it).

## Open
- none (R2 and R5 answered 2026-12-18, see Decisions in HANDOFF). R5b default cover source: the track preview, as today.

## Split (one agent at a time; each re-checks its own budget first)
- claude[2]: R1, R4, R6 (3 x S, about 90k, same file region, quick visible wins). Do these first.
- claude[3]: R3 (M). Smallest load: claude[3] ran short before.
- claude[4]: R2 (M), answered; claude[4] started it on 2026-12-18 right after the planning session.
- claude[1]: R5a, then R5b (2 x M). If claude[1] has less than about 140k, it does R5a only and R5b goes to the first agent that has that much left after its own tasks.
- Order: R1, R4, R6 -> R3 and R2 (independent) -> R5a -> R5b. R2 and R3 both touch the root view and `update` in mod.rs: do not overlap them.
