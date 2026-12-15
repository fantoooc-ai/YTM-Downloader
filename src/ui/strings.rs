use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    En,
    Ru,
}

impl Lang {
    /// The system's language; English for anything but Russian.
    pub fn system() -> Self {
        match sys_locale::get_locale() {
            Some(locale) if locale.starts_with("ru") => Lang::Ru,
            _ => Lang::En,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    AppTitle,
    LinkPlaceholder,
    ErrorUnsupported,
    Add,
    Resolving,
    NothingFound,
    CheckUpdates,
    Checking,
    UpToDate,
    Settings,
    StorageLabel,
    StorageSystem,
    StoragePortable,
    DownloadFolder,
    EmptyFolder,
    Format,
    Best,
    Quality,
    BestQuality,
    MediumQuality,
    LowQuality,
    Kbps,
    Language,
    AsSystem,
    Save,
    Cancel,
    Download,
    EmptyList,
    Loading,
    Queued,
    Searching,
    Downloading,
    Tagging,
    Done,
    Installing,
    Title,
    Artists,
    Album,
    Year,
    TrackNumber,
    Genre,
    SquareCover,
    CoverSource,
    Apply,
    Lyrics,
    NotFound,
    Synced,
    Match,
    CopyLink,
    SearchAgain,
}

pub fn text(lang: Lang, key: Text) -> &'static str {
    let (en, ru) = match key {
        Text::AppTitle => ("YTM Downloader", "YTM Downloader"),
        Text::LinkPlaceholder => (
            "Paste a YouTube, YouTube Music or Spotify link",
            "Вставьте ссылку YouTube, YouTube Music или Spotify",
        ),
        Text::ErrorUnsupported => ("This link is not supported", "Эта ссылка не поддерживается"),
        Text::Add => ("Add", "Добавить"),
        Text::Resolving => ("Reading the link…", "Читаю ссылку…"),
        Text::NothingFound => ("No tracks found", "Треки не найдены"),
        Text::CheckUpdates => ("Check for updates", "Проверить обновления"),
        Text::Checking => ("Checking…", "Проверяю…"),
        Text::UpToDate => ("up to date", "актуальная версия"),
        Text::Settings => ("Settings", "Настройки"),
        Text::StorageLabel => (
            "Where to keep settings and tools",
            "Где хранить настройки и инструменты",
        ),
        Text::StorageSystem => ("System folders", "Системные папки"),
        Text::StoragePortable => (
            "Next to the program (portable)",
            "Рядом с программой (портативно)",
        ),
        Text::DownloadFolder => ("Download folder", "Папка загрузки"),
        Text::EmptyFolder => ("Enter a download folder", "Укажите папку загрузки"),
        Text::Format => ("Format", "Формат"),
        Text::Best => ("best", "лучший"),
        Text::Quality => ("Quality", "Качество"),
        Text::BestQuality => ("best", "лучшее"),
        Text::MediumQuality => ("medium", "среднее"),
        Text::LowQuality => ("economy", "экономное"),
        Text::Kbps => ("kbps", "кбит/с"),
        Text::Language => ("Language", "Язык"),
        Text::AsSystem => ("As in system", "Как в системе"),
        Text::Save => ("Save", "Сохранить"),
        Text::Cancel => ("Cancel", "Отмена"),
        Text::Download => ("Download selected", "Скачать выбранные"),
        Text::EmptyList => ("Added tracks appear here", "Здесь появятся треки"),
        Text::Loading => ("Loading…", "Загрузка данных…"),
        Text::Queued => ("In queue", "В очереди"),
        Text::Searching => ("Searching…", "Поиск…"),
        Text::Downloading => ("Downloading", "Скачивание"),
        Text::Tagging => ("Writing tags…", "Запись тегов…"),
        Text::Done => ("Done", "Готово"),
        Text::Installing => ("Downloading", "Скачиваю"),
        Text::Title => ("Title", "Название"),
        Text::Artists => ("Artists", "Авторы"),
        Text::Album => ("Album", "Альбом"),
        Text::Year => ("Year", "Год"),
        Text::TrackNumber => ("Track #", "Номер"),
        Text::Genre => ("Genre", "Жанр"),
        Text::SquareCover => ("Crop cover to a square", "Обрезать до квадрата"),
        Text::CoverSource => ("Image file path or URL", "Путь к картинке или ссылка"),
        Text::Apply => ("Apply", "Применить"),
        Text::Lyrics => ("Lyrics", "Текст"),
        Text::NotFound => ("Not found", "Не найдено"),
        Text::Synced => ("With timestamps", "С таймкодами"),
        Text::Match => ("Found on YouTube Music", "Найдено на YouTube Music"),
        Text::CopyLink => ("Copy link", "Копировать ссылку"),
        Text::SearchAgain => ("Search again", "Искать заново"),
    };
    match lang {
        Lang::En => en,
        Lang::Ru => ru,
    }
}
