use std::env::consts::{ARCH, EXE_SUFFIX, OS};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use super::error::{Error, Result};

const YT_DLP_RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";

/// Where the helper programs live: one folder per tool next to the executable.
pub struct Tools {
    base: PathBuf,
}

pub enum Ffmpeg {
    /// `ffmpeg` and `ffprobe` are both on `PATH`.
    System,
    /// Both are in the given folder.
    Local(PathBuf),
    Missing,
}

impl Tools {
    pub fn new(base: PathBuf) -> Self {
        Self { base }
    }

    pub fn beside_exe() -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        let dir = exe.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "executable has no parent folder")
        })?;
        Ok(Self::new(dir.to_path_buf()))
    }

    pub fn yt_dlp(&self) -> PathBuf {
        self.base.join("yt-dlp").join(exe_name("yt-dlp"))
    }

    /// Only our own copy; a Deno on `PATH` is found by yt-dlp itself.
    pub fn deno(&self) -> Option<PathBuf> {
        let path = self.base.join("deno").join(exe_name("deno"));
        path.is_file().then_some(path)
    }

    pub fn ffmpeg(&self) -> Ffmpeg {
        let path = std::env::var_os("PATH").unwrap_or_default();
        if which_in("ffmpeg", &path).is_some() && which_in("ffprobe", &path).is_some() {
            return Ffmpeg::System;
        }
        let dir = self.base.join("ffmpeg");
        if dir.join(exe_name("ffmpeg")).is_file() && dir.join(exe_name("ffprobe")).is_file() {
            return Ffmpeg::Local(dir);
        }
        Ffmpeg::Missing
    }

    /// Downloads yt-dlp unless it is already there.
    pub fn ensure_yt_dlp(&self, on_progress: impl FnMut(u64, Option<u64>)) -> Result<()> {
        let dest = self.yt_dlp();
        if dest.is_file() {
            return Ok(());
        }
        let url = format!("{YT_DLP_RELEASES}/{}", yt_dlp_asset(OS, ARCH)?);
        download_file(&url, &dest, on_progress)?;
        make_executable(&dest)
    }
}

fn exe_name(name: &str) -> String {
    format!("{name}{EXE_SUFFIX}")
}

fn yt_dlp_asset(os: &str, arch: &str) -> Result<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Ok("yt-dlp.exe"),
        ("windows", "x86") => Ok("yt-dlp_x86.exe"),
        ("macos", _) => Ok("yt-dlp_macos"),
        ("linux", "x86_64") => Ok("yt-dlp_linux"),
        ("linux", "aarch64") => Ok("yt-dlp_linux_aarch64"),
        _ => Err(Error::Tool(format!("no yt-dlp build for {os} {arch}"))),
    }
}

fn which_in(name: &str, path: &OsStr) -> Option<PathBuf> {
    let file = exe_name(name);
    std::env::split_paths(path)
        .map(|dir| dir.join(&file))
        .find(|candidate| candidate.is_file())
}

/// Writes to `<dest>.part` first so an interrupted download never leaves a
/// broken file at `dest`.
fn download_file(
    url: &str,
    dest: &Path,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<()> {
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir)?;
    }
    let body = ureq::get(url).call()?.into_body();
    let total = body.content_length();
    let mut reader = body.into_reader();

    let mut part = dest.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);

    let result = (|| -> Result<()> {
        let mut file = File::create(&part)?;
        let mut buf = [0u8; 64 * 1024];
        let mut done = 0u64;
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            done += n as u64;
            on_progress(done, total);
        }
        file.flush()?;
        Ok(())
    })();
    match result {
        Ok(()) => Ok(fs::rename(&part, dest)?),
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(e)
        }
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ytm-downloader-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn yt_dlp_asset_names() {
        assert_eq!(yt_dlp_asset("windows", "x86_64").unwrap(), "yt-dlp.exe");
        assert_eq!(yt_dlp_asset("macos", "aarch64").unwrap(), "yt-dlp_macos");
        assert_eq!(yt_dlp_asset("linux", "x86_64").unwrap(), "yt-dlp_linux");
        assert_eq!(
            yt_dlp_asset("linux", "aarch64").unwrap(),
            "yt-dlp_linux_aarch64"
        );
        assert!(yt_dlp_asset("linux", "riscv64").is_err());
    }

    #[test]
    fn which_finds_only_files_on_path() {
        let dir = temp_dir("which");
        fs::write(dir.join(exe_name("fake-tool")), b"").unwrap();
        let path = std::env::join_paths([PathBuf::from("/nonexistent"), dir.clone()]).unwrap();
        assert_eq!(
            which_in("fake-tool", &path),
            Some(dir.join(exe_name("fake-tool")))
        );
        assert_eq!(which_in("other-tool", &path), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn local_tool_paths() {
        let tools = Tools::new(PathBuf::from("base"));
        assert_eq!(
            tools.yt_dlp(),
            Path::new("base").join("yt-dlp").join(exe_name("yt-dlp"))
        );
        assert_eq!(tools.deno(), None);
    }

    #[test]
    #[ignore = "needs network"]
    fn fetch_yt_dlp_live() {
        let dir = temp_dir("fetch");
        let tools = Tools::new(dir.clone());
        tools.ensure_yt_dlp(|_, _| {}).unwrap();
        let out = std::process::Command::new(tools.yt_dlp())
            .arg("--version")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!out.stdout.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
