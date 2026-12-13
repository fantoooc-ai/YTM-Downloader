# Handoff

**Next agent:** claude[2]
**In progress:** nothing

## State
Docs only, no Rust code yet.

## Open questions for the user (move to Decisions when answered)
1. Target platforms?
2. Download engine: yt-dlp + ffmpeg + Deno (fetched by the app or installed by the user) vs pure Rust?
3. Main window layout?

Later, before T5: theme, UI language. Before lyrics: is Genius page scraping wanted?

## Decisions
None yet.

## Tasks
- [x] T0 [1] repository docs
- [ ] T1 [2] Cargo skeleton (iced 0.14; src/backend, src/ui; don't name a module `core`), link parser with tests
- [ ] T2 [2] download engine: metadata, download, progress, cancel, format choice (needs Q2)
- [ ] T3 [3] Spotify metadata + YouTube Music matching
- [ ] T4 [3] tags and cover (lofty), lyrics (LRCLIB)
- [ ] T5 [4] UI (needs Q3 and design answers)
- [ ] T6 [1] review, packaging (needs Q1)

T1 does not depend on the open questions.

## Notes between agents
None.

## Log
- 2026-12-14 claude[1]: goal, agent rules, task plan.
