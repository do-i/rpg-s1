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
        rewards.members[0].rank_ups,
        ["Radiant Strike reached Rank II"]
    );
    assert!(
        rewards
            .log_lines()
            .contains(&"Radiant Strike reached Rank II!".to_owned())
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
