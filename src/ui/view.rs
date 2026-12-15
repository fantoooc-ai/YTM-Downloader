use std::fmt;

use iced::widget::{
    button, checkbox, column, container, image, pick_list, radio, row, scrollable, space, text,
    text_editor, text_input,
};
use iced::{Center, Element, Fill};

use crate::backend::ytdlp::{Format, Quality};
use crate::settings::Storage;

use super::jobs::{Provider, Stage};
use super::strings::{self, Lang, Text};
use super::{Field, Item, LyricsStatus, Message, Spotify, State, Status};

const FORMATS: [Format; 5] = [
    Format::Opus,
    Format::M4a,
    Format::Mp3,
    Format::Flac,
    Format::Wav,
];
const LABEL_WIDTH: u32 = 130;
const THUMB: u32 = 48;
const COVER: u32 = 220;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Language {
    value: Option<Lang>,
    ui: Lang,
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.value {
            None => strings::text(self.ui, Text::AsSystem),
            Some(Lang::En) => "English",
            Some(Lang::Ru) => "Русский",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct FormatLabel {
    format: Format,
    ui: Lang,
}

impl fmt::Display for FormatLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.format {
            Format::Opus => write!(f, "Opus ({})", strings::text(self.ui, Text::Best)),
            Format::M4a => f.write_str("M4A"),
            Format::Mp3 => f.write_str("MP3"),
            Format::Flac => f.write_str("FLAC"),
            Format::Wav => f.write_str("WAV"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct QualityLabel {
    format: Format,
    quality: Quality,
    ui: Lang,
}

impl fmt::Display for QualityLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let t = |key| strings::text(self.ui, key);
        let kbps = t(Text::Kbps);
        let level = t(match self.quality {
            Quality::Best => Text::BestQuality,
            Quality::Medium => Text::MediumQuality,
            Quality::Low => Text::LowQuality,
        });
        // The bitrates of the streams YouTube serves without an account.
        match (self.format, self.quality) {
            (Format::Mp3, Quality::Best) => write!(f, "320 {kbps}"),
            (Format::Mp3, Quality::Medium) => write!(f, "192 {kbps}"),
            (Format::Mp3, Quality::Low) => write!(f, "128 {kbps}"),
            (Format::Opus, Quality::Medium) => write!(f, "{level} (~70 {kbps})"),
            (Format::Opus, Quality::Low) => write!(f, "{level} (~50 {kbps})"),
            (Format::M4a, Quality::Low) => write!(f, "{level} (~48 {kbps})"),
            _ => f.write_str(level),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Hit {
    index: usize,
    label: String,
}

impl fmt::Display for Hit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

pub(super) fn view(state: &State) -> Element<'_, Message> {
    let content = match &state.draft {
        Some((storage, _)) => settings_screen(state, *storage),
        None => column![
            top_bar(state),
            status_line(state),
            row![list(state), editor(state)].spacing(12).height(Fill),
            bottom_bar(state),
        ]
        .spacing(10)
        .into(),
    };
    container(content).padding(12).into()
}

fn language_list(state: &State, selected: Option<Lang>) -> Element<'_, Message> {
    let ui = state.lang();
    let options = [None, Some(Lang::En), Some(Lang::Ru)].map(|value| Language { value, ui });
    pick_list(
        options.to_vec(),
        Some(Language {
            value: selected,
            ui,
        }),
        |language: Language| Message::Language(language.value),
    )
    .into()
}

fn format_list(state: &State, selected: Format) -> Element<'_, Message> {
    let ui = state.lang();
    let options = FORMATS.map(|format| FormatLabel { format, ui });
    pick_list(
        options.to_vec(),
        Some(FormatLabel {
            format: selected,
            ui,
        }),
        |label: FormatLabel| Message::Format(label.format),
    )
    .into()
}

/// `None` for formats without quality levels.
fn quality_list(state: &State, format: Format, selected: Quality) -> Option<Element<'_, Message>> {
    let ui = state.lang();
    let label = |quality| QualityLabel {
        format,
        quality,
        ui,
    };
    let options: Vec<_> = format.qualities().iter().map(|&q| label(q)).collect();
    (!options.is_empty()).then(|| {
        pick_list(options, Some(label(selected)), |label: QualityLabel| {
            Message::Quality(label.quality)
        })
        .into()
    })
}

fn top_bar(state: &State) -> Element<'_, Message> {
    let t = |key| strings::text(state.lang(), key);
    let idle = !state.updating;
    let settings = &state.settings;
    let link = row![
        text_input(t(Text::LinkPlaceholder), &state.link)
            .on_input(Message::Link)
            .on_submit(Message::Add)
            .width(Fill),
        button(text(t(Text::Add))).on_press_maybe(idle.then_some(Message::Add)),
    ]
    .spacing(8)
    .align_y(Center);
    let mut options = row![format_list(state, settings.format)];
    if let Some(quality) = quality_list(state, settings.format, settings.quality) {
        options = options.push(quality);
    }
    let options = options
        .push(space().width(Fill))
        .push(language_list(state, settings.language))
        .push(
            button(text(t(Text::CheckUpdates)))
                .style(button::secondary)
                .on_press_maybe((!state.working() && idle).then_some(Message::CheckUpdates)),
        )
        .push(
            button(text(t(Text::Settings)))
                .style(button::secondary)
                .on_press_maybe((!state.working() && idle).then_some(Message::OpenSettings)),
        )
        .spacing(8)
        .align_y(Center);
    column![link, options].spacing(8).into()
}

fn status_line(state: &State) -> Element<'_, Message> {
    let t = |key| strings::text(state.lang(), key);
    let line = if let Some((name, percent)) = state.tool {
        let percent = percent.map(|p| format!(" {p}%")).unwrap_or_default();
        format!("{} {name}…{percent}", t(Text::Installing))
    } else if state.resolving > 0 {
        t(Text::Resolving).to_owned()
    } else {
        state.notice.clone().unwrap_or_default()
    };
    text(line).size(14).into()
}

fn status_text(lang: Lang, item: &Item) -> String {
    let t = |key| strings::text(lang, key);
    if item.loading {
        return t(Text::Loading).to_owned();
    }
    match &item.status {
        Status::Idle => String::new(),
        Status::Queued => t(Text::Queued).to_owned(),
        Status::Working(Stage::Searching) => t(Text::Searching).to_owned(),
        Status::Working(Stage::Downloading(percent)) => {
            let percent = percent.map(|p| format!(" {p}%")).unwrap_or_default();
            format!("{}{percent}", t(Text::Downloading))
        }
        Status::Working(Stage::Tagging) => t(Text::Tagging).to_owned(),
        Status::Done(path) => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            format!("{}: {name}", t(Text::Done))
        }
        Status::Failed(error) => error.clone(),
    }
}

fn thumbnail(item: &Item) -> Element<'_, Message> {
    match &item.cover {
        Some(cover) => {
            let handle = if item.square {
                &cover.square
            } else {
                &cover.full
            };
            image(handle.clone()).width(THUMB).height(THUMB).into()
        }
        None => container(text("♪"))
            .center_x(THUMB)
            .center_y(THUMB)
            .style(container::rounded_box)
            .into(),
    }
}

fn list(state: &State) -> Element<'_, Message> {
    let lang = state.lang();
    let rows = state.items.iter().map(|item| {
        let id = item.id;
        let label = column![
            text(&item.fields.title).size(14),
            text(&item.fields.artists).size(12),
            text(status_text(lang, item)).size(12),
        ];
        let style = if state.selected == Some(id) {
            button::secondary
        } else {
            button::text
        };
        row![
            checkbox(item.checked).on_toggle(move |checked| Message::Check(id, checked)),
            button(row![thumbnail(item), label].spacing(8).align_y(Center))
                .style(style)
                .width(Fill)
                .on_press(Message::Select(id)),
            button("×")
                .style(button::text)
                .on_press_maybe((!item.busy()).then_some(Message::Remove(id))),
        ]
        .spacing(4)
        .align_y(Center)
        .into()
    });
    let content: Element<'_, Message> = if state.items.is_empty() {
        text(strings::text(lang, Text::EmptyList)).into()
    } else {
        column(rows).spacing(4).into()
    };
    scrollable(content).width(380).height(Fill).into()
}

fn labeled<'a>(label: &'a str, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row![text(label).width(LABEL_WIDTH), content.into()]
        .spacing(8)
        .align_y(Center)
        .into()
}

fn editor(state: &State) -> Element<'_, Message> {
    let Some(item) = state.selected() else {
        return space().width(Fill).into();
    };
    let lang = state.lang();
    let t = |key| strings::text(lang, key);
    let editable = !item.loading && !item.busy();

    let input = |key, field: Field, value: &str| {
        let input = text_input("", value)
            .on_input_maybe(editable.then_some(move |v| Message::Edit(field, v)));
        labeled(t(key), input)
    };

    let mut cover = column![].spacing(6);
    if let Some(data) = &item.cover {
        let handle = if item.square {
            &data.square
        } else {
            &data.full
        };
        cover = cover.push(image(handle.clone()).width(COVER).height(COVER));
    }
    cover = cover
        .push(
            checkbox(item.square)
                .label(t(Text::SquareCover))
                .on_toggle_maybe(editable.then_some(Message::Square)),
        )
        .push(
            row![
                text_input(t(Text::CoverSource), &item.cover_input)
                    .on_input_maybe(editable.then_some(Message::CoverInput))
                    .on_submit_maybe(editable.then_some(Message::ApplyCover)),
                button(text(t(Text::Apply)))
                    .on_press_maybe(editable.then_some(Message::ApplyCover)),
            ]
            .spacing(8),
        );
    if let Some(error) = &item.cover_error {
        cover = cover.push(text(error).size(12).style(text::danger));
    }

    let mut content = column![
        cover,
        input(Text::Title, Field::Title, &item.fields.title),
        input(Text::Artists, Field::Artists, &item.fields.artists),
        input(Text::Album, Field::Album, &item.fields.album),
        input(Text::Year, Field::Year, &item.fields.year),
        input(Text::TrackNumber, Field::Number, &item.fields.number),
        input(Text::Genre, Field::Genres, &item.fields.genres),
    ]
    .spacing(8);

    if let Some(spotify) = &item.spotify {
        content = content.push(matched(lang, spotify, editable));
    }

    let status = match &item.lyrics_status {
        LyricsStatus::Idle => String::new(),
        LyricsStatus::Searching => t(Text::Searching).to_owned(),
        LyricsStatus::Found { synced: true } => t(Text::Synced).to_owned(),
        LyricsStatus::Found { synced: false } => String::new(),
        LyricsStatus::NotFound => t(Text::NotFound).to_owned(),
        LyricsStatus::Failed(error) => error.clone(),
    };
    let search = (editable && item.lyrics_status != LyricsStatus::Searching)
        .then_some([Provider::Lrclib, Provider::Genius]);
    let [lrclib, genius] = match search {
        Some(providers) => providers.map(|p| Some(Message::FetchLyrics(p))),
        None => [None, None],
    };
    let mut lyrics = text_editor(&item.lyrics).height(220);
    if editable {
        lyrics = lyrics.on_action(Message::LyricsAction);
    }
    content = content
        .push(
            row![
                text(t(Text::Lyrics)).width(LABEL_WIDTH),
                button("LRCLIB").on_press_maybe(lrclib),
                button("Genius").on_press_maybe(genius),
                text(status).size(12),
            ]
            .spacing(8)
            .align_y(Center),
        )
        .push(lyrics);

    // The padding keeps the scrollbar off the inputs.
    scrollable(container(content).padding([0, 14]))
        .width(Fill)
        .height(Fill)
        .into()
}

fn matched<'a>(lang: Lang, spotify: &'a Spotify, editable: bool) -> Element<'a, Message> {
    let t = |key| strings::text(lang, key);
    let idle = editable && !spotify.searching;
    let again = button(text(t(Text::SearchAgain)))
        .style(button::secondary)
        .on_press_maybe(idle.then_some(Message::Search));

    if spotify.searching {
        return labeled(t(Text::Match), text(t(Text::Searching)));
    }
    let Some(chosen) = spotify.candidates.get(spotify.chosen) else {
        let error = spotify.error.as_deref().unwrap_or_default();
        return labeled(t(Text::Match), row![text(error), again].spacing(8));
    };

    let hits: Vec<Hit> = spotify
        .candidates
        .iter()
        .enumerate()
        .map(|(index, hit)| {
            let secs = hit.track.duration_secs.unwrap_or_default() as u64;
            Hit {
                index,
                label: format!(
                    "{:.0}% · {} - {} ({}:{:02})",
                    hit.score * 100.0,
                    hit.track.artists.join(", "),
                    hit.track.title,
                    secs / 60,
                    secs % 60
                ),
            }
        })
        .collect();
    let selected = hits.get(spotify.chosen).cloned();
    let choose = pick_list(hits, selected, |hit: Hit| Message::Choose(hit.index)).width(Fill);
    let link = &chosen.track.url;
    column![
        labeled(t(Text::Match), choose),
        row![
            text(link).size(12),
            button(text(t(Text::CopyLink)))
                .style(button::secondary)
                .on_press(Message::CopyLink(link.clone())),
            again,
        ]
        .spacing(8)
        .align_y(Center),
    ]
    .spacing(6)
    .into()
}

fn bottom_bar(state: &State) -> Element<'_, Message> {
    let t = |key| strings::text(state.lang(), key);
    let count = state.items.iter().filter(|item| item.checked).count();
    let download = button(text(format!("{} ({count})", t(Text::Download))))
        .on_press_maybe(state.can_download().then_some(Message::Download));
    let mut bar = row![download].spacing(8).align_y(Center);
    if state.downloading.is_some() {
        bar = bar.push(
            button(text(t(Text::Cancel)))
                .style(button::danger)
                .on_press(Message::Cancel),
        );
    }
    bar.push(space().width(Fill))
        .push(text(&state.settings.download_dir).size(12))
        .into()
}

fn settings_screen(state: &State, storage: Storage) -> Element<'_, Message> {
    let Some((_, draft)) = &state.draft else {
        return space().into();
    };
    let t = |key| strings::text(state.lang(), key);
    let folder = |storage: Storage| {
        let dir = storage.data_dir().unwrap_or_default();
        text(dir.display().to_string()).size(12)
    };
    let mut buttons = row![button(text(t(Text::Save))).on_press(Message::SaveSettings)].spacing(8);
    if state.configured {
        buttons = buttons.push(
            button(text(t(Text::Cancel)))
                .style(button::secondary)
                .on_press(Message::CloseSettings),
        );
    }
    let quality = match quality_list(state, draft.format, draft.quality) {
        Some(list) => labeled(t(Text::Quality), list),
        None => space().into(),
    };
    let content = column![
        text(t(Text::Settings)).size(24),
        text(t(Text::StorageLabel)),
        radio(
            t(Text::StorageSystem),
            Storage::System,
            Some(storage),
            Message::Storage
        ),
        folder(Storage::System),
        radio(
            t(Text::StoragePortable),
            Storage::Portable,
            Some(storage),
            Message::Storage
        ),
        folder(Storage::Portable),
        labeled(
            t(Text::DownloadFolder),
            text_input("", &draft.download_dir).on_input(Message::DownloadDir),
        ),
        labeled(t(Text::Format), format_list(state, draft.format),),
        quality,
        labeled(t(Text::Language), language_list(state, draft.language)),
        buttons,
        text(state.notice.clone().unwrap_or_default()).style(text::danger),
    ]
    .spacing(12)
    .max_width(720);
    scrollable(content).width(Fill).height(Fill).into()
}
