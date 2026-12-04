//! Layer roles: one engine meaning for both the legacy flat layer names and the grouped
//! Tiled layout (`Foreground` / `Environment` / `Ground` / `Game Logic`).

use super::*;

/// Group paths a grouped map may declare, outermost first.
const GROUP_PATHS: [&[&str]; 6] = [
    &["Game Logic"],
    &["Game Logic", "Triggers"],
    &["Game Logic", "Spawn Points"],
    &["Ground"],
    &["Environment"],
    &["Foreground"],
];

/// What a tile layer does for the engine, independent of the layout that named it.
/// Variants are in draw order: the first is drawn first.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum TmxLayerRole {
    Collision,
    SpawnTile,
    Base,
    Variation,
    Features,
    Details,
    Shadows,
    Structures,
    Objects,
    Overhead,
}

impl TmxLayerRole {
    pub const ALL: [Self; 10] = [
        Self::Collision,
        Self::SpawnTile,
        Self::Base,
        Self::Variation,
        Self::Features,
        Self::Details,
        Self::Shadows,
        Self::Structures,
        Self::Objects,
        Self::Overhead,
    ];

    /// Flat layer name in maps that predate the grouped layout.
    pub const fn legacy_name(self) -> Option<&'static str> {
        match self {
            Self::Collision => Some("collision"),
            Self::SpawnTile => Some("spawn_tile"),
            Self::Base => Some("ground"),
            Self::Features => Some("terrain"),
            Self::Structures => Some("architecture"),
            Self::Objects => Some("decoration"),
            Self::Overhead => Some("foreground"),
            Self::Variation | Self::Details | Self::Shadows => None,
        }
    }

    /// Leaf layer name in the grouped layout.
    pub const fn grouped_name(self) -> &'static str {
        match self {
            Self::Collision => "Collision",
            Self::SpawnTile => "spawn_tile",
            Self::Base => "Base",
            Self::Variation => "Variation",
            Self::Features => "Features",
            Self::Details => "Details",
            Self::Shadows => "Shadows",
            Self::Structures => "Structures",
            Self::Objects => "Objects",
            Self::Overhead => "Overhead",
        }
    }

    /// Enclosing groups of this role's layer in the grouped layout, outermost first.
    pub const fn group_path(self) -> &'static [&'static str] {
        match self {
            Self::Collision => &["Game Logic"],
            Self::SpawnTile => &["Game Logic", "Spawn Points"],
            Self::Base | Self::Variation | Self::Features | Self::Details => &["Ground"],
            Self::Shadows | Self::Structures | Self::Objects => &["Environment"],
            Self::Overhead => &["Foreground"],
        }
    }

    /// Gameplay data layers that never render as artwork.
    pub const fn is_game_logic(self) -> bool {
        matches!(self, Self::Collision | Self::SpawnTile)
    }
}

/// Enclosing groups of a gameplay object layer in the grouped layout.
fn object_group_path(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "portals" => Some(&["Game Logic", "Triggers"]),
        // Chests are visible tile objects: they sit with the environment art so Tiled draws
        // them above the ground, exactly where the flat layout drew them.
        "item_boxes" => Some(&["Environment"]),
        "boss_enemy" => Some(&["Game Logic", "Spawn Points"]),
        _ => None,
    }
}

fn path_matches(path: &[String], expected: &[&str]) -> bool {
    path.len() == expected.len() && path.iter().zip(expected).all(|(a, b)| a == b)
}

pub(super) fn is_known_group_path(path: &[String]) -> bool {
    GROUP_PATHS
        .iter()
        .any(|expected| path_matches(path, expected))
}

impl TmxTileLayer {
    /// Enclosing Tiled groups, outermost first; empty for a legacy flat map.
    pub fn group_path(&self) -> &[String] {
        &self.group_path
    }

    /// The engine role this layer's name and placement select, if any.
    pub fn role(&self) -> Option<TmxLayerRole> {
        TmxLayerRole::ALL.into_iter().find(|role| {
            if self.group_path.is_empty() {
                role.legacy_name() == Some(self.name.as_str())
            } else {
                role.grouped_name() == self.name
                    && path_matches(&self.group_path, role.group_path())
            }
        })
    }
}

impl TmxObjectGroup {
    /// Enclosing Tiled groups, outermost first; empty for a legacy flat map.
    pub fn group_path(&self) -> &[String] {
        &self.group_path
    }
}

impl TmxMapDocument {
    /// True when the map uses the grouped layer layout.
    pub const fn is_grouped(&self) -> bool {
        self.grouped
    }

    /// Every tile layer with `role`, with its draw index.
    pub fn tile_layers_with_role(
        &self,
        role: TmxLayerRole,
    ) -> impl Iterator<Item = (usize, &TmxTileLayer)> {
        self.tile_layers
            .iter()
            .enumerate()
            .filter(move |(_, layer)| layer.role() == Some(role))
    }

    /// The first tile layer with `role`.
    pub fn tile_layer_with_role(&self, role: TmxLayerRole) -> Option<&TmxTileLayer> {
        self.tile_layers_with_role(role)
            .next()
            .map(|(_, layer)| layer)
    }
}

/// A grouped map must place every layer exactly where the layout says, once, in draw order.
/// Legacy flat maps are left to the existing checks.
pub(super) fn validate_grouped_layout(
    document: &TmxMapDocument,
    offset: u64,
) -> Result<(), TmxMapDocumentError> {
    if !document.grouped {
        return Ok(());
    }
    let mut previous: Option<TmxLayerRole> = None;
    for layer in &document.tile_layers {
        let Some(role) = layer.role().filter(|_| !layer.group_path.is_empty()) else {
            return Err(TmxMapDocumentError::new(
                offset,
                format!(
                    "grouped map has tile layer `{}` at `{}`; expected a layout layer",
                    layer.name,
                    display_path(&layer.group_path)
                ),
            ));
        };
        if let Some(previous) = previous
            && previous >= role
        {
            return Err(TmxMapDocumentError::new(
                offset,
                format!(
                    "grouped map has tile layer `{}` after `{}`; expected layout order",
                    role.grouped_name(),
                    previous.grouped_name()
                ),
            ));
        }
        previous = Some(role);
    }
    for group in &document.object_groups {
        let expected = object_group_path(&group.name).unwrap_or(&[]);
        if !path_matches(&group.group_path, expected) {
            return Err(TmxMapDocumentError::new(
                offset,
                format!(
                    "grouped map has object layer `{}` at `{}`; expected `{}`",
                    group.name,
                    display_path(&group.group_path),
                    expected.join("/")
                ),
            ));
        }
    }
    Ok(())
}

fn display_path(path: &[String]) -> String {
    if path.is_empty() {
        "map root".to_owned()
    } else {
        path.join("/")
    }
}
