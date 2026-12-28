//! Map-authored signs and TMX chest placements joined to cached reusable definitions.

use std::collections::BTreeSet;

use bevy::{asset::LoadState, ecs::schedule::ApplyDeferred, prelude::*};

use crate::{
    app_state::AppState,
    game_state::GameState,
    runtime_flags::RuntimeFlags,
    runtime_map::RuntimeMapId,
    runtime_opened_boxes::OpenedBoxKey,
    scenario_inventory::ScenarioInventory,
    scenario_item_box::{ItemBoxCatalog, item_box_placements},
    scenario_manifest::{Manifest, ManifestSigns},
    scenario_map::{
        ItemBoxLoot, ItemBoxMetadata, ItemBoxTrap, MapMetadata, OptionalMapMetadata,
        optional_map_metadata,
    },
    scenario_path::ScenarioRelativePath,
    scenario_root::{SCENARIO_MANIFEST_PATH, ScenarioRoot},
    scenario_spatial::Position,
    scenario_yaml_asset::ScenarioYamlLoader,
    tile_coordinates::{TILE_SIZE, tmx_tile_center},
    tmx_ground_asset::{StaticMapRenderState, TmxGroundAsset, world_entity_y_z},
    tmx_header::TmxMapDocument,
    tsx_atlas_asset::TsxAtlasAsset,
    world_publication::WorldLayerState,
};

pub(crate) struct WorldObjectPlugin;

impl Plugin for WorldObjectPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<ItemBoxCatalog>()
            .register_asset_loader(ScenarioYamlLoader::<ItemBoxCatalog>::new("item boxes"))
            .init_resource::<WorldObjectState>()
            .add_systems(OnEnter(AppState::World), reset_world_objects)
            .add_systems(
                Update,
                (
                    sync_world_object_request,
                    ApplyDeferred,
                    drive_world_object_load,
                )
                    .chain()
                    .in_set(crate::world_publication::WorldPublicationSet::Load)
                    .run_if(in_state(AppState::World)),
            )
            .add_systems(
                Update,
                sync_opened_box_sprites.run_if(in_state(AppState::World)),
            )
            .add_systems(OnExit(AppState::World), cleanup_world_objects);
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum WorldObjectStatus {
    #[default]
    Idle,
    Loading,
    Spawned,
    Failed,
}

#[derive(Clone, Debug, Default, Resource)]
pub(crate) struct WorldObjectState {
    map_id: Option<String>,
    flags: Vec<String>,
    metadata: Option<Handle<MapMetadata>>,
    manifest: Option<Handle<Manifest>>,
    box_atlas: Option<Handle<TsxAtlasAsset>>,
    definitions: Option<Handle<ItemBoxCatalog>>,
    status: WorldObjectStatus,
    failure: Option<String>,
}

impl WorldLayerState for WorldObjectState {
    type Status = WorldObjectStatus;
    type Failure = String;
    const SPAWNED: Self::Status = WorldObjectStatus::Spawned;
    const FAILED: Self::Status = WorldObjectStatus::Failed;

    fn layer_map_id(&self) -> Option<&str> {
        self.map_id.as_deref()
    }

    fn layer_status(&self) -> Self::Status {
        self.status
    }

    fn layer_failure(&self) -> Option<&Self::Failure> {
        self.failure.as_ref()
    }

    fn layer_status_and_failure_mut(&mut self) -> (&mut Self::Status, &mut Option<Self::Failure>) {
        (&mut self.status, &mut self.failure)
    }
}

impl WorldObjectState {
    pub(crate) fn publication_status(
        &self,
        map_id: &str,
    ) -> crate::world_publication::PublicationStatus {
        self.map_gated_publication(map_id)
    }

    pub(crate) fn asset_ids(&self) -> Vec<bevy::asset::UntypedAssetId> {
        self.metadata
            .iter()
            .map(|h| h.id().untyped())
            .chain(self.manifest.iter().map(|h| h.id().untyped()))
            .chain(self.box_atlas.iter().map(|h| h.id().untyped()))
            .chain(self.definitions.iter().map(|h| h.id().untyped()))
            .collect()
    }
}

#[cfg(test)]
impl crate::world_publication::PublicationFixture for WorldObjectState {
    const FAILURE: &'static str = "object metadata path is invalid";

    fn failure_reason() -> String {
        Self::FAILURE.to_owned()
    }

    fn loading(map_id: &str) -> Self {
        Self {
            map_id: Some(map_id.to_owned()),
            status: WorldObjectStatus::Loading,
            ..Self::default()
        }
    }

    fn spawned(map_id: &str) -> Self {
        Self {
            status: WorldObjectStatus::Spawned,
            ..Self::loading(map_id)
        }
    }

    fn probe_status(&self, map_id: &str) -> crate::world_publication::PublicationStatus {
        self.publication_status(map_id)
    }
}

#[derive(Component, Debug)]
pub(crate) struct WorldSign {
    id: String,
    dialogue_id: String,
    position: Position,
    portrait: Option<Handle<Image>>,
}

impl WorldSign {
    #[cfg(test)]
    pub(crate) fn for_test(
        id: impl Into<String>,
        dialogue_id: impl Into<String>,
        position: Position,
    ) -> Self {
        Self {
            id: id.into(),
            dialogue_id: dialogue_id.into(),
            position,
            portrait: None,
        }
    }

    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn dialogue_id(&self) -> &str {
        &self.dialogue_id
    }

    pub(crate) fn portrait(&self) -> Option<&Handle<Image>> {
        self.portrait.as_ref()
    }

    pub(crate) const fn tile_position(&self) -> Position {
        self.position
    }
}

#[derive(Component, Debug)]
pub(crate) struct WorldItemBox {
    map_id: RuntimeMapId,
    id: String,
    position: Position,
    loot: ItemBoxLoot,
    trap: Option<ItemBoxTrap>,
    closed_tile: usize,
}

impl WorldItemBox {
    #[cfg(test)]
    pub(crate) fn for_test(
        map_id: RuntimeMapId,
        id: impl Into<String>,
        position: Position,
        loot: ItemBoxLoot,
        trap: Option<ItemBoxTrap>,
    ) -> Self {
        Self {
            map_id,
            id: id.into(),
            position,
            loot,
            trap,
            closed_tile: 0,
        }
    }

    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    pub(crate) const fn tile_position(&self) -> Position {
        self.position
    }

    pub(crate) const fn loot(&self) -> &ItemBoxLoot {
        &self.loot
    }

    pub(crate) const fn trap(&self) -> Option<ItemBoxTrap> {
        self.trap
    }

    pub(crate) fn key(&self) -> OpenedBoxKey {
        OpenedBoxKey::try_new(self.map_id.clone(), self.id.clone())
            .expect("validated map and box ids must form a key")
    }
}

fn reset_world_objects(mut state: ResMut<WorldObjectState>) {
    *state = WorldObjectState::default();
}

#[expect(
    clippy::too_many_arguments,
    reason = "atomic Bevy object replacement keeps each resource and entity boundary explicit"
)]
fn sync_world_object_request(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    scenario_root: Res<ScenarioRoot>,
    inventory: Res<ScenarioInventory>,
    game: Option<Res<GameState>>,
    signs: Query<Entity, With<WorldSign>>,
    boxes: Query<Entity, With<WorldItemBox>>,
    mut state: ResMut<WorldObjectState>,
) {
    let current = game
        .as_deref()
        .and_then(|game| game.map().current())
        .map(|map| map.as_str());
    let flags = game
        .as_deref()
        .map(|game| game.flags().iter().map(str::to_owned).collect::<Vec<_>>())
        .unwrap_or_default();
    if current == state.map_id.as_deref() && flags == state.flags {
        return;
    }
    for entity in &signs {
        commands.entity(entity).despawn();
    }
    for entity in &boxes {
        commands.entity(entity).despawn();
    }
    *state = WorldObjectState::default();
    let Some(map_id) = current else {
        return;
    };
    state.map_id = Some(map_id.to_owned());
    let Some(metadata_path) = inventory.map_metadata_path(map_id) else {
        state.fail("object metadata path is invalid");
        return;
    };
    state.map_id = Some(map_id.to_owned());
    state.flags = flags;
    state.metadata = Some(asset_server.load(scenario_root.resolve(&metadata_path)));
    state.manifest = Some(asset_server.load(scenario_root.resolve(
        &ScenarioRelativePath::try_from(SCENARIO_MANIFEST_PATH).expect("canonical manifest path"),
    )));
    state.status = WorldObjectStatus::Loading;
}

#[expect(
    clippy::too_many_arguments,
    reason = "atomic sign and item-box publication needs each independent Bevy asset boundary"
)]
fn drive_world_object_load(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    metadata_assets: Res<Assets<MapMetadata>>,
    manifests: Res<Assets<Manifest>>,
    definitions: Res<Assets<ItemBoxCatalog>>,
    atlases: Res<Assets<TsxAtlasAsset>>,
    maps: Res<Assets<TmxGroundAsset>>,
    render: Res<StaticMapRenderState>,
    scenario_root: Res<ScenarioRoot>,
    inventory: Res<ScenarioInventory>,
    game: Option<Res<GameState>>,
    existing_signs: Query<(), With<WorldSign>>,
    existing_boxes: Query<(), With<WorldItemBox>>,
    mut state: ResMut<WorldObjectState>,
) {
    if state.status != WorldObjectStatus::Loading {
        return;
    }
    let (Some(metadata_handle), Some(manifest_handle)) =
        (state.metadata.as_ref(), state.manifest.as_ref())
    else {
        state.fail("object metadata or manifest handle is missing");
        return;
    };
    if matches!(
        asset_server.load_state(manifest_handle.id()),
        LoadState::Failed(_)
    ) {
        state.fail("object manifest failed to load");
        return;
    }
    // Only metadata may be absent (a TMX-only map); the manifest has no such exception.
    let metadata = match optional_map_metadata(&asset_server, &metadata_assets, metadata_handle) {
        OptionalMapMetadata::Ready(metadata) => Some(metadata),
        OptionalMapMetadata::Loading => None,
        OptionalMapMetadata::Failed => {
            state.fail("object metadata failed to load");
            return;
        }
    };
    let (Some(metadata), Some(manifest), Some(game), Some(map)) = (
        metadata,
        manifests.get(manifest_handle),
        game.as_deref(),
        render.map(&maps),
    ) else {
        return;
    };
    let Some(map_id) = state.map_id.as_deref() else {
        return;
    };
    if metadata.effective_id(map_id) != map_id {
        state.fail("object metadata id does not match the destination");
        return;
    }
    if let Some(path) = &manifest.refs.item_boxes {
        if state.definitions.is_none() {
            state.definitions = Some(asset_server.load(scenario_root.resolve(path)));
            return;
        }
        let handle = state
            .definitions
            .as_ref()
            .expect("set on an earlier frame; cleared only by a full state reset");
        if crate::world_publication::asset_failed(&asset_server, handle.id()) {
            state.fail("item-box definitions failed to load");
            return;
        }
        if definitions.get(handle).is_none() {
            return;
        }
    }
    if manifest.refs.item_boxes.is_none() {
        if state.box_atlas.is_none() {
            state.box_atlas =
                Some(asset_server.load(scenario_root.resolve(&manifest.item_box.sprite)));
            return;
        }
        let box_atlas_handle = state
            .box_atlas
            .as_ref()
            .expect("set on an earlier frame; cleared only by a full state reset");
        if crate::world_publication::asset_failed(&asset_server, box_atlas_handle.id()) {
            state.fail("item-box sprite or image dependency failed to load");
            return;
        }
        if !asset_server.is_loaded_with_dependencies(box_atlas_handle.id()) {
            return;
        }
    }
    if !existing_signs.is_empty() || !existing_boxes.is_empty() {
        state.status = WorldObjectStatus::Spawned;
        return;
    }

    let map_id_value =
        RuntimeMapId::try_new(map_id.to_owned()).expect("round-trips a RuntimeMapId");
    // Legacy metadata boxes carry their own ids; resolve every key before publishing any sign
    // or chest so an empty authored id fails the layer instead of panicking mid-spawn.
    let legacy_boxes = if state
        .definitions
        .as_ref()
        .and_then(|handle| definitions.get(handle))
        .is_none()
    {
        match legacy_box_keys(&map_id_value, metadata, game.flags()) {
            Ok(boxes) => boxes,
            Err(failure) => {
                state.fail(failure);
                return;
            }
        }
    } else {
        Vec::new()
    };

    let sign_portrait = metadata
        .sign_portrait
        .as_ref()
        .map(|path| asset_server.load(scenario_root.resolve(path)));
    for (index, position) in sign_tiles(map.document(), &manifest.signs)
        .into_iter()
        .enumerate()
    {
        commands.spawn((
            Transform::from_translation(tile_center(position).extend(0.0)),
            WorldSign {
                id: format!("sign_{map_id}_{index}"),
                dialogue_id: sign_dialogue_id(map_id, position, &inventory.dialogue_ids),
                position,
                portrait: sign_portrait.clone(),
            },
        ));
    }
    let box_atlas = state
        .box_atlas
        .as_ref()
        .and_then(|handle| atlases.get(handle));
    if let Some(catalog) = state
        .definitions
        .as_ref()
        .and_then(|handle| definitions.get(handle))
    {
        let placements = match item_box_placements(map.document()) {
            Ok(placements) => placements,
            Err(error) => {
                state.fail(error);
                return;
            }
        };
        // Resolve every definition and image before publishing any chest entities.
        let mut resolved = Vec::new();
        for placement in placements {
            let Some(definition) = catalog.item_boxes.get(&placement.definition_id) else {
                state.fail(format!(
                    "item-box `{}` references unknown definition `{}`",
                    placement.instance_id, placement.definition_id
                ));
                return;
            };
            if !game.flags().satisfies(&definition.present) {
                continue;
            }
            let key = OpenedBoxKey::try_new(map_id_value.clone(), placement.instance_id.clone())
                .expect("validated chest identity");
            let opened = game.opened_boxes().contains(&key);
            let (sprite, rotation, closed_tile) =
                match map.item_box_sprite(placement.gid, opened, &atlases) {
                    Ok(image) => image,
                    Err(error) => {
                        state.fail(error);
                        return;
                    }
                };
            let center = Vec2::new(
                placement.x as f32 + TILE_SIZE as f32 / 2.0,
                -(placement.y as f32 + TILE_SIZE as f32 / 2.0),
            );
            let above_occlusion = map
                .document()
                .tile_layers()
                .iter()
                .take(placement.tile_layer_index)
                .any(|layer| layer.group_path() == ["Occlusion"]);
            let z = if above_occlusion {
                world_entity_y_z(
                    -(map.document().header().height() as f32 * TILE_SIZE as f32),
                    64.0,
                ) + 3.0
            } else {
                world_entity_y_z(center.y, 16.0)
            };
            resolved.push((
                sprite,
                Transform::from_translation(center.extend(z)).with_rotation(rotation),
                WorldItemBox {
                    map_id: map_id_value.clone(),
                    id: placement.instance_id,
                    position: placement.position,
                    loot: definition.loot.clone(),
                    trap: definition.trap,
                    closed_tile,
                },
            ));
        }
        commands.spawn_batch(resolved);
    } else {
        for (item_box, key) in legacy_boxes {
            let opened = game.opened_boxes().contains(&key);
            let sprite = box_atlas
                .and_then(|atlas| atlas.sprite_for_tile(u32::from(opened)).ok())
                .unwrap_or_else(|| {
                    Sprite::from_color(Color::srgb_u8(140, 90, 30), Vec2::splat(32.0))
                });
            let center = tile_center(item_box.position);
            commands.spawn((
                sprite,
                Transform::from_translation(center.extend(world_entity_y_z(center.y, 16.0))),
                WorldItemBox {
                    map_id: map_id_value.clone(),
                    id: item_box.id.clone(),
                    position: item_box.position,
                    loot: item_box.loot.clone(),
                    trap: item_box.trap,
                    closed_tile: 0,
                },
            ));
        }
    }
    state.status = WorldObjectStatus::Spawned;
}

/// The present legacy metadata boxes with their opened-box keys, in authored order, or the
/// layer failure for the first one whose authored id cannot form a key.
fn legacy_box_keys<'a>(
    map_id: &RuntimeMapId,
    metadata: &'a MapMetadata,
    flags: &RuntimeFlags,
) -> Result<Vec<(&'a ItemBoxMetadata, OpenedBoxKey)>, String> {
    metadata
        .item_boxes
        .iter()
        .filter(|item_box| flags.satisfies(&item_box.present))
        .map(|item_box| {
            OpenedBoxKey::try_new(map_id.clone(), item_box.id.clone())
                .map(|key| (item_box, key))
                .map_err(|_| {
                    format!(
                        "item-box at ({}, {}) on map `{}` has an empty id",
                        item_box.position.x,
                        item_box.position.y,
                        map_id.as_str()
                    )
                })
        })
        .collect()
}

/// A board can override the map's shared message without depending on sign discovery order.
pub(crate) fn sign_dialogue_id(
    map_id: &str,
    position: Position,
    dialogue_ids: &BTreeSet<String>,
) -> String {
    let specific = format!("sign_{map_id}_{}_{}", position.x, position.y);
    if dialogue_ids.contains(&specific) {
        specific
    } else {
        format!("sign_{map_id}")
    }
}

pub(crate) fn sign_tiles(document: &TmxMapDocument, signs: &ManifestSigns) -> Vec<Position> {
    let Some(reference_index) = document.external_tilesets().iter().position(|reference| {
        reference
            .source()
            .as_str()
            .rsplit('/')
            .next()
            .and_then(|filename| filename.strip_suffix(".tsx"))
            == Some(signs.tileset.as_str())
    }) else {
        return Vec::new();
    };
    let references = document.external_tilesets();
    let first_gid = references[reference_index].first_gid();
    let exclusive_end = references
        .get(reference_index + 1)
        .map_or(u32::MAX, |reference| reference.first_gid());
    let configured = signs.tile_ids.iter().copied().collect::<BTreeSet<_>>();
    let mut positions = BTreeSet::new();
    for layer in document.tile_layers() {
        for row in 0..layer.height() {
            for column in 0..layer.width() {
                let gid = layer.gid_at(column, row).expect("finite layer coordinate");
                if gid.global_id() >= first_gid
                    && gid.global_id() < exclusive_end
                    && configured.contains(&(gid.global_id() - first_gid))
                {
                    positions.insert((column, row));
                }
            }
        }
    }
    positions
        .into_iter()
        .map(|(column, row)| Position::new(column as i32, row as i32))
        .collect()
}

fn sync_opened_box_sprites(
    game: Option<Res<GameState>>,
    mut boxes: Query<(&WorldItemBox, &mut Sprite)>,
) {
    let Some(game) = game else {
        return;
    };
    for (item_box, mut sprite) in &mut boxes {
        let index =
            item_box.closed_tile + usize::from(game.opened_boxes().contains(&item_box.key()));
        if sprite
            .texture_atlas
            .as_ref()
            .is_some_and(|atlas| atlas.index != index)
            && let Some(atlas) = sprite.texture_atlas.as_mut()
        {
            atlas.index = index;
        }
    }
}

fn tile_center(position: Position) -> Vec2 {
    tmx_tile_center(
        u32::try_from(position.x).unwrap_or_default(),
        u32::try_from(position.y).unwrap_or_default(),
        TILE_SIZE,
        TILE_SIZE,
    )
}

fn cleanup_world_objects(
    mut commands: Commands,
    signs: Query<Entity, With<WorldSign>>,
    boxes: Query<Entity, With<WorldItemBox>>,
    mut state: ResMut<WorldObjectState>,
) {
    for entity in &signs {
        commands.entity(entity).despawn();
    }
    for entity in &boxes {
        commands.entity(entity).despawn();
    }
    *state = WorldObjectState::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{scenario_path::ScenarioRelativePath, tmx_header::parse_tmx_map_document};

    /// An empty legacy box id parses but cannot key an opened box; the layer must fail before
    /// anything is published instead of panicking while it spawns chests.
    #[test]
    fn legacy_box_keys_fail_the_layer_on_an_empty_box_id_and_keep_valid_boxes_in_order() {
        let map_id = RuntimeMapId::try_new("legacy_map").unwrap();
        let flags = RuntimeFlags::default();
        let valid: MapMetadata = crate::scenario_yaml::from_str(
            "id: legacy_map\nname: Legacy\nitem_boxes:\n  - id: first_box\n    position: [0, 1]\n  - id: second_box\n    position: [2, 3]\n",
        )
        .unwrap();
        let keys = legacy_box_keys(&map_id, &valid, &flags).expect("valid ids form keys");
        assert_eq!(
            keys.iter()
                .map(|(item_box, key)| (item_box.id.as_str(), key.box_id()))
                .collect::<Vec<_>>(),
            [("first_box", "first_box"), ("second_box", "second_box")]
        );

        let empty: MapMetadata = crate::scenario_yaml::from_str(
            "id: legacy_map\nname: Legacy\nitem_boxes:\n  - id: first_box\n    position: [0, 1]\n  - id: \"\"\n    position: [3, 4]\n",
        )
        .unwrap();
        assert_eq!(
            legacy_box_keys(&map_id, &empty, &flags).unwrap_err(),
            "item-box at (3, 4) on map `legacy_map` has an empty id"
        );
    }

    #[test]
    fn sign_dialogue_prefers_its_position_and_preserves_the_map_fallback() {
        let ids = BTreeSet::from(["sign_village".to_owned(), "sign_village_2_3".to_owned()]);
        assert_eq!(
            sign_dialogue_id("village", Position::new(2, 3), &ids),
            "sign_village_2_3"
        );
        assert_eq!(
            sign_dialogue_id("village", Position::new(3, 2), &ids),
            "sign_village"
        );
        assert_eq!(
            sign_dialogue_id("other", Position::new(2, 3), &ids),
            "sign_other"
        );
    }

    #[test]
    fn zone_one_and_two_boards_have_individual_readable_dialogues() {
        let package = crate::test_support::scenario_package_dir();
        let assets = package.parent().unwrap().parent().unwrap();
        let inventory = ScenarioInventory::discover(assets, &ScenarioRoot::default());
        assert!(inventory.failure.is_none(), "{:?}", inventory.failure);
        let manifest: Manifest = crate::scenario_yaml::from_str(
            &std::fs::read_to_string(package.join("manifest.yaml")).unwrap(),
        )
        .unwrap();
        for (map_id, expected) in [
            ("zone_01_starting_forest", &[(2, 24), (29, 1)][..]),
            ("zone_02_open_plains_cave_02", &[(6, 27), (57, 17)][..]),
            (
                "zone_02_open_plains",
                &[(3, 3), (5, 38), (10, 7), (54, 3), (59, 3)][..],
            ),
        ] {
            let path = crate::scenario_map_path::map_tmx_relative("media/maps", map_id);
            let owner = ScenarioRelativePath::try_from(path.as_str()).unwrap();
            let document = parse_tmx_map_document(
                &std::fs::read_to_string(package.join(&path)).unwrap(),
                &owner,
            )
            .unwrap();
            let positions = sign_tiles(&document, &manifest.signs);
            assert_eq!(
                positions,
                expected
                    .iter()
                    .map(|&(x, y)| Position::new(x, y))
                    .collect::<Vec<_>>()
            );
            for position in positions {
                let dialogue = sign_dialogue_id(map_id, position, &inventory.dialogue_ids);
                assert_eq!(
                    dialogue,
                    format!("sign_{map_id}_{}_{}", position.x, position.y)
                );
                let text =
                    std::fs::read_to_string(package.join(format!("data/dialogue/{dialogue}.yaml")))
                        .unwrap();
                crate::scenario_yaml::from_str::<crate::scenario_dialogue::DialogueDocument>(&text)
                    .unwrap();
            }
        }
    }

    #[test]
    fn known_ardel_sign_cells_route_to_the_configured_tileset_profile() {
        let owner = ScenarioRelativePath::try_from("media/maps/town_01/town_01_ardel.tmx").unwrap();
        let map = parse_tmx_map_document(
            include_str!(scenario_file!("media/maps/town_01/town_01_ardel.tmx")),
            &owner,
        )
        .unwrap();
        let manifest: Manifest =
            crate::scenario_yaml::from_str(include_str!(scenario_file!("manifest.yaml"))).unwrap();
        assert_eq!(
            sign_tiles(&map, &manifest.signs),
            [
                Position::new(16, 4),
                Position::new(22, 15),
                Position::new(27, 11)
            ]
        );
    }

    #[test]
    fn ruinwatch_sign_cells_route_to_the_configured_tileset_profile() {
        let owner =
            ScenarioRelativePath::try_from("media/maps/town_03/town_03_ruinwatch.tmx").unwrap();
        let map = parse_tmx_map_document(
            include_str!(scenario_file!("media/maps/town_03/town_03_ruinwatch.tmx")),
            &owner,
        )
        .unwrap();
        let manifest: Manifest =
            crate::scenario_yaml::from_str(include_str!(scenario_file!("manifest.yaml"))).unwrap();
        assert_eq!(
            sign_tiles(&map, &manifest.signs),
            [Position::new(5, 0), Position::new(17, 28)]
        );
    }

    #[test]
    fn idle_frames_leave_box_sprites_unmarked_and_opening_flips_the_frame_at_once() {
        let mut app = App::new();
        app.insert_resource(crate::test_support::persistence::fresh_game());
        app.add_systems(Update, sync_opened_box_sprites);
        let map_id = RuntimeMapId::try_new("zone_test").unwrap();
        for index in 0..3 {
            app.world_mut().spawn((
                WorldItemBox {
                    map_id: map_id.clone(),
                    id: format!("box_{index}"),
                    position: Position::new(index, 0),
                    loot: ItemBoxLoot::default(),
                    trap: None,
                    closed_tile: 4,
                },
                Sprite {
                    texture_atlas: Some(TextureAtlas {
                        layout: Handle::default(),
                        index: 4,
                    }),
                    ..default()
                },
            ));
        }
        app.update();

        let mut sprites = app.world_mut().query::<(&WorldItemBox, Ref<Sprite>)>();
        for _ in 0..3 {
            let before = app.world().read_change_tick();
            app.update();
            let now = app.world().read_change_tick();
            let changed = sprites
                .iter(app.world())
                .filter(|(_, sprite)| sprite.last_changed().is_newer_than(before, now))
                .count();
            assert_eq!(
                changed, 0,
                "idle frame marked {changed} box Sprites changed"
            );
        }

        let key = OpenedBoxKey::try_new(map_id, "box_1").unwrap();
        app.world_mut()
            .resource_mut::<GameState>()
            .opened_boxes_mut()
            .record(key);
        app.update();
        let frames: Vec<(String, usize)> = sprites
            .iter(app.world())
            .map(|(item_box, sprite)| {
                (
                    item_box.id().to_owned(),
                    sprite.texture_atlas.as_ref().unwrap().index,
                )
            })
            .collect();
        assert!(frames.contains(&("box_1".to_owned(), 5)), "{frames:?}");
        assert!(frames.contains(&("box_0".to_owned(), 4)), "{frames:?}");
        assert!(frames.contains(&("box_2".to_owned(), 4)), "{frames:?}");
    }

    /// Signs have no fallback picture or name, so a board needs its map's painting and a title.
    #[test]
    fn every_sign_has_a_painting_and_a_title() {
        use crate::{scenario_dialogue::DialogueDocument, scenario_yaml};

        let package = crate::test_support::scenario_package_dir();
        let maps = std::fs::read_dir(package.join("data/maps"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .map(|path| {
                let metadata: MapMetadata =
                    scenario_yaml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
                let stem = path.file_stem().unwrap().to_str().unwrap().to_owned();
                (stem, metadata)
            })
            .collect::<Vec<_>>();
        let mut boards = 0;
        for entry in std::fs::read_dir(package.join("data/dialogue")).unwrap() {
            let path = entry.unwrap().path();
            let id = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let Some(place) = id.strip_prefix("sign_") else {
                continue;
            };
            let document: DialogueDocument =
                scenario_yaml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let DialogueDocument::Entries(dialogue) = document else {
                panic!("{id} is not a board");
            };
            assert!(
                dialogue.entries.iter().all(|entry| entry.title.is_some()),
                "{id} has an entry without a title"
            );
            // The longest matching map id owns the board; no match means the map was retired.
            let Some((map, metadata)) = maps
                .iter()
                .filter(|(map, _)| place.starts_with(map.as_str()))
                .max_by_key(|(map, _)| map.len())
            else {
                continue;
            };
            let portrait = metadata.sign_portrait.as_ref();
            assert!(
                portrait.is_some_and(|path| package.join(path.as_str()).is_file()),
                "{map} has signs but no sign_portrait"
            );
            boards += 1;
        }
        assert!(boards > 0);
    }
}
