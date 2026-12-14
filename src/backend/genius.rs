//! Genius has no lyrics API: the text is scraped from the song page, so any
//! site change breaks this module and nothing else.

use std::time::Duration;

use serde::Deserialize;

use super::error::{Error, Result};
use super::lyrics::{Lyrics, USER_AGENT, core_title, same_title, words};
use super::ytdlp::TrackInfo;

const TIMEOUT: Duration = Duration::from_secs(20);
const CONTAINER: &str = r#"data-lyrics-container="true""#;

#[derive(Deserialize)]
struct Search {
    response: Response,
}

#[derive(Deserialize)]
struct Response {
    sections: Vec<Section>,
}

#[derive(Deserialize)]
struct Section {
    hits: Vec<Hit>,
}

#[derive(Deserialize)]
struct Hit {
    result: Song,
}

#[derive(Deserialize)]
struct Song {
    title: String,
    url: String,
    primary_artist: Artist,
}

#[derive(Deserialize)]
struct Artist {
    name: String,
}

/// Plain lyrics from Genius; `None` if no song with this title and artist has
/// any.
pub fn fetch(track: &TrackInfo) -> Result<Option<Lyrics>> {
    let Some(first_artist) = track.artists.first() else {
        return Ok(None);
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent(USER_AGENT)
        .build()
        .into();
    let query = format!("{first_artist} {}", core_title(&track.title));
    let mut response = agent
        .get("https://genius.com/api/search/song")
        .query("q", query)
        .call()?;
    let Some(url) = find_song(&response.body_mut().read_to_string()?, track)? else {
        return Ok(None);
    };
    let mut page = agent.get(url).call()?;
    let text = parse_lyrics(&page.body_mut().read_to_string()?);
    Ok(text.map(|text| Lyrics {
        text,
        synced: false,
    }))
}

fn find_song(json: &str, track: &TrackInfo) -> Result<Option<String>> {
    let search: Search = serde_json::from_str(json)
        .map_err(|e| Error::Tool(format!("unexpected Genius answer: {e}")))?;
    Ok(search
        .response
        .sections
        .into_iter()
        .flat_map(|section| section.hits)
        .map(|hit| hit.result)
        .find(|song| {
            // Genius writes e.g. "Name (Romanized)", so extra words are fine.
            let found = words(&song.primary_artist.name);
            same_title(&song.title, &track.title)
                && track.artists.iter().any(|artist| {
                    let wanted = words(artist);
                    !wanted.is_empty() && wanted.is_subset(&found)
                })
        })
        .map(|song| song.url))
}

/// The text of every lyrics container of a song page.
fn parse_lyrics(html: &str) -> Option<String> {
    let mut text = String::new();
    let mut rest = html;
    while let Some(at) = rest.find(CONTAINER) {
        // Scripts may mention the attribute too: only a `<div ..>` counts.
        let start = rest[..at].rfind('<').filter(|&start| {
            rest[start..].starts_with("<div")
                && tag_end(&rest[start..]).is_some_and(|end| start + end > at)
        });
        rest = match start {
            Some(start) => read_element(&rest[start..], &mut text),
            None => &rest[at + CONTAINER.len()..],
        };
        text.push('\n');
    }

    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim) {
        if !line.is_empty() || lines.last().is_some_and(|last| !last.is_empty()) {
            lines.push(line);
        }
    }
    let text = lines.join("\n").trim_end().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Appends the text of the element that `html` starts with and returns what
/// follows the element.
fn read_element<'a>(mut html: &'a str, out: &mut String) -> &'a str {
    let mut depth = 0u32;
    // Depth of the element being left out (headers, ads).
    let mut skipped: Option<u32> = None;
    while let Some(open) = html.find('<') {
        if skipped.is_none() {
            push_decoded(&html[..open], out);
        }
        html = &html[open..];
        if let Some(comment) = html.strip_prefix("<!--") {
            html = comment.split_once("-->").map_or("", |(_, rest)| rest);
            continue;
        }
        let Some(end) = tag_end(html) else {
            break;
        };
        let tag = &html[1..end];
        html = &html[end + 1..];
        if tag.starts_with('/') {
            if skipped == Some(depth) {
                skipped = None;
            }
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return html;
            }
            continue;
        }
        match tag.split([' ', '/', '\n']).next().unwrap_or_default() {
            "br" => {
                if skipped.is_none() {
                    out.push('\n');
                }
            }
            "img" | "input" | "hr" | "wbr" => {}
            _ if tag.ends_with('/') => {}
            _ => {
                depth += 1;
                if skipped.is_none()
                    && (tag.contains(r#"data-exclude-from-selection="true""#)
                        || tag.contains("LyricsHeader"))
                {
                    skipped = Some(depth);
                }
            }
        }
    }
    ""
}

/// Index of the `>` closing the tag, ignoring any inside attribute values.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in tag.char_indices() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if c == '>' => return Some(i),
            None if c == '"' || c == '\'' => quote = Some(c),
            None => {}
        }
    }
    None
}

fn push_decoded(mut text: &str, out: &mut String) {
    while let Some(at) = text.find('&') {
        out.push_str(&text[..at]);
        text = &text[at + 1..];
        let decoded = text
            .split_once(';')
            .and_then(|(name, rest)| Some((entity(name)?, rest)));
        match decoded {
            Some((c, rest)) => {
                out.push(c);
                text = rest;
            }
            None => out.push('&'),
        }
    }
    out.push_str(text);
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)?
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> TrackInfo {
        TrackInfo {
            id: "yt".to_owned(),
            url: "https://music.youtube.com/watch?v=yt".to_owned(),
            title: "Sample Song (Official Audio)".to_owned(),
            artists: vec!["Test Artist".to_owned()],
            album: None,
            year: None,
            track_number: None,
            genres: Vec::new(),
            duration_secs: None,
            thumbnail: None,
        }
    }

    #[test]
    fn picks_the_song_of_the_same_artist() {
        let json = r#"{"response":{"sections":[{"hits":[
            {"result":{"title":"Sample Song","url":"u1","primary_artist":{"name":"Genius Translations"}}},
            {"result":{"title":"Other Song","url":"u2","primary_artist":{"name":"Test Artist"}}},
            {"result":{"title":"Sample Song","url":"u3","primary_artist":{"name":"Test Artist (TA)"}}}
        ]}]}}"#;
        assert_eq!(find_song(json, &track()).unwrap().as_deref(), Some("u3"));
        let none = r#"{"response":{"sections":[{"hits":[]}]}}"#;
        assert_eq!(find_song(none, &track()).unwrap(), None);
        assert!(find_song("<html>", &track()).is_err());
    }

    #[test]
    fn reads_all_containers_without_headers() {
        let html = concat!(
            r#"<script>q('[data-lyrics-container="true"]')</script>"#,
            r#"<div data-lyrics-container="true" class="a>b">"#,
            r#"<div data-exclude-from-selection="true"><div>12 Contributors</div></div>"#,
            r#"[Verse]<br/><a href="/1"><span>made-up &amp; line</span></a><br><i>it&#x27;s<!-- --> fake</i>"#,
            r#"</div><div>advert</div>"#,
            r#"<div data-lyrics-container="true"><br/>[Chorus]<br/>second &unknown; &</div><p>footer</p>"#,
        );
        assert_eq!(
            parse_lyrics(html).unwrap(),
            "[Verse]\nmade-up & line\nit's fake\n\n[Chorus]\nsecond &unknown; &"
        );
    }

    #[test]
    fn page_without_lyrics() {
        assert_eq!(parse_lyrics("<html><div>nothing</div></html>"), None);
        assert_eq!(parse_lyrics(r#"<div data-lyrics-container="true">"#), None);
    }

    #[test]
    #[ignore = "needs network access to genius.com"]
    fn live_fetch() {
        let mut track = track();
        track.title = "Bohemian Rhapsody".to_owned();
        track.artists = vec!["Queen".to_owned()];
        assert!(fetch(&track).unwrap().is_some());
    }
}
