use super::*;
use crate::battle::{enemy_pose, fx};

type Sheets = Vec<Option<Handle<TsxAtlasAsset>>>;

pub(super) fn load_sheets(
    entry: &BattleEntry,
    inventory: &ScenarioInventory,
    server: &AssetServer,
    root: &ScenarioRoot,
) -> (Sheets, Sheets) {
    let load = |path: ScenarioRelativePath| {
        inventory
            .enemy_battler_sheets
            .contains(&path)
            .then(|| server.load(root.resolve(&path)))
    };
    entry
        .participants
        .iter()
        .filter(|p| p.side == BattleSide::Enemy)
        .map(|p| {
            (
                enemy_pose::status_sheet_path(&p.sprite_id)
                    .ok()
                    .and_then(load),
                enemy_pose::attack_sheet_path(&p.sprite_id)
                    .ok()
                    .and_then(load),
            )
        })
        .unzip()
}

enum Sheet<'a> {
    Absent,
    Pending,
    Ready(&'a TsxAtlasAsset),
}

/// Where one enemy sheet stands. A sheet is ready only once its PNG has loaded too: a TSX whose
/// image is missing would otherwise count as loaded and draw an invisible body.
fn sheet_state<'a>(
    asset_server: &AssetServer,
    atlases: &'a Assets<TsxAtlasAsset>,
    handle: Option<&Option<Handle<TsxAtlasAsset>>>,
) -> Sheet<'a> {
    let Some(Some(handle)) = handle else {
        return Sheet::Absent;
    };
    match asset_server.recursive_dependency_load_state(handle.id()) {
        RecursiveDependencyLoadState::Failed(_) => Sheet::Absent,
        RecursiveDependencyLoadState::Loaded => {
            atlases.get(handle).map_or(Sheet::Pending, Sheet::Ready)
        }
        RecursiveDependencyLoadState::NotLoaded | RecursiveDependencyLoadState::Loading => {
            Sheet::Pending
        }
    }
}

pub(super) fn drive_battle_assets(
    asset_server: Res<AssetServer>,
    atlases: Res<Assets<TsxAtlasAsset>>,
    assets: Option<Res<BattleAssetState>>,
    state: Option<Res<BattleState>>,
    attacks: Option<Res<fx::BattleAttackAnimations>>,
    mut images: Query<(&BattleEnemyImage, &mut ImageNode)>,
) {
    let Some(assets) = assets else { return };
    for (marker, mut image) in &mut images {
        let animation = attacks
            .as_deref()
            .and_then(|attacks| attacks.progress(marker.index));
        let sheet = |handles: &[Option<Handle<TsxAtlasAsset>>]| {
            sheet_state(&asset_server, &atlases, handles.get(marker.index))
        };
        let actor = state
            .as_deref()
            .and_then(|state| state.actor(CombatantKey::enemy(marker.index)));
        // The v2 status sheet owns the body; an enemy without a loadable one draws nothing. A
        // swing shows the attack sheet when there is one and otherwise holds the status pose.
        let (atlas, tile) = match (sheet(&assets.status_atlases), actor) {
            (Sheet::Pending | Sheet::Absent, _) | (Sheet::Ready(_), None) => continue,
            (Sheet::Ready(status), Some(actor)) => {
                let alive = actor.is_alive();
                let swing = animation.filter(|_| alive).and_then(|(kind, _)| {
                    match sheet(&assets.attack_atlases) {
                        Sheet::Ready(attack) => Some((attack, enemy_pose::attack_tile(kind))),
                        Sheet::Absent | Sheet::Pending => None,
                    }
                });
                swing.unwrap_or_else(|| {
                    (
                        status,
                        enemy_pose::status_tile(alive, &actor.status_effects),
                    )
                })
            }
        };
        // A sheet with fewer tiles than the table expects shows its first pose rather than
        // freezing on whatever the body last drew.
        let sprite = atlas
            .sprite_for_tile(tile)
            .or_else(|_| atlas.sprite_for_tile(0));
        if let Ok(sprite) = sprite {
            image.image = sprite.image;
            image.texture_atlas = sprite.texture_atlas;
            let source_width = atlas.metadata().tile_width() as f32;
            let source_height = atlas.metadata().tile_height() as f32;
            let split = source_height * marker.split_fraction;
            image.rect = Some(match marker.part {
                EnemySpritePart::Upper | EnemySpritePart::ShadowUpper => {
                    Rect::new(0.0, 0.0, source_width, split)
                }
                EnemySpritePart::Lower | EnemySpritePart::ShadowLower => {
                    Rect::new(0.0, split, source_width, source_height)
                }
            });
            image.image_mode = NodeImageMode::Stretch;
            image.color = marker.full_color();
        }
    }
}
