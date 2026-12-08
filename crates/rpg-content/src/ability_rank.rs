//! Ability ranks: the one resolver that turns an authored ability and its rank into the ability
//! battle actually uses.
//!
//! Rank I is the authored ability unchanged. Higher ranks scale damage coefficients and heal
//! amounts, lower the MP cost and raise side-effect chances as [`AbilityRankBalance`] says.
//! Buff and debuff magnitudes, durations and target shapes never change, and no field is added,
//! so a higher rank draws exactly the same random numbers as rank I.

use crate::scenario_balance::AbilityRankBalance;
use crate::scenario_class::{
    Ability, AbilityKind, AbilitySideEffect, HealingMethod, PositiveFinite, UnitInterval,
};

/// The ability as cast at `rank` (1 = I to 5 = V).
pub fn effective_ability(ability: &Ability, rank: u8, tuning: &AbilityRankBalance) -> Ability {
    let mut ability = ability.clone();
    if rank <= 1 {
        return ability;
    }
    let power = tuning.power_multiplier(rank);
    ability.mp_cost = effective_mp_cost(ability.mp_cost, rank, tuning);
    let chance_bonus = if rank >= tuning.status_chance_rank {
        tuning.status_chance_bonus
    } else {
        0.0
    };
    match &mut ability.kind {
        AbilityKind::Physical(physical) => {
            physical.damage_coeff = scale(physical.damage_coeff, power);
        }
        AbilityKind::Spell(spell) => {
            spell.spell_coeff = scale(spell.spell_coeff, power);
            for effect in &mut spell.side_effects {
                raise_chance(effect, chance_bonus);
            }
        }
        AbilityKind::Heal(heal) => {
            if let HealingMethod::Restore {
                coefficient,
                max_hp_percent,
            } = &mut heal.healing
            {
                *coefficient = scale(*coefficient, power);
                if let Some(percent) = max_hp_percent {
                    *percent = unit(percent.get() * power);
                }
            }
        }
        AbilityKind::Buff(_) | AbilityKind::Debuff(_) | AbilityKind::Utility(_) => {}
    }
    ability
}

/// The rank as a Roman numeral, `I` to `V`.
pub fn rank_numeral(rank: u8) -> &'static str {
    match rank {
        0 | 1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        _ => "V",
    }
}

/// The MP an ability costs at `rank`: one less from the discount rank, never below 1 (a free
/// ability stays free).
pub fn effective_mp_cost(mp_cost: u32, rank: u8, tuning: &AbilityRankBalance) -> u32 {
    if rank >= tuning.mp_discount_rank && mp_cost > 1 {
        mp_cost - 1
    } else {
        mp_cost
    }
}

fn scale(value: PositiveFinite, factor: f64) -> PositiveFinite {
    PositiveFinite::new(value.get() * factor).unwrap_or(value)
}

fn unit(value: f64) -> UnitInterval {
    UnitInterval::new(value.clamp(0.0, 1.0)).expect("a clamped finite value is a unit interval")
}

fn raise_chance(effect: &mut AbilitySideEffect, bonus: f64) {
    let chance = match effect {
        AbilitySideEffect::Burn { chance, .. }
        | AbilitySideEffect::Freeze { chance, .. }
        | AbilitySideEffect::Stun { chance, .. }
        | AbilitySideEffect::Silence { chance, .. }
        | AbilitySideEffect::Knockback { chance, .. } => chance,
    };
    *chance = unit(chance.get() + bonus);
}

#[cfg(test)]
mod tests {
    use super::{effective_ability, effective_mp_cost};
    use crate::scenario_balance::AbilityRankBalance;
    use crate::scenario_class::{
        Ability, AbilityKind, AbilitySideEffect, ClassDefinition, HealingMethod,
    };
    use crate::scenario_yaml;
    use crate::test_support::scenario_package_dir;

    fn class(id: &str) -> ClassDefinition {
        let path = scenario_package_dir().join(format!("data/classes/{id}.yaml"));
        let text = std::fs::read_to_string(&path).unwrap();
        scenario_yaml::from_str(&text).unwrap()
    }

    fn ability(class: &ClassDefinition, id: &str) -> Ability {
        class
            .abilities
            .iter()
            .find(|ability| ability.id == id)
            .cloned()
            .unwrap_or_else(|| panic!("missing ability {id}"))
    }

    #[test]
    fn ranks_follow_the_cumulative_thresholds() {
        let tuning = AbilityRankBalance::default();
        for (uses, rank) in [
            (0, 1),
            (7, 1),
            (8, 2),
            (24, 2),
            (25, 3),
            (49, 3),
            (50, 4),
            (89, 4),
            (90, 5),
            (u32::MAX, 5),
        ] {
            assert_eq!(tuning.rank_for_uses(uses), rank, "{uses} uses");
        }
        assert_eq!(tuning.uses_for_next_rank(1), Some(8));
        assert_eq!(tuning.uses_for_next_rank(4), Some(90));
        assert_eq!(tuning.uses_for_next_rank(5), None);
    }

    #[test]
    fn rank_one_is_the_authored_ability() {
        let tuning = AbilityRankBalance::default();
        for id in ["hero", "warrior", "cleric", "rogue", "sorcerer"] {
            for authored in &class(id).abilities {
                assert_eq!(&effective_ability(authored, 1, &tuning), authored);
            }
        }
    }

    #[test]
    fn power_rises_ten_percent_per_rank_and_buffs_do_not_change() {
        let tuning = AbilityRankBalance::default();
        let sorcerer = class("sorcerer");
        let fireball = ability(&sorcerer, "fireball");
        let AbilityKind::Spell(base) = &fireball.kind else {
            panic!("fireball is a spell");
        };
        for (rank, factor) in [(2, 1.1), (3, 1.2), (4, 1.3), (5, 1.4)] {
            let ranked = effective_ability(&fireball, rank, &tuning);
            let AbilityKind::Spell(spell) = &ranked.kind else {
                panic!("rank keeps the kind");
            };
            assert!((spell.spell_coeff.get() - base.spell_coeff.get() * factor).abs() < 1e-9);
        }

        let power_strike = ability(&class("hero"), "power_strike");
        let ranked = effective_ability(&power_strike, 5, &tuning);
        let (AbilityKind::Physical(base), AbilityKind::Physical(top)) =
            (&power_strike.kind, &ranked.kind)
        else {
            panic!("power_strike is physical");
        };
        assert!((top.damage_coeff.get() - base.damage_coeff.get() * 1.4).abs() < 1e-9);
        assert_eq!(top.hits, base.hits);
        assert_eq!(top.effect, base.effect);

        for authored in class("warrior")
            .abilities
            .iter()
            .filter(|ability| matches!(ability.kind, AbilityKind::Buff(_) | AbilityKind::Debuff(_)))
        {
            let ranked = effective_ability(authored, 5, &tuning);
            assert_eq!(ranked.kind, authored.kind, "{}", authored.id);
        }
    }

    #[test]
    fn heals_scale_and_a_percentage_heal_is_capped_at_full() {
        let tuning = AbilityRankBalance::default();
        let cleric = class("cleric");
        let heal = ability(&cleric, "heal");
        let ranked = effective_ability(&heal, 3, &tuning);
        let (AbilityKind::Heal(base), AbilityKind::Heal(top)) = (&heal.kind, &ranked.kind) else {
            panic!("heal is a heal");
        };
        let (
            HealingMethod::Restore {
                coefficient: base, ..
            },
            HealingMethod::Restore {
                coefficient: top, ..
            },
        ) = (&base.healing, &top.healing)
        else {
            panic!("heal restores");
        };
        assert!((top.get() - base.get() * 1.2).abs() < 1e-9);

        let mut full = heal.clone();
        let AbilityKind::Heal(value) = &mut full.kind else {
            unreachable!()
        };
        value.healing = HealingMethod::Restore {
            coefficient: crate::scenario_class::PositiveFinite::new(1.0).unwrap(),
            max_hp_percent: crate::scenario_class::UnitInterval::new(0.9),
        };
        let ranked = effective_ability(&full, 5, &tuning);
        let AbilityKind::Heal(value) = &ranked.kind else {
            unreachable!()
        };
        let HealingMethod::Restore { max_hp_percent, .. } = &value.healing else {
            unreachable!()
        };
        assert_eq!(max_hp_percent.unwrap().get(), 1.0);
    }

    #[test]
    fn mp_drops_by_one_from_rank_three_but_never_below_one() {
        let tuning = AbilityRankBalance::default();
        assert_eq!(effective_mp_cost(10, 2, &tuning), 10);
        assert_eq!(effective_mp_cost(10, 3, &tuning), 9);
        assert_eq!(effective_mp_cost(10, 5, &tuning), 9);
        assert_eq!(effective_mp_cost(1, 5, &tuning), 1);
        assert_eq!(effective_mp_cost(0, 5, &tuning), 0);
    }

    #[test]
    fn side_effect_chances_rise_from_rank_four_and_cap_at_one() {
        let tuning = AbilityRankBalance::default();
        let sorcerer = class("sorcerer");
        let with_effects = sorcerer
            .abilities
            .iter()
            .find(|ability| {
                matches!(&ability.kind, AbilityKind::Spell(spell) if !spell.side_effects.is_empty())
            })
            .expect("some sorcerer spell has a side effect");
        let chances = |ability: &Ability| -> Vec<f64> {
            let AbilityKind::Spell(spell) = &ability.kind else {
                unreachable!()
            };
            spell
                .side_effects
                .iter()
                .map(|effect| match effect {
                    AbilitySideEffect::Burn { chance, .. }
                    | AbilitySideEffect::Freeze { chance, .. }
                    | AbilitySideEffect::Stun { chance, .. }
                    | AbilitySideEffect::Silence { chance, .. }
                    | AbilitySideEffect::Knockback { chance, .. } => chance.get(),
                })
                .collect()
        };
        let base = chances(with_effects);
        assert_eq!(chances(&effective_ability(with_effects, 3, &tuning)), base);
        for (raised, base) in chances(&effective_ability(with_effects, 4, &tuning))
            .into_iter()
            .zip(&base)
        {
            assert!((raised - (base + 0.15).min(1.0)).abs() < 1e-9);
        }
    }
}
