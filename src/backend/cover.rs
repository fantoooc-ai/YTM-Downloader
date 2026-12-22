use std::fmt::Display;
use std::io::Cursor;
use std::sync::LazyLock;
use std::time::Duration;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, ImageReader};
use lofty::picture::MimeType;

use super::error::{Error, Result};

const TIMEOUT: Duration = Duration::from_secs(20);
const JPEG_QUALITY: u8 = 92;
/// One for all pictures: a list of tracks reuses its connections.
static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build()
        .into()
});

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
    match AGENT.get(url).call() {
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

/// Which part of the picture becomes the cover.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Crop {
    None,
    /// The largest centered square.
    CenterSquare,
    /// A rectangle in shares of the picture's width and height (0 to 1,
    /// `x` and `y` are the top left corner). Edges outside the picture are
    /// cut to it.
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
}

/// The pixel rectangle `(x, y, width, height)` to cut out, `None` when the
/// whole picture is kept.
pub fn region(crop: Crop, width: u32, height: u32) -> Result<Option<(u32, u32, u32, u32)>> {
    let (x0, y0, x1, y1) = match crop {
        Crop::None => return Ok(None),
        Crop::CenterSquare => {
            let side = width.min(height);
            let (x, y) = ((width - side) / 2, (height - side) / 2);
            (x, y, x + side, y + side)
        }
        Crop::Rect { x, y, w, h } => {
            if ![x, y, w, h].iter().all(|v| v.is_finite()) {
                return Err(bad_image("the crop is not a number"));
            }
            let edges = |from: f32, len: f32, size: u32| {
                let pixel =
                    |v: f32| (f64::from(v.clamp(0.0, 1.0)) * f64::from(size)).round() as u32;
                (pixel(from), pixel(from + len))
            };
            let (x0, x1) = edges(x, w, width);
            let (y0, y1) = edges(y, h, height);
            (x0, y0, x1, y1)
        }
    };
    if x1 <= x0 || y1 <= y0 {
        return Err(bad_image("the crop is empty"));
    }
    if (x0, y0, x1, y1) == (0, 0, width, height) {
        return Ok(None);
    }
    Ok(Some((x0, y0, x1 - x0, y1 - y0)))
}

/// JPEG and PNG pass through untouched unless they have to be cropped;
/// everything else becomes JPEG.
pub fn prepare(data: &[u8], crop: Crop) -> Result<Cover> {
    let reader = ImageReader::new(Cursor::new(data)).with_guessed_format()?;
    let mime = match reader.format() {
        Some(ImageFormat::Jpeg) => Some(MimeType::Jpeg),
        Some(ImageFormat::Png) => Some(MimeType::Png),
        _ => None,
    };
    let image = reader.decode().map_err(bad_image)?;
    let region = region(crop, image.width(), image.height())?;
    if let Some(mime) = mime
        && region.is_none()
    {
        return Ok(Cover {
            data: data.to_vec(),
            mime,
        });
    }
    let image = match region {
        Some((x, y, width, height)) => image.crop_imm(x, y, width, height),
        None => image,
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
        let square = prepare(&wide, Crop::CenterSquare).unwrap();
        assert_eq!(square.mime, MimeType::Jpeg);
        assert_eq!(size(&square.data), (18, 18));
        let kept = prepare(&wide, Crop::None).unwrap();
        assert_eq!((kept.mime, kept.data), (MimeType::Png, wide));
    }

    #[test]
    fn webp_becomes_jpeg() {
        let cover = prepare(&picture(8, 8, ImageFormat::WebP), Crop::CenterSquare).unwrap();
        assert_eq!(cover.mime, MimeType::Jpeg);
        assert_eq!(size(&cover.data), (8, 8));
    }

    /// Left half black, right half white.
    fn halves(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbImage::from_fn(width, height, |x, _| {
            if x < width / 2 {
                image::Rgb([0, 0, 0])
            } else {
                image::Rgb([255, 255, 255])
            }
        });
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(image)
            .write_to(&mut out, ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Crop {
        Crop::Rect { x, y, w, h }
    }

    #[test]
    fn rect_cuts_the_asked_part() {
        let right = prepare(&halves(20, 10), rect(0.5, 0.0, 0.5, 1.0)).unwrap();
        assert_eq!(right.mime, MimeType::Jpeg);
        assert_eq!(size(&right.data), (10, 10));
        let pixel = image::load_from_memory(&right.data).unwrap().to_rgb8();
        assert!(pixel.pixels().all(|p| p.0.iter().all(|&v| v > 240)));
        let left = prepare(&halves(20, 10), rect(0.0, 0.0, 0.25, 0.5)).unwrap();
        assert_eq!(size(&left.data), (5, 5));
        let pixel = image::load_from_memory(&left.data).unwrap().to_rgb8();
        assert!(pixel.pixels().all(|p| p.0.iter().all(|&v| v < 15)));
    }

    #[test]
    fn rect_over_the_whole_picture_keeps_the_bytes() {
        let wide = picture(32, 18, ImageFormat::Png);
        let kept = prepare(&wide, rect(0.0, 0.0, 1.0, 1.0)).unwrap();
        assert_eq!((kept.mime, kept.data), (MimeType::Png, wide));
    }

    #[test]
    fn rect_edges_outside_the_picture_are_cut() {
        let cover = prepare(&picture(32, 18, ImageFormat::Png), rect(0.5, 0.5, 1.0, 1.0)).unwrap();
        assert_eq!(size(&cover.data), (16, 9));
        let cover = prepare(
            &picture(32, 18, ImageFormat::Png),
            rect(-0.5, 0.0, 1.0, 1.0),
        )
        .unwrap();
        assert_eq!(size(&cover.data), (16, 18));
    }

    #[test]
    fn rect_that_is_empty_or_not_a_number_is_an_error() {
        let png = picture(32, 18, ImageFormat::Png);
        for crop in [
            rect(0.0, 0.0, 0.0, 1.0),
            rect(0.0, 0.0, -0.5, 1.0),
            rect(1.0, 0.0, 0.5, 1.0),
            rect(0.0, 0.0, 0.001, 1.0),
            rect(f32::NAN, 0.0, 1.0, 1.0),
            rect(0.0, 0.0, f32::INFINITY, 1.0),
        ] {
            assert!(prepare(&png, crop).is_err(), "{crop:?}");
        }
    }

    #[test]
    fn square_picture_stays_untouched_for_center_square() {
        let square = picture(18, 18, ImageFormat::Png);
        let kept = prepare(&square, Crop::CenterSquare).unwrap();
        assert_eq!((kept.mime, kept.data), (MimeType::Png, square));
    }

    #[test]
    fn rejects_non_images() {
        assert!(prepare(b"<html></html>", Crop::CenterSquare).is_err());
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
