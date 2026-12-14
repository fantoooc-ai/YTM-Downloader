use std::fmt::Display;
use std::io::Cursor;
use std::time::Duration;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, ImageReader};
use lofty::picture::MimeType;

use super::error::{Error, Result};

const TIMEOUT: Duration = Duration::from_secs(20);
const JPEG_QUALITY: u8 = 92;

/// An image ready to be embedded into an audio file.
#[derive(Debug, Clone, PartialEq)]
pub struct Cover {
    pub data: Vec<u8>,
    pub mime: MimeType,
}

fn bad_image(e: impl Display) -> Error {
    Error::Tool(format!("cannot use the cover image: {e}"))
}

/// Downloads an image. yt-dlp only guesses that the largest YouTube thumbnail
/// exists, so a missing one falls back to the sizes older videos have too.
pub fn fetch(url: &str) -> Result<Vec<u8>> {
    if let Some(data) = get(url)? {
        return Ok(data);
    }
    for (fallback, letterboxed) in fallbacks(url) {
        if let Some(data) = get(&fallback)? {
            return if letterboxed {
                trim_letterbox(&data)
            } else {
                Ok(data)
            };
        }
    }
    Err(Error::Tool(format!("no image at {url}")))
}

/// `None` when the server has no such image.
fn get(url: &str) -> Result<Option<Vec<u8>>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build()
        .into();
    match agent.get(url).call() {
        Ok(mut response) => Ok(Some(response.body_mut().read_to_vec()?)),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Other sizes of a YouTube thumbnail, and whether each has black bars.
fn fallbacks(url: &str) -> Vec<(String, bool)> {
    let Some(id) = url
        .strip_prefix("https://i.ytimg.com/vi")
        .and_then(|rest| rest.split('/').nth(1))
    else {
        return Vec::new();
    };
    [
        ("hq720", false),
        ("sddefault", true),
        ("hqdefault", true),
        ("mqdefault", false),
    ]
    .map(|(name, letterboxed)| {
        let url = format!("https://i.ytimg.com/vi/{id}/{name}.jpg");
        (url, letterboxed)
    })
    .to_vec()
}

/// The 4:3 YouTube thumbnails hold a 16:9 picture between black bars.
fn trim_letterbox(data: &[u8]) -> Result<Vec<u8>> {
    let image = image::load_from_memory(data).map_err(bad_image)?;
    let height = (image.width() * 9 / 16).min(image.height());
    let top = (image.height() - height) / 2;
    encode_jpeg(&image.crop_imm(0, top, image.width(), height))
}

/// JPEG and PNG pass through untouched unless they have to be cropped;
/// everything else becomes JPEG. `square` cuts the center out.
pub fn prepare(data: &[u8], square: bool) -> Result<Cover> {
    let reader = ImageReader::new(Cursor::new(data)).with_guessed_format()?;
    let mime = match reader.format() {
        Some(ImageFormat::Jpeg) => Some(MimeType::Jpeg),
        Some(ImageFormat::Png) => Some(MimeType::Png),
        _ => None,
    };
    let image = reader.decode().map_err(bad_image)?;
    let (width, height) = (image.width(), image.height());
    let crop = square && width != height;
    if let Some(mime) = mime
        && !crop
    {
        return Ok(Cover {
            data: data.to_vec(),
            mime,
        });
    }
    let image = if crop {
        let side = width.min(height);
        image.crop_imm((width - side) / 2, (height - side) / 2, side, side)
    } else {
        image
    };
    Ok(Cover {
        data: encode_jpeg(&image)?,
        mime: MimeType::Jpeg,
    })
}

fn encode_jpeg(image: &DynamicImage) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    JpegEncoder::new_with_quality(&mut data, JPEG_QUALITY)
        .encode_image(&image.to_rgb8())
        .map_err(bad_image)?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(width, height)
            .write_to(&mut out, format)
            .unwrap();
        out.into_inner()
    }

    fn size(data: &[u8]) -> (u32, u32) {
        let image = image::load_from_memory(data).unwrap();
        (image.width(), image.height())
    }

    #[test]
    fn crops_to_a_square_only_when_asked() {
        let wide = picture(32, 18, ImageFormat::Png);
        let square = prepare(&wide, true).unwrap();
        assert_eq!(square.mime, MimeType::Jpeg);
        assert_eq!(size(&square.data), (18, 18));
        let kept = prepare(&wide, false).unwrap();
        assert_eq!((kept.mime, kept.data), (MimeType::Png, wide));
    }

    #[test]
    fn webp_becomes_jpeg() {
        let cover = prepare(&picture(8, 8, ImageFormat::WebP), true).unwrap();
        assert_eq!(cover.mime, MimeType::Jpeg);
        assert_eq!(size(&cover.data), (8, 8));
    }

    #[test]
    fn rejects_non_images() {
        assert!(prepare(b"<html></html>", true).is_err());
    }

    #[test]
    fn trims_black_bars() {
        let data = trim_letterbox(&picture(64, 48, ImageFormat::Jpeg)).unwrap();
        assert_eq!(size(&data), (64, 36));
    }

    #[test]
    fn youtube_fallbacks() {
        let urls = fallbacks("https://i.ytimg.com/vi_webp/abc/maxresdefault.webp");
        assert_eq!(urls[0].0, "https://i.ytimg.com/vi/abc/hq720.jpg");
        assert_eq!(
            fallbacks("https://i.ytimg.com/vi/abc/maxresdefault.jpg"),
            urls
        );
        assert!(fallbacks("https://i.scdn.co/image/abc").is_empty());
    }
}
