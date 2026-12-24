//! Where the controls are after edits the engine has not laid out yet.

use super::{Area, Areas, Widget, edges};
use crate::graph::Float;

impl Widget {
    /// Where the controls are now, from where the engine showed those of `built`: an anchor,
    /// an offset or a minimum size that changed since moves its control as `Control` moves it.
    /// What a container would do with a change is not known until the engine lays it out.
    pub fn placed(&self, built: &Widget, seen: &Areas, canvas: Area) -> Areas {
        let mut found = Areas::new();
        for node in &self.nodes {
            let old = built.node(node.id).filter(|old| old.parent == node.parent);
            let (was, now) = match node.parent {
                Some(parent) => (seen.get(&parent).copied(), found.get(&parent).copied()),
                None => (Some(canvas), Some(canvas)),
            };
            let Some(now) = now else {
                continue;
            };
            let contained = self.container_of(node.id).is_some();
            let least = node.minimum;
            let area = match (old, seen.get(&node.id), was) {
                (Some(old), Some(shown), Some(was)) if contained => {
                    let grown = |shown: f64, old: Float, new: Float| {
                        if old == new {
                            shown
                        } else {
                            (shown + new.get() - old.get()).max(new.get())
                        }
                    };
                    Area {
                        x: shown.x + now.x - was.x,
                        y: shown.y + now.y - was.y,
                        width: grown(shown.width, old.minimum.width, least.width),
                        height: grown(shown.height, old.minimum.height, least.height),
                    }
                }
                (Some(old), Some(shown), Some(was)) => {
                    let [left, top, right, bottom] = edges(node, now);
                    let [old_left, old_top, old_right, old_bottom] = edges(old, was);
                    let x = shown.x + left - old_left;
                    let y = shown.y + top - old_top;
                    let far = shown.x + shown.width + right - old_right;
                    let low = shown.y + shown.height + bottom - old_bottom;
                    Area {
                        x,
                        y,
                        width: (far - x).max(least.width.get()),
                        height: (low - y).max(least.height.get()),
                    }
                }
                _ if contained => continue,
                _ => {
                    let [x, y, far, low] = edges(node, now);
                    Area {
                        x,
                        y,
                        width: (far - x).max(least.width.get()),
                        height: (low - y).max(least.height.get()),
                    }
                }
            };
            found.insert(node.id, area);
        }
        found
    }
}
