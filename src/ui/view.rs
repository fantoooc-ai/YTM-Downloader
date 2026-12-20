use std::fmt;

use iced::time::Instant;
use iced::widget::{
    button, center, checkbox, column, container, image, mouse_area, opaque, pick_list,
    progress_bar, row, scrollable, space, stack, svg, text, text_editor, text_input, tooltip,
};
use iced::{Center, Element, Fill, Length, Padding, Size, mouse, window};

use crate::backend::cover::Crop;
use crate::backend::ytdlp::{Format, Quality};
use crate::settings::{Redownload, Render};

use super::collapse::collapse;
use super::crop::{self, Preset};
use super::icons;
use super::jobs::{CoverData, Provider, Stage};
use super::smooth::{self, Pane};
use super::strings::{self, Lang, Text};
use super::theme;
use super::visible;
use super::{
    Clip, ClipDialog, CropDialog, Draft, Field, Item, LyricsStatus, Message, Place,
    RedownloadDialog, Spotify, State, Status,
};

const FORMATS: [Format; 5] = [
    Format::Opus,
    Format::M4a,
    Format::Mp3,
    Format::Flac,
    Format::Wav,
];
// The list gets about 38% of the width so that the editor stays usable at the
// minimum window size.
const LIST_PORTION: u16 = 5;
const EDITOR_PORTION: u16 = 8;
const THUMB: u32 = 44;
// The width of the check and remove cells of a list row. Fixed, because a cell
// that is `Fill` high but `Shrink` wide is laid out before the track button and
// gets a height of 0; a fixed width defers it until the row height is known.
const CELL: f32 = 34.0;
const COVER: u32 = 220;
// The crop window: the picture box and the square of the result beside it.
const CROP_PICTURE: Size = Size::new(440.0, 300.0);
const CROP_RESULT: u32 = 140;
// The picture of a card of the clip window.
const CLIP_CARD: Size = Size::new(190.0, 107.0);
// The dark border around the picture.
const MATTE: f32 = 8.0;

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

// Small building blocks

fn pick<'a, L>(
    options: Vec<L>,
    selected: L,
    on_select: impl Fn(L) -> Message + 'a,
) -> Element<'a, Message>
where
    L: Clone + PartialEq + fmt::Display + 'a,
{
    pick_list(options, Some(selected), on_select)
        .text_size(13)
        .padding([6, 10])
        .style(theme::pick)
        .menu_style(theme::menu)
        .into()
}

/// A caption above a control.
fn field<'a>(label: &'a str, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    column![text(label).size(12).style(theme::muted), content.into()]
        .spacing(5)
        .into()
}

fn input<'a>(value: &'a str, on_input: Option<fn(String) -> Message>) -> Element<'a, Message> {
    text_input("", value)
        .size(14)
        .on_input_maybe(on_input)
        .padding(10)
        .style(theme::input)
        .into()
}

fn card<'a>(content: impl Into<Element<'a, Message>>) -> container::Container<'a, Message> {
    container(content).padding(16).style(theme::card)
}

fn pill<'a>(
    label: &'a str,
    style: fn(&iced::Theme, button::Status) -> button::Style,
) -> button::Button<'a, Message> {
    button(text(label).size(14)).padding([7, 14]).style(style)
}

/// A square glass button as tall as a `pill` (the line of its 14 px text plus
/// the padding), with a tooltip.
fn icon_button<'a>(icon: svg::Handle, tip: &'a str, on_press: Message) -> Element<'a, Message> {
    const LINE: f32 = 14.0 * 1.3;
    let button = button(svg(icon).width(LINE).height(LINE).style(theme::icon))
        .padding(7)
        .style(theme::glass)
        .on_press(on_press);
    tooltip(
        button,
        container(text(tip).size(12))
            .padding([4, 8])
            .style(theme::dialog),
        tooltip::Position::Bottom,
    )
    .gap(6)
    .into()
}

// Pickers

fn format_pick<'a>(
    ui: Lang,
    selected: Format,
    on_select: fn(Format) -> Message,
) -> Element<'a, Message> {
    let label = |format| FormatLabel { format, ui };
    let options = FORMATS.map(label).to_vec();
    pick(options, label(selected), move |l: FormatLabel| {
        on_select(l.format)
    })
}

/// `None` for formats without quality levels.
fn quality_pick<'a>(
    ui: Lang,
    format: Format,
    selected: Quality,
    on_select: fn(Quality) -> Message,
) -> Option<Element<'a, Message>> {
    let label = |quality| QualityLabel {
        format,
        quality,
        ui,
    };
    let options: Vec<_> = format.qualities().iter().map(|&q| label(q)).collect();
    (!options.is_empty()).then(|| {
        pick(options, label(selected), move |l: QualityLabel| {
            on_select(l.quality)
        })
    })
}

fn language_pick<'a>(ui: Lang, selected: Option<Lang>) -> Element<'a, Message> {
    let label = |value| Language { value, ui };
    let options = [None, Some(Lang::En), Some(Lang::Ru)].map(label).to_vec();
    pick(options, label(selected), |l: Language| {
        Message::Language(l.value)
    })
}

/// A row of choices with a thumb that slides to the chosen one. Each choice is
/// an icon, a label, whether it is chosen and what pressing it does (`None`
/// locks it). `position` is the eased index of the chosen one.
fn segmented<'a>(
    choices: Vec<(svg::Handle, &'static str, bool, Option<Message>)>,
    position: f32,
) -> Element<'a, Message> {
    let count = choices.len() as f32;
    let cells = choices
        .into_iter()
        .map(|(icon, label, active, press)| -> Element<'a, Message> {
            let content = row![
                svg(icon)
                    .width(16)
                    .height(16)
                    .style(theme::segment_icon(active)),
                text(label).size(14),
            ]
            .spacing(8)
            .align_y(Center);
            button(container(content).center_x(Fill))
                .padding([10, 14])
                .width(Fill)
                .style(theme::segment(active))
                .on_press_maybe(press)
                .into()
        });
    // Cells touch, so the thumb is exactly one cell wide and moves in cells.
    // A portion of 0 would make the slot take the whole width, so at least 1.
    let portion = |share: f32| Length::FillPortion(((share * 1000.0).round() as u16).max(1));
    let thumb = row![
        space().width(portion(position)),
        container(space())
            .style(theme::thumb)
            .width(portion(1.0))
            .height(Fill),
        space().width(portion(count - 1.0 - position)),
    ];
    container(stack![row(cells), thumb])
        .padding(4)
        .style(theme::track)
        .into()
}

// Screens

pub(super) fn view(state: &State) -> Element<'_, Message> {
    let body: Element<'_, Message> = match &state.draft {
        Some(draft) if state.frameless => column![title_bar(state), settings_screen(state, draft)]
            .spacing(14)
            .height(Fill)
            .into(),
        Some(draft) => settings_screen(state, draft),
        None => column![
            header(state),
            link_bar(state),
            status_line(state),
            row![list(state), editor(state)].spacing(16).height(Fill),
            footer(state),
        ]
        .spacing(14)
        .into(),
    };
    let page = container(body)
        .padding(20)
        .width(Fill)
        .height(Fill)
        .style(theme::backdrop);
    // Only a press that no widget took reaches the area, so buttons, fields and
    // scrollbars keep working.
    let page: Element<'_, Message> = if cfg!(target_os = "linux") && state.settings.drag_anywhere {
        mouse_area(page).on_press(Message::DragWindow).into()
    } else {
        page.into()
    };
    let page: Element<'_, Message> = match state
        .crop_dialog
        .as_ref()
        .and_then(|dialog| crop_window(state, dialog))
    {
        Some(window) => stack![page, opaque(center(opaque(window)).style(theme::scrim))].into(),
        None => page,
    };
    let page: Element<'_, Message> = match state
        .clip_dialog
        .as_ref()
        .and_then(|dialog| clip_window(state, dialog))
    {
        Some(window) => stack![page, opaque(center(opaque(window)).style(theme::scrim))].into(),
        None => page,
    };
    let page: Element<'_, Message> = match state.redownload.as_ref() {
        Some(dialog) => stack![
            page,
            opaque(center(opaque(redownload_window(state, dialog))).style(theme::scrim))
        ]
        .into(),
        None => page,
    };
    if state.frameless {
        stack![page, resize_edges()].into()
    } else {
        page
    }
}

/// Asks whether the tracks that are already Done are downloaded again.
fn redownload_window<'a>(state: &'a State, dialog: &'a RedownloadDialog) -> Element<'a, Message> {
    const SHOWN: usize = 5;
    let t = |key| strings::text(state.lang(), key);
    let mut names = column(
        dialog
            .names
            .iter()
            .take(SHOWN)
            .map(|name| -> Element<'a, Message> { text(name).size(13).into() }),
    )
    .spacing(2);
    if dialog.names.len() > SHOWN {
        names = names.push(text("…").size(13).style(theme::muted));
    }
    let buttons = row![
        space().width(Fill),
        pill(t(Text::Skip), theme::glass).on_press(Message::RedownloadAnswer(false)),
        pill(t(Text::DownloadAgain), theme::primary).on_press(Message::RedownloadAnswer(true)),
    ]
    .spacing(8);
    let content = column![
        text(t(Text::RedownloadTitle)).size(15),
        names,
        text(t(Text::RedownloadQuestion))
            .size(13)
            .style(theme::muted),
        checkbox(dialog.remember)
            .label(t(Text::RedownloadRemember))
            .size(18)
            .text_size(13)
            .style(theme::check)
            .on_toggle(Message::RedownloadRemember),
        buttons,
    ]
    .spacing(12)
    .width(380);
    container(content).padding(16).style(theme::dialog).into()
}

/// A title cut to fit a card.
fn short(title: &str) -> String {
    const MAX: usize = 26;
    if title.chars().count() <= MAX {
        title.to_owned()
    } else {
        title.chars().take(MAX - 1).chain(['…']).collect()
    }
}

/// The window over the app that offers the clips of a song; `None` when its
/// track is gone.
fn clip_window<'a>(state: &'a State, dialog: &'a ClipDialog) -> Option<Element<'a, Message>> {
    let cover = state
        .items
        .iter()
        .find(|item| item.id == dialog.item)?
        .cover
        .as_ref()?;
    let t = |key| strings::text(state.lang(), key);
    let card = |index: usize, picture: Element<'a, Message>, title: String, detail: String| {
        button(
            column![
                picture,
                text(title).size(13),
                text(detail).size(12).style(theme::muted)
            ]
            .spacing(4)
            .width(CLIP_CARD.width),
        )
        .padding(6)
        .style(theme::choice(dialog.picked == index))
        .on_press(Message::ClipPick(index))
        .into()
    };
    let album = container(cover_picture(
        cover,
        Crop::None,
        CLIP_CARD.height as u32,
        6.0,
    ))
    .center_x(CLIP_CARD.width)
    .center_y(CLIP_CARD.height)
    .style(theme::matte);
    let mut cards: Vec<Element<'a, Message>> = vec![card(
        0,
        album.into(),
        t(Text::PictureAlbum).to_owned(),
        t(Text::ClipCurrent).to_owned(),
    )];
    for (index, choice) in dialog.choices.iter().enumerate() {
        let picture: Element<'a, Message> = match &choice.picture {
            Some((handle, _)) => image(handle.clone())
                .width(CLIP_CARD.width)
                .height(CLIP_CARD.height)
                .border_radius(6.0)
                .into(),
            None => container(space())
                .width(CLIP_CARD.width)
                .height(CLIP_CARD.height)
                .style(theme::matte)
                .into(),
        };
        let picture = if index == 0 && choice.likely {
            let tag = container(text(t(Text::ClipBest)).size(11))
                .padding([2, 8])
                .style(theme::badge);
            stack![picture, container(tag).padding(6)].into()
        } else {
            picture
        };
        let length = choice
            .duration_secs
            .map(|secs| format!("{}:{:02}", secs as u64 / 60, secs as u64 % 60))
            .unwrap_or_default();
        cards.push(card(index + 1, picture, short(&choice.title), length));
    }
    let mut rows = column![].spacing(10);
    let mut cards = cards.into_iter();
    loop {
        let line: Vec<_> = cards.by_ref().take(3).collect();
        if line.is_empty() {
            break;
        }
        rows = rows.push(row(line).spacing(10));
    }
    let buttons = row![
        space().width(Fill),
        pill(t(Text::Cancel), theme::glass).on_press(Message::ClipCancel),
        pill(t(Text::Done), theme::primary).on_press(Message::ClipDone),
    ]
    .spacing(8);
    let content = column![text(t(Text::ClipChoose)).size(15), rows, buttons]
        .spacing(14)
        .width(3.0 * (CLIP_CARD.width + 12.0) + 20.0);
    Some(container(content).padding(16).style(theme::dialog).into())
}

/// The crop window over the app; `None` when its track is gone.
fn crop_window<'a>(state: &'a State, dialog: &'a CropDialog) -> Option<Element<'a, Message>> {
    let cover = state
        .items
        .iter()
        .find(|item| item.id == dialog.item)?
        .cover
        .as_ref()?;
    let t = |key| strings::text(state.lang(), key);
    let picture = crop::cropper(
        dialog.picture.as_ref().unwrap_or(cover.shown().0).clone(),
        cover.size,
        dialog.selection,
        CROP_PICTURE,
        Some(Message::CropFrame),
    );
    let result = column![
        text(t(Text::CropResult)).size(12).style(theme::muted),
        cover_picture(cover, dialog.selection.crop, CROP_RESULT, 8.0),
    ]
    .spacing(5);
    let choice = |preset, icon, label| {
        (
            icon,
            label,
            dialog.selection.preset == preset,
            Some(Message::CropPreset(preset)),
        )
    };
    let position = dialog
        .thumb
        .interpolate_with(|index| index, state.frame.unwrap_or_else(Instant::now));
    let presets = segmented(
        vec![
            choice(Preset::Square, icons::square(), t(Text::CropSquare)),
            choice(Preset::Original, icons::picture(), t(Text::CropOriginal)),
            choice(Preset::Free, icons::free_frame(), t(Text::CropFree)),
        ],
        position,
    );
    let buttons = row![
        space().width(Fill),
        pill(t(Text::Cancel), theme::glass).on_press(Message::CropCancel),
        pill(t(Text::Done), theme::primary).on_press(Message::CropDone),
    ]
    .spacing(8);
    let content = column![
        text(t(Text::Cover)).size(15),
        row![
            container(container(picture).padding(MATTE).style(theme::matte))
                .center_x(CROP_PICTURE.width + 2.0 * MATTE)
                .center_y(CROP_PICTURE.height + 2.0 * MATTE),
            result,
        ]
        .spacing(16),
        presets,
        buttons,
    ]
    .spacing(14)
    .width(CROP_PICTURE.width + 2.0 * MATTE + 16.0 + CROP_RESULT as f32);
    Some(container(content).padding(16).style(theme::dialog).into())
}

/// Minimise, maximise and close, for a window without a system title bar.
fn window_buttons<'a>() -> Element<'a, Message> {
    let button = |label: &'static str, message| {
        iced::widget::button(text(label).size(15).center())
            .width(34)
            .padding([4, 0])
            .style(theme::ghost)
            .on_press(message)
    };
    row![
        button("–", Message::Minimize),
        button("□", Message::ToggleMaximize),
        button("×", Message::CloseWindow),
    ]
    .spacing(2)
    .into()
}

/// Pressing it moves the window; a double click maximises.
fn draggable<'a>(bar: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    mouse_area(bar)
        .on_press(Message::DragWindow)
        .on_double_click(Message::ToggleMaximize)
        .into()
}

/// The top bar of the settings screen when it has no header of its own.
fn title_bar(state: &State) -> Element<'_, Message> {
    let title = text(strings::text(state.lang(), Text::AppTitle)).size(16);
    draggable(
        row![title, space().width(Fill), window_buttons()]
            .spacing(10)
            .align_y(Center),
    )
}

/// Invisible strips along the window edges that start a resize.
fn resize_edges<'a>() -> Element<'a, Message> {
    const EDGE: u32 = 5;
    const CORNER: u32 = 12;
    let zone = |width: Length, height: Length, direction, interaction| {
        mouse_area(space().width(width).height(height))
            .on_press(Message::Resize(direction))
            .interaction(interaction)
    };
    let (c, e) = (Length::Fixed(CORNER as f32), Length::Fixed(EDGE as f32));
    column![
        row![
            zone(
                c,
                c,
                window::Direction::NorthWest,
                mouse::Interaction::ResizingDiagonallyDown
            ),
            zone(
                Fill,
                e,
                window::Direction::North,
                mouse::Interaction::ResizingVertically
            ),
            zone(
                c,
                c,
                window::Direction::NorthEast,
                mouse::Interaction::ResizingDiagonallyUp
            ),
        ],
        row![
            zone(
                e,
                Fill,
                window::Direction::West,
                mouse::Interaction::ResizingHorizontally
            ),
            space().width(Fill),
            zone(
                e,
                Fill,
                window::Direction::East,
                mouse::Interaction::ResizingHorizontally
            ),
        ]
        .height(Fill),
        row![
            zone(
                c,
                c,
                window::Direction::SouthWest,
                mouse::Interaction::ResizingDiagonallyUp
            ),
            zone(
                Fill,
                e,
                window::Direction::South,
                mouse::Interaction::ResizingVertically
            ),
            zone(
                c,
                c,
                window::Direction::SouthEast,
                mouse::Interaction::ResizingDiagonallyDown
            ),
        ]
        .align_y(iced::Bottom),
    ]
    .into()
}

fn header(state: &State) -> Element<'_, Message> {
    let t = |key| strings::text(state.lang(), key);
    let idle = !state.working() && !state.updating;
    let bar = row![
        text(t(Text::AppTitle)).size(16),
        space().width(Fill),
        language_pick(state.lang(), state.settings.language),
        pill(t(Text::CheckUpdates), theme::glass)
            .on_press_maybe(idle.then_some(Message::CheckUpdates)),
        icon_button(icons::settings(), t(Text::Settings), Message::OpenSettings),
    ]
    .spacing(10)
    .align_y(Center);
    if state.frameless {
        return draggable(bar.push(window_buttons()));
    }
    draggable(bar)
}

fn link_bar(state: &State) -> Element<'_, Message> {
    let t = |key| strings::text(state.lang(), key);
    row![
        text_input(t(Text::LinkPlaceholder), &state.link)
            .on_input(Message::Link)
            .on_submit(Message::Add)
            .size(14)
            .padding(10)
            .style(theme::input)
            .width(Fill),
        button(text(t(Text::Add)).size(14))
            .padding([9, 20])
            .style(theme::primary)
            .on_press_maybe((!state.updating).then_some(Message::Add)),
    ]
    .spacing(10)
    .align_y(Center)
    .into()
}

fn status_line(state: &State) -> Element<'_, Message> {
    let t = |key| strings::text(state.lang(), key);
    if let Some((name, percent)) = state.tool {
        let label = percent.map(|p| format!(" {p}%")).unwrap_or_default();
        let line = text(format!("{} {name}…{label}", t(Text::Installing)))
            .size(13)
            .style(theme::highlight);
        return match percent {
            Some(p) => column![
                line,
                progress_bar(0.0..=100.0, f32::from(p))
                    .girth(4)
                    .style(theme::bar)
            ]
            .spacing(4)
            .into(),
            None => line.into(),
        };
    }
    let line = if state.resolving > 0 {
        t(Text::Resolving).to_owned()
    } else {
        state.notice.clone().unwrap_or_default()
    };
    if line.is_empty() {
        return space().height(0).into();
    }
    let alpha = state
        .notice_fade
        .interpolate_with(|shown| shown, state.frame.unwrap_or_else(Instant::now));
    text(line).size(13).style(theme::muted_faded(alpha)).into()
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

/// What the cover will be once cropped, fitted into a `size` square.
fn cover_picture(cover: &CoverData, crop: Crop, size: u32, radius: f32) -> Element<'_, Message> {
    let (handle, picture_size) = cover.shown();
    let part = crop::area(crop, picture_size);
    // Sized to the part itself: in a wider widget the cut off rest of the
    // picture would show.
    let scale = size as f32 / part.width.max(part.height) as f32;
    let (width, height) = (part.width as f32 * scale, part.height as f32 * scale);
    // The CPU renderer ignores `crop` and `border_radius`, so the part is cut
    // and rounded in advance: at twice the shown size (a 2x screen stays
    // sharp), but never above the pixels the part has.
    let baked = (scale * 2.0).min(1.0);
    let out = Size::new(
        ((part.width as f32 * baked).round() as u32).max(1),
        ((part.height as f32 * baked).round() as u32).max(1),
    );
    let shown = match cover.shaped(handle, part, out, radius * baked / scale) {
        Some(picture) => image(picture).width(width).height(height),
        None => image(handle.clone())
            .crop(part)
            .width(width)
            .height(height)
            .border_radius(radius),
    };
    container(shown).center_x(size).center_y(size).into()
}

fn cover_image(item: &Item, size: u32, radius: f32) -> Element<'_, Message> {
    match &item.cover {
        Some(cover) => cover_picture(cover, item.crop.crop, size, radius),
        None => container(text("♪").size(size / 3))
            .center_x(size)
            .center_y(size)
            .style(theme::placeholder)
            .into(),
    }
}

/// The rows near the visible part, and a spacer for each run of the others.
fn list_rows(state: &State) -> Vec<Element<'_, Message>> {
    let now = state.frame.unwrap_or_else(Instant::now);
    let offset = state.glides[Pane::List as usize].offset();
    // A row that animates is not `ROW` high, so it is built wherever it is.
    let animating = |index: usize| {
        let item = &state.items[index];
        item.leaving() || item.appear.is_animating(now)
    };
    visible::plan(state.items.len(), offset, animating)
        .into_iter()
        .map(|slot| match slot {
            visible::Slot::Row(index) => list_row(state, &state.items[index]),
            visible::Slot::Skip(rows) => space().height(visible::skipped_height(rows)).into(),
        })
        .collect()
}

fn list_row<'a>(state: &'a State, item: &'a Item) -> Element<'a, Message> {
    let lang = state.lang();
    let id = item.id;
    let status = status_text(lang, item);
    let status_style: fn(&iced::Theme) -> text::Style = match item.status {
        Status::Done(_) => theme::success,
        Status::Failed(_) => theme::danger_text,
        Status::Queued | Status::Working(_) => theme::highlight,
        Status::Idle => theme::muted,
    };
    let now = state.frame.unwrap_or_else(Instant::now);
    // A new row rises into place and its text fades in.
    let appear = item.appear.interpolate_with(|shown| shown, now);
    let hover = item.hover.interpolate_with(|shown| shown, now);
    let live = !item.leaving();
    let mut info = column![
        text(&item.fields.title)
            .size(14)
            .style(theme::text_faded(appear)),
        text(&item.fields.artists)
            .size(12)
            .style(theme::muted_faded(appear)),
        text(status).size(12).style(status_style),
    ]
    .spacing(1)
    .width(Fill);
    if let Status::Working(Stage::Downloading(Some(_))) = item.status {
        info = info.push(
            progress_bar(
                0.0..=100.0,
                item.progress
                    .interpolate_with(|shown| shown, state.frame.unwrap_or_else(Instant::now)),
            )
            .girth(3)
            .style(theme::bar),
        );
    }
    let selected = state.selected == Some(id);
    // The whole cell toggles; a press on the box itself is taken by the box.
    let check = button(
        container(
            checkbox(item.checked)
                .style(theme::check)
                .on_toggle_maybe(live.then_some(move |checked| Message::Check(id, checked))),
        )
        .center(Fill),
    )
    .width(CELL)
    .height(Fill)
    .padding(0)
    .style(theme::ghost)
    .on_press_maybe(live.then_some(Message::Check(id, !item.checked)));
    let remove = button(container(text("×").size(16)).center(Fill))
        .width(CELL)
        .height(Fill)
        .padding(0)
        .style(theme::ghost)
        .on_press_maybe((live && !item.busy()).then_some(Message::Remove(id)));
    let row = row![
        check,
        mouse_area(
            button(
                row![cover_image(item, THUMB, 8.0), info]
                    .spacing(12)
                    .align_y(Center)
            )
            .padding(6)
            .style(theme::row_item(selected, hover))
            .width(Fill)
            .height(visible::ROW)
            .on_press_maybe(live.then_some(Message::Select(id)))
        )
        .on_enter(Message::Hover(id, true))
        .on_exit(Message::Hover(id, false)),
        remove,
    ]
    .spacing(6)
    .align_y(Center);
    if !live {
        return collapse(row, appear);
    }
    if appear >= 1.0 {
        return row.into();
    }
    container(row)
        .padding(Padding {
            top: (1.0 - appear) * 14.0,
            ..Padding::ZERO
        })
        .into()
}

fn list(state: &State) -> Element<'_, Message> {
    let content: Element<'_, Message> = if state.items.is_empty() {
        container(
            column![
                text("♪").size(40).style(theme::muted),
                text(strings::text(state.lang(), Text::EmptyList)).style(theme::muted),
            ]
            .spacing(6)
            .align_x(Center),
        )
        .center_x(Fill)
        .center_y(Fill)
        .into()
    } else {
        let t = |key| strings::text(state.lang(), key);
        let small = |label: &'static str,
                     style: fn(&iced::Theme, button::Status) -> button::Style| {
            button(text(label).size(12)).padding([4, 10]).style(style)
        };
        let actions = row![
            small(t(Text::SelectAll), theme::glass).on_press(Message::CheckAll(true)),
            small(t(Text::SelectNone), theme::glass).on_press(Message::CheckAll(false)),
            small(t(Text::RemoveAll), theme::danger)
                .on_press_maybe(state.downloading.is_none().then_some(Message::RemoveAll)),
        ]
        .spacing(6);
        column![
            actions,
            glide(
                state,
                Pane::List,
                scrollable(column(list_rows(state)).spacing(visible::GAP))
                    // The bar takes room of its own instead of lying on the x buttons.
                    .spacing(4)
                    .style(theme::scroll)
                    .width(Fill),
            )
        ]
        .spacing(8)
        .into()
    };
    card(content)
        .padding(10)
        .width(Length::FillPortion(LIST_PORTION))
        .height(Fill)
        .into()
}

/// The button that looks for the clip frame of a song, and once it is found
/// the switch between the album art and the clip frame.
fn clip_control<'a>(state: &State, item: &'a Item, editable: bool) -> Element<'a, Message> {
    let t = |key| strings::text(state.lang(), key);
    match item.clip {
        Clip::Found { shown } => {
            let position = item
                .clip_thumb
                .interpolate_with(|index| index, state.frame.unwrap_or_else(Instant::now));
            let choice = |clip: bool, icon, label| {
                (
                    icon,
                    label,
                    shown == clip,
                    editable.then_some(Message::ShowClip(clip)),
                )
            };
            segmented(
                vec![
                    choice(false, icons::picture(), t(Text::PictureAlbum)),
                    choice(true, icons::clip(), t(Text::PictureClip)),
                ],
                position,
            )
        }
        Clip::Searching => pill(t(Text::Searching), theme::glass).into(),
        Clip::Idle | Clip::Missing => {
            let button = pill(t(Text::ClipFrame), theme::glass)
                .on_press_maybe(editable.then_some(Message::FindClip));
            if item.clip == Clip::Missing {
                column![button, text(t(Text::NoClip)).size(12).style(theme::muted)]
                    .spacing(4)
                    .into()
            } else {
                button.into()
            }
        }
    }
}

fn editor(state: &State) -> Element<'_, Message> {
    let Some(item) = state.selected() else {
        return card(space())
            .width(Length::FillPortion(EDITOR_PORTION))
            .height(Fill)
            .into();
    };
    let lang = state.lang();
    let t = |key| strings::text(lang, key);
    let editable = !item.loading && !item.busy();
    let mut cover = column![cover_image(item, COVER, 16.0)]
        .spacing(8)
        .width(COVER);
    if item.is_song() && item.cover.is_some() {
        cover = cover.push(clip_control(state, item, editable));
    }
    cover = cover
        .push(
            pill(t(Text::CropCover), theme::glass)
                .on_press_maybe((editable && item.cover.is_some()).then_some(Message::OpenCrop)),
        )
        .push(
            text_input(t(Text::CoverSource), &item.cover_input)
                .on_input_maybe(editable.then_some(Message::CoverInput))
                .on_submit_maybe(editable.then_some(Message::ApplyCover))
                .size(13)
                .padding(9)
                .style(theme::input),
        )
        .push(
            pill(t(Text::Apply), theme::glass)
                .on_press_maybe(editable.then_some(Message::ApplyCover)),
        );
    if let Some(error) = &item.cover_error {
        cover = cover.push(text(error).size(12).style(theme::danger_text));
    }

    let fields = column![
        edit(t(Text::Title), Field::Title, &item.fields.title, editable),
        edit(
            t(Text::Artists),
            Field::Artists,
            &item.fields.artists,
            editable
        ),
        edit(t(Text::Album), Field::Album, &item.fields.album, editable),
        row![
            edit(t(Text::Year), Field::Year, &item.fields.year, editable),
            edit(
                t(Text::TrackNumber),
                Field::Number,
                &item.fields.number,
                editable
            ),
            edit(t(Text::Genre), Field::Genres, &item.fields.genres, editable),
        ]
        .spacing(10),
        pill(t(Text::Refetch), theme::glass).on_press_maybe(editable.then_some(Message::Refetch)),
    ]
    .spacing(10)
    .width(Fill);

    let format: Element<'_, Message> = if editable {
        format_pick(lang, item.format, Message::ItemFormat)
    } else {
        text(
            FormatLabel {
                format: item.format,
                ui: lang,
            }
            .to_string(),
        )
        .into()
    };
    let quality: Option<Element<'_, Message>> = if editable {
        quality_pick(lang, item.format, item.quality, Message::ItemQuality)
    } else {
        None
    };
    let mut sound = row![field(t(Text::Format), format)].spacing(10);
    if let Some(quality) = quality {
        sound = sound.push(field(t(Text::Quality), quality));
    }

    let mut content = column![row![cover, fields].spacing(20), sound].spacing(16);
    if let Some(spotify) = &item.spotify {
        content = content.push(matched(lang, spotify, editable));
    }

    let status = match &item.lyrics_status {
        LyricsStatus::Searching => t(Text::Searching).to_owned(),
        LyricsStatus::NotFound => t(Text::NotFound).to_owned(),
        LyricsStatus::Failed(error) => error.clone(),
        // Judged from the text itself, so a hand-edited text is labelled right too.
        LyricsStatus::Idle | LyricsStatus::Found { .. } => {
            let text = item.lyrics.text();
            if text.trim().is_empty() {
                String::new()
            } else if crate::backend::lyrics::looks_synced(&text) {
                t(Text::Synced).to_owned()
            } else {
                t(Text::PlainOnly).to_owned()
            }
        }
    };
    let search = editable && item.lyrics_status != LyricsStatus::Searching;
    let source = |name: &'static str, provider| {
        pill(name, theme::glass).on_press_maybe(search.then_some(Message::FetchLyrics(provider)))
    };
    let mut lyrics = text_editor(&item.lyrics)
        .size(14)
        .padding(10)
        .style(theme::editor);
    // With eased scrolling the box takes the wheel from the page, so it grows
    // with its text instead of scrolling inside.
    lyrics = if state.settings.smooth_scroll {
        lyrics.height(Length::Shrink).min_height(200)
    } else {
        lyrics.height(200)
    };
    if editable {
        lyrics = lyrics.on_action(Message::LyricsAction);
    }
    content = content
        .push(
            row![
                text(t(Text::Lyrics)).size(15),
                space().width(Fill),
                text(status).size(12).style(theme::muted),
                source("LRCLIB", Provider::Lrclib),
                source("Genius", Provider::Genius),
            ]
            .spacing(8)
            .align_y(Center),
        )
        .push(lyrics);

    // The padding keeps the scrollbar off the inputs.
    let scroll = glide(
        state,
        Pane::Editor,
        scrollable(container(content).padding([0, 14]))
            .style(theme::scroll)
            .width(Fill),
    );
    card(scroll)
        .width(Length::FillPortion(EDITOR_PORTION))
        .height(Fill)
        .into()
}

/// Eases the wheel on a pane when the setting is on; otherwise the plain scrollable.
fn glide<'a>(
    state: &State,
    pane: Pane,
    scroll: scrollable::Scrollable<'a, Message>,
) -> Element<'a, Message> {
    if !state.settings.smooth_scroll {
        return scroll.into();
    }
    let scroll = scroll
        .id(pane.id())
        .on_scroll(move |view| Message::Scrolled(pane, view.absolute_offset().y));
    smooth::wheel(scroll, move |dy, max| Message::Wheel(pane, dy, max))
}

fn edit<'a>(
    label: &'static str,
    field: Field,
    value: &'a str,
    editable: bool,
) -> Element<'a, Message> {
    let on_input = editable.then_some(match field {
        Field::Title => (|v| Message::Edit(Field::Title, v)) as fn(String) -> Message,
        Field::Artists => |v| Message::Edit(Field::Artists, v),
        Field::Album => |v| Message::Edit(Field::Album, v),
        Field::Year => |v| Message::Edit(Field::Year, v),
        Field::Number => |v| Message::Edit(Field::Number, v),
        Field::Genres => |v| Message::Edit(Field::Genres, v),
    });
    field_of(label, value, on_input)
}

fn field_of<'a>(
    label: &'a str,
    value: &'a str,
    on_input: Option<fn(String) -> Message>,
) -> Element<'a, Message> {
    container(field(label, input(value, on_input)))
        .width(Fill)
        .into()
}

fn matched<'a>(lang: Lang, spotify: &'a Spotify, editable: bool) -> Element<'a, Message> {
    let t = |key| strings::text(lang, key);
    let again = pill(t(Text::SearchAgain), theme::glass)
        .on_press_maybe((editable && !spotify.searching).then_some(Message::Search));
    let title = text(t(Text::Match)).size(15);

    let body: Element<'a, Message> = if spotify.searching {
        text(t(Text::Searching)).style(theme::muted).into()
    } else if let Some(chosen) = spotify.candidates.get(spotify.chosen) {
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
        let selected = hits[spotify.chosen].clone();
        let link = &chosen.track.url;
        column![
            pick(hits, selected, |hit: Hit| Message::Choose(hit.index)),
            row![
                text(link).size(12).style(theme::muted).width(Fill),
                pill(t(Text::CopyLink), theme::glass).on_press(Message::CopyLink(link.clone())),
                again,
            ]
            .spacing(8)
            .align_y(Center),
        ]
        .spacing(8)
        .into()
    } else {
        let error = spotify.error.as_deref().unwrap_or_default();
        row![text(error).style(theme::danger_text).width(Fill), again]
            .spacing(8)
            .align_y(Center)
            .into()
    };
    container(column![title, body].spacing(10))
        .padding(14)
        .width(Fill)
        .style(theme::inset)
        .into()
}

fn footer(state: &State) -> Element<'_, Message> {
    let lang = state.lang();
    let t = |key| strings::text(lang, key);
    let settings = &state.settings;
    let count = state.items.iter().filter(|item| item.checked).count();

    let mut sound = row![format_pick(lang, settings.format, Message::Format)].spacing(8);
    if let Some(quality) = quality_pick(lang, settings.format, settings.quality, Message::Quality) {
        sound = sound.push(quality);
    }
    let mut bar = row![
        field(t(Text::ForAll), sound),
        space().width(Fill),
        text(&settings.download_dir).size(12).style(theme::muted),
    ]
    .spacing(14)
    .align_y(iced::Bottom);
    if state.downloading.is_some() {
        bar = bar.push(pill(t(Text::Cancel), theme::danger).on_press(Message::Cancel));
    }
    bar = bar.push(
        button(text(format!("{} ({count})", t(Text::Download))).size(15))
            .padding([11, 26])
            .style(theme::primary)
            .on_press_maybe(state.can_download().then_some(Message::Download)),
    );
    card(bar).padding([12, 16]).width(Fill).into()
}

/// A downloaded program and what it is for.
fn tool<'a>(name: &'static str, purpose: &'a str) -> Element<'a, Message> {
    column![
        text(name).size(13),
        text(purpose).size(12).style(theme::muted)
    ]
    .spacing(2)
    .into()
}

fn settings_screen<'a>(state: &'a State, draft: &'a Draft) -> Element<'a, Message> {
    let lang = state.lang();
    let t = |key| strings::text(lang, key);
    let folders = |storage: crate::settings::Storage| {
        let mut dirs: Vec<_> = [storage.config_dir(), storage.data_dir()]
            .into_iter()
            .flatten()
            .map(|dir| dir.display().to_string())
            .collect();
        dirs.dedup();
        text(dirs.join("\n")).size(12).style(theme::muted)
    };

    let can_move = !state.working() && !state.updating;
    // The thumb's offset is the eased position 0..2.
    let position = draft
        .thumb
        .interpolate_with(|index| index, state.frame.unwrap_or_else(Instant::now));
    let choice = |place: Place, icon: svg::Handle, label: &'static str| {
        (
            icon,
            label,
            draft.place == place,
            can_move.then_some(Message::Place(place)),
        )
    };
    let slider = segmented(
        vec![
            choice(Place::System, icons::settings(), t(Text::StorageSystem)),
            choice(
                Place::Portable,
                icons::app_window(),
                t(Text::StoragePortable),
            ),
            choice(Place::Custom, icons::folder_plus(), t(Text::StorageCustom)),
        ],
        position,
    );

    let place: Element<'a, Message> = match draft.place {
        Place::System => folders(crate::settings::Storage::System).into(),
        Place::Portable => folders(crate::settings::Storage::Portable).into(),
        Place::Custom => {
            let input = text_input(t(Text::CustomFolder), &draft.custom)
                .size(14)
                .padding(10)
                .style(theme::input);
            if can_move {
                input.on_input(Message::CustomDir).into()
            } else {
                input.into()
            }
        }
    };
    let busy: Element<'a, Message> = if can_move {
        space().into()
    } else {
        text(t(Text::StorageBusy))
            .size(12)
            .style(theme::muted)
            .into()
    };

    let settings = &draft.settings;
    let again_position = draft
        .redownload_thumb
        .interpolate_with(|index| index, state.frame.unwrap_or_else(Instant::now));
    let again_choice = |choice: Redownload, icon: svg::Handle, label: &'static str| {
        (
            icon,
            label,
            settings.redownload == choice,
            Some(Message::Redownload(choice)),
        )
    };
    let again = segmented(
        vec![
            again_choice(Redownload::Ask, icons::ask(), t(Text::RedownloadAsk)),
            again_choice(Redownload::Again, icons::again(), t(Text::DownloadAgain)),
            again_choice(Redownload::Skip, icons::skip(), t(Text::Skip)),
        ],
        again_position,
    );
    let render_position = draft
        .render_thumb
        .interpolate_with(|index| index, state.frame.unwrap_or_else(Instant::now));
    let render_choice = |choice: Render, icon: svg::Handle, label: &'static str| {
        (
            icon,
            label,
            settings.render == choice,
            Some(Message::SetRender(choice)),
        )
    };
    let render = segmented(
        vec![
            render_choice(Render::Gpu, icons::monitor(), t(Text::RenderGpu)),
            render_choice(Render::Cpu, icons::chip(), t(Text::RenderCpu)),
        ],
        render_position,
    );
    let mut render = column![render].spacing(6);
    if settings.render != state.render_at_start {
        render = render.push(text(t(Text::RenderRestart)).size(12).style(theme::muted));
    }
    let mut sound = row![field(
        t(Text::Format),
        format_pick(lang, settings.format, Message::Format)
    )]
    .spacing(10);
    if let Some(quality) = quality_pick(lang, settings.format, settings.quality, Message::Quality) {
        sound = sound.push(field(t(Text::Quality), quality));
    }

    let mut buttons = row![
        button(text(t(Text::Save)).size(15))
            .padding([11, 28])
            .style(theme::primary)
            .on_press(Message::SaveSettings)
    ]
    .spacing(10);
    if state.configured {
        buttons = buttons.push(
            button(text(t(Text::Cancel)).size(15))
                .padding([11, 24])
                .style(theme::glass)
                .on_press(Message::CloseSettings),
        );
    }

    let form = column![
        text(t(Text::Settings)).size(18),
        field(
            t(Text::StorageLabel),
            column![slider, place, busy].spacing(10)
        ),
        field(
            t(Text::DownloadFolder),
            text_input("", &settings.download_dir)
                .size(14)
                .on_input(Message::DownloadDir)
                .padding(10)
                .style(theme::input),
        ),
        sound,
        field(t(Text::Language), language_pick(lang, settings.language)),
        field(t(Text::RedownloadLabel), again),
        field(t(Text::RenderLabel), render),
        checkbox(settings.clear_on_collection)
            .label(t(Text::ClearOnCollection))
            .size(18)
            .text_size(13)
            .style(theme::check)
            .on_toggle(Message::ClearOnCollection),
        column![
            checkbox(settings.smooth_scroll)
                .label(t(Text::SmoothScroll))
                .size(18)
                .text_size(13)
                .style(theme::check)
                .on_toggle(Message::SmoothScroll),
            text(t(Text::SmoothScrollHint)).size(12).style(theme::muted),
        ]
        .spacing(4),
        if cfg!(target_os = "linux") {
            column![
                checkbox(settings.drag_anywhere)
                    .label(t(Text::DragAnywhere))
                    .size(18)
                    .text_size(13)
                    .style(theme::check)
                    .on_toggle(Message::DragAnywhere),
                text(t(Text::DragAnywhereHint)).size(12).style(theme::muted),
            ]
            .spacing(4)
            .into()
        } else {
            Element::from(space())
        },
        column![
            checkbox(settings.own_window_buttons)
                .label(t(Text::WindowButtons))
                .size(18)
                .text_size(13)
                .style(theme::check)
                .on_toggle(Message::OwnButtons),
            text(t(Text::WindowButtonsHint))
                .size(12)
                .style(theme::muted),
        ]
        .spacing(4),
        field(
            t(Text::ToolsLabel),
            column![
                tool("yt-dlp", t(Text::ToolYtDlp)),
                tool("ffmpeg", t(Text::ToolFfmpeg)),
                tool("Deno", t(Text::ToolDeno)),
                text(t(Text::ToolsHint)).size(12).style(theme::muted),
            ]
            .spacing(10),
        ),
        buttons,
        text(state.notice.clone().unwrap_or_default()).style(theme::danger_text),
    ]
    .spacing(18);
    // The card keeps its corners at any window size; only its content scrolls.
    container(
        card(glide(
            state,
            Pane::Settings,
            scrollable(container(form).padding(28))
                .style(theme::scroll)
                .width(Fill),
        ))
        .padding(0)
        .width(Fill)
        .max_width(760),
    )
    .center_x(Fill)
    .into()
}
