use std::fmt::Display;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use super::error::{Error, Result};
use super::link::Kind;
use super::ytdlp::TrackInfo;

const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq)]
pub struct SpotifyTrack {
    pub id: String,
    pub title: String,
    /// In an album or playlist row this is the page's display text split at
    /// ", ", and a long list ends in a localized "and N more": call
    /// `fetch_track` for the real list.
    pub artists: Vec<String>,
    /// Missing in album rows.
    pub year: Option<u32>,
    pub duration_secs: Option<f64>,
    /// Missing in album rows.
    pub cover: Option<String>,
}

impl SpotifyTrack {
    /// Spotify's tags replace the YouTube ones; fields Spotify lacks stay.
    pub fn apply_to(&self, track: &mut TrackInfo) {
        track.title.clone_from(&self.title);
        track.artists.clone_from(&self.artists);
        if self.year.is_some() {
            track.year = self.year;
        }
        if self.cover.is_some() {
            track.thumbnail.clone_from(&self.cover);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Collection {
    pub title: String,
    pub cover: Option<String>,
    pub tracks: Vec<SpotifyTrack>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Embed {
    Track(SpotifyTrack),
    Collection(Collection),
}

#[derive(Deserialize)]
struct Entity {
    id: Option<String>,
    title: Option<String>,
    #[serde(default)]
    artists: Vec<Artist>,
    #[serde(rename = "releaseDate")]
    release_date: Option<ReleaseDate>,
    duration: Option<u64>,
    #[serde(rename = "trackList")]
    track_list: Option<Vec<Row>>,
    #[serde(rename = "visualIdentity")]
    visual_identity: Option<VisualIdentity>,
}

#[derive(Deserialize)]
struct Artist {
    name: String,
}

#[derive(Deserialize)]
struct ReleaseDate {
    #[serde(rename = "isoString")]
    iso_string: String,
}

#[derive(Deserialize)]
struct VisualIdentity {
    #[serde(default)]
    image: Vec<Image>,
}

#[derive(Deserialize)]
struct Image {
    url: String,
    #[serde(rename = "maxWidth")]
    max_width: Option<u32>,
}

#[derive(Deserialize)]
struct Row {
    uri: String,
    title: String,
    subtitle: Option<String>,
    duration: Option<u64>,
}

impl Row {
    /// Rows that are not tracks (e.g. podcast episodes in a playlist) give `None`.
    fn into_track(self) -> Option<SpotifyTrack> {
        let id = self.uri.strip_prefix("spotify:track:")?.to_owned();
        Some(SpotifyTrack {
            id,
            title: self.title,
            artists: self
                .subtitle
                .map(|s| s.split(", ").map(str::to_owned).collect())
                .unwrap_or_default(),
            year: None,
            duration_secs: secs(self.duration),
            cover: None,
        })
    }
}

fn secs(ms: Option<u64>) -> Option<f64> {
    ms.filter(|&ms| ms > 0).map(|ms| ms as f64 / 1000.0)
}

fn unexpected(e: impl Display) -> Error {
    Error::Tool(format!("unexpected Spotify page: {e}"))
}

/// The embed page is Next.js: all data sits in one `__NEXT_DATA__` JSON block.
fn next_data(html: &str) -> Result<&str> {
    let id = html
        .find(r#"id="__NEXT_DATA__""#)
        .ok_or_else(|| unexpected("no data block"))?;
    let start = id
        + html[id..]
            .find('>')
            .ok_or_else(|| unexpected("no data block"))?
        + 1;
    let len = html[start..]
        .find("</script>")
        .ok_or_else(|| unexpected("unterminated data block"))?;
    Ok(&html[start..start + len])
}

pub fn parse_embed(html: &str) -> Result<Embed> {
    let value: Value = serde_json::from_str(next_data(html)?).map_err(unexpected)?;
    let entity = value
        .pointer("/props/pageProps/state/data/entity")
        .ok_or_else(|| unexpected("no entity"))?;
    let entity = Entity::deserialize(entity).map_err(unexpected)?;

    let title = entity.title.ok_or_else(|| unexpected("no title"))?;
    let cover = entity.visual_identity.and_then(|v| {
        v.image
            .into_iter()
            .max_by_key(|image| image.max_width)
            .map(|image| image.url)
    });
    if let Some(rows) = entity.track_list {
        return Ok(Embed::Collection(Collection {
            title,
            cover,
            tracks: rows.into_iter().filter_map(Row::into_track).collect(),
        }));
    }
    Ok(Embed::Track(SpotifyTrack {
        id: entity.id.ok_or_else(|| unexpected("no id"))?,
        title,
        artists: entity.artists.into_iter().map(|a| a.name).collect(),
        year: entity
            .release_date
            .and_then(|d| d.iso_string.get(..4)?.parse().ok()),
        duration_secs: secs(entity.duration),
        cover,
    }))
}

pub fn fetch(kind: Kind, id: &str) -> Result<Embed> {
    let path = match kind {
        Kind::Track => "track",
        Kind::Album => "album",
        Kind::Playlist => "playlist",
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build()
        .into();
    let mut response = agent
        .get(format!("https://open.spotify.com/embed/{path}/{id}"))
        .header("Accept-Language", "en")
        .call()?;
    parse_embed(&response.body_mut().read_to_string()?)
}

pub fn fetch_track(id: &str) -> Result<SpotifyTrack> {
    match fetch(Kind::Track, id)? {
        Embed::Track(track) => Ok(track),
        Embed::Collection(_) => Err(unexpected("expected a track")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACK: &str = include_str!("fixtures/spotify_track.html");
    const ALBUM: &str = include_str!("fixtures/spotify_album.html");

    #[test]
    fn parses_track() {
        let Embed::Track(track) = parse_embed(TRACK).unwrap() else {
            panic!("expected a track");
        };
        assert_eq!(track.id, "0000000000000000000001");
        assert_eq!(track.title, "Sample Song");
        assert_eq!(track.artists, ["Test Artist", "Guest Artist"]);
        assert_eq!(track.year, Some(2020));
        assert_eq!(track.duration_secs, Some(143.0));
        assert_eq!(track.cover.as_deref(), Some("https://img.example/640"));
    }

    #[test]
    fn parses_album_and_skips_non_tracks() {
        let Embed::Collection(album) = parse_embed(ALBUM).unwrap() else {
            panic!("expected a collection");
        };
        assert_eq!(album.title, "Sample Album");
        assert_eq!(album.cover.as_deref(), Some("https://img.example/640"));
        assert_eq!(album.tracks.len(), 2);
        assert_eq!(album.tracks[0].id, "0000000000000000000011");
        assert_eq!(album.tracks[0].duration_secs, Some(152.47));
        assert_eq!(album.tracks[1].artists, ["Test Artist", "Guest Artist"]);
        assert_eq!(album.tracks[1].year, None);
    }

    #[test]
    fn rejects_pages_without_data() {
        assert!(parse_embed("<html></html>").is_err());
        let broken = r#"<script id="__NEXT_DATA__" type="application/json">{"props":</script>"#;
        assert!(parse_embed(broken).is_err());
        let no_entity = r#"<script id="__NEXT_DATA__" type="application/json">{}</script>"#;
        assert!(parse_embed(no_entity).is_err());
    }

    #[test]
    fn apply_keeps_fields_spotify_lacks() {
        let Embed::Collection(album) = parse_embed(ALBUM).unwrap() else {
            panic!("expected a collection");
        };
        let mut track = TrackInfo {
            id: "yt".to_owned(),
            url: "https://music.youtube.com/watch?v=yt".to_owned(),
            title: "Old".to_owned(),
            artists: vec!["Old Artist".to_owned()],
            album: Some("Old Album".to_owned()),
            year: Some(1999),
            track_number: Some(3),
            genres: Vec::new(),
            duration_secs: Some(150.0),
            thumbnail: Some("https://yt.example/thumb".to_owned()),
        };
        album.tracks[1].apply_to(&mut track);
        assert_eq!(track.title, "Second Song");
        assert_eq!(track.artists, ["Test Artist", "Guest Artist"]);
        assert_eq!(track.year, Some(1999));
        assert_eq!(track.thumbnail.as_deref(), Some("https://yt.example/thumb"));
        assert_eq!(track.album.as_deref(), Some("Old Album"));
    }

    #[test]
    fn zero_duration_means_unknown() {
        assert_eq!(secs(Some(0)), None);
        assert_eq!(secs(None), None);
    }

    #[test]
    #[ignore = "needs network access to open.spotify.com"]
    fn live_fetch() {
        let track = fetch_track("37kQZZgCN03j8ibTu0kHrz").unwrap();
        assert!(!track.title.is_empty() && !track.artists.is_empty());
        let Embed::Collection(album) = fetch(Kind::Album, "3PEEGLQiXix9j5For4SyPm").unwrap() else {
            panic!("expected a collection");
        };
        assert!(!album.tracks.is_empty());
    }
}
