use super::*;
use crate::battle::rewards::commit_ability_casts;

fn caster_with(id: &str, abilities: &[&str]) -> BattleCombatant {
    let mut caster = actor(BattleSide::Party, 0, 10, 40);
    caster.id = id.to_owned();
    caster.name = "Aric".to_owned();
    caster.class_id = "hero".to_owned();
    caster.magic_resistance = 15;
    caster.mana = 200;
    caster.max_mana = 200;
    caster.abilities = abilities.iter().map(|id| ability(id)).collect();
    caster
}

fn casts(state: &BattleState, member: &str, ability: &str) -> u32 {
    state
        .ability_casts
        .get(member)
        .and_then(|casts| casts.get(ability))
        .copied()
        .unwrap_or(0)
}

#[test]
fn each_resolved_party_cast_counts_once_whatever_its_targets() {
    let caster = caster_with("aric", &["fire_bolt", "flame_wall"]);
    let enemies = [
        actor(BattleSide::Enemy, 0, 1, 500),
        actor(BattleSide::Enemy, 1, 1, 500),
    ];
    let mut state = state_with(vec![caster, enemies[0].clone(), enemies[1].clone()]);
    let mut rng = GameplayRng::from_seed(5);

    resolve_ability(
        &mut state,
        CombatantKey::party(0),
        0,
        &[CombatantKey::enemy(0)],
        &mut rng,
    )
    .unwrap();
    // A group spell hits two enemies but is one cast.
    resolve_ability(
        &mut state,
        CombatantKey::party(0),
        1,
        &[CombatantKey::enemy(0), CombatantKey::enemy(1)],
        &mut rng,
    )
    .unwrap();
    resolve_ability(
        &mut state,
        CombatantKey::party(0),
        1,
        &[CombatantKey::enemy(0), CombatantKey::enemy(1)],
        &mut rng,
    )
    .unwrap();
    assert_eq!(casts(&state, "aric", "fire_bolt"), 1);
    assert_eq!(casts(&state, "aric", "flame_wall"), 2);

    // A refused cast (bad target, then no MP) is not a use.
    assert!(
        resolve_ability(
            &mut state,
            CombatantKey::party(0),
            0,
            &[CombatantKey::party(0)],
            &mut rng
        )
        .is_err()
    );
    state.actor_mut(CombatantKey::party(0)).unwrap().mana = 0;
    assert!(
        resolve_ability(
            &mut state,
            CombatantKey::party(0),
            0,
            &[CombatantKey::enemy(0)],
            &mut rng
        )
        .is_err()
    );
    assert_eq!(casts(&state, "aric", "fire_bolt"), 1);
}

#[test]
fn victory_commits_casts_once_and_names_each_rank_reached() {
    let (mut game, balance) = reward_game();
    let catalog = FieldMenuCatalog::production_class_fixture();
    game.party_mut()
        .member_mut("aric")
        .unwrap()
        .add_ability_uses("power_strike", 7);
    let aric = caster_with("aric", &["power_strike"]);
    let mut state = state_with(vec![aric, reward_enemy("goblin", 0)]);
    state
        .ability_casts
        .entry("aric".to_owned())
        .or_default()
        .insert("power_strike".to_owned(), 1);

    let rewards = apply_rewards(&mut state, &mut game, &catalog, &balance, None, &[]).unwrap();
    let aric = game.party().member("aric").unwrap();
    assert_eq!(aric.ability_use_count("power_strike"), 8);
    assert_eq!(
        rewards.members[0]
            .rank_ups
            .iter()
            .map(|rank_up| (
                rank_up.ability_id.as_str(),
                rank_up.line(),
                rank_up.rank_from
            ))
            .collect::<Vec<_>>(),
        [(
            "power_strike",
            "Radiant Strike reached Bronze".to_owned(),
            1
        )]
    );
    assert!(
        rewards
            .log_lines()
            .contains(&"Radiant Strike reached Bronze!".to_owned())
    );
    assert!(state.ability_casts.is_empty());

    // Defeat or escape after that adds nothing twice.
    commit_ability_casts(&mut state, &mut game);
    assert_eq!(
        game.party()
            .member("aric")
            .unwrap()
            .ability_use_count("power_strike"),
        8
    );
}

#[test]
fn defeat_and_escape_keep_the_casts_too() {
    let (mut game, _) = reward_game();
    let aric = caster_with("aric", &["power_strike"]);
    let mut state = state_with(vec![aric, actor(BattleSide::Enemy, 0, 1, 50)]);
    state
        .ability_casts
        .entry("aric".to_owned())
        .or_default()
        .insert("power_strike".to_owned(), 3);
    commit_ability_casts(&mut state, &mut game);
    commit_ability_casts(&mut state, &mut game);
    assert_eq!(
        game.party()
            .member("aric")
            .unwrap()
            .ability_use_count("power_strike"),
        3
    );
}

#[test]
fn the_tally_is_a_pure_function_of_the_resolved_casts() {
    // Replays feed the same inputs through the same resolver and RNG, so the same casts give the
    // same counts: nothing else (frame timing, UI state) feeds the tally.
    let run = || {
        let caster = caster_with("aric", &["fire_bolt", "flame_wall"]);
        let mut state = state_with(vec![
            caster,
            actor(BattleSide::Enemy, 0, 1, 900),
            actor(BattleSide::Enemy, 1, 1, 900),
        ]);
        let mut rng = GameplayRng::from_seed(11);
        for turn in 0..12 {
            let (index, targets) = if turn % 3 == 0 {
                (1, vec![CombatantKey::enemy(0), CombatantKey::enemy(1)])
            } else {
                (0, vec![CombatantKey::enemy(turn % 2)])
            };
            resolve_ability(
                &mut state,
                CombatantKey::party(0),
                index,
                &targets,
                &mut rng,
            )
            .unwrap();
        }
        (state.ability_casts.clone(), rng.state())
    };
    let (first, rng) = run();
    assert_eq!(run(), (first.clone(), rng));
    assert_eq!(first["aric"]["fire_bolt"], 8);
    assert_eq!(first["aric"]["flame_wall"], 4);
}

/// A one-member party whose Aric has `uses` casts of each listed ability.
fn ranked_state(abilities: &[&str], uses: u32, mana: u32) -> BattleState {
    let (mut game, balance) = reward_game();
    let member = game.party_mut().member_mut("aric").unwrap();
    for id in abilities {
        member.add_ability_uses(id, uses);
    }
    let mut caster = caster_with("aric", abilities);
    caster.mana = mana;
    let mut enemy = actor(BattleSide::Enemy, 0, 1, 500);
    enemy.magic_resistance = 3;
    let mut state = state_with(vec![caster, enemy]);
    state.apply_ability_ranks(game.party(), &balance.ability_ranks);
    state
}

#[test]
fn battle_entry_ranks_party_abilities_from_saved_casts_and_leaves_enemies_alone() {
    let state = ranked_state(&["power_strike", "fire_bolt"], 25, 50);
    let aric = state.actor(CombatantKey::party(0)).unwrap();
    assert_eq!(aric.ability_ranks, [3, 3]);
    assert_eq!(
        aric.abilities[0].mp_cost,
        ability("power_strike").mp_cost - 1
    );
    assert_eq!(aric.abilities[1].mp_cost, 3);
    let crate::scenario_class::AbilityKind::Physical(physical) = &aric.abilities[0].kind else {
        panic!("power_strike is physical");
    };
    assert!((physical.damage_coeff.get() - 1.5 * 1.2).abs() < 1e-9);
    assert!(
        state
            .actor(CombatantKey::enemy(0))
            .unwrap()
            .ability_ranks
            .is_empty()
    );

    let fresh = ranked_state(&["fire_bolt"], 7, 50);
    let aric = fresh.actor(CombatantKey::party(0)).unwrap();
    assert_eq!(aric.ability_ranks, [1]);
    assert_eq!(aric.abilities[0], ability("fire_bolt"));
}

#[test]
fn a_ranked_spell_hits_harder_and_charges_less_mp() {
    let cast = |uses: u32| {
        let mut state = ranked_state(&["fire_bolt"], uses, 30);
        let events = resolve_ability(
            &mut state,
            CombatantKey::party(0),
            0,
            &[CombatantKey::enemy(0)],
            &mut GameplayRng::from_seed(2),
        )
        .unwrap();
        let [BattleEvent::MagicDamage { amount, .. }] = events.as_slice() else {
            panic!("one magic hit");
        };
        (*amount, state.actor(CombatantKey::party(0)).unwrap().mana)
    };
    // INT 15 x coefficient, less the target's 3 magic resistance.
    assert_eq!(cast(0), (12, 26));
    assert_eq!(cast(8), (13, 26));
    assert_eq!(cast(25), (15, 27));
    assert_eq!(cast(90), (18, 27));
}

#[test]
fn a_higher_status_chance_draws_the_same_random_numbers() {
    let rng_after = |uses: u32| {
        let mut state = ranked_state(&["fireball"], uses, 50);
        let mut rng = GameplayRng::from_seed(9);
        resolve_ability(
            &mut state,
            CombatantKey::party(0),
            0,
            &[CombatantKey::enemy(0)],
            &mut rng,
        )
        .unwrap();
        rng.state()
    };
    assert_eq!(rng_after(0), rng_after(90));
}

#[test]
fn auto_battle_plans_with_the_ranked_mp_cost() {
    use crate::battle::party_ai::{AutoAction, plan_auto_action};
    use crate::battle_tactics::AutoCommand;

    // Fire Bolt costs 4 at rank I and 3 from rank III; Aric has 3 MP.
    let plan = |uses: u32| {
        let state = ranked_state(&["fire_bolt"], uses, 3);
        plan_auto_action(
            &state,
            CombatantKey::party(0),
            AutoCommand::Spell,
            &[],
            &mut GameplayRng::from_seed(1),
        )
    };
    assert!(matches!(plan(0), Some(AutoAction::Attack(_))));
    assert!(matches!(
        plan(25),
        Some(AutoAction::Ability { index: 0, .. })
    ));
}
