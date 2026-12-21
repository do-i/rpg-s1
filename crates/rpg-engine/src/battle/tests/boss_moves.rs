use super::*;
use crate::battle::enemy_ai::resolve_enemy_turn;

const MARSHAL: &str = "cinder_marshal";
const JUDICATOR: &str = "fallen_angel_red_judicator";
const CROWN: &str = "hearth_effigy_ashen_crown";
const DOCTOR: &str = "ratkin_plague_doctor_black_mask_doctor";
const CAPTAIN: &str = "pirate_captain_eyepatch_captain";
const CHIEF: &str = "wartotaur_warlord_blackhorn_chief";
const SHAMAN: &str = "troll_shaman_base";

// Isolate the authored move without changing its conditions, targeting or effects.
fn cast(boss: &str, ability: &str) -> BattleState {
    let mut behavior = if boss == "troll_berserker_stone_troll" {
        EnemyCatalogFile::from_yaml_stream(include_str!(scenario_file!(
            "data/enemies/enemies_rank_1_SS.yaml"
        )))
        .unwrap()
        .0
        .into_iter()
        .find(|enemy| enemy.id == boss)
        .unwrap()
        .behavior
    } else {
        let path = std::path::Path::new(scenario_file!("data/enemies/boss_move_sets"))
            .join(format!("{boss}.yaml"));
        enemy_behavior(&std::fs::read_to_string(path).unwrap())
    };
    let EnemyBehavior::Inline { ai, .. } = &mut behavior else {
        unreachable!()
    };
    ai.moves
        .retain(|movement| matches!(movement, EnemyMove::Ability {id,..} if id==ability));
    assert!(!ai.moves.is_empty());
    let mut enemy = actor(BattleSide::Enemy, 0, 50, 1000);
    enemy.health = 200;
    enemy.attack = 100;
    enemy.defense = 100;
    enemy.magic_resistance = 100;
    enemy.behavior = Some(behavior);
    let mut state = state_with(vec![
        actor(BattleSide::Party, 0, 5, 1000),
        actor(BattleSide::Party, 1, 3, 1000),
        enemy,
    ]);
    state.turn_count = 60;
    resolve_enemy_turn(&mut state, &mut GameplayRng::from_seed(3));
    assert!(
        state.transcript.iter().any(|entry| entry.contains(ability)),
        "{boss} {ability}"
    );
    state
}

#[test]
fn shipped_wards_modify_only_the_caster_until_expiry() {
    for (boss, id, stats, turns) in [
        (MARSHAL, "soul_barrier", (100, 120, 140), 2),
        (JUDICATOR, "soul_barrier", (100, 120, 140), 2),
        (CROWN, "soul_barrier", (100, 120, 140), 2),
        (
            "troll_berserker_stone_troll",
            "granite_hide",
            (100, 130, 100),
            2,
        ),
        (CAPTAIN, "ice_shield", (100, 130, 100), 2),
        (DOCTOR, "iron_shell", (100, 140, 100), 3),
        (SHAMAN, "veil_mist", (100, 100, 130), 2),
        (CHIEF, "heat_scale", (120, 100, 100), 2),
    ] {
        let mut state = cast(boss, id);
        for member in &state.combatants[..2] {
            assert_eq!(member.health, 1000);
            assert!(member.status_effects.is_empty());
        }
        let enemy = state.actor_mut(CombatantKey::enemy(0)).unwrap();
        for _ in 0..turns {
            assert_eq!(enemy.health, 200);
            assert_eq!(
                (
                    enemy.effective_attack(),
                    enemy.effective_defense(),
                    enemy.effective_magic_resistance()
                ),
                stats,
                "{boss}"
            );
            enemy.tick_statuses();
        }
        assert!(enemy.status_effects.is_empty());
        assert_eq!(enemy.health, 200);
    }
}

#[test]
fn shipped_reanimate_heals_ten_percent_of_max_once_even_while_below_half() {
    let state = cast("orc_shaman_red_hood_shaman", "reanimate");
    let enemy = state.actor(CombatantKey::enemy(0)).unwrap();
    assert_eq!(enemy.health, 300);
    assert!(
        state.combatants[..2]
            .iter()
            .all(|actor| actor.health == 1000)
    );
    assert_eq!(
        pick_enemy_action(enemy, &state, &mut GameplayRng::from_seed(1)),
        EnemyAction::Attack
    );
    assert!(state.feedback_events.contains(&BattleEvent::Heal {
        source: enemy.key,
        target: enemy.key,
        amount: 100,
        revived: false
    }));
}

#[test]
fn shipped_attacks_scale_damage_and_hit_the_intended_party_members() {
    // Physical margin is 97. Magic uses scaled attack against 2 MRES.
    for (boss, id, amount, all) in [
        (MARSHAL, "dark_wave", 116, true),
        (JUDICATOR, "dark_wave", 116, true),
        (CROWN, "dark_wave", 116, true),
        (JUDICATOR, "shadow_slash", 145, false),
        (CROWN, "shadow_slash", 145, false),
        ("wolf_beast_black_fur", "maul", 145, false),
        ("titch_the_ticker", "poison_tail", 116, false),
        ("titch_the_ticker", "wing_slash", 77, true),
        ("titch_the_ticker", "dive_bomb", 194, false),
        (DOCTOR, "claw_crush", 126, false),
        (DOCTOR, "bubble_spray", 77, true),
        (CAPTAIN, "frost_breath", 88, true),
        (CAPTAIN, "blizzard_roar", 118, true),
        (CHIEF, "flame_breath", 98, true),
        (CHIEF, "inferno", 148, true),
        (SHAMAN, "dark_drain", 150, false),
    ] {
        let state = cast(boss, id);
        let mut hits = [0, 1].map(|i| 1000 - state.actor(CombatantKey::party(i)).unwrap().health);
        hits.sort();
        assert_eq!(hits, [if all { amount } else { 0 }, amount], "{boss} {id}");
        assert_eq!(
            state.actor(CombatantKey::enemy(0)).unwrap().health,
            if id == "dark_drain" { 350 } else { 200 }
        );
    }
}
