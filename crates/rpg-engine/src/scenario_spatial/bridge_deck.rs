//! Bridge footprints from the Game Logic / Bridges rectangle objects.
use bevy::prelude::{Rect, URect, UVec2, Vec2};

use crate::{
    tmx_header::TmxMapDocument,
    world_player::{
        CHARACTER_COLLISION_OFFSET_Y, CHARACTER_SPRITE_SIZE, CHARACTER_WALK_HALF_WIDTH,
        CharacterCollisionRect,
    },
};

pub(crate) const OBJECT_LAYER: &str = "Bridges";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BridgeDeck {
    bounds: URect,
    axis: usize,
}

impl BridgeDeck {
    pub(crate) fn from_document(document: &TmxMapDocument) -> Result<Vec<Self>, u32> {
        let map = document.header();
        let grid = UVec2::new(map.tile_width(), map.tile_height());
        let size = grid.as_dvec2() * UVec2::new(map.width(), map.height()).as_dvec2();
        let mut decks: Vec<Self> = Vec::new();
        for object in document
            .object_groups()
            .iter()
            .filter(|group| group.name() == OBJECT_LAYER)
            .flat_map(|group| group.objects())
        {
            let origin = [object.x(), object.y()];
            let extent = [object.width(), object.height()];
            let end = [origin[0] + extent[0], origin[1] + extent[1]];
            let axis = usize::from(extent[1] > extent[0]);
            let valid = (0..2).all(|i| {
                let tile = f64::from(grid[i]);
                origin[i] >= 0.0
                    && end[i] <= size[i]
                    && end[i] <= f64::from(u32::MAX)
                    && extent[i] > 0.0
                    && origin[i] % tile == 0.0
                    && extent[i] % tile == 0.0
            });
            if !valid
                || !object.properties().is_empty()
                || extent[0] == extent[1]
                || origin[axis] < f64::from(grid[axis])
                || end[axis] + f64::from(grid[axis]) > size[axis]
            {
                return Err(object.id());
            }
            let bounds = URect::from_corners(
                UVec2::new(origin[0] as u32, origin[1] as u32),
                UVec2::new(end[0] as u32, end[1] as u32),
            );
            if decks.iter().any(|deck| {
                bounds.min.cmplt(deck.bounds.max).all() && deck.bounds.min.cmplt(bounds.max).all()
            }) {
                return Err(object.id());
            }
            decks.push(Self { bounds, axis });
        }
        Ok(decks)
    }

    pub(crate) fn contains(self, point: Vec2) -> bool {
        point.cmpge(self.bounds.min.as_vec2()).all() && point.cmplt(self.bounds.max.as_vec2()).all()
    }

    /// The deck uses the same south-edge sort depth across its entire span.
    pub(crate) fn sort_y(self) -> f32 {
        self.bounds.max.y as f32
    }

    pub(super) fn overlaps(self, sprite_bounds: Rect) -> bool {
        !self.bounds.as_rect().intersect(sprite_bounds).is_empty()
    }

    /// The footprint and the landing immediately beyond each short edge.
    pub(super) fn floor_cells(self, grid: UVec2) -> URect {
        let mut min = self.bounds.min / grid;
        let mut max = self.bounds.max / grid;
        min[self.axis] -= 1;
        max[self.axis] += 1;
        URect::from_corners(min, max)
    }

    /// Is this point outside the deck through a short edge?
    pub(super) fn beyond_end(self, point: Vec2) -> bool {
        let along = self.axis;
        let across = 1 - along;
        let min = self.bounds.min.as_vec2();
        let max = self.bounds.max.as_vec2();
        point[across] >= min[across]
            && point[across] < max[across]
            && (point[along] < min[along] || point[along] >= max[along])
    }

    pub(super) fn north_abutment_overlaps(self, feet: Vec2, sprite_top: f32) -> bool {
        self.axis == 1 && self.contains(feet) && sprite_top < self.bounds.min.y as f32
    }

    pub(super) fn is_south_landing(self, point: Vec2) -> bool {
        self.axis == 1 && point.y >= self.sort_y() && self.beyond_end(point)
    }

    /// The underpass walls block the head at the side abutments and the toes at the south one.
    pub(super) fn blocks_underpass_wall(
        self,
        before: CharacterCollisionRect,
        after: CharacterCollisionRect,
    ) -> bool {
        let feet = after.center();
        let entering = !self.contains(before.center());
        if self.axis == 0 {
            let crosses_left = (entering || after.x < before.x)
                && feet.x - CHARACTER_WALK_HALF_WIDTH < self.bounds.min.x as f32;
            let crosses_right = (entering || after.x > before.x)
                && feet.x + CHARACTER_WALK_HALF_WIDTH > self.bounds.max.x as f32;
            crosses_left || crosses_right
        } else {
            (entering || after.y > before.y)
                && after.y + (CHARACTER_SPRITE_SIZE - CHARACTER_COLLISION_OFFSET_Y) > self.sort_y()
        }
    }

    /// Side rails constrain the whole feet rectangle, including during a diagonal step.
    pub(super) fn clears_rails(self, feet: CharacterCollisionRect) -> bool {
        let across = 1 - self.axis;
        let start = [feet.x, feet.y][across];
        let end = start + [feet.width, feet.height][across];
        start >= self.bounds.min[across] as f32 && end <= self.bounds.max[across] as f32
    }
}
