use std::ffi::OsString;
use std::fmt;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::error::{Error, Result};
use super::link::Kind;
use super::tools::{Ffmpeg, Tools};

const PROGRESS_PREFIX: &str = "YTMDL ";
const PROGRESS_TEMPLATE: &str = "download:YTMDL %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    Opus,
    M4a,
    Mp3,
    Flac,
    Wav,
}

/// How much size to give up for the sound; the levels below depend on the format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Quality {
    #[default]
    Best,
    Medium,
    Low,
}

impl Format {
    /// What yt-dlp can deliver: Opus and M4A pick one of the smaller streams
    /// YouTube has, MP3 sets the encoder bitrate. FLAC and WAV have no levels.
    pub fn qualities(self) -> &'static [Quality] {
        match self {
            Format::Opus | Format::Mp3 => &[Quality::Best, Quality::Medium, Quality::Low],
            Format::M4a => &[Quality::Best, Quality::Low],
            Format::Flac | Format::Wav => &[],
        }
    }

    /// `quality` if this format offers it, else the best.
    pub fn fit(self, quality: Quality) -> Quality {
        if self.qualities().contains(&quality) {
            quality
        } else {
            Quality::Best
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::Opus => "opus",
            Format::M4a => "m4a",
            Format::Mp3 => "mp3",
            Format::Flac => "flac",
            Format::Wav => "wav",
        }
    }
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.extension())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackInfo {
    pub id: String,
    pub url: String,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub genres: Vec<String>,
    pub duration_secs: Option<f64>,
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Info {
    Track(TrackInfo),
    Playlist {
        title: Option<String>,
        tracks: Vec<TrackInfo>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateResult {
    UpToDate(String),
    Updated { from: String, to: String },
}

#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Deserialize)]
struct RawInfo {
    #[serde(default, rename = "_type")]
    kind: Option<String>,
    #[serde(default)]
    entries: Vec<RawInfo>,
    id: Option<String>,
    title: Option<String>,
    track: Option<String>,
    url: Option<String>,
    webpage_url: Option<String>,
    artists: Option<Vec<String>>,
    artist: Option<String>,
    album: Option<String>,
    release_year: Option<u32>,
    track_number: Option<u32>,
    genres: Option<Vec<String>>,
    genre: Option<String>,
    duration: Option<f64>,
    thumbnail: Option<String>,
}

impl RawInfo {
    fn into_track(self) -> Option<TrackInfo> {
        let id = self.id?;
        let url = self.webpage_url.or(self.url)?;
        let artists = self.artists.unwrap_or_else(|| {
            self.artist
                .map(|artist| artist.split(", ").map(str::to_owned).collect())
                .unwrap_or_default()
        });
        let genres = self.genres.unwrap_or_else(|| {
            self.genre
                .map(|genre| genre.split(", ").map(str::to_owned).collect())
                .unwrap_or_default()
        });
        Some(TrackInfo {
            title: self.track.or(self.title).unwrap_or_else(|| id.clone()),
            id,
            url,
            artists,
            album: self.album,
            year: self.release_year,
            track_number: self.track_number,
            genres,
            duration_secs: self.duration,
            thumbnail: self.thumbnail,
        })
    }
}

fn parse_info(json: &str) -> Result<Info> {
    let raw: RawInfo = serde_json::from_str(json)
        .map_err(|e| Error::Tool(format!("unexpected yt-dlp output: {e}")))?;
    let unexpected = || Error::Tool("yt-dlp output has no track id or url".to_owned());
    if raw.kind.as_deref() == Some("playlist") {
        let title = raw.title;
        let tracks = raw
            .entries
            .into_iter()
            .map(|entry| entry.into_track().ok_or_else(unexpected))
            .collect::<Result<_>>()?;
        Ok(Info::Playlist { title, tracks })
    } else {
        raw.into_track().map(Info::Track).ok_or_else(unexpected)
    }
}

/// `kind` decides whether a `watch?v=..&list=..` link means one track or the list.
pub fn fetch_info(tools: &Tools, url: &str, kind: Kind, cancel: &CancelToken) -> Result<Info> {
    let mut cmd = command(tools);
    cmd.args([
        "-J",
        if kind == Kind::Track {
            "--no-playlist"
        } else {
            "--flat-playlist"
        },
    ]);
    cmd.args(js_runtime_args(tools));
    cmd.arg(url);
    let mut json = String::new();
    run(cmd, cancel, |line| json.push_str(line))?;
    parse_info(&json)
}

/// [`fetch_info`] for several single tracks in one process: starting yt-dlp (it
/// unpacks itself and imports Python) costs more than most lookups. `on_track`
/// gets the index in `tracks` as each one arrives; failed ones come at the end.
pub fn fetch_tracks(
    tools: &Tools,
    tracks: &[&TrackInfo],
    cancel: &CancelToken,
    mut on_track: impl FnMut(usize, Result<TrackInfo>),
) {
    let mut cmd = command(tools);
    cmd.args(["-j", "--no-playlist"]);
    cmd.args(js_runtime_args(tools));
    cmd.args(tracks.iter().map(|track| &track.url));
    let mut done = vec![false; tracks.len()];
    let result = run(cmd, cancel, |line| {
        let Ok(Info::Track(full)) = parse_info(line) else {
            return;
        };
        // A list may hold the same track twice.
        if let Some(i) = (0..tracks.len()).find(|&i| !done[i] && tracks[i].id == full.id) {
            done[i] = true;
            on_track(i, Ok(full));
        }
    });
    let failure = match result {
        Ok(()) => "yt-dlp output has no track id or url".to_owned(),
        Err(e) => e.to_string(),
    };
    for (i, track) in tracks.iter().enumerate().filter(|&(i, _)| !done[i]) {
        // One line of the errors of the whole batch names this track.
        let own = format!("] {}: ", track.id);
        let message = failure.lines().find(|line| line.contains(&own));
        on_track(i, Err(Error::Tool(message.unwrap_or(&failure).to_owned())));
    }
}

/// Returns the path of the finished file: `<out_dir>/<id>.<ext>`. Needs ffmpeg
/// and ffprobe (system or local) because audio is always extracted.
pub fn download(
    tools: &Tools,
    track: &TrackInfo,
    format: Format,
    quality: Quality,
    out_dir: &Path,
    cancel: &CancelToken,
    mut on_progress: impl FnMut(Progress),
) -> Result<PathBuf> {
    let ffmpeg = tools.ffmpeg();
    if matches!(ffmpeg, Ffmpeg::Missing) {
        return Err(Error::Tool("ffmpeg and ffprobe not found".to_owned()));
    }
    let mut cmd = command(tools);
    cmd.args(download_args(format, quality, out_dir, &ffmpeg));
    cmd.args(js_runtime_args(tools));
    cmd.arg(&track.url);
    run(cmd, cancel, |line| {
        if let Some(progress) = parse_progress(line) {
            on_progress(progress);
        }
    })?;
    let path = out_dir.join(format!("{}.{}", track.id, format.extension()));
    if !path.is_file() {
        return Err(Error::Tool(format!(
            "yt-dlp did not create {}",
            path.display()
        )));
    }
    Ok(path)
}

pub fn version(tools: &Tools) -> Result<String> {
    let mut cmd = Command::new(tools.yt_dlp());
    cmd.arg("--version");
    let mut out = String::new();
    run(cmd, &CancelToken::default(), |line| out.push_str(line))?;
    Ok(out.trim().to_owned())
}

/// yt-dlp replaces its own executable in place (`-U`).
pub fn update(tools: &Tools) -> Result<UpdateResult> {
    let from = version(tools)?;
    let mut cmd = Command::new(tools.yt_dlp());
    cmd.arg("-U");
    run(cmd, &CancelToken::default(), |_| {})?;
    let to = version(tools)?;
    Ok(if from == to {
        UpdateResult::UpToDate(to)
    } else {
        UpdateResult::Updated { from, to }
    })
}

fn command(tools: &Tools) -> Command {
    let mut cmd = Command::new(tools.yt_dlp());
    // Piped output must be UTF-8 on Windows too, not the console code page.
    cmd.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
    cmd.arg("--ignore-config");
    cmd
}

fn js_runtime_args(tools: &Tools) -> Vec<OsString> {
    match tools.deno() {
        Some(path) => {
            let mut arg = OsString::from("deno:");
            arg.push(path);
            vec!["--js-runtimes".into(), arg]
        }
        None => Vec::new(),
    }
}

/// A stream with no match for the wanted bitrate falls back to the best one of
/// the same codec.
fn selector(format: Format, quality: Quality) -> &'static str {
    match (format, quality) {
        (Format::Opus, Quality::Best) => "bestaudio[acodec=opus]/bestaudio/best",
        (Format::Opus, Quality::Medium) => {
            "bestaudio[acodec=opus][abr<=80]/bestaudio[acodec=opus]/bestaudio/best"
        }
        (Format::Opus, Quality::Low) => {
            "bestaudio[acodec=opus][abr<=60]/bestaudio[acodec=opus][abr<=80]/bestaudio[acodec=opus]/bestaudio/best"
        }
        (Format::M4a, Quality::Low) => {
            "bestaudio[acodec^=mp4a][abr<=60]/bestaudio[acodec^=mp4a]/bestaudio/best"
        }
        (Format::M4a, _) => "bestaudio[acodec^=mp4a]/bestaudio/best",
        (Format::Mp3 | Format::Flac | Format::Wav, _) => "bestaudio/best",
    }
}

fn download_args(
    format: Format,
    quality: Quality,
    out_dir: &Path,
    ffmpeg: &Ffmpeg,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    let mut push = |parts: &[&str]| args.extend(parts.iter().map(OsString::from));
    // `bestaudio[acodec=..]` keeps the original stream, so extraction is a
    // lossless copy; the plain fallbacks are transcoded.
    push(&[
        "--no-playlist",
        "--quiet",
        "--progress",
        "--newline",
        "--progress-template",
        PROGRESS_TEMPLATE,
    ]);
    push(&["-x", "--audio-format", format.extension()]);
    push(&["-f", selector(format, quality)]);
    if format == Format::Mp3 {
        push(&[
            "--audio-quality",
            match quality {
                Quality::Best => "320K",
                Quality::Medium => "192K",
                Quality::Low => "128K",
            },
        ]);
    }
    push(&["-o", "%(id)s.%(ext)s"]);
    args.extend(["-P".into(), out_dir.into()]);
    if let Ffmpeg::Local(dir) = ffmpeg {
        args.extend(["--ffmpeg-location".into(), dir.into()]);
    }
    args
}

fn parse_progress(line: &str) -> Option<Progress> {
    let mut parts = line.strip_prefix(PROGRESS_PREFIX)?.split(' ');
    let number = |part: Option<&str>| part?.parse::<f64>().ok().map(|n| n as u64);
    let downloaded = number(parts.next())?;
    let total = number(parts.next());
    let estimate = number(parts.next());
    Some(Progress {
        downloaded,
        total: total.or(estimate),
    })
}

fn error_message(stderr: &str) -> String {
    let errors: Vec<&str> = stderr
        .lines()
        .filter_map(|line| line.strip_prefix("ERROR: "))
        .collect();
    if errors.is_empty() {
        match stderr.trim() {
            "" => "yt-dlp failed".to_owned(),
            other => other.to_owned(),
        }
    } else {
        errors.join("\n")
    }
}

fn run(mut cmd: Command, cancel: &CancelToken, mut on_line: impl FnMut(&str)) -> Result<()> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_window(&mut cmd);
    own_group(&mut cmd);
    let mut child = cmd.spawn()?;
    let stdout = child.stdout.take().ok_or_else(piped_missing)?;
    let stderr = child.stderr.take().ok_or_else(piped_missing)?;

    let (tx, rx) = mpsc::channel();
    let stdout_thread = thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut buf = Vec::new();
        while matches!(reader.read_until(b'\n', &mut buf), Ok(n) if n > 0) {
            let line = String::from_utf8_lossy(&buf).trim_end().to_owned();
            buf.clear();
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let stderr_thread = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = BufReader::new(stderr).read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });

    loop {
        if cancel.is_cancelled() {
            stop(&mut child);
            return Err(Error::Cancelled);
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => on_line(&line),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait()?;
    let _ = stdout_thread.join();
    let stderr = stderr_thread.join().unwrap_or_default();
    if status.success() {
        Ok(())
    } else {
        Err(Error::Tool(error_message(&stderr)))
    }
}

fn piped_missing() -> Error {
    Error::Tool("child process has no piped output".to_owned())
}

#[cfg(windows)]
fn hide_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_window(_cmd: &mut Command) {}

#[cfg(unix)]
fn own_group(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

#[cfg(not(unix))]
fn own_group(_cmd: &mut Command) {}

/// The standalone yt-dlp runs the real program as its child, which runs ffmpeg:
/// killing the first process alone leaves the download going. SIGTERM, not
/// SIGKILL, lets it remove the files it unpacked into the temp folder.
#[cfg(unix)]
fn stop(child: &mut Child) {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    const SIGTERM: i32 = 15;
    let group = -(child.id() as i32);
    // SAFETY: a plain system call that takes no pointers.
    unsafe { kill(group, SIGTERM) };
    for _ in 0..20 {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
    // SAFETY: as above.
    unsafe { kill(group, SIGKILL) };
    let _ = child.wait();
}

/// As on Unix, the whole tree has to go; `/T` finds it through the parent, so
/// that one must still be alive.
#[cfg(windows)]
fn stop(child: &mut Child) {
    let mut tree = Command::new("taskkill");
    tree.args(["/T", "/F", "/PID", &child.id().to_string()]);
    hide_window(&mut tree);
    let _ = tree.output();
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args_of(format: Format, ffmpeg: &Ffmpeg) -> Vec<String> {
        quality_args(format, Quality::Best, ffmpeg)
    }

    fn quality_args(format: Format, quality: Quality, ffmpeg: &Ffmpeg) -> Vec<String> {
        download_args(format, quality, Path::new("/music"), ffmpeg)
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn has_pair(args: &[String], key: &str, value: &str) -> bool {
        args.windows(2).any(|w| w[0] == key && w[1] == value)
    }

    #[test]
    fn opus_keeps_the_original_stream() {
        let args = args_of(Format::Opus, &Ffmpeg::System);
        assert!(has_pair(
            &args,
            "-f",
            "bestaudio[acodec=opus]/bestaudio/best"
        ));
        assert!(has_pair(&args, "--audio-format", "opus"));
        assert!(has_pair(&args, "-P", "/music"));
        assert!(has_pair(&args, "-o", "%(id)s.%(ext)s"));
        assert!(!args.contains(&"--ffmpeg-location".to_owned()));
    }

    #[test]
    fn format_specific_args() {
        let m4a = args_of(Format::M4a, &Ffmpeg::System);
        assert!(has_pair(
            &m4a,
            "-f",
            "bestaudio[acodec^=mp4a]/bestaudio/best"
        ));
        assert!(has_pair(&m4a, "--audio-format", "m4a"));
        let mp3 = args_of(Format::Mp3, &Ffmpeg::System);
        assert!(has_pair(&mp3, "--audio-format", "mp3"));
        assert!(has_pair(&mp3, "--audio-quality", "320K"));
        let flac = args_of(Format::Flac, &Ffmpeg::System);
        assert!(has_pair(&flac, "--audio-format", "flac"));
        let wav = args_of(Format::Wav, &Ffmpeg::System);
        assert!(has_pair(&wav, "--audio-format", "wav"));
    }

    #[test]
    fn lower_qualities_pick_smaller_streams() {
        let opus = quality_args(Format::Opus, Quality::Medium, &Ffmpeg::System);
        assert!(has_pair(
            &opus,
            "-f",
            selector(Format::Opus, Quality::Medium)
        ));
        assert!(
            selector(Format::Opus, Quality::Medium).starts_with("bestaudio[acodec=opus][abr<=80]")
        );
        assert!(
            selector(Format::Opus, Quality::Low).starts_with("bestaudio[acodec=opus][abr<=60]")
        );
        assert!(
            selector(Format::M4a, Quality::Low).starts_with("bestaudio[acodec^=mp4a][abr<=60]")
        );
        // Levels a format does not offer act as the best.
        assert_eq!(
            selector(Format::M4a, Quality::Medium),
            selector(Format::M4a, Quality::Best)
        );
        let mp3 = |quality| quality_args(Format::Mp3, quality, &Ffmpeg::System);
        assert!(has_pair(&mp3(Quality::Medium), "--audio-quality", "192K"));
        assert!(has_pair(&mp3(Quality::Low), "--audio-quality", "128K"));
        let flac = quality_args(Format::Flac, Quality::Low, &Ffmpeg::System);
        assert!(!flac.contains(&"--audio-quality".to_owned()));
    }

    #[test]
    fn fit_keeps_only_offered_qualities() {
        assert_eq!(Format::Opus.fit(Quality::Low), Quality::Low);
        assert_eq!(Format::M4a.fit(Quality::Medium), Quality::Best);
        assert_eq!(Format::Wav.fit(Quality::Low), Quality::Best);
    }

    #[test]
    fn local_ffmpeg_is_passed_to_yt_dlp() {
        let args = args_of(Format::Opus, &Ffmpeg::Local(PathBuf::from("/tools/ffmpeg")));
        assert!(has_pair(&args, "--ffmpeg-location", "/tools/ffmpeg"));
    }

    #[test]
    fn progress_lines() {
        assert_eq!(
            parse_progress("YTMDL 1024 4096 NA"),
            Some(Progress {
                downloaded: 1024,
                total: Some(4096)
            })
        );
        assert_eq!(
            parse_progress("YTMDL 1024 NA 5000.5"),
            Some(Progress {
                downloaded: 1024,
                total: Some(5000)
            })
        );
        assert_eq!(
            parse_progress("YTMDL 10 None None"),
            Some(Progress {
                downloaded: 10,
                total: None
            })
        );
        assert_eq!(parse_progress("YTMDL NA NA NA"), None);
        assert_eq!(parse_progress("[download] 10%"), None);
    }

    #[test]
    fn error_messages() {
        assert_eq!(
            error_message("WARNING: x\nERROR: [youtube] abc: Video unavailable\n"),
            "[youtube] abc: Video unavailable"
        );
        assert_eq!(error_message("boom\n"), "boom");
        assert_eq!(error_message(""), "yt-dlp failed");
    }

    // Made-up values, shaped like the fields documented in the yt-dlp README.
    const TRACK_JSON: &str = r#"{"id":"abcdefghijk","title":"Video title","track":"Song","artists":["A","B"],"album":"Album","release_year":2020,"track_number":3,"genres":["Pop"],"duration":201.0,"thumbnail":"https://example.com/t.jpg","webpage_url":"https://music.youtube.com/watch?v=abcdefghijk"}"#;
    const PLAYLIST_JSON: &str = r#"{"_type":"playlist","title":"List","entries":[{"_type":"url","id":"abcdefghijk","title":"One","url":"https://www.youtube.com/watch?v=abcdefghijk","duration":10},{"_type":"url","id":"lmnopqrstuv","title":"Two","url":"https://www.youtube.com/watch?v=lmnopqrstuv"}]}"#;

    #[test]
    fn parses_a_track() {
        let Info::Track(track) = parse_info(TRACK_JSON).unwrap() else {
            panic!("expected a track");
        };
        assert_eq!(track.id, "abcdefghijk");
        assert_eq!(track.title, "Song");
        assert_eq!(track.artists, ["A", "B"]);
        assert_eq!(track.album.as_deref(), Some("Album"));
        assert_eq!(track.year, Some(2020));
        assert_eq!(track.track_number, Some(3));
        assert_eq!(track.genres, ["Pop"]);
        assert_eq!(track.duration_secs, Some(201.0));
        assert_eq!(track.url, "https://music.youtube.com/watch?v=abcdefghijk");
    }

    #[test]
    fn splits_comma_separated_artist_and_falls_back_to_title() {
        let json = r#"{"id":"abcdefghijk","title":"Plain","artist":"A, B","genre":"Rock, Pop","webpage_url":"https://www.youtube.com/watch?v=abcdefghijk"}"#;
        let Info::Track(track) = parse_info(json).unwrap() else {
            panic!("expected a track");
        };
        assert_eq!(track.title, "Plain");
        assert_eq!(track.artists, ["A", "B"]);
        assert_eq!(track.genres, ["Rock", "Pop"]);
        assert_eq!(track.album, None);
    }

    #[test]
    fn parses_a_flat_playlist() {
        let Info::Playlist { title, tracks } = parse_info(PLAYLIST_JSON).unwrap() else {
            panic!("expected a playlist");
        };
        assert_eq!(title.as_deref(), Some("List"));
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[1].id, "lmnopqrstuv");
        assert_eq!(tracks[1].url, "https://www.youtube.com/watch?v=lmnopqrstuv");
        assert!(tracks[1].artists.is_empty());
    }

    #[test]
    fn rejects_bad_output() {
        assert!(matches!(parse_info("not json"), Err(Error::Tool(_))));
        assert!(matches!(
            parse_info(r#"{"title":"no id"}"#),
            Err(Error::Tool(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_batch_keeps_each_result_with_its_track() {
        use std::os::unix::fs::PermissionsExt;

        let base = std::env::temp_dir().join(format!("ytm-batch-{}", std::process::id()));
        std::fs::create_dir_all(base.join("yt-dlp")).unwrap();
        let tools = Tools::new(base.clone());
        // Answers out of order, fails one track and exits as yt-dlp does then.
        let script = r#"#!/bin/sh
echo '{"id":"ccc","title":"C","webpage_url":"u"}'
echo '{"id":"aaa","title":"A","webpage_url":"u"}'
echo 'ERROR: [youtube] bbb: Video unavailable' >&2
echo 'ERROR: [youtube] zzz: Other' >&2
exit 1
"#;
        std::fs::write(tools.yt_dlp(), script).unwrap();
        std::fs::set_permissions(tools.yt_dlp(), std::fs::Permissions::from_mode(0o755)).unwrap();
        let tracks: Vec<TrackInfo> = ["aaa", "bbb", "ccc"]
            .map(|id| {
                let json = format!(r#"{{"id":"{id}","url":"u"}}"#);
                let Ok(Info::Track(track)) = parse_info(&json) else {
                    panic!("expected a track");
                };
                track
            })
            .to_vec();
        let mut got = Vec::new();
        fetch_tracks(
            &tools,
            &tracks.iter().collect::<Vec<_>>(),
            &CancelToken::default(),
            |i, result| got.push((i, result.map(|t| t.title).map_err(|e| e.to_string()))),
        );
        assert_eq!(
            got,
            [
                (2, Ok("C".to_owned())),
                (0, Ok("A".to_owned())),
                (1, Err("[youtube] bbb: Video unavailable".to_owned())),
            ]
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[cfg(unix)]
    #[test]
    fn run_streams_lines_and_reports_failure() {
        let mut lines = Vec::new();
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "printf 'one\\ntwo\\n'; echo 'ERROR: bad' >&2; exit 3"]);
        let err = run(cmd, &CancelToken::default(), |l| lines.push(l.to_owned())).unwrap_err();
        assert_eq!(lines, ["one", "two"]);
        assert!(matches!(err, Error::Tool(ref m) if m == "bad"));
    }

    #[cfg(unix)]
    #[test]
    fn run_can_be_cancelled() {
        let cancel = CancelToken::default();
        let trigger = cancel.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            trigger.cancel();
        });
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "sleep 30"]);
        let started = std::time::Instant::now();
        assert!(matches!(run(cmd, &cancel, |_| {}), Err(Error::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[test]
    fn cancel_stops_the_children_too() {
        let file = std::env::temp_dir().join(format!("ytm-cancel-{}", std::process::id()));
        let cancel = CancelToken::default();
        let trigger = cancel.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            trigger.cancel();
        });
        let mut cmd = Command::new("sh");
        cmd.args([
            "-c",
            "(while true; do echo x >> \"$0\"; sleep 0.05; done) & wait",
        ]);
        cmd.arg(&file);
        assert!(matches!(run(cmd, &cancel, |_| {}), Err(Error::Cancelled)));
        let size = || std::fs::metadata(&file).map_or(0, |meta| meta.len());
        thread::sleep(Duration::from_millis(200));
        let before = size();
        thread::sleep(Duration::from_millis(300));
        assert_eq!(size(), before);
        let _ = std::fs::remove_file(&file);
    }
}
