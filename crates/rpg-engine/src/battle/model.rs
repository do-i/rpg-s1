use std::collections::HashSet;

use bevy::prelude::Resource;

use crate::{
    encounter::{BattleParticipant, BattleSide},
    scenario_party::PartyRow,
};

use super::{
    rules::wrap_index,
    status::{ActiveStatus, StatusEffect, StatusPotency, StatusTick},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum BattlePhase {
    Start,
    Command,
    Ability,
    Item,
    Target,
    Resolve,
    Advance,
    Victory,
    Rewards,
    Defeat,
    Flee,
}

impl BattlePhase {
    pub(super) const fn allows(self, next: Self) -> bool {
        match self {
            Self::Start => matches!(next, Self::Command | Self::Resolve | Self::Defeat),
            Self::Command => matches!(
                next,
                Self::Ability | Self::Item | Self::Target | Self::Victory | Self::Flee
            ),
            Self::Ability => matches!(next, Self::Command | Self::Target | Self::Resolve),
            Self::Item => matches!(next, Self::Command | Self::Target | Self::Resolve),
            Self::Target => matches!(
                next,
                Self::Command | Self::Ability | Self::Item | Self::Resolve | Self::Victory
            ),
            Self::Resolve => matches!(next, Self::Advance | Self::Victory | Self::Defeat),
            Self::Advance => matches!(next, Self::Command | Self::Resolve | Self::Defeat),
            Self::Victory => matches!(next, Self::Rewards),
            Self::Rewards | Self::Defeat => false,
            Self::Flee => matches!(next, Self::Advance),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum BattleCommand {
    Attack,
    Spell,
    Item,
    Run,
}

impl BattleCommand {
    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Attack => "Attack",
            Self::Spell => "Spell",
            Self::Item => "Item",
            Self::Run => "Run",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct CombatantKey {
    pub(super) side: BattleSide,
    pub(super) index: usize,
}

impl CombatantKey {
    pub(super) const fn party(index: usize) -> Self {
        Self {
            side: BattleSide::Party,
            index,
        }
    }

    pub(super) const fn enemy(index: usize) -> Self {
        Self {
            side: BattleSide::Enemy,
            index,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct BattleCombatant {
    pub(super) key: CombatantKey,
    pub(super) id: String,
    pub(super) name: String,
    pub(super) class_id: String,
    pub(super) health: u32,
    pub(super) max_health: u32,
    pub(super) mana: u32,
    pub(super) max_mana: u32,
    pub(super) attack: i64,
    pub(super) defense: i64,
    pub(super) magic_resistance: i64,
    pub(super) dexterity: i64,
    pub(super) abilities: Vec<crate::scenario_class::Ability>,
    /// Each ability's rank (1 = I), parallel to `abilities`; empty means all rank I.
    pub(super) ability_ranks: Vec<u8>,
    pub(super) status_effects: Vec<ActiveStatus>,
    pub(super) accessory: Option<String>,
    pub(super) wields_sword: bool,
    pub(super) row: PartyRow,
    pub(super) boss: bool,
    pub(super) enemy_type: Option<crate::scenario_enemy::EnemyType>,
    pub(super) immunities: Vec<crate::scenario_enemy::EnemyImmunity>,
    pub(super) behavior: Option<crate::scenario_enemy::EnemyBehavior>,
    pub(super) experience_yield: u32,
    pub(super) gold_yield: u32,
    pub(super) drops: Option<crate::scenario_enemy::EnemyDrops>,
    /// Set when a critical, spell or item attack defeated this combatant; raises core break odds.
    pub(super) rough_kill: bool,
}

impl BattleCombatant {
    pub(super) fn from_participant(participant: &BattleParticipant, index: usize) -> Self {
        Self {
            key: CombatantKey {
                side: participant.side,
                index,
            },
            id: participant.id.clone(),
            name: participant.name.clone(),
            class_id: participant.class_id.clone(),
            health: participant.health,
            max_health: participant.max_health,
            mana: participant.mana,
            max_mana: participant.max_mana,
            attack: participant.attack,
            defense: participant.defense,
            magic_resistance: participant.magic_resistance,
            dexterity: participant.dexterity,
            abilities: participant.abilities.clone(),
            ability_ranks: Vec::new(),
            status_effects: participant
                .status_effects
                .iter()
                .copied()
                .map(StatusEffect::from)
                .map(ActiveStatus::persistent)
                .collect(),
            accessory: participant.accessory.clone(),
            wields_sword: participant.wields_sword,
            row: participant.row,
            boss: participant.boss,
            enemy_type: participant.enemy_type,
            immunities: participant.immunities.clone(),
            behavior: participant.behavior.clone(),
            experience_yield: participant.experience_yield,
            gold_yield: participant.gold_yield,
            drops: participant.drops.clone(),
            rough_kill: false,
        }
    }

    /// The rank of the ability at `index`: 1 (I) unless the battle applied a higher one.
    pub(super) fn ability_rank(&self, index: usize) -> u8 {
        self.ability_ranks.get(index).copied().unwrap_or(1)
    }

    pub(super) fn mark_rough_kill(&mut self) {
        if !self.is_alive() {
            self.rough_kill = true;
        }
    }

    pub(super) const fn is_alive(&self) -> bool {
        self.health > 0
    }

    pub(super) fn apply_damage(&mut self, amount: u32) -> u32 {
        let amount = self.mitigated_damage(amount);
        self.apply_resolved_damage(amount)
    }

    pub(super) fn mitigated_damage(&self, amount: u32) -> u32 {
        let reduction = self
            .status_effects
            .iter()
            .filter_map(|status| match status.potency {
                StatusPotency::Reduction { fraction, .. } => Some(fraction),
                _ => None,
            })
            .fold(0.0_f64, |combined, reduction| {
                1.0 - (1.0 - combined) * (1.0 - reduction.clamp(0.0, 1.0))
            });
        if amount == 0 {
            0
        } else {
            ((f64::from(amount) * (1.0 - reduction)) as u32).max(1)
        }
    }

    pub(super) fn apply_resolved_damage(&mut self, amount: u32) -> u32 {
        let actual = amount.min(self.health);
        self.health -= actual;
        if !self.is_alive() {
            self.status_effects.retain(|status| {
                !matches!(
                    status.effect,
                    StatusEffect::Haste | StatusEffect::Slow | StatusEffect::Regen
                )
            });
        }
        if actual > 0 {
            self.remove_status(StatusEffect::Sleep);
        }
        actual
    }

    pub(super) fn apply_heal(&mut self, amount: u32) -> u32 {
        if !self.is_alive() {
            return 0;
        }
        let before = self.health;
        self.health = self.health.saturating_add(amount).min(self.max_health);
        self.health - before
    }

    pub(super) fn restore_mana(&mut self, amount: u32) -> u32 {
        let before = self.mana;
        self.mana = self.mana.saturating_add(amount).min(self.max_mana);
        self.mana - before
    }

    pub(super) fn spend_mana(&mut self, amount: u32) -> Option<u32> {
        (self.mana >= amount).then(|| {
            self.mana -= amount;
            amount
        })
    }

    pub(super) fn revive(&mut self, fraction: f64) -> u32 {
        if self.is_alive() || self.max_health == 0 {
            return 0;
        }
        self.health = ((f64::from(self.max_health) * fraction) as u32)
            .max(1)
            .min(self.max_health);
        self.health
    }

    pub(super) fn add_status(&mut self, status: ActiveStatus) -> bool {
        if self
            .enemy_type
            .is_some_and(|kind| kind == crate::scenario_enemy::EnemyType::Construct)
            && status.effect.is_harmful()
        {
            return false;
        }
        match status.effect {
            StatusEffect::Haste => {
                self.remove_status(StatusEffect::Slow);
            }
            StatusEffect::Slow => {
                self.remove_status(StatusEffect::Haste);
            }
            _ => {}
        }
        if let Some(current) = self
            .status_effects
            .iter_mut()
            .find(|current| current.effect == status.effect)
        {
            *current = status;
        } else {
            self.status_effects.push(status);
        }
        true
    }

    pub(super) fn has_status(&self, effect: StatusEffect) -> bool {
        self.status_effects
            .iter()
            .any(|status| status.effect == effect)
    }

    pub(super) fn remove_status(&mut self, effect: StatusEffect) -> bool {
        let before = self.status_effects.len();
        self.status_effects.retain(|status| status.effect != effect);
        self.status_effects.len() != before
    }

    pub(super) fn clear_statuses(&mut self) -> usize {
        let removed = self.status_effects.len();
        self.status_effects.clear();
        removed
    }

    pub(super) fn is_silenced(&self) -> bool {
        self.has_status(StatusEffect::Silence)
    }

    pub(super) fn skip_turn_reason(&self) -> Option<StatusEffect> {
        self.status_effects
            .iter()
            .find_map(|status| match status.effect {
                StatusEffect::Sleep | StatusEffect::Stun | StatusEffect::Freeze => {
                    Some(status.effect)
                }
                StatusEffect::DamageReduction
                    if matches!(
                        status.potency,
                        StatusPotency::Reduction {
                            restrict_actions: true,
                            ..
                        }
                    ) =>
                {
                    Some(status.effect)
                }
                _ => None,
            })
    }

    pub(super) fn redirected_target(&self) -> Option<CombatantKey> {
        self.status_effects.iter().find_map(|status| {
            if let StatusPotency::Redirect(target) = status.potency {
                Some(target)
            } else {
                None
            }
        })
    }

    pub(super) fn is_taunting(&self) -> bool {
        self.has_status(StatusEffect::Taunt)
    }

    pub(super) fn effective_attack(&self) -> i64 {
        modified_stat(
            self.attack,
            &self.status_effects,
            &[StatusEffect::AttackModifier, StatusEffect::Knockback],
            1,
        )
    }

    pub(super) fn effective_defense(&self) -> i64 {
        modified_stat(
            self.defense,
            &self.status_effects,
            &[StatusEffect::DefenseModifier],
            0,
        )
    }

    pub(super) fn effective_magic_resistance(&self) -> i64 {
        modified_stat(
            self.magic_resistance,
            &self.status_effects,
            &[StatusEffect::MagicResistanceModifier],
            0,
        )
    }

    pub(super) fn hit_chance_multiplier(&self) -> f64 {
        status_multiplier(&self.status_effects, &[StatusEffect::HitChanceModifier])
    }

    pub(super) fn tick_statuses(&mut self) -> StatusTick {
        let healing = self
            .status_effects
            .iter()
            .filter_map(|status| {
                if let StatusPotency::HealingPercent(percent) = status.potency {
                    Some(((f64::from(self.max_health) * percent) as u32).max(1))
                } else {
                    None
                }
            })
            .fold(0_u32, u32::saturating_add);
        let damage = self
            .status_effects
            .iter()
            .filter_map(|status| match status.potency {
                StatusPotency::DamagePerTurn(amount) => Some(amount),
                _ => None,
            })
            .fold(0_u32, u32::saturating_add);
        let before = self.status_effects.len();
        for status in &mut self.status_effects {
            if matches!(status.effect, StatusEffect::Haste | StatusEffect::Slow) {
                continue;
            }
            if let Some(turns) = status.remaining_turns.as_mut() {
                *turns = turns.saturating_sub(1);
            }
        }
        self.status_effects
            .retain(|status| status.remaining_turns != Some(0));
        let expired = u32::try_from(before - self.status_effects.len()).unwrap_or(u32::MAX);
        let damage = self.apply_damage(damage);
        let healing = self.apply_heal(healing);
        StatusTick {
            damage,
            healing,
            expired,
        }
    }

    pub(super) fn effective_speed(&self) -> i64 {
        let multiplier = self
            .status_effects
            .iter()
            .filter(|status| {
                !status.starts_next_round
                    && matches!(status.effect, StatusEffect::Haste | StatusEffect::Slow)
            })
            .filter_map(|status| match status.potency {
                StatusPotency::Multiplier(value) => Some(value),
                _ => None,
            })
            .product::<f64>();
        ((self.dexterity as f64 * multiplier) as i64).max(0)
    }

    pub(super) fn begin_next_round(&mut self) {
        for status in &mut self.status_effects {
            if matches!(status.effect, StatusEffect::Haste | StatusEffect::Slow) {
                if status.starts_next_round {
                    status.starts_next_round = false;
                } else if let Some(turns) = status.remaining_turns.as_mut() {
                    *turns = turns.saturating_sub(1);
                }
            }
        }
        self.status_effects
            .retain(|status| status.remaining_turns != Some(0));
    }
}

impl StatusEffect {
    fn is_harmful(self) -> bool {
        matches!(
            self,
            Self::Poison
                | Self::Sleep
                | Self::Stun
                | Self::Silence
                | Self::Burn
                | Self::Freeze
                | Self::Knockback
                | Self::AttackModifier
                | Self::DefenseModifier
                | Self::MagicResistanceModifier
                | Self::HitChanceModifier
                | Self::Slow
        )
    }
}

fn modified_stat(
    base: i64,
    statuses: &[ActiveStatus],
    effects: &[StatusEffect],
    minimum: i64,
) -> i64 {
    ((base as f64 * status_multiplier(statuses, effects)) as i64).max(minimum)
}

fn status_multiplier(statuses: &[ActiveStatus], effects: &[StatusEffect]) -> f64 {
    statuses
        .iter()
        .filter(|status| effects.contains(&status.effect))
        .filter_map(|status| match status.potency {
            StatusPotency::Multiplier(multiplier) => Some(multiplier),
            _ => None,
        })
        .product()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TargetGroup {
    Enemy,
    Ally,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TargetSelector {
    pub(super) group: TargetGroup,
    pub(super) eligible: Vec<CombatantKey>,
    pub(super) selected: usize,
}

impl TargetSelector {
    pub(super) fn new(
        group: TargetGroup,
        combatants: &[BattleCombatant],
        ko_eligible: bool,
    ) -> Option<Self> {
        let side = match group {
            TargetGroup::Enemy => BattleSide::Enemy,
            TargetGroup::Ally => BattleSide::Party,
        };
        let eligible = combatants
            .iter()
            .filter(|actor| actor.key.side == side)
            .filter(|actor| actor.is_alive() != ko_eligible)
            .map(|actor| actor.key)
            .collect::<Vec<_>>();
        (!eligible.is_empty()).then_some(Self {
            group,
            eligible,
            selected: 0,
        })
    }

    pub(super) fn selected(&self) -> CombatantKey {
        self.eligible[self.selected]
    }

    pub(super) fn navigate(&mut self, movement: isize) {
        self.selected = wrap_index(self.selected, movement, self.eligible.len());
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum FleeOutcome {
    Success,
    Failed,
    Blocked,
}

#[derive(Debug, Resource)]
pub(super) struct BattleState {
    pub(super) phase: BattlePhase,
    pub(super) combatants: Vec<BattleCombatant>,
    pub(super) turn_order: Vec<CombatantKey>,
    pub(super) active_turn: usize,
    pub(super) turn_count: u32,
    pub(super) command_index: usize,
    pub(super) ability_index: usize,
    pub(super) pending_ability: Option<usize>,
    pub(super) item_index: usize,
    pub(super) item_choices: Vec<BattleItemChoice>,
    pub(super) pending_item: Option<String>,
    pub(super) target: Option<TargetSelector>,
    pub(super) message: String,
    /// What `message` reported and the text it was set for. Any later message that did not set
    /// its own kind reads as plain information, so a stale kind never colours it.
    pub(super) message_tag: (crate::battle_log::LogKind, String),
    pub(super) transcript: Vec<String>,
    pub(super) feedback_events: Vec<super::action::BattleEvent>,
    pub(super) used_enemy_moves: HashSet<(CombatantKey, String)>,
    pub(super) rewards: Option<super::rewards::BattleRewards>,
    pub(super) flee_outcome: Option<FleeOutcome>,
    /// Set when an auto member's plan could not be carried out, handing that one turn to the
    /// player instead of retrying every frame.
    pub(super) auto_suspended: bool,
    /// When an auto member's resolved action continues on its own, measured on the app clock.
    /// Confirm still skips the pause.
    pub(super) auto_continue_at: Option<std::time::Duration>,
    /// Scenario tuning for auto-battle healing, copied from the balance when the battle opens.
    pub(super) party_ai: rpg_content::scenario_balance::PartyAiBalance,
    /// Scenario tuning for damage-over-time statuses, copied the same way.
    pub(super) status_damage: rpg_content::scenario_balance::StatusDamageBalance,
    /// Class-ability casts this battle, by party member id then ability id. One per resolved
    /// cast, whatever the number of targets or hits; committed to the party when the battle
    /// ends in victory, defeat or escape.
    pub(super) ability_casts:
        std::collections::BTreeMap<String, std::collections::BTreeMap<String, u32>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct BattleItemChoice {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) quantity: u32,
}

impl BattleState {
    /// Sets the message together with the kind of event it reports.
    pub(super) fn announce(&mut self, kind: crate::battle_log::LogKind, text: String) {
        self.message_tag = (kind, text.clone());
        self.message = text;
    }

    /// Describes the damage dealt by `events`, e.g. " Goblin takes 12 damage. KO!".
    pub(super) fn damage_summary(&self, events: &[super::action::BattleEvent]) -> String {
        use super::action::BattleEvent as E;
        let mut out = String::new();
        for event in events {
            let (target, amount, knocked_out) = match *event {
                E::MagicDamage {
                    target,
                    amount,
                    knocked_out,
                    ..
                }
                | E::EnemyAbilityDamage {
                    target,
                    amount,
                    knocked_out,
                    ..
                }
                | E::ItemDamage {
                    target,
                    amount,
                    knocked_out,
                    ..
                } => (target, amount, knocked_out),
                E::Damage {
                    action,
                    amount,
                    knocked_out,
                    ..
                } => (action.target(), amount, knocked_out),
                _ => continue,
            };
            let name = self
                .actor(target)
                .map_or("target", |actor| actor.name.as_str());
            out.push_str(&format!(
                " {name} takes {amount} damage.{}",
                if knocked_out { " KO!" } else { "" }
            ));
        }
        out
    }

    /// The kind of the current message.
    pub(super) fn message_kind(&self) -> crate::battle_log::LogKind {
        if self.message_tag.1 == self.message {
            self.message_tag.0
        } else {
            crate::battle_log::LogKind::Info
        }
    }

    /// Replaces each party member's abilities with their ranked versions for this battle, so the
    /// resolver, auto-battle and the deck all read the same damage, heal, MP and status numbers.
    /// Ranks come from the casts saved before the battle; this battle's casts count afterwards.
    pub(super) fn apply_ability_ranks(
        &mut self,
        party: &crate::runtime_party::RuntimeParty,
        tuning: &rpg_content::scenario_balance::AbilityRankBalance,
    ) {
        for actor in self
            .combatants
            .iter_mut()
            .filter(|actor| actor.key.side == BattleSide::Party)
        {
            let Some(member) = party.member(&actor.id) else {
                continue;
            };
            actor.ability_ranks = actor
                .abilities
                .iter()
                .map(|ability| tuning.rank_for_uses(member.ability_use_count(&ability.id)))
                .collect();
            for (ability, &rank) in actor.abilities.iter_mut().zip(&actor.ability_ranks) {
                *ability = rpg_content::ability_rank::effective_ability(ability, rank, tuning);
            }
        }
    }

    pub(super) fn battle_ability_indices(&self) -> Vec<usize> {
        self.active()
            .into_iter()
            .flat_map(|actor| &actor.abilities)
            .enumerate()
            .filter(|(_, ability)| super::ability::battle_ability(ability))
            .map(|(index, _)| index)
            .collect()
    }
}
