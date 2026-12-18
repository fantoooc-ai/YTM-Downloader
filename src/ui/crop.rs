//! Free cropping of the cover: the frame, worked out in picture pixels, and a
//! widget that draws it over the picture and lets it be dragged.

use iced::advanced::image::{self, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget};
use iced::mouse;
use iced::{Color, Element, Event, Length, Point, Rectangle, Size};

use super::theme;
use crate::backend::cover::{self, Crop};

/// How far inside and outside a frame edge the mouse still takes hold of it.
const GRAB_IN: f32 = 12.0;
const GRAB_OUT: f32 = 6.0;
/// The smallest frame on the screen: the grab zones still leave a body.
const MIN_ON_SCREEN: f32 = 44.0;
/// The corner brackets.
const LEG: f32 = 16.0;
const THICK: f32 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Square,
    Original,
    Free,
}

impl Preset {
    /// Where the preset sits in the switch.
    pub fn index(self) -> f32 {
        match self {
            Preset::Square => 0.0,
            Preset::Original => 1.0,
            Preset::Free => 2.0,
        }
    }
}

/// The chosen preset and the part of the picture it keeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Selection {
    pub preset: Preset,
    pub crop: Crop,
}

impl Selection {
    pub fn of(preset: Preset) -> Self {
        let crop = match preset {
            Preset::Square => Crop::CenterSquare,
            Preset::Original => Crop::None,
            Preset::Free => Crop::Rect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
        };
        Self { preset, crop }
    }

    /// `Free` starts from the frame that is there; the others start anew.
    pub fn switch(self, preset: Preset, picture: Size<u32>) -> Self {
        if preset == self.preset {
            self
        } else if preset == Preset::Free {
            let crop = shares(area(self.crop, picture), picture);
            Self { preset, crop }
        } else {
            Self::of(preset)
        }
    }
}

/// What `cover::prepare` will cut out of a picture of this size.
pub fn area(crop: Crop, picture: Size<u32>) -> Rectangle<u32> {
    let (x, y, width, height) = cover::region(crop, picture.width, picture.height)
        .ok()
        .flatten()
        .unwrap_or((0, 0, picture.width, picture.height));
    Rectangle {
        x,
        y,
        width,
        height,
    }
}

fn shares(area: Rectangle<u32>, picture: Size<u32>) -> Crop {
    let share = |part: u32, of: u32| part as f32 / of as f32;
    Crop::Rect {
        x: share(area.x, picture.width),
        y: share(area.y, picture.height),
        w: share(area.width, picture.width),
        h: share(area.height, picture.height),
    }
}

/// Which sides of the frame follow the mouse: -1 is left or top, 1 is right or
/// bottom. Both zero moves the whole frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Grip {
    x: i8,
    y: i8,
}

/// What a press at `at` takes hold of, `None` when it is clear of the frame.
fn grip_at(frame: Rectangle, at: Point) -> Option<Grip> {
    let side = |v: f32, from: f32, to: f32| {
        if v < from - GRAB_OUT || v > to + GRAB_OUT {
            return None;
        }
        let (near, far) = (v - from, to - v);
        Some(if near <= GRAB_IN && near <= far {
            -1
        } else if far <= GRAB_IN {
            1
        } else {
            0
        })
    };
    Some(Grip {
        x: side(at.x, frame.x, frame.x + frame.width)?,
        y: side(at.y, frame.y, frame.y + frame.height)?,
    })
}

/// One axis of a free resize: `side` says which end moves by `delta`.
fn stretch(side: i8, lo: i64, len: i64, delta: i64, size: i64, min: i64) -> (i64, i64) {
    let hi = lo + len;
    match side {
        -1 => {
            let lo = (lo + delta).clamp(0, (hi - min).max(0));
            (lo, hi - lo)
        }
        1 => {
            let hi = (hi + delta).clamp((lo + min).min(size), size);
            (lo, hi - lo)
        }
        _ => (lo, len),
    }
}

/// The frame after its grip moved by `(dx, dy)` picture pixels from `start`.
/// It stays inside the picture, and `square` keeps it one.
fn drag(
    start: Rectangle<u32>,
    grip: Grip,
    (dx, dy): (i64, i64),
    picture: Size<u32>,
    square: bool,
    min: u32,
) -> Rectangle<u32> {
    let (x, w) = (i64::from(start.x), i64::from(start.width));
    let (y, h) = (i64::from(start.y), i64::from(start.height));
    let (width, height) = (i64::from(picture.width), i64::from(picture.height));
    let min = i64::from(min);
    let ((x, w), (y, h)) = if (grip.x, grip.y) == (0, 0) {
        (
            ((x + dx).clamp(0, width - w), w),
            ((y + dy).clamp(0, height - h), h),
        )
    } else if square {
        // How far an axis can grow while the opposite side holds still.
        let room = |side: i8, lo: i64, len: i64, size: i64| match side {
            -1 => lo + len,
            1 => size - lo,
            _ => size,
        };
        let max = room(grip.x, x, w, width).min(room(grip.y, y, h, height));
        // On a corner the mouse leads with the axis it moved more along.
        let wanted = if grip.y == 0 || (grip.x != 0 && dx.abs() >= dy.abs()) {
            w + i64::from(grip.x) * dx
        } else {
            h + i64::from(grip.y) * dy
        };
        let side = wanted.clamp(min.min(max), max);
        let place = |grip: i8, lo: i64, len: i64, size: i64| match grip {
            -1 => lo + len - side,
            1 => lo,
            _ => (lo + (len - side) / 2).clamp(0, size - side),
        };
        (
            (place(grip.x, x, w, width), side),
            (place(grip.y, y, h, height), side),
        )
    } else {
        (
            stretch(grip.x, x, w, dx, width, min),
            stretch(grip.y, y, h, dy, height, min),
        )
    };
    Rectangle {
        x: x as u32,
        y: y as u32,
        width: w as u32,
        height: h as u32,
    }
}

/// The picture with the crop frame on it, as large as fits into `max`.
/// `on_change` is `None` while the frame cannot be edited.
pub fn cropper<'a, Message: 'a>(
    handle: image::Handle,
    picture: Size<u32>,
    selection: Selection,
    max: Size,
    on_change: Option<fn(Crop) -> Message>,
) -> Element<'a, Message> {
    Element::new(Cropper {
        handle,
        picture,
        selection,
        max,
        on_change,
    })
}

struct Cropper<Message> {
    handle: image::Handle,
    /// The size of the original, which the frame is measured in.
    picture: Size<u32>,
    selection: Selection,
    max: Size,
    on_change: Option<fn(Crop) -> Message>,
}

/// The grip held, where it was pressed and the frame at that moment.
#[derive(Default)]
struct Held(Option<(Grip, Point, Rectangle<u32>)>);

impl<Message> Cropper<Message> {
    fn editing(&self) -> Option<fn(Crop) -> Message> {
        self.on_change
            .filter(|_| self.selection.preset != Preset::Original)
    }

    /// The frame on the screen.
    fn frame(&self, bounds: Rectangle) -> Rectangle {
        let area = area(self.selection.crop, self.picture);
        let x = bounds.width / self.picture.width as f32;
        let y = bounds.height / self.picture.height as f32;
        Rectangle {
            x: bounds.x + area.x as f32 * x,
            y: bounds.y + area.y as f32 * y,
            width: area.width as f32 * x,
            height: area.height as f32 * y,
        }
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Cropper<Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Held>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Held::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let max = limits.max();
        let (width, height) = (self.picture.width as f32, self.picture.height as f32);
        let scale =
            (self.max.width.min(max.width) / width).min(self.max.height.min(max.height) / height);
        layout::Node::new(Size::new(width * scale, height * scale))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        renderer.draw_image(image::Image::new(self.handle.clone()), bounds, bounds);
        if self.selection.preset == Preset::Original {
            return;
        }
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let frame = self.frame(bounds);
        // A layer of its own: within one layer quads are drawn under images.
        renderer.with_layer(clip, |renderer| {
            let mut fill = |x: f32, y: f32, width: f32, height: f32, color: Color| {
                if width > 0.0 && height > 0.0 {
                    let bounds = Rectangle {
                        x,
                        y,
                        width,
                        height,
                    };
                    let quad = Quad {
                        bounds,
                        snap: true,
                        ..Quad::default()
                    };
                    renderer.fill_quad(quad, color);
                }
            };
            let (right, bottom) = (frame.x + frame.width, frame.y + frame.height);
            let below = bounds.y + bounds.height - bottom;
            let after = bounds.x + bounds.width - right;
            let dim = theme::CROP_DIM;
            fill(bounds.x, bounds.y, bounds.width, frame.y - bounds.y, dim);
            fill(bounds.x, bottom, bounds.width, below, dim);
            fill(bounds.x, frame.y, frame.x - bounds.x, frame.height, dim);
            fill(right, frame.y, after, frame.height, dim);
            for third in [frame.width / 3.0, frame.width / 1.5] {
                fill(
                    frame.x + third,
                    frame.y,
                    1.0,
                    frame.height,
                    theme::CROP_THIRDS,
                );
            }
            for third in [frame.height / 3.0, frame.height / 1.5] {
                fill(
                    frame.x,
                    frame.y + third,
                    frame.width,
                    1.0,
                    theme::CROP_THIRDS,
                );
            }
            let line = theme::CROP_LINE;
            fill(frame.x, frame.y, frame.width, 1.0, line);
            fill(frame.x, bottom - 1.0, frame.width, 1.0, line);
            fill(frame.x, frame.y + 1.0, 1.0, frame.height - 2.0, line);
            fill(right - 1.0, frame.y + 1.0, 1.0, frame.height - 2.0, line);
            let leg = LEG.min(frame.width / 2.0).min(frame.height / 2.0);
            let white = theme::CROP_HANDLE;
            for (x, side) in [(frame.x, frame.x), (right - leg, right - THICK)] {
                for (y, end) in [(frame.y, frame.y), (bottom - THICK, bottom - leg)] {
                    fill(x, y, leg, THICK, white);
                    fill(side, end, THICK, leg, white);
                }
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let held = tree.state.downcast_mut::<Held>();
        let Some(on_change) = self.editing() else {
            held.0 = None;
            return;
        };
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(at) = cursor.position_over(bounds) else {
                    return;
                };
                if let Some(grip) = grip_at(self.frame(bounds), at) {
                    held.0 = Some((grip, at, area(self.selection.crop, self.picture)));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                // `land`: the drag goes on outside the scrolled pane too.
                let (Some((grip, origin, start)), Some(at)) = (held.0, cursor.land().position())
                else {
                    return;
                };
                // Picture pixels per screen pixel.
                let scale = self.picture.width as f32 / bounds.width;
                let delta = (
                    ((at.x - origin.x) * scale).round() as i64,
                    ((at.y - origin.y) * scale).round() as i64,
                );
                let shorter = self.picture.width.min(self.picture.height);
                let min = ((MIN_ON_SCREEN * scale).round() as u32).min(shorter);
                let square = self.selection.preset == Preset::Square;
                let new = drag(start, grip, delta, self.picture, square, min);
                if new != area(self.selection.crop, self.picture) {
                    shell.publish(on_change(shares(new, self.picture)));
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if held.0.take().is_some() {
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if self.editing().is_none() {
            return mouse::Interaction::None;
        }
        let held = tree.state.downcast_ref::<Held>().0;
        let bounds = layout.bounds();
        let grip = match held {
            Some((grip, ..)) => Some(grip),
            None => cursor
                .position_over(bounds)
                .and_then(|at| grip_at(self.frame(bounds), at)),
        };
        grip.map_or(mouse::Interaction::None, |grip| match (grip.x, grip.y) {
            (0, 0) if held.is_some() => mouse::Interaction::Grabbing,
            (0, 0) => mouse::Interaction::Grab,
            (_, 0) => mouse::Interaction::ResizingHorizontally,
            (0, _) => mouse::Interaction::ResizingVertically,
            (x, y) if x == y => mouse::Interaction::ResizingDiagonallyDown,
            _ => mouse::Interaction::ResizingDiagonallyUp,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PICTURE: Size<u32> = Size::new(1280, 720);

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Rectangle<u32> {
        Rectangle {
            x,
            y,
            width,
            height,
        }
    }

    fn grip(x: i8, y: i8) -> Grip {
        Grip { x, y }
    }

    #[test]
    fn shares_give_back_the_same_pixels() {
        for picture in [PICTURE, Size::new(1001, 667), Size::new(4000, 2999)] {
            for step in 0..200 {
                let area = rect(step, step / 2, picture.width - 2 * step, 301 + step);
                assert_eq!(super::area(shares(area, picture), picture), area);
            }
        }
    }

    #[test]
    fn a_square_frame_stays_square_and_inside() {
        let start = area(Crop::CenterSquare, PICTURE);
        let moves = [-2000, -333, -1, 0, 1, 333, 2000];
        for (x, y) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
            for dx in moves {
                for dy in moves {
                    let new = drag(start, grip(x, y), (dx, dy), PICTURE, true, 100);
                    assert_eq!(new.width, new.height);
                    assert!(new.width >= 100);
                    assert!(new.x + new.width <= 1280 && new.y + new.height <= 720);
                }
            }
        }
        // A side edge grows the square around the middle of the other axis.
        let small = rect(100, 100, 200, 200);
        let new = drag(small, grip(1, 0), (100, 0), PICTURE, true, 100);
        assert_eq!(new, rect(100, 50, 300, 300));
    }

    #[test]
    fn a_free_frame_moves_its_sides_and_stops_at_the_borders() {
        let start = rect(100, 100, 400, 300);
        let free = |g, d| drag(start, g, d, PICTURE, false, 50);
        assert_eq!(free(grip(0, 0), (-500, 900)), rect(0, 420, 400, 300));
        assert_eq!(free(grip(1, 0), (100, 77)), rect(100, 100, 500, 300));
        assert_eq!(free(grip(-1, -1), (-900, -900)), rect(0, 0, 500, 400));
        assert_eq!(free(grip(1, 1), (-900, -900)), rect(100, 100, 50, 50));
        assert_eq!(free(grip(-1, 0), (900, 0)), rect(450, 100, 50, 300));
    }

    #[test]
    fn the_grip_depends_on_the_place() {
        let frame = Rectangle {
            x: 10.0,
            y: 10.0,
            width: 100.0,
            height: 60.0,
        };
        let at = |x, y| grip_at(frame, Point::new(x, y));
        assert_eq!(at(60.0, 40.0), Some(grip(0, 0)));
        assert_eq!(at(5.0, 40.0), Some(grip(-1, 0)));
        assert_eq!(at(100.0, 40.0), Some(grip(1, 0)));
        assert_eq!(at(60.0, 72.0), Some(grip(0, 1)));
        assert_eq!(at(12.0, 12.0), Some(grip(-1, -1)));
        assert_eq!(at(112.0, 8.0), Some(grip(1, -1)));
        assert_eq!(at(130.0, 40.0), None);
    }

    #[test]
    fn free_starts_from_the_current_frame() {
        let square = Selection::of(Preset::Square);
        let free = square.switch(Preset::Free, PICTURE);
        assert_eq!(area(free.crop, PICTURE), rect(280, 0, 720, 720));
        let original = Selection::of(Preset::Original).switch(Preset::Free, PICTURE);
        assert_eq!(area(original.crop, PICTURE), rect(0, 0, 1280, 720));
        assert_eq!(free.switch(Preset::Square, PICTURE), square);
    }
}
