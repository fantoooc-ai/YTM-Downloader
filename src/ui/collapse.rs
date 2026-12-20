//! A row that shrinks away while it leaves a list. No stock widget has a
//! height that follows its content's height, so this one lays the content out
//! as usual, reports a scaled height and clips the content to it.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, overlay};
use iced::mouse;
use iced::{Element, Event, Length, Rectangle, Size, Vector};

/// `open` is the share of the content's height that stays, 1 to 0.
pub fn collapse<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    open: f32,
) -> Element<'a, Message> {
    Element::new(Collapse {
        content: content.into(),
        open: open.clamp(0.0, 1.0),
    })
}

struct Collapse<'a, Message> {
    content: Element<'a, Message>,
    open: f32,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Collapse<'_, Message> {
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
        Size::new(self.content.as_widget().size().width, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self.content.as_widget_mut().layout(tree, renderer, limits);
        let size = content.size();
        layout::Node::with_children(
            Size::new(size.width, size.height * self.open),
            vec![content],
        )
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
        let bounds = layout.bounds();
        let (Some(clipped), Some(content)) =
            (bounds.intersection(viewport), layout.children().next())
        else {
            return;
        };
        renderer.with_layer(clipped, |renderer| {
            self.content
                .as_widget()
                .draw(tree, renderer, theme, style, content, cursor, &clipped);
        });
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(content) = layout.children().next() {
            self.content
                .as_widget_mut()
                .operate(tree, content, renderer, operation);
        }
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
        if let Some(content) = layout.children().next() {
            self.content.as_widget_mut().update(
                tree, event, content, cursor, renderer, clipboard, shell, viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        layout
            .children()
            .next()
            .map_or(mouse::Interaction::None, |content| {
                self.content
                    .as_widget()
                    .mouse_interaction(tree, content, cursor, viewport, renderer)
            })
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            tree,
            layout.children().next()?,
            renderer,
            viewport,
            translation,
        )
    }
}
