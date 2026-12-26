//! Controls that stand together take cells of one size, as Unreal's
//! `SUniformWrapPanel` gives them: the widest sets the cell, those that do not
//! fit go on another row, and the rows are kept even.

use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Element, Event, Length, Pixels, Rectangle, Renderer, Size, Theme, Vector};

pub struct Uniform<'a, Message> {
    children: Vec<Element<'a, Message>>,
    spacing: f32,
    /// Whether the cells share the whole width there is.
    fill: bool,
    /// The least width of a cell, so groups apart from each other can match.
    at_least: f32,
}

/// A group of `controls`. Each is as narrow as what it says: one that fills
/// would make every cell the whole width. A control centres its own words.
pub fn uniform<'a, Message, C: Into<Element<'a, Message>>>(
    controls: impl IntoIterator<Item = C>,
) -> Uniform<'a, Message> {
    Uniform {
        children: controls.into_iter().map(Into::into).collect(),
        spacing: 6.0,
        fill: false,
        at_least: 0.0,
    }
}

impl<'a, Message> Uniform<'a, Message> {
    pub fn push(mut self, control: impl Into<Element<'a, Message>>) -> Self {
        self.children.push(control.into());
        self
    }

    pub fn extend<C: Into<Element<'a, Message>>>(
        mut self,
        controls: impl IntoIterator<Item = C>,
    ) -> Self {
        self.children.extend(controls.into_iter().map(Into::into));
        self
    }

    pub fn spacing(mut self, spacing: impl Into<Pixels>) -> Self {
        self.spacing = spacing.into().0;
        self
    }

    pub fn at_least(mut self, width: f32) -> Self {
        self.at_least = width;
        self
    }

    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
}

/// How many of `count` cells go on a row of `available`, the rows as even as
/// they can be: fourteen that fit nine at a time stand seven and seven.
fn columns(count: usize, cell: f32, available: f32, spacing: f32) -> usize {
    // A width that is just the cells must hold them all, whatever the rounding.
    let fits = ((available + spacing) / (cell + spacing) + 0.01) as usize;
    let rows = count.div_ceil(fits.clamp(1, count.max(1)));
    count.div_ceil(rows.max(1)).max(1)
}

impl<Message> Widget<Message, Theme, Renderer> for Uniform<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn size(&self) -> Size<Length> {
        let width = if self.fill {
            Length::Fill
        } else {
            Length::Shrink
        };
        Size::new(width, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let available = limits.max();
        let natural = layout::Limits::new(Size::ZERO, available);
        let mut cell = Size::ZERO;
        for (child, tree) in self.children.iter_mut().zip(&mut tree.children) {
            let node = child.as_widget_mut().layout(tree, renderer, &natural);
            let size = node.size();
            cell = Size::new(cell.width.max(size.width), cell.height.max(size.height));
        }
        let count = self.children.len();
        if count == 0 {
            return layout::Node::new(Size::ZERO);
        }
        cell.width = cell.width.max(self.at_least);
        let columns = columns(count, cell.width, available.width, self.spacing);
        let gaps = self.spacing * (columns - 1) as f32;
        if self.fill || cell.width * columns as f32 + gaps > available.width {
            cell.width = ((available.width - gaps) / columns as f32).max(0.0);
        }
        let held = layout::Limits::new(cell, cell);
        let nodes = self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .enumerate()
            .map(|(at, (child, tree))| {
                let x = (at % columns) as f32 * (cell.width + self.spacing);
                let y = (at / columns) as f32 * (cell.height + self.spacing);
                child
                    .as_widget_mut()
                    .layout(tree, renderer, &held)
                    .move_to((x, y))
            })
            .collect();
        let rows = count.div_ceil(columns);
        let size = Size::new(
            columns as f32 * cell.width + gaps,
            rows as f32 * cell.height + self.spacing * (rows - 1) as f32,
        );
        layout::Node::with_children(size, nodes)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            self.children
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
                .for_each(|((child, state), layout)| {
                    let child = child.as_widget_mut();
                    child.operate(state, layout, renderer, operation);
                });
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        for ((child, tree), layout) in self
            .children
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            child.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((child, tree), layout)| {
                let child = child.as_widget();
                child.mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .fold(mouse::Interaction::default(), Ord::max)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        for ((child, tree), layout) in self
            .children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .filter(|(_, layout)| layout.bounds().intersects(viewport))
        {
            let child = child.as_widget();
            child.draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let children = &mut self.children;
        overlay::from_children(children, tree, layout, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Uniform<'a, Message>> for Element<'a, Message> {
    fn from(uniform: Uniform<'a, Message>) -> Self {
        Self::new(uniform)
    }
}

#[cfg(test)]
mod tests {
    use super::columns;

    #[test]
    fn the_rows_of_a_group_are_kept_even() {
        // Fourteen tabs: one row where they fit, else two of seven.
        assert_eq!(columns(14, 120.0, 2000.0, 2.0), 14);
        assert_eq!(columns(14, 120.0, 1100.0, 2.0), 7);
        assert_eq!(columns(14, 120.0, 900.0, 2.0), 7);
        // Seven buttons that fit five at a time stand four and three.
        assert_eq!(columns(7, 80.0, 440.0, 6.0), 4);
        assert_eq!(columns(3, 100.1, 3.0 * 100.1 + 2.0 * 6.0, 6.0), 3);
    }

    #[test]
    fn a_narrow_or_empty_group_still_has_a_column() {
        assert_eq!(columns(5, 200.0, 0.0, 6.0), 1);
        assert_eq!(columns(0, 80.0, 400.0, 6.0), 1);
    }
}
