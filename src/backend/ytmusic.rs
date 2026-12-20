//! Pairs a YouTube Music song with its music video (the "clip") by a search
//! on YouTube Music. Its own answer for this (`counterpart` in `next`) is not
//! there for the user's pair, see R5 in docs/TASKS.md. Everything here is a
//! best guess: no match is a normal answer, and callers must treat a failure
//! as "no match".

use std::collections::HashSet;

use super::error::Result;
use super::matching::{search_tracks, section_url, tokens};
use super::tools::Tools;
use super::ytdlp::{CancelToken, TrackInfo};

const TITLE_WEIGHT: f64 = 0.5;
const ARTIST_WEIGHT: f64 = 0.2;
const DURATION_WEIGHT: f64 = 0.3;
/// A clip can open with an intro, so its length may be longer than the song's.
const NEAR_SECS: f64 = 3.0;
const FAR_SECS: f64 = 20.0;
const MIN_SCORE: f64 = 0.7;

/// A hit of the "videos" search that may be the clip of a song.
#[derive(Debug, Clone)]
pub struct ClipHit {
    pub clip: TrackInfo,
    score: f64,
}

impl ClipHit {
    /// Good enough to be called the clip of the song.
    pub fn likely(&self) -> bool {
        self.score >= MIN_SCORE
    }
}

/// The hits of the "videos" search for a song, the likeliest first. Weak hits
/// stay in the list: the user may still prefer one of them.
pub fn find_clips(tools: &Tools, song: &TrackInfo, cancel: &CancelToken) -> Result<Vec<ClipHit>> {
    let mut query = song.title.clone();
    for artist in &song.artists {
        query.push(' ');
        query.push_str(artist);
    }
    let hits = search_tracks(tools, &section_url(&query, "videos"), cancel)?;
    Ok(rank(song, hits))
}

fn rank(song: &TrackInfo, hits: Vec<TrackInfo>) -> Vec<ClipHit> {
    let mut ranked: Vec<ClipHit> = hits
        .into_iter()
        .filter(|hit| hit.id != song.id)
        .map(|clip| ClipHit {
            score: pair_score(song, &clip),
            clip,
        })
        .collect();
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    ranked
}

/// The song of a clip: the best hit of the "songs" search, if it is one.
pub fn find_song(
    tools: &Tools,
    clip: &TrackInfo,
    cancel: &CancelToken,
) -> Result<Option<TrackInfo>> {
    let hits = search_tracks(tools, &section_url(&clip.title, "songs"), cancel)?;
    Ok(best(hits, &clip.id, |hit| pair_score(hit, clip)))
}

fn best(
    hits: Vec<TrackInfo>,
    own_id: &str,
    score: impl Fn(&TrackInfo) -> f64,
) -> Option<TrackInfo> {
    let mut best: Option<(f64, TrackInfo)> = None;
    for hit in hits.into_iter().filter(|hit| hit.id != own_id) {
        let score = score(&hit);
        if score >= MIN_SCORE && best.as_ref().is_none_or(|(top, _)| score > *top) {
            best = Some((score, hit));
        }
    }
    best.map(|(_, hit)| hit)
}

/// 0.0 to 1.0: how well `clip` belongs to `song`. A clip is a plain video, so
/// its title carries the artists and often extras ("A - Song (live 2026)"):
/// the words of the song's title and artists must be found in it. Without
/// every word of the title, or with none of the artists, the score is 0.
fn pair_score(song: &TrackInfo, clip: &TrackInfo) -> f64 {
    let words: HashSet<String> = tokens(&clip.title).into_iter().collect();
    let title = tokens(&song.title);
    if title.is_empty() || !title.iter().all(|word| words.contains(word)) {
        return 0.0;
    }
    let artists = artist_share(&song.artists, &words);
    if artists == Some(0.0) {
        return 0.0;
    }
    TITLE_WEIGHT
        + ARTIST_WEIGHT * artists.unwrap_or(0.5)
        + DURATION_WEIGHT * duration_score(song.duration_secs, clip.duration_secs)
}

/// Share of the artists whose every word is in the clip's title; `None` when
/// the song names no artist.
fn artist_share(artists: &[String], words: &HashSet<String>) -> Option<f64> {
    let names: Vec<_> = artists
        .iter()
        .map(|artist| tokens(artist))
        .filter(|name| !name.is_empty())
        .collect();
    if names.is_empty() {
        return None;
    }
    let found = names
        .iter()
        .filter(|name| name.iter().all(|word| words.contains(word)))
        .count();
    Some(found as f64 / names.len() as f64)
}

/// An unknown length on either side neither confirms nor rules out the pair.
fn duration_score(a: Option<f64>, b: Option<f64>) -> f64 {
    let (Some(a), Some(b)) = (a, b) else {
        return 0.5;
    };
    ((FAR_SECS - (a - b).abs()) / (FAR_SECS - NEAR_SECS)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, title: &str, artists: &[&str], duration: Option<f64>) -> TrackInfo {
        TrackInfo {
            id: id.to_owned(),
            url: format!("https://music.youtube.com/watch?v={id}"),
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

    fn song() -> TrackInfo {
        track("song", "Татухи", &["5opka", "MellSher"], Some(160.0))
    }

    fn clip(title: &str, duration: Option<f64>) -> TrackInfo {
        track("clip", title, &[], duration)
    }

    #[test]
    fn hits_are_ranked_and_the_weak_ones_marked() {
        let hits = vec![
            track("far", "Другая песня", &[], Some(300.0)),
            track("near", "MellSher - Татухи", &[], Some(161.0)),
            track("song", "Татухи", &[], Some(160.0)),
        ];
        let ranked = rank(&song(), hits);
        let ids: Vec<_> = ranked.iter().map(|hit| hit.clip.id.as_str()).collect();
        assert_eq!(ids, ["near", "far"]);
        assert!(ranked[0].likely());
        assert!(!ranked[1].likely());
    }

    #[test]
    fn clip_with_extras_in_the_title_matches() {
        let score = pair_score(
            &song(),
            &clip("MellSher - Татухи (БАР-2, альбом 2026)", Some(160.0)),
        );
        assert!(score >= MIN_SCORE, "{score}");
    }

    #[test]
    fn every_word_of_the_title_is_needed() {
        assert_eq!(
            pair_score(&song(), &clip("MellSher - Разгром", Some(160.0))),
            0.0
        );
        let long = track("song", "Татухи Часть 2", &["MellSher"], Some(160.0));
        assert_eq!(
            pair_score(&long, &clip("MellSher - Татухи", Some(160.0))),
            0.0
        );
    }

    #[test]
    fn another_artist_with_the_same_title_does_not_match() {
        assert_eq!(
            pair_score(&song(), &clip("Someone Else - Татухи", Some(160.0))),
            0.0
        );
    }

    #[test]
    fn a_much_longer_clip_falls_below_the_limit() {
        let score = pair_score(&song(), &clip("MellSher - Татухи", Some(400.0)));
        assert!(score < MIN_SCORE, "{score}");
    }

    #[test]
    fn unknown_length_is_neutral_and_a_clip_intro_is_forgiven() {
        assert!(pair_score(&song(), &clip("MellSher - Татухи", None)) >= MIN_SCORE);
        assert!(pair_score(&song(), &clip("MellSher - Татухи", Some(170.0))) >= MIN_SCORE);
    }

    #[test]
    fn a_song_without_artists_is_checked_by_title_and_length_only() {
        let bare = track("song", "Татухи", &[], Some(160.0));
        assert!(pair_score(&bare, &clip("Татухи", Some(160.0))) >= MIN_SCORE);
        assert!(pair_score(&bare, &clip("Татухи", Some(400.0))) < MIN_SCORE);
    }

    #[test]
    fn best_takes_the_top_score_and_skips_the_own_id() {
        let hits = vec![
            track("clip", "MellSher - Татухи", &[], Some(160.0)),
            track("other", "MellSher - Татухи (live)", &[], Some(161.0)),
            track("far", "MellSher - Татухи", &[], Some(400.0)),
        ];
        let found = best(hits.clone(), "song", |hit| pair_score(&song(), hit));
        assert_eq!(found.map(|t| t.id), Some("clip".to_owned()));
        let found = best(hits, "clip", |hit| pair_score(&song(), hit));
        assert_eq!(found.map(|t| t.id), Some("other".to_owned()));
    }

    #[test]
    fn best_returns_none_when_nothing_is_close_enough() {
        let hits = vec![track("x", "Something Else", &[], Some(160.0))];
        assert!(best(hits, "song", |hit| pair_score(&song(), hit)).is_none());
    }
}
