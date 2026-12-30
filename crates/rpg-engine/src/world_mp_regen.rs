//! Out-of-battle MP regeneration while the party walks or rests in the World.
//!
//! Rates come from `balance.yaml`'s `mp_regen` group ([`MpRegenBalance`]). A step is one tile of
//! the player's actual displacement, so walking into a wall earns nothing. A map with wandering
//! enemies ticks on steps while walking and on a slower elapsed-time rate while standing still; a
//! safe map (no encounter zone: towns and interiors) ticks faster on steps and also on elapsed
//! time, so standing in town refills MP. Nothing ticks while an overlay owns the screen, during a
//! map transition, or while the player has paused, and a knocked-out member never regenerates.

use bevy::prelude::*;
use rpg_content::scenario_balance::{BalanceData, MpRegenBalance};

use crate::{
    app_state::AppState, game_state::GameState, runtime_member::RuntimeMember,
    scenario_new_game_assets::ActiveNewGameInputs, tile_coordinates::TILE_SIZE,
    world_encounter::WorldEncounterState, world_player::WorldPlayerMotion,
};

const STEP_PIXELS: f32 = TILE_SIZE as f32;
/// A larger single-frame displacement is a warp or scripted placement, not walking.
const MAX_WALKED_PIXELS_PER_FRAME: f32 = STEP_PIXELS * 2.0;

pub(crate) struct WorldMpRegenPlugin;

impl Plugin for WorldMpRegenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MpRegenClock>()
            .add_systems(OnEnter(AppState::World), reset_mp_regen_clock)
            .add_systems(
                Update,
                regenerate_party_mana
                    .run_if(in_state(AppState::World))
                    .run_if(crate::world_pause::world_simulation_running),
            );
    }
}

/// Partial progress toward the next tick. Not saved: at most one tick is lost across a load.
#[derive(Clone, Debug, Default, PartialEq, Resource)]
pub(crate) struct MpRegenClock {
    map_id: Option<String>,
    last_top_left: Option<Vec2>,
    walked_pixels: f32,
    rested_seconds: f32,
}

impl MpRegenClock {
    /// Advances the clock by one frame and returns how many ticks completed.
    ///
    /// `safe` is `None` while the map's encounters are still loading; the position is tracked
    /// but nothing accrues. Entering a different map discards partial progress.
    fn advance(
        &mut self,
        map_id: &str,
        top_left: Vec2,
        delta_seconds: f32,
        safe: Option<bool>,
        balance: &MpRegenBalance,
    ) -> u32 {
        if self.map_id.as_deref() != Some(map_id) {
            *self = Self {
                map_id: Some(map_id.to_owned()),
                last_top_left: Some(top_left),
                ..Self::default()
            };
            return 0;
        }
        let walked = self
            .last_top_left
            .replace(top_left)
            .map_or(0.0, |last| last.distance(top_left));
        let Some(safe) = safe else {
            return 0;
        };
        if walked <= MAX_WALKED_PIXELS_PER_FRAME {
            self.walked_pixels += walked;
        }
        let steps_per_tick = if safe {
            balance.safe_steps_per_tick.get()
        } else {
            balance.field_steps_per_tick.get()
        };
        let pixels_per_tick = STEP_PIXELS * steps_per_tick as f32;
        let mut ticks = 0;
        while self.walked_pixels >= pixels_per_tick {
            self.walked_pixels -= pixels_per_tick;
            ticks += 1;
        }
        if safe {
            let seconds_per_tick = balance.safe_seconds_per_tick.get() as f32;
            self.rested_seconds += delta_seconds;
            while self.rested_seconds >= seconds_per_tick {
                self.rested_seconds -= seconds_per_tick;
                ticks += 1;
            }
        } else if walked == 0.0 {
            let seconds_per_tick = balance.field_seconds_per_tick.get() as f32;
            self.rested_seconds += delta_seconds;
            while self.rested_seconds >= seconds_per_tick {
                self.rested_seconds -= seconds_per_tick;
                ticks += 1;
            }
        } else {
            // Walking already earns field MP on tile steps; keep stationary recovery distinct.
            self.rested_seconds = 0.0;
        }
        ticks
    }
}

/// Applies exact percentage recovery; the member retains fractional MP between ticks.
fn regenerate(member: &mut RuntimeMember, ticks: u32, balance: &MpRegenBalance) {
    member.regenerate_mana_percent(balance.max_percent_per_tick.get(), ticks);
}

fn reset_mp_regen_clock(mut clock: ResMut<MpRegenClock>) {
    *clock = MpRegenClock::default();
}

fn regenerate_party_mana(
    time: Res<Time>,
    balances: Res<Assets<BalanceData>>,
    active: Res<ActiveNewGameInputs>,
    encounters: Option<Res<WorldEncounterState>>,
    players: Query<&WorldPlayerMotion>,
    game: Option<ResMut<GameState>>,
    mut clock: ResMut<MpRegenClock>,
) {
    let Some(mut game) = game else {
        return;
    };
    let Ok(motion) = players.single() else {
        return;
    };
    // Borrowed from `game`; the borrow ends at `advance`, before `party_mut` below.
    let Some(map_id) = game.map().current() else {
        return;
    };
    let balance = active.balance(&balances).map_or_else(
        || BalanceData::default().mp_regen,
        |balance| balance.mp_regen.clone(),
    );
    let safe = encounters
        .as_deref()
        .and_then(|state| state.ambient_encounters(map_id.as_str()))
        .map(|ambient| !ambient);
    let ticks = clock.advance(
        map_id.as_str(),
        motion.top_left(),
        time.delta_secs(),
        safe,
        &balance,
    );
    if ticks == 0 {
        return;
    }
    for member in game.party_mut().members_mut() {
        regenerate(member, ticks, &balance);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exactly representable, so ten seconds of frames sum to exactly ten.
    const FRAME: f32 = 1.0 / 64.0;

    fn walk(clock: &mut MpRegenClock, map: &str, from: Vec2, tiles: u32, safe: bool) -> u32 {
        let balance = MpRegenBalance::default();
        let mut ticks = 0;
        let mut at = from;
        // Five pixels a frame, the player's walking speed.
        for _ in 0..(tiles * 32 / 5 + 1) {
            at.x += 5.0;
            ticks += clock.advance(map, at, 0.0, Some(safe), &balance);
        }
        ticks
    }

    fn started(map: &str) -> MpRegenClock {
        let mut clock = MpRegenClock::default();
        clock.advance(
            map,
            Vec2::ZERO,
            0.0,
            Some(false),
            &MpRegenBalance::default(),
        );
        clock
    }

    #[test]
    fn field_steps_tick_every_eight_tiles_and_safe_steps_every_four() {
        assert_eq!(walk(&mut started("zone"), "zone", Vec2::ZERO, 16, false), 2);
        assert_eq!(walk(&mut started("town"), "town", Vec2::ZERO, 16, true), 4);
    }

    #[test]
    fn standing_still_ticks_at_field_and_safe_map_rates() {
        let balance = MpRegenBalance::default();
        for (safe, expected) in [(false, 2), (true, 5)] {
            let mut clock = started("map");
            let ticks: u32 = (0..640)
                .map(|_| clock.advance("map", Vec2::ZERO, FRAME, Some(safe), &balance))
                .sum();
            assert_eq!(ticks, expected, "safe = {safe}");
        }
    }

    #[test]
    fn field_rest_restarts_after_walking_and_uses_the_authored_interval() {
        let balance = MpRegenBalance {
            field_seconds_per_tick: rpg_content::scenario_class::PositiveFinite::new(3.0).unwrap(),
            ..MpRegenBalance::default()
        };
        let mut clock = started("field");
        assert_eq!(
            clock.advance("field", Vec2::ZERO, 2.5, Some(false), &balance),
            0
        );
        let at = Vec2::new(5.0, 0.0);
        assert_eq!(clock.advance("field", at, 0.5, Some(false), &balance), 0);
        assert_eq!(clock.advance("field", at, 2.5, Some(false), &balance), 0);
        assert_eq!(clock.advance("field", at, 0.5, Some(false), &balance), 1);
        assert_eq!(
            clock.walked_pixels, 5.0,
            "rest does not erase walking progress"
        );
        clock.advance("house", at, 0.0, Some(false), &balance);
        assert_eq!(
            clock.rested_seconds, 0.0,
            "map changes discard rest progress"
        );
    }

    #[test]
    fn unresolved_encounters_accrue_nothing_but_keep_tracking_position() {
        let balance = MpRegenBalance::default();
        let mut clock = started("map");
        assert_eq!(
            clock.advance("map", Vec2::new(500.0, 0.0), 30.0, None, &balance),
            0
        );
        assert_eq!(clock.walked_pixels, 0.0);
        assert_eq!(clock.rested_seconds, 0.0);
        assert_eq!(clock.last_top_left, Some(Vec2::new(500.0, 0.0)));
    }

    #[test]
    fn warps_and_map_changes_earn_no_steps() {
        let balance = MpRegenBalance::default();
        let mut clock = started("zone");
        clock.advance("zone", Vec2::new(100.0, 0.0), 0.0, Some(false), &balance);
        assert_eq!(clock.walked_pixels, 0.0, "a 100px jump is a warp");

        clock.advance("zone", Vec2::new(130.0, 0.0), 0.0, Some(false), &balance);
        assert_eq!(clock.walked_pixels, 30.0);
        clock.advance("cave", Vec2::new(900.0, 0.0), 0.0, Some(false), &balance);
        assert_eq!(
            clock.walked_pixels, 0.0,
            "a new map discards partial progress"
        );
    }

    fn member(health: u32, mana: u32, max_mana: u32) -> RuntimeMember {
        let parts = crate::runtime_member::RuntimeMemberParts {
            id: "mage".to_owned(),
            name: "Mage".to_owned(),
            protagonist: false,
            class_id: "mage".to_owned(),
            level: 1,
            experience: 0,
            experience_next: 10,
            health,
            max_health: 10,
            mana,
            max_mana,
            stats: [1, 1, 1, 1],
            row: crate::scenario_party::PartyRow::Back,
            tactics: crate::battle_tactics::BattleTactics::default(),
            equipment: Default::default(),
            status_effects: Vec::new(),
            favorites: Vec::new(),
            ability_uses: Default::default(),
        };
        RuntimeMember::try_from_saved(parts, &BalanceData::default().progression)
            .expect("valid member")
    }

    #[test]
    fn ticks_carry_fractional_mp_instead_of_rounding_each_tick() {
        let balance = MpRegenBalance::default();
        let mut small = member(10, 0, 20);
        regenerate(&mut small, 3, &balance);
        assert_eq!(small.mana(), 0);
        regenerate(&mut small, 2, &balance);
        assert_eq!(small.mana(), 1);

        let mut large = member(10, 0, 640);
        regenerate(&mut large, 2, &balance);
        assert_eq!(large.mana(), 12);
        regenerate(&mut large, 1, &balance);
        assert_eq!(large.mana(), 19);

        let mut nearly_full = member(10, 19, 20);
        regenerate(&mut nearly_full, 5, &balance);
        assert_eq!(nearly_full.mana(), 20, "never past max");
    }

    #[test]
    fn a_knocked_out_member_does_not_regenerate() {
        let mut fallen = member(0, 0, 20);
        regenerate(&mut fallen, 10, &MpRegenBalance::default());
        assert_eq!(fallen.mana(), 0);
    }

    #[test]
    fn every_pool_size_refills_in_exactly_one_hundred_ticks() {
        let balance = MpRegenBalance::default();
        for max_mana in [1, 10, 12, 18, 20, 50, 199, 200, 640, 800, u32::MAX] {
            let mut actor = member(10, 0, max_mana);
            for tick in 1..=100 {
                regenerate(&mut actor, 1, &balance);
                let expected = (u64::from(max_mana) * tick / 100) as u32;
                assert_eq!(actor.mana(), expected, "max MP {max_mana}, tick {tick}");
                assert_eq!(actor.mana() == max_mana, tick == 100);
            }
        }
    }

    #[test]
    fn fractional_mp_survives_map_changes_and_returning_from_battle() {
        let balance = MpRegenBalance::default();
        let mut actor = member(10, 0, 50);
        let mut clock = started("field");
        let ticks = clock.advance("field", Vec2::ZERO, 5.0, Some(false), &balance);
        regenerate(&mut actor, ticks, &balance);
        assert_eq!(actor.mana(), 0);

        clock.advance("cave", Vec2::ZERO, 0.0, Some(false), &balance);
        // Returning from battle resets the world clock and synchronizes whole MP only.
        clock = MpRegenClock::default();
        actor.sync_battle_pools(10, 0);
        clock.advance("cave", Vec2::ZERO, 0.0, Some(false), &balance);
        let ticks = clock.advance("cave", Vec2::ZERO, 5.0, Some(false), &balance);
        regenerate(&mut actor, ticks, &balance);
        assert_eq!(actor.mana(), 1);
    }

    #[test]
    fn members_keep_independent_fractional_progress() {
        let balance = MpRegenBalance::default();
        let mut first = member(10, 0, 50);
        let mut second = member(10, 0, 20);
        for _ in 0..5 {
            regenerate(&mut first, 1, &balance);
            regenerate(&mut second, 1, &balance);
        }
        assert_eq!(first.mana(), 2);
        assert_eq!(second.mana(), 1);
    }

    #[test]
    fn custom_percent_and_batched_ticks_preserve_exact_recovery() {
        let balance = MpRegenBalance {
            max_percent_per_tick: rpg_content::scenario_balance::PositiveInteger::new(3).unwrap(),
            ..MpRegenBalance::default()
        };
        let mut batched = member(10, 0, 17);
        let mut separate = batched.clone();
        regenerate(&mut batched, 17, &balance);
        for _ in 0..17 {
            regenerate(&mut separate, 1, &balance);
        }
        assert_eq!(batched.mana(), 8);
        assert_eq!(batched, separate);
        regenerate(&mut batched, u32::MAX, &balance);
        assert_eq!(batched.mana(), 17);
    }

    #[test]
    fn full_mp_discards_fractional_credit_and_cannot_bank_recovery() {
        let balance = MpRegenBalance::default();
        for recovery in [0, 1, 2] {
            let mut actor = member(10, 0, 50);
            regenerate(&mut actor, 1, &balance);
            match recovery {
                0 => {
                    actor.restore_mana(50);
                }
                1 => actor.recover_at_inn(),
                _ => actor.sync_battle_pools(10, 50),
            }
            regenerate(&mut actor, 7, &balance);
            actor.spend_mana(50);
            regenerate(&mut actor, 1, &balance);
            assert_eq!(actor.mana(), 0);
            regenerate(&mut actor, 1, &balance);
            assert_eq!(actor.mana(), 1);
        }
    }

    #[test]
    fn knockout_pauses_fractional_recovery_and_zero_mp_pools_stay_zero() {
        let balance = MpRegenBalance::default();
        let mut actor = member(10, 0, 50);
        regenerate(&mut actor, 1, &balance);
        actor.apply_damage(10);
        regenerate(&mut actor, 1, &balance);
        actor.revive(1.0);
        regenerate(&mut actor, 1, &balance);
        assert_eq!(actor.mana(), 1);

        let mut no_mp = member(10, 0, 0);
        regenerate(&mut no_mp, 100, &balance);
        assert_eq!(no_mp.mana(), 0);
    }
}
