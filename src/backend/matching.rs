use std::collections::HashSet;
use std::thread;

use super::error::{Error, Result};
use super::link::Kind;
use super::spotify::SpotifyTrack;
use super::tools::Tools;
use super::ytdlp::{CancelToken, Info, TrackInfo, fetch_info};

/// The best match plus up to five alternatives.
const MAX_CANDIDATES: usize = 6;

const TITLE_WEIGHT: f64 = 0.5;
const ARTIST_WEIGHT: f64 = 0.3;
const DURATION_WEIGHT: f64 = 0.2;
/// Within this many seconds the lengths count as equal; at `FAR_SECS` and
/// more they count as different tracks.
const NEAR_SECS: f64 = 2.0;
const FAR_SECS: f64 = 10.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub track: TrackInfo,
    /// 0.0 to 1.0, higher is closer to the Spotify track.
    pub score: f64,
}

/// Candidates sorted best first.
pub fn find(tools: &Tools, spotify: &SpotifyTrack, cancel: &CancelToken) -> Result<Vec<Candidate>> {
    let mut candidates: Vec<_> = search_tracks(tools, &search_url(spotify), cancel)?
        .into_iter()
        .map(|track| Candidate {
            score: score(spotify, &track),
            track,
        })
        .collect();
    // Stable sort: equal scores keep the search engine's order.
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
    Ok(candidates)
}

/// The hits of a search page in the order of the page. The search result list
/// of YouTube Music has no artists or length, so each hit is looked up with its
/// own yt-dlp call (in parallel). Hits that fail to load are skipped; the error
/// is returned only if none loaded.
pub fn search_tracks(tools: &Tools, url: &str, cancel: &CancelToken) -> Result<Vec<TrackInfo>> {
    let hits = match fetch_info(tools, url, Kind::Playlist, cancel)? {
        Info::Playlist { tracks, .. } => tracks,
        Info::Track(track) => vec![track],
    };
    let results = thread::scope(|scope| {
        let handles: Vec<_> = hits
            .iter()
            .take(MAX_CANDIDATES)
            .map(|hit| scope.spawn(|| fetch_info(tools, &hit.url, Kind::Track, cancel)))
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|e| std::panic::resume_unwind(e))
            })
            .collect::<Vec<_>>()
    });

    let mut found = Vec::new();
    let mut first_error = None;
    for result in results {
        match result {
            Ok(Info::Track(track)) => found.push(track),
            Ok(Info::Playlist { .. }) => {}
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => {
                first_error.get_or_insert(e);
            }
        }
    }
    if found.is_empty()
        && let Some(e) = first_error
    {
        return Err(e);
    }
    Ok(found)
}

fn search_url(spotify: &SpotifyTrack) -> String {
    let mut query = spotify.title.clone();
    for artist in &spotify.artists {
        query.push(' ');
        query.push_str(artist);
    }
    section_url(&query, "songs")
}

/// yt-dlp reads `#songs` as the "Songs" filter of the search page; `videos`
/// works the same way.
pub fn section_url(query: &str, section: &str) -> String {
    format!(
        "https://music.youtube.com/search?q={}#{section}",
        encode(query)
    )
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn score(spotify: &SpotifyTrack, candidate: &TrackInfo) -> f64 {
    TITLE_WEIGHT * title_score(&spotify.title, &candidate.title)
        + ARTIST_WEIGHT * artist_score(&spotify.artists, &candidate.artists)
        + DURATION_WEIGHT * duration_score(spotify.duration_secs, candidate.duration_secs)
}

pub(super) fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Share of shared words, so "Song (feat. X)" still comes close to "Song".
fn title_score(a: &str, b: &str) -> f64 {
    let a: HashSet<_> = tokens(a).into_iter().collect();
    let b: HashSet<_> = tokens(b).into_iter().collect();
    let union = a.union(&b).count();
    if union == 0 {
        return 0.0;
    }
    a.intersection(&b).count() as f64 / union as f64
}

/// Share of the Spotify artists that the candidate lists too.
fn artist_score(wanted: &[String], found: &[String]) -> f64 {
    if wanted.is_empty() {
        return 0.0;
    }
    let found: HashSet<_> = found.iter().map(|name| tokens(name)).collect();
    let hits = wanted
        .iter()
        .filter(|name| found.contains(&tokens(name)))
        .count();
    hits as f64 / wanted.len() as f64
}

/// An unknown length on either side scores in the middle: it neither
/// confirms nor rules out the candidate.
fn duration_score(a: Option<f64>, b: Option<f64>) -> f64 {
    let (Some(a), Some(b)) = (a, b) else {
        return 0.5;
    };
    let diff = (a - b).abs();
    ((FAR_SECS - diff) / (FAR_SECS - NEAR_SECS)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spotify() -> SpotifyTrack {
        SpotifyTrack {
            id: "0000000000000000000001".to_owned(),
            title: "Sample Song".to_owned(),
            artists: vec!["Test Artist".to_owned(), "Guest Artist".to_owned()],
            year: Some(2020),
            duration_secs: Some(143.0),
            cover: None,
        }
    }

    fn candidate(title: &str, artists: &[&str], duration: Option<f64>) -> TrackInfo {
        TrackInfo {
            id: title.to_owned(),
            url: format!("https://music.youtube.com/watch?v={title}"),
            title: title.to_owned(),
            artists: artists.iter().map(|a| (*a).to_owned()).collect(),
            album: None,
            year: None,
            track_number: None,
            genres: Vec::new(),
            duration_secs: duration,
            thumbnail: None,
        }
    }

    #[test]
    fn encodes_query() {
        assert_eq!(encode("Sample Song-1.x"), "Sample+Song-1.x");
        assert_eq!(encode("a&b=c#d"), "a%26b%3Dc%23d");
        assert_eq!(encode("Да"), "%D0%94%D0%B0");
    }

    #[test]
    fn search_url_has_title_artists_and_songs_filter() {
        assert_eq!(
            search_url(&spotify()),
            "https://music.youtube.com/search?q=Sample+Song+Test+Artist+Guest+Artist#songs"
        );
    }

    #[test]
    fn exact_match_scores_one() {
        let exact = candidate("sample song", &["Test Artist", "guest artist"], Some(144.0));
        assert!((score(&spotify(), &exact) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn title_ignores_case_and_punctuation() {
        assert_eq!(title_score("Давай, соврём!", "давай соврём"), 1.0);
        assert_eq!(title_score("", "!"), 0.0);
        assert!(title_score("Song (feat. X)", "Song") > 0.3);
    }

    #[test]
    fn duration_scale() {
        assert_eq!(duration_score(Some(100.0), Some(102.0)), 1.0);
        assert_eq!(duration_score(Some(100.0), Some(110.0)), 0.0);
        assert_eq!(duration_score(Some(100.0), Some(106.0)), 0.5);
        assert_eq!(duration_score(None, Some(100.0)), 0.5);
    }

    #[test]
    fn artists_count_by_share() {
        let wanted = spotify().artists;
        assert_eq!(artist_score(&wanted, &["Test Artist".to_owned()]), 0.5);
        assert_eq!(artist_score(&wanted, &[]), 0.0);
        assert_eq!(artist_score(&[], &["Test Artist".to_owned()]), 0.0);
    }

    #[test]
    fn right_version_beats_live_and_cover() {
        let wanted = spotify();
        let studio = candidate("Sample Song", &["Test Artist", "Guest Artist"], Some(143.0));
        let live = candidate(
            "Sample Song (Live)",
            &["Test Artist", "Guest Artist"],
            Some(190.0),
        );
        let cover = candidate("Sample Song", &["Someone Else"], Some(143.0));
        assert!(score(&wanted, &studio) > score(&wanted, &live));
        assert!(score(&wanted, &studio) > score(&wanted, &cover));
    }

    #[cfg(unix)]
    fn fake_tools(name: &str, script: &str) -> (Tools, std::path::PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let base =
            std::env::temp_dir().join(format!("ytm-downloader-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let tools = Tools::new(base.clone());
        let exe = tools.yt_dlp();
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, script).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        (tools, base)
    }

    #[cfg(unix)]
    #[test]
    fn find_ranks_and_skips_failed_lookups() {
        const SCRIPT: &str = r#"#!/bin/sh
for a; do last=$a; done
case "$last" in
  *search*) echo '{"_type":"playlist","entries":[
    {"id":"a","url":"https://music.youtube.com/watch?v=a","title":"x"},
    {"id":"c","url":"https://music.youtube.com/watch?v=c","title":"x"},
    {"id":"b","url":"https://music.youtube.com/watch?v=b","title":"x"}]}' ;;
  *v=a) echo '{"id":"a","webpage_url":"https://music.youtube.com/watch?v=a","track":"Sample Song (Live)","artists":["Test Artist","Guest Artist"],"duration":190}' ;;
  *v=b) echo '{"id":"b","webpage_url":"https://music.youtube.com/watch?v=b","track":"Sample Song","artists":["Test Artist","Guest Artist"],"duration":143}' ;;
  *) echo 'ERROR: unavailable' >&2; exit 1 ;;
esac
"#;
        let (tools, base) = fake_tools("match-ok", SCRIPT);
        let found = find(&tools, &spotify(), &CancelToken::default()).unwrap();
        std::fs::remove_dir_all(base).unwrap();
        let ids: Vec<_> = found.iter().map(|c| c.track.id.as_str()).collect();
        assert_eq!(ids, ["b", "a"]);
        assert!(found[0].score > found[1].score);
    }

    #[cfg(unix)]
    #[test]
    fn find_reports_error_when_no_lookup_works() {
        const SCRIPT: &str = r#"#!/bin/sh
for a; do last=$a; done
case "$last" in
  *search*) echo '{"_type":"playlist","entries":[{"id":"a","url":"https://music.youtube.com/watch?v=a","title":"x"}]}' ;;
  *) echo 'ERROR: unavailable' >&2; exit 1 ;;
esac
"#;
        let (tools, base) = fake_tools("match-fail", SCRIPT);
        let result = find(&tools, &spotify(), &CancelToken::default());
        std::fs::remove_dir_all(base).unwrap();
        assert!(matches!(result, Err(Error::Tool(ref m)) if m == "unavailable"));
    }

    #[test]
    #[ignore = "needs network, yt-dlp and access to music.youtube.com"]
    fn live_find() {
        let base = std::env::temp_dir().join("ytm-downloader-match-live");
        let tools = Tools::new(base);
        tools.ensure_yt_dlp(|_, _| {}).unwrap();
        tools.ensure_deno(|_, _| {}).unwrap();
        let track = SpotifyTrack {
            id: "37kQZZgCN03j8ibTu0kHrz".to_owned(),
            title: "Давай соврём".to_owned(),
            artists: vec!["MellSher".to_owned()],
            year: Some(2026),
            duration_secs: Some(143.0),
            cover: None,
        };
        let found = find(&tools, &track, &CancelToken::default()).unwrap();
        for c in &found {
            println!(
                "{:.2} {:?} {:?} {:?}",
                c.score, c.track.title, c.track.artists, c.track.duration_secs
            );
        }
        assert!(!found.is_empty());
    }
}
