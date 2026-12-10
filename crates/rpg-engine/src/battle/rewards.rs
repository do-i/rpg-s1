use std::{collections::BTreeMap, error::Error, fmt};

use crate::{
    encounter::BattleSide,
    field_menu_domain::FieldMenuCatalog,
    game_state::GameState,
    gameplay_rng::GameplayRng,
    runtime_member::RuntimeLevelUp,
    runtime_repository::RepositoryError,
    scenario_balance::{AbilityRankBalance, BalanceData, BattleBalance},
    scenario_enemy::{EnemyLootEntry, MagicCoreSize},
};

use rpg_content::ability_rank::rank_name;

use super::model::BattleState;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct BattleRewards {
    pub(super) total_experience: u32,
    pub(super) gp_gained: u32,
    pub(super) members: Vec<MemberReward>,
    pub(super) loot: Vec<LootReward>,
    /// Defeated enemies whose magic core shattered and dropped nothing.
    pub(super) shattered_cores: u32,
    pub(super) boss_flag: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct MemberReward {
    pub(super) member_id: String,
    pub(super) member_name: String,
    pub(super) experience_gained: u32,
    pub(super) experience_applied: u32,
    /// Progress toward the next level once this battle's EXP is in, and that level's threshold.
    /// `experience_next` is 0 at the level cap.
    pub(super) experience_now: u32,
    pub(super) experience_next: u32,
    pub(super) level_ups: Vec<RuntimeLevelUp>,
    pub(super) learned_abilities: Vec<String>,
    /// Abilities whose rank rose with this battle's casts.
    pub(super) rank_ups: Vec<AbilityRankUp>,
}

/// One ability whose rank rose with this battle's casts (ranks are 1 = unranked to 5).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct AbilityRankUp {
    pub(super) ability_id: String,
    pub(super) name: String,
    pub(super) rank_from: u8,
    pub(super) rank_to: u8,
}

impl AbilityRankUp {
    /// The rank's display name; rank 1 is unranked.
    pub(super) fn rank_label(rank: u8) -> &'static str {
        rank_name(rank).unwrap_or(if rank <= 1 { "Unranked" } else { "Mastered" })
    }

    /// The battle-log sentence, e.g. "Fireball reached Silver".
    pub(super) fn line(&self) -> String {
        format!("{} reached {}", self.name, Self::rank_label(self.rank_to))
    }
}

/// One stat line on a level-up card: what was gained and where it landed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct RewardStatDelta {
    pub(super) label: &'static str,
    pub(super) gained: u32,
    pub(super) total: u32,
}

/// Presentation-ready view of a single member's share of the spoils.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct RewardMemberRow {
    pub(super) name: String,
    pub(super) experience_applied: u32,
    pub(super) experience_gained: u32,
    pub(super) experience_now: u32,
    pub(super) experience_next: u32,
    pub(super) level_from: u32,
    pub(super) level_to: u32,
    pub(super) stats: Vec<RewardStatDelta>,
    pub(super) learned_abilities: Vec<String>,
    pub(super) rank_ups: Vec<AbilityRankUp>,
}

impl RewardMemberRow {
    pub(super) fn leveled(&self) -> bool {
        self.level_to > self.level_from
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct LootReward {
    pub(super) item_id: String,
    pub(super) name: String,
    pub(super) quantity: u32,
    pub(super) magic_core: bool,
}

pub(super) fn calculate_rewards(
    state: &BattleState,
    battle_balance: &BattleBalance,
    rng: &mut GameplayRng,
) -> BattleRewards {
    let total_experience = state
        .combatants
        .iter()
        .filter(|actor| actor.key.side == BattleSide::Enemy)
        .map(|actor| actor.experience_yield)
        .fold(0_u32, u32::saturating_add);
    // Every defeated enemy pays gold, which feeds the `if gp_gained > 0` branch downstream.
    let gp_gained = state
        .combatants
        .iter()
        .filter(|actor| actor.key.side == BattleSide::Enemy)
        .map(|actor| actor.gold_yield)
        .fold(0_u32, u32::saturating_add);
    let (loot, shattered_cores) = calculate_loot(state, battle_balance, rng);
    let party = state
        .combatants
        .iter()
        .filter(|actor| actor.key.side == BattleSide::Party)
        .collect::<Vec<_>>();
    let members = party
        .into_iter()
        .map(|actor| {
            // No split: every living member earns the battle's full total.
            let experience_gained = if actor.is_alive() {
                total_experience
            } else {
                0
            };
            MemberReward {
                member_id: actor.id.clone(),
                member_name: actor.name.clone(),
                experience_gained,
                experience_applied: 0,
                experience_now: 0,
                experience_next: 0,
                level_ups: Vec::new(),
                learned_abilities: Vec::new(),
                rank_ups: Vec::new(),
            }
        })
        .collect();
    BattleRewards {
        total_experience,
        gp_gained,
        members,
        loot,
        shattered_cores,
        boss_flag: None,
    }
}

pub(super) fn apply_rewards(
    state: &mut BattleState,
    game: &mut GameState,
    catalog: &FieldMenuCatalog,
    balance: &BalanceData,
    configured_boss_flag: Option<&str>,
    victory_flags: &[String],
) -> Result<BattleRewards, RewardError> {
    if state.rewards.is_some() {
        return Err(RewardError::AlreadyApplied);
    }
    let mut staged = game.clone();
    let mut rewards = calculate_rewards(state, &balance.battle, staged.rng_mut());
    let flags = staged.flags().clone();
    for result in &mut rewards.members {
        let battle_actor = state
            .combatants
            .iter()
            .find(|actor| actor.key.side == BattleSide::Party && actor.id == result.member_id)
            .ok_or_else(|| RewardError::MissingPartyMember(result.member_id.clone()))?;
        let member = staged
            .party_mut()
            .member_mut(&result.member_id)
            .ok_or_else(|| RewardError::MissingPartyMember(result.member_id.clone()))?;
        member.sync_battle_pools(battle_actor.health, battle_actor.mana);
        result.rank_ups = add_member_casts(
            member,
            state.ability_casts.get(&result.member_id),
            battle_actor,
            &balance.ability_ranks,
        );
        let class = catalog
            .class(member.class_id())
            .ok_or_else(|| RewardError::MissingClass(member.class_id().to_owned()))?;
        let old_level = member.level();
        let progression = member.apply_experience_progression(
            result.experience_gained,
            class,
            &balance.progression,
        );
        result.experience_applied = progression.added;
        result.level_ups = progression.level_ups;
        result.experience_now = member.experience();
        result.experience_next = member.experience_next();
        let new_level = member.level();
        result.learned_abilities = catalog
            .unlocked_abilities(member.class_id(), new_level, &flags)
            .into_iter()
            .filter(|ability| ability.unlock_level.get() > old_level)
            .map(|ability| ability.name.clone())
            .collect();
    }

    let batch = staged.repository_mut().start_loot_batch();
    for loot in &mut rewards.loot {
        let tags = loot.magic_core.then(|| "magic_core".to_owned());
        let outcome = staged.repository_mut().add_loot_item_in_batch(
            loot.item_id.clone(),
            loot.quantity,
            batch,
            tags,
        )?;
        loot.quantity = outcome.added();
    }
    rewards.loot.retain(|loot| loot.quantity > 0);
    if rewards.gp_gained > 0 {
        let outcome = staged.repository_mut().add_gp(rewards.gp_gained)?;
        rewards.gp_gained = outcome.added();
    }
    let boss_defeated = state
        .combatants
        .iter()
        .any(|actor| actor.key.side == BattleSide::Enemy && actor.boss && !actor.is_alive());
    if boss_defeated && let Some(flag) = configured_boss_flag.filter(|flag| !flag.is_empty()) {
        staged.flags_mut().set(flag);
        rewards.boss_flag = Some(flag.to_owned());
    }
    // A scripted battle's own outcome. Reaching rewards *is* the victory, so unlike the zone boss
    // flag these need no further test -- and they must not have one, because the enemy an
    // authored duel names is not necessarily a boss.
    for flag in victory_flags.iter().filter(|flag| !flag.is_empty()) {
        staged.flags_mut().set(flag.clone());
    }
    for actor in state
        .combatants
        .iter_mut()
        .filter(|actor| actor.key.side == BattleSide::Party)
    {
        let member = staged
            .party()
            .member(&actor.id)
            .expect("reward party members validated before commit");
        actor.health = member.health();
        actor.max_health = member.max_health();
        actor.mana = member.mana();
        actor.max_mana = member.max_mana();
    }
    *game = staged;
    state.ability_casts.clear();
    state.rewards = Some(rewards.clone());
    Ok(rewards)
}

/// Adds one member's casts from this battle to their counts and describes each rank they cross.
fn add_member_casts(
    member: &mut crate::runtime_member::RuntimeMember,
    casts: Option<&BTreeMap<String, u32>>,
    battle_actor: &super::model::BattleCombatant,
    tuning: &AbilityRankBalance,
) -> Vec<AbilityRankUp> {
    let mut rank_ups = Vec::new();
    for (ability_id, &count) in casts.into_iter().flatten() {
        let before = tuning.rank_for_uses(member.ability_use_count(ability_id));
        member.add_ability_uses(ability_id, count);
        let after = tuning.rank_for_uses(member.ability_use_count(ability_id));
        if after > before {
            let name = battle_actor
                .abilities
                .iter()
                .find(|ability| &ability.id == ability_id)
                .map_or(ability_id.as_str(), |ability| ability.name.as_str());
            rank_ups.push(AbilityRankUp {
                ability_id: ability_id.clone(),
                name: name.to_owned(),
                rank_from: before,
                rank_to: after,
            });
        }
    }
    rank_ups
}

/// Adds this battle's class-ability casts to the party after a defeat or an escape, and empties
/// the tally so a second call changes nothing. Victory commits them in [`apply_rewards`].
pub(super) fn commit_ability_casts(state: &mut BattleState, game: &mut GameState) {
    for (member_id, casts) in std::mem::take(&mut state.ability_casts) {
        if let Some(member) = game.party_mut().member_mut(&member_id) {
            for (ability_id, count) in casts {
                member.add_ability_uses(&ability_id, count);
            }
        }
    }
}

impl BattleRewards {
    /// The spoils as battle-log sentences: totals, each member's share and level-ups, then loot.
    pub(super) fn log_lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "Won {} EXP and {} GP.",
            self.total_experience, self.gp_gained
        )];
        for row in self.member_rows() {
            lines.push(if row.experience_applied == row.experience_gained {
                format!("{} gains {} EXP.", row.name, row.experience_applied)
            } else {
                format!(
                    "{} gains {} EXP ({} earned).",
                    row.name, row.experience_applied, row.experience_gained
                )
            });
            if row.leveled() {
                let stats: Vec<_> = row
                    .stats
                    .iter()
                    .filter(|stat| stat.gained > 0)
                    .map(|stat| format!("{} +{}", stat.label, stat.gained))
                    .collect();
                let mut line = format!("{} reaches level {}!", row.name, row.level_to);
                if !stats.is_empty() {
                    line = format!("{line} {}.", stats.join(", "));
                }
                lines.push(line);
            }
            if !row.learned_abilities.is_empty() {
                lines.push(format!(
                    "{} learns {}.",
                    row.name,
                    row.learned_abilities.join(", ")
                ));
            }
            lines.extend(row.rank_ups.iter().map(|rank| format!("{}!", rank.line())));
        }
        lines.extend(
            self.loot
                .iter()
                .map(|loot| format!("Found {} x{}.", loot.name, loot.quantity)),
        );
        lines
    }

    /// Builds the per-member cards the victory modal renders, in party order.
    pub(super) fn member_rows(&self) -> Vec<RewardMemberRow> {
        self.members
            .iter()
            .map(|member| {
                let sum = |pick: fn(&RuntimeLevelUp) -> u32| {
                    member.level_ups.iter().map(pick).sum::<u32>()
                };
                let (level_from, level_to, stats) =
                    match (member.level_ups.first(), member.level_ups.last()) {
                        (Some(first), Some(last)) => (
                            first.old_level,
                            last.new_level,
                            vec![
                                RewardStatDelta {
                                    label: "HP",
                                    gained: sum(|level| level.health),
                                    total: last.max_health,
                                },
                                RewardStatDelta {
                                    label: "MP",
                                    gained: sum(|level| level.mana),
                                    total: last.max_mana,
                                },
                                RewardStatDelta {
                                    label: "STR",
                                    gained: sum(|level| level.strength),
                                    total: last.total_strength,
                                },
                                RewardStatDelta {
                                    label: "DEX",
                                    gained: sum(|level| level.dexterity),
                                    total: last.total_dexterity,
                                },
                                RewardStatDelta {
                                    label: "CON",
                                    gained: sum(|level| level.constitution),
                                    total: last.total_constitution,
                                },
                                RewardStatDelta {
                                    label: "INT",
                                    gained: sum(|level| level.intelligence),
                                    total: last.total_intelligence,
                                },
                            ],
                        ),
                        _ => (0, 0, Vec::new()),
                    };
                RewardMemberRow {
                    name: member.member_name.clone(),
                    experience_applied: member.experience_applied,
                    experience_gained: member.experience_gained,
                    experience_now: member.experience_now,
                    experience_next: member.experience_next,
                    level_from,
                    level_to,
                    stats,
                    learned_abilities: member.learned_abilities.clone(),
                    rank_ups: member.rank_ups.clone(),
                }
            })
            .collect()
    }
}

fn calculate_loot(
    state: &BattleState,
    battle_balance: &BattleBalance,
    rng: &mut GameplayRng,
) -> (Vec<LootReward>, u32) {
    let mut shattered_cores = 0_u32;
    let mut totals = BTreeMap::<String, (u32, bool)>::new();
    for enemy in state
        .combatants
        .iter()
        .filter(|actor| actor.key.side == BattleSide::Enemy)
    {
        let Some(drops) = &enemy.drops else { continue };
        // Each monster owns one core. A non-boss core may shatter; the roll is skipped for
        // bosses and for zero odds so those paths leave the RNG stream untouched.
        let break_percent = if enemy.boss {
            0
        } else if enemy.rough_kill {
            battle_balance.mc_break_rough_percent
        } else {
            battle_balance.mc_break_percent
        };
        let shattered = !drops.mc.is_empty()
            && break_percent > 0
            && rng.below(100) < u64::from(break_percent.min(100));
        if shattered {
            shattered_cores += 1;
        }
        for core in drops.mc.iter().filter(|_| !shattered) {
            let id = magic_core_id(core.size).to_owned();
            let entry = totals.entry(id).or_insert((0, true));
            entry.0 = entry.0.saturating_add(core.qty.get());
        }
        for pool in &drops.loot {
            if let Some(drop) = pick_loot(&pool.pool, rng) {
                let entry = totals.entry(drop.item.clone()).or_insert((0, false));
                entry.0 = entry.0.saturating_add(1);
            }
        }
    }
    let loot = totals
        .into_iter()
        .map(|(item_id, (quantity, magic_core))| LootReward {
            name: if magic_core {
                magic_core_name(&item_id).to_owned()
            } else {
                display_item_name(&item_id)
            },
            item_id,
            quantity,
            magic_core,
        })
        .collect();
    (loot, shattered_cores)
}

fn pick_loot<'a>(pool: &'a [EnemyLootEntry], rng: &mut GameplayRng) -> Option<&'a EnemyLootEntry> {
    let total = pool
        .iter()
        .map(|entry| u64::from(entry.weight.get()))
        .sum::<u64>();
    if total == 0 {
        return None;
    }
    let mut roll = rng.below(total);
    for entry in pool {
        let weight = u64::from(entry.weight.get());
        if roll < weight {
            return Some(entry);
        }
        roll -= weight;
    }
    None
}

fn magic_core_id(size: MagicCoreSize) -> &'static str {
    match size {
        MagicCoreSize::ExtraSmall => "mc_xs",
        MagicCoreSize::Small => "mc_s",
        MagicCoreSize::Medium => "mc_m",
        MagicCoreSize::Large => "mc_l",
        MagicCoreSize::ExtraLarge => "mc_xl",
    }
}

fn magic_core_name(id: &str) -> &'static str {
    match id {
        "mc_xs" => "Magic Core (XS)",
        "mc_s" => "Magic Core (S)",
        "mc_m" => "Magic Core (M)",
        "mc_l" => "Magic Core (L)",
        "mc_xl" => "Magic Core (XL)",
        _ => "Magic Core",
    }
}

fn display_item_name(id: &str) -> String {
    id.split('_')
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug)]
pub(super) enum RewardError {
    AlreadyApplied,
    MissingPartyMember(String),
    MissingClass(String),
    Repository(RepositoryError),
}

impl From<RepositoryError> for RewardError {
    fn from(value: RepositoryError) -> Self {
        Self::Repository(value)
    }
}

impl fmt::Display for RewardError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyApplied => formatter.write_str("battle rewards were already applied"),
            Self::MissingPartyMember(id) => {
                write!(formatter, "reward party member `{id}` is missing")
            }
            Self::MissingClass(id) => write!(formatter, "reward class `{id}` is missing"),
            Self::Repository(error) => {
                write!(formatter, "reward repository update failed: {error}")
            }
        }
    }
}

impl Error for RewardError {}
