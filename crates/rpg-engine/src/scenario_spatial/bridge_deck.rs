//! Bridge footprints from the Game Logic / Bridges rectangle objects.
use bevy::prelude::{Rect, URect, UVec2, Vec2};

use crate::{tmx_header::TmxMapDocument, world_player::CharacterCollisionRect};

pub(crate) const OBJECT_LAYER: &str = "Bridges";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BridgeDeck {
    bounds: URect,
    axis: usize,
    /// The cell immediately beyond each short edge, in pixels.
    landings: [URect; 2],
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
            let step = grid[axis];
            let (mut first, mut second) = (bounds, bounds);
            first.max[axis] = bounds.min[axis];
            first.min[axis] = bounds.min[axis] - step;
            second.min[axis] = bounds.max[axis];
            second.max[axis] = bounds.max[axis] + step;
            decks.push(Self {
                bounds,
                axis,
                landings: [first, second],
            });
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

    pub(super) const fn bounds(self) -> URect {
        self.bounds
    }

    pub(super) const fn landings(self) -> [URect; 2] {
        self.landings
    }

    /// Is this point on one of the landings?
    pub(super) fn landing_contains(self, point: Vec2) -> bool {
        self.landings.iter().any(|landing| {
            point.cmpge(landing.min.as_vec2()).all() && point.cmplt(landing.max.as_vec2()).all()
        })
    }

    /// Does this rectangle touch either landing?
    pub(super) fn landing_overlaps(self, feet: CharacterCollisionRect) -> bool {
        let feet = Rect::new(feet.x, feet.y, feet.x + feet.width, feet.y + feet.height);
        self.landings
            .iter()
            .any(|landing| !landing.as_rect().intersect(feet).is_empty())
    }

    /// Is this point level with the deck's span, between its two short edges?
    pub(super) fn spans(self, point: Vec2) -> bool {
        let along = self.axis;
        point[along] >= self.bounds.min[along] as f32
            && point[along] < self.bounds.max[along] as f32
    }

    /// Side rails constrain the whole feet rectangle, including during a diagonal step.
    pub(super) fn clears_rails(self, feet: CharacterCollisionRect) -> bool {
        let across = 1 - self.axis;
        let start = [feet.x, feet.y][across];
        let end = start + [feet.width, feet.height][across];
        start >= self.bounds.min[across] as f32 && end <= self.bounds.max[across] as f32
    }
}
