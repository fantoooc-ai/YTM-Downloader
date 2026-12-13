use std::env::consts::{ARCH, EXE_SUFFIX, OS};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::error::{Error, Result};

const YT_DLP_RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
const DENO_RELEASES: &str = "https://github.com/denoland/deno/releases/latest/download";
const FFMPEG_RELEASES: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download";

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

    /// Downloads Deno unless our copy or one on `PATH` exists.
    pub fn ensure_deno(&self, on_progress: impl FnMut(u64, Option<u64>)) -> Result<()> {
        let path = std::env::var_os("PATH").unwrap_or_default();
        if self.deno().is_some() || which_in("deno", &path).is_some() {
            return Ok(());
        }
        let asset = deno_asset(OS, ARCH)?;
        self.install(
            "deno",
            DENO_RELEASES,
            asset,
            &[exe_name("deno")],
            on_progress,
        )
    }

    /// Downloads ffmpeg and ffprobe unless [`Tools::ffmpeg`] already finds them.
    pub fn ensure_ffmpeg(&self, on_progress: impl FnMut(u64, Option<u64>)) -> Result<()> {
        if !matches!(self.ffmpeg(), Ffmpeg::Missing) {
            return Ok(());
        }
        let asset = ffmpeg_asset(OS, ARCH)?;
        let wanted = [exe_name("ffmpeg"), exe_name("ffprobe")];
        self.install("ffmpeg", FFMPEG_RELEASES, asset, &wanted, on_progress)
    }

    /// Downloads an archive into the tool's folder and keeps only `wanted`.
    fn install(
        &self,
        dir_name: &str,
        releases: &str,
        asset: &str,
        wanted: &[String],
        on_progress: impl FnMut(u64, Option<u64>),
    ) -> Result<()> {
        let dir = self.base.join(dir_name);
        let archive = dir.join(asset);
        download_file(&format!("{releases}/{asset}"), &archive, on_progress)?;
        let result = if asset.ends_with(".zip") {
            extract_zip(&archive, &dir, wanted)
        } else {
            extract_tar(&archive, &dir, wanted)
        };
        let _ = fs::remove_file(&archive);
        result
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

fn deno_asset(os: &str, arch: &str) -> Result<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Ok("deno-x86_64-pc-windows-msvc.zip"),
        ("windows", "aarch64") => Ok("deno-aarch64-pc-windows-msvc.zip"),
        ("macos", "x86_64") => Ok("deno-x86_64-apple-darwin.zip"),
        ("macos", "aarch64") => Ok("deno-aarch64-apple-darwin.zip"),
        ("linux", "x86_64") => Ok("deno-x86_64-unknown-linux-gnu.zip"),
        ("linux", "aarch64") => Ok("deno-aarch64-unknown-linux-gnu.zip"),
        _ => Err(Error::Tool(format!("no Deno build for {os} {arch}"))),
    }
}

fn ffmpeg_asset(os: &str, arch: &str) -> Result<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Ok("ffmpeg-master-latest-win64-gpl.zip"),
        ("windows", "x86") => Ok("ffmpeg-master-latest-win32-gpl.zip"),
        ("windows", "aarch64") => Ok("ffmpeg-master-latest-winarm64-gpl.zip"),
        ("linux", "x86_64") => Ok("ffmpeg-master-latest-linux64-gpl.tar.xz"),
        ("linux", "aarch64") => Ok("ffmpeg-master-latest-linuxarm64-gpl.tar.xz"),
        ("macos", _) => Err(Error::Tool(
            "install ffmpeg yourself, e.g. `brew install ffmpeg`".to_owned(),
        )),
        _ => Err(Error::Tool(format!("no ffmpeg build for {os} {arch}"))),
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

/// Extracts the entries whose file name is in `wanted` straight into `dir`,
/// ignoring the folders inside the archive.
fn extract_zip(archive: &Path, dir: &Path, wanted: &[String]) -> Result<()> {
    let bad =
        |e: zip::result::ZipError| Error::Tool(format!("cannot read {}: {e}", archive.display()));
    let mut zip = zip::ZipArchive::new(File::open(archive)?).map_err(bad)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(bad)?;
        if !entry.is_file() {
            continue;
        }
        let Some(name) = entry
            .enclosed_name()
            .and_then(|path| path.file_name().map(|n| n.to_string_lossy().into_owned()))
        else {
            continue;
        };
        if !wanted.contains(&name) {
            continue;
        }
        let dest = dir.join(&name);
        let mut part = dest.as_os_str().to_owned();
        part.push(".part");
        let part = PathBuf::from(part);
        io::copy(&mut entry, &mut File::create(&part)?)?;
        fs::rename(&part, &dest)?;
        make_executable(&dest)?;
    }
    check_extracted(dir, wanted)
}

/// Linux only: the ffmpeg builds there are `.tar.xz`, which we unpack with the
/// system `tar` instead of adding an xz decoder. Files are expected at `*/bin/<name>`.
fn extract_tar(archive: &Path, dir: &Path, wanted: &[String]) -> Result<()> {
    let mut cmd = Command::new("tar");
    cmd.arg("-xJf").arg(archive).arg("-C").arg(dir);
    cmd.args(["--strip-components=2", "--wildcards"]);
    cmd.args(wanted.iter().map(|name| format!("*/bin/{name}")));
    let output = cmd.output()?;
    if !output.status.success() {
        return Err(Error::Tool(format!(
            "tar failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    check_extracted(dir, wanted)
}

fn check_extracted(dir: &Path, wanted: &[String]) -> Result<()> {
    match wanted.iter().find(|name| !dir.join(name).is_file()) {
        Some(name) => Err(Error::Tool(format!("{name} not found in the archive"))),
        None => Ok(()),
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
    fn deno_and_ffmpeg_asset_names() {
        assert_eq!(
            deno_asset("linux", "x86_64").unwrap(),
            "deno-x86_64-unknown-linux-gnu.zip"
        );
        assert_eq!(
            deno_asset("macos", "aarch64").unwrap(),
            "deno-aarch64-apple-darwin.zip"
        );
        assert!(deno_asset("linux", "riscv64").is_err());
        assert_eq!(
            ffmpeg_asset("windows", "x86_64").unwrap(),
            "ffmpeg-master-latest-win64-gpl.zip"
        );
        assert_eq!(
            ffmpeg_asset("linux", "aarch64").unwrap(),
            "ffmpeg-master-latest-linuxarm64-gpl.tar.xz"
        );
        assert!(ffmpeg_asset("macos", "aarch64").is_err());
    }

    fn write_zip(path: &Path, names: &[&str]) {
        let mut writer = zip::ZipWriter::new(File::create(path).unwrap());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for name in names {
            writer.start_file(*name, options).unwrap();
            writer.write_all(name.as_bytes()).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn extract_zip_keeps_only_wanted_files() {
        let dir = temp_dir("zip");
        let archive = dir.join("a.zip");
        write_zip(
            &archive,
            &[
                "pkg/bin/ffmpeg",
                "pkg/bin/ffprobe",
                "pkg/bin/ffplay",
                "pkg/doc/readme",
            ],
        );
        let wanted = ["ffmpeg".to_owned(), "ffprobe".to_owned()];
        extract_zip(&archive, &dir, &wanted).unwrap();
        assert_eq!(fs::read(dir.join("ffmpeg")).unwrap(), b"pkg/bin/ffmpeg");
        assert!(dir.join("ffprobe").is_file());
        assert!(!dir.join("ffplay").exists());
        assert!(!dir.join("readme").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn extract_zip_reports_missing_file() {
        let dir = temp_dir("zip-missing");
        let archive = dir.join("a.zip");
        write_zip(&archive, &["pkg/bin/ffmpeg"]);
        let wanted = ["ffmpeg".to_owned(), "ffprobe".to_owned()];
        let err = extract_zip(&archive, &dir, &wanted).unwrap_err();
        assert!(
            matches!(err, Error::Tool(ref m) if m.contains("ffprobe")),
            "{err}"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn extract_tar_picks_bin_files() {
        let dir = temp_dir("tar");
        let src = dir.join("src/pkg/bin");
        fs::create_dir_all(&src).unwrap();
        for name in ["ffmpeg", "ffprobe", "ffplay"] {
            fs::write(src.join(name), name).unwrap();
        }
        let archive = dir.join("a.tar.xz");
        let made = Command::new("tar")
            .arg("-cJf")
            .arg(&archive)
            .arg("-C")
            .arg(dir.join("src"))
            .arg("pkg")
            .status();
        if !matches!(made, Ok(status) if status.success()) {
            return; // no xz-capable tar here
        }
        let out = dir.join("out");
        fs::create_dir_all(&out).unwrap();
        let wanted = ["ffmpeg".to_owned(), "ffprobe".to_owned()];
        extract_tar(&archive, &out, &wanted).unwrap();
        assert!(out.join("ffmpeg").is_file() && out.join("ffprobe").is_file());
        assert!(!out.join("ffplay").exists());
        fs::remove_dir_all(dir).unwrap();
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
