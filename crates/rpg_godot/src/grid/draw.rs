//! What a grid looks like: its cells, the items on them with their pictures and
//! counts, the cursor and where the item in hand would go. The colors are those
//! of the theme under the type `ItemGrid`, or the ones here.

use super::keys::Themed;
use super::{ItemGrid, hand};
use godot::classes::control::MouseFilter;
use godot::classes::texture_rect::{ExpandMode, StretchMode};
use godot::classes::{ColorRect, Control, ResourceLoader, Texture2D, TextureRect};
use godot::global::HorizontalAlignment;
use godot::prelude::*;
use inventory_core::{Catalog, ItemProtoId};
use std::f32::consts::FRAC_PI_2;

/// What a kind of item looks like, asked of the content and the project once.
#[derive(Clone)]
pub(super) struct Look {
    proto: ItemProtoId,
    picture: Option<Gd<Texture2D>>,
    name: Option<GString>,
}

/// The pixels of `size` cells from `cell`.
fn area(side: f32, cell: (u8, u8), size: (u8, u8)) -> Rect2 {
    let pair = |(x, y): (u8, u8)| Vector2::new(f32::from(x), f32::from(y)) * side;
    Rect2::new(pair(cell), pair(size))
}

/// The frame an item of `size` cells from `cell` is drawn in.
pub(super) fn frame(side: f32, cell: (u8, u8), size: (u8, u8)) -> Rect2 {
    area(side, cell, size).grow(-2.0)
}

impl ItemGrid {
    fn color(&self, Themed(name, fallback): &Themed) -> Color {
        if self.base().has_theme_color(name) {
            self.base().get_theme_color(name)
        } else {
            *fallback
        }
    }

    /// The picture and the name of a kind of item, read once.
    fn look(&mut self, proto: ItemProtoId, catalog: &Catalog) -> Look {
        if let Some(held) = self.looks.iter().find(|held| held.proto == proto) {
            return held.clone();
        }
        let picture = catalog.item_icon(proto).and_then(|path| {
            // Asked first: the engine reports a load of what is not there as an error.
            let there = ResourceLoader::singleton().exists(path);
            let load = || godot::tools::try_load::<Texture2D>(path).ok();
            let loaded = there.then(load).flatten();
            if loaded.is_none() {
                let told = ["RPG: the project has no picture ", path].concat();
                godot::global::push_warning(&[told.to_variant()]);
            }
            loaded
        });
        let name = catalog.item_name(proto).map(GString::from);
        let look = Look {
            proto,
            picture,
            name,
        };
        self.looks.push(look.clone());
        look
    }

    /// The count of the stack in slot `index`, written anew only when it changes.
    fn count_text(&mut self, index: usize, count: u32) -> GString {
        if self.counts.len() <= index {
            self.counts.resize(index + 1, (0, GString::new()));
        }
        let Some(held) = self.counts.get_mut(index) else {
            return GString::new();
        };
        if held.0 != count {
            *held = (count, GString::from(&count.to_string()));
        }
        held.1.clone()
    }

    pub(super) fn paint(&mut self) {
        let (Some(bag), Some(grid)) = (self.live_bag(), self.grid()) else {
            return;
        };
        // A smaller bag can leave the cursor outside.
        self.cursor = (
            self.cursor.0.min(grid.width.saturating_sub(1)),
            self.cursor.1.min(grid.height.saturating_sub(1)),
        );
        let side = self.cell_size as f32;
        let cell_color = self.color(&self.keys.colors.cell);
        for y in 0..grid.height {
            for x in 0..grid.width {
                let cell = area(side, (x, y), (1, 1)).grow(-1.0);
                self.base_mut().draw_rect(cell, cell_color);
            }
        }
        let held = bag.bind();
        let Some(inventory) = held.inventory.as_ref() else {
            return;
        };
        let carried = hand::held();
        let taken = carried.filter(|held| held.stands_in(bag.instance_id(), inventory));
        let font = self.base().get_theme_default_font();
        let font_size = self.base().get_theme_default_font_size();
        let (fill, border, text, dim) = (
            self.color(&self.keys.colors.item),
            self.color(&self.keys.colors.border),
            self.color(&self.keys.colors.font),
            self.color(&self.keys.colors.held),
        );
        for (id, item) in inventory.iter() {
            let (Some(at), Some(size)) = (item.at, inventory.footprint(id)) else {
                continue;
            };
            let rect = frame(side, (at.x, at.y), size);
            self.base_mut().draw_rect(rect, fill);
            self.base_mut()
                .draw_rect_ex(rect, border)
                .filled(false)
                .done();
            let look = self.look(item.proto, inventory.catalog());
            if let Some(picture) = &look.picture {
                self.paint_picture(picture, rect.grow(-2.0), at.turned);
            } else if let (Some(font), Some(name)) = (&font, &look.name) {
                let at = rect.position + Vector2::new(2.0, font_size as f32);
                self.base()
                    .draw_string_ex(font, at, name)
                    .width(rect.size.x - 4.0)
                    .font_size(font_size)
                    .modulate(text)
                    .done();
            }
            if let Some(font) = font.as_ref().filter(|_| item.count > 1) {
                let at = Vector2::new(rect.position.x, rect.position.y + rect.size.y - 3.0);
                let count = self.count_text(id.index(), item.count);
                self.base()
                    .draw_string_ex(font, at, &count)
                    .alignment(HorizontalAlignment::RIGHT)
                    .width(rect.size.x - 3.0)
                    .font_size(font_size)
                    .modulate(text)
                    .done();
            }
            if taken.is_some_and(|held| held.id == id) {
                self.base_mut().draw_rect(rect, dim);
            }
        }
        let cursor = self.cursor;
        let under = inventory.item_at(cursor.0, cursor.1).and_then(|id| {
            let at = inventory.get(id)?.at?;
            Some(((at.x, at.y), inventory.footprint(id)?))
        });
        drop(held);
        let focused = self.base().has_focus();
        match carried {
            // Where the item in hand would go: under the pointer, or at the cursor.
            Some(carried) => {
                let at = if carried.dragged {
                    self.over.get()
                } else {
                    focused.then_some(cursor)
                };
                if let Some(at) = at {
                    self.paint_target(&carried, at, side);
                }
            }
            None if focused || self.hovered => {
                let (cell, size) = match under {
                    Some(under) => under,
                    None => (cursor, (1, 1)),
                };
                let color = self.color(&self.keys.colors.cursor);
                let rect = area(side, cell, size).grow(-1.0);
                self.base_mut()
                    .draw_rect_ex(rect, color)
                    .filled(false)
                    .width(2.0)
                    .done();
            }
            None => {}
        }
    }

    fn paint_target(&mut self, carried: &hand::Hand, cell: (u8, u8), side: f32) {
        let fits = self.takes(carried, cell);
        let colors = &self.keys.colors;
        let color = self.color(if fits { &colors.fits } else { &colors.blocked });
        let corner = Vector2::new(
            f32::from(cell.0) - f32::from(carried.grab.0),
            f32::from(cell.1) - f32::from(carried.grab.1),
        );
        let (wide, high) = carried.footprint();
        let size = Vector2::new(f32::from(wide), f32::from(high));
        let rect = Rect2::new(corner * side, size * side);
        let own = Rect2::new(Vector2::ZERO, self.base().get_size());
        if let Some(seen) = rect.intersect(own) {
            self.base_mut().draw_rect(seen, color);
        }
    }

    /// A picture in `rect`, turned a quarter with its item.
    fn paint_picture(&mut self, picture: &Gd<Texture2D>, rect: Rect2, turned: bool) {
        if !turned {
            self.base_mut().draw_texture_rect(picture, rect, false);
            return;
        }
        let corner = rect.position + Vector2::new(rect.size.x, 0.0);
        self.base_mut()
            .draw_set_transform_ex(corner)
            .rotation(FRAC_PI_2)
            .done();
        let inside = Rect2::new(Vector2::ZERO, Vector2::new(rect.size.y, rect.size.x));
        self.base_mut().draw_texture_rect(picture, inside, false);
        self.base_mut().draw_set_transform(Vector2::ZERO);
    }

    /// What follows the pointer while `carried` is dragged.
    pub(super) fn make_preview(&mut self, carried: &hand::Hand) -> Gd<Control> {
        let mut root = Control::new_alloc();
        root.set_mouse_filter(MouseFilter::IGNORE);
        self.dress_preview(&mut root, carried);
        root
    }

    pub(super) fn dress_preview(&mut self, root: &mut Gd<Control>, carried: &hand::Hand) {
        for mut old in root.get_children().iter_shared() {
            root.remove_child(&old);
            old.queue_free();
        }
        let side = self.cell_size as f32;
        let (wide, high) = carried.footprint();
        let size = Vector2::new(f32::from(wide), f32::from(high)) * side;
        let grab = Vector2::new(f32::from(carried.grab.0), f32::from(carried.grab.1));
        let mut back = ColorRect::new_alloc();
        back.set_mouse_filter(MouseFilter::IGNORE);
        let mut color = self.color(&self.keys.colors.item);
        color.a = 0.85;
        back.set_color(color);
        back.set_size(size);
        back.set_position((grab + Vector2::new(0.5, 0.5)) * -side);
        let picture = self.live_bag().and_then(|bag| {
            let held = bag.bind();
            let catalog = held.inventory.as_ref()?.catalog();
            self.look(carried.item.proto, catalog).picture
        });
        if let Some(picture) = picture {
            let mut shown = TextureRect::new_alloc();
            shown.set_mouse_filter(MouseFilter::IGNORE);
            shown.set_expand_mode(ExpandMode::IGNORE_SIZE);
            shown.set_stretch_mode(StretchMode::SCALE);
            shown.set_texture(&picture);
            if carried.turned {
                shown.set_size(Vector2::new(size.y, size.x));
                shown.set_rotation(FRAC_PI_2);
                shown.set_position(Vector2::new(size.x, 0.0));
            } else {
                shown.set_size(size);
            }
            back.add_child(&shown);
        }
        root.add_child(&back);
    }
}
