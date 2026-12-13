#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    // Selectable once the language switcher lands (T5).
    #[allow(dead_code)]
    Ru,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    AppTitle,
    LinkPlaceholder,
    ErrorUnsupported,
}

pub fn text(lang: Lang, key: Text) -> &'static str {
    match (lang, key) {
        (Lang::En, Text::AppTitle) => "YTM Downloader",
        (Lang::Ru, Text::AppTitle) => "YTM Downloader",
        (Lang::En, Text::LinkPlaceholder) => "Paste a YouTube, YouTube Music or Spotify link",
        (Lang::Ru, Text::LinkPlaceholder) => "Вставьте ссылку YouTube, YouTube Music или Spotify",
        (Lang::En, Text::ErrorUnsupported) => "This link is not supported",
        (Lang::Ru, Text::ErrorUnsupported) => "Эта ссылка не поддерживается",
    }
}
