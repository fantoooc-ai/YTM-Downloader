use std::fmt::Display;
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use lofty::config::WriteOptions;
use lofty::file::FileType;
use lofty::picture::{Picture, PictureType};
use lofty::tag::items::Timestamp;
use lofty::tag::{Accessor, ItemKey, Tag, TagExt, TagType};

use super::cover::Cover;
use super::error::{Error, Result};
use super::ytdlp::TrackInfo;

/// Leaves room for " (999)" and the extension within the usual 255 byte limit.
const MAX_STEM_BYTES: usize = 200;

fn failed(e: impl Display) -> Error {
    Error::Tool(format!("cannot write tags: {e}"))
}

/// Replaces the file's tags. `lyrics` may be plain or LRC text.
pub fn write(
    path: &Path,
    track: &TrackInfo,
    cover: Option<&Cover>,
    lyrics: Option<&str>,
) -> Result<()> {
    let tag_type = FileType::from_path(path)
        .ok_or_else(|| failed("unknown file type"))?
        .primary_tag_type();
    let mut tag = Tag::new(tag_type);
    tag.set_title(track.title.clone());
    if !track.artists.is_empty() {
        tag.set_artist(track.artists.join(", "));
    }
    if let Some(album) = &track.album {
        tag.set_album(album.clone());
    }
    if let Some(year) = track.year.and_then(|year| u16::try_from(year).ok()) {
        tag.set_date(Timestamp {
            year,
            ..Timestamp::default()
        });
    }
    if let Some(number) = track.track_number {
        tag.set_track(number);
    }
    if !track.genres.is_empty() {
        tag.set_genre(track.genres.join(", "));
    }
    if let Some(lyrics) = lyrics.filter(|text| !text.trim().is_empty()) {
        // ID3v2 has no key for text that may carry timestamps.
        let key = if tag_type == TagType::Id3v2 {
            ItemKey::UnsyncLyrics
        } else {
            ItemKey::Lyrics
        };
        tag.insert_text(key, lyrics.to_owned());
    }
    if let Some(cover) = cover {
        tag.push_picture(
            Picture::unchecked(cover.data.clone())
                .pic_type(PictureType::CoverFront)
                .mime_type(cover.mime.clone())
                .build(),
        );
    }
    // Windows Explorer and many players read ID3v2.3 better than 2.4.
    tag.save_to_path(path, WriteOptions::default().use_id3v23(true))
        .map_err(failed)
}

/// Renames to `Artist - Title.<ext>` in the same folder and returns the new
/// path. An existing file is never overwritten: ` (2)`, ` (3)`.. is appended.
pub fn rename(path: &Path, track: &TrackInfo) -> Result<PathBuf> {
    let stem = file_stem(track);
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    let mut number = 1u32;
    loop {
        let name = if number == 1 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem} ({number}).{extension}")
        };
        let dest = path.with_file_name(name);
        if dest == path {
            return Ok(dest);
        }
        // Reserving the name first keeps parallel downloads from taking it too.
        match OpenOptions::new().write(true).create_new(true).open(&dest) {
            Ok(placeholder) => {
                drop(placeholder);
                if let Err(e) = fs::rename(path, &dest) {
                    let _ = fs::remove_file(&dest);
                    return Err(e.into());
                }
                return Ok(dest);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(e) => return Err(e.into()),
        }
    }
}

/// A file name (without extension) that is valid on Windows, Linux and macOS.
fn file_stem(track: &TrackInfo) -> String {
    let name = if track.artists.is_empty() {
        track.title.clone()
    } else {
        format!("{} - {}", track.artists.join(", "), track.title)
    };
    let mut stem = String::new();
    for c in name.chars() {
        let c = match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        };
        if stem.len() + c.len_utf8() > MAX_STEM_BYTES {
            break;
        }
        stem.push(c);
    }
    // A leading dot hides the file; Windows drops trailing dots and spaces.
    let stem = stem.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if stem.is_empty() {
        "track".to_owned()
    } else if is_reserved(stem) {
        format!("_{stem}")
    } else {
        stem.to_owned()
    }
}

/// Windows device names, which are reserved with any extension.
fn is_reserved(stem: &str) -> bool {
    let base = stem.split('.').next().unwrap_or(stem).trim_end();
    let base = base.to_ascii_uppercase();
    matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || matches!(
            base.strip_prefix("COM")
                .or_else(|| base.strip_prefix("LPT")),
            Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
        )
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use lofty::file::TaggedFileExt;

    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ytm-downloader-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn track(title: &str, artists: &[&str]) -> TrackInfo {
        TrackInfo {
            id: "yt".to_owned(),
            url: "https://music.youtube.com/watch?v=yt".to_owned(),
            title: title.to_owned(),
            artists: artists.iter().map(|a| (*a).to_owned()).collect(),
            album: Some("Sample Album".to_owned()),
            year: Some(2020),
            track_number: Some(3),
            genres: vec!["Pop".to_owned()],
            duration_secs: Some(1.0),
            thumbnail: None,
        }
    }

    #[test]
    fn stems_are_safe_file_names() {
        assert_eq!(file_stem(&track("Song", &["A", "B"])), "A, B - Song");
        assert_eq!(file_stem(&track("a/b: c?", &[])), "a_b_ c_");
        assert_eq!(file_stem(&track(" .. ", &[])), "track");
        assert_eq!(file_stem(&track("con", &[])), "_con");
        assert_eq!(file_stem(&track("Lpt1.x", &[])), "_Lpt1.x");
        assert_eq!(file_stem(&track("Console", &[])), "Console");
        let long = file_stem(&track(&"я".repeat(300), &[]));
        assert_eq!(long.len(), MAX_STEM_BYTES);
    }

    #[test]
    fn rename_never_overwrites() {
        let dir = temp_dir("rename");
        let song = track("Song", &["Artist"]);
        let mut names = Vec::new();
        for content in ["first", "second"] {
            let source = dir.join("yt.opus");
            fs::write(&source, content).unwrap();
            let dest = rename(&source, &song).unwrap();
            assert_eq!(fs::read_to_string(&dest).unwrap(), content);
            assert!(!source.exists());
            names.push(dest.file_name().unwrap().to_owned());
        }
        assert_eq!(names, ["Artist - Song.opus", "Artist - Song (2).opus"]);
        fs::remove_dir_all(dir).unwrap();
    }

    /// Skips formats it cannot make when ffmpeg is not installed; WAV is
    /// always checked.
    #[test]
    fn tags_every_format() {
        let dir = temp_dir("tags");
        let mut silent_wav = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        silent_wav.extend(b"\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x08\0\0\0");
        silent_wav.extend([0; 8]);
        let cover = Cover {
            // The smallest PNG lofty can read the size of.
            data: b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\x02\0\0\0\x90wS\xde"
                .to_vec(),
            mime: lofty::picture::MimeType::Png,
        };
        let song = track("Песня", &["Artist", "Guest"]);
        let lyrics = "[00:00.50] первая\n[00:01.00] вторая";
        for extension in ["wav", "opus", "m4a", "mp3", "flac"] {
            let path = dir.join(format!("yt.{extension}"));
            if extension == "wav" {
                fs::write(&path, &silent_wav).unwrap();
            } else {
                let made = Command::new("ffmpeg")
                    .args(["-v", "error", "-f", "lavfi", "-i", "sine=duration=1"])
                    .arg(&path)
                    .status()
                    .is_ok_and(|status| status.success());
                if !made {
                    eprintln!("no ffmpeg, {extension} not checked");
                    continue;
                }
            }
            // Twice: the second write must replace, not pile up.
            write(&path, &song, Some(&cover), Some(lyrics)).unwrap();
            write(&path, &song, Some(&cover), Some(lyrics)).unwrap();

            let file = lofty::read_from_path(&path).unwrap();
            let tag = file.primary_tag().unwrap();
            assert_eq!(tag.title().as_deref(), Some("Песня"), "{extension}");
            assert_eq!(tag.artist().as_deref(), Some("Artist, Guest"));
            assert_eq!(tag.album().as_deref(), Some("Sample Album"));
            assert_eq!(tag.genre().as_deref(), Some("Pop"));
            assert_eq!(tag.track(), Some(3), "{extension}");
            assert_eq!(tag.date().map(|d| d.year), Some(2020), "{extension}");
            let text = tag
                .get_string(ItemKey::Lyrics)
                .or_else(|| tag.get_string(ItemKey::UnsyncLyrics));
            assert_eq!(text.map(|t| t.replace('\r', "\n")).as_deref(), Some(lyrics));
            assert_eq!(tag.pictures().len(), 1, "{extension}");
            assert_eq!(tag.pictures()[0].data(), cover.data);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
