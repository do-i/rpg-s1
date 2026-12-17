//! Stair lanes from the Game Logic / Stairs rectangle objects.
//!
//! A stair always runs north to south. It is entered and left only through its two landings,
//! the full-width rows just past its north and south edges; its east and west sides are walls,
//! so nobody hops on or off part-way down. Collision under a stair stays open.
use bevy::prelude::{URect, UVec2, Vec2};

use crate::{tmx_header::TmxMapDocument, world_player::CharacterCollisionRect};

pub(crate) const OBJECT_LAYER: &str = "Stairs";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct StairRun {
    id: u32,
    bounds: URect,
    /// The row immediately north and south of the run, in pixels.
    landings: [URect; 2],
}

impl StairRun {
    pub(crate) fn from_document(document: &TmxMapDocument) -> Result<Vec<Self>, u32> {
        let map = document.header();
        let grid = UVec2::new(map.tile_width(), map.tile_height());
        let size = grid.as_dvec2() * UVec2::new(map.width(), map.height()).as_dvec2();
        let mut runs: Vec<Self> = Vec::new();
        for object in document
            .object_groups()
            .iter()
            .filter(|group| group.name() == OBJECT_LAYER)
            .flat_map(|group| group.objects())
        {
            let origin = [object.x(), object.y()];
            let extent = [object.width(), object.height()];
            let end = [origin[0] + extent[0], origin[1] + extent[1]];
            let valid = (0..2).all(|i| {
                let tile = f64::from(grid[i]);
                origin[i] >= 0.0
                    && end[i] <= size[i]
                    && end[i] <= f64::from(u32::MAX)
                    && extent[i] > 0.0
                    && origin[i] % tile == 0.0
                    && extent[i] % tile == 0.0
            });
            let row = f64::from(grid.y);
            if !valid
                || !object.properties().is_empty()
                || origin[1] < row
                || end[1] + row > size[1]
            {
                return Err(object.id());
            }
            let bounds = URect::from_corners(
                UVec2::new(origin[0] as u32, origin[1] as u32),
                UVec2::new(end[0] as u32, end[1] as u32),
            );
            let (mut north, mut south) = (bounds, bounds);
            north.max.y = bounds.min.y;
            north.min.y = bounds.min.y - grid.y;
            south.min.y = bounds.max.y;
            south.max.y = bounds.max.y + grid.y;
            let run = Self {
                id: object.id(),
                bounds,
                landings: [north, south],
            };
            // Two runs may share a landing row, but neither may cover the other's steps or landings.
            if runs
                .iter()
                .any(|other| other.touches(run.bounds) || run.touches(other.bounds))
            {
                return Err(object.id());
            }
            runs.push(run);
        }
        Ok(runs)
    }

    pub(crate) const fn id(self) -> u32 {
        self.id
    }

    pub(crate) const fn bounds(self) -> URect {
        self.bounds
    }

    pub(crate) const fn landings(self) -> [URect; 2] {
        self.landings
    }

    pub(crate) fn contains(self, point: Vec2) -> bool {
        point.cmpge(self.bounds.min.as_vec2()).all() && point.cmplt(self.bounds.max.as_vec2()).all()
    }

    /// Does this pixel rectangle share any area with the run or one of its landings?
    pub(crate) fn touches(self, other: URect) -> bool {
        let reach = URect::from_corners(self.landings[0].min, self.landings[1].max);
        overlaps(reach, other)
    }

    /// Is this point on one of the landings?
    pub(crate) fn landing_contains(self, point: Vec2) -> bool {
        self.landings.iter().any(|landing| {
            point.cmpge(landing.min.as_vec2()).all() && point.cmplt(landing.max.as_vec2()).all()
        })
    }

    /// Beside the steps, level with them, the feet rectangle may not reach over a side.
    pub(crate) fn blocks_from_beside(self, center: Vec2, feet: CharacterCollisionRect) -> bool {
        let level = center.y >= self.bounds.min.y as f32 && center.y < self.bounds.max.y as f32;
        level && feet.x < self.bounds.max.x as f32 && feet.x + feet.width > self.bounds.min.x as f32
    }

    /// The east and west sides constrain the whole feet rectangle, including diagonal steps.
    pub(crate) fn clears_sides(self, feet: CharacterCollisionRect) -> bool {
        feet.x >= self.bounds.min.x as f32 && feet.x + feet.width <= self.bounds.max.x as f32
    }
}

/// Do two pixel rectangles share any area?
pub(crate) fn overlaps(a: URect, b: URect) -> bool {
    a.min.cmplt(b.max).all() && b.min.cmplt(a.max).all()
}
