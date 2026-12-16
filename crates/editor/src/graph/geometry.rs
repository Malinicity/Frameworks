use iced::{Point, Rectangle, Size};
use visual::graph::{Graph, Kind, Node, NodeId};

pub const COMMENT_FRAME: Rectangle = Rectangle { x: 15.0, y: 62.0, width: 1135.0, height: 365.0 };

pub fn origin(node: &Node) -> Point {
    Point::new(node.position().x() as f32, node.position().y() as f32)
}

pub fn size(node: &Node) -> Size {
    if node.kind() == Kind::Comment {
        return Size::new(158.0, 80.0);
    }
    let width = (node.title().encode_utf16().count() as f32 * 7.0 + 42.0).clamp(158.0, 228.0);
    let rows = node.kind().inputs().len().max(node.kind().outputs().len()).max(1);
    Size::new(if node.kind() == Kind::Reroute { 100.0 } else { width }, 48.0 + rows as f32 * 25.0)
}

pub fn bounds(node: &Node) -> Rectangle {
    Rectangle::new(origin(node), size(node))
}

pub fn anchor(node: &Node, position: Point, output: bool, index: usize) -> Point {
    Point::new(
        position.x + if output { size(node).width } else { 0.0 },
        position.y + 45.0 + index as f32 * 25.0,
    )
}

pub fn extent(graph: &Graph, selected: &[NodeId]) -> Option<Rectangle> {
    let mut nodes = graph.nodes().filter(|node| selected.is_empty() || selected.binary_search(&node.id()).is_ok());
    let first = bounds(nodes.next()?);
    Some(nodes.fold(first, |total, node| {
        let next = bounds(node);
        let x = total.x.min(next.x);
        let y = total.y.min(next.y);
        Rectangle {
            x,
            y,
            width: (total.x + total.width).max(next.x + next.width) - x,
            height: (total.y + total.height).max(next.y + next.height) - y,
        }
    }))
}

pub struct Minimap {
    pub rect: Rectangle,
    pub world: Rectangle,
    pub scale: f32,
}

impl Minimap {
    pub fn new(graph: &Graph, viewport: Rectangle) -> Option<Self> {
        let mut world = extent(graph, &[])?;
        world.x -= 20.0;
        world.y -= 20.0;
        world.width += 40.0;
        world.height += 40.0;
        let rect = Rectangle {
            x: viewport.x + viewport.width - 162.0,
            y: viewport.y + viewport.height - 102.0,
            width: 150.0,
            height: 90.0,
        };
        let scale = (140.0 / world.width).min(80.0 / world.height);
        Some(Self { rect, world, scale })
    }

    pub fn project(&self, rect: Rectangle) -> Rectangle {
        Rectangle {
            x: self.rect.x + 5.0 + (rect.x - self.world.x) * self.scale,
            y: self.rect.y + 5.0 + (rect.y - self.world.y) * self.scale,
            width: rect.width * self.scale,
            height: rect.height * self.scale,
        }
    }

    pub fn point(&self, point: Point) -> Point {
        Point::new(
            (point.x - self.rect.x - 5.0) / self.scale + self.world.x,
            (point.y - self.rect.y - 5.0) / self.scale + self.world.y,
        )
    }
}
