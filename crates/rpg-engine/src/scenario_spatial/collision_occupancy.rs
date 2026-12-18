//! Renderer-free collision occupancy derived from one strict TMX collision layer.

use std::fmt;

use bevy::prelude::{Rect, URect, UVec2, Vec2};

use crate::{
    tmx_header::{TmxLayerRole, TmxMapDocument},
    world_player::CharacterCollisionRect,
};

use super::{
    bridge_deck::BridgeDeck,
    stair_run::{StairRun, overlaps},
};

/// Row-major blocked/open occupancy for one finite tile map.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CollisionOccupancy {
    width: u32,
    height: u32,
    tile_width: u32,
    tile_height: u32,
    blocked: Vec<bool>,
    bridges: Vec<BridgeDeck>,
    stairs: Vec<StairRun>,
}

impl CollisionOccupancy {
    /// Builds occupancy from the document's one collision-role layer
    /// (`Game Logic/Collision`).
    pub(crate) fn from_tmx_document(
        document: &TmxMapDocument,
    ) -> Result<Self, CollisionOccupancyError> {
        let mut collision_layers = document
            .tile_layers_with_role(TmxLayerRole::Collision)
            .map(|(_, layer)| layer);
        let layer = collision_layers
            .next()
            .ok_or(CollisionOccupancyError::MissingCollisionLayer)?;
        if collision_layers.next().is_some() {
            return Err(CollisionOccupancyError::MultipleCollisionLayers);
        }

        let width = document.header().width();
        let height = document.header().height();
        let expected_cells = usize::try_from(width)
            .ok()
            .and_then(|width| {
                usize::try_from(height)
                    .ok()
                    .and_then(|height| width.checked_mul(height))
            })
            .ok_or(CollisionOccupancyError::DimensionsTooLarge { width, height })?;
        if layer.width() != width
            || layer.height() != height
            || layer.gids().len() != expected_cells
        {
            return Err(CollisionOccupancyError::CollisionLayerShapeMismatch {
                map_width: width,
                map_height: height,
                layer_width: layer.width(),
                layer_height: layer.height(),
                cells: layer.gids().len(),
            });
        }

        let bridges =
            BridgeDeck::from_document(document).map_err(CollisionOccupancyError::InvalidBridge)?;
        let stairs =
            StairRun::from_document(document).map_err(CollisionOccupancyError::InvalidStairs)?;
        // A stair is ground-level movement: it never shares cells with a deck or its landings.
        for run in &stairs {
            if bridges.iter().any(|deck| {
                run.touches(deck.bounds())
                    || deck
                        .landings()
                        .iter()
                        .any(|landing| overlaps(run.bounds(), *landing))
            }) {
                return Err(CollisionOccupancyError::InvalidStairs(run.id()));
            }
        }
        let occupancy = Self {
            width,
            height,
            tile_width: document.header().tile_width(),
            tile_height: document.header().tile_height(),
            blocked: layer.gids().iter().map(|gid| !gid.is_empty()).collect(),
            bridges,
            stairs,
        };
        // Collision under a deck describes the floor beneath it. Only the landings, where the
        // deck is entered, must be open.
        let grid = UVec2::new(occupancy.tile_width, occupancy.tile_height);
        for landing in occupancy.bridges.iter().flat_map(|deck| deck.landings()) {
            let cells = URect::from_corners(landing.min / grid, landing.max / grid);
            for y in cells.min.y..cells.max.y {
                for x in cells.min.x..cells.max.x {
                    if occupancy.is_open(x as i32, y as i32) != Some(true) {
                        return Err(CollisionOccupancyError::BlockedBridgeLanding { x, y });
                    }
                }
            }
        }
        for landing in occupancy.stairs.iter().flat_map(|run| run.landings()) {
            let cells = URect::from_corners(landing.min / grid, landing.max / grid);
            for y in cells.min.y..cells.max.y {
                for x in cells.min.x..cells.max.x {
                    if occupancy.is_open(x as i32, y as i32) != Some(true) {
                        return Err(CollisionOccupancyError::BlockedStairLanding { x, y });
                    }
                }
            }
        }
        Ok(occupancy)
    }

    pub(crate) const fn width(&self) -> u32 {
        self.width
    }

    pub(crate) const fn height(&self) -> u32 {
        self.height
    }

    /// Tile dimensions this map authored in its own TMX header.
    ///
    /// Movement and collision math reads these instead of assuming a fixed size, so a scenario
    /// package that authors a different tile grid stays correct.
    pub(crate) const fn tile_width(&self) -> u32 {
        self.tile_width
    }

    pub(crate) const fn tile_height(&self) -> u32 {
        self.tile_height
    }

    /// Returns `None` outside the finite map and otherwise whether the cell is blocked.
    pub(crate) fn is_blocked(&self, column: i32, row: i32) -> Option<bool> {
        let column = u32::try_from(column).ok()?;
        let row = u32::try_from(row).ok()?;
        if column >= self.width || row >= self.height {
            return None;
        }
        let index = usize::try_from(row.checked_mul(self.width)?.checked_add(column)?).ok()?;
        self.blocked.get(index).copied()
    }

    /// Returns `None` outside the finite map and otherwise whether the cell is open.
    pub(crate) fn is_open(&self, column: i32, row: i32) -> Option<bool> {
        self.is_blocked(column, row).map(|blocked| !blocked)
    }

    fn stair_at(&self, point: Vec2) -> Option<StairRun> {
        self.stairs.iter().copied().find(|run| run.contains(point))
    }

    pub(crate) fn bridge_at(&self, point: Vec2) -> Option<BridgeDeck> {
        self.bridges
            .iter()
            .copied()
            .find(|deck| deck.contains(point))
    }

    /// The deck whose landing holds this point: an actor there stands level with the deck.
    pub(crate) fn bridge_landing_at(&self, point: Vec2) -> Option<BridgeDeck> {
        self.bridges
            .iter()
            .copied()
            .find(|deck| deck.landing_contains(point))
    }

    /// The deck that hides an actor beneath it: one whose art overlaps the sprite while the feet
    /// are level with its span. Anyone beyond a short edge stands on a landing and sorts normally.
    pub(crate) fn bridge_over(&self, sprite_bounds: Rect, feet: Vec2) -> Option<BridgeDeck> {
        self.bridges
            .iter()
            .copied()
            .filter(|deck| deck.overlaps(sprite_bounds) && deck.spans(feet))
            .min_by(|a, b| a.sort_y().total_cmp(&b.sort_y()))
    }

    /// Checks one bounded movement step of a feet rectangle, including Collision, and returns
    /// the surface it ends on: `Some(true)` the deck, `Some(false)` the floor, `None` blocked.
    ///
    /// The deck is entered only from a landing, and there its side rails are the only walls.
    /// Anyone else on a deck is beneath it: Collision applies and the landings are walls.
    ///
    /// A stair is entered only from one of its landings, and its sides hold anyone on it until
    /// they leave through either end. Collision applies on stairs as everywhere else.
    pub(super) fn walk_step(
        &self,
        before: CharacterCollisionRect,
        after: CharacterCollisionRect,
        on_bridge: bool,
    ) -> Option<bool> {
        let (from, to) = (before.center(), after.center());
        if on_bridge && let Some(deck) = self.bridge_at(from) {
            return deck.clears_rails(after).then(|| deck.contains(to));
        }
        if let Some(deck) = self.bridge_at(to)
            && deck.landing_contains(from)
        {
            return deck.clears_rails(after).then_some(true);
        }
        if let Some(run) = self.stair_at(from) {
            if !run.clears_sides(after) {
                return None;
            }
        } else if let Some(run) = self.stair_at(to) {
            if !(run.landing_contains(from) && run.clears_sides(after)) {
                return None;
            }
        } else if self
            .stairs
            .iter()
            .any(|run| run.blocks_from_beside(to, after))
        {
            // The sides are walls from outside too, so feet beside a stair never spill onto it.
            return None;
        }
        let beneath = self
            .bridges
            .iter()
            .any(|deck| (deck.contains(from) || deck.contains(to)) && deck.landing_overlaps(after));
        // Feet still on a landing may reach over the deck's own cells while stepping onto it.
        let landing = self
            .bridges
            .iter()
            .copied()
            .find(|deck| deck.landing_contains(to));
        let blocked = rect_corners(after).into_iter().any(|corner| {
            !landing.is_some_and(|deck| deck.contains(corner)) && self.is_point_blocked(corner)
        });
        (!beneath && !blocked).then_some(false)
    }

    fn is_point_blocked(&self, point: Vec2) -> bool {
        self.is_blocked(
            (point.x / self.tile_width as f32).floor() as i32,
            (point.y / self.tile_height as f32).floor() as i32,
        ) != Some(false)
    }

    /// Checks the four corners of a source-pixel collision rectangle.
    pub(crate) fn is_rect_blocked(&self, x: f32, y: f32, width: f32, height: f32) -> bool {
        rect_corners(CharacterCollisionRect {
            x,
            y,
            width,
            height,
        })
        .into_iter()
        .any(|corner| self.is_point_blocked(corner))
    }
}

/// The four corner pixels of a source-pixel rectangle.
fn rect_corners(rect: CharacterCollisionRect) -> [Vec2; 4] {
    let right = rect.x + rect.width - 1.0;
    let bottom = rect.y + rect.height - 1.0;
    [
        Vec2::new(rect.x, rect.y),
        Vec2::new(right, rect.y),
        Vec2::new(rect.x, bottom),
        Vec2::new(right, bottom),
    ]
}

/// A strict reserved-layer contract failure while building collision occupancy.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum CollisionOccupancyError {
    MissingCollisionLayer,
    MultipleCollisionLayers,
    InvalidBridge(u32),
    BlockedBridgeLanding {
        x: u32,
        y: u32,
    },
    InvalidStairs(u32),
    BlockedStairLanding {
        x: u32,
        y: u32,
    },
    DimensionsTooLarge {
        width: u32,
        height: u32,
    },
    CollisionLayerShapeMismatch {
        map_width: u32,
        map_height: u32,
        layer_width: u32,
        layer_height: u32,
        cells: usize,
    },
}

impl fmt::Display for CollisionOccupancyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCollisionLayer => {
                formatter.write_str("TMX document must contain one `collision` tile layer")
            }
            Self::MultipleCollisionLayers => {
                formatter.write_str("TMX document contains more than one `collision` tile layer")
            }
            Self::InvalidBridge(id) => write!(
                formatter,
                "Bridges object {id} must be a tile-aligned, non-square rectangle with room for both landings and no overlapping decks"
            ),
            Self::BlockedBridgeLanding { x, y } => write!(
                formatter,
                "bridge landings must be open in Collision, found a blocked tile at [{x}, {y}]"
            ),
            Self::InvalidStairs(id) => write!(
                formatter,
                "Stairs object {id} must be a tile-aligned rectangle with room for both landings, clear of other stairs and of every bridge deck and landing"
            ),
            Self::BlockedStairLanding { x, y } => write!(
                formatter,
                "stair landings must be open in Collision, found a blocked tile at [{x}, {y}]"
            ),
            Self::DimensionsTooLarge { width, height } => {
                write!(formatter, "map dimensions {width}x{height} are too large")
            }
            Self::CollisionLayerShapeMismatch {
                map_width,
                map_height,
                layer_width,
                layer_height,
                cells,
            } => write!(
                formatter,
                "collision layer {layer_width}x{layer_height} with {cells} cells does not match map {map_width}x{map_height}"
            ),
        }
    }
}

impl std::error::Error for CollisionOccupancyError {}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::*;

    use crate::test_support::scenario_package_dir;
    use crate::{scenario_path::ScenarioRelativePath, tmx_header::parse_tmx_map_document};

    fn invented_document(layers: &str) -> String {
        format!(
            r#"<map orientation="orthogonal" width="2" height="2" tilewidth="32" tileheight="32">{layers}</map>"#
        )
    }

    fn invented_path() -> ScenarioRelativePath {
        ScenarioRelativePath::try_from("media/maps/invented.tmx").unwrap()
    }

    #[test]
    fn builds_row_major_occupancy_from_nonzero_decoded_collision_gids() {
        let xml = invented_document(
            r#"
                <group id="900" name="Game Logic">
                <layer id="2" name="Collision" width="2" height="2" visible="0">
                    <data encoding="csv">1,0,
                    0,2147483649</data>
                </layer>
                </group>
                <group id="903" name="Ground">
                <layer id="1" name="Base" width="2" height="2">
                    <data encoding="csv">1,1,
                    1,1</data>
                </layer>
                </group>
            "#,
        );
        let document = parse_tmx_map_document(&xml, &invented_path()).unwrap();
        let occupancy = CollisionOccupancy::from_tmx_document(&document).unwrap();

        assert_eq!((occupancy.width(), occupancy.height()), (2, 2));
        assert_eq!(occupancy.is_blocked(0, 0), Some(true));
        assert_eq!(occupancy.is_blocked(1, 0), Some(false));
        assert_eq!(occupancy.is_blocked(0, 1), Some(false));
        assert_eq!(occupancy.is_blocked(1, 1), Some(true));
        assert_eq!(occupancy.is_open(0, 0), Some(false));
        assert_eq!(occupancy.is_open(1, 0), Some(true));
        assert!(!occupancy.is_rect_blocked(36.0, 4.0, 20.0, 18.0));
        assert!(occupancy.is_rect_blocked(20.0, 20.0, 20.0, 18.0));
    }

    #[test]
    fn all_four_outside_boundaries_are_safe() {
        let xml = invented_document(
            r#"<group id="900" name="Game Logic"><layer id="1" name="Collision" width="2" height="2"><data encoding="csv">0,0,
            0,0</data></layer></group>"#,
        );
        let document = parse_tmx_map_document(&xml, &invented_path()).unwrap();
        let occupancy = CollisionOccupancy::from_tmx_document(&document).unwrap();

        for coordinate in [(-1, 0), (2, 0), (0, -1), (0, 2)] {
            assert_eq!(occupancy.is_blocked(coordinate.0, coordinate.1), None);
            assert_eq!(occupancy.is_open(coordinate.0, coordinate.1), None);
        }
    }

    #[test]
    fn requires_exactly_one_collision_layer() {
        let missing = parse_tmx_map_document(
            &invented_document(
                r#"<group id="903" name="Ground"><layer id="1" name="Base" width="2" height="2"><data encoding="csv">0,0,
                0,0</data></layer></group>"#,
            ),
            &invented_path(),
        )
        .unwrap();
        assert_eq!(
            CollisionOccupancy::from_tmx_document(&missing),
            Err(CollisionOccupancyError::MissingCollisionLayer)
        );

        // The layout allows one Collision layer, so the parser rejects a second one before
        // occupancy could see it.
        let duplicate = parse_tmx_map_document(
            &invented_document(
                r#"<group id="900" name="Game Logic">
                    <layer id="1" name="Collision" width="2" height="2"><data encoding="csv">0,0,
                    0,0</data></layer>
                    <layer id="2" name="Collision" width="2" height="2"><data encoding="csv">0,0,
                    0,0</data></layer>
                </group>"#,
            ),
            &invented_path(),
        )
        .unwrap_err();
        assert!(
            duplicate.to_string().contains("expected layout order"),
            "{duplicate}"
        );
    }

    fn bridge_map(collision: &str, bridges: &str) -> CollisionOccupancy {
        let xml = format!(
            r#"<map orientation="orthogonal" width="9" height="9" tilewidth="32" tileheight="32">
                <group id="900" name="Game Logic">
                    <layer id="1" name="Collision" width="9" height="9">
                        <data encoding="csv">{collision}</data>
                    </layer>
                    <objectgroup id="2" name="Bridges">{bridges}</objectgroup>
                </group>
            </map>"#,
        );
        let document = parse_tmx_map_document(&xml, &invented_path()).unwrap();
        CollisionOccupancy::from_tmx_document(&document).unwrap()
    }

    fn feet_at(center: Vec2) -> CharacterCollisionRect {
        CharacterCollisionRect {
            x: center.x - 10.0,
            y: center.y - 9.0,
            width: 20.0,
            height: 18.0,
        }
    }

    #[test]
    fn bridge_crossings_keep_the_floor_and_deck_separate_in_both_orientations() {
        let occupancy = bridge_map(
            &["0,0,0,0,0,0,0,0,0"; 9].join(",\n"),
            r#"<object id="1" x="32" y="64" width="96" height="32"/>
               <object id="2" x="192" y="128" width="32" height="128"/>"#,
        );
        for (origin, length, axis, side) in [
            (Vec2::new(32.0, 64.0), 96.0, Vec2::X, Vec2::Y),
            (Vec2::new(192.0, 128.0), 128.0, Vec2::Y, Vec2::X),
        ] {
            let feet = |along: f32, across: f32| feet_at(origin + axis * along + side * across);
            for (outside, inside) in [(-2.0, 2.0), (length + 2.0, length - 2.0)] {
                let landing = feet(outside, 16.0);
                let end = feet(inside, 16.0);
                assert_eq!(occupancy.walk_step(landing, end, false), Some(true));
                assert_eq!(occupancy.walk_step(end, landing, true), Some(false));
                assert_eq!(occupancy.walk_step(end, landing, false), None);
            }

            let middle = length / 2.0;
            assert_eq!(
                occupancy.walk_step(feet(middle, 12.0), feet(middle + 4.0, 8.0), true),
                None,
            );
            for (outside, inside) in [(-2.0, 2.0), (34.0, 30.0)] {
                let floor = feet(middle, outside);
                let under = feet(middle, inside);
                assert_eq!(occupancy.walk_step(floor, under, false), Some(false));
                assert_eq!(occupancy.walk_step(under, floor, false), Some(false));
            }
            // A diagonal step from beside a landing reaches the underpass through the abutment.
            assert_eq!(
                occupancy.walk_step(feet(-2.0, -2.0), feet(2.0, 2.0), false),
                None
            );
            // Beneath the deck the landings are walls for the whole feet rectangle.
            for (clear, touching) in [(12.0, 8.0), (length - 12.0, length - 8.0)] {
                assert_eq!(
                    occupancy.walk_step(feet(middle, 16.0), feet(clear, 16.0), false),
                    Some(false)
                );
                assert_eq!(
                    occupancy.walk_step(feet(clear, 16.0), feet(touching, 16.0), false),
                    None
                );
            }
        }
    }

    #[test]
    fn collision_under_a_deck_blocks_the_floor_but_not_the_deck() {
        // The north end of a vertical deck crosses a cliff face, blocked at [6, 4].
        let mut rows = ["0,0,0,0,0,0,0,0,0"; 9];
        rows[4] = "0,0,0,0,0,0,1,0,0";
        let occupancy = bridge_map(
            &rows.join(",\n"),
            r#"<object id="1" x="192" y="128" width="32" height="128"/>"#,
        );
        let at = |y: f32| feet_at(Vec2::new(208.0, y));

        assert_eq!(
            occupancy.walk_step(at(110.0), at(120.0), false),
            Some(false)
        );
        assert_eq!(occupancy.walk_step(at(120.0), at(130.0), false), Some(true));
        assert_eq!(occupancy.walk_step(at(130.0), at(140.0), true), Some(true));
        assert_eq!(occupancy.walk_step(at(176.0), at(150.0), false), None);
        assert_eq!(
            occupancy.walk_step(feet_at(Vec2::new(190.0, 120.0)), at(132.0), false),
            None
        );
    }

    #[test]
    fn bridge_landings_must_be_open() {
        let mut rows = ["0,0,0,0,0,0,0,0,0"; 9];
        rows[3] = "0,0,0,0,0,0,1,0,0";
        let xml = format!(
            r#"<map orientation="orthogonal" width="9" height="9" tilewidth="32" tileheight="32">
                <group id="900" name="Game Logic">
                    <layer id="1" name="Collision" width="9" height="9">
                        <data encoding="csv">{}</data>
                    </layer>
                    <objectgroup id="2" name="Bridges">
                        <object id="1" x="192" y="128" width="32" height="128"/>
                    </objectgroup>
                </group>
            </map>"#,
            rows.join(",\n")
        );
        let document = parse_tmx_map_document(&xml, &invented_path()).unwrap();
        assert_eq!(
            CollisionOccupancy::from_tmx_document(&document),
            Err(CollisionOccupancyError::BlockedBridgeLanding { x: 6, y: 3 })
        );
    }

    fn stair_document(collision: &str, stairs: &str, bridges: &str) -> String {
        format!(
            r#"<map orientation="orthogonal" width="9" height="9" tilewidth="32" tileheight="32">
                <group id="900" name="Game Logic">
                    <layer id="1" name="Collision" width="9" height="9">
                        <data encoding="csv">{collision}</data>
                    </layer>
                    <objectgroup id="2" name="Bridges">{bridges}</objectgroup>
                    <objectgroup id="3" name="Stairs">{stairs}</objectgroup>
                </group>
            </map>"#,
        )
    }

    fn stair_map(stairs: &str) -> Result<CollisionOccupancy, CollisionOccupancyError> {
        let xml = stair_document(&["0,0,0,0,0,0,0,0,0"; 9].join(",\n"), stairs, "");
        CollisionOccupancy::from_tmx_document(
            &parse_tmx_map_document(&xml, &invented_path()).unwrap(),
        )
    }

    #[test]
    fn a_stair_is_entered_and_left_only_through_its_ends() {
        // Two columns wide (x 96..160), four rows long (y 96..224); landings are rows 2 and 7.
        let occupancy =
            stair_map(r#"<object id="1" x="96" y="96" width="64" height="128"/>"#).unwrap();
        let at = |x: f32, y: f32| feet_at(Vec2::new(x, y));

        // On from either landing, off through either landing.
        assert_eq!(
            occupancy.walk_step(at(128.0, 90.0), at(128.0, 100.0), false),
            Some(false)
        );
        assert_eq!(
            occupancy.walk_step(at(128.0, 100.0), at(128.0, 90.0), false),
            Some(false)
        );
        assert_eq!(
            occupancy.walk_step(at(128.0, 230.0), at(128.0, 220.0), false),
            Some(false)
        );
        assert_eq!(
            occupancy.walk_step(at(128.0, 220.0), at(128.0, 230.0), false),
            Some(false)
        );
        // Up and down the run, and across its width, stay allowed.
        assert_eq!(
            occupancy.walk_step(at(120.0, 150.0), at(136.0, 160.0), false),
            Some(false)
        );
        // Never on or off through a side, part-way down.
        for (outside, inside) in [(84.0, 108.0), (172.0, 148.0)] {
            assert_eq!(
                occupancy.walk_step(at(outside, 150.0), at(inside, 150.0), false),
                None
            );
            assert_eq!(
                occupancy.walk_step(at(inside, 150.0), at(outside, 150.0), false),
                None
            );
        }
        // The feet must fit between the sides, even while the centre is still on the run.
        assert_eq!(
            occupancy.walk_step(at(110.0, 150.0), at(104.0, 150.0), false),
            None
        );
        // A diagonal from beside a landing does not count as using it.
        assert_eq!(
            occupancy.walk_step(at(84.0, 90.0), at(100.0, 100.0), false),
            None
        );
        // From the landing but straddling a side: blocked until lined up.
        assert_eq!(
            occupancy.walk_step(at(98.0, 90.0), at(98.0, 100.0), false),
            None
        );
        // Beside the steps the sides are walls for the whole feet rectangle...
        assert_eq!(
            occupancy.walk_step(at(84.0, 150.0), at(88.0, 150.0), false),
            None
        );
        assert_eq!(
            occupancy.walk_step(at(84.0, 150.0), at(86.0, 150.0), false),
            Some(false)
        );
        assert_eq!(
            occupancy.walk_step(at(172.0, 150.0), at(168.0, 150.0), false),
            None
        );
        // ...but walking along the row above the head may brush the top step.
        assert_eq!(
            occupancy.walk_step(at(84.0, 92.0), at(120.0, 92.0), false),
            Some(false)
        );
        // Bridge state does not change any of this.
        assert_eq!(
            occupancy.walk_step(at(84.0, 150.0), at(108.0, 150.0), true),
            None
        );
    }

    #[test]
    fn stairs_may_be_square_or_wider_than_long_and_always_run_north_south() {
        for (west, rect) in [
            (
                96.0,
                r#"<object id="1" x="96" y="96" width="64" height="64"/>"#,
            ),
            (
                64.0,
                r#"<object id="1" x="64" y="96" width="160" height="64"/>"#,
            ),
        ] {
            let occupancy = stair_map(rect).unwrap();
            let at = |x: f32, y: f32| feet_at(Vec2::new(x, y));
            assert_eq!(
                occupancy.walk_step(at(128.0, 90.0), at(128.0, 100.0), false),
                Some(false)
            );
            assert_eq!(
                occupancy.walk_step(at(128.0, 150.0), at(128.0, 170.0), false),
                Some(false)
            );
            assert_eq!(
                occupancy.walk_step(at(west - 12.0, 128.0), at(west + 12.0, 128.0), false),
                None
            );
        }
    }

    #[test]
    fn stair_landings_must_be_open_and_runs_must_not_collide() {
        let mut rows = ["0,0,0,0,0,0,0,0,0"; 9];
        rows[7] = "0,0,0,0,1,0,0,0,0";
        let xml = stair_document(
            &rows.join(",\n"),
            r#"<object id="1" x="96" y="96" width="64" height="128"/>"#,
            "",
        );
        assert_eq!(
            CollisionOccupancy::from_tmx_document(
                &parse_tmx_map_document(&xml, &invented_path()).unwrap()
            ),
            Err(CollisionOccupancyError::BlockedStairLanding { x: 4, y: 7 })
        );
        // Two runs may share a landing row, here row 4 between them.
        assert!(
            stair_map(
                r#"<object id="1" x="96" y="64" width="32" height="64"/>
                   <object id="2" x="96" y="160" width="32" height="64"/>"#
            )
            .is_ok()
        );
        // A run that covers another's landing, or one without room for its own, is rejected.
        assert_eq!(
            stair_map(
                r#"<object id="1" x="96" y="64" width="32" height="64"/>
                   <object id="2" x="96" y="128" width="32" height="64"/>"#
            ),
            Err(CollisionOccupancyError::InvalidStairs(2))
        );
        assert_eq!(
            stair_map(r#"<object id="1" x="96" y="0" width="32" height="64"/>"#),
            Err(CollisionOccupancyError::InvalidStairs(1))
        );
        // A stair may start from a bridge landing, but its steps stay clear of decks and landings.
        let xml = stair_document(
            &["0,0,0,0,0,0,0,0,0"; 9].join(",\n"),
            r#"<object id="5" x="96" y="160" width="32" height="64"/>"#,
            r#"<object id="1" x="64" y="64" width="96" height="32"/>"#,
        );
        assert!(
            CollisionOccupancy::from_tmx_document(
                &parse_tmx_map_document(&xml, &invented_path()).unwrap()
            )
            .is_ok()
        );
        let xml = stair_document(
            &["0,0,0,0,0,0,0,0,0"; 9].join(",\n"),
            r#"<object id="5" x="160" y="64" width="32" height="64"/>"#,
            r#"<object id="1" x="64" y="64" width="96" height="32"/>"#,
        );
        assert_eq!(
            CollisionOccupancy::from_tmx_document(
                &parse_tmx_map_document(&xml, &invented_path()).unwrap()
            ),
            Err(CollisionOccupancyError::InvalidStairs(5))
        );
    }

    #[test]
    fn island_bridge_pattern_crosses_decks_and_keeps_stairs_to_their_ends() {
        let maps = scenario_package_dir().join("media/maps");
        let path = Path::new(&maps).join("map_patterns/19-island-bridges.tmx");
        let logical =
            ScenarioRelativePath::try_from("media/maps/map_patterns/19-island-bridges.tmx")
                .unwrap();
        let xml = fs::read_to_string(path).expect("bridge pattern should be readable");
        let document = parse_tmx_map_document(&xml, &logical).unwrap();
        let occupancy = CollisionOccupancy::from_tmx_document(&document).unwrap();
        let step = |from: [f32; 2], to: [f32; 2], on_bridge: bool| {
            occupancy.walk_step(
                feet_at(Vec2::from(from)),
                feet_at(Vec2::from(to)),
                on_bridge,
            )
        };

        // East-west deck (row 43): from the Needle's level-1 ledge across the chasm, which
        // leaves no floor to walk under it.
        assert_eq!(step([432.0, 1392.0], [456.0, 1392.0], false), Some(true));
        assert_eq!(step([592.0, 1392.0], [616.0, 1392.0], true), Some(false));
        assert_eq!(step([480.0, 1424.0], [480.0, 1400.0], false), None);
        // North-south deck (column 34): onto it from the Ziggurat's level-3 lip and over the
        // faces below; under it along the level-2 ledge, but not into a face from below.
        assert_eq!(step([1104.0, 944.0], [1104.0, 968.0], false), Some(true));
        assert_eq!(step([1104.0, 1000.0], [1104.0, 1030.0], true), Some(true));
        assert_eq!(step([1072.0, 1168.0], [1100.0, 1168.0], false), Some(false));
        assert_eq!(step([1100.0, 1168.0], [1136.0, 1168.0], false), Some(false));
        assert_eq!(step([1104.0, 1108.0], [1104.0, 1080.0], false), None);
        // Level-3 stair (column 31, rows 26-33): only through its ends.
        assert_eq!(step([1008.0, 816.0], [1008.0, 840.0], false), Some(false));
        assert_eq!(step([976.0, 880.0], [1008.0, 880.0], false), None);
        assert_eq!(step([1008.0, 880.0], [980.0, 880.0], false), None);
        assert_eq!(step([1008.0, 1060.0], [1008.0, 1100.0], false), Some(false));
    }

    #[test]
    fn pinned_ardel_known_blocked_and_open_cells_match_source() {
        let maps = scenario_package_dir().join("media/maps");
        let maps = Path::new(&maps);
        let scenario_root = maps
            .parent()
            .and_then(Path::parent)
            .expect("TMX directory should be nested below the scenario root");
        let path = maps.join("town_01/town_01_ardel.tmx");
        let logical = path
            .strip_prefix(scenario_root)
            .expect("Ardel TMX should be inside scenario root")
            .to_str()
            .expect("pinned scenario paths should be UTF-8");
        let logical = ScenarioRelativePath::try_from(logical).unwrap();
        let xml = fs::read_to_string(path).expect("Ardel TMX should be readable");
        let document = parse_tmx_map_document(&xml, &logical).unwrap();
        let occupancy = CollisionOccupancy::from_tmx_document(&document).unwrap();

        assert_eq!((occupancy.width(), occupancy.height()), (55, 20));
        for coordinate in [(0, 0), (28, 1), (1, 6), (7, 7)] {
            assert_eq!(
                occupancy.is_blocked(coordinate.0, coordinate.1),
                Some(true),
                "expected {coordinate:?} to be blocked"
            );
        }
        for coordinate in [(10, 0), (29, 1), (2, 6), (8, 7)] {
            assert_eq!(
                occupancy.is_open(coordinate.0, coordinate.1),
                Some(true),
                "expected {coordinate:?} to be open"
            );
        }
    }
}
