//! Renderer-free collision occupancy derived from one strict TMX collision layer.

use std::fmt;

use bevy::prelude::{Rect, UVec2, Vec2};

use crate::{
    tmx_header::{TmxLayerRole, TmxMapDocument},
    world_player::CharacterCollisionRect,
};

use super::bridge_deck::BridgeDeck;

/// Row-major blocked/open occupancy for one finite tile map.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CollisionOccupancy {
    width: u32,
    height: u32,
    tile_width: u32,
    tile_height: u32,
    blocked: Vec<bool>,
    bridges: Vec<BridgeDeck>,
    structures_layer: Option<usize>,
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
        let occupancy = Self {
            width,
            height,
            tile_width: document.header().tile_width(),
            tile_height: document.header().tile_height(),
            blocked: layer.gids().iter().map(|gid| !gid.is_empty()).collect(),
            bridges,
            structures_layer: document
                .tile_layers_with_role(TmxLayerRole::Structures)
                .next()
                .map(|(index, _)| index),
        };
        let grid = UVec2::new(occupancy.tile_width, occupancy.tile_height);
        for deck in &occupancy.bridges {
            let cells = deck.floor_cells(grid);
            for y in cells.min.y..cells.max.y {
                for x in cells.min.x..cells.max.x {
                    if occupancy.is_open(x as i32, y as i32) != Some(true) {
                        return Err(CollisionOccupancyError::BlockedBridgeFloor { x, y });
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

    pub(crate) fn bridge_at(&self, point: Vec2) -> Option<BridgeDeck> {
        self.bridges
            .iter()
            .copied()
            .find(|deck| deck.contains(point))
    }

    pub(crate) fn bridge_in_front_of_sprite(
        &self,
        sprite_bounds: Rect,
        feet: Vec2,
    ) -> Option<BridgeDeck> {
        self.bridges
            .iter()
            .copied()
            .filter(|deck| deck.overlaps(sprite_bounds) && !deck.is_south_landing(feet))
            .min_by(|a, b| a.sort_y().total_cmp(&b.sort_y()))
    }

    pub(crate) fn north_abutment_layer(&self, feet: Vec2, sprite_top: f32) -> Option<usize> {
        self.bridge_at(feet)
            .filter(|deck| deck.north_abutment_overlaps(feet, sprite_top))?;
        self.structures_layer
    }

    /// Computes the surface for an already bounded movement step.
    /// None means the actor hit a rail or tried to leave the underpass through an abutment.
    pub(super) fn bridge_after_step(
        &self,
        before: CharacterCollisionRect,
        after: CharacterCollisionRect,
        on_bridge: bool,
    ) -> Option<bool> {
        if let Some(deck) = self.bridge_at(before.center()) {
            if on_bridge {
                return deck
                    .clears_rails(after)
                    .then(|| deck.contains(after.center()));
            }
            if deck.beyond_end(after.center()) {
                return None;
            }
        }
        if let Some(deck) = self.bridge_at(after.center()) {
            if deck.beyond_end(before.center()) {
                return deck.clears_rails(after).then_some(true);
            }
            if deck.blocks_underpass_wall(before, after) {
                return None;
            }
        }
        Some(false)
    }

    /// Checks the four corners of a source-pixel collision rectangle.
    pub(crate) fn is_rect_blocked(&self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let right = x + width - 1.0;
        let bottom = y + height - 1.0;
        [[x, y], [right, y], [x, bottom], [right, bottom]]
            .into_iter()
            .any(|[px, py]| {
                self.is_blocked(
                    (px / self.tile_width as f32).floor() as i32,
                    (py / self.tile_height as f32).floor() as i32,
                ) != Some(false)
            })
    }
}

/// A strict reserved-layer contract failure while building collision occupancy.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum CollisionOccupancyError {
    MissingCollisionLayer,
    MultipleCollisionLayers,
    InvalidBridge(u32),
    BlockedBridgeFloor {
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
            Self::BlockedBridgeFloor { x, y } => write!(
                formatter,
                "bridge underpass and landings must be open in Collision, found a blocked tile at [{x}, {y}]"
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

    #[test]
    fn bridge_crossings_keep_the_floor_and_deck_separate_in_both_orientations() {
        let floor = ["0,0,0,0,0,0,0,0,0"; 9].join(",\n");
        let xml = format!(
            r#"<map orientation="orthogonal" width="9" height="9" tilewidth="32" tileheight="32">
                <group id="900" name="Game Logic">
                    <layer id="1" name="Collision" width="9" height="9">
                        <data encoding="csv">{floor}</data>
                    </layer>
                    <objectgroup id="2" name="Bridges">
                        <object id="1" x="32" y="64" width="96" height="32"/>
                        <object id="2" x="192" y="128" width="32" height="128"/>
                    </objectgroup>
                </group>
            </map>"#,
        );
        let document = parse_tmx_map_document(&xml, &invented_path()).unwrap();
        let occupancy = CollisionOccupancy::from_tmx_document(&document).unwrap();
        for (origin, length, axis, side) in [
            (Vec2::new(32.0, 64.0), 96.0, Vec2::X, Vec2::Y),
            (Vec2::new(192.0, 128.0), 128.0, Vec2::Y, Vec2::X),
        ] {
            let feet = |along: f32, across: f32| {
                let center = origin + axis * along + side * across;
                CharacterCollisionRect {
                    x: center.x - 10.0,
                    y: center.y - 9.0,
                    width: 20.0,
                    height: 18.0,
                }
            };
            for (outside, inside) in [(-2.0, 2.0), (length + 2.0, length - 2.0)] {
                let landing = feet(outside, 16.0);
                let end = feet(inside, 16.0);
                assert_eq!(occupancy.bridge_after_step(landing, end, false), Some(true));
                assert_eq!(occupancy.bridge_after_step(end, landing, true), Some(false));
                assert_eq!(occupancy.bridge_after_step(end, landing, false), None);
            }

            let middle = length / 2.0;
            assert_eq!(
                occupancy.bridge_after_step(feet(middle, 12.0), feet(middle + 4.0, 8.0), true),
                None,
            );
            for (outside, inside) in [(-2.0, 2.0), (34.0, 30.0)] {
                let floor = feet(middle, outside);
                let under = feet(middle, inside);
                assert_eq!(
                    occupancy.bridge_after_step(floor, under, false),
                    Some(false)
                );
                assert_eq!(
                    occupancy.bridge_after_step(under, floor, false),
                    Some(false)
                );
            }
            let corner = occupancy.bridge_after_step(feet(-2.0, -2.0), feet(2.0, 2.0), false);
            if axis == Vec2::X {
                assert_eq!(corner, None);
                for (safe, too_close) in [(21.0, 20.0), (length - 21.0, length - 20.0)] {
                    let clear = feet(safe, 16.0);
                    let blocked = feet(too_close, 16.0);
                    assert_eq!(occupancy.bridge_after_step(clear, blocked, false), None);
                    assert_eq!(
                        occupancy.bridge_after_step(blocked, clear, false),
                        Some(false)
                    );
                }
            } else {
                assert_eq!(corner, Some(false));
            }
        }
    }

    #[test]
    fn pinned_ardel_known_blocked_and_open_cells_match_source() {
        let maps = scenario_package_dir().join("media/maps");
        let maps = Path::new(&maps);
        let scenario_root = maps
            .parent()
            .and_then(Path::parent)
            .expect("TMX directory should be nested below the scenario root");
        let path = maps.join("town_01_ardel.tmx");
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
