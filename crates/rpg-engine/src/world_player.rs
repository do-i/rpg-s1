//! Transactional World-state spawning for the scenario-authored protagonist sprite.
//!
//! The logical runtime position remains a TMX tile coordinate owned by [`GameState`]. Rendering
//! projects that coordinate through the shared top-left-TMX-to-Bevy convention and selects the
//! current facing's validated TSX animation-owner tile as the idle frame.

use std::{error::Error, fmt, time::Duration};

use bevy::{
    asset::{AssetServer, Assets, Handle},
    ecs::schedule::ApplyDeferred,
    prelude::*,
    transform::TransformSystems,
};

use crate::{
    app_state::AppState,
    game_state::GameState,
    gameplay_canvas::camera_follow::CameraFollowTarget,
    scenario_manifest::Manifest,
    scenario_manifest_asset::{ActiveManifestLoad, ActiveManifestStatus},
    scenario_root::ScenarioRoot,
    scenario_spatial::{
        cardinal_character_atlas::CardinalCharacterAtlas, world_collision::WorldCollision,
    },
    tmx_ground_asset::world_entity_y_z,
    tsx_atlas_asset::TsxAtlasAsset,
    world_publication::WorldLayerState,
};

const MAP_TILE_WIDTH: u32 = 32;
const MAP_TILE_HEIGHT: u32 = 32;
pub(crate) const CHARACTER_SPRITE_SIZE: f32 = 64.0;
pub(crate) const CHARACTER_COLLISION_WIDTH: f32 = 20.0;
pub(crate) const CHARACTER_COLLISION_HEIGHT: f32 = 18.0;
pub(crate) const CHARACTER_COLLISION_OFFSET_X: f32 = 22.0;
pub(crate) const CHARACTER_COLLISION_OFFSET_Y: f32 = 41.0;
/// The player Y-sorts at its collision centre, below the sprite centre. Its feet can never cross
/// a wall's collision edge, so it cannot sort past a footing it cannot walk past.
pub(crate) const PLAYER_SORT_OFFSET: f32 =
    CHARACTER_COLLISION_OFFSET_Y + CHARACTER_COLLISION_HEIGHT / 2.0 - CHARACTER_SPRITE_SIZE / 2.0;

/// Loads and owns the one visible World player for the active session.
pub(crate) struct WorldPlayerPlugin;

impl Plugin for WorldPlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldPlayerSpawnState>()
            .add_plugins((
                crate::scenario_spatial::world_collision::WorldCollisionPlugin,
                crate::scenario_spatial::cardinal_movement::CardinalMovementPlugin,
            ))
            .add_systems(OnEnter(AppState::World), begin_world_player_load)
            .add_systems(
                Update,
                (
                    request_world_player_atlas,
                    sync_world_player_map,
                    ApplyDeferred,
                    spawn_world_player,
                )
                    .chain()
                    .in_set(crate::world_publication::WorldPublicationSet::Load)
                    .run_if(in_state(AppState::World)),
            )
            .add_systems(
                PostUpdate,
                update_world_player_rendering
                    .before(TransformSystems::Propagate)
                    .run_if(in_state(AppState::World)),
            )
            .add_systems(OnExit(AppState::World), cleanup_world_player);
    }
}

/// Marks the single player sprite owned by the World state.
#[derive(Component)]
pub(crate) struct WorldPlayer;

/// Continuous source-pixel position for the player's 64x64 sprite.
///
/// [`GameState`] retains the containing tile for saves and tile-authored interactions, while
/// movement and collision use this top-left pixel coordinate and the feet-aligned
/// 20x18 collision rectangle.
#[derive(Clone, Copy, Component, Debug, PartialEq)]
pub(crate) struct WorldPlayerMotion {
    top_left: Vec2,
}

impl WorldPlayerMotion {
    pub(crate) fn from_tile(tile: crate::scenario_spatial::Position) -> Self {
        let collision_center = Vec2::new(
            tile.x as f32 * MAP_TILE_WIDTH as f32 + MAP_TILE_WIDTH as f32 / 2.0,
            tile.y as f32 * MAP_TILE_HEIGHT as f32 + MAP_TILE_HEIGHT as f32 / 2.0,
        );
        Self {
            top_left: collision_center
                - Vec2::new(
                    CHARACTER_COLLISION_OFFSET_X + CHARACTER_COLLISION_WIDTH / 2.0,
                    CHARACTER_COLLISION_OFFSET_Y + CHARACTER_COLLISION_HEIGHT / 2.0,
                ),
        }
    }

    pub(crate) const fn top_left(self) -> Vec2 {
        self.top_left
    }

    pub(crate) fn set_top_left(&mut self, top_left: Vec2) {
        self.top_left = top_left;
    }

    pub(crate) fn tile_position(self) -> crate::scenario_spatial::Position {
        let center = self.collision_center();
        crate::scenario_spatial::Position::new(
            (center.x / MAP_TILE_WIDTH as f32).floor() as i32,
            (center.y / MAP_TILE_HEIGHT as f32).floor() as i32,
        )
    }

    pub(crate) fn collision_rect(self) -> CharacterCollisionRect {
        crate::scenario_spatial::world_collision::character_collision_rect(self.top_left)
    }

    pub(crate) fn sprite_center_world(self, z: f32) -> Vec3 {
        let center = self.top_left + Vec2::splat(CHARACTER_SPRITE_SIZE / 2.0);
        Vec3::new(center.x, -center.y, z)
    }

    fn collision_center(self) -> Vec2 {
        self.collision_rect().center()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CharacterCollisionRect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl CharacterCollisionRect {
    pub(crate) fn center(self) -> Vec2 {
        Vec2::new(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    pub(crate) fn overlaps(self, other: Self) -> bool {
        self.x < other.x + other.width
            && self.x + self.width > other.x
            && self.y < other.y + other.height
            && self.y + self.height > other.y
    }
}

/// Authored TSX walk-cycle state for the one World player.
///
/// Idle is represented by the direction's animation-owner tile. Walk frames retain the exact
/// TSX tile IDs and per-frame durations; the next-frame cursor survives an idle reset so separate
/// one-tile taps advance through the cycle.
#[derive(Component, Debug)]
pub(crate) struct WorldPlayerAnimation {
    layout: CardinalCharacterAtlas,
    direction: crate::scenario_spatial::CardinalDirection,
    current_walk_frame: Option<usize>,
    next_walk_frame: usize,
    elapsed: Duration,
}

impl WorldPlayerAnimation {
    pub(crate) fn new(
        layout: CardinalCharacterAtlas,
        direction: crate::scenario_spatial::CardinalDirection,
    ) -> Self {
        Self {
            layout,
            direction,
            current_walk_frame: None,
            next_walk_frame: 0,
            elapsed: Duration::ZERO,
        }
    }

    /// Advances the authored walk cycle while movement is held and idles immediately on release.
    pub(crate) fn update(
        &mut self,
        movement_facing: Option<crate::scenario_spatial::CardinalDirection>,
        delta: Duration,
    ) -> u32 {
        if let Some(direction) = movement_facing {
            self.direction = direction;
            let frame_count = self.layout.walk_frames(direction).len();
            debug_assert!(frame_count > 0, "validated TSX animations are nonempty");
            let current = if let Some(mut current) = self.current_walk_frame {
                self.elapsed = self.elapsed.saturating_add(delta);
                loop {
                    let duration = Duration::from_millis(u64::from(
                        self.layout.walk_frames(direction)[current].duration_ms(),
                    ));
                    if self.elapsed < duration {
                        break;
                    }
                    self.elapsed = self.elapsed.saturating_sub(duration);
                    current = following_frame(current, frame_count);
                    self.next_walk_frame = following_frame(current, frame_count);
                }
                current
            } else {
                let current = self.next_walk_frame % frame_count;
                self.current_walk_frame = Some(current);
                self.next_walk_frame = following_frame(current, frame_count);
                self.elapsed = Duration::ZERO;
                current
            };
            self.current_walk_frame = Some(current);
            return self.layout.walk_frames(direction)[current].tile_id();
        }
        self.current_walk_frame = None;
        self.elapsed = Duration::ZERO;
        self.layout.base_frame(self.direction).tile_id()
    }
}

const fn following_frame(current: usize, frame_count: usize) -> usize {
    if current + 1 == frame_count {
        0
    } else {
        current + 1
    }
}

/// Observable lifecycle of the World player request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WorldPlayerSpawnStatus {
    Idle,
    WaitingForManifest,
    Loading,
    WaitingForGame,
    Ready,
    Spawned,
    Failed,
}

/// Strong handle and publication state for the current World entry.
#[derive(Clone, Debug, Resource)]
pub(crate) struct WorldPlayerSpawnState {
    atlas: Option<Handle<TsxAtlasAsset>>,
    map_id: Option<String>,
    /// Party member the loaded atlas belongs to, so a switch re-requests the right sheet.
    member_id: Option<String>,
    sprite_path: Option<crate::scenario_path::ScenarioRelativePath>,
    /// Sub-tile position carried across a sprite swap, so switching does not snap to tile centre.
    pending_motion: Option<WorldPlayerMotion>,
    status: WorldPlayerSpawnStatus,
    failure: Option<WorldPlayerSpawnFailure>,
}

impl Default for WorldPlayerSpawnState {
    fn default() -> Self {
        Self {
            atlas: None,
            map_id: None,
            member_id: None,
            sprite_path: None,
            pending_motion: None,
            status: WorldPlayerSpawnStatus::Idle,
            failure: None,
        }
    }
}

impl WorldPlayerSpawnState {
    #[cfg(test)]
    pub(crate) const fn status(&self) -> WorldPlayerSpawnStatus {
        self.status
    }

    pub(crate) const fn failure(&self) -> Option<&WorldPlayerSpawnFailure> {
        self.failure.as_ref()
    }

    /// Not map-gated, and Ready also needs the loaded sheet to be the controlled member's.
    pub(crate) fn publication_status(
        &self,
        map_id: &str,
        controlled_member: &str,
    ) -> crate::world_publication::PublicationStatus {
        self.publication_from(
            self.is_spawned_for(map_id) && self.member_id.as_deref() == Some(controlled_member),
        )
    }

    pub(crate) fn asset_ids(&self) -> Vec<bevy::asset::UntypedAssetId> {
        self.atlas.iter().map(|h| h.id().untyped()).collect()
    }
}

impl WorldLayerState for WorldPlayerSpawnState {
    type Status = WorldPlayerSpawnStatus;
    type Failure = WorldPlayerSpawnFailure;
    const SPAWNED: Self::Status = WorldPlayerSpawnStatus::Spawned;
    const FAILED: Self::Status = WorldPlayerSpawnStatus::Failed;

    fn layer_map_id(&self) -> Option<&str> {
        self.map_id.as_deref()
    }

    fn layer_status(&self) -> Self::Status {
        self.status
    }

    fn layer_failure(&self) -> Option<&Self::Failure> {
        self.failure()
    }

    fn layer_status_and_failure_mut(&mut self) -> (&mut Self::Status, &mut Option<Self::Failure>) {
        (&mut self.status, &mut self.failure)
    }
}

#[cfg(test)]
impl crate::world_publication::PublicationFixture for WorldPlayerSpawnState {
    const FAILURE: &'static str = "game state has no current map for the World player";

    fn failure_reason() -> WorldPlayerSpawnFailure {
        WorldPlayerSpawnFailure::MissingCurrentMap
    }

    fn loading(map_id: &str) -> Self {
        Self {
            map_id: Some(map_id.to_owned()),
            member_id: Some("hero".to_owned()),
            status: WorldPlayerSpawnStatus::Loading,
            ..Self::default()
        }
    }

    fn spawned(map_id: &str) -> Self {
        Self {
            status: WorldPlayerSpawnStatus::Spawned,
            ..Self::loading(map_id)
        }
    }

    fn probe_status(&self, map_id: &str) -> crate::world_publication::PublicationStatus {
        self.publication_status(map_id, "hero")
    }
}

/// Stable failure classes that never expose a host filesystem path.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum WorldPlayerSpawnFailure {
    ManifestLoad,
    AtlasLoad,
    InvalidAtlas(String),
    MissingCurrentMap,
    NegativeTilePosition { x: i32, y: i32 },
    InvalidBaseFrame(String),
}

impl fmt::Display for WorldPlayerSpawnFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ManifestLoad => formatter.write_str("scenario manifest failed to load"),
            Self::AtlasLoad => formatter.write_str("protagonist TSX atlas failed to load"),
            Self::InvalidAtlas(cause) => {
                write!(formatter, "protagonist TSX atlas is invalid: {cause}")
            }
            Self::MissingCurrentMap => {
                formatter.write_str("game state has no current map for the World player")
            }
            Self::NegativeTilePosition { x, y } => {
                write!(
                    formatter,
                    "World player tile position [{x}, {y}] must be non-negative"
                )
            }
            Self::InvalidBaseFrame(cause) => {
                write!(formatter, "protagonist base frame is invalid: {cause}")
            }
        }
    }
}

impl Error for WorldPlayerSpawnFailure {}

fn begin_world_player_load(game: Option<Res<GameState>>, mut state: ResMut<WorldPlayerSpawnState>) {
    *state = WorldPlayerSpawnState {
        atlas: None,
        map_id: game
            .as_deref()
            .and_then(|game| game.map().current())
            .map(|map| map.as_str().to_owned()),
        member_id: None,
        sprite_path: None,
        pending_motion: None,
        status: WorldPlayerSpawnStatus::WaitingForManifest,
        failure: None,
    };
}

/// Requests the walk sheet belonging to whoever the player currently controls.
///
/// Ports `world_map_scene._update_player_sprite_if_changed`: the visible sprite follows
/// `controlled_member_id`, falling back to the manifest protagonist when that member ships no
/// sheet. A switch invalidates the loaded atlas, and [`spawn_world_player`] rebuilds the sprite.
#[expect(
    clippy::too_many_arguments,
    reason = "resolving the sheet spans the manifest, the package inventory, and the live party"
)]
fn request_world_player_atlas(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    scenario_root: Res<ScenarioRoot>,
    active_manifest: Res<ActiveManifestLoad>,
    manifests: Res<Assets<Manifest>>,
    inventory: Res<crate::scenario_inventory::ScenarioInventory>,
    game: Option<Res<GameState>>,
    players: Query<(Entity, &WorldPlayerMotion), With<WorldPlayer>>,
    mut state: ResMut<WorldPlayerSpawnState>,
) {
    if state.status == WorldPlayerSpawnStatus::Failed {
        return;
    }
    let controlled = game
        .as_deref()
        .map(|game| game.controlled_member_id().to_owned());
    if active_manifest.status() == ActiveManifestStatus::Failed {
        fail_spawn(&mut state, WorldPlayerSpawnFailure::ManifestLoad);
        return;
    }
    let Some(manifest) = active_manifest.manifest(&manifests) else {
        state.status = WorldPlayerSpawnStatus::WaitingForManifest;
        return;
    };
    let sprite = controlled
        .as_deref()
        .and_then(|member_id| {
            game.as_deref()
                .and_then(|game| inventory.party_sprite(game, member_id))
        })
        .unwrap_or(&manifest.protagonist.sprite);
    if state.atlas.is_some()
        && state.member_id == controlled
        && state.sprite_path.as_ref() == Some(sprite)
    {
        return;
    }

    // Only the initial request has no player to replace; a switch respawns one mid-walk, so its
    // pixel position is carried over rather than re-derived from the containing tile.
    for (entity, motion) in &players {
        commands.entity(entity).despawn();
        state.pending_motion = Some(*motion);
    }
    state.atlas = Some(asset_server.load(scenario_root.resolve(sprite)));
    state.sprite_path = Some(sprite.clone());
    state.member_id = controlled;
    state.status = WorldPlayerSpawnStatus::Loading;
    state.failure = None;
}

fn sync_world_player_map(
    mut commands: Commands,
    game: Option<Res<GameState>>,
    players: Query<Entity, With<WorldPlayer>>,
    mut state: ResMut<WorldPlayerSpawnState>,
) {
    let current = game
        .as_deref()
        .and_then(|game| game.map().current())
        .map(|map| map.as_str());
    if current == state.map_id.as_deref() {
        return;
    }
    for entity in &players {
        commands.entity(entity).despawn();
    }
    state.map_id = current.map(str::to_owned);
    state.status = if current.is_some() {
        WorldPlayerSpawnStatus::Loading
    } else {
        WorldPlayerSpawnStatus::WaitingForGame
    };
    state.failure = None;
}

fn spawn_world_player(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    atlases: Res<Assets<TsxAtlasAsset>>,
    game: Option<Res<GameState>>,
    existing_players: Query<Entity, With<WorldPlayer>>,
    mut state: ResMut<WorldPlayerSpawnState>,
) {
    if matches!(
        state.status,
        WorldPlayerSpawnStatus::Idle
            | WorldPlayerSpawnStatus::WaitingForManifest
            | WorldPlayerSpawnStatus::Spawned
            | WorldPlayerSpawnStatus::Failed
    ) {
        return;
    }
    if !existing_players.is_empty() {
        state.status = WorldPlayerSpawnStatus::Spawned;
        state.failure = None;
        return;
    }

    let Some(handle) = state.atlas.as_ref() else {
        return;
    };
    if crate::world_publication::asset_failed(&asset_server, handle.id()) {
        fail_spawn(&mut state, WorldPlayerSpawnFailure::AtlasLoad);
        return;
    }
    if !asset_server.is_loaded_with_dependencies(handle.id()) {
        state.status = WorldPlayerSpawnStatus::Loading;
        state.failure = None;
        return;
    }
    let Some(atlas) = atlases.get(handle) else {
        state.status = WorldPlayerSpawnStatus::Loading;
        state.failure = None;
        return;
    };
    let layout = match CardinalCharacterAtlas::from_tsx_metadata(atlas.metadata()) {
        Ok(layout) => layout,
        Err(error) => {
            fail_spawn(
                &mut state,
                WorldPlayerSpawnFailure::InvalidAtlas(error.to_string()),
            );
            return;
        }
    };

    let Some(game) = game else {
        state.status = WorldPlayerSpawnStatus::WaitingForGame;
        state.failure = None;
        return;
    };
    if game.map().current().is_none() {
        fail_spawn(&mut state, WorldPlayerSpawnFailure::MissingCurrentMap);
        return;
    }
    let tile = game.map().position();
    if tile.x < 0 || tile.y < 0 {
        fail_spawn(
            &mut state,
            WorldPlayerSpawnFailure::NegativeTilePosition {
                x: tile.x,
                y: tile.y,
            },
        );
        return;
    }
    let base_frame = layout.base_frame(game.map().facing());
    let sprite = match atlas.sprite_for_tile(base_frame.tile_id()) {
        Ok(sprite) => sprite,
        Err(error) => {
            fail_spawn(
                &mut state,
                WorldPlayerSpawnFailure::InvalidBaseFrame(error.to_string()),
            );
            return;
        }
    };
    let motion = state
        .pending_motion
        .unwrap_or_else(|| WorldPlayerMotion::from_tile(tile));
    let visual_y = -(motion.top_left().y + CHARACTER_SPRITE_SIZE / 2.0);
    let translation = motion.sprite_center_world(world_entity_y_z(visual_y, PLAYER_SORT_OFFSET));

    // Publish only after the atlas, image dependency, strict character profile, runtime map, selected
    // base frame, and world position have all succeeded.
    if state.status != WorldPlayerSpawnStatus::Ready {
        state.status = WorldPlayerSpawnStatus::Ready;
        state.failure = None;
        return;
    }
    let animation = WorldPlayerAnimation::new(layout, game.map().facing());
    commands.spawn((
        sprite,
        Transform::from_translation(translation),
        WorldPlayer,
        motion,
        CameraFollowTarget,
        animation,
    ));
    state.pending_motion = None;
    state.status = WorldPlayerSpawnStatus::Spawned;
    state.failure = None;
}

fn update_world_player_rendering(
    game: Option<Res<GameState>>,
    collision: Option<Res<WorldCollision>>,
    mut players: Query<(&mut Transform, Option<&WorldPlayerMotion>), With<WorldPlayer>>,
) {
    let map = game.as_deref().map(GameState::map);
    let occupancy =
        map.and_then(|map| collision.as_deref()?.occupancy_for(map.current()?.as_str()));
    let on_bridge = map.is_some_and(|map| map.on_bridge());
    for (mut transform, motion) in &mut players {
        let normal_z = world_entity_y_z(transform.translation.y, PLAYER_SORT_OFFSET);
        let z = match (occupancy, motion, on_bridge) {
            (Some(map), Some(motion), true) => map
                .bridge_at(motion.collision_center())
                .map_or(normal_z, |deck| world_entity_y_z(-deck.sort_y(), 0.5)),
            (Some(map), Some(motion), false) => {
                let feet = motion.collision_center();
                if let Some(deck) = map.bridge_landing_at(feet) {
                    // On a landing the feet are level with the deck: the sprite draws over it.
                    normal_z.max(world_entity_y_z(-deck.sort_y(), 0.5))
                } else {
                    // Beneath a deck the whole sprite stays behind it until the frame clears.
                    let top_left = motion.top_left();
                    let bounds =
                        Rect::from_corners(top_left, top_left + Vec2::splat(CHARACTER_SPRITE_SIZE));
                    map.bridge_over(bounds, feet).map_or(normal_z, |deck| {
                        normal_z.min(world_entity_y_z(-deck.sort_y(), -0.5))
                    })
                }
            }
            _ => normal_z,
        };
        if transform.translation.z != z {
            transform.translation.z = z;
        }
    }
}

fn fail_spawn(state: &mut WorldPlayerSpawnState, failure: WorldPlayerSpawnFailure) {
    state.fail(failure);
}

fn cleanup_world_player(
    mut commands: Commands,
    players: Query<Entity, With<WorldPlayer>>,
    mut state: ResMut<WorldPlayerSpawnState>,
) {
    for entity in &players {
        commands.entity(entity).despawn();
    }
    *state = WorldPlayerSpawnState::default();
}

#[cfg(test)]
mod tests {
    use crate::runtime_member::test_class;
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
        thread,
        time::Duration,
    };

    use bevy::{
        asset::{AssetApp, AssetMetaCheck, AssetPlugin},
        ecs::system::RunSystemOnce,
        image::{CompressedImageFormats, ImageLoader, ImagePlugin, TextureAtlas},
        state::app::StatesPlugin,
    };

    use super::*;
    use crate::{
        game_state::GameState,
        new_game::{NewGameScenario, build_new_game_state},
        runtime_map::RuntimeMapId,
        scenario_balance::BalanceData,
        scenario_manifest::Manifest,
        scenario_manifest_asset::ScenarioManifestAssetPlugin,
        scenario_party::PartyCatalog,
        scenario_spatial::{CardinalDirection, Position},
        scenario_yaml,
        tsx_atlas_asset::TsxAtlasAssetPlugin,
    };

    const REPOSITORY_ASSET_BASE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
    const ARIC_PNG: &[u8] = include_bytes!(scenario_file!("media/sprites/party/01_aric_walk.png"));
    const ARIC_TSX: &str = include_str!(scenario_file!("media/sprites/party/01_aric_walk.tsx"));
    static NEXT_PACKAGE: AtomicU64 = AtomicU64::new(0);

    struct TestAssetBase {
        root: PathBuf,
    }

    impl TestAssetBase {
        fn empty(package_key: &str) -> Self {
            let root = std::env::temp_dir().join(format!(
                "rpg-s1-world-player-{}-{}",
                std::process::id(),
                NEXT_PACKAGE.fetch_add(1, Ordering::Relaxed)
            ));
            let package = root.join("scenarios").join(package_key);
            fs::create_dir_all(&package).unwrap();
            fs::write(
                package.join("manifest.yaml"),
                include_str!("../../../tests/fixtures/rusted-kingdoms-manifest-complete.yaml"),
            )
            .unwrap();
            Self { root }
        }

        fn invalid_aric(package_key: &str) -> Self {
            let base = Self::empty(package_key);
            let party = base
                .root
                .join("scenarios")
                .join(package_key)
                .join("media/sprites/party");
            fs::create_dir_all(&party).unwrap();
            let invalid = ARIC_TSX
                .replace("tilecount=\"36\"", "tilecount=\"45\"")
                .replace("height=\"256\"", "height=\"320\"");
            fs::write(party.join("01_aric_walk.tsx"), invalid).unwrap();
            fs::write(party.join("01_aric_walk.png"), ARIC_PNG).unwrap();
            base
        }
    }

    impl Drop for TestAssetBase {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    fn manifest() -> Manifest {
        scenario_yaml::from_str(include_str!(
            "../../../tests/fixtures/rusted-kingdoms-manifest-complete.yaml"
        ))
        .unwrap()
    }

    fn party() -> PartyCatalog {
        let fixture = include_str!("../../../tests/fixtures/party-catalog-shapes.yaml")
            .replacen("id: ember", "id: aric", 1)
            .replacen("class: vanguard", "class: hero", 1);
        scenario_yaml::from_str(&fixture).unwrap()
    }

    fn balance() -> BalanceData {
        scenario_yaml::from_str(include_str!(
            "../../../tests/fixtures/balance-complete.yaml"
        ))
        .unwrap()
    }

    fn new_game() -> GameState {
        let manifest = manifest();
        let party = party();
        let balance = balance();
        build_new_game_state(
            NewGameScenario {
                manifest: &manifest,
                party: &party,
                balance: &balance,
                protagonist_class: &test_class(&manifest.protagonist.class),
            },
            Duration::ZERO,
        )
        .unwrap()
    }

    fn world_app(asset_base: &Path, root: ScenarioRoot, game: Option<GameState>) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(StatesPlugin)
            .add_plugins(AssetPlugin {
                file_path: asset_base.to_string_lossy().into_owned(),
                meta_check: AssetMetaCheck::Never,
                ..default()
            })
            .add_plugins(ImagePlugin::default_nearest())
            .register_asset_loader(ImageLoader::new(CompressedImageFormats::empty()))
            .insert_resource(crate::scenario_inventory::ScenarioInventory::discover(
                asset_base, &root,
            ))
            .insert_resource(root)
            .add_plugins(ScenarioManifestAssetPlugin)
            .add_plugins(TsxAtlasAssetPlugin)
            .insert_state(AppState::World)
            .add_plugins(WorldPlayerPlugin);
        if let Some(game) = game {
            app.insert_resource(game);
        }
        app
    }

    fn player_count(app: &mut App) -> usize {
        app.world_mut()
            .query_filtered::<Entity, With<WorldPlayer>>()
            .iter(app.world())
            .count()
    }

    fn wait_for_status(app: &mut App, expected: WorldPlayerSpawnStatus) {
        for _ in 0..5_000 {
            app.update();
            if app.world().resource::<WorldPlayerSpawnState>().status() == expected {
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
        let state = app.world().resource::<WorldPlayerSpawnState>();
        panic!(
            "World player did not reach {expected:?}: status={:?}, failure={:?}",
            state.status(),
            state.failure()
        );
    }

    fn one_player(app: &mut App) -> (Entity, Transform, usize) {
        let world = app.world_mut();
        let (entity, transform, atlas) = world
            .query_filtered::<(Entity, &Transform, &Sprite), With<WorldPlayer>>()
            .single(world)
            .expect("one World player");
        let atlas_index = atlas
            .texture_atlas
            .as_ref()
            .map(|atlas: &TextureAtlas| atlas.index)
            .expect("protagonist sprite should select an atlas frame");
        (entity, *transform, atlas_index)
    }

    #[test]
    fn moving_player_depth_tracks_collision_centre_without_changing_world_xy() {
        let mut app = App::new();
        let player = app
            .world_mut()
            .spawn((
                Transform::from_xyz(80.0, -48.0, 777.0),
                Sprite::default(),
                WorldPlayer,
            ))
            .id();

        app.world_mut()
            .run_system_once(update_world_player_rendering)
            .unwrap();
        let first = *app.world().entity(player).get::<Transform>().unwrap();
        assert_eq!(first.translation, Vec3::new(80.0, -48.0, 10.066));

        app.world_mut()
            .entity_mut(player)
            .get_mut::<Transform>()
            .unwrap()
            .translation
            .y = -240.0;
        app.world_mut()
            .run_system_once(update_world_player_rendering)
            .unwrap();
        let second = app.world().entity(player).get::<Transform>().unwrap();
        assert_eq!(second.translation, Vec3::new(80.0, -240.0, 10.258));
        assert!(second.translation.z > first.translation.z);
    }

    #[test]
    fn bridge_sorts_the_floor_sprite_behind_the_deck_until_its_frame_clears() {
        use crate::{
            scenario_path::ScenarioRelativePath,
            scenario_spatial::collision_occupancy::CollisionOccupancy,
            tmx_header::parse_tmx_map_document,
        };

        let xml = r#"<map orientation="orthogonal" width="5" height="5" tilewidth="32" tileheight="32">
            <group id="1" name="Game Logic">
                <layer id="2" name="Collision" width="5" height="5">
                    <data encoding="csv">0,0,0,0,0,
                    0,0,0,0,0,
                    0,0,0,0,0,
                    0,0,0,0,0,
                    0,0,0,0,0</data>
                </layer>
                <objectgroup id="3" name="Bridges">
                    <object id="1" x="32" y="32" width="96" height="32"/>
                </objectgroup>
            </group>
        </map>"#;
        let path = ScenarioRelativePath::try_from("media/maps/bridge-test.tmx").unwrap();
        let document = parse_tmx_map_document(xml, &path).unwrap();
        let occupancy = CollisionOccupancy::from_tmx_document(&document).unwrap();
        let mut app = App::new();
        app.insert_resource(crate::save_data::tests::fixture_game())
            .insert_resource(WorldCollision::loaded_for(
                "zone_01_starting_forest",
                occupancy,
            ));
        let deck = Position::new(2, 1);
        let player = app
            .world_mut()
            .spawn((
                WorldPlayer,
                Transform::default(),
                Sprite::default(),
                WorldPlayerMotion::from_tile(deck),
            ))
            .id();

        let deck_z = world_entity_y_z(-64.0, 0.0);
        for (feet_y, on_bridge, expected_z) in [
            (48.0, false, world_entity_y_z(-48.0, 0.0)),
            (48.0, true, deck_z + 0.0005),
            (80.0, false, deck_z - 0.0005),
            (144.0, false, world_entity_y_z(-144.0, 0.0)),
        ] {
            let mut motion = WorldPlayerMotion::from_tile(deck);
            let offset = feet_y - motion.collision_center().y;
            motion.set_top_left(motion.top_left() + Vec2::Y * offset);
            let world = app.world_mut();
            world
                .resource_mut::<GameState>()
                .map_mut()
                .set_walk_position(motion.tile_position(), on_bridge);
            world.entity_mut(player).insert((
                motion,
                Transform::from_translation(motion.sprite_center_world(0.0)),
            ));
            world
                .run_system_once(update_world_player_rendering)
                .unwrap();
            let transform = world.entity(player).get::<Transform>().unwrap();
            assert!((transform.translation.z - expected_z).abs() < 0.00001);
        }

        // Approaching from the west landing, the toes over the deck's first tile stay in front.
        let landing = WorldPlayerMotion::from_tile(Position::new(0, 1));
        let world = app.world_mut();
        world
            .resource_mut::<GameState>()
            .map_mut()
            .set_walk_position(landing.tile_position(), false);
        let center = landing.sprite_center_world(0.0);
        world
            .entity_mut(player)
            .insert((landing, Transform::from_translation(center)));
        world
            .run_system_once(update_world_player_rendering)
            .unwrap();
        let transform = world.entity(player).get::<Transform>().unwrap();
        assert!((transform.translation.z - (deck_z + 0.0005)).abs() < 0.00001);
    }

    #[test]
    fn idle_player_depth_pass_does_not_mark_transform_changed() {
        let mut app = App::new();
        app.add_systems(Update, update_world_player_rendering);
        let player = app
            .world_mut()
            .spawn((
                Transform::from_xyz(80.0, -48.0, 0.0),
                Sprite::default(),
                WorldPlayer,
            ))
            .id();
        app.update();
        let settled = app
            .world()
            .entity(player)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        assert_eq!(settled, 10.066);

        let mut transforms = app
            .world_mut()
            .query_filtered::<Ref<Transform>, With<WorldPlayer>>();
        for _ in 0..3 {
            let before = app.world().read_change_tick();
            app.update();
            let now = app.world().read_change_tick();
            let changed = transforms
                .iter(app.world())
                .filter(|transform| transform.last_changed().is_newer_than(before, now))
                .count();
            assert_eq!(
                changed, 0,
                "idle frame marked {changed} player Transforms changed"
            );
        }
        assert_eq!(
            app.world()
                .entity(player)
                .get::<Transform>()
                .unwrap()
                .translation
                .z,
            settled
        );
    }

    #[test]
    fn defers_then_spawns_exact_new_game_position_and_down_base_frame_once() {
        let mut app = world_app(
            Path::new(REPOSITORY_ASSET_BASE),
            ScenarioRoot::default(),
            Some(new_game()),
        );

        app.update();
        assert_eq!(player_count(&mut app), 0);
        assert_ne!(
            app.world().resource::<WorldPlayerSpawnState>().status(),
            WorldPlayerSpawnStatus::Spawned
        );
        wait_for_status(&mut app, WorldPlayerSpawnStatus::Spawned);

        let (entity, transform, atlas_index) = one_player(&mut app);
        assert_eq!(transform.translation, Vec3::new(464.0, -158.0, 10.176));
        assert_eq!(atlas_index, 18);
        assert_eq!(player_count(&mut app), 1);
        assert_eq!(
            app.world_mut()
                .query_filtered::<(), (With<WorldPlayer>, With<CameraFollowTarget>)>()
                .iter(app.world())
                .count(),
            1
        );
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(one_player(&mut app).0, entity);
        assert_eq!(player_count(&mut app), 1);
    }

    /// Currently requested walk sheet, as a package-relative string.
    fn requested_sprite(app: &App) -> String {
        app.world()
            .resource::<WorldPlayerSpawnState>()
            .atlas
            .as_ref()
            .and_then(|handle| handle.path())
            .map(ToString::to_string)
            .expect("a walk sheet should be requested")
    }

    #[test]
    fn sprite_variants_reload_the_same_member_without_moving_or_turning() {
        let mut app = world_app(
            Path::new(REPOSITORY_ASSET_BASE),
            ScenarioRoot::default(),
            Some(new_game()),
        );
        wait_for_status(&mut app, WorldPlayerSpawnStatus::Spawned);
        let before = one_player(&mut app).1.translation;
        let original_motion = app
            .world_mut()
            .query::<&WorldPlayerMotion>()
            .single(app.world())
            .unwrap()
            .top_left();
        for (choice, expected) in [
            (Some("classic"), "01_aric_classic_walk.tsx"),
            (Some("traveler"), "01_aric_traveler_walk.tsx"),
            (Some("retired_style"), "01_aric_armored_walk.tsx"),
            (None, "01_aric_armored_walk.tsx"),
        ] {
            app.world_mut()
                .resource_mut::<GameState>()
                .set_protagonist_sprite_variant(choice.map(str::to_owned))
                .unwrap();
            app.update();
            wait_for_status(&mut app, WorldPlayerSpawnStatus::Spawned);
            assert!(requested_sprite(&app).ends_with(expected));
            assert_eq!(one_player(&mut app).1.translation, before);
            assert_eq!(one_player(&mut app).2, 18);
            assert_eq!(player_count(&mut app), 1);
            assert_eq!(
                app.world_mut()
                    .query::<&WorldPlayerMotion>()
                    .single(app.world())
                    .unwrap()
                    .top_left(),
                original_motion
            );
        }
    }

    #[test]
    fn switching_the_controlled_member_reskins_the_player_without_moving_it() {
        let mut app = world_app(
            Path::new(REPOSITORY_ASSET_BASE),
            ScenarioRoot::default(),
            Some(new_game()),
        );
        wait_for_status(&mut app, WorldPlayerSpawnStatus::Spawned);
        let (_, before, _) = one_player(&mut app);
        assert!(requested_sprite(&app).ends_with("01_aric_armored_walk.tsx"));

        let shipped: PartyCatalog = scenario_yaml::from_str(
            &fs::read_to_string(
                Path::new(REPOSITORY_ASSET_BASE).join(scenario_asset!("data/party.yaml")),
            )
            .unwrap(),
        )
        .unwrap();
        let elise = shipped
            .party
            .iter()
            .find(|member| member.data().id == "elise")
            .expect("the shipped party has elise");
        let balance = balance();
        {
            let mut game = app.world_mut().resource_mut::<GameState>();
            game.party_mut()
                .try_add(
                    crate::runtime_member::RuntimeMember::try_from_catalog(
                        elise,
                        &test_class("cleric"),
                        &balance.progression,
                    )
                    .unwrap(),
                )
                .unwrap();
            game.set_controlled_member("elise").unwrap();
        }

        for _ in 0..5_000 {
            app.update();
            if requested_sprite(&app).ends_with("02_elise_walk.tsx")
                && app.world().resource::<WorldPlayerSpawnState>().status()
                    == WorldPlayerSpawnStatus::Spawned
            {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }

        assert!(requested_sprite(&app).ends_with("02_elise_walk.tsx"));
        assert_eq!(player_count(&mut app), 1);
        // The swap respawns the sprite, so the carried pixel position is what keeps it in place.
        assert_eq!(one_player(&mut app).1.translation, before.translation);
    }

    #[test]
    fn consumes_current_non_ardel_position_and_facing_without_hardcoding_the_map() {
        let mut game = new_game();
        game.map_mut().move_to(
            RuntimeMapId::try_new("invented_keep").unwrap(),
            Position::new(3, 7),
            CardinalDirection::Left,
        );
        let mut app = world_app(
            Path::new(REPOSITORY_ASSET_BASE),
            ScenarioRoot::default(),
            Some(game),
        );

        wait_for_status(&mut app, WorldPlayerSpawnStatus::Spawned);

        let (_, transform, atlas_index) = one_player(&mut app);
        assert_eq!(transform.translation, Vec3::new(112.0, -222.0, 10.24));
        assert_eq!(atlas_index, 9);
    }

    #[test]
    fn loaded_atlas_waits_safely_for_a_game_then_recovers() {
        let mut app = world_app(
            Path::new(REPOSITORY_ASSET_BASE),
            ScenarioRoot::default(),
            None,
        );

        wait_for_status(&mut app, WorldPlayerSpawnStatus::WaitingForGame);
        assert_eq!(player_count(&mut app), 0);
        app.insert_resource(new_game());
        wait_for_status(&mut app, WorldPlayerSpawnStatus::Spawned);
        assert_eq!(player_count(&mut app), 1);
    }

    #[test]
    fn missing_or_invalid_protagonist_assets_fail_without_a_partial_sprite() {
        let missing = TestAssetBase::empty("missing");
        let mut missing_app = world_app(
            &missing.root,
            ScenarioRoot::try_for_package_key("missing").unwrap(),
            Some(new_game()),
        );
        wait_for_status(&mut missing_app, WorldPlayerSpawnStatus::Failed);
        assert_eq!(
            missing_app
                .world()
                .resource::<WorldPlayerSpawnState>()
                .failure(),
            Some(&WorldPlayerSpawnFailure::AtlasLoad)
        );
        assert_eq!(player_count(&mut missing_app), 0);

        let invalid = TestAssetBase::invalid_aric("invalid");
        let mut invalid_app = world_app(
            &invalid.root,
            ScenarioRoot::try_for_package_key("invalid").unwrap(),
            Some(new_game()),
        );
        wait_for_status(&mut invalid_app, WorldPlayerSpawnStatus::Failed);
        let failure = invalid_app
            .world()
            .resource::<WorldPlayerSpawnState>()
            .failure()
            .expect("invalid atlas failure");
        assert!(failure.to_string().contains("tile count must be 36"));
        assert_eq!(player_count(&mut invalid_app), 0);
    }

    #[test]
    fn leaving_world_despawns_the_player_and_resets_its_load_state() {
        let mut app = world_app(
            Path::new(REPOSITORY_ASSET_BASE),
            ScenarioRoot::default(),
            Some(new_game()),
        );
        wait_for_status(&mut app, WorldPlayerSpawnStatus::Spawned);
        assert_eq!(player_count(&mut app), 1);

        app.world_mut()
            .resource_mut::<NextState<AppState>>()
            .set(AppState::Title);
        app.update();
        app.update();

        assert_eq!(player_count(&mut app), 0);
        let state = app.world().resource::<WorldPlayerSpawnState>();
        assert_eq!(state.status(), WorldPlayerSpawnStatus::Idle);
        assert!(state.failure().is_none());
    }
}
