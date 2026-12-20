//! Pictures cut to their part and rounded in advance. The CPU renderer
//! ignores the crop and the corner radius of an image and stretches the whole
//! bitmap into its widget, so a picture is drawn from a bitmap that already
//! has its final shape; that looks the same on every renderer.

use iced::advanced::image::Id;
use iced::widget::image::Handle;
use iced::{Rectangle, Size};
use image::imageops::{self, FilterType};
use image::{ImageBuffer, Rgba};

/// Which baked bitmap is meant: the source picture and how it was shaped.
#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    source: Id,
    part: Rectangle<u32>,
    out: Size<u32>,
    radius: u32,
}

impl Key {
    pub fn new(source: &Handle, part: Rectangle<u32>, out: Size<u32>, radius: f32) -> Self {
        Key {
            source: source.id(),
            part,
            out,
            radius: radius.to_bits(),
        }
    }
}

/// The `part` of the picture, scaled to `out` and with its corners rounded by
/// `radius` (in pixels of `out`). `None` for a handle that is not decoded
/// pixels, or a part that is not inside the picture.
pub fn bake(source: &Handle, part: Rectangle<u32>, out: Size<u32>, radius: f32) -> Option<Handle> {
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = source
    else {
        return None;
    };
    let fits = part.width > 0
        && part.height > 0
        && part.x.checked_add(part.width)? <= *width
        && part.y.checked_add(part.height)? <= *height;
    if !fits || out.width == 0 || out.height == 0 {
        return None;
    }
    let picture = ImageBuffer::<Rgba<u8>, &[u8]>::from_raw(*width, *height, &pixels[..])?;
    let cut = imageops::crop_imm(&picture, part.x, part.y, part.width, part.height);
    let mut baked = imageops::resize(&*cut, out.width, out.height, FilterType::Lanczos3);
    round_corners(&mut baked, radius);
    Some(Handle::from_rgba(out.width, out.height, baked.into_raw()))
}

/// Multiplies the alpha of the corner pixels by how much of each is inside a
/// circle of `radius`, so the edge is smooth.
fn round_corners(picture: &mut ImageBuffer<Rgba<u8>, Vec<u8>>, radius: f32) {
    let (width, height) = picture.dimensions();
    let radius = radius.min(width as f32 / 2.0).min(height as f32 / 2.0);
    if radius <= 0.0 {
        return;
    }
    let reach = radius.ceil() as u32;
    for y in 0..reach.min(height) {
        for x in 0..reach.min(width) {
            let dx = radius - (x as f32 + 0.5);
            let dy = radius - (y as f32 + 0.5);
            if dx <= 0.0 || dy <= 0.0 {
                continue;
            }
            let inside = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            if inside >= 1.0 {
                continue;
            }
            for (cx, cy) in [
                (x, y),
                (width - 1 - x, y),
                (x, height - 1 - y),
                (width - 1 - x, height - 1 - y),
            ] {
                let pixel = picture.get_pixel_mut(cx, cy);
                pixel[3] = (pixel[3] as f32 * inside).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(handle: &Handle) -> (u32, u32, Vec<u8>) {
        match handle {
            Handle::Rgba {
                width,
                height,
                pixels,
                ..
            } => (*width, *height, pixels.to_vec()),
            _ => panic!("not decoded pixels"),
        }
    }

    fn at(handle: &Handle, x: u32, y: u32) -> [u8; 4] {
        let (width, _, data) = pixels(handle);
        let i = ((y * width + x) * 4) as usize;
        [data[i], data[i + 1], data[i + 2], data[i + 3]]
    }

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Rectangle<u32> {
        Rectangle {
            x,
            y,
            width,
            height,
        }
    }

    /// Left half red, right half blue, all opaque.
    fn halves(width: u32, height: u32) -> Handle {
        let mut data = Vec::new();
        for _ in 0..height {
            for x in 0..width {
                data.extend(if x < width / 2 {
                    [255, 0, 0, 255]
                } else {
                    [0, 0, 255, 255]
                });
            }
        }
        Handle::from_rgba(width, height, data)
    }

    #[test]
    fn corners_are_transparent_and_the_rest_is_opaque() {
        let white = Handle::from_rgba(40, 40, vec![255; 40 * 40 * 4]);
        let baked = bake(&white, rect(0, 0, 40, 40), Size::new(40, 40), 10.0).unwrap();
        for corner in [(0, 0), (39, 0), (0, 39), (39, 39)] {
            assert_eq!(at(&baked, corner.0, corner.1)[3], 0, "{corner:?}");
        }
        for inside in [(20, 20), (20, 0), (0, 20), (39, 20), (20, 39)] {
            assert_eq!(at(&baked, inside.0, inside.1)[3], 255, "{inside:?}");
        }
    }

    #[test]
    fn the_edge_of_a_corner_is_smooth() {
        let white = Handle::from_rgba(40, 40, vec![255; 40 * 40 * 4]);
        let baked = bake(&white, rect(0, 0, 40, 40), Size::new(40, 40), 10.0).unwrap();
        // Some pixel of the corner is only partly covered by the circle.
        let partly = (0..10)
            .flat_map(|y| (0..10).map(move |x| (x, y)))
            .any(|(x, y)| (1..255).contains(&at(&baked, x, y)[3]));
        assert!(partly);
    }

    #[test]
    fn the_right_part_is_taken() {
        let source = halves(20, 10);
        let right = bake(&source, rect(10, 0, 10, 10), Size::new(10, 10), 0.0).unwrap();
        assert_eq!(at(&right, 5, 5), [0, 0, 255, 255]);
        let left = bake(&source, rect(0, 0, 10, 10), Size::new(10, 10), 0.0).unwrap();
        assert_eq!(at(&left, 5, 5), [255, 0, 0, 255]);
    }

    #[test]
    fn a_part_that_is_not_square_keeps_its_shape() {
        let source = halves(20, 10);
        let baked = bake(&source, rect(0, 0, 20, 10), Size::new(40, 20), 0.0).unwrap();
        let (width, height, _) = pixels(&baked);
        assert_eq!((width, height), (40, 20));
    }

    #[test]
    fn a_radius_larger_than_the_picture_is_limited() {
        let white = Handle::from_rgba(10, 10, vec![255; 10 * 10 * 4]);
        let baked = bake(&white, rect(0, 0, 10, 10), Size::new(10, 10), 100.0).unwrap();
        assert_eq!(at(&baked, 0, 0)[3], 0);
    }

    #[test]
    fn not_decoded_pixels_or_a_part_outside_give_none() {
        let encoded = Handle::from_bytes(vec![0u8; 4]);
        assert!(bake(&encoded, rect(0, 0, 1, 1), Size::new(1, 1), 0.0).is_none());
        let source = halves(20, 10);
        assert!(bake(&source, rect(15, 0, 10, 10), Size::new(10, 10), 0.0).is_none());
        assert!(bake(&source, rect(0, 0, 0, 10), Size::new(10, 10), 0.0).is_none());
        assert!(bake(&source, rect(0, 0, 10, 10), Size::new(0, 10), 0.0).is_none());
    }
}
