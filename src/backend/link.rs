#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    YouTube,
    YouTubeMusic,
    Spotify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Track,
    Album,
    Playlist,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub source: Source,
    pub kind: Kind,
    pub id: String,
}

impl Link {
    /// The canonical address, which is what yt-dlp gets.
    pub fn url(&self) -> String {
        let id = &self.id;
        let host = match self.source {
            Source::YouTube => "www.youtube.com",
            Source::YouTubeMusic => "music.youtube.com",
            Source::Spotify => {
                let kind = match self.kind {
                    Kind::Track => "track",
                    Kind::Album => "album",
                    Kind::Playlist => "playlist",
                };
                return format!("https://open.spotify.com/{kind}/{id}");
            }
        };
        match self.kind {
            Kind::Track => format!("https://{host}/watch?v={id}"),
            _ if id.starts_with("MPREb_") => format!("https://{host}/browse/{id}"),
            _ => format!("https://{host}/playlist?list={id}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    Unsupported,
}

/// A `watch` link that also carries `list=` is a track: the user pasted the
/// video they were looking at, not the whole playlist.
pub fn parse(input: &str) -> Result<Link, ParseError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(ParseError::Empty);
    }
    if let Some(rest) = input.strip_prefix("spotify:") {
        return parse_spotify_uri(rest).ok_or(ParseError::Unsupported);
    }

    let rest = input.split_once("://").map_or(input, |(_, rest)| rest);
    let rest = rest.split_once('#').map_or(rest, |(before, _)| before);
    let (location, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = location.split_once('/').unwrap_or((location, ""));
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    match host.to_ascii_lowercase().as_str() {
        "youtu.be" => match segments.as_slice() {
            [id] if is_video_id(id) => Some(link(Source::YouTube, Kind::Track, id)),
            _ => None,
        },
        "youtube.com" | "www.youtube.com" | "m.youtube.com" => {
            parse_youtube(Source::YouTube, &segments, query)
        }
        "music.youtube.com" => parse_youtube(Source::YouTubeMusic, &segments, query),
        "open.spotify.com" => parse_spotify_path(&segments),
        _ => None,
    }
    .ok_or(ParseError::Unsupported)
}

fn parse_youtube(source: Source, segments: &[&str], query: &str) -> Option<Link> {
    match segments {
        ["watch"] => {
            let id = query_param(query, "v").filter(|id| is_video_id(id))?;
            Some(link(source, Kind::Track, id))
        }
        ["playlist"] => {
            let id = query_param(query, "list").filter(|id| is_id(id))?;
            // YouTube Music exposes an album as a playlist with this prefix.
            let kind = if id.starts_with("OLAK5uy_") {
                Kind::Album
            } else {
                Kind::Playlist
            };
            Some(link(source, kind, id))
        }
        ["browse", id]
            if source == Source::YouTubeMusic && id.starts_with("MPREb_") && is_id(id) =>
        {
            Some(link(source, Kind::Album, id))
        }
        _ => None,
    }
}

fn parse_spotify_path(segments: &[&str]) -> Option<Link> {
    // Links copied from a localized site start with e.g. `intl-de`.
    let segments = match segments {
        [first, rest @ ..] if first.starts_with("intl-") => rest,
        _ => segments,
    };
    match segments {
        [kind, id, ..] => spotify_link(kind, id),
        _ => None,
    }
}

fn parse_spotify_uri(rest: &str) -> Option<Link> {
    let (kind, id) = rest.split_once(':')?;
    spotify_link(kind, id)
}

fn spotify_link(kind: &str, id: &str) -> Option<Link> {
    let kind = match kind {
        "track" => Kind::Track,
        "album" => Kind::Album,
        "playlist" => Kind::Playlist,
        _ => return None,
    };
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(link(Source::Spotify, kind, id))
}

fn query_param<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
}

fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn is_video_id(id: &str) -> bool {
    id.len() == 11 && is_id(id)
}

fn link(source: Source, kind: Kind, id: &str) -> Link {
    Link {
        source,
        kind,
        id: id.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(input: &str, source: Source, kind: Kind, id: &str) {
        assert_eq!(parse(input), Ok(link(source, kind, id)), "{input}");
    }

    #[test]
    fn youtube_music_track() {
        ok(
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ&si=abc",
            Source::YouTubeMusic,
            Kind::Track,
            "dQw4w9WgXcQ",
        );
    }

    #[test]
    fn watch_with_list_is_a_track() {
        ok(
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RDAMVMdQw4w9WgXcQ",
            Source::YouTubeMusic,
            Kind::Track,
            "dQw4w9WgXcQ",
        );
    }

    #[test]
    fn youtube_track_variants() {
        for input in [
            "https://www.youtube.com/watch?feature=share&v=dQw4w9WgXcQ",
            "https://m.youtube.com/watch?v=dQw4w9WgXcQ#t=10",
            "https://youtu.be/dQw4w9WgXcQ?t=5",
            "  youtu.be/dQw4w9WgXcQ  ",
            "HTTPS://WWW.YOUTUBE.COM/watch?v=dQw4w9WgXcQ",
        ] {
            ok(input, Source::YouTube, Kind::Track, "dQw4w9WgXcQ");
        }
    }

    #[test]
    fn youtube_playlist_and_album() {
        ok(
            "https://www.youtube.com/playlist?list=PLabc_123-xyz",
            Source::YouTube,
            Kind::Playlist,
            "PLabc_123-xyz",
        );
        ok(
            "https://music.youtube.com/playlist?list=OLAK5uy_kAbCdEf",
            Source::YouTubeMusic,
            Kind::Album,
            "OLAK5uy_kAbCdEf",
        );
        ok(
            "https://music.youtube.com/browse/MPREb_AbCdEf123",
            Source::YouTubeMusic,
            Kind::Album,
            "MPREb_AbCdEf123",
        );
    }

    #[test]
    fn spotify_links() {
        ok(
            "https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC?si=1234",
            Source::Spotify,
            Kind::Track,
            "4uLU6hMCjMI75M1A2tKUQC",
        );
        ok(
            "https://open.spotify.com/intl-de/album/1DFixLWuPkv3KT3TnV35m3",
            Source::Spotify,
            Kind::Album,
            "1DFixLWuPkv3KT3TnV35m3",
        );
        ok(
            "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M",
            Source::Spotify,
            Kind::Playlist,
            "37i9dQZF1DXcBWIGoYBM5M",
        );
        ok(
            "spotify:track:4uLU6hMCjMI75M1A2tKUQC",
            Source::Spotify,
            Kind::Track,
            "4uLU6hMCjMI75M1A2tKUQC",
        );
    }

    #[test]
    fn empty_input() {
        assert_eq!(parse(""), Err(ParseError::Empty));
        assert_eq!(parse("  \n"), Err(ParseError::Empty));
    }

    #[test]
    fn unsupported_input() {
        for input in [
            "hello",
            "https://example.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch",
            "https://www.youtube.com/playlist?list=",
            "https://www.youtube.com/browse/MPREb_AbCdEf123",
            "https://youtu.be/",
            "https://open.spotify.com/artist/4uLU6hMCjMI75M1A2tKUQC",
            "https://open.spotify.com/track/",
            "https://open.spotify.com/track/bad-id",
            "spotify:artist:4uLU6hMCjMI75M1A2tKUQC",
            "spotify:track",
        ] {
            assert_eq!(parse(input), Err(ParseError::Unsupported), "{input}");
        }
    }
}
