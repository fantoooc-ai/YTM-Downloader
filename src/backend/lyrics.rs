use std::collections::HashSet;
use std::time::Duration;

use serde::Deserialize;

use super::error::{Error, Result};
use super::ytdlp::TrackInfo;

const TIMEOUT: Duration = Duration::from_secs(20);
/// LRCLIB asks clients to identify themselves.
pub(super) const USER_AGENT: &str = concat!(
    "YTM-Downloader/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/fantoooc-ai/YTM-Downloader)"
);
/// Timed lyrics of a version whose length differs more would drift.
const SYNC_TOLERANCE_SECS: f64 = 3.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lyrics {
    /// Plain text, or LRC when `synced`.
    pub text: String,
    pub synced: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    track_name: Option<String>,
    duration: Option<f64>,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

impl Record {
    fn synced(self) -> Option<Lyrics> {
        non_empty(self.synced_lyrics).map(|text| Lyrics { text, synced: true })
    }

    fn plain(self) -> Option<Lyrics> {
        non_empty(self.plain_lyrics).map(|text| Lyrics {
            text,
            synced: false,
        })
    }

    fn best(mut self) -> Option<Lyrics> {
        match non_empty(self.synced_lyrics.take()) {
            Some(text) => Some(Lyrics { text, synced: true }),
            None => self.plain(),
        }
    }
}

fn non_empty(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.trim().is_empty())
}

/// The title without what one site adds and another does not: "(feat. X)",
/// "[Official Video]", " - 2011 Remaster".
pub(super) fn core_title(title: &str) -> String {
    let title = match title.rsplit_once(" - ") {
        Some((head, tail)) if tail.to_lowercase().contains("remaster") => head,
        _ => title,
    };
    let mut depth = 0u32;
    let mut core = String::new();
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if depth == 0 => core.push(c),
            _ => {}
        }
    }
    let core = core.trim();
    if core.is_empty() {
        title.to_owned()
    } else {
        core.to_owned()
    }
}

pub(super) fn words(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

pub(super) fn same_title(a: &str, b: &str) -> bool {
    let a = words(&core_title(a));
    !a.is_empty() && a == words(&core_title(b))
}

/// LRCLIB lyrics for the track; `None` if it has none (or is instrumental).
/// Without artists nothing is searched: a title alone finds other songs.
pub fn fetch(track: &TrackInfo) -> Result<Option<Lyrics>> {
    let Some(first_artist) = track.artists.first() else {
        return Ok(None);
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent(USER_AGENT)
        .build()
        .into();

    let mut exact = agent
        .get("https://lrclib.net/api/get")
        .query("track_name", &track.title)
        .query("artist_name", track.artists.join(", "));
    if let Some(album) = &track.album {
        exact = exact.query("album_name", album);
    }
    // The API rejects lengths outside this range.
    if let Some(secs) = track.duration_secs.filter(|s| (1.0..=3600.0).contains(s)) {
        exact = exact.query("duration", secs.to_string());
    }
    match exact.call() {
        Ok(mut response) => {
            let record: Record = parse(&response.body_mut().read_to_string()?)?;
            if let Some(lyrics) = record.best() {
                return Ok(Some(lyrics));
            }
        }
        Err(ureq::Error::StatusCode(404)) => {}
        Err(e) => return Err(e.into()),
    }

    let mut response = agent
        .get("https://lrclib.net/api/search")
        .query("track_name", core_title(&track.title))
        .query("artist_name", first_artist)
        .call()?;
    let records = parse(&response.body_mut().read_to_string()?)?;
    Ok(pick(records, track))
}

fn parse<T: serde::de::DeserializeOwned>(json: &str) -> Result<T> {
    serde_json::from_str(json).map_err(|e| Error::Tool(format!("unexpected LRCLIB answer: {e}")))
}

/// Timed lyrics only from a version of the same length, else any plain text.
fn pick(records: Vec<Record>, track: &TrackInfo) -> Option<Lyrics> {
    let mut fallback = None;
    for record in records {
        if !record
            .track_name
            .as_deref()
            .is_some_and(|name| same_title(name, &track.title))
        {
            continue;
        }
        let same_length = match (record.duration, track.duration_secs) {
            (Some(a), Some(b)) => (a - b).abs() <= SYNC_TOLERANCE_SECS,
            _ => true,
        };
        if same_length && non_empty(record.synced_lyrics.clone()).is_some() {
            return record.synced();
        }
        fallback = fallback.or_else(|| record.plain());
    }
    fallback
}

/// LRC lines start with a timestamp like `[01:23.45]`; tags like `[ar:Name]` do not count.
pub fn looks_synced(text: &str) -> bool {
    text.lines().any(|line| {
        let Some(rest) = line.trim_start().strip_prefix('[') else {
            return false;
        };
        let Some((tag, _)) = rest.split_once(']') else {
            return false;
        };
        let Some((minutes, seconds)) = tag.split_once(':') else {
            return false;
        };
        !minutes.is_empty()
            && minutes.bytes().all(|b| b.is_ascii_digit())
            && !seconds.is_empty()
            && seconds.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synced_text_is_recognised() {
        assert!(looks_synced(
            "[ar:Someone]\n[00:12.50] first line\n[00:15.00] next"
        ));
        assert!(looks_synced("  [1:02.3]x"));
        assert!(!looks_synced("[ar:Someone]\nplain line\n[Chorus]\nanother"));
        assert!(!looks_synced("12:30 is a time, [not a stamp]"));
        assert!(!looks_synced(""));
    }

    fn track() -> TrackInfo {
        TrackInfo {
            id: "yt".to_owned(),
            url: "https://music.youtube.com/watch?v=yt".to_owned(),
            title: "Sample Song (feat. Guest)".to_owned(),
            artists: vec!["Test Artist".to_owned()],
            album: None,
            year: None,
            track_number: None,
            genres: Vec::new(),
            duration_secs: Some(143.0),
            thumbnail: None,
        }
    }

    fn records(json: &str) -> Vec<Record> {
        parse(json).unwrap()
    }

    #[test]
    fn prefers_timed_lyrics_of_the_same_length() {
        let found = records(
            r#"[
            {"trackName":"Sample Song","duration":200,"syncedLyrics":"[00:01.00] long","plainLyrics":"long"},
            {"trackName":"Sample Song","duration":143,"plainLyrics":"plain"},
            {"trackName":"sample song","duration":144,"syncedLyrics":"[00:01.00] right"}
        ]"#,
        );
        assert_eq!(
            pick(found, &track()),
            Some(Lyrics {
                text: "[00:01.00] right".to_owned(),
                synced: true
            })
        );
    }

    #[test]
    fn another_length_gives_plain_text_only() {
        let found = records(
            r#"[
            {"trackName":"Sample Song Part 2","duration":143,"syncedLyrics":"[00:01.00] wrong"},
            {"trackName":"Sample Song","duration":200,"syncedLyrics":"[00:01.00] a","plainLyrics":"a"}
        ]"#,
        );
        assert_eq!(
            pick(found, &track()),
            Some(Lyrics {
                text: "a".to_owned(),
                synced: false
            })
        );
    }

    #[test]
    fn instrumental_has_no_lyrics() {
        let found = records(
            r#"[{"trackName":"Sample Song","instrumental":true,"plainLyrics":null,"syncedLyrics":null}]"#,
        );
        assert_eq!(pick(found, &track()), None);
    }

    #[test]
    fn titles_compare_without_additions() {
        assert!(same_title("Song (Official Video) [HD]", "song"));
        assert!(same_title("Song - 2011 Remaster", "Song"));
        assert!(same_title("Песня (Song)", "Песня"));
        assert!(!same_title("Song Part 2", "Song"));
        assert_eq!(core_title("(Intro)"), "(Intro)");
    }

    #[test]
    #[ignore = "needs network access to lrclib.net"]
    fn live_fetch() {
        let mut track = track();
        track.title = "Bohemian Rhapsody".to_owned();
        track.artists = vec!["Queen".to_owned()];
        track.duration_secs = Some(354.0);
        assert!(fetch(&track).unwrap().is_some());
    }
}
