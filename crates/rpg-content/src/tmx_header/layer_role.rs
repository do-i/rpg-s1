//! Layer roles: the engine meaning of each layer in the Tiled layout
//! (`Occlusion` / `Environment` / `Ground` / `Game Logic`).

use super::*;

/// Group paths a map may declare, outermost first.
const GROUP_PATHS: [&[&str]; 6] = [
    &["Game Logic"],
    &["Game Logic", "Triggers"],
    &["Game Logic", "Spawn Points"],
    &["Ground"],
    &["Environment"],
    &["Occlusion"],
];

/// What a tile layer does for the engine, independent of the layout that named it.
/// Variants are in draw order: the first is drawn first.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum TmxLayerRole {
    Collision,
    SortBreak,
    SpawnTile,
    Base,
    Variation,
    Features,
    Details,
    Shadows,
    Structures,
    Objects,
    YSorted,
    SortableArt,
}

impl TmxLayerRole {
    /// Canonical layer roles in layout order. Sortable artwork uses authored order.
    pub const ALL: [Self; 11] = [
        Self::Collision,
        Self::SortBreak,
        Self::SpawnTile,
        Self::Base,
        Self::Variation,
        Self::Features,
        Self::Details,
        Self::Shadows,
        Self::Structures,
        Self::Objects,
        Self::YSorted,
    ];

    /// Leaf layer name in the layout.
    pub const fn layer_name(self) -> &'static str {
        match self {
            Self::Collision => "Collision",
            Self::SortBreak => "Sort Break",
            Self::SpawnTile => "spawn_tile",
            Self::Base => "Base",
            Self::Variation => "Variation",
            Self::Features => "Features",
            Self::Details => "Details",
            Self::Shadows => "Shadows",
            Self::Structures => "Structures",
            Self::Objects => "Decorations",
            Self::YSorted => "y-sorted",
            Self::SortableArt => "*-sortable",
        }
    }

    /// Enclosing groups of this role's layer in the layout, outermost first.
    pub const fn group_path(self) -> &'static [&'static str] {
        match self {
            Self::Collision | Self::SortBreak => &["Game Logic"],
            Self::SpawnTile => &["Game Logic", "Spawn Points"],
            Self::Base | Self::Variation | Self::Features | Self::Details => &["Ground"],
            Self::Shadows | Self::Structures | Self::Objects => &["Environment"],
            Self::YSorted => &["Occlusion"],
            Self::SortableArt => &[],
        }
    }

    /// Gameplay data layers that never render as artwork.
    pub const fn is_game_logic(self) -> bool {
        matches!(self, Self::Collision | Self::SortBreak | Self::SpawnTile)
    }
}

/// Enclosing groups of a gameplay object layer in the layout.
fn object_group_path(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "portals" => Some(&["Game Logic", "Triggers"]),
        "Bridges" | "Stairs" => Some(&["Game Logic"]),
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
    /// Enclosing Tiled groups, outermost first.
    pub fn group_path(&self) -> &[String] {
        &self.group_path
    }

    /// The engine role this layer's name and placement select, if any.
    pub fn role(&self) -> Option<TmxLayerRole> {
        if self.group_path.len() == 1
            && matches!(
                self.group_path[0].as_str(),
                "Ground" | "Environment" | "Occlusion"
            )
            && self
                .name
                .strip_suffix("-sortable")
                .is_some_and(|name| !name.is_empty())
        {
            return Some(TmxLayerRole::SortableArt);
        }
        TmxLayerRole::ALL.into_iter().find(|role| {
            (role.layer_name() == self.name
                || (*role == TmxLayerRole::YSorted && self.name == "Walls")
                || (*role == TmxLayerRole::Objects && self.name == "Objects"))
                && path_matches(&self.group_path, role.group_path())
        })
    }
}

impl TmxObjectGroup {
    /// Enclosing Tiled groups, outermost first.
    pub fn group_path(&self) -> &[String] {
        &self.group_path
    }
}

impl TmxMapDocument {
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

/// A map must place every layer exactly where the layout says, once, in draw order.
pub(super) fn validate_layout(
    document: &TmxMapDocument,
    offset: u64,
) -> Result<(), TmxMapDocumentError> {
    let mut previous: Option<TmxLayerRole> = None;
    let mut sortable_names = HashSet::new();
    for layer in &document.tile_layers {
        let Some(role) = layer.role().filter(|_| !layer.group_path.is_empty()) else {
            return Err(TmxMapDocumentError::new(
                offset,
                format!(
                    "map has tile layer `{}` at `{}`; expected a layout layer",
                    layer.name,
                    display_path(&layer.group_path)
                ),
            ));
        };
        if role == TmxLayerRole::SortableArt {
            if !sortable_names.insert((layer.group_path(), layer.name())) {
                return Err(TmxMapDocumentError::new(
                    offset,
                    format!(
                        "duplicate sortable layer `{}` at `{}`",
                        layer.name(),
                        display_path(&layer.group_path)
                    ),
                ));
            }
            continue;
        }
        if let Some(previous) = previous
            && previous >= role
        {
            return Err(TmxMapDocumentError::new(
                offset,
                format!(
                    "map has tile layer `{}` after `{}`; expected layout order",
                    role.layer_name(),
                    previous.layer_name()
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
                    "map has object layer `{}` at `{}`; expected `{}`",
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
