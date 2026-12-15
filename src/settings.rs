//! Settings and the folders the app keeps its files in.

use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::backend::ytdlp::{Format, Quality};
use crate::ui::strings::Lang;

const FILE: &str = "settings.json";
const APP_DIR: &str = "ytm-downloader";
/// Not `ytm-downloader`: on Linux and macOS the executable has that name.
const PORTABLE_DIR: &str = "ytm-downloader-data";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Storage {
    /// The folders the OS has for settings and application data.
    System,
    /// Everything in one folder next to the executable.
    Portable,
}

impl Storage {
    /// Where `settings.json` lives.
    pub fn config_dir(self) -> Option<PathBuf> {
        match self {
            Storage::System => dirs::config_dir().map(|dir| dir.join(APP_DIR)),
            Storage::Portable => exe_dir().map(|dir| dir.join(PORTABLE_DIR)),
        }
    }

    /// Where the downloaded tools live.
    pub fn data_dir(self) -> Option<PathBuf> {
        match self {
            Storage::System => dirs::data_local_dir().map(|dir| dir.join(APP_DIR)),
            Storage::Portable => self.config_dir(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub download_dir: String,
    pub format: Format,
    pub quality: Quality,
    /// `None` follows the system.
    pub language: Option<Lang>,
}

impl Default for Settings {
    fn default() -> Self {
        let music = dirs::audio_dir()
            .or_else(|| dirs::home_dir().map(|home| home.join("Music")))
            .unwrap_or_else(|| PathBuf::from("Music"));
        Self {
            download_dir: music.join("YTM-Downloader").to_string_lossy().into_owned(),
            format: Format::Opus,
            quality: Quality::Best,
            language: None,
        }
    }
}

fn exe_dir() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.to_path_buf())
}

/// A path typed by the user: `~` is the home folder, and a relative path
/// starts at the executable, so it moves together with a portable install.
pub fn expand(path: &str) -> PathBuf {
    // Windows "Copy as path" adds quotes.
    let path = path.trim().trim_matches('"');
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    exe_dir().unwrap_or_default().join(path)
}

/// `None` on the first launch. A portable install wins over a system one.
pub fn load() -> Option<(Storage, Settings)> {
    [Storage::Portable, Storage::System]
        .into_iter()
        .find_map(|storage| {
            let json = fs::read_to_string(storage.config_dir()?.join(FILE)).ok()?;
            Some((storage, serde_json::from_str(&json).ok()?))
        })
}

pub fn save(storage: Storage, settings: &Settings) -> io::Result<()> {
    let no_folder = || io::Error::new(io::ErrorKind::NotFound, "no folder for settings");
    let dir = storage.config_dir().ok_or_else(no_folder)?;
    fs::create_dir_all(&dir)?;
    fs::write(dir.join(FILE), serde_json::to_string_pretty(settings)?)?;
    // A leftover portable file would win on the next start.
    if storage == Storage::System
        && let Some(portable) = Storage::Portable.config_dir()
        && let Err(e) = fs::remove_file(portable.join(FILE))
        && e.kind() != io::ErrorKind::NotFound
    {
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_get_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"format":"Mp3"}"#).unwrap();
        assert_eq!(settings.format, Format::Mp3);
        assert_eq!(settings.download_dir, Settings::default().download_dir);
        assert_eq!(settings.language, None);
    }

    #[test]
    fn expands_typed_paths() {
        let exe = exe_dir().unwrap();
        assert_eq!(expand("music"), exe.join("music"));
        let absolute = exe.join("x");
        assert_eq!(expand(&format!("\"{}\" ", absolute.display())), absolute);
        if let Some(home) = dirs::home_dir() {
            assert_eq!(expand("~/Music"), home.join("Music"));
        }
    }
}
