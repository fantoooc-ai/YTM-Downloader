mod collapse;
mod crop;
mod icons;
mod jobs;
mod shape;
mod smooth;
pub mod strings;
mod theme;
mod trace;
mod view;
mod visible;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iced::animation::{Animation, Easing};
use iced::theme::Mode;
use iced::time::Instant;
use iced::widget::image::Handle;
use iced::widget::operation::scroll_to;
use iced::widget::scrollable::AbsoluteOffset;
use iced::widget::text_editor;
use iced::{Size, Subscription, Task, system, window};

use crate::backend::cover::Crop;
use crate::backend::link::{self, ParseError};
use crate::backend::lyrics::Lyrics;
use crate::backend::matching::Candidate;
use crate::backend::spotify::SpotifyTrack;
use crate::backend::ytdlp::{CancelToken, Format, Quality, TrackInfo, UpdateResult};
use crate::settings::{self, Redownload, Render, Settings, Storage};
use crop::{Preset, Selection};
use jobs::{CoverData, Entry, Loaded, Provider, Stage};
use strings::{Lang, Text};

pub struct State {
    settings: Settings,
    storage: Storage,
    system_lang: Lang,
    mode: Mode,
    /// The system title bar is off and the app draws its own buttons.
    frameless: bool,
    /// The renderer the program started with; a choice that differs needs a restart.
    render_at_start: Render,
    /// `false` until the first-launch screen is saved.
    configured: bool,
    /// The settings screen is open while this is set.
    draft: Option<Draft>,
    crop_dialog: Option<CropDialog>,
    clip_dialog: Option<ClipDialog>,
    redownload: Option<RedownloadDialog>,
    link: String,
    notice: Option<String>,
    /// 0 to 1 while a new notice fades in.
    notice_fade: Animation<f32>,
    /// A tool being downloaded, with its percentage.
    tool: Option<(&'static str, Option<u8>)>,
    items: Vec<Item>,
    selected: Option<u64>,
    /// The covers whose sharp preview is being made (by their bytes).
    sharpening: Vec<Arc<Vec<u8>>>,
    next_id: u64,
    resolving: u32,
    downloading: Option<CancelToken>,
    updating: bool,
    glides: [smooth::Glide; 3],
    /// Time of the last animation frame, while something glides.
    frame: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    System,
    Portable,
    Custom,
}

impl Place {
    fn index(self) -> f32 {
        match self {
            Place::System => 0.0,
            Place::Portable => 1.0,
            Place::Custom => 2.0,
        }
    }
}

/// The window that offers the clips of a song to take the cover from.
struct ClipDialog {
    item: u64,
    choices: Vec<jobs::ClipChoice>,
    /// 0 is the album art that is there now, then the clips in order.
    picked: usize,
}

/// The crop window while it is open. The item keeps its frame until Done.
struct CropDialog {
    item: u64,
    selection: Selection,
    /// A sharper copy of the picture, once it is decoded.
    picture: Option<Handle>,
    /// Where the thumb of the preset switch is: 0, 1 or 2, eased.
    thumb: Animation<f32>,
}

/// The question shown when a download includes tracks that are already Done.
struct RedownloadDialog {
    names: Vec<String>,
    remember: bool,
}

/// The settings screen before it is saved.
struct Draft {
    place: Place,
    /// Where the thumb of the storage switch is: 0, 1 or 2, eased.
    thumb: Animation<f32>,
    /// The same for the switch of what to do with tracks that are already Done.
    redownload_thumb: Animation<f32>,
    /// The same for the switch of the renderer.
    render_thumb: Animation<f32>,
    custom: String,
    settings: Settings,
}

impl Draft {
    fn of(storage: &Storage, settings: &Settings) -> Self {
        let (place, custom) = match storage {
            Storage::System => (Place::System, String::new()),
            Storage::Portable => (Place::Portable, String::new()),
            Storage::Custom(dir) => (Place::Custom, dir.display().to_string()),
        };
        Self {
            place,
            thumb: Animation::new(place.index())
                .duration(Duration::from_millis(220))
                .easing(Easing::EaseOutCubic),
            redownload_thumb: Animation::new(settings.redownload.index())
                .duration(Duration::from_millis(220))
                .easing(Easing::EaseOutCubic),
            render_thumb: Animation::new(settings.render.index())
                .duration(Duration::from_millis(220))
                .easing(Easing::EaseOutCubic),
            custom,
            settings: settings.clone(),
        }
    }

    fn storage(&self) -> Storage {
        match self.place {
            Place::System => Storage::System,
            Place::Portable => Storage::Portable,
            Place::Custom => Storage::Custom(settings::expand(&self.custom)),
        }
    }
}

struct Item {
    id: u64,
    checked: bool,
    loading: bool,
    track: TrackInfo,
    fields: Fields,
    spotify: Option<Spotify>,
    album: Option<String>,
    number: Option<u32>,
    cover: Option<CoverData>,
    /// The picture that is not shown, once the clip frame is found: the album
    /// art while the clip frame is shown, and the clip frame while the album
    /// art is.
    other_cover: Option<CoverData>,
    clip: Clip,
    /// 0 for the album art, 1 for the clip frame: the thumb of the switch.
    clip_thumb: Animation<f32>,
    cover_input: String,
    cover_error: Option<String>,
    crop: Selection,
    format: Format,
    quality: Quality,
    lyrics: text_editor::Content,
    lyrics_status: LyricsStatus,
    /// The shown percent of the download, eased toward the reported one.
    progress: Animation<f32>,
    /// 0 to 1 when the row has just been added; back to 0 while it is removed.
    appear: Animation<f32>,
    /// 0 to 1 while the cursor is over the row.
    hover: Animation<f32>,
    status: Status,
}

/// Where the search for the clip of a song stands.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Clip {
    Idle,
    Searching,
    Missing,
    /// Both pictures are there; `shown` says the clip frame is the one in use.
    Found {
        shown: bool,
    },
}

struct Spotify {
    source: SpotifyTrack,
    searching: bool,
    candidates: Vec<Candidate>,
    chosen: usize,
    error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum LyricsStatus {
    Idle,
    Searching,
    Found { synced: bool },
    NotFound,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
enum Status {
    Idle,
    Queued,
    Working(Stage),
    Done(PathBuf),
    Failed(String),
}

/// The editable tags as typed; parsed only when they are used.
#[derive(Debug, Clone, Default, PartialEq)]
struct Fields {
    title: String,
    artists: String,
    album: String,
    year: String,
    number: String,
    genres: String,
}

#[derive(Debug, Clone, Copy)]
pub enum Field {
    Title,
    Artists,
    Album,
    Year,
    Number,
    Genres,
}

#[derive(Debug, Clone)]
pub enum Message {
    Place(Place),
    CustomDir(String),
    DownloadDir(String),
    Format(Format),
    Quality(Quality),
    ItemFormat(Format),
    ItemQuality(Quality),
    SystemMode(Mode),
    SmoothScroll(bool),
    Redownload(Redownload),
    SetRender(Render),
    RedownloadRemember(bool),
    /// `true` downloads the Done tracks again, `false` leaves them out.
    RedownloadAnswer(bool),
    /// The wheel moved a pane: pixels down and the largest offset.
    Wheel(smooth::Pane, f32, f32),
    /// A pane scrolled by itself to this offset.
    Scrolled(smooth::Pane, f32),
    Frame(Instant),
    Language(Option<Lang>),
    OpenSettings,
    SaveSettings,
    CloseSettings,
    OwnButtons(bool),
    ClearOnCollection(bool),
    DragWindow,
    DragAnywhere(bool),
    ToggleMaximize,
    CheckAll(bool),
    RemoveAll,
    Minimize,
    CloseWindow,
    Resize(window::Direction),
    Link(String),
    Add,
    Resolved(Result<Vec<Entry>, String>),
    Loaded(u64, Box<Loaded>),
    Select(u64),
    Check(u64, bool),
    Remove(u64),
    Hover(u64, bool),
    Edit(Field, String),
    OpenCrop,
    CropPreset(Preset),
    CropFrame(Crop),
    CropPicture(u64, Handle),
    /// The sharp preview of the cover with these bytes, `None` when it failed.
    Sharp(Arc<Vec<u8>>, Option<(Handle, Size<u32>)>),
    /// A while after many tracks were dropped.
    TrimMemory,
    CropDone,
    CropCancel,
    CoverInput(String),
    ApplyCover,
    CoverLoaded(u64, Result<CoverData, String>),
    FindClip,
    ClipsFound(u64, Result<Vec<jobs::ClipChoice>, String>),
    ClipPick(usize),
    ClipCancel,
    ClipDone,
    ClipFound(u64, Result<Option<CoverData>, String>),
    ShowClip(bool),
    LyricsAction(text_editor::Action),
    FetchLyrics(Provider),
    /// Replace the details and the cover with what the source says now.
    Refetch,
    LyricsFetched(u64, Result<Option<Lyrics>, String>),
    Search,
    Matched(u64, Result<Vec<Candidate>, String>),
    Choose(usize),
    CopyLink(String),
    Download,
    Cancel,
    Stage(u64, Stage),
    Finished(u64, Result<Option<PathBuf>, String>),
    QueueDone,
    CheckUpdates,
    Updated(Result<UpdateResult, String>),
    ToolProgress(Option<(&'static str, Option<u8>)>),
}

const MIN_WINDOW: Size = Size::new(880.0, 560.0);
/// Tracks dropped at once (a cleared list, a replaced album) that are worth
/// giving their memory back for.
const BULK_DROP: usize = 8;

/// Gives the freed pages of the heap back to the system. glibc keeps them in
/// its arenas, so a cleared list of 300 tracks stayed about 20 MB larger than
/// an empty window.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn trim_memory() {
    unsafe extern "C" {
        fn malloc_trim(pad: usize) -> std::ffi::c_int;
    }
    // SAFETY: a plain glibc call that takes no pointers.
    unsafe { malloc_trim(0) };
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn trim_memory() {}

pub fn run() -> iced::Result {
    let loaded = settings::load();
    // Known before the window opens, so there is no flash of a title bar, and
    // iced picks its renderer from the environment as the window opens. One
    // already set (a test of the user's) wins.
    let frameless = loaded.as_ref().is_some_and(|(_, s)| s.own_window_buttons);
    if std::env::var_os("ICED_BACKEND").is_none() {
        let render = loaded.map_or(Render::default(), |(_, s)| s.render);
        // SAFETY: the first thing the program does, before any thread exists,
        // so nothing reads the environment at the same time.
        unsafe { std::env::set_var("ICED_BACKEND", render.backends()) };
    }
    // The first backend in the list is the one that is tried first.
    theme::flat_menu(std::env::var("ICED_BACKEND").is_ok_and(|list| {
        list.split(',')
            .next()
            .is_some_and(|b| b.trim() == "tiny-skia")
    }));
    iced::application(State::new, timed_update, timed_view)
        .title(|state: &State| strings::text(state.lang(), Text::AppTitle).to_owned())
        .theme(|state: &State| Some(theme::app(state.mode)))
        .subscription(|state: &State| {
            Subscription::batch([
                system::theme_changes().map(Message::SystemMode),
                if state.gliding() || trace::on() {
                    window::frames().map(Message::Frame)
                } else {
                    Subscription::none()
                },
            ])
        })
        .window(window::Settings {
            size: Size::new(1180.0, 780.0),
            min_size: Some(MIN_WINDOW),
            decorations: !frameless,
            ..window::Settings::default()
        })
        .run()
}

fn split_list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

impl Fields {
    fn of(track: &TrackInfo) -> Self {
        let number = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
        Self {
            title: track.title.clone(),
            artists: track.artists.join(", "),
            album: track.album.clone().unwrap_or_default(),
            year: number(track.year),
            number: number(track.track_number),
            genres: track.genres.join(", "),
        }
    }

    /// An empty title keeps the track's own one.
    fn apply(&self, track: &mut TrackInfo) {
        if !self.title.trim().is_empty() {
            self.title.trim().clone_into(&mut track.title);
        }
        track.artists = split_list(&self.artists);
        track.album = Some(self.album.trim().to_owned()).filter(|album| !album.is_empty());
        track.year = self.year.parse().ok();
        track.track_number = self.number.parse().ok();
        track.genres = split_list(&self.genres);
    }

    fn get_mut(&mut self, field: Field) -> &mut String {
        match field {
            Field::Title => &mut self.title,
            Field::Artists => &mut self.artists,
            Field::Album => &mut self.album,
            Field::Year => &mut self.year,
            Field::Number => &mut self.number,
            Field::Genres => &mut self.genres,
        }
    }

    /// Switches the values that came from the `old` search hit to the `new`
    /// one; anything else in the fields was typed or is Spotify's, and stays.
    fn adopt(&mut self, old: Option<&TrackInfo>, new: &TrackInfo) {
        let old = old.map(Fields::of).unwrap_or_default();
        let new = Fields::of(new);
        for field in [Field::Album, Field::Year, Field::Number, Field::Genres] {
            let (mut old, mut new) = (old.clone(), new.clone());
            let value = self.get_mut(field);
            if *value == *old.get_mut(field) {
                value.clone_from(new.get_mut(field));
            }
        }
    }
}

impl Item {
    fn new(id: u64, entry: &Entry, format: Format, quality: Quality) -> Self {
        let mut item = Self {
            id,
            checked: true,
            loading: true,
            track: entry.track.clone(),
            fields: Fields::default(),
            spotify: entry.spotify.clone().map(|source| Spotify {
                source,
                searching: false,
                candidates: Vec::new(),
                chosen: 0,
                error: None,
            }),
            album: entry.album.clone(),
            number: entry.number,
            cover: None,
            other_cover: None,
            clip: Clip::Idle,
            clip_thumb: Animation::new(0.0)
                .duration(Duration::from_millis(220))
                .easing(Easing::EaseOutCubic),
            cover_input: String::new(),
            cover_error: None,
            crop: Selection::of(Preset::Square),
            format,
            quality,
            lyrics: text_editor::Content::new(),
            lyrics_status: LyricsStatus::Idle,
            progress: Animation::new(0.0)
                .duration(Duration::from_millis(250))
                .easing(Easing::EaseOutCubic),
            appear: Animation::new(0.0)
                .duration(Duration::from_millis(200))
                .easing(Easing::EaseOutCubic),
            hover: Animation::new(0.0)
                .duration(Duration::from_millis(120))
                .easing(Easing::EaseOutCubic),
            status: Status::Idle,
        };
        item.fill_fields();
        item.appear.go_mut(1.0, Instant::now());
        item
    }

    /// A frame drawn on a picture of another size means nothing on this one.
    fn set_cover(&mut self, cover: Option<CoverData>) {
        let size = |cover: &Option<CoverData>| cover.as_ref().map(|c| c.size);
        if size(&self.cover) != size(&cover) {
            self.crop = Selection::of(self.crop.preset);
        }
        self.cover = cover;
        // The two pictures were of the old one.
        self.other_cover = None;
        self.clip = Clip::Idle;
        self.clip_thumb = Animation::new(0.0)
            .duration(Duration::from_millis(220))
            .easing(Easing::EaseOutCubic);
    }

    /// A song of YouTube Music, which may have a clip: a clip itself has no
    /// artists or album, and a Spotify item has its own picture.
    fn is_song(&self) -> bool {
        self.spotify.is_none() && (!self.track.artists.is_empty() || self.album.is_some())
    }

    /// Shows the other picture; a frame drawn on a picture of another size
    /// means nothing on this one.
    fn swap_cover(&mut self) {
        let size = |cover: &Option<CoverData>| cover.as_ref().map(|c| c.size);
        if size(&self.cover) != size(&self.other_cover) {
            self.crop = Selection::of(self.crop.preset);
        }
        std::mem::swap(&mut self.cover, &mut self.other_cover);
    }

    fn fill_fields(&mut self) {
        self.track.album = self.track.album.take().or_else(|| self.album.clone());
        self.track.track_number = self.track.track_number.or(self.number);
        self.fields = Fields::of(&self.track);
    }

    /// Queued or being downloaded: the job has its own copy of the data.
    fn busy(&self) -> bool {
        matches!(self.status, Status::Queued | Status::Working(_))
    }

    fn searching(&self) -> bool {
        self.spotify.as_ref().is_some_and(|s| s.searching)
    }

    /// Fading out of the list; the row is dropped when that is over.
    fn leaving(&self) -> bool {
        self.appear.value() == 0.0
    }

    /// Starts the fade-out. A leaving row can no longer be picked for a download.
    fn leave(&mut self) {
        self.checked = false;
        self.appear.go_mut(0.0, Instant::now());
    }

    fn edited(&self) -> TrackInfo {
        let mut track = self.track.clone();
        self.fields.apply(&mut track);
        track
    }

    /// What to search YouTube Music for, with the user's corrections.
    fn search_source(&self, spotify: &Spotify) -> SpotifyTrack {
        let edited = self.edited();
        SpotifyTrack {
            title: edited.title,
            artists: edited.artists,
            ..spotify.source.clone()
        }
    }

    /// Takes the search hit `index` as the audio to download.
    fn choose(&mut self, index: usize, old: Option<TrackInfo>) {
        let Some(spotify) = &mut self.spotify else {
            return;
        };
        let Some(hit) = spotify.candidates.get(index) else {
            return;
        };
        spotify.chosen = index;
        self.track.id.clone_from(&hit.track.id);
        self.track.url.clone_from(&hit.track.url);
        self.fields.adopt(old.as_ref(), &hit.track);
    }

    fn chosen(&self) -> Option<TrackInfo> {
        let spotify = self.spotify.as_ref()?;
        Some(spotify.candidates.get(spotify.chosen)?.track.clone())
    }

    fn request(&self) -> jobs::Download {
        jobs::Download {
            item: self.id,
            track: self.edited(),
            unmatched: self
                .spotify
                .as_ref()
                .filter(|s| s.candidates.is_empty())
                .map(|s| self.search_source(s)),
            cover: self.cover.as_ref().map(|c| c.bytes.clone()),
            crop: self.crop.crop,
            lyrics: self.lyrics.text().trim_end().to_owned(),
            format: self.format,
            quality: self.quality,
        }
    }
}

impl State {
    fn new() -> (Self, Task<Message>) {
        let loaded = settings::load();
        let configured = loaded.is_some();
        let (storage, settings) = loaded.unwrap_or((Storage::System, Settings::default()));
        let draft = (!configured).then(|| Draft::of(&storage, &settings));
        let frameless = settings.own_window_buttons;
        let render_at_start = settings.render;
        let state = Self {
            settings,
            storage,
            system_lang: Lang::system(),
            mode: Mode::None,
            frameless,
            render_at_start,
            configured,
            draft,
            crop_dialog: None,
            clip_dialog: None,
            redownload: None,
            link: String::new(),
            notice: None,
            notice_fade: Animation::new(1.0)
                .duration(Duration::from_millis(180))
                .easing(Easing::EaseOutCubic),
            tool: None,
            items: Vec::new(),
            selected: None,
            sharpening: Vec::new(),
            next_id: 0,
            resolving: 0,
            downloading: None,
            updating: false,
            glides: Default::default(),
            frame: None,
        };
        (state, system::theme().map(Message::SystemMode))
    }

    /// Something moves, so frames are wanted. Time is the last drawn frame, so
    /// the final frame is drawn before the animation counts as over.
    fn gliding(&self) -> bool {
        let now = self.frame.unwrap_or_else(Instant::now);
        self.glides.iter().any(smooth::Glide::moving)
            || self.notice_fade.is_animating(now)
            || self.items.iter().any(|item| {
                item.progress.is_animating(now)
                    || item.appear.is_animating(now)
                    || item.hover.is_animating(now)
                    || item.clip_thumb.is_animating(now)
                    || item.leaving()
            })
            || self.draft.as_ref().is_some_and(|draft| {
                draft.thumb.is_animating(now)
                    || draft.redownload_thumb.is_animating(now)
                    || draft.render_thumb.is_animating(now)
            })
            || self
                .crop_dialog
                .as_ref()
                .is_some_and(|dialog| dialog.thumb.is_animating(now))
    }

    fn lang(&self) -> Lang {
        let settings = self
            .draft
            .as_ref()
            .map_or(&self.settings, |draft| &draft.settings);
        settings.language.unwrap_or(self.system_lang)
    }

    fn base(&self) -> PathBuf {
        self.storage.data_dir().unwrap_or_default()
    }

    fn item(&mut self, id: u64) -> Option<&mut Item> {
        self.items.iter_mut().find(|item| item.id == id)
    }

    fn selected(&self) -> Option<&Item> {
        let id = self.selected?;
        self.items.iter().find(|item| item.id == id)
    }

    fn selected_mut(&mut self) -> Option<&mut Item> {
        let id = self.selected?;
        self.item(id)
    }

    /// Something is running yt-dlp, so it cannot be replaced.
    fn working(&self) -> bool {
        self.downloading.is_some()
            || self.resolving > 0
            || self.items.iter().any(|i| i.loading || i.searching())
    }

    fn can_download(&self) -> bool {
        self.downloading.is_none()
            && !self.updating
            && self.items.iter().any(|i| i.checked)
            && !self
                .items
                .iter()
                .any(|i| i.checked && (i.loading || i.searching()))
    }

    /// Starts the YouTube Music search for the selected Spotify track once.
    fn search_selected(&mut self) -> Task<Message> {
        let needed = self.selected().is_some_and(|item| {
            !item.loading
                && !item.busy()
                && item
                    .spotify
                    .as_ref()
                    .is_some_and(|s| !s.searching && s.candidates.is_empty() && s.error.is_none())
        });
        if needed && !self.updating {
            self.search()
        } else {
            Task::none()
        }
    }

    fn search(&mut self) -> Task<Message> {
        let base = self.base();
        let Some(item) = self.selected_mut() else {
            return Task::none();
        };
        let Some(spotify) = &item.spotify else {
            return Task::none();
        };
        let source = item.search_source(spotify);
        let id = item.id;
        if let Some(spotify) = &mut item.spotify {
            spotify.searching = true;
            spotify.error = None;
        }
        jobs::find(base, id, source)
    }

    /// Saves a change made outside the settings screen.
    fn save(&mut self) {
        if let Err(e) = settings::save(&self.storage, &self.settings) {
            self.notice = Some(e.to_string());
        }
    }
}

/// The app has one window.
fn toggle_decorations() -> Task<Message> {
    window::oldest().and_then(window::toggle_decorations)
}

/// Queues the checked tracks; without `again` the ones already Done stay out.
fn start_download(state: &mut State, again: bool) -> Task<Message> {
    let mut queue = Vec::new();
    let mut skipped = false;
    for item in state.items.iter_mut().filter(|item| item.checked) {
        if !again && matches!(item.status, Status::Done(_)) {
            item.checked = false;
            skipped = true;
            continue;
        }
        queue.push(item.request());
        item.status = Status::Queued;
    }
    let lang = state.lang();
    state.notice = skipped.then(|| strings::text(lang, Text::RedownloadSkipped).to_owned());
    if queue.is_empty() {
        return Task::none();
    }
    let cancel = CancelToken::default();
    state.downloading = Some(cancel.clone());
    jobs::download(
        state.base(),
        queue,
        settings::expand(&state.settings.download_dir),
        cancel,
    )
}

/// Starts the fade of a notice that just changed, then does the real work.
fn timed_view(state: &State) -> iced::Element<'_, Message> {
    trace::view(|| view::view(state))
}

fn timed_update(state: &mut State, message: Message) -> Task<Message> {
    trace::update(|| update(state, message))
}

fn update(state: &mut State, message: Message) -> Task<Message> {
    let before = state.notice.clone();
    let tracks = state.items.len();
    let task = handle(state, message);
    if state.notice.is_some() && state.notice != before {
        state.notice_fade = Animation::new(0.0)
            .duration(Duration::from_millis(180))
            .easing(Easing::EaseOutCubic);
        state.notice_fade.go_mut(1.0, Instant::now());
        state.frame.get_or_insert_with(Instant::now);
    }
    let trim = if tracks.saturating_sub(state.items.len()) >= BULK_DROP {
        jobs::trim_later()
    } else {
        Task::none()
    };
    Task::batch([task, sharpen(state), trim])
}

/// Only the selected track keeps a sharp preview: drops the others and makes
/// the missing ones.
fn sharpen(state: &mut State) -> Task<Message> {
    let selected = state.selected;
    let mut wanted = Vec::new();
    for item in &mut state.items {
        for cover in [&mut item.cover, &mut item.other_cover]
            .into_iter()
            .flatten()
        {
            if Some(item.id) != selected {
                cover.sharp = None;
            } else if cover.sharp.is_none()
                && !state
                    .sharpening
                    .iter()
                    .any(|pending| Arc::ptr_eq(pending, &cover.bytes))
            {
                wanted.push(cover.bytes.clone());
            }
        }
    }
    state.sharpening.extend(wanted.iter().cloned());
    Task::batch(wanted.into_iter().map(jobs::sharpen))
}

fn handle(state: &mut State, message: Message) -> Task<Message> {
    let lang = state.lang();
    match message {
        Message::Place(place) => {
            if let Some(draft) = &mut state.draft {
                draft.place = place;
                draft.thumb.go_mut(place.index(), Instant::now());
            }
        }
        Message::CustomDir(dir) => {
            if let Some(draft) = &mut state.draft {
                draft.custom = dir;
            }
        }
        Message::DownloadDir(dir) => {
            if let Some(draft) = &mut state.draft {
                draft.settings.download_dir = dir;
            }
        }
        Message::Format(format) => match &mut state.draft {
            Some(draft) => {
                draft.settings.format = format;
                draft.settings.quality = format.fit(draft.settings.quality);
            }
            None => {
                state.settings.format = format;
                state.settings.quality = format.fit(state.settings.quality);
                let quality = state.settings.quality;
                for item in state.items.iter_mut().filter(|item| !item.busy()) {
                    item.format = format;
                    item.quality = quality;
                }
                state.save();
            }
        },
        Message::Quality(quality) => match &mut state.draft {
            Some(draft) => draft.settings.quality = quality,
            None => {
                state.settings.quality = quality;
                for item in state.items.iter_mut().filter(|item| !item.busy()) {
                    item.quality = item.format.fit(quality);
                }
                state.save();
            }
        },
        Message::ItemFormat(format) => {
            if let Some(item) = state.selected_mut() {
                item.format = format;
                item.quality = format.fit(item.quality);
            }
        }
        Message::ItemQuality(quality) => {
            if let Some(item) = state.selected_mut() {
                item.quality = quality;
            }
        }
        Message::SystemMode(mode) => state.mode = mode,
        Message::Language(language) => match &mut state.draft {
            Some(draft) => draft.settings.language = language,
            None => {
                state.settings.language = language;
                state.save();
            }
        },
        Message::OpenSettings => {
            state.notice = None;
            state.draft = Some(Draft::of(&state.storage, &state.settings));
        }
        Message::CloseSettings => {
            state.notice = None;
            state.draft = None;
        }
        Message::SaveSettings => {
            let Some(draft) = &state.draft else {
                return Task::none();
            };
            let (storage, settings) = (draft.storage(), draft.settings.clone());
            let missing = if settings.download_dir.trim().is_empty() {
                Some(Text::EmptyFolder)
            } else if draft.place == Place::Custom && draft.custom.trim().is_empty() {
                Some(Text::EmptyCustomFolder)
            } else if storage != state.storage && (state.working() || state.updating) {
                Some(Text::StorageBusy)
            } else {
                None
            };
            if let Some(key) = missing {
                state.notice = Some(strings::text(lang, key).to_owned());
            } else if let Err(e) = settings::save(&storage, &settings) {
                state.notice = Some(e.to_string());
            } else {
                let toggle = settings.own_window_buttons != state.frameless;
                state.frameless = settings.own_window_buttons;
                state.storage = storage;
                state.settings = settings;
                state.configured = true;
                state.draft = None;
                state.notice = None;
                if toggle {
                    return toggle_decorations();
                }
            }
        }
        Message::ClearOnCollection(on) => {
            if let Some(draft) = &mut state.draft {
                draft.settings.clear_on_collection = on;
            }
        }
        Message::Redownload(choice) => {
            if let Some(draft) = &mut state.draft {
                draft.settings.redownload = choice;
                draft
                    .redownload_thumb
                    .go_mut(choice.index(), Instant::now());
            }
        }
        Message::SetRender(render) => {
            if let Some(draft) = &mut state.draft {
                draft.settings.render = render;
                draft.render_thumb.go_mut(render.index(), Instant::now());
            }
        }
        Message::RedownloadRemember(on) => {
            if let Some(dialog) = &mut state.redownload {
                dialog.remember = on;
            }
        }
        Message::RedownloadAnswer(again) => {
            let Some(dialog) = state.redownload.take() else {
                return Task::none();
            };
            let mut failed = None;
            if dialog.remember {
                state.settings.redownload = if again {
                    Redownload::Again
                } else {
                    Redownload::Skip
                };
                failed = settings::save(&state.storage, &state.settings).err();
            }
            let task = start_download(state, again);
            if let Some(e) = failed {
                state.notice = Some(e.to_string());
            }
            return task;
        }
        Message::SmoothScroll(on) => {
            if let Some(draft) = &mut state.draft {
                draft.settings.smooth_scroll = on;
            }
        }
        Message::Wheel(pane, dy, max) => state.glides[pane as usize].wheel(dy, max),
        Message::Scrolled(pane, offset) => state.glides[pane as usize].sync(offset),
        Message::Frame(now) => {
            trace::frame(now);
            let dt = state.frame.map_or(0.016, |last| {
                now.duration_since(last).as_secs_f32().min(0.05)
            });
            state.frame = Some(now);
            state
                .items
                .retain(|item| !item.leaving() || item.appear.is_animating(now));
            let moves = smooth::Pane::ALL.into_iter().filter_map(|pane| {
                let y = state.glides[pane as usize].step(dt)?;
                Some(scroll_to(
                    pane.id(),
                    AbsoluteOffset {
                        x: None,
                        y: Some(y),
                    },
                ))
            });
            let tasks: Vec<_> = moves.collect();
            if !state.gliding() {
                state.frame = None;
            }
            return Task::batch(tasks);
        }
        Message::OwnButtons(on) => {
            if let Some(draft) = &mut state.draft {
                draft.settings.own_window_buttons = on;
            }
        }
        Message::DragAnywhere(on) => {
            if let Some(draft) = &mut state.draft {
                draft.settings.drag_anywhere = on;
            }
        }
        Message::DragWindow => return window::oldest().and_then(window::drag),
        Message::ToggleMaximize => return window::oldest().and_then(window::toggle_maximize),
        Message::Minimize => return window::oldest().and_then(|id| window::minimize(id, true)),
        Message::CloseWindow => return window::oldest().and_then(window::close),
        Message::Resize(direction) => {
            return window::oldest().and_then(move |id| window::drag_resize(id, direction));
        }
        Message::Link(link) => state.link = link,
        Message::Add => match link::parse(&state.link) {
            Ok(link) if !state.updating => {
                state.link.clear();
                state.notice = None;
                state.resolving += 1;
                return jobs::resolve(state.base(), link);
            }
            Ok(_) | Err(ParseError::Empty) => {}
            Err(ParseError::Unsupported) => {
                state.notice = Some(strings::text(lang, Text::ErrorUnsupported).to_owned());
            }
        },
        Message::Resolved(result) => {
            state.resolving = state.resolving.saturating_sub(1);
            match result {
                Ok(entries) if entries.is_empty() => {
                    state.notice = Some(strings::text(lang, Text::NothingFound).to_owned());
                }
                Ok(entries) => {
                    // More than one track means an album or playlist. A running
                    // download keeps its list.
                    if state.settings.clear_on_collection
                        && entries.len() > 1
                        && state.downloading.is_none()
                    {
                        state.items.clear();
                        state.selected = None;
                    }
                    let mut requests = Vec::new();
                    for entry in entries {
                        let id = state.next_id;
                        state.next_id += 1;
                        state.items.push(Item::new(
                            id,
                            &entry,
                            state.settings.format,
                            state.settings.quality,
                        ));
                        state.selected.get_or_insert(id);
                        requests.push((id, entry));
                    }
                    return jobs::load(state.base(), requests);
                }
                Err(e) => state.notice = Some(e),
            }
        }
        Message::Loaded(id, loaded) => {
            if let Some(item) = state.item(id) {
                item.loading = false;
                item.track = loaded.track;
                item.set_cover(loaded.cover);
                if let (Some(spotify), Some(source)) = (&mut item.spotify, loaded.spotify) {
                    spotify.source = source;
                }
                item.fill_fields();
                if let Some(error) = loaded.error {
                    item.status = Status::Failed(error);
                }
                return state.search_selected();
            }
        }
        Message::Select(id) => {
            state.selected = Some(id);
            return state.search_selected();
        }
        Message::Check(id, checked) => {
            if let Some(item) = state.item(id) {
                item.checked = checked;
            }
        }
        Message::CheckAll(checked) => {
            for item in state.items.iter_mut().filter(|item| !item.leaving()) {
                item.checked = checked;
            }
        }
        Message::RemoveAll => {
            if state.downloading.is_none() {
                state.items.iter_mut().for_each(Item::leave);
                state.selected = None;
            }
        }
        Message::Remove(id) => {
            if let Some(item) = state.item(id) {
                item.leave();
            }
            if state.selected == Some(id) {
                state.selected = state
                    .items
                    .iter()
                    .find(|item| !item.leaving())
                    .map(|item| item.id);
                return state.search_selected();
            }
        }
        Message::Hover(id, over) => {
            if let Some(item) = state.item(id) {
                item.hover
                    .go_mut(if over { 1.0 } else { 0.0 }, Instant::now());
            }
        }
        Message::Edit(field, mut value) => {
            if matches!(field, Field::Year | Field::Number) {
                value.retain(|c| c.is_ascii_digit());
            }
            if let Some(item) = state.selected_mut() {
                *item.fields.get_mut(field) = value;
            }
        }
        Message::OpenCrop => {
            if let Some(item) = state.selected()
                && item.cover.is_some()
                && !item.loading
                && !item.busy()
            {
                let (id, selection) = (item.id, item.crop);
                let bytes = item.cover.as_ref().map(|cover| cover.bytes.clone());
                state.crop_dialog = Some(CropDialog {
                    item: id,
                    selection,
                    picture: None,
                    thumb: Animation::new(selection.preset.index())
                        .duration(Duration::from_millis(220))
                        .easing(Easing::EaseOutCubic),
                });
                if let Some(bytes) = bytes {
                    return jobs::crop_picture(id, bytes);
                }
            }
        }
        Message::CropPreset(preset) => {
            if let Some(dialog) = &mut state.crop_dialog
                && let Some(cover) = state
                    .items
                    .iter()
                    .find(|item| item.id == dialog.item)
                    .and_then(|item| item.cover.as_ref())
            {
                dialog.selection = dialog.selection.switch(preset, cover.size);
                dialog.thumb.go_mut(preset.index(), Instant::now());
            }
        }
        Message::CropFrame(frame) => {
            if let Some(dialog) = &mut state.crop_dialog {
                dialog.selection.crop = frame;
            }
        }
        Message::TrimMemory => trim_memory(),
        Message::Sharp(bytes, made) => {
            state
                .sharpening
                .retain(|pending| !Arc::ptr_eq(pending, &bytes));
            let selected = state.selected;
            for item in state
                .items
                .iter_mut()
                .filter(|item| Some(item.id) == selected)
            {
                for cover in [&mut item.cover, &mut item.other_cover]
                    .into_iter()
                    .flatten()
                    .filter(|cover| Arc::ptr_eq(&cover.bytes, &bytes))
                {
                    // A failed decode keeps the small picture, so it is not tried again.
                    cover.sharp = Some(
                        made.clone()
                            .unwrap_or_else(|| (cover.thumb.clone(), cover.thumb_size)),
                    );
                }
            }
        }
        Message::CropPicture(id, handle) => {
            if let Some(dialog) = &mut state.crop_dialog
                && dialog.item == id
            {
                dialog.picture = Some(handle);
            }
        }
        Message::CropDone => {
            if let Some(dialog) = state.crop_dialog.take()
                && let Some(item) = state.item(dialog.item)
                && !item.busy()
            {
                item.crop = dialog.selection;
            }
        }
        Message::CropCancel => state.crop_dialog = None,
        Message::CoverInput(input) => {
            if let Some(item) = state.selected_mut() {
                item.cover_input = input;
            }
        }
        Message::ApplyCover => {
            if let Some(item) = state.selected_mut()
                && !item.cover_input.trim().is_empty()
            {
                item.cover_error = None;
                return jobs::cover(item.id, item.cover_input.trim().to_owned());
            }
        }
        Message::CoverLoaded(id, result) => {
            if let Some(item) = state.item(id) {
                match result {
                    Ok(cover) => item.set_cover(Some(cover)),
                    Err(e) => item.cover_error = Some(e),
                }
                // A frame drawn on the old picture does not fit the new one.
                if state.crop_dialog.as_ref().is_some_and(|d| d.item == id) {
                    state.crop_dialog = None;
                }
            }
        }
        Message::FindClip => {
            let base = state.base();
            if let Some(item) = state.selected_mut()
                && item.is_song()
                && item.cover.is_some()
                && !item.loading
                && !item.busy()
                && matches!(item.clip, Clip::Idle | Clip::Missing)
            {
                item.clip = Clip::Searching;
                item.cover_error = None;
                return jobs::clips(base, item.id, item.track.clone());
            }
        }
        Message::ClipsFound(id, result) => {
            if let Some(item) = state.item(id) {
                match result {
                    Ok(choices) if !choices.is_empty() => {
                        item.clip = Clip::Idle;
                        let picked = usize::from(choices[0].likely);
                        state.clip_dialog = Some(ClipDialog {
                            item: id,
                            choices,
                            picked,
                        });
                    }
                    Ok(_) => item.clip = Clip::Missing,
                    Err(e) => {
                        item.clip = Clip::Missing;
                        item.cover_error = Some(e);
                    }
                }
            }
        }
        Message::ClipPick(index) => {
            if let Some(dialog) = &mut state.clip_dialog
                && index <= dialog.choices.len()
            {
                dialog.picked = index;
            }
        }
        Message::ClipCancel => state.clip_dialog = None,
        Message::ClipDone => {
            if let Some(dialog) = state.clip_dialog.take()
                && dialog.picked > 0
                && let Some(item) = state.item(dialog.item)
                && !item.busy()
            {
                item.clip = Clip::Searching;
                let url = dialog.choices[dialog.picked - 1].frame_url.clone();
                return jobs::clip_frame(dialog.item, url);
            }
        }
        Message::ClipFound(id, result) => {
            if let Some(item) = state.item(id) {
                match result {
                    Ok(Some(frame)) => {
                        // The old picture waits in `other_cover`.
                        item.other_cover = Some(frame);
                        item.swap_cover();
                        item.clip = Clip::Found { shown: true };
                        item.clip_thumb.go_mut(1.0, Instant::now());
                    }
                    Ok(None) => item.clip = Clip::Missing,
                    Err(e) => {
                        item.clip = Clip::Missing;
                        item.cover_error = Some(e);
                    }
                }
                if state.crop_dialog.as_ref().is_some_and(|d| d.item == id) {
                    state.crop_dialog = None;
                }
            }
        }
        Message::ShowClip(clip) => {
            if let Some(item) = state.selected_mut()
                && let Clip::Found { shown } = item.clip
                && shown != clip
                && !item.busy()
            {
                item.swap_cover();
                item.clip = Clip::Found { shown: clip };
                item.clip_thumb
                    .go_mut(if clip { 1.0 } else { 0.0 }, Instant::now());
            }
        }
        Message::LyricsAction(action) => {
            if let Some(item) = state.selected_mut() {
                item.lyrics.perform(action);
            }
        }
        Message::Refetch => {
            let base = state.base();
            if let Some(item) = state.selected_mut()
                && !item.loading
                && !item.busy()
            {
                item.loading = true;
                if matches!(item.status, Status::Failed(_)) {
                    item.status = Status::Idle;
                }
                let entry = Entry {
                    track: item.track.clone(),
                    spotify: item.spotify.as_ref().map(|s| s.source.clone()),
                    album: item.album.clone(),
                    number: item.number,
                    partial: true,
                    lookup_song: item.spotify.is_none(),
                };
                return jobs::load(base, vec![(item.id, entry)]);
            }
        }
        Message::FetchLyrics(provider) => {
            if let Some(item) = state.selected_mut() {
                item.lyrics_status = LyricsStatus::Searching;
                return jobs::lyrics(item.id, provider, item.edited());
            }
        }
        Message::LyricsFetched(id, result) => {
            if let Some(item) = state.item(id) {
                item.lyrics_status = match result {
                    // The download job already has its copy of the text.
                    Ok(Some(lyrics)) if !item.busy() => {
                        item.lyrics = text_editor::Content::with_text(&lyrics.text);
                        LyricsStatus::Found {
                            synced: lyrics.synced,
                        }
                    }
                    Ok(Some(_)) => LyricsStatus::Idle,
                    Ok(None) => LyricsStatus::NotFound,
                    Err(e) => LyricsStatus::Failed(e),
                };
            }
        }
        Message::Search => return state.search(),
        Message::Matched(id, result) => {
            if let Some(item) = state.item(id) {
                let old = item.chosen();
                let Some(spotify) = &mut item.spotify else {
                    return Task::none();
                };
                spotify.searching = false;
                match result {
                    Ok(candidates) => {
                        spotify.error = candidates
                            .is_empty()
                            .then(|| strings::text(lang, Text::NotFound).to_owned());
                        spotify.candidates = candidates;
                        item.choose(0, old);
                    }
                    Err(e) => spotify.error = Some(e),
                }
            }
        }
        Message::Choose(index) => {
            if let Some(item) = state.selected_mut() {
                let old = item.chosen();
                item.choose(index, old);
            }
        }
        Message::CopyLink(link) => return iced::clipboard::write(link),
        Message::Download => {
            if !state.can_download() {
                return Task::none();
            }
            let done = |item: &Item| item.checked && matches!(item.status, Status::Done(_));
            if state.items.iter().any(done) {
                match state.settings.redownload {
                    Redownload::Ask => {
                        let names = state.items.iter().filter(|item| done(item)).map(|item| {
                            let fields = &item.fields;
                            if fields.artists.is_empty() {
                                fields.title.clone()
                            } else {
                                format!("{} - {}", fields.artists, fields.title)
                            }
                        });
                        state.redownload = Some(RedownloadDialog {
                            names: names.collect(),
                            remember: false,
                        });
                        return Task::none();
                    }
                    Redownload::Again => {}
                    Redownload::Skip => return start_download(state, false),
                }
            }
            return start_download(state, true);
        }
        Message::Cancel => {
            if let Some(cancel) = &state.downloading {
                cancel.cancel();
            }
        }
        Message::Stage(id, stage) => {
            if let Some(item) = state.item(id) {
                if let Stage::Downloading(Some(percent)) = &stage {
                    item.progress.go_mut(f32::from(*percent), Instant::now());
                }
                item.status = Status::Working(stage);
            }
        }
        Message::Finished(id, result) => {
            if let Some(item) = state.item(id) {
                item.status = match result {
                    Ok(Some(path)) => {
                        item.checked = false;
                        Status::Done(path)
                    }
                    Ok(None) => Status::Idle,
                    Err(e) => Status::Failed(e),
                };
            }
        }
        Message::QueueDone => {
            state.downloading = None;
            for item in &mut state.items {
                if item.busy() {
                    item.status = Status::Idle;
                }
            }
        }
        Message::CheckUpdates => {
            if !state.working() {
                state.updating = true;
                state.notice = Some(strings::text(lang, Text::Checking).to_owned());
                return jobs::update(state.base());
            }
        }
        Message::Updated(result) => {
            state.updating = false;
            state.notice = Some(match result {
                Ok(UpdateResult::UpToDate(version)) => {
                    let current = strings::text(lang, Text::UpToDate);
                    format!("yt-dlp {version}: {current}")
                }
                Ok(UpdateResult::Updated { from, to }) => format!("yt-dlp {from} → {to}"),
                Err(e) => e,
            });
            return state.search_selected();
        }
        Message::ToolProgress(tool) => state.tool = tool,
    }
    Task::none()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(album: Option<&str>, year: Option<u32>) -> TrackInfo {
        TrackInfo {
            id: "yt".to_owned(),
            url: "https://music.youtube.com/watch?v=yt".to_owned(),
            title: "Song".to_owned(),
            artists: vec!["A".to_owned(), "B".to_owned()],
            album: album.map(str::to_owned),
            year,
            track_number: None,
            genres: Vec::new(),
            duration_secs: None,
            thumbnail: None,
        }
    }

    #[test]
    fn fields_round_trip() {
        let mut edited = track(Some("Album"), Some(2020));
        let mut fields = Fields::of(&edited);
        fields.apply(&mut edited);
        assert_eq!(edited, track(Some("Album"), Some(2020)));

        fields.title = "  ".to_owned();
        fields.artists = " C ,, D, ".to_owned();
        fields.album.clear();
        fields.apply(&mut edited);
        assert_eq!(edited.title, "Song");
        assert_eq!(edited.artists, ["C", "D"]);
        assert_eq!(edited.album, None);
    }

    #[test]
    fn another_hit_replaces_only_untouched_values() {
        let mut fields = Fields::of(&track(None, Some(1999)));
        let first = track(Some("First"), Some(2001));
        fields.adopt(None, &first);
        assert_eq!(
            (fields.album.as_str(), fields.year.as_str()),
            ("First", "1999")
        );
        fields.adopt(Some(&first), &track(Some("Second"), None));
        assert_eq!(
            (fields.album.as_str(), fields.year.as_str()),
            ("Second", "1999")
        );
        fields.album = "Mine".to_owned();
        fields.adopt(Some(&track(Some("Second"), None)), &first);
        assert_eq!(fields.album, "Mine");
    }
}
