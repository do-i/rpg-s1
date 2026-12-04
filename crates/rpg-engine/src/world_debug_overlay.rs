//! Optional debug rendering of portal and collision geometry.
//!
//! Portals draw as cyan outlines (a zero-size point portal draws as a 4x4 box), the player's
//! collision rect as a red outline, and NPC collision rects in magenta. Field enemies, which are
//! otherwise invisible, draw their contact rect in orange (red while chasing, yellow for a boss)
//! inside a dim square of the player positions that start a chase.
//!
//! Off by default. Set `RPG_S1_DEBUG_COLLISION` (any value) before launching. The flag is read once
//! at startup into [`DebugCollisionOverlay`], so it cannot change gameplay mid-session. The name
//! is defined with the other environment switches in `env_switches`.
//!
//! Purely visual: the overlay uses immediate-mode gizmos, which render in front of sprites in 2D
//! regardless of z, so it does not take part in the `world_entity_y_z` y-sort. Pixel-to-world axes
//! match the other World renderers (`x` unchanged, `y` negated); see
//! `world_player::WorldPlayerMotion::sprite_center_world`.

use std::ffi::OsString;

use bevy::prelude::*;

use crate::{
    app_state::AppState,
    tmx_ground_asset::StaticMapRenderState,
    tmx_ground_asset::TmxGroundAsset,
    world_actor::WorldNpc,
    world_encounter::{EnemyDebugMarker, WorldEnemy},
    world_player::{WorldPlayer, WorldPlayerMotion},
    world_transition::runtime_portals,
};

const PORTAL_COLOR: Color = Color::srgb(0.0, 200.0 / 255.0, 1.0);
const PLAYER_COLOR: Color = Color::srgb(1.0, 0.0, 0.0);
const NPC_COLOR: Color = Color::srgb(1.0, 0.0, 1.0);
const ENEMY_COLOR: Color = Color::srgb(1.0, 0.55, 0.0);
const CHASING_ENEMY_COLOR: Color = Color::srgb(1.0, 0.1, 0.1);
const BOSS_COLOR: Color = Color::srgb(1.0, 0.9, 0.0);
const CHASE_RANGE_COLOR: Color = Color::srgba(1.0, 0.55, 0.0, 0.35);
/// `w = portal.width if portal.width > 0 else 4` in `_render_portal_debug`.
const POINT_PORTAL_SIZE: f64 = 4.0;

/// Whether the collision/portal debug overlay is enabled for this process. Read once at startup;
/// never mutated afterward, so it cannot affect gameplay, saves, or collision resolution.
#[derive(Clone, Copy, Debug, Default, Resource)]
pub(crate) struct DebugCollisionOverlay(bool);

impl DebugCollisionOverlay {
    /// Resolves the flag from an environment lookup, injectable for tests the same way
    /// [`crate::save_store::resolve_save_directory`] takes its `environment` closure.
    pub(crate) fn from_environment(environment: impl Fn(&str) -> Option<OsString>) -> Self {
        Self(environment(crate::env_switches::DEBUG_COLLISION).is_some())
    }

    #[cfg(test)]
    pub(crate) const fn enabled(self) -> bool {
        self.0
    }
}

pub(crate) struct WorldDebugOverlayPlugin;

impl Plugin for WorldDebugOverlayPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DebugCollisionOverlay::from_environment(|name| {
            std::env::var_os(name)
        }))
        .add_systems(
            Update,
            draw_debug_overlay
                .run_if(|overlay: Res<DebugCollisionOverlay>| overlay.0)
                .run_if(in_state(AppState::World)),
        );
    }
}

fn draw_debug_overlay(
    maps: Res<Assets<TmxGroundAsset>>,
    render: Res<StaticMapRenderState>,
    players: Query<&WorldPlayerMotion, With<WorldPlayer>>,
    npcs: Query<&WorldNpc>,
    enemies: Query<&WorldEnemy>,
    mut gizmos: Gizmos,
) {
    if let Some(map) = render.map(&maps)
        && let Ok(portals) = runtime_portals(map.document())
    {
        for portal in &portals {
            let bounds = portal.bounds();
            let (width, height) = effective_portal_size(bounds.width, bounds.height);
            draw_pixel_rect(&mut gizmos, bounds.x, bounds.y, width, height, PORTAL_COLOR);
        }
    }

    for motion in &players {
        let rect = motion.collision_rect();
        draw_pixel_rect(
            &mut gizmos,
            f64::from(rect.x),
            f64::from(rect.y),
            f64::from(rect.width),
            f64::from(rect.height),
            PLAYER_COLOR,
        );
    }

    for npc in &npcs {
        let rect = npc.collision_rect();
        draw_pixel_rect(
            &mut gizmos,
            f64::from(rect.x),
            f64::from(rect.y),
            f64::from(rect.width),
            f64::from(rect.height),
            NPC_COLOR,
        );
    }

    for marker in enemies.iter().filter_map(WorldEnemy::debug_marker) {
        let (contact, chase) = enemy_marker_rects(marker);
        draw_pixel_rect(
            &mut gizmos,
            contact.0,
            contact.1,
            contact.2,
            contact.3,
            enemy_color(marker),
        );
        if let Some((x, y, width, height)) = chase {
            draw_pixel_rect(&mut gizmos, x, y, width, height, CHASE_RANGE_COLOR);
        }
    }
}

type PixelRect = (f64, f64, f64, f64);

fn enemy_color(marker: EnemyDebugMarker) -> Color {
    if marker.boss {
        BOSS_COLOR
    } else if marker.chasing {
        CHASING_ENEMY_COLOR
    } else {
        ENEMY_COLOR
    }
}

/// The contact rect, and the square the player's collision-rect center must enter to start a
/// chase. The simulation compares sprite top-left corners by Chebyshev tile distance; player and
/// enemy share one collision offset, so that is the same square around the contact-rect center.
fn enemy_marker_rects(marker: EnemyDebugMarker) -> (PixelRect, Option<PixelRect>) {
    let contact = marker.contact;
    let chase = (marker.chase_range_tiles > 0).then(|| {
        let reach = marker.chase_range_tiles as f32 * crate::tile_coordinates::TILE_SIZE as f32;
        let center_x = contact.x + contact.width / 2.0;
        let center_y = contact.y + contact.height / 2.0;
        (
            f64::from(center_x - reach),
            f64::from(center_y - reach),
            f64::from(2.0 * reach),
            f64::from(2.0 * reach),
        )
    });
    let contact = (
        f64::from(contact.x),
        f64::from(contact.y),
        f64::from(contact.width),
        f64::from(contact.height),
    );
    (contact, chase)
}

/// `_render_portal_debug`'s `w = portal.width if portal.width > 0 else 4` (and the same for
/// height): a zero-size Tiled point object still shows as a visible 4x4 box.
fn effective_portal_size(width: f64, height: f64) -> (f64, f64) {
    let effective = |value: f64| {
        if value > 0.0 {
            value
        } else {
            POINT_PORTAL_SIZE
        }
    };
    (effective(width), effective(height))
}

/// Converts a top-left source-pixel rectangle to the Bevy-world center/size `Gizmos::rect_2d`
/// expects, using the same `x` unchanged / `y` negated axis convention as every other World
/// renderer.
fn pixel_rect_to_world(x: f64, y: f64, width: f64, height: f64) -> (Vec2, Vec2) {
    let size = Vec2::new(width as f32, height as f32);
    let center = Vec2::new(x as f32 + size.x / 2.0, -(y as f32) - size.y / 2.0);
    (center, size)
}

fn draw_pixel_rect(gizmos: &mut Gizmos, x: f64, y: f64, width: f64, height: f64, color: Color) {
    let (center, size) = pixel_rect_to_world(x, y, width, height);
    gizmos.rect_2d(center, size, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_is_off_by_default_and_on_only_when_the_env_var_is_set() {
        assert!(!DebugCollisionOverlay::from_environment(|_| None).enabled());
        assert!(
            DebugCollisionOverlay::from_environment(|name| (name
                == crate::env_switches::DEBUG_COLLISION)
                .then(|| OsString::from("1")))
            .enabled()
        );
        // Any value at all turns it on, matching `RPG_S1_MUTE_AUDIO`'s `is_some()` check.
        assert!(
            DebugCollisionOverlay::from_environment(|name| (name
                == crate::env_switches::DEBUG_COLLISION)
                .then(|| OsString::from("")))
            .enabled()
        );
        // A different variable being set must not turn the overlay on.
        assert!(
            !DebugCollisionOverlay::from_environment(|name| (name
                == crate::env_switches::MUTE_AUDIO)
                .then(|| OsString::from("1")))
            .enabled()
        );
    }

    #[test]
    fn point_portals_render_as_a_four_pixel_box_like_the_source() {
        assert_eq!(effective_portal_size(0.0, 0.0), (4.0, 4.0));
        assert_eq!(effective_portal_size(53.9015, 0.0), (53.9015, 4.0));
        assert_eq!(effective_portal_size(53.9015, 9.59847), (53.9015, 9.59847));
    }

    #[test]
    fn enemy_markers_show_the_contact_rect_and_a_chase_square_around_its_center() {
        let contact = crate::world_player::CharacterCollisionRect {
            x: 100.0,
            y: 200.0,
            width: 20.0,
            height: 10.0,
        };
        let roaming = EnemyDebugMarker {
            contact,
            boss: false,
            chasing: false,
            chase_range_tiles: 3,
        };
        let (rect, chase) = enemy_marker_rects(roaming);
        assert_eq!(rect, (100.0, 200.0, 20.0, 10.0));
        // Center (110, 205), reach 3 tiles = 96 px each way.
        assert_eq!(chase, Some((14.0, 109.0, 192.0, 192.0)));
        assert_eq!(enemy_color(roaming), ENEMY_COLOR);
        let chasing = EnemyDebugMarker {
            chasing: true,
            ..roaming
        };
        assert_eq!(enemy_color(chasing), CHASING_ENEMY_COLOR);
        let boss = EnemyDebugMarker {
            boss: true,
            chase_range_tiles: 0,
            ..roaming
        };
        assert_eq!(enemy_marker_rects(boss).1, None, "bosses never chase");
        assert_eq!(enemy_color(boss), BOSS_COLOR);
    }

    #[test]
    fn pixel_rect_center_negates_y_like_every_other_world_renderer() {
        let (center, size) = pixel_rect_to_world(69.4546, 124.818, 53.9015, 9.59847);
        assert_eq!(size, Vec2::new(53.9015, 9.59847));
        assert_eq!(
            center,
            Vec2::new(69.4546 + 53.9015 / 2.0, -(124.818 + 9.59847 / 2.0))
        );
    }
}
