use crate::{
    battle_log::LogKind,
    encounter::BattleSide,
    gameplay_rng::GameplayRng,
    scenario_class::{BuffEffect, EffectStat, EffectTarget, OngoingEffect, StatModifierEffect},
    scenario_enemy::{
        AbilityHitOutcome, AccessoryBlockedTargetOverride, EnemyAiPattern, EnemyBehavior,
        EnemyDefaultTarget, EnemyEffect, EnemyMove, EnemyMoveCondition, EnemyOverrideTarget,
        EnemyTargetOverride,
    },
};

use super::{
    action::BattleEvent,
    model::{BattleCombatant, BattlePhase, BattleState, CombatantKey},
    rules::{damage_margin, roll_succeeds},
    status::{ActiveStatus, StatusEffect},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum EnemyAction {
    Attack,
    Ability { id: String, once: bool },
}

pub(super) fn resolve_enemy_turn(state: &mut BattleState, rng: &mut GameplayRng) {
    let Some(source_key) = state.active_key() else {
        return;
    };
    let Some(source) = state.actor(source_key).cloned() else {
        return;
    };
    if source.key.side != BattleSide::Enemy {
        return;
    }
    if state.all_defeated(BattleSide::Party) {
        state.phase = BattlePhase::Defeat;
        return;
    }

    let action = pick_enemy_action(&source, state, rng);
    let ability_id = match &action {
        EnemyAction::Attack => "",
        EnemyAction::Ability { id, .. } => id,
    };
    let targets = resolve_targets(&source, state, ability_id, rng);
    let Some(&first) = targets.first() else {
        state.phase = BattlePhase::Defeat;
        return;
    };
    match action {
        EnemyAction::Attack => {
            state.resolve_physical(source_key, first, rng);
        }
        EnemyAction::Ability { id, once } => {
            resolve_enemy_ability(state, &source, &id, &targets, rng);
            if once {
                state.used_enemy_moves.insert((source_key, id));
            }
        }
    }
}

pub(super) fn pick_enemy_action(
    enemy: &BattleCombatant,
    state: &BattleState,
    rng: &mut GameplayRng,
) -> EnemyAction {
    // Silence seals every ability, exactly as it locks a party member's Spell command.
    if enemy.is_silenced() {
        return EnemyAction::Attack;
    }
    let Some((ai, _)) = inline_behavior(enemy) else {
        return EnemyAction::Attack;
    };
    let eligible = ai
        .moves
        .iter()
        .filter(|movement| {
            !move_used(movement, enemy.key, state)
                && (ai.pattern == EnemyAiPattern::Random
                    || move_condition_matches(movement, enemy, state.turn_count))
        })
        .collect::<Vec<_>>();
    pick_weighted_move(&eligible, rng).map_or(EnemyAction::Attack, enemy_action)
}

fn move_used(movement: &EnemyMove, enemy: CombatantKey, state: &BattleState) -> bool {
    match movement {
        EnemyMove::Ability { id, once: true, .. } => {
            state.used_enemy_moves.contains(&(enemy, id.clone()))
        }
        _ => false,
    }
}

fn move_condition_matches(movement: &EnemyMove, enemy: &BattleCombatant, turn_count: u32) -> bool {
    let condition = match movement {
        EnemyMove::Attack { condition, .. } | EnemyMove::Ability { condition, .. } => condition,
    };
    match condition {
        None => true,
        Some(EnemyMoveCondition::HpBelow(value)) => {
            f64::from(enemy.health) / f64::from(enemy.max_health.max(1)) < value.hp_pct_below.get()
        }
        Some(EnemyMoveCondition::TurnModulo(value)) => {
            turn_count.is_multiple_of(value.turn_mod.every.get())
        }
    }
}

fn pick_weighted_move<'a>(moves: &[&'a EnemyMove], rng: &mut GameplayRng) -> Option<&'a EnemyMove> {
    let total = moves
        .iter()
        .map(|movement| u64::from(move_weight(movement)))
        .sum::<u64>();
    if total == 0 {
        return None;
    }
    let mut roll = rng.below(total);
    for &movement in moves {
        let weight = u64::from(move_weight(movement));
        if roll < weight {
            return Some(movement);
        }
        roll -= weight;
    }
    None
}

fn move_weight(movement: &EnemyMove) -> u32 {
    match movement {
        EnemyMove::Attack { weight, .. } | EnemyMove::Ability { weight, .. } => weight.get(),
    }
}

fn enemy_action(movement: &EnemyMove) -> EnemyAction {
    match movement {
        EnemyMove::Attack { .. } => EnemyAction::Attack,
        EnemyMove::Ability { id, once, .. } => EnemyAction::Ability {
            id: id.clone(),
            once: *once,
        },
    }
}

pub(super) fn resolve_targets(
    enemy: &BattleCombatant,
    state: &BattleState,
    ability_id: &str,
    rng: &mut GameplayRng,
) -> Vec<CombatantKey> {
    let targeting = inline_behavior(enemy).map(|(_, targeting)| targeting);
    let mode = targeting
        .and_then(|targeting| {
            targeting
                .overrides
                .iter()
                .find(|override_| override_ability(override_) == ability_id)
                .map(override_target)
                .or_else(|| Some(default_target(targeting.default)))
        })
        .unwrap_or(EnemyOverrideTarget::RandomAlive);
    if mode == EnemyOverrideTarget::SelfTarget {
        return vec![enemy.key];
    }
    let living = state
        .combatants
        .iter()
        .filter(|actor| actor.key.side == BattleSide::Party && actor.is_alive())
        .collect::<Vec<_>>();
    if mode == EnemyOverrideTarget::AllParty {
        return living.into_iter().map(|actor| actor.key).collect();
    }
    let taunters = living
        .iter()
        .copied()
        .filter(|actor| actor.is_taunting())
        .collect::<Vec<_>>();
    let pool = if taunters.is_empty() {
        &living
    } else {
        &taunters
    };
    let selected = match mode {
        EnemyOverrideTarget::LowestHp => pool.iter().min_by_key(|actor| actor.health).copied(),
        EnemyOverrideTarget::HighestHp => pool.iter().max_by_key(|actor| actor.health).copied(),
        EnemyOverrideTarget::HighestDex => pool.iter().max_by_key(|actor| actor.dexterity).copied(),
        EnemyOverrideTarget::RandomAlive => pool
            .get((rng.below(pool.len().max(1) as u64)) as usize)
            .copied(),
        EnemyOverrideTarget::AllParty | EnemyOverrideTarget::SelfTarget => unreachable!(),
    };
    selected.into_iter().map(|actor| actor.key).collect()
}

fn inline_behavior(
    enemy: &BattleCombatant,
) -> Option<(
    &crate::scenario_enemy::EnemyAi,
    &crate::scenario_enemy::EnemyTargeting,
)> {
    match enemy.behavior.as_ref()? {
        EnemyBehavior::Inline { ai, targeting } => Some((ai, targeting)),
        EnemyBehavior::Referenced { .. } => None,
    }
}

fn default_target(target: EnemyDefaultTarget) -> EnemyOverrideTarget {
    match target {
        EnemyDefaultTarget::RandomAlive => EnemyOverrideTarget::RandomAlive,
        EnemyDefaultTarget::LowestHp => EnemyOverrideTarget::LowestHp,
        EnemyDefaultTarget::HighestHp => EnemyOverrideTarget::HighestHp,
    }
}

fn override_ability(target: &EnemyTargetOverride) -> &str {
    match target {
        EnemyTargetOverride::Standard(value) => &value.ability,
        EnemyTargetOverride::AccessoryBlocked(value) => &value.ability,
    }
}

fn override_target(target: &EnemyTargetOverride) -> EnemyOverrideTarget {
    match target {
        EnemyTargetOverride::Standard(value) => value.target,
        EnemyTargetOverride::AccessoryBlocked(value) => value.target,
    }
}

pub(super) fn resolve_enemy_ability(
    state: &mut BattleState,
    source: &BattleCombatant,
    ability_id: &str,
    targets: &[CombatantKey],
    rng: &mut GameplayRng,
) {
    let mut events = Vec::new();
    let configured_effect = inline_behavior(source).and_then(|(ai, _)| {
        ai.moves.iter().find_map(|movement| match movement {
            EnemyMove::Ability {
                id,
                effect: Some(effect),
                ..
            } if id == ability_id => Some(effect),
            _ => None,
        })
    });
    if let Some(EnemyEffect::SelfHeal { heal_self_pct }) = configured_effect {
        let amount = (f64::from(source.max_health) * heal_self_pct.get()) as u32;
        heal_enemy(state, source.key, amount, &mut events);
        finish_enemy_ability(state, source, ability_id, &[source.key], &events);
        return;
    }
    if let Some(EnemyEffect::SelfWard {
        self_def,
        self_mres,
        duration_turns,
    }) = configured_effect
    {
        for (stat, modifier) in [
            (EffectStat::Defense, *self_def),
            (EffectStat::MagicResistance, *self_mres),
        ] {
            let buff = BuffEffect::StatModifier(StatModifierEffect {
                target: EffectTarget::SelfTarget,
                stat,
                modifier,
                duration_turns: *duration_turns,
            });
            super::ability::apply_buff(state, source.key, source.key, &buff, &mut events);
        }
        finish_enemy_ability(state, source, ability_id, &[source.key], &events);
        return;
    }
    if let Some(EnemyEffect::Support(effect)) = configured_effect {
        let (target_plan, buff) = match effect {
            OngoingEffect::Modifier(value) => {
                (value.target, BuffEffect::StatModifier(value.clone()))
            }
            OngoingEffect::Regeneration(value) => {
                (value.target, BuffEffect::Regeneration(value.clone()))
            }
        };
        let allies = matches!(
            target_plan,
            EffectTarget::Party | EffectTarget::SelfTarget | EffectTarget::SingleAlly
        );
        let eligible = state
            .combatants
            .iter()
            .filter(|actor| actor.is_alive() && (actor.key.side == source.key.side) == allies)
            .map(|actor| actor.key)
            .collect::<Vec<_>>();
        let chosen = match target_plan {
            EffectTarget::SelfTarget => vec![source.key],
            EffectTarget::Party | EffectTarget::AllEnemies => eligible,
            EffectTarget::SingleAlly | EffectTarget::SingleEnemy => targets
                .iter()
                .copied()
                .find(|target| eligible.contains(target))
                .or_else(|| eligible.first().copied())
                .into_iter()
                .collect(),
        };
        for target in &chosen {
            super::ability::apply_buff(state, source.key, *target, &buff, &mut events);
        }
        finish_enemy_ability(state, source, ability_id, &chosen, &events);
        return;
    }
    for &requested_target in targets {
        // A malformed self override must never fall through to hostile damage.
        if requested_target == source.key {
            continue;
        }
        let target = state
            .actor(requested_target)
            .and_then(BattleCombatant::redirected_target)
            .filter(|redirect| {
                state
                    .actor(*redirect)
                    .is_some_and(BattleCombatant::is_alive)
            })
            .unwrap_or(requested_target);
        let Some(defender) = state.actor(target).cloned() else {
            continue;
        };
        if blocked_override(source, ability_id).is_some_and(|override_| {
            defender.accessory.as_deref() == Some(override_.blocked_by_accessory.as_str())
        }) {
            events.push(BattleEvent::EnemyAbilityBlocked {
                source: source.key,
                target,
            });
            continue;
        }
        let amount = if blocked_override(source, ability_id)
            .is_some_and(|override_| override_.on_hit == AbilityHitOutcome::HpTo1)
        {
            defender.health.saturating_sub(1)
        } else {
            let raw = enemy_ability_damage(source, &defender, configured_effect);
            defender.mitigated_damage(raw).min(defender.health)
        };
        state
            .actor_mut(target)
            .expect("selected enemy ability target")
            .apply_resolved_damage(amount);
        events.push(BattleEvent::EnemyAbilityDamage {
            source: source.key,
            target,
            amount,
            knocked_out: amount >= defender.health,
        });
        if matches!(configured_effect, Some(EnemyEffect::Drain { .. })) {
            heal_enemy(state, source.key, amount, &mut events);
        }
        if state.actor(target).is_some_and(BattleCombatant::is_alive) {
            for (chance, status) in enemy_ability_statuses(ability_id, source.attack) {
                if !roll_succeeds(rng, chance) {
                    continue;
                }
                if state
                    .actor_mut(target)
                    .expect("selected enemy ability target")
                    .add_status(status)
                {
                    events.push(BattleEvent::StatusApplied {
                        source: source.key,
                        target,
                        status,
                    });
                }
            }
        }
    }
    finish_enemy_ability(state, source, ability_id, targets, &events);
}

fn heal_enemy(
    state: &mut BattleState,
    source: CombatantKey,
    amount: u32,
    events: &mut Vec<BattleEvent>,
) {
    let amount = state
        .actor_mut(source)
        .expect("acting enemy")
        .apply_heal(amount);
    events.push(BattleEvent::Heal {
        source,
        target: source,
        amount,
        revived: false,
    });
}

// Match party ability scaling. Enemies have one offensive stat for both schools.
fn enemy_ability_damage(
    source: &BattleCombatant,
    defender: &BattleCombatant,
    effect: Option<&EnemyEffect>,
) -> u32 {
    let attack = source.effective_attack();
    match effect {
        Some(EnemyEffect::Physical { physical_coeff }) => {
            let base = damage_margin(attack, defender.effective_defense());
            ((f64::from(base) * physical_coeff.get()) as u32).max(1)
        }
        Some(EnemyEffect::Magic { magic_coeff }) => damage_margin(
            (attack as f64 * magic_coeff.get()) as i64,
            defender.effective_magic_resistance(),
        ),
        Some(EnemyEffect::Drain { drain_hp_pct }) => {
            (f64::from(defender.health) * drain_hp_pct.get()) as u32
        }
        None => damage_margin(attack, defender.effective_defense()),
        Some(_) => unreachable!("support effects resolve before attacks"),
    }
}

fn finish_enemy_ability(
    state: &mut BattleState,
    source: &BattleCombatant,
    ability_id: &str,
    targets: &[CombatantKey],
    events: &[BattleEvent],
) {
    state.feedback_events.extend(events.iter().copied());
    let summary = state.damage_summary(events);
    state.announce(
        LogKind::Ability,
        format!(
            "{} uses {}!{summary}",
            source.name,
            display_ability_name(ability_id)
        ),
    );
    state.transcript.push(format!(
        "ENEMY_ABILITY {} {} {}",
        source.id,
        ability_id,
        targets
            .iter()
            .map(|target| format!("{:?}:{}", target.side, target.index))
            .collect::<Vec<_>>()
            .join(",")
    ));
    state.phase = BattlePhase::Resolve;
}

/// The statuses an enemy ability inflicts, each paired with its application chance.
///
/// The troll shaman's `charm` and `allure` carry their intent in
/// `enemies/boss_move_sets/troll_shaman_base.yaml` ("sleep single target, 2 turns" and
/// "sleep all party, 40% chance each"); before they were mapped here they fell through to
/// the empty arm, so nothing in the game could apply [`StatusEffect::Sleep`] at all.
/// Sleep is applied after the ability's damage, so it is not cleared by the hit that
/// carries it — a later hit still wakes the sleeper via
/// [`BattleCombatant::apply_resolved_damage`].
fn enemy_ability_statuses(ability_id: &str, attack: i64) -> Vec<(f64, ActiveStatus)> {
    match ability_id {
        "venom_bite" | "poison_bite" | "poison_tail" | "miasma" => {
            vec![(
                1.0,
                ActiveStatus::damage_over_time(
                    StatusEffect::Poison,
                    None,
                    (attack.max(0) as u32 / 10).max(1),
                ),
            )]
        }
        "plague_touch" => vec![
            (
                1.0,
                ActiveStatus::damage_over_time(
                    StatusEffect::Poison,
                    None,
                    (attack.max(0) as u32 / 10).max(1),
                ),
            ),
            (1.0, ActiveStatus::persistent(StatusEffect::Silence)),
        ],
        "charm" => vec![(1.0, ActiveStatus::timed(StatusEffect::Sleep, SLEEP_TURNS))],
        "allure" => vec![(0.40, ActiveStatus::timed(StatusEffect::Sleep, SLEEP_TURNS))],
        _ => Vec::new(),
    }
}

/// Authored sleep duration for the troll shaman's sleep moves.
const SLEEP_TURNS: u32 = 2;

fn blocked_override<'a>(
    source: &'a BattleCombatant,
    ability_id: &str,
) -> Option<&'a AccessoryBlockedTargetOverride> {
    let (_, targeting) = inline_behavior(source)?;
    targeting
        .overrides
        .iter()
        .find_map(|override_| match override_ {
            EnemyTargetOverride::AccessoryBlocked(value) if value.ability == ability_id => {
                Some(value)
            }
            _ => None,
        })
}

fn display_ability_name(id: &str) -> String {
    id.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}
