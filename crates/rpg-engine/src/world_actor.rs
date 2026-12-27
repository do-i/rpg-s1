//! Source-authored World NPC loading, presence, occupancy, animation, and bounded wandering.

use bevy::{ecs::schedule::ApplyDeferred, prelude::*};

use crate::{
    app_state::AppState,
    game_state::GameState,
    gameplay_rng::GameplayRng,
    scenario_inventory::ScenarioInventory,
    scenario_map::{
        MapMetadata, NpcAnimationMode, NpcMetadata, OptionalMapMetadata, optional_map_metadata,
    },
    scenario_root::ScenarioRoot,
    scenario_spatial::{
        CardinalDirection, Position,
        collision_occupancy::CollisionOccupancy,
        world_collision::{WorldCollision, character_collision_rect},
    },
    tile_coordinates::TILE_SIZE,
    tmx_ground_asset::world_entity_y_z,
    tsx_atlas_asset::TsxAtlasAsset,
    world_player::{CHARACTER_SPRITE_SIZE, CharacterCollisionRect, WorldPlayerMotion},
    world_publication::WorldLayerState,
};

const SPRITE_HALF_HEIGHT: f32 = 32.0;
const BASE_FRAME_SECONDS: f32 = 0.15;
const WANDER_PIXELS_PER_SECOND: f32 = 60.0;
const WANDER_PAUSE_MIN: f32 = 1.0;
const WANDER_PAUSE_SPAN: f32 = 2.5;

/// An NPC's cast shadow, in pixels from the 64px sprite's centre: a flat oval from just between
/// the feet up and to the right, ending near the elbow, so it shows past the body.
const NPC_SHADOW_START: Vec2 = Vec2::new(-2.0, -30.0);
const NPC_SHADOW_TIP: Vec2 = Vec2::new(16.0, -12.0);
const NPC_SHADOW_WIDTH: f32 = 18.0;
const NPC_SHADOW_OPACITY: f32 = 0.45;

pub(crate) struct WorldActorPlugin;

impl Plugin for WorldActorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldActorState>()
            .add_systems(OnEnter(AppState::World), reset_world_actors)
            .add_systems(
                Update,
                (
                    sync_world_actor_request,
                    ApplyDeferred,
                    drive_world_actor_load,
                )
                    .chain()
                    .in_set(crate::world_publication::WorldPublicationSet::Load)
                    .run_if(in_state(AppState::World)),
            )
            .add_systems(
                Update,
                update_world_npcs
                    .run_if(in_state(AppState::World))
                    .run_if(crate::world_transition::transition_settled)
                    // NPC wandering draws from the gameplay RNG, so it holds for the contact beat
                    // and the beat length cannot change how many draws precede a battle.
                    .run_if(crate::world_encounter::contact_beat_inactive)
                    .after(crate::world_publication::WorldPublicationSet::Barrier),
            )
            .add_systems(OnExit(AppState::World), cleanup_world_actors);
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum WorldActorStatus {
    #[default]
    Idle,
    LoadingMetadata,
    LoadingSprites,
    Spawned,
    Failed,
}

#[derive(Clone, Debug, Default, Resource)]
pub(crate) struct WorldActorState {
    map_id: Option<String>,
    flags: Vec<String>,
    metadata: Option<Handle<MapMetadata>>,
    sprites: Vec<(String, Handle<TsxAtlasAsset>)>,
    status: WorldActorStatus,
    failure: Option<String>,
}

impl WorldLayerState for WorldActorState {
    type Status = WorldActorStatus;
    type Failure = String;
    const SPAWNED: Self::Status = WorldActorStatus::Spawned;
    const FAILED: Self::Status = WorldActorStatus::Failed;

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

impl WorldActorState {
    pub(crate) fn publication_status(
        &self,
        map_id: &str,
    ) -> crate::world_publication::PublicationStatus {
        self.map_gated_publication(map_id)
    }

    /// Read the current map's published metadata; a genuinely absent YAML is empty.
    pub(crate) fn current_metadata<'a>(
        &self,
        map_id: &str,
        server: &AssetServer,
        assets: &'a Assets<MapMetadata>,
    ) -> Option<&'a MapMetadata> {
        if self.map_id.as_deref() != Some(map_id) {
            return None;
        }
        match optional_map_metadata(server, assets, self.metadata.as_ref()?) {
            OptionalMapMetadata::Ready(metadata) => Some(metadata),
            _ => None,
        }
    }

    pub(crate) fn asset_ids(&self) -> Vec<bevy::asset::UntypedAssetId> {
        self.metadata
            .iter()
            .map(|h| h.id().untyped())
            .chain(self.sprites.iter().map(|(_, h)| h.id().untyped()))
            .collect()
    }
}

#[cfg(test)]
impl crate::world_publication::PublicationFixture for WorldActorState {
    const FAILURE: &'static str = "NPC metadata path is invalid";

    fn failure_reason() -> String {
        Self::FAILURE.to_owned()
    }

    fn loading(map_id: &str) -> Self {
        Self {
            map_id: Some(map_id.to_owned()),
            status: WorldActorStatus::LoadingMetadata,
            ..Self::default()
        }
    }

    fn spawned(map_id: &str) -> Self {
        Self {
            status: WorldActorStatus::Spawned,
            ..Self::loading(map_id)
        }
    }

    fn probe_status(&self, map_id: &str) -> crate::world_publication::PublicationStatus {
        self.publication_status(map_id)
    }
}

/// One live, present NPC. Tile occupancy is authoritative for grid interaction and collision.
///
/// NPC sprites sit on the authored tile corner (`top_left = tile * TILE_SIZE`, no collision
/// centring). The player and enemies instead centre their collision box on the tile (see
/// `character_top_left`), so an NPC's collision box (`top_left + (22, 41)`, 20x18) lands about
/// one tile south-east of its authored tile.
///
/// - `origin` is the authored anchor tile (`npc.position` from the map YAML). It is fixed after
///   spawn, and wander target selection re-centres on it (see `pick_wander_target`).
/// - `position` is the tile the collision box occupies, `tile_from_top_left(top_left)`, recomputed
///   at spawn and after every wander step so both call sites agree. For an unmoved NPC it is
///   `origin + (1, 1)`, not the authored tile.
#[derive(Component, Debug)]
pub(crate) struct WorldNpc {
    map_id: String,
    name: String,
    dialogue_id: String,
    origin: Position,
    position: Position,
    top_left: Vec2,
    facing: CardinalDirection,
    default_facing: CardinalDirection,
    mode: NpcAnimationMode,
    speed: f32,
    range: i32,
    interaction_range: f32,
    frame: u32,
    frame_elapsed: f32,
    wander_pause: f32,
    wander_target: Option<Vec2>,
}

impl WorldNpc {
    pub(crate) fn map_id(&self) -> &str {
        &self.map_id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn dialogue_id(&self) -> &str {
        &self.dialogue_id
    }

    pub(crate) const fn tile_position(&self) -> Position {
        self.position
    }

    /// The pixel position used for interaction facing/range checks. Since
    /// `top_left` already stores that same uncentered origin (see the type doc), this is just
    /// `top_left` — no compensating offset needed.
    pub(crate) fn source_pixel_position(&self) -> Vec2 {
        self.top_left
    }

    pub(crate) fn interaction_range_pixels(&self) -> f32 {
        self.interaction_range * TILE_SIZE as f32
    }

    pub(crate) fn collision_rect(&self) -> CharacterCollisionRect {
        crate::scenario_spatial::world_collision::character_collision_rect(self.top_left)
    }
}

fn reset_world_actors(mut state: ResMut<WorldActorState>) {
    *state = WorldActorState::default();
}

/// Compares the active flags with the remembered copy without allocating.
fn flags_match(game: Option<&GameState>, remembered: &[String]) -> bool {
    match game {
        Some(game) => game
            .flags()
            .iter()
            .eq(remembered.iter().map(String::as_str)),
        None => remembered.is_empty(),
    }
}

fn sync_world_actor_request(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    scenario_root: Res<ScenarioRoot>,
    inventory: Res<ScenarioInventory>,
    game: Option<Res<GameState>>,
    actors: Query<Entity, With<WorldNpc>>,
    mut state: ResMut<WorldActorState>,
) {
    let current = game
        .as_deref()
        .and_then(|game| game.map().current())
        .map(|map| map.as_str());
    if current == state.map_id.as_deref() && flags_match(game.as_deref(), &state.flags) {
        return;
    }
    let flags = game
        .as_deref()
        .map(|game| game.flags().iter().map(str::to_owned).collect::<Vec<_>>())
        .unwrap_or_default();

    for entity in &actors {
        commands.entity(entity).despawn();
    }
    *state = WorldActorState::default();
    let Some(map_id) = current else {
        return;
    };
    state.map_id = Some(map_id.to_owned());
    // Remembered before any early return so a failed request is not retried every frame.
    state.flags = flags;
    let Some(logical) = inventory.map_metadata_path(map_id) else {
        state.fail("NPC metadata path is invalid");
        return;
    };
    state.metadata = Some(asset_server.load(scenario_root.resolve(&logical)));
    state.status = WorldActorStatus::LoadingMetadata;
}

#[expect(
    clippy::too_many_arguments,
    reason = "transactional NPC publication needs each independently loaded Bevy asset resource"
)]
fn drive_world_actor_load(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    metadata_assets: Res<Assets<MapMetadata>>,
    atlas_assets: Res<Assets<TsxAtlasAsset>>,
    scenario_root: Res<ScenarioRoot>,
    game: Option<ResMut<GameState>>,
    actors: Query<(), With<WorldNpc>>,
    mut state: ResMut<WorldActorState>,
    mut images: ResMut<Assets<Image>>,
    mut shadow: Local<Option<Handle<Image>>>,
) {
    if matches!(
        state.status,
        WorldActorStatus::Idle | WorldActorStatus::Spawned | WorldActorStatus::Failed
    ) {
        return;
    }
    let Some(metadata_handle) = state.metadata.as_ref() else {
        state.fail("NPC metadata handle is missing");
        return;
    };
    let metadata = match optional_map_metadata(&asset_server, &metadata_assets, metadata_handle) {
        OptionalMapMetadata::Ready(metadata) => metadata,
        OptionalMapMetadata::Loading => return,
        OptionalMapMetadata::Failed => {
            state.fail("NPC metadata failed to load");
            return;
        }
    };
    let Some(mut game) = game else {
        return;
    };
    let Some(map_id) = state.map_id.as_deref() else {
        return;
    };
    if metadata.effective_id(map_id) != map_id {
        state.fail("NPC metadata id does not match the destination");
        return;
    }
    let present = present_npcs(metadata, game.flags());

    if state.status == WorldActorStatus::LoadingMetadata {
        state.sprites = present
            .iter()
            .filter_map(|npc| {
                npc.sprite.as_ref().map(|sprite| {
                    (
                        npc.id.clone(),
                        asset_server.load(scenario_root.resolve(sprite)),
                    )
                })
            })
            .collect();
        state.status = WorldActorStatus::LoadingSprites;
        return;
    }
    if state
        .sprites
        .iter()
        .any(|(_, handle)| crate::world_publication::asset_failed(&asset_server, handle.id()))
    {
        state.fail("NPC sprite or image dependency failed to load");
        return;
    }
    if state
        .sprites
        .iter()
        .any(|(_, handle)| !asset_server.is_loaded_with_dependencies(handle.id()))
    {
        return;
    }
    if !actors.is_empty() {
        state.status = WorldActorStatus::Spawned;
        return;
    }

    if metadata.dismiss_companions {
        game.dismiss_companions();
    }
    for npc in present {
        let sprite = state
            .sprites
            .iter()
            .find(|(id, _)| id == &npc.id)
            .and_then(|(_, handle)| atlas_assets.get(handle))
            .and_then(|atlas| {
                atlas
                    .sprite_for_tile(direction_frame(npc.default_facing, 0))
                    .ok()
            })
            .unwrap_or_else(|| {
                Sprite::from_color(
                    Color::srgb(0.31, 0.63, 0.86),
                    Vec2::splat((2 * TILE_SIZE) as f32),
                )
            });
        let top_left = npc_top_left(npc);
        let center = top_left + Vec2::splat(CHARACTER_SPRITE_SIZE / 2.0);
        let actor = WorldNpc {
            map_id: map_id.to_owned(),
            name: npc.name.clone(),
            dialogue_id: npc.effective_dialogue_id().to_owned(),
            origin: npc.position,
            position: tile_from_top_left(top_left),
            top_left,
            facing: npc.default_facing,
            default_facing: npc.default_facing,
            mode: npc.animation.mode,
            speed: npc.animation.speed.get() as f32,
            range: i32::try_from(npc.animation.range.get()).unwrap_or(i32::MAX),
            interaction_range: npc.interaction_range.get() as f32,
            frame: 0,
            frame_elapsed: 0.0,
            wander_pause: random_pause(game.rng_mut()),
            wander_target: None,
        };
        commands.spawn((
            sprite,
            Transform::from_translation(Vec3::new(
                center.x,
                -center.y,
                world_entity_y_z(-center.y, SPRITE_HALF_HEIGHT),
            )),
            actor,
            children![crate::blob_shadow::cast_oval_shadow(
                crate::blob_shadow::shared_solid_handle(&mut images, &mut shadow),
                NPC_SHADOW_START,
                NPC_SHADOW_TIP,
                NPC_SHADOW_WIDTH,
                NPC_SHADOW_OPACITY,
            )],
        ));
    }
    state.status = WorldActorStatus::Spawned;
}

/// Where an authored NPC's sprite starts: its tile corner plus its optional pixel offset.
fn npc_top_left(npc: &NpcMetadata) -> Vec2 {
    character_top_left(npc.position)
        + Vec2::new(npc.pixel_offset.x as f32, npc.pixel_offset.y as f32)
}

/// Filters a map's authored NPCs to the ones the given flag state would spawn.
///
/// `pub(crate)` so [`crate::scenario_map_sweep`] can headlessly replay the exact production
/// spawn-set derivation across several flag states, instead of duplicating this filter.
pub(crate) fn present_npcs<'a>(
    metadata: &'a MapMetadata,
    flags: &crate::runtime_flags::RuntimeFlags,
) -> Vec<&'a NpcMetadata> {
    metadata
        .npcs
        .iter()
        .filter(|npc| flags.satisfies(&npc.present))
        .collect()
}

fn update_world_npcs(
    time: Res<Time>,
    collision: Option<Res<WorldCollision>>,
    game: Option<ResMut<GameState>>,
    players: Query<&WorldPlayerMotion>,
    mut actors: Query<(Entity, &mut WorldNpc, &mut Sprite, &mut Transform)>,
    mut snapshot: Local<Vec<(Entity, CharacterCollisionRect)>>,
    mut timings: Option<ResMut<crate::frame_timing::FrameTimings>>,
) {
    let _measurement = timings
        .as_deref_mut()
        .map(|timings| timings.measure("world.npcs"));
    let Some(mut game) = game else {
        return;
    };
    let Some(collision) = collision.as_deref() else {
        return;
    };
    let player_tile = game.map().position();
    let player_facing = game.map().facing();
    let Some(map_id) = game.map().current().map(|map| map.as_str()) else {
        return;
    };
    let Some(collision) = collision.occupancy_for(map_id) else {
        return;
    };
    let player_motion = players
        .single()
        .copied()
        .unwrap_or_else(|_| WorldPlayerMotion::from_tile(player_tile));
    let player_rect = player_motion.collision_rect();
    snapshot.clear();
    snapshot.extend(
        actors
            .iter()
            .map(|(entity, actor, _, _)| (entity, actor.collision_rect())),
    );
    let delta = time.delta_secs();

    for (entity, mut actor, mut sprite, mut transform) in &mut actors {
        let notices_player = notices_player(
            actor.top_left,
            actor.facing,
            player_motion.top_left(),
            player_facing,
            actor.interaction_range * TILE_SIZE as f32,
        );
        if notices_player {
            actor.facing = direction_toward(actor.top_left, player_motion.top_left());
            actor.frame = 0;
            actor.wander_target = None;
            actor.wander_pause = random_pause(game.rng_mut());
        } else {
            match actor.mode {
                NpcAnimationMode::Still => {
                    actor.facing = actor.default_facing;
                    actor.frame = 0;
                }
                NpcAnimationMode::Step => advance_frame(&mut actor, delta),
                NpcAnimationMode::Wander => update_wander(
                    &mut actor,
                    delta,
                    entity,
                    player_rect,
                    snapshot.as_slice(),
                    collision,
                    game.rng_mut(),
                ),
            }
        }
        if let Some(atlas) = sprite.texture_atlas.as_mut() {
            atlas.index = direction_frame(actor.facing, actor.frame) as usize;
        }
        let center = actor.top_left + Vec2::splat(CHARACTER_SPRITE_SIZE / 2.0);
        transform.translation = Vec3::new(
            center.x,
            -center.y,
            world_entity_y_z(-center.y, SPRITE_HALF_HEIGHT),
        );
    }
}

fn update_wander(
    actor: &mut WorldNpc,
    delta: f32,
    entity: Entity,
    player: CharacterCollisionRect,
    snapshot: &[(Entity, CharacterCollisionRect)],
    collision: &CollisionOccupancy,
    rng: &mut GameplayRng,
) {
    if actor.wander_target.is_none() {
        actor.wander_pause -= delta;
        actor.frame = 0;
        actor.facing = actor.default_facing;
        if actor.wander_pause <= 0.0 {
            actor.wander_target =
                pick_wander_target(actor, entity, player, snapshot, collision, rng);
            if actor.wander_target.is_none() {
                actor.wander_pause = random_pause(rng);
            }
        }
        return;
    }
    let target = actor
        .wander_target
        .expect("the wander_target.is_none() branch returned");
    let delta_to_target = target - actor.top_left;
    let distance = delta_to_target.abs().max_element();
    let next = if distance <= WANDER_PIXELS_PER_SECOND * delta {
        target
    } else {
        let step = WANDER_PIXELS_PER_SECOND * delta;
        actor.top_left
            + Vec2::new(
                if delta_to_target.x == 0.0 {
                    0.0
                } else {
                    delta_to_target.x.signum() * step
                },
                if delta_to_target.y == 0.0 {
                    0.0
                } else {
                    delta_to_target.y.signum() * step
                },
            )
    };
    actor.facing = if delta_to_target.x.abs() >= delta_to_target.y.abs() && delta_to_target.x != 0.0
    {
        if delta_to_target.x < 0.0 {
            CardinalDirection::Left
        } else {
            CardinalDirection::Right
        }
    } else if delta_to_target.y < 0.0 {
        CardinalDirection::Up
    } else {
        CardinalDirection::Down
    };
    let next_rect = character_collision_rect(next);
    if collision.is_rect_blocked(next_rect.x, next_rect.y, next_rect.width, next_rect.height)
        || occupied(next_rect, entity, player, snapshot)
    {
        actor.wander_target = None;
        actor.wander_pause = random_pause(rng);
        actor.frame = 0;
        return;
    }
    actor.top_left = next;
    actor.position = tile_from_top_left(next);
    advance_frame(actor, delta);
    if next == target {
        actor.wander_target = None;
        actor.wander_pause = random_pause(rng);
        actor.frame = 0;
    }
}

fn pick_wander_target(
    actor: &WorldNpc,
    entity: Entity,
    player: CharacterCollisionRect,
    snapshot: &[(Entity, CharacterCollisionRect)],
    collision: &CollisionOccupancy,
    rng: &mut GameplayRng,
) -> Option<Vec2> {
    let max_offset = actor.range.saturating_mul(TILE_SIZE as i32);
    let span = u64::try_from(max_offset.saturating_mul(2).saturating_add(1)).ok()?;
    for _ in 0..8 {
        let x = i32::try_from(rng.below(span)).ok()? - max_offset;
        let y = i32::try_from(rng.below(span)).ok()? - max_offset;
        let target = character_top_left(actor.origin) + Vec2::new(x as f32, y as f32);
        let target_rect = character_collision_rect(target);
        if !collision.is_rect_blocked(
            target_rect.x,
            target_rect.y,
            target_rect.width,
            target_rect.height,
        ) && !occupied(target_rect, entity, player, snapshot)
        {
            return Some(target);
        }
    }
    None
}

fn occupied(
    rect: CharacterCollisionRect,
    entity: Entity,
    player: CharacterCollisionRect,
    snapshot: &[(Entity, CharacterCollisionRect)],
) -> bool {
    rect.overlaps(player)
        || snapshot
            .iter()
            .any(|(other, occupied)| *other != entity && rect.overlaps(*occupied))
}

fn advance_frame(actor: &mut WorldNpc, delta: f32) {
    actor.frame_elapsed += delta;
    let duration = BASE_FRAME_SECONDS / actor.speed.max(0.1);
    while actor.frame_elapsed >= duration {
        actor.frame_elapsed -= duration;
        actor.frame = if actor.frame >= 8 { 1 } else { actor.frame + 1 };
    }
}

fn random_pause(rng: &mut GameplayRng) -> f32 {
    let fraction = (rng.next_u64() >> 11) as f64 / ((1_u64 << 53) as f64);
    WANDER_PAUSE_MIN + fraction as f32 * WANDER_PAUSE_SPAN
}

fn direction_frame(direction: CardinalDirection, frame: u32) -> u32 {
    let row = match direction {
        CardinalDirection::Up => 0,
        CardinalDirection::Left => 1,
        CardinalDirection::Down => 2,
        CardinalDirection::Right => 3,
    };
    row * 9 + frame
}

fn direction_toward(from: Vec2, to: Vec2) -> CardinalDirection {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    if dy.abs() >= dx.abs() {
        if dy < 0.0 {
            CardinalDirection::Up
        } else {
            CardinalDirection::Down
        }
    } else if dx < 0.0 {
        CardinalDirection::Left
    } else {
        CardinalDirection::Right
    }
}

fn is_near(npc: Vec2, player: Vec2, range: f32) -> bool {
    (npc.x - player.x).abs() <= range && (npc.y - player.y).abs() <= range
}

fn notices_player(
    npc: Vec2,
    npc_facing: CardinalDirection,
    player: Vec2,
    player_facing: CardinalDirection,
    range: f32,
) -> bool {
    is_near(npc, player, range)
        && is_facing_toward(npc, player, npc_facing)
        && is_facing_toward(player, npc, player_facing)
}

fn is_facing_toward(from: Vec2, to: Vec2, facing: CardinalDirection) -> bool {
    let delta = to - from;
    match facing {
        CardinalDirection::Up => delta.y < 0.0,
        CardinalDirection::Down => delta.y > 0.0,
        CardinalDirection::Left => delta.x < 0.0,
        CardinalDirection::Right => delta.x > 0.0,
    }
}

/// Tile whose center the NPC's collision box currently sits closest to. Used both at spawn and
/// after every wander step (see the `WorldNpc` type doc for why these must — and do — agree).
fn tile_from_top_left(top_left: Vec2) -> Position {
    let rect = character_collision_rect(top_left);
    Position::new(
        ((rect.x + rect.width / 2.0) / TILE_SIZE as f32).floor() as i32,
        ((rect.y + rect.height / 2.0) / TILE_SIZE as f32).floor() as i32,
    )
}

/// An NPC's sprite top-left for an authored tile: the *plain* tile corner, `tile * TILE_SIZE`,
/// with no collision centering. The sprite is blitted directly at that
/// corner. This is deliberately *not* the player/enemy formula
/// (`world_player::character_top_left`, `world_encounter::simulation::enemy_top_left`), which centers the
/// collision box on the tile instead — players and NPCs use two different
/// placement conventions, and applying the player's formula to NPCs would render them a tile
/// too high/left.
fn character_top_left(position: Position) -> Vec2 {
    Vec2::new(
        position.x as f32 * TILE_SIZE as f32,
        position.y as f32 * TILE_SIZE as f32,
    )
}

fn cleanup_world_actors(
    mut commands: Commands,
    actors: Query<Entity, With<WorldNpc>>,
    mut state: ResMut<WorldActorState>,
) {
    for entity in &actors {
        commands.entity(entity).despawn();
    }
    *state = WorldActorState::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{runtime_flags::RuntimeFlags, scenario_path::ScenarioRelativePath, scenario_yaml};

    fn ardel_metadata() -> MapMetadata {
        scenario_yaml::from_str(include_str!(scenario_file!("data/maps/town_01_ardel.yaml")))
            .unwrap()
    }

    fn ardel_epilogue_metadata() -> MapMetadata {
        scenario_yaml::from_str(include_str!(scenario_file!(
            "data/maps/town_01_ardel_epilogue.yaml"
        )))
        .unwrap()
    }

    fn millhaven_metadata() -> MapMetadata {
        scenario_yaml::from_str(include_str!(scenario_file!(
            "data/maps/town_02_millhaven.yaml"
        )))
        .unwrap()
    }

    fn millhaven_interior_metadata(map_id: &str) -> MapMetadata {
        let document = match map_id {
            "town_02_millhaven_inn" => {
                include_str!(scenario_file!("data/maps/town_02_millhaven_inn.yaml"))
            }
            "town_02_millhaven_mill" => {
                include_str!(scenario_file!("data/maps/town_02_millhaven_mill.yaml"))
            }
            "town_02_millhaven_shop" => {
                include_str!(scenario_file!("data/maps/town_02_millhaven_shop.yaml"))
            }
            "town_02_millhaven_shop_weapon" => include_str!(scenario_file!(
                "data/maps/town_02_millhaven_shop_weapon.yaml"
            )),
            "town_02_millhaven_shop_armor" => include_str!(scenario_file!(
                "data/maps/town_02_millhaven_shop_armor.yaml"
            )),
            "town_02_millhaven_shop_mc" => {
                include_str!(scenario_file!("data/maps/town_02_millhaven_shop_mc.yaml"))
            }
            _ => panic!("unknown Millhaven interior {map_id}"),
        };
        scenario_yaml::from_str(document).unwrap()
    }

    fn open_collision() -> CollisionOccupancy {
        let rows = std::iter::repeat_n("0,0,0,0,0,0,0,0,0", 9)
            .collect::<Vec<_>>()
            .join(",\n");
        let xml = format!(
            r#"<map orientation="orthogonal" width="9" height="9" tilewidth="32" tileheight="32"><group id="900" name="Game Logic"><layer id="1" name="Collision" width="9" height="9"><data encoding="csv">{rows}</data></layer></group></map>"#
        );
        let owner = ScenarioRelativePath::try_from("media/maps/invented.tmx").unwrap();
        let document = crate::tmx_header::parse_tmx_map_document(&xml, &owner).unwrap();
        CollisionOccupancy::from_tmx_document(&document).unwrap()
    }

    fn wandering_actor(speed: f32) -> WorldNpc {
        let top_left = character_top_left(Position::new(4, 4));
        WorldNpc {
            map_id: "invented".into(),
            name: "Npc".into(),
            dialogue_id: "npc".into(),
            origin: Position::new(4, 4),
            // Occupied tile, derived the same way spawn does — see the `WorldNpc` type doc. For
            // an unmoved NPC this is `origin + (1, 1)`, not `origin` itself.
            position: tile_from_top_left(top_left),
            top_left,
            facing: CardinalDirection::Down,
            default_facing: CardinalDirection::Down,
            mode: NpcAnimationMode::Wander,
            speed,
            range: 2,
            interaction_range: 1.5,
            frame: 0,
            frame_elapsed: 0.0,
            wander_pause: 0.0,
            wander_target: None,
        }
    }

    /// A memory stands on the seam of two tiles, so open floor under it leaves room to
    /// squeeze past. Its row and the tiles behind it must be solid, with open floor to the south.
    #[test]
    fn hearth_memories_can_only_be_reached_from_the_south() {
        let package = crate::test_support::scenario_package_dir();
        let owner = ScenarioRelativePath::try_from("media/maps/swept.tmx").unwrap();
        for floor in 1..=5 {
            let map = format!("zone_10_hearth_descent_0{floor}");
            let xml = std::fs::read_to_string(package.join(
                crate::scenario_map_path::map_tmx_relative("media/maps", &map),
            ))
            .unwrap();
            let document = crate::tmx_header::parse_tmx_map_document(&xml, &owner).unwrap();
            let collision = CollisionOccupancy::from_tmx_document(&document).unwrap();
            let metadata: MapMetadata = scenario_yaml::from_str(
                &std::fs::read_to_string(package.join(format!("data/maps/{map}.yaml"))).unwrap(),
            )
            .unwrap();
            let memory = metadata
                .npcs
                .iter()
                .find(|npc| npc.id.to_string().starts_with("memory_"))
                .unwrap_or_else(|| panic!("{map} has no memory"));
            let Position { x, y } = memory.position;
            for column in x - 1..=x + 2 {
                assert_eq!(
                    collision.is_blocked(column, y + 1),
                    Some(true),
                    "{map}: open beside the memory at column {column}"
                );
            }
            for column in x..=x + 1 {
                assert_eq!(
                    collision.is_blocked(column, y),
                    Some(true),
                    "{map}: open behind the memory at column {column}"
                );
                assert_eq!(
                    collision.is_blocked(column, y + 2),
                    Some(false),
                    "{map}: no floor south of the memory at column {column}"
                );
            }
        }
    }

    #[test]
    fn no_wandering_npc_spawns_inside_collision() {
        let package = crate::test_support::scenario_package_dir();
        let mut blocked = Vec::new();
        for entry in std::fs::read_dir(package.join("data/maps")).unwrap() {
            let path = entry.unwrap().path();
            let map = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let Ok(xml) = std::fs::read_to_string(package.join(
                crate::scenario_map_path::map_tmx_relative("media/maps", &map),
            )) else {
                continue;
            };
            let owner = ScenarioRelativePath::try_from("media/maps/swept.tmx").unwrap();
            let document = crate::tmx_header::parse_tmx_map_document(&xml, &owner).unwrap();
            let collision = CollisionOccupancy::from_tmx_document(&document).unwrap();
            let metadata: MapMetadata =
                scenario_yaml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            for npc in &metadata.npcs {
                let rect = character_collision_rect(npc_top_left(npc));
                if npc.animation.mode == NpcAnimationMode::Wander
                    && collision.is_rect_blocked(rect.x, rect.y, rect.width, rect.height)
                {
                    blocked.push(format!("{map}: {}", npc.id));
                }
            }
        }
        assert!(
            blocked.is_empty(),
            "wandering NPCs that can never move: {blocked:?}"
        );
    }

    #[test]
    fn invalid_metadata_path_fails_once_and_the_next_frame_is_a_no_op() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_resource::<WorldActorState>()
            .insert_resource(ScenarioRoot::default())
            // The default inventory has no map directory, so every metadata path is invalid.
            .insert_resource(ScenarioInventory::default())
            .insert_resource(crate::field_menu_domain::tests::game([
                "story_quest_started",
            ]))
            .add_systems(Update, sync_world_actor_request);

        app.update();
        {
            let state = app.world().resource::<WorldActorState>();
            assert_eq!(state.status, WorldActorStatus::Failed);
            assert_eq!(
                state.failure.as_deref(),
                Some("NPC metadata path is invalid")
            );
            assert_eq!(state.map_id.as_deref(), Some("town_01_ardel"));
            assert_eq!(state.flags, ["story_quest_started"]);
        }

        // A retry would reset the state and overwrite this sentinel.
        app.world_mut().resource_mut::<WorldActorState>().failure = Some("sentinel".to_owned());
        app.update();
        let state = app.world().resource::<WorldActorState>();
        assert_eq!(state.status, WorldActorStatus::Failed);
        assert_eq!(state.failure.as_deref(), Some("sentinel"));
    }

    #[test]
    fn flag_comparison_detects_set_unset_and_swapped_flags_without_a_copy() {
        let game = crate::field_menu_domain::tests::game(["a", "b"]);
        let same = ["a".to_owned(), "b".to_owned()];
        assert!(flags_match(Some(&game), &same));
        assert!(!flags_match(Some(&game), &same[..1]));
        assert!(!flags_match(
            Some(&game),
            &["a".to_owned(), "b".to_owned(), "c".to_owned()]
        ));
        assert!(!flags_match(Some(&game), &["a".to_owned(), "c".to_owned()]));
        assert!(flags_match(None, &[]));
        assert!(!flags_match(None, &same));
    }

    fn upstairs_metadata() -> MapMetadata {
        scenario_yaml::from_str(include_str!(scenario_file!(
            "data/maps/town_01_ardel_house_02.yaml"
        )))
        .unwrap()
    }

    #[test]
    fn elise_waits_upstairs_until_she_joins() {
        let present = |flags: &[&str]| {
            let flags = RuntimeFlags::from_bootstrap(flags.iter().copied());
            present_npcs(&upstairs_metadata(), &flags).len()
        };
        assert_eq!(present(&["story_quest_started"]), 1);
        assert_eq!(present(&["story_quest_started", "npc_elise_joined"]), 0);
        assert!(ardel_metadata().npcs.iter().all(|npc| npc.id != "elise"));
    }

    /// Collision boxes in Ardel for `flags`, and whether a player box at (x, y) stands clear.
    fn ardel_clearance(flags: &[&str]) -> impl Fn(u32, u32) -> bool + use<> {
        let owner = ScenarioRelativePath::try_from("media/maps/swept.tmx").unwrap();
        let document = crate::tmx_header::parse_tmx_map_document(
            include_str!(scenario_file!("media/maps/town_01/town_01_ardel.tmx")),
            &owner,
        )
        .unwrap();
        let collision = CollisionOccupancy::from_tmx_document(&document).unwrap();
        let metadata = ardel_metadata();
        let flags = RuntimeFlags::from_bootstrap(flags.iter().copied());
        let npcs = present_npcs(&metadata, &flags)
            .into_iter()
            .map(|npc| character_collision_rect(npc_top_left(npc)))
            .collect::<Vec<_>>();
        move |x, y| {
            let mut player = character_collision_rect(Vec2::ZERO);
            player.x = x as f32;
            player.y = y as f32;
            !collision.is_rect_blocked(player.x, player.y, player.width, player.height)
                && !npcs.iter().any(|npc| player.overlaps(*npc))
        }
    }

    #[test]
    fn the_broken_cart_seals_the_east_gap_until_the_foreman_moves_it() {
        let passable = |flags: &[&str]| {
            let clear = ardel_clearance(flags);
            // The gap is tile (28, 12). Row 0 is open too, but only roofs lead to it.
            (5 * TILE_SIZE..19 * TILE_SIZE).any(|y| clear(28 * TILE_SIZE + 22, y))
        };
        assert!(!passable(&["story_quest_started"]));
        assert!(!passable(&["story_quest_started", "sq_cart_started"]));
        assert!(passable(&["story_quest_started", "sq_cart_done"]));
        // Saves from before the gate never meet the blocking cart.
        assert!(passable(&["story_quest_started", "npc_elise_joined"]));
        assert!(passable(&["boss_zone01_defeated"]));
    }

    #[test]
    fn two_guards_seal_the_south_exit_until_they_step_apart() {
        // Any x on the guards' row that a player's 20px box fits through.
        let row = 18 * TILE_SIZE + 9;
        let gaps = |flags: &[&str]| {
            let clear = ardel_clearance(flags);
            (18 * TILE_SIZE..23 * TILE_SIZE)
                .filter(|x| clear(*x, row))
                .collect::<Vec<_>>()
        };
        assert!(gaps(&["story_quest_started"]).is_empty());
        let open = gaps(&["story_quest_started", "sq_escort_done"]);
        // A player centred on either tile of the road walks straight out.
        for tile in [20, 21] {
            assert!(open.contains(&(tile * TILE_SIZE + 6)), "tile {tile}");
        }
        assert!(ardel_metadata().portal_rules.is_empty());
    }

    #[test]
    fn epilogue_stages_every_companion_as_an_npc_and_dismisses_the_active_roster() {
        let metadata = ardel_epilogue_metadata();
        assert!(metadata.dismiss_companions);
        assert_eq!(
            metadata
                .npcs
                .iter()
                .map(|npc| npc.id.as_str())
                .collect::<Vec<_>>(),
            [
                "epilogue_keeper",
                "epilogue_elise",
                "epilogue_reiya",
                "epilogue_jep",
                "epilogue_kael",
            ]
        );
    }

    #[test]
    fn presence_conditions_select_exact_millhaven_reiya_state() {
        let metadata = millhaven_metadata();
        assert_eq!(metadata.npcs.len(), 6);

        // Fresh flags: Reiya's `present` clause only excludes the joined flag, so she is out
        // wandering town at [14, 22] with no story gate, unlike the ledger's initial assumption.
        let fresh = RuntimeFlags::default();
        let fresh_present = present_npcs(&metadata, &fresh);
        assert_eq!(fresh_present.len(), 6);
        let reiya = fresh_present
            .iter()
            .find(|npc| npc.id == "reiya")
            .expect("reiya is present under fresh flags");
        assert_eq!(reiya.position, Position::new(14, 22));

        // Starting Act II does not itself gate Reiya's presence; she stays until recruited.
        let act2 = RuntimeFlags::from_bootstrap(["story_act2_started"]);
        assert!(
            present_npcs(&metadata, &act2)
                .iter()
                .any(|npc| npc.id == "reiya")
        );
        assert_eq!(present_npcs(&metadata, &act2).len(), 6);

        // Once recruited, Reiya is the only NPC to disappear from the spawn set.
        let joined = RuntimeFlags::from_bootstrap(["story_act2_started", "npc_reiya_joined"]);
        let joined_present = present_npcs(&metadata, &joined);
        assert_eq!(joined_present.len(), 5);
        assert!(!joined_present.iter().any(|npc| npc.id == "reiya"));
        assert_eq!(
            joined_present
                .iter()
                .map(|npc| npc.id.as_str())
                .collect::<Vec<_>>(),
            [
                "millhaven_elder",
                "millhaven_baker",
                "millhaven_granary",
                "millhaven_carter",
                "millhaven_gossip",
            ]
        );
    }

    #[test]
    fn millhaven_interior_metadata_keeps_authored_services_and_npcs_ungated() {
        let inn = millhaven_interior_metadata("town_02_millhaven_inn");
        let mill = millhaven_interior_metadata("town_02_millhaven_mill");
        let shop = millhaven_interior_metadata("town_02_millhaven_shop");

        let inn_service = inn.inn.as_ref().expect("Millhaven inn service");
        assert_eq!(inn_service.cost.get(), 120);
        assert_eq!(inn_service.position, Position::new(5, 9));
        assert_eq!(
            present_npcs(&inn, &RuntimeFlags::default())
                .iter()
                .map(|npc| (
                    npc.id.as_str(),
                    npc.position,
                    npc.dialogue.as_deref().unwrap_or_default()
                ))
                .collect::<Vec<_>>(),
            [("inn_keeper", Position::new(8, 4), "inn_millhaven")]
        );
        assert_eq!(
            present_npcs(&mill, &RuntimeFlags::default())
                .iter()
                .map(|npc| (
                    npc.id.as_str(),
                    npc.position,
                    npc.dialogue.as_deref().unwrap_or_default()
                ))
                .collect::<Vec<_>>(),
            [("millhaven_miller", Position::new(5, 5), "millhaven_miller")]
        );

        let weapon = millhaven_interior_metadata("town_02_millhaven_shop_weapon");
        let armor = millhaven_interior_metadata("town_02_millhaven_shop_armor");
        let magic = millhaven_interior_metadata("town_02_millhaven_shop_mc");
        assert_eq!(shop.shop.as_ref().unwrap().items.len(), 5);
        assert_eq!(weapon.weapon_shop.as_ref().unwrap().items.len(), 10);
        assert_eq!(armor.armor_shop.as_ref().unwrap().items.len(), 9);
        assert!(shop.weapon_shop.is_none() && shop.armor_shop.is_none());
        let keepers = [
            (
                &shop,
                "item_shop_keeper",
                Position::new(9, 4),
                "item_shop_millhaven",
            ),
            (
                &weapon,
                "weapon_shop_keeper",
                Position::new(6, 4),
                "weapon_shop_millhaven",
            ),
            (
                &armor,
                "armor_shop_keeper",
                Position::new(1, 4),
                "armor_shop_millhaven",
            ),
            (
                &magic,
                "mc_shop_keeper",
                Position::new(4, 3),
                "mc_shop_intro",
            ),
        ];
        for flags in [
            RuntimeFlags::default(),
            RuntimeFlags::from_bootstrap(["story_quest_started"]),
            RuntimeFlags::from_bootstrap(["story_quest_started", "story_act2_started"]),
        ] {
            for (metadata, id, position, dialogue) in keepers {
                assert_eq!(observed_npcs(metadata, &flags), [(id, position, dialogue)]);
            }
        }
    }

    fn harborgate_metadata() -> MapMetadata {
        scenario_yaml::from_str(include_str!(scenario_file!(
            "data/maps/town_03_harborgate.yaml"
        )))
        .unwrap()
    }

    fn harborgate_quarantine_metadata() -> MapMetadata {
        scenario_yaml::from_str(include_str!(scenario_file!(
            "data/maps/town_03_harborgate_quarantine.yaml"
        )))
        .unwrap()
    }

    fn harborgate_shop_metadata(map_id: &str) -> MapMetadata {
        let document = match map_id {
            "town_03_harborgate_shop_item" => include_str!(scenario_file!(
                "data/maps/town_03_harborgate_shop_item.yaml"
            )),
            "town_03_harborgate_shop_weapon" => include_str!(scenario_file!(
                "data/maps/town_03_harborgate_shop_weapon.yaml"
            )),
            "town_03_harborgate_shop_armor" => include_str!(scenario_file!(
                "data/maps/town_03_harborgate_shop_armor.yaml"
            )),
            "town_03_harborgate_shop_mc" => {
                include_str!(scenario_file!("data/maps/town_03_harborgate_shop_mc.yaml"))
            }
            _ => panic!("unknown Harborgate shop {map_id}"),
        };
        scenario_yaml::from_str(document).unwrap()
    }

    #[test]
    fn harborgate_reopens_the_lane_and_lys_returns_to_her_cart_in_act_three() {
        let town = harborgate_metadata();
        let ward = harborgate_quarantine_metadata();
        for flags in [
            RuntimeFlags::default(),
            RuntimeFlags::from_bootstrap(["story_act2_started"]),
            RuntimeFlags::from_bootstrap([
                "story_act2_started",
                "story_act3_started",
                "transport_sail_unlocked",
                "sq_manifest_done",
                "sq_catch_done",
            ]),
        ] {
            let mut outside = vec![
                ("harborgate_dockhand", 14, 11, "harborgate_dockhand"),
                ("harborgate_clerk", 12, 7, "harborgate_clerk"),
                ("harborgate_stevedore", 35, 41, "harborgate_stevedore"),
                ("harborgate_sailor", 32, 44, "harborgate_sailor"),
                ("harborgate_fishwife", 5, 16, "harborgate_fishwife"),
            ];
            let mut inside = vec![
                ("quarantine_priestess", 8, 4, "harborgate_priestess"),
                ("quarantine_patient", 14, 5, "harborgate_patient"),
            ];
            if flags.is_set("story_act3_started") {
                outside.push(("harborgate_lys", 27, 15, "harborgate_lys"));
            } else {
                outside.push(("harborgate_watch", 23, 13, "harborgate_watch"));
                outside.push(("harborgate_seal", 23, 15, "harborgate_seal"));
                inside.push(("harborgate_lys", 3, 5, "harborgate_lys"));
            }
            inside.push(("harborgate_orrin", 11, 4, "harborgate_orrin"));
            for (metadata, expected) in [(&town, outside), (&ward, inside)] {
                let observed = present_npcs(metadata, &flags)
                    .into_iter()
                    .map(|npc| {
                        (
                            npc.id.as_str(),
                            npc.position.x,
                            npc.position.y,
                            npc.effective_dialogue_id(),
                        )
                    })
                    .collect::<Vec<_>>();
                assert_eq!(observed, expected);
            }
        }
    }

    /// The four separate shops' keepers (item, magic-core, weapon, armor) are ungated —
    /// only their shop inventories carry `unlock_flag` gates (exercised via `open_shop`/service
    /// routing, not NPC presence). All four spawn under every flag state.
    #[test]
    fn presence_conditions_keep_all_four_shop_keepers_present_across_story_flags() {
        let shops = [
            (
                "town_03_harborgate_shop_item",
                "item_shop_keeper",
                Position::new(9, 4),
                "item_shop_harborgate",
            ),
            (
                "town_03_harborgate_shop_weapon",
                "weapon_shop_keeper",
                Position::new(6, 4),
                "weapon_shop_harborgate",
            ),
            (
                "town_03_harborgate_shop_armor",
                "armor_shop_keeper",
                Position::new(1, 4),
                "armor_shop_harborgate",
            ),
            (
                "town_03_harborgate_shop_mc",
                "mc_shop_keeper",
                Position::new(4, 3),
                "mc_shop_intro",
            ),
        ];
        for (map_id, id, position, dialogue) in shops {
            let metadata = harborgate_shop_metadata(map_id);
            for flags in [
                RuntimeFlags::default(),
                RuntimeFlags::from_bootstrap(["story_quest_started"]),
                RuntimeFlags::from_bootstrap(["story_act2_started", "story_act3_started"]),
            ] {
                assert_eq!(observed_npcs(&metadata, &flags), [(id, position, dialogue)]);
            }
        }
        let house: MapMetadata = scenario_yaml::from_str(include_str!(scenario_file!(
            "data/maps/town_03_harborgate_shop.yaml"
        )))
        .unwrap();
        assert!(house.npcs.is_empty());
        assert!(house.shop.is_none() && house.weapon_shop.is_none() && house.armor_shop.is_none());
    }

    fn ruinwatch_metadata(map_id: &str) -> MapMetadata {
        let document = match map_id {
            "town_03_ruinwatch" => include_str!(scenario_file!("data/maps/town_03_ruinwatch.yaml")),
            "town_03_ruinwatch_inn" => {
                include_str!(scenario_file!("data/maps/town_03_ruinwatch_inn.yaml"))
            }
            "town_03_ruinwatch_shop" => {
                include_str!(scenario_file!("data/maps/town_03_ruinwatch_shop.yaml"))
            }
            "town_03_ruinwatch_shop_weapon" => {
                include_str!(scenario_file!(
                    "data/maps/town_03_ruinwatch_shop_weapon.yaml"
                ))
            }
            "town_03_ruinwatch_shop_armor" => {
                include_str!(scenario_file!(
                    "data/maps/town_03_ruinwatch_shop_armor.yaml"
                ))
            }
            "town_03_ruinwatch_shop_mc" => {
                include_str!(scenario_file!("data/maps/town_03_ruinwatch_shop_mc.yaml"))
            }
            "town_03_ruinwatch_shop_apothecary" => include_str!(scenario_file!(
                "data/maps/town_03_ruinwatch_shop_apothecary.yaml"
            )),
            "town_03_ruinwatch_monastery_vaults" => include_str!(scenario_file!(
                "data/maps/town_03_ruinwatch_monastery_vaults.yaml"
            )),
            _ => panic!("unsupported Ruinwatch map fixture: {map_id}"),
        };
        scenario_yaml::from_str(document).unwrap()
    }

    fn observed_npcs<'a>(
        metadata: &'a MapMetadata,
        flags: &RuntimeFlags,
    ) -> Vec<(&'a str, Position, &'a str)> {
        present_npcs(metadata, flags)
            .iter()
            .map(|npc| {
                (
                    npc.id.as_str(),
                    npc.position,
                    npc.dialogue.as_deref().unwrap_or_default(),
                )
            })
            .collect()
    }

    #[test]
    fn presence_conditions_keep_the_full_ruinwatch_town_roster_across_story_flags() {
        let metadata = ruinwatch_metadata("town_03_ruinwatch");
        let expected = [
            (
                "ruinwatch_scholar",
                Position::new(18, 27),
                "ruinwatch_scholar_hint",
            ),
            (
                "ruinwatch_archivist",
                Position::new(12, 7),
                "ruinwatch_archivist",
            ),
            ("ruinwatch_mason", Position::new(26, 7), "ruinwatch_mason"),
            (
                "ruinwatch_pilgrim",
                Position::new(33, 15),
                "ruinwatch_pilgrim",
            ),
            ("ruinwatch_digger", Position::new(3, 23), "ruinwatch_digger"),
        ];

        for flags in [
            RuntimeFlags::default(),
            RuntimeFlags::from_bootstrap(["story_act2_started"]),
            RuntimeFlags::from_bootstrap([
                "story_act2_started",
                "story_act3_started",
                "story_act4_started",
                "boss_zone03_defeated",
                "boss_zone04_defeated",
            ]),
        ] {
            assert_eq!(observed_npcs(&metadata, &flags), expected);
        }
    }

    #[test]
    fn presence_conditions_keep_ruinwatch_inn_and_shop_service_rosters_ungated() {
        let inn = ruinwatch_metadata("town_03_ruinwatch_inn");
        let shop = ruinwatch_metadata("town_03_ruinwatch_shop");
        let expected_inn = [("inn_keeper", Position::new(8, 4), "inn_ruinwatch")];
        let expected_shop = [(
            "item_shop_keeper",
            Position::new(6, 4),
            "item_shop_ruinwatch",
        )];

        for flags in [
            RuntimeFlags::default(),
            RuntimeFlags::from_bootstrap(["story_quest_started", "story_act2_started"]),
            RuntimeFlags::from_bootstrap([
                "story_quest_started",
                "story_act2_started",
                "story_act3_started",
            ]),
        ] {
            assert_eq!(observed_npcs(&inn, &flags), expected_inn);
            assert_eq!(observed_npcs(&shop, &flags), expected_shop);
            for (map, keeper, position, dialogue) in [
                (
                    "town_03_ruinwatch_shop_weapon",
                    "weapon_shop_keeper",
                    Position::new(6, 4),
                    "weapon_shop_ruinwatch",
                ),
                (
                    "town_03_ruinwatch_shop_armor",
                    "armor_shop_keeper",
                    Position::new(1, 4),
                    "armor_shop_ruinwatch",
                ),
                (
                    "town_03_ruinwatch_shop_mc",
                    "mc_shop_keeper",
                    Position::new(4, 3),
                    "mc_shop_intro",
                ),
                (
                    "town_03_ruinwatch_shop_apothecary",
                    "apothecary",
                    Position::new(6, 4),
                    "apothecary_ruinwatch",
                ),
            ] {
                let metadata = ruinwatch_metadata(map);
                let mut expected = vec![(keeper, position, dialogue)];
                if map == "town_03_ruinwatch_shop_weapon" {
                    // The forge's smith works the back of the weapon shop.
                    expected.push(("smith", Position::new(11, 4), "forge_ruinwatch"));
                }
                assert_eq!(observed_npcs(&metadata, &flags), expected);
            }
        }
    }

    #[test]
    fn presence_conditions_remove_jep_from_the_monastery_vaults_only_after_recruitment() {
        let metadata = ruinwatch_metadata("town_03_ruinwatch_monastery_vaults");
        let expected = [("jep", Position::new(19, 8), "jep_join")];

        assert_eq!(observed_npcs(&metadata, &RuntimeFlags::default()), expected);
        assert_eq!(
            observed_npcs(
                &metadata,
                &RuntimeFlags::from_bootstrap(["story_act3_started"]),
            ),
            expected
        );
        assert!(
            observed_npcs(
                &metadata,
                &RuntimeFlags::from_bootstrap(["story_act3_started", "npc_jep_joined"]),
            )
            .is_empty()
        );
    }

    #[test]
    fn static_and_step_frames_keep_authored_facing_rows() {
        assert_eq!(direction_frame(CardinalDirection::Up, 0), 0);
        assert_eq!(direction_frame(CardinalDirection::Left, 1), 10);
        assert_eq!(direction_frame(CardinalDirection::Down, 8), 26);
        assert_eq!(direction_frame(CardinalDirection::Right, 0), 27);
    }

    #[test]
    fn deterministic_wander_targets_stay_bounded_and_avoid_occupants() {
        let collision = open_collision();
        let mut actor = wandering_actor(1.0);
        let entity = Entity::from_bits(1);
        let occupied_entity = Entity::from_bits(2);
        let snapshot = [
            (entity, actor.collision_rect()),
            (
                occupied_entity,
                character_collision_rect(character_top_left(Position::new(5, 5))),
            ),
        ];
        let player = character_collision_rect(character_top_left(Position::new(4, 5)));
        let mut first = GameplayRng::from_seed(77);
        let mut second = GameplayRng::from_seed(77);
        let a =
            pick_wander_target(&actor, entity, player, &snapshot, &collision, &mut first).unwrap();
        let b =
            pick_wander_target(&actor, entity, player, &snapshot, &collision, &mut second).unwrap();
        assert_eq!(a, b);
        let origin = character_top_left(actor.origin);
        assert!((a.x - origin.x).abs() <= (actor.range * TILE_SIZE as i32) as f32);
        assert!((a.y - origin.y).abs() <= (actor.range * TILE_SIZE as i32) as f32);
        assert!(!character_collision_rect(a).overlaps(player));
        actor.wander_target = Some(a);
    }

    #[test]
    fn wandering_npc_moves_fractionally_toward_target_instead_of_teleporting() {
        let collision = open_collision();
        let mut actor = wandering_actor(1.0);
        let start = actor.top_left;
        actor.wander_target = Some(start + Vec2::new(TILE_SIZE as f32, 0.0));
        let entity = Entity::from_bits(1);
        let snapshot = [(entity, actor.collision_rect())];
        let player = character_collision_rect(character_top_left(Position::new(8, 8)));
        let mut rng = GameplayRng::from_seed(9);

        update_wander(
            &mut actor,
            1.0 / 60.0,
            entity,
            player,
            &snapshot,
            &collision,
            &mut rng,
        );

        assert!(actor.top_left.x > start.x);
        assert!(actor.top_left.x < start.x + TILE_SIZE as f32);
        assert_eq!(actor.top_left.y, start.y);
        // Occupied tile is `origin + (1, 1)` under the NPC placement convention (see the
        // `WorldNpc` type doc); the tiny sub-tile move here doesn't cross into a new one.
        assert_eq!(actor.position, Position::new(5, 5));
        assert_eq!(actor.facing, CardinalDirection::Right);
        assert!(actor.wander_target.is_some());
    }

    #[test]
    fn animation_speed_does_not_accelerate_wander_travel() {
        let collision = open_collision();
        let mut normal = wandering_actor(1.0);
        let mut fast_animation = wandering_actor(2.2);
        let start = normal.top_left;
        let target = start + Vec2::new(100.0, 0.0);
        normal.wander_target = Some(target);
        fast_animation.wander_target = Some(target);
        let entity = Entity::from_bits(1);
        let snapshot = [(entity, normal.collision_rect())];
        let player = character_collision_rect(character_top_left(Position::new(8, 8)));
        let mut normal_rng = GameplayRng::from_seed(9);
        let mut fast_rng = GameplayRng::from_seed(9);

        update_wander(
            &mut normal,
            0.1,
            entity,
            player,
            &snapshot,
            &collision,
            &mut normal_rng,
        );
        update_wander(
            &mut fast_animation,
            0.1,
            entity,
            player,
            &snapshot,
            &collision,
            &mut fast_rng,
        );

        assert_eq!(normal.top_left, start + Vec2::new(6.0, 0.0));
        assert_eq!(fast_animation.top_left, normal.top_left);
        assert_eq!(normal.frame, 0);
        assert_eq!(fast_animation.frame, 1);
    }

    #[test]
    fn npc_only_notices_a_mutually_facing_player() {
        let npc = Vec2::new(100.0, 100.0);
        let player = Vec2::new(100.0, 120.0);

        assert!(notices_player(
            npc,
            CardinalDirection::Down,
            player,
            CardinalDirection::Up,
            48.0,
        ));
        assert!(!notices_player(
            npc,
            CardinalDirection::Up,
            player,
            CardinalDirection::Up,
            48.0,
        ));
        assert!(!notices_player(
            npc,
            CardinalDirection::Down,
            player,
            CardinalDirection::Down,
            48.0,
        ));
        assert!(!notices_player(
            npc,
            CardinalDirection::Down,
            player,
            CardinalDirection::Up,
            19.0,
        ));
    }

    /// Pins the placement convention documented on `WorldNpc` against the exact pixel
    /// values for an authored NPC tile, verifying render, collision,
    /// and interaction geometry all agree. This is the regression test for the "NPCs render one
    /// cell too high" bug: applying the player's collision-centered
    /// formula to NPCs (`tile*32 - 16, tile*32 - 34`) shifts the drawn sprite up/left of
    /// the authored tile.
    #[test]
    fn npc_top_left_render_and_collision_match_source_pixel_values() {
        let tile = Position::new(6, 9);
        let top_left = character_top_left(tile);

        // `Npc._origin_px = tile_x * tile_size; _origin_py = tile_y * tile_size` — the plain tile
        // corner, no collision centering.
        assert_eq!(top_left, Vec2::new(6.0 * 32.0, 9.0 * 32.0));

        // `Npc.render` blits the scaled 64x64 sprite's top-left at `(_px, _py)`, so the sprite
        // center — what the `Transform` uses — is the top-left plus half the sprite size.
        let render_center = top_left + Vec2::splat(CHARACTER_SPRITE_SIZE / 2.0);
        assert_eq!(render_center, top_left + Vec2::new(32.0, 32.0));

        // `Npc.collision_rect = (_px + 22, _py + 41, 20, 18)`.
        let collision_rect = character_collision_rect(top_left);
        assert_eq!(collision_rect.x, top_left.x + 22.0);
        assert_eq!(collision_rect.y, top_left.y + 41.0);
        assert_eq!(collision_rect.width, 20.0);
        assert_eq!(collision_rect.height, 18.0);

        // `Npc.pixel_position` (used for interaction facing/range checks, e.g.
        // `world_map_logic.try_interact`) is `(_px, _py)` — i.e. exactly `top_left`. This is also
        // the value the *old*, buggy `character_top_left` produced after
        // `source_pixel_position`'s now-deleted compensating offset (`+16, +34`) was added back
        // on, so interaction selection is unchanged by this fix even though rendering moved.
        let npc = WorldNpc {
            map_id: "invented".into(),
            name: "Npc".into(),
            dialogue_id: "npc".into(),
            origin: tile,
            position: tile_from_top_left(top_left),
            top_left,
            facing: CardinalDirection::Down,
            default_facing: CardinalDirection::Down,
            mode: NpcAnimationMode::Still,
            speed: 1.0,
            range: 2,
            interaction_range: 1.5,
            frame: 0,
            frame_elapsed: 0.0,
            wander_pause: 0.0,
            wander_target: None,
        };
        assert_eq!(npc.source_pixel_position(), top_left);

        // `tile_from_top_left` — the tile the collision box occupies — lands one tile southeast
        // of the authored anchor for an unmoved NPC, as the collision geometry implies (the
        // collision rect's center sits near `_px + 32, _py + 50`). `WorldNpc::position` is seeded
        // with exactly this value at spawn, so it agrees with what wander recomputes later.
        assert_eq!(npc.tile_position(), Position::new(tile.x + 1, tile.y + 1));
    }
}
