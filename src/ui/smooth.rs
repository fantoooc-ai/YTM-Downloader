//! Eased wheel scrolling. iced's `scrollable` applies the wheel instantly and
//! has no setting for it, so a thin wrapper takes the wheel first, reports it,
//! and the app moves the scrollable a little every frame.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay};
use iced::mouse;
use iced::{Element, Event, Length, Rectangle, Size, Vector};

/// Pixels the wheel moves per notch; the same as iced's own scrolling.
const LINE: f32 = 60.0;
/// How quickly the view catches up with the target, in seconds.
const EASE: f32 = 0.07;
/// Closer than this counts as arrived.
const ARRIVED: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    List,
    Editor,
    Settings,
}

impl Pane {
    pub const ALL: [Pane; 3] = [Pane::List, Pane::Editor, Pane::Settings];

    pub fn id(self) -> &'static str {
        match self {
            Pane::List => "list-scroll",
            Pane::Editor => "editor-scroll",
            Pane::Settings => "settings-scroll",
        }
    }
}

/// Where a pane is and where the wheel wants it to be.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Glide {
    target: f32,
    pos: f32,
}

impl Glide {
    pub fn wheel(&mut self, delta: f32, max: f32) {
        self.target = (self.target + delta).clamp(0.0, max.max(0.0));
    }

    /// Where the content is now, in pixels from the top.
    pub fn offset(&self) -> f32 {
        self.pos
    }

    /// The scrollable moved by itself (scrollbar drag): follow it.
    pub fn sync(&mut self, offset: f32) {
        if !self.moving() {
            self.pos = offset;
            self.target = offset;
        }
    }

    pub fn moving(&self) -> bool {
        (self.target - self.pos).abs() > ARRIVED
    }

    /// The offset to show after `dt` seconds, or `None` when at rest.
    pub fn step(&mut self, dt: f32) -> Option<f32> {
        if !self.moving() {
            return None;
        }
        self.pos += (self.target - self.pos) * (1.0 - (-dt / EASE).exp());
        if !self.moving() {
            self.pos = self.target;
        }
        Some(self.pos)
    }
}

/// Wraps a vertical scrollable. `on_wheel` gets the distance in pixels (down
/// is positive) and the largest offset the content allows.
pub fn wheel<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    on_wheel: impl Fn(f32, f32) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(Wheel {
        content: content.into(),
        on_wheel: Box::new(on_wheel),
    })
}

struct Wheel<'a, Message> {
    content: Element<'a, Message>,
    on_wheel: Box<dyn Fn(f32, f32) -> Message + 'a>,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Wheel<'_, Message> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Mouse(mouse::Event::WheelScrolled { delta }) = event
            && cursor.is_over(layout.bounds())
        {
            let dy = match *delta {
                mouse::ScrollDelta::Lines { y, .. } => -y * LINE,
                mouse::ScrollDelta::Pixels { y, .. } => -y,
            };
            let bounds = layout.bounds();
            let content = layout
                .children()
                .next()
                .map_or(bounds.height, |child| child.bounds().height);
            shell.publish((self.on_wheel)(dy, content - bounds.height));
            shell.capture_event();
            return;
        }
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_clamps_to_the_content() {
        let mut glide = Glide::default();
        glide.wheel(-60.0, 500.0);
        assert!(!glide.moving());
        glide.wheel(700.0, 500.0);
        assert_eq!(glide.target, 500.0);
        glide.wheel(60.0, 500.0);
        assert_eq!(glide.target, 500.0);
    }

    #[test]
    fn steps_ease_towards_the_target_and_stop() {
        let mut glide = Glide::default();
        glide.wheel(120.0, 500.0);
        let first = glide.step(0.016).unwrap();
        assert!(first > 0.0 && first < 120.0);
        let mut last = first;
        for _ in 0..200 {
            match glide.step(0.016) {
                Some(y) => {
                    assert!(y >= last);
                    last = y;
                }
                None => break,
            }
        }
        assert_eq!(glide.pos, 120.0);
        assert_eq!(glide.step(0.016), None);
    }

    #[test]
    fn sync_follows_only_when_at_rest() {
        let mut glide = Glide::default();
        glide.sync(40.0);
        assert_eq!((glide.pos, glide.target), (40.0, 40.0));
        glide.wheel(100.0, 500.0);
        glide.sync(10.0);
        assert_eq!((glide.pos, glide.target), (40.0, 140.0));
    }
}
