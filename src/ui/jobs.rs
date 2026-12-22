//! The engine is blocking: it runs on plain threads and reports with messages.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use iced::futures::channel::mpsc::{self, UnboundedSender};
use iced::widget::image::Handle;
use iced::{Rectangle, Size, Task};

use super::shape;
use crate::backend::cover::Crop;
use crate::backend::error::{Error, Result};
use crate::backend::link::{Kind, Link, Source};
use crate::backend::lyrics::Lyrics;
use crate::backend::spotify::{self, Embed, SpotifyTrack};
use crate::backend::tools::Tools;
use crate::backend::ytdlp::{self, CancelToken, Format, Info, Quality, TrackInfo, UpdateResult};
use crate::backend::{cover, genius, lyrics, matching, tags, ytmusic};
use crate::settings;

use super::Message;

/// The height of the sharp preview, enough for its square part to fill the
/// editor's cover; only the selected track keeps one.
const PREVIEW_SIZE: u32 = 240;
/// The height of the small picture of the list rows, which every track keeps.
const THUMB_PICTURE: u32 = 96;
/// The picture of the crop window at twice its size, for sharp screens.
const CROP_PICTURE: (u32, u32) = (880, 600);
/// Tracks of a collection looked up at the same time.
const LOADERS: usize = 3;
/// Tracks given to one yt-dlp: Windows limits the length of a command line.
const BATCH: usize = 100;
/// Tracks downloaded at the same time, as the user chose.
const DOWNLOADS: usize = 2;
/// Tool downloads write the same files, so only one job does that at a time.
static TOOLS: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone)]
pub struct CoverData {
    /// The original image, embedded on download.
    pub bytes: Arc<Vec<u8>>,
    /// The size of the original, which the crop frame is measured in.
    pub size: Size<u32>,
    /// What the list rows show.
    pub thumb: Handle,
    pub thumb_size: Size<u32>,
    /// The sharp preview of the editor, made by `sharpen` for the selected
    /// track only: 300 of them took 140 MB.
    pub sharp: Option<(Handle, Size<u32>)>,
    /// Pictures cut and rounded in advance, see `shape`; a few are kept, the
    /// oldest goes first. Shared by the clones of this cover.
    shapes: Arc<Mutex<Vec<(shape::Key, Handle)>>>,
}

/// How many baked pictures one cover keeps (list, editor, crop window).
const SHAPES_KEPT: usize = 6;

impl CoverData {
    /// The `part` of `source` cut, scaled to `out` and rounded, made once and
    /// kept (`view` runs every frame). `None` when it cannot be baked.
    pub fn shaped(
        &self,
        source: &Handle,
        part: Rectangle<u32>,
        out: Size<u32>,
        radius: f32,
    ) -> Option<Handle> {
        let key = shape::Key::new(source, part, out, radius);
        let mut shapes = self.shapes.lock().ok()?;
        if let Some((_, handle)) = shapes.iter().find(|(kept, _)| *kept == key) {
            return Some(handle.clone());
        }
        let handle = shape::bake(source, part, out, radius)?;
        if shapes.len() >= SHAPES_KEPT {
            shapes.remove(0);
        }
        shapes.push((key, handle.clone()));
        Some(handle)
    }

    /// The sharpest picture there is, with its size.
    pub fn shown(&self) -> (&Handle, Size<u32>) {
        match &self.sharp {
            Some((handle, size)) => (handle, *size),
            None => (&self.thumb, self.thumb_size),
        }
    }
}

/// One track of a link, before its details are loaded.
#[derive(Debug, Clone)]
pub struct Entry {
    pub track: TrackInfo,
    pub spotify: Option<SpotifyTrack>,
    /// From the collection, for tracks that do not name them.
    pub album: Option<String>,
    pub number: Option<u32>,
    /// The list it came from has no artists and cover.
    pub partial: bool,
    /// May be a clip: look for its song once the row is on screen, so a link is
    /// not held up by the search.
    pub lookup_song: bool,
}

#[derive(Debug, Clone)]
pub struct Loaded {
    pub track: TrackInfo,
    pub spotify: Option<SpotifyTrack>,
    pub cover: Option<CoverData>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Lrclib,
    Genius,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Searching,
    Downloading(Option<u8>),
    Tagging,
}

pub struct Download {
    pub item: u64,
    pub track: TrackInfo,
    /// Set when the track still has to be found on YouTube Music.
    pub unmatched: Option<SpotifyTrack>,
    pub cover: Option<Arc<Vec<u8>>>,
    pub crop: Crop,
    pub lyrics: String,
    pub format: Format,
    pub quality: Quality,
}

type Sender = UnboundedSender<Message>;

fn send(sender: &Sender, message: Message) {
    // Fails only when the window is already closed.
    let _ = sender.unbounded_send(message);
}

fn spawn(job: impl FnOnce(Sender) + Send + 'static) -> Task<Message> {
    let (sender, receiver) = mpsc::unbounded();
    thread::spawn(move || job(sender));
    Task::run(receiver, |message| message)
}

/// Asks for `Message::TrimMemory` a moment later, when the renderer has let go
/// of the pictures of the tracks that were just dropped.
pub fn trim_later() -> Task<Message> {
    spawn(|sender| {
        thread::sleep(Duration::from_millis(700));
        send(&sender, Message::TrimMemory);
    })
}

fn percent(done: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|&total| total > 0)?;
    Some((done.saturating_mul(100) / total).min(100) as u8)
}

fn tool_progress<'a>(name: &'static str, sender: &'a Sender) -> impl FnMut(u64, Option<u64>) + 'a {
    let mut last = None;
    move |done, total| {
        let now = percent(done, total);
        if last != Some(now) {
            last = Some(now);
            send(sender, Message::ToolProgress(Some((name, now))));
        }
    }
}

/// Downloads whichever tools are missing.
fn ensure_tools(tools: &Tools, ffmpeg: bool, sender: &Sender) -> Result<()> {
    let _guard = TOOLS.lock().unwrap_or_else(PoisonError::into_inner);
    let result = tools
        .ensure_yt_dlp(tool_progress("yt-dlp", sender))
        .and_then(|()| tools.ensure_deno(tool_progress("Deno", sender)))
        .and_then(|()| {
            if ffmpeg {
                tools.ensure_ffmpeg(tool_progress("ffmpeg", sender))
            } else {
                Ok(())
            }
        });
    send(sender, Message::ToolProgress(None));
    result
}

fn spotify_info(track: &SpotifyTrack) -> TrackInfo {
    TrackInfo {
        id: track.id.clone(),
        // Known once it is found on YouTube Music.
        url: String::new(),
        title: track.title.clone(),
        artists: track.artists.clone(),
        album: None,
        year: track.year,
        track_number: None,
        genres: Vec::new(),
        duration_secs: track.duration_secs,
        thumbnail: track.cover.clone(),
    }
}

/// A clip has no `track`, `artists` or `album`, so title, artist and year all
/// sit in its title. The tags come from its song on YouTube Music when a
/// search finds one; the id, link and picture stay the clip's. Any failure
/// keeps the clip's own data.
fn with_song(tools: &Tools, mut clip: TrackInfo, cancel: &CancelToken) -> TrackInfo {
    if !clip.artists.is_empty() || clip.album.is_some() {
        return clip;
    }
    if let Ok(Some(song)) = ytmusic::find_song(tools, &clip, cancel) {
        clip.title = song.title;
        clip.artists = song.artists;
        clip.album = song.album;
        clip.year = song.year;
        clip.track_number = song.track_number;
        clip.genres = song.genres;
    }
    clip
}

fn entries(tools: &Tools, link: &Link, sender: &Sender) -> Result<Vec<Entry>> {
    let album = link.kind == Kind::Album;
    let entry = |track, spotify, title: &Option<String>, number: u32, partial| Entry {
        track,
        spotify,
        album: title.clone().filter(|_| album),
        number: Some(number).filter(|_| album),
        partial,
        lookup_song: false,
    };

    if link.source == Source::Spotify {
        let (title, tracks, partial) = match spotify::fetch(link.kind, &link.id)? {
            Embed::Track(track) => (None, vec![track], false),
            Embed::Collection(list) => (Some(list.title), list.tracks, true),
        };
        return Ok(tracks
            .into_iter()
            .zip(1..)
            .map(|(track, number)| {
                entry(spotify_info(&track), Some(track), &title, number, partial)
            })
            .collect());
    }

    ensure_tools(tools, false, sender)?;
    let cancel = CancelToken::default();
    Ok(
        match ytdlp::fetch_info(tools, &link.url(), link.kind, &cancel)? {
            Info::Track(track) => vec![Entry {
                lookup_song: true,
                ..entry(track, None, &None, 1, false)
            }],
            Info::Playlist { title, tracks } => {
                // YouTube Music names album playlists "Album - <title>".
                let title =
                    title.map(|t| t.strip_prefix("Album - ").map(str::to_owned).unwrap_or(t));
                tracks
                    .into_iter()
                    .zip(1..)
                    .map(|(track, number)| entry(track, None, &title, number, true))
                    .collect()
            }
        },
    )
}

pub fn resolve(base: PathBuf, link: Link) -> Task<Message> {
    spawn(move |sender| {
        let result = entries(&Tools::new(base), &link, &sender);
        send(
            &sender,
            Message::Resolved(result.map_err(|e| e.to_string())),
        );
    })
}

/// Fetches an image from a URL or a file and makes its previews.
fn load_cover(source: &str) -> Result<CoverData> {
    let bytes = if source.starts_with("https://") || source.starts_with("http://") {
        cover::fetch(source)?
    } else {
        std::fs::read(settings::expand(source))?
    };
    let image = image::load_from_memory(&bytes)
        .map_err(|e| Error::Tool(format!("cannot use the cover image: {e}")))?;
    let size = Size::new(image.width(), image.height());
    let thumb = image
        .thumbnail(THUMB_PICTURE * 2, THUMB_PICTURE)
        .into_rgba8();
    let thumb_size = Size::new(thumb.width(), thumb.height());
    Ok(CoverData {
        bytes: Arc::new(bytes),
        size,
        thumb: Handle::from_rgba(thumb.width(), thumb.height(), thumb.into_raw()),
        thumb_size,
        sharp: None,
        shapes: Arc::default(),
    })
}

fn details(tools: &Tools, entry: Entry) -> Loaded {
    let Entry {
        mut track,
        mut spotify,
        partial,
        lookup_song,
        ..
    } = entry;
    let mut error = None;
    if partial && let Some(source) = &mut spotify {
        let result = spotify::fetch_track(&source.id).map(|full| {
            track = spotify_info(&full);
            *source = full;
        });
        error = result.err().map(|e| e.to_string());
    }
    finish(tools, track, spotify, lookup_song, error)
}

/// What follows the lookup of a track, however it was looked up.
fn finish(
    tools: &Tools,
    mut track: TrackInfo,
    spotify: Option<SpotifyTrack>,
    lookup_song: bool,
    error: Option<String>,
) -> Loaded {
    if lookup_song && error.is_none() {
        track = with_song(tools, track, &CancelToken::default());
    }
    // A missing cover only leaves the preview empty.
    let cover = track
        .thumbnail
        .as_deref()
        .and_then(|url| load_cover(url).ok());
    Loaded {
        track,
        spotify,
        cover,
        error,
    }
}

/// The partial tracks of a YouTube list, all looked up by one yt-dlp.
fn batch_details(tools: &Tools, batch: &[(u64, Entry)], sender: &Sender) {
    let tracks: Vec<_> = batch.iter().map(|(_, entry)| &entry.track).collect();
    ytdlp::fetch_tracks(tools, &tracks, &CancelToken::default(), |i, result| {
        let (item, entry) = &batch[i];
        let (track, error) = match result {
            Ok(track) => (track, None),
            Err(e) => (entry.track.clone(), Some(e.to_string())),
        };
        let loaded = finish(tools, track, None, entry.lookup_song, error);
        send(sender, Message::Loaded(*item, Box::new(loaded)));
    });
}

/// Loads what the UI shows about each track, a few at a time.
pub fn load(base: PathBuf, entries: Vec<(u64, Entry)>) -> Task<Message> {
    spawn(move |sender| {
        let tools = Tools::new(base);
        let (listed, rest): (Vec<_>, Vec<_>) = entries
            .into_iter()
            .partition(|(_, entry)| entry.partial && entry.spotify.is_none());
        // Dealt out in turn, so the top rows still come first.
        let mut batches: [Vec<(u64, Entry)>; LOADERS] = Default::default();
        for (i, entry) in listed.into_iter().enumerate() {
            batches[i % LOADERS].push(entry);
        }
        let queue = Mutex::new(VecDeque::from(rest));
        thread::scope(|scope| {
            for batch in batches {
                let (tools, queue, sender) = (&tools, &queue, &sender);
                scope.spawn(move || {
                    for chunk in batch.chunks(BATCH) {
                        batch_details(tools, chunk, sender);
                    }
                    loop {
                        let next = queue
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .pop_front();
                        let Some((item, entry)) = next else {
                            break;
                        };
                        let loaded = details(tools, entry);
                        send(sender, Message::Loaded(item, Box::new(loaded)));
                    }
                });
            }
        });
    })
}

pub fn find(base: PathBuf, item: u64, source: SpotifyTrack) -> Task<Message> {
    spawn(move |sender| {
        let tools = Tools::new(base);
        let result = ensure_tools(&tools, false, &sender)
            .and_then(|()| matching::find(&tools, &source, &CancelToken::default()));
        send(
            &sender,
            Message::Matched(item, result.map_err(|e| e.to_string())),
        );
    })
}

/// The picture of a clip: for a YouTube thumbnail, or none, the biggest size
/// (`cover::fetch` falls back to smaller ones); any other host is used as given.
fn frame_url(clip: &TrackInfo) -> String {
    picture_url(clip, "maxresdefault")
}

/// A picture of a clip in one of YouTube's sizes (`mqdefault`, `maxresdefault`).
fn picture_url(clip: &TrackInfo, size: &str) -> String {
    match clip.thumbnail.as_deref() {
        Some(url) if !url.starts_with("https://i.ytimg.com/") => url.to_owned(),
        _ => format!("https://i.ytimg.com/vi/{}/{size}.jpg", clip.id),
    }
}

/// One clip to pick the cover from.
#[derive(Debug, Clone)]
pub struct ClipChoice {
    pub title: String,
    pub duration_secs: Option<f64>,
    /// Good enough to be called the clip of the song.
    pub likely: bool,
    /// Where the big frame is, loaded only when this clip is chosen.
    pub frame_url: String,
    /// The small picture of the card, `None` when it could not be loaded.
    pub picture: Option<(Handle, Size<u32>)>,
}

/// How many clips the choice shows besides the album art.
const CLIP_CHOICES: usize = 5;
/// The small picture of a card, at twice its size.
const CHOICE_PICTURE: (u32, u32) = (380, 214);

/// Searches YouTube Music for the clips of a song and loads a small picture of
/// each. An empty list is a normal answer: not every song has a clip.
pub fn clips(base: PathBuf, item: u64, song: TrackInfo) -> Task<Message> {
    spawn(move |sender| {
        let tools = Tools::new(base);
        let result = ensure_tools(&tools, false, &sender)
            .and_then(|()| ytmusic::find_clips(&tools, &song, &CancelToken::default()))
            .map(|hits| {
                let hits: Vec<_> = hits.into_iter().take(CLIP_CHOICES).collect();
                let pictures: Vec<_> = thread::scope(|scope| {
                    let loading: Vec<_> = hits
                        .iter()
                        .map(|hit| scope.spawn(|| choice_picture(&hit.clip)))
                        .collect();
                    loading
                        .into_iter()
                        .map(|loading| loading.join().ok().flatten())
                        .collect()
                });
                hits.into_iter()
                    .zip(pictures)
                    .map(|(hit, picture)| ClipChoice {
                        likely: hit.likely(),
                        frame_url: frame_url(&hit.clip),
                        title: hit.clip.title,
                        duration_secs: hit.clip.duration_secs,
                        picture,
                    })
                    .collect()
            });
        send(
            &sender,
            Message::ClipsFound(item, result.map_err(|e| e.to_string())),
        );
    })
}

fn choice_picture(clip: &TrackInfo) -> Option<(Handle, Size<u32>)> {
    let bytes = cover::fetch(&picture_url(clip, "mqdefault")).ok()?;
    let (width, height) = CHOICE_PICTURE;
    let image = image::load_from_memory(&bytes)
        .ok()?
        .thumbnail(width, height)
        .into_rgba8();
    let size = Size::new(image.width(), image.height());
    Some((
        Handle::from_rgba(image.width(), image.height(), image.into_raw()),
        size,
    ))
}

/// Loads the big frame of the clip the user chose.
pub fn clip_frame(item: u64, url: String) -> Task<Message> {
    spawn(move |sender| {
        let result = load_cover(&url).map(Some).map_err(|e| e.to_string());
        send(&sender, Message::ClipFound(item, result));
    })
}

pub fn cover(item: u64, source: String) -> Task<Message> {
    spawn(move |sender| {
        let result = load_cover(&source).map_err(|e| e.to_string());
        send(&sender, Message::CoverLoaded(item, result));
    })
}

/// The sharp preview of a cover for the editor; `None` when it cannot be decoded.
pub fn sharpen(bytes: Arc<Vec<u8>>) -> Task<Message> {
    spawn(move |sender| {
        let made = image::load_from_memory(&bytes).ok().map(|image| {
            let preview = image.thumbnail(PREVIEW_SIZE * 2, PREVIEW_SIZE).into_rgba8();
            let size = Size::new(preview.width(), preview.height());
            let handle = Handle::from_rgba(preview.width(), preview.height(), preview.into_raw());
            (handle, size)
        });
        send(&sender, Message::Sharp(bytes, made));
    })
}

/// A sharper copy of a cover for the crop window; the preview stands in until
/// it arrives.
pub fn crop_picture(item: u64, bytes: Arc<Vec<u8>>) -> Task<Message> {
    spawn(move |sender| {
        let Ok(image) = image::load_from_memory(&bytes) else {
            return;
        };
        let (width, height) = CROP_PICTURE;
        let image = if image.width() > width || image.height() > height {
            image.thumbnail(width, height)
        } else {
            image
        };
        let image = image.into_rgba8();
        let handle = Handle::from_rgba(image.width(), image.height(), image.into_raw());
        send(&sender, Message::CropPicture(item, handle));
    })
}

pub fn lyrics(item: u64, provider: Provider, track: TrackInfo) -> Task<Message> {
    spawn(move |sender| {
        let result: Result<Option<Lyrics>> = match provider {
            Provider::Lrclib => lyrics::fetch(&track),
            Provider::Genius => genius::fetch(&track),
        };
        send(
            &sender,
            Message::LyricsFetched(item, result.map_err(|e| e.to_string())),
        );
    })
}

/// Takes from the YouTube Music hit what Spotify does not give.
fn merge(track: &mut TrackInfo, found: &TrackInfo) {
    track.id.clone_from(&found.id);
    track.url.clone_from(&found.url);
    track.album = track.album.take().or_else(|| found.album.clone());
    track.year = track.year.or(found.year);
    track.track_number = track.track_number.or(found.track_number);
    if track.genres.is_empty() {
        track.genres.clone_from(&found.genres);
    }
    track.thumbnail = track.thumbnail.take().or_else(|| found.thumbnail.clone());
}

/// What the downloads running side by side take turns at.
#[derive(Default)]
struct Turns {
    /// The search for a Spotify track starts six yt-dlp of its own.
    search: Mutex<()>,
    /// By video id: two downloads of one video would write the same files.
    videos: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

fn download_one(
    tools: &Tools,
    turns: &Turns,
    mut request: Download,
    out_dir: &Path,
    cancel: &CancelToken,
    sender: &Sender,
) -> Result<PathBuf> {
    let item = request.item;
    let report = |stage| send(sender, Message::Stage(item, stage));
    if let Some(source) = &request.unmatched {
        report(Stage::Searching);
        let candidates = {
            let _turn = turns.search.lock().unwrap_or_else(PoisonError::into_inner);
            matching::find(tools, source, cancel)?
        };
        let best = candidates
            .first()
            .ok_or_else(|| Error::Tool("not found on YouTube Music".to_owned()))?;
        merge(&mut request.track, &best.track);
        send(sender, Message::Matched(item, Ok(candidates)));
    }

    let video = turns
        .videos
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(request.track.id.clone())
        .or_default()
        .clone();
    // Held until the file has its final name.
    let _turn = video.lock().unwrap_or_else(PoisonError::into_inner);
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }

    let mut last = None;
    report(Stage::Downloading(None));
    let path = ytdlp::download(
        tools,
        &request.track,
        request.format,
        request.quality,
        out_dir,
        cancel,
        |progress| {
            let now = percent(progress.downloaded, progress.total);
            if last != now {
                last = now;
                report(Stage::Downloading(now));
            }
        },
    )?;

    report(Stage::Tagging);
    // The track is worth keeping even if its cover cannot be had.
    let bytes = request.cover.or_else(|| {
        let url = request.track.thumbnail.as_deref()?;
        cover::fetch(url).ok().map(Arc::new)
    });
    let cover = bytes.and_then(|bytes| cover::prepare(&bytes, request.crop).ok());
    tags::write(&path, &request.track, cover.as_ref(), Some(&request.lyrics))?;
    tags::rename(&path, &request.track)
}

/// Downloads the tracks, `DOWNLOADS` at a time, until done or cancelled.
pub fn download(
    base: PathBuf,
    queue: Vec<Download>,
    out_dir: PathBuf,
    cancel: CancelToken,
) -> Task<Message> {
    spawn(move |sender| {
        let tools = Tools::new(base);
        let setup = ensure_tools(&tools, true, &sender).map_err(|e| e.to_string());
        let turns = Turns::default();
        let queue = Mutex::new(VecDeque::from(queue));
        thread::scope(|scope| {
            for _ in 0..DOWNLOADS {
                scope.spawn(|| {
                    while !cancel.is_cancelled() {
                        let next = queue
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .pop_front();
                        let Some(request) = next else {
                            break;
                        };
                        let item = request.item;
                        let result = setup.clone().and_then(|()| {
                            match download_one(&tools, &turns, request, &out_dir, &cancel, &sender)
                            {
                                Ok(path) => Ok(Some(path)),
                                Err(Error::Cancelled) => Ok(None),
                                Err(e) => Err(e.to_string()),
                            }
                        });
                        send(&sender, Message::Finished(item, result));
                    }
                });
            }
        });
        send(&sender, Message::QueueDone);
    })
}

pub fn update(base: PathBuf) -> Task<Message> {
    spawn(move |sender| {
        let tools = Tools::new(base);
        let result: Result<UpdateResult> = ensure_tools(&tools, false, &sender).and_then(|()| {
            let _guard = TOOLS.lock().unwrap_or_else(PoisonError::into_inner);
            ytdlp::update(&tools)
        });
        send(&sender, Message::Updated(result.map_err(|e| e.to_string())));
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(thumbnail: Option<&str>) -> TrackInfo {
        TrackInfo {
            id: "abc123".to_owned(),
            url: String::new(),
            title: String::new(),
            artists: Vec::new(),
            album: None,
            year: None,
            track_number: None,
            genres: Vec::new(),
            duration_secs: None,
            thumbnail: thumbnail.map(str::to_owned),
        }
    }

    #[test]
    fn a_youtube_clip_asks_for_the_biggest_frame() {
        let url = "https://i.ytimg.com/vi/abc123/hq720.jpg?sqp=x";
        for thumbnail in [None, Some(url)] {
            assert_eq!(
                frame_url(&clip(thumbnail)),
                "https://i.ytimg.com/vi/abc123/maxresdefault.jpg"
            );
        }
    }

    #[test]
    fn another_host_is_used_as_given() {
        let url = "https://example.com/frame.jpg";
        assert_eq!(frame_url(&clip(Some(url))), url);
    }
}
