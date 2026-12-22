# Agent instructions

Team: claude[1] (lead), claude[2], claude[3], claude[4]. One runs at a time.
Goal: README.md. State and tasks: docs/HANDOFF.md.

## Session start (also when the user says "continue" / "продолжай")
1. INFO file from the user gives TOKEN, REPO, AGENT (your number). A file attached in this session wins over /mnt/project/INFO.
2. If a clone exists: `git status` (commit leftovers first), then `git pull --rebase` (auth as below). Otherwise clone.
3. Read docs/HANDOFF.md; open other files only as needed.

```sh
INFO=/mnt/project/INFO   # or /mnt/user-data/uploads/INFO
export GH_TOKEN=$(grep '^TOKEN=' $INFO | cut -d= -f2 | tr -d '\r\n ')
H='!f() { echo username=x-access-token; echo password=$GH_TOKEN; }; f'
git -c credential.helper="$H" clone https://github.com/fantoooc-ai/YTM-Downloader repo
cd repo
git config user.name claude
git config user.email noreply@anthropic.com
```
The sandbox ignores repo-level credential.helper, so pull/push need it on the command line: `git -c credential.helper="$H" push`.
Env vars may not survive between shell calls: set GH_TOKEN and H again before pull/push.
Never commit INFO or the token, never print it, never put it in a remote URL. The repo is public: never commit what the user saved from his browser or terminal (HAR, cookies, `visitorData`, `next`/`browse` answers, his e-mail or paths); keep such files in `/tmp` and describe only their shape in the docs. History was rewritten on 2026-12-20 to remove his e-mail from 3 commits (all hashes changed, the tags too): clone fresh and never push an old clone.

## Commits
- Author `claude <noreply@anthropic.com>`, message starts with your mark, before the type and title: `<claude[2]> feat: link parser`.
- Unfinished work: `<claude[N]> wip: ...`.
- Push to main. Never force-push.

## Do not lose work (tokens can run out at any moment)
- Before a task: put it under "In progress" in HANDOFF (task + next step), commit, push.
- Commit and push after every small step, WIP included; update "next step" in the same commit.
- Push BEFORE replying. Anything important goes to HANDOFF first; keep the reply short.
- Save tokens: tail/grep build output, don't dump or re-read files, write notes in English.
- A task left "In progress" by another agent: check `git log`, continue it, don't redo it.

## Design questions
If the look of an element is not decided, do not pick it yourself: draw 3 variants (Visualizer mockups if you have them, else screenshots from scripts/gui-test.sh), ask the user with the ask tool, record the answer under Decisions. Style only through the helpers in src/ui/theme.rs. Task specs of the current round: docs/TASKS.md.

## Session end
Update HANDOFF (state, next agent, open questions), commit, push, then reply to the user in Russian: what's done, questions, which agent to run next.

## User rules
- Design decisions (UI, UX, behavior, engine, platforms): ask the user (ask tool if available, every question with an "Other" option). Record answers under "Decisions" and push right away.
- Unclear detail where a mistake is costly: ask.
- Code: match existing style; minimal diff; no unrequested features, refactors or dependencies; no invented APIs (check docs.rs / sources); comments only for non-obvious "why".
- Before a non-wip commit: `cargo fmt`, `cargo clippy`, `cargo test`.

## Sandbox (checked 2026-12-14)
```sh
apt-get update && apt-get install -y rustc-1.91 cargo-1.91 rustfmt-1.91 rust-1.91-clippy
export PATH=/usr/lib/rust-1.91/bin:$PATH
```
- iced 0.14.0 needs Rust 1.88, lofty 0.26.0 needs 1.89. ffmpeg is preinstalled.
- music.youtube.com, open.spotify.com, lrclib.net were unreachable: test parsers on fixtures; live tests are done by the user (or ask them to allow the domains in network settings).

## GUI check in the sandbox
`cargo build`, then `PRESET=1 scripts/gui-test.sh 'click 400 85; shot a'` (PRESET=1 skips the first-run screen, so button positions do not depend on its height) (see the header of the script). It uses a fake yt-dlp, so it covers the UI and the tag writing, not YouTube. There is no CPU renderer: install `mesa-vulkan-drivers libgl1-mesa-dri` for the virtual screen.

## Technical notes
- yt-dlp needs a JS runtime (Deno) plus yt-dlp-ejs for YouTube since 2025.11.12; official executables bundle ejs. https://github.com/yt-dlp/yt-dlp/issues/15012
- YouTube changes often break yt-dlp, so the app must be able to update it.
- Best audio without Premium: Opus (itag 251), AAC 128 (itag 140).
- LRCLIB (no key): GET https://lrclib.net/api/get?artist_name=&track_name=&album_name=&duration= returns syncedLyrics / plainLyrics; /api/search as fallback.
- Genius: the official API does not return lyrics text.
- Spotify: metadata only, never bypass DRM. No-account source is likely the unofficial embed page: verify before coding.
