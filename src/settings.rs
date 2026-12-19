//! Settings and the folders the app keeps its files in.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::backend::ytdlp::{Format, Quality};
use crate::ui::strings::Lang;

const FILE: &str = "settings.json";
/// In the system folder: the path of a custom folder, if one was chosen.
const LOCATION: &str = "location";
const APP_DIR: &str = "ytm-downloader";
/// Not `ytm-downloader`: on Linux and macOS the executable has that name.
const PORTABLE_DIR: &str = "ytm-downloader-data";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Storage {
    /// The folders the OS has for settings and application data.
    System,
    /// Everything in one folder next to the executable.
    Portable,
    /// Everything in a folder the user chose.
    Custom(PathBuf),
}

impl Storage {
    /// Where `settings.json` lives.
    pub fn config_dir(&self) -> Option<PathBuf> {
        match self {
            Storage::System => dirs::config_dir().map(|dir| dir.join(APP_DIR)),
            Storage::Portable => exe_dir().map(|dir| dir.join(PORTABLE_DIR)),
            Storage::Custom(dir) => Some(dir.clone()),
        }
    }

    /// Where the downloaded tools live.
    pub fn data_dir(&self) -> Option<PathBuf> {
        match self {
            Storage::System => dirs::data_local_dir().map(|dir| dir.join(APP_DIR)),
            _ => self.config_dir(),
        }
    }
}

/// What a download does with a track that is already Done in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Redownload {
    #[default]
    Ask,
    Again,
    Skip,
}

impl Redownload {
    pub fn index(self) -> f32 {
        match self {
            Redownload::Ask => 0.0,
            Redownload::Again => 1.0,
            Redownload::Skip => 2.0,
        }
    }
}

/// What draws the window; read at the start, so a change needs a restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Render {
    #[default]
    Gpu,
    Cpu,
}

impl Render {
    /// Where the choice sits in the switch.
    pub fn index(self) -> f32 {
        match self {
            Render::Gpu => 0.0,
            Render::Cpu => 1.0,
        }
    }

    /// The value for iced's `ICED_BACKEND`: tried in order, so the other one
    /// is the fallback when the first cannot start.
    pub fn backends(self) -> &'static str {
        match self {
            Render::Gpu => "wgpu,tiny-skia",
            Render::Cpu => "tiny-skia,wgpu",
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
    /// Drop the system title bar and draw the window buttons in the app, for
    /// desktops that give windows no title bar.
    pub own_window_buttons: bool,
    /// Linux only: a press on any empty area moves the window, for desktops that
    /// give windows no title bar.
    pub drag_anywhere: bool,
    /// A link to an album or playlist replaces the list instead of adding to it.
    pub clear_on_collection: bool,
    /// Eased wheel scrolling in the list and the editor.
    pub smooth_scroll: bool,
    pub redownload: Redownload,
    pub render: Render,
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
            own_window_buttons: false,
            drag_anywhere: cfg!(target_os = "linux"),
            clear_on_collection: true,
            smooth_scroll: true,
            redownload: Redownload::Ask,
            render: Render::Gpu,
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

fn read(dir: &Path) -> Option<Settings> {
    serde_json::from_str(&fs::read_to_string(dir.join(FILE)).ok()?).ok()
}

fn write(dir: &Path, settings: &Settings) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join(FILE), serde_json::to_string_pretty(settings)?)
}

fn remove(file: PathBuf) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// `None` on the first launch. A portable install wins, then a custom folder
/// (found through a pointer file in the system folder), then the system one.
pub fn load() -> Option<(Storage, Settings)> {
    let pointer = Storage::System.config_dir()?.join(LOCATION);
    let custom = fs::read_to_string(pointer)
        .ok()
        .map(|path| path.trim().to_owned())
        .filter(|path| !path.is_empty())
        .map(|path| Storage::Custom(PathBuf::from(path)));
    [Some(Storage::Portable), custom, Some(Storage::System)]
        .into_iter()
        .flatten()
        .find_map(|storage| {
            let settings = read(&storage.config_dir()?)?;
            Some((storage, settings))
        })
}

pub fn save(storage: &Storage, settings: &Settings) -> io::Result<()> {
    let no_folder = || io::Error::new(io::ErrorKind::NotFound, "no folder for settings");
    write(&storage.config_dir().ok_or_else(no_folder)?, settings)?;
    if let Some(system) = Storage::System.config_dir() {
        match storage {
            Storage::Custom(dir) => {
                fs::create_dir_all(&system)?;
                fs::write(system.join(LOCATION), dir.to_string_lossy().as_bytes())?;
            }
            Storage::System => remove(system.join(LOCATION))?,
            Storage::Portable => {}
        }
    }
    // A leftover portable file would win on the next start.
    if *storage != Storage::Portable
        && let Some(portable) = Storage::Portable.config_dir()
    {
        remove(portable.join(FILE))?;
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
        assert_eq!(settings.redownload, Redownload::Ask);
        assert_eq!(settings.render, Render::Gpu);
    }

    #[test]
    fn each_render_names_its_first_backend() {
        assert!(Render::Gpu.backends().starts_with("wgpu"));
        assert!(Render::Cpu.backends().starts_with("tiny-skia"));
        assert_eq!(Render::Gpu.index() + 1.0, Render::Cpu.index());
    }

    #[test]
    fn settings_round_trip_through_a_folder() {
        let dir =
            std::env::temp_dir().join(format!("ytm-downloader-settings-{}", std::process::id()));
        let settings = Settings {
            format: Format::Flac,
            language: Some(Lang::Ru),
            ..Settings::default()
        };
        write(&dir, &settings).unwrap();
        assert_eq!(read(&dir), Some(settings));
        assert_eq!(read(&dir.join("nothing")), None);
        fs::remove_dir_all(dir).unwrap();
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
