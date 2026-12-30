//! Mutable state for one runtime party member.
//!
//! [`PartyMember`] remains the immutable scenario definition for portraits, recruitment,
//! authored join conditions, and initial values. This type copies only session state that the
//! the runtime mutates or saves, plus stable identity/class linkage used to find
//! immutable class data. It deliberately does not cache class growth, abilities, equipment
//! compatibility, item definitions, or inventory ownership.
//!
//! An empty equipment slot is `Option<String>` rather than an empty string, so absence cannot be confused with an item id. Initial catalog values are
//! validated rather than silently clamped. Later mutations clamp HP, MP, and EXP at their source
//! bounds. Level thresholds/growth and serialization remain later systems.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
};

use crate::{
    battle_tactics::BattleTactics,
    scenario_balance::ProgressionBalance,
    scenario_class::ClassDefinition,
    scenario_party::{PartyEquipment, PartyMember, PartyRow, PartyStats},
};

/// Mutable state for one active or recruitable party member.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeMember {
    id: String,
    name: String,
    protagonist: bool,
    class_id: String,
    level: u32,
    experience: u32,
    experience_next: u32,
    health: u32,
    max_health: u32,
    mana: u32,
    max_mana: u32,
    /// Hundredths of one MP earned by world recovery. Survives battles and map changes;
    /// not saved, so loading can discard less than one MP.
    mana_regen_hundredths: u8,
    stats: RuntimeMemberStats,
    row: PartyRow,
    tactics: BattleTactics,
    equipment: RuntimeEquipment,
    status_effects: BTreeSet<crate::scenario_item::ItemStatus>,
    /// Ordered battle ability IDs, independent of ability rank.
    pub(crate) favorites: Vec<String>,
    /// Battle casts per class ability id; decides each ability's rank. Field casts don't count.
    ability_uses: BTreeMap<String, u32>,
}

impl RuntimeMember {
    /// Copies mutable initial state from one validated scenario member definition.
    ///
    /// Referential validation of ids remains the scenario validator's responsibility. This
    /// boundary validates numeric session invariants against the selected balance data and
    /// rejects bad authored state rather than changing it during new-game construction.
    /// `class` must be the member's own class definition; it supplies the EXP curve used for
    /// the first threshold. Every caller resolves it from `member`'s `class_id`.
    pub fn try_from_catalog(
        member: &PartyMember,
        class: &ClassDefinition,
        progression: &ProgressionBalance,
    ) -> Result<Self, RuntimeMemberError> {
        let data = member.data();
        let level_cap = progression.level_cap.get();
        let experience_cap = progression.exp_cap.get();

        if data.level == 0 || data.level > level_cap {
            return Err(RuntimeMemberError::LevelOutsideBalance {
                member_id: data.id.clone(),
                level: data.level,
                level_cap,
            });
        }
        if data.exp > experience_cap {
            return Err(RuntimeMemberError::ExperienceAboveBalance {
                member_id: data.id.clone(),
                experience: data.exp,
                experience_cap,
            });
        }
        if data.hp_max == 0 {
            return Err(RuntimeMemberError::ZeroMaxHealth {
                member_id: data.id.clone(),
            });
        }
        if data.hp > data.hp_max {
            return Err(RuntimeMemberError::HealthAboveMaximum {
                member_id: data.id.clone(),
                health: data.hp,
                max_health: data.hp_max,
            });
        }
        if data.mp > data.mp_max {
            return Err(RuntimeMemberError::ManaAboveMaximum {
                member_id: data.id.clone(),
                mana: data.mp,
                max_mana: data.mp_max,
            });
        }

        Ok(Self {
            id: data.id.clone(),
            name: data.name.clone(),
            protagonist: member.is_protagonist(),
            class_id: data.class_id.clone(),
            level: data.level,
            experience: data.exp,
            // The source attaches class data before deriving the next threshold, so a member
            // reads its real requirement the moment it joins rather than after its first award.
            experience_next: if data.level >= level_cap {
                0
            } else {
                experience_required(class, data.level.saturating_add(1))
            },
            health: data.hp,
            max_health: data.hp_max,
            mana: data.mp,
            max_mana: data.mp_max,
            mana_regen_hundredths: 0,
            stats: RuntimeMemberStats::from(&data.stats),
            row: data.row,
            tactics: BattleTactics::default(),
            equipment: RuntimeEquipment::from(&data.equipped),
            status_effects: BTreeSet::new(),
            favorites: Vec::new(),
            ability_uses: BTreeMap::new(),
        })
    }

    /// Restores one native-save member after applying the same numeric invariants as new game.
    pub(crate) fn try_from_saved(
        parts: RuntimeMemberParts,
        progression: &ProgressionBalance,
    ) -> Result<Self, RuntimeMemberError> {
        validate_member_numbers(
            &parts.id,
            parts.level,
            parts.experience,
            parts.health,
            parts.max_health,
            parts.mana,
            parts.max_mana,
            progression,
        )?;
        if parts.id.is_empty() {
            return Err(RuntimeMemberError::EmptyId);
        }
        if parts.name.is_empty() {
            return Err(RuntimeMemberError::EmptyName {
                member_id: parts.id,
            });
        }
        if parts.class_id.is_empty() {
            return Err(RuntimeMemberError::EmptyClassId {
                member_id: parts.id,
            });
        }
        for (slot, item) in EquipmentSlot::ALL.into_iter().zip(parts.equipment.iter()) {
            if item.as_deref() == Some("") {
                return Err(RuntimeMemberError::EmptyEquipmentId {
                    member_id: parts.id,
                    slot,
                });
            }
        }
        let mut status_effects = BTreeSet::new();
        for status in parts.status_effects {
            if !status_effects.insert(status) {
                return Err(RuntimeMemberError::DuplicateStatusEffect {
                    member_id: parts.id,
                    status,
                });
            }
        }
        Ok(Self {
            id: parts.id,
            name: parts.name,
            protagonist: parts.protagonist,
            class_id: parts.class_id,
            level: parts.level,
            experience: parts.experience,
            experience_next: parts.experience_next,
            health: parts.health,
            max_health: parts.max_health,
            mana: parts.mana,
            max_mana: parts.max_mana,
            mana_regen_hundredths: 0,
            stats: RuntimeMemberStats {
                strength: parts.stats[0],
                dexterity: parts.stats[1],
                constitution: parts.stats[2],
                intelligence: parts.stats[3],
            },
            row: parts.row,
            tactics: parts.tactics,
            equipment: RuntimeEquipment {
                weapon: parts.equipment[0].clone(),
                shield: parts.equipment[1].clone(),
                helmet: parts.equipment[2].clone(),
                body: parts.equipment[3].clone(),
                accessory: parts.equipment[4].clone(),
            },
            status_effects,
            favorites: parts.favorites,
            ability_uses: parts.ability_uses,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Changes only this session member's display name; catalog identity and class linkage stay immutable.
    pub(crate) fn rename(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    pub fn is_protagonist(&self) -> bool {
        self.protagonist
    }

    pub fn class_id(&self) -> &str {
        &self.class_id
    }

    pub fn level(&self) -> u32 {
        self.level
    }

    pub fn experience(&self) -> u32 {
        self.experience
    }

    pub fn experience_next(&self) -> u32 {
        self.experience_next
    }

    pub fn health(&self) -> u32 {
        self.health
    }

    pub fn max_health(&self) -> u32 {
        self.max_health
    }

    pub fn mana(&self) -> u32 {
        self.mana
    }

    pub fn max_mana(&self) -> u32 {
        self.max_mana
    }

    pub fn stats(&self) -> &RuntimeMemberStats {
        &self.stats
    }

    pub fn row(&self) -> PartyRow {
        self.row
    }

    /// How this member acts in battle: on the player's orders or automatically.
    pub fn tactics(&self) -> BattleTactics {
        self.tactics
    }

    pub(crate) fn set_tactics(&mut self, tactics: BattleTactics) {
        self.tactics = tactics;
    }

    /// Battle casts per class ability id, in id order.
    pub(crate) fn ability_uses(&self) -> &BTreeMap<String, u32> {
        &self.ability_uses
    }

    /// How many times `ability_id` was cast in battle.
    pub(crate) fn ability_use_count(&self, ability_id: &str) -> u32 {
        self.ability_uses.get(ability_id).copied().unwrap_or(0)
    }

    /// Records `casts` more battle casts of `ability_id`.
    pub(crate) fn add_ability_uses(&mut self, ability_id: &str, casts: u32) {
        if casts > 0 {
            let uses = self.ability_uses.entry(ability_id.to_owned()).or_insert(0);
            *uses = uses.saturating_add(casts);
        }
    }

    /// Moves this member to a battle row and returns the previous row.
    ///
    /// Runtime party state owns member lookup and exposes the public row-change operation. The
    /// row itself stays here so there is only one mutable source of truth for member position.
    pub(crate) fn set_row(&mut self, row: PartyRow) -> PartyRow {
        std::mem::replace(&mut self.row, row)
    }

    pub fn equipment(&self) -> &RuntimeEquipment {
        &self.equipment
    }

    pub fn is_knocked_out(&self) -> bool {
        self.health == 0
    }

    pub fn status_effects(
        &self,
    ) -> impl ExactSizeIterator<Item = crate::scenario_item::ItemStatus> + '_ {
        self.status_effects.iter().copied()
    }

    pub fn has_status(&self, status: crate::scenario_item::ItemStatus) -> bool {
        self.status_effects.contains(&status)
    }

    pub fn add_status(&mut self, status: crate::scenario_item::ItemStatus) -> bool {
        self.status_effects.insert(status)
    }

    pub fn cure_status(&mut self, status: crate::scenario_item::ItemStatus) -> bool {
        self.status_effects.remove(&status)
    }

    /// Applies the inn's full-party recovery semantics, including knocked-out members.
    pub(crate) fn recover_at_inn(&mut self) {
        self.health = self.max_health;
        self.mana = self.max_mana;
        self.mana_regen_hundredths = 0;
        self.status_effects.clear();
    }

    /// Applies damage, floors health at zero, and returns actual health lost.
    pub fn apply_damage(&mut self, amount: u32) -> u32 {
        let actual = amount.min(self.health);
        self.health -= actual;
        actual
    }

    /// Restores a living member's health and returns the actual amount restored.
    ///
    /// Ordinary source healing does not revive a knocked-out member. Dedicated revive behavior
    /// remains with the later item/spell effect system.
    pub fn restore_health(&mut self, amount: u32) -> u32 {
        if self.is_knocked_out() {
            return 0;
        }
        let before = self.health;
        self.health = self.health.saturating_add(amount).min(self.max_health);
        self.health - before
    }

    /// Revives a knocked-out member to the authored fraction of maximum health.
    pub(crate) fn revive(&mut self, fraction: f64) -> u32 {
        if !self.is_knocked_out() {
            return 0;
        }
        self.health = ((f64::from(self.max_health) * fraction) as u32)
            .max(1)
            .min(self.max_health);
        self.health
    }

    /// Spends up to the available mana and returns the actual amount spent.
    pub fn spend_mana(&mut self, amount: u32) -> u32 {
        let actual = amount.min(self.mana);
        self.mana -= actual;
        actual
    }

    /// Restores mana up to its maximum and returns the actual amount restored.
    pub fn restore_mana(&mut self, amount: u32) -> u32 {
        let before = self.mana;
        self.mana = self.mana.saturating_add(amount).min(self.max_mana);
        if self.mana == self.max_mana {
            self.mana_regen_hundredths = 0;
        }
        self.mana - before
    }

    /// Recovers an exact percentage per world tick, carrying fractional MP forward.
    pub(crate) fn regenerate_mana_percent(&mut self, percent: u32, ticks: u32) {
        if self.is_knocked_out() {
            return;
        }
        let hundredths = u128::from(self.mana_regen_hundredths)
            + u128::from(self.max_mana) * u128::from(percent) * u128::from(ticks);
        self.mana_regen_hundredths = (hundredths % 100) as u8;
        self.restore_mana(u32::try_from(hundredths / 100).unwrap_or(u32::MAX));
    }

    pub(crate) fn sync_battle_pools(&mut self, health: u32, mana: u32) {
        self.health = health.min(self.max_health);
        self.mana = mana.min(self.max_mana);
        if self.mana == self.max_mana {
            self.mana_regen_hundredths = 0;
        }
    }

    /// Adds EXP up to the selected scenario cap, without applying level thresholds.
    ///
    /// The source awards no EXP once a member is already at the level cap. M10 owns threshold
    /// calculation and level growth; this method only preserves the capped accumulator rule.
    pub fn add_experience(&mut self, amount: u32, progression: &ProgressionBalance) -> u32 {
        if self.level >= progression.level_cap.get() {
            return 0;
        }
        let before = self.experience;
        self.experience = self
            .experience
            .saturating_add(amount)
            .min(progression.exp_cap.get());
        self.experience.saturating_sub(before)
    }

    /// Levels a freshly built level-1 member up to `target_level` as if it had earned each level
    /// normally: class growth per level, full HP/MP, and EXP set to `target_level`'s threshold
    /// so the next-level bar starts empty. A target at or below the current level is a no-op, and
    /// a target past the level or EXP cap stops at the cap.
    pub(crate) fn rebuild_to_level(
        &mut self,
        target_level: u32,
        class: &ClassDefinition,
        progression: &ProgressionBalance,
    ) -> ExperienceProgression {
        if target_level <= self.level {
            return ExperienceProgression {
                added: 0,
                level_ups: Vec::new(),
            };
        }
        self.experience = experience_required(class, target_level).min(progression.exp_cap.get());
        let mut result = self.apply_experience_progression(0, class, progression);
        result.added = self.experience;
        result
    }

    /// Save migration for a changed level curve: when the stored EXP reaches a higher level on
    /// `class`'s current curve than the stored level, rebuilds level, stats and max HP/MP from
    /// `catalog` (the member's authored start) with normal class growth up to that level. EXP
    /// itself is kept, and current HP/MP keep their fraction of the maximum (a KO stays a KO,
    /// a living member keeps at least 1 HP). Returns whether anything changed.
    ///
    /// Play never leaves a member below its EXP level (every award levels through all crossed
    /// thresholds), so a migrated member loads unchanged the next time: no marker is needed.
    pub(crate) fn migrate_to_experience_level(
        &mut self,
        catalog: &PartyMember,
        class: &ClassDefinition,
        progression: &ProgressionBalance,
    ) -> Result<bool, RuntimeMemberError> {
        let target = level_for_experience(class, self.experience, progression);
        if target <= self.level {
            return Ok(false);
        }
        let mut rebuilt = Self::try_from_catalog(catalog, class, progression)?;
        rebuilt.rebuild_to_level(target, class, progression);
        self.health = keep_ratio(self.health, self.max_health, rebuilt.max_health);
        self.mana = keep_ratio(self.mana, self.max_mana, rebuilt.max_mana);
        self.level = rebuilt.level;
        self.experience_next = rebuilt.experience_next;
        self.max_health = rebuilt.max_health;
        self.max_mana = rebuilt.max_mana;
        self.mana_regen_hundredths = 0;
        self.stats = rebuilt.stats;
        Ok(true)
    }

    pub(crate) fn apply_experience_progression(
        &mut self,
        amount: u32,
        class: &ClassDefinition,
        progression: &ProgressionBalance,
    ) -> ExperienceProgression {
        let added = self.add_experience(amount, progression);
        let mut level_ups = Vec::new();
        while self.level < progression.level_cap.get()
            && self.experience >= experience_required(class, self.level.saturating_add(1))
        {
            let old_level = self.level;
            self.level += 1;
            let growth_index =
                (self.level.saturating_sub(1) as usize) % class.stat_growth.strength.len();
            let strength = class.stat_growth.strength[growth_index];
            let dexterity = class.stat_growth.dex[growth_index];
            let constitution = class.stat_growth.con[growth_index];
            let intelligence = class.stat_growth.intelligence[growth_index];
            self.stats.strength = self.stats.strength.saturating_add(strength);
            self.stats.dexterity = self.stats.dexterity.saturating_add(dexterity);
            self.stats.constitution = self.stats.constitution.saturating_add(constitution);
            self.stats.intelligence = self.stats.intelligence.saturating_add(intelligence);
            // Adding raw CON here would inflate HP far past any enemy's
            // reach. Dividing keeps CON meaningful without outrunning the damage scale.
            let health = level_gain(
                self.stats.constitution,
                f64::from(progression.hp_growth_con_divisor.get()),
                progression.hp_growth_flat.get(),
            );
            let mana = level_gain(
                self.stats.intelligence,
                progression.mp_growth_int_divisor.get(),
                progression.mp_growth_flat.get(),
            );
            self.max_health = self.max_health.saturating_add(health);
            self.max_mana = self.max_mana.saturating_add(mana);
            self.health = self.max_health;
            self.mana = self.max_mana;
            self.mana_regen_hundredths = 0;
            level_ups.push(RuntimeLevelUp {
                old_level,
                new_level: self.level,
                health,
                mana,
                strength,
                dexterity,
                constitution,
                intelligence,
                max_health: self.max_health,
                max_mana: self.max_mana,
                total_strength: self.stats.strength,
                total_dexterity: self.stats.dexterity,
                total_constitution: self.stats.constitution,
                total_intelligence: self.stats.intelligence,
            });
        }
        self.experience_next = if self.level >= progression.level_cap.get() {
            0
        } else {
            experience_required(class, self.level.saturating_add(1))
        };
        ExperienceProgression { added, level_ups }
    }

    /// Replaces one slot after a caller has validated inventory ownership and compatibility.
    ///
    /// Those transactional checks belong to the caller; this value-level operation rejects an
    /// empty-string item id and returns the displaced item id for that later transaction.
    pub fn equip(
        &mut self,
        slot: EquipmentSlot,
        item_id: impl Into<String>,
    ) -> Result<Option<String>, EquipmentMutationError> {
        let item_id = item_id.into();
        if item_id.is_empty() {
            return Err(EquipmentMutationError { slot });
        }
        Ok(self.equipment.replace(slot, Some(item_id)))
    }

    /// Clears one slot and returns its previous item id, if any.
    pub fn unequip(&mut self, slot: EquipmentSlot) -> Option<String> {
        self.equipment.replace(slot, None)
    }
}

/// Resolves the class definition a test needs to build a runtime member.
///
/// Shipped ids load their real file so EXP-threshold assertions stay honest. Invented fixture
/// ids borrow the hero curve under their own id, since those tests only need a well-formed class.
#[cfg(test)]
pub(crate) fn test_class(class_id: &str) -> ClassDefinition {
    fn parse(document: &str) -> ClassDefinition {
        crate::scenario_yaml::from_str(document).expect("shipped class should deserialize")
    }
    const HERO: &str = include_str!(scenario_file!("data/classes/hero.yaml"));
    match class_id {
        "hero" => parse(HERO),
        "cleric" => parse(include_str!(scenario_file!("data/classes/cleric.yaml"))),
        "rogue" => parse(include_str!(scenario_file!("data/classes/rogue.yaml"))),
        "sorcerer" => parse(include_str!(scenario_file!("data/classes/sorcerer.yaml"))),
        "warrior" => parse(include_str!(scenario_file!("data/classes/warrior.yaml"))),
        invented => {
            let mut class = parse(HERO);
            class.class_id = invented.to_owned();
            class
        }
    }
}

/// Resolves the class for one catalog member, for tests that build it directly.
#[cfg(test)]
pub(crate) fn test_class_of(member: &PartyMember) -> ClassDefinition {
    test_class(&member.data().class_id)
}

/// The level `experience` reaches on `class`'s curve, at most the level cap.
pub(crate) fn level_for_experience(
    class: &ClassDefinition,
    experience: u32,
    progression: &ProgressionBalance,
) -> u32 {
    let mut level = 1;
    while level < progression.level_cap.get()
        && experience >= experience_required(class, level.saturating_add(1))
    {
        level += 1;
    }
    level
}

/// `current` scaled from `old_max` to `new_max`, rounded. Zero stays zero and a non-zero value
/// stays at least one; an empty old pool (`old_max` 0) counts as full.
fn keep_ratio(current: u32, old_max: u32, new_max: u32) -> u32 {
    if old_max == 0 {
        return new_max;
    }
    if current == 0 || new_max == 0 {
        return 0;
    }
    let scaled = (u64::from(current.min(old_max)) * u64::from(new_max) + u64::from(old_max) / 2)
        / u64::from(old_max);
    u32::try_from(scaled).unwrap_or(new_max).clamp(1, new_max)
}

/// One level's HP or MP gain: `floor(stat / divisor + flat)`. With the default integer divisor
/// and whole flat this equals the former `stat / divisor + flat` integer formula exactly.
fn level_gain(stat: u32, divisor: f64, flat: f64) -> u32 {
    // Float-to-int `as` saturates, so a huge stat cannot wrap.
    (f64::from(stat) / divisor + flat).floor() as u32
}

pub(crate) fn experience_required(class: &ClassDefinition, level: u32) -> u32 {
    (f64::from(class.exp_base.get()) * f64::from(level).powf(class.exp_factor.get())) as u32
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ExperienceProgression {
    pub(crate) added: u32,
    pub(crate) level_ups: Vec<RuntimeLevelUp>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RuntimeLevelUp {
    pub(crate) old_level: u32,
    pub(crate) new_level: u32,
    pub(crate) health: u32,
    pub(crate) mana: u32,
    pub(crate) strength: u32,
    pub(crate) dexterity: u32,
    pub(crate) constitution: u32,
    pub(crate) intelligence: u32,
    pub(crate) max_health: u32,
    pub(crate) max_mana: u32,
    pub(crate) total_strength: u32,
    pub(crate) total_dexterity: u32,
    pub(crate) total_constitution: u32,
    pub(crate) total_intelligence: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RuntimeMemberParts {
    pub id: String,
    pub name: String,
    pub protagonist: bool,
    pub class_id: String,
    pub level: u32,
    pub experience: u32,
    pub experience_next: u32,
    pub health: u32,
    pub max_health: u32,
    pub mana: u32,
    pub max_mana: u32,
    pub stats: [u32; 4],
    pub row: PartyRow,
    pub tactics: BattleTactics,
    pub equipment: [Option<String>; 5],
    pub status_effects: Vec<crate::scenario_item::ItemStatus>,
    pub favorites: Vec<String>,
    pub ability_uses: BTreeMap<String, u32>,
}

#[expect(
    clippy::too_many_arguments,
    reason = "the validation boundary checks one complete persisted member numeric record"
)]
fn validate_member_numbers(
    member_id: &str,
    level: u32,
    experience: u32,
    health: u32,
    max_health: u32,
    mana: u32,
    max_mana: u32,
    progression: &ProgressionBalance,
) -> Result<(), RuntimeMemberError> {
    let level_cap = progression.level_cap.get();
    let experience_cap = progression.exp_cap.get();
    if level == 0 || level > level_cap {
        return Err(RuntimeMemberError::LevelOutsideBalance {
            member_id: member_id.to_owned(),
            level,
            level_cap,
        });
    }
    if experience > experience_cap {
        return Err(RuntimeMemberError::ExperienceAboveBalance {
            member_id: member_id.to_owned(),
            experience,
            experience_cap,
        });
    }
    if max_health == 0 {
        return Err(RuntimeMemberError::ZeroMaxHealth {
            member_id: member_id.to_owned(),
        });
    }
    if health > max_health {
        return Err(RuntimeMemberError::HealthAboveMaximum {
            member_id: member_id.to_owned(),
            health,
            max_health,
        });
    }
    if mana > max_mana {
        return Err(RuntimeMemberError::ManaAboveMaximum {
            member_id: member_id.to_owned(),
            mana,
            max_mana,
        });
    }
    Ok(())
}

/// Mutable base stats saved with the member. Equipment-derived totals remain computed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeMemberStats {
    strength: u32,
    dexterity: u32,
    constitution: u32,
    intelligence: u32,
}

impl RuntimeMemberStats {
    pub fn strength(&self) -> u32 {
        self.strength
    }

    pub fn dexterity(&self) -> u32 {
        self.dexterity
    }

    pub fn constitution(&self) -> u32 {
        self.constitution
    }

    pub fn intelligence(&self) -> u32 {
        self.intelligence
    }
}

impl From<&PartyStats> for RuntimeMemberStats {
    fn from(stats: &PartyStats) -> Self {
        Self {
            strength: stats.strength,
            dexterity: stats.dex,
            constitution: stats.con,
            intelligence: stats.intelligence,
        }
    }
}

/// The five fixed mutable equipment slots, using `None` for unequipped.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RuntimeEquipment {
    weapon: Option<String>,
    shield: Option<String>,
    helmet: Option<String>,
    body: Option<String>,
    accessory: Option<String>,
}

impl RuntimeEquipment {
    pub fn get(&self, slot: EquipmentSlot) -> Option<&str> {
        self.slot(slot).as_deref()
    }

    fn slot(&self, slot: EquipmentSlot) -> &Option<String> {
        match slot {
            EquipmentSlot::Weapon => &self.weapon,
            EquipmentSlot::Shield => &self.shield,
            EquipmentSlot::Helmet => &self.helmet,
            EquipmentSlot::Body => &self.body,
            EquipmentSlot::Accessory => &self.accessory,
        }
    }

    fn replace(&mut self, slot: EquipmentSlot, item: Option<String>) -> Option<String> {
        let target = match slot {
            EquipmentSlot::Weapon => &mut self.weapon,
            EquipmentSlot::Shield => &mut self.shield,
            EquipmentSlot::Helmet => &mut self.helmet,
            EquipmentSlot::Body => &mut self.body,
            EquipmentSlot::Accessory => &mut self.accessory,
        };
        std::mem::replace(target, item)
    }
}

impl From<&PartyEquipment> for RuntimeEquipment {
    fn from(equipment: &PartyEquipment) -> Self {
        fn item(id: &str) -> Option<String> {
            (!id.is_empty()).then(|| id.to_owned())
        }

        Self {
            weapon: item(&equipment.weapon),
            shield: item(&equipment.shield),
            helmet: item(&equipment.helmet),
            body: item(&equipment.body),
            accessory: item(&equipment.accessory),
        }
    }
}

/// Stable equipment-slot vocabulary shared by member state and later equipment services.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EquipmentSlot {
    Weapon,
    Shield,
    Helmet,
    Body,
    Accessory,
}

impl EquipmentSlot {
    pub const ALL: [Self; 5] = [
        Self::Weapon,
        Self::Shield,
        Self::Helmet,
        Self::Body,
        Self::Accessory,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Weapon => "weapon",
            Self::Shield => "shield",
            Self::Helmet => "helmet",
            Self::Body => "body",
            Self::Accessory => "accessory",
        }
    }
}

/// Invalid authored numeric state at the catalog-to-runtime boundary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RuntimeMemberError {
    EmptyId,
    EmptyName {
        member_id: String,
    },
    EmptyClassId {
        member_id: String,
    },
    EmptyEquipmentId {
        member_id: String,
        slot: EquipmentSlot,
    },
    DuplicateStatusEffect {
        member_id: String,
        status: crate::scenario_item::ItemStatus,
    },
    LevelOutsideBalance {
        member_id: String,
        level: u32,
        level_cap: u32,
    },
    ExperienceAboveBalance {
        member_id: String,
        experience: u32,
        experience_cap: u32,
    },
    ZeroMaxHealth {
        member_id: String,
    },
    HealthAboveMaximum {
        member_id: String,
        health: u32,
        max_health: u32,
    },
    ManaAboveMaximum {
        member_id: String,
        mana: u32,
        max_mana: u32,
    },
}

impl fmt::Display for RuntimeMemberError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyId => formatter.write_str("member id must not be empty"),
            Self::EmptyName { member_id } => {
                write!(formatter, "member `{member_id}` name must not be empty")
            }
            Self::EmptyClassId { member_id } => {
                write!(formatter, "member `{member_id}` class id must not be empty")
            }
            Self::EmptyEquipmentId { member_id, slot } => write!(
                formatter,
                "member `{member_id}` equipment slot `{}` has an empty item id",
                slot.as_str()
            ),
            Self::DuplicateStatusEffect { member_id, status } => write!(
                formatter,
                "member `{member_id}` contains duplicate status effect `{status:?}`"
            ),
            Self::LevelOutsideBalance {
                member_id,
                level,
                level_cap,
            } => write!(
                formatter,
                "member `{member_id}` level {level} is outside 1..={level_cap}"
            ),
            Self::ExperienceAboveBalance {
                member_id,
                experience,
                experience_cap,
            } => write!(
                formatter,
                "member `{member_id}` EXP {experience} exceeds cap {experience_cap}"
            ),
            Self::ZeroMaxHealth { member_id } => {
                write!(
                    formatter,
                    "member `{member_id}` maximum health must be positive"
                )
            }
            Self::HealthAboveMaximum {
                member_id,
                health,
                max_health,
            } => write!(
                formatter,
                "member `{member_id}` health {health} exceeds maximum {max_health}"
            ),
            Self::ManaAboveMaximum {
                member_id,
                mana,
                max_mana,
            } => write!(
                formatter,
                "member `{member_id}` mana {mana} exceeds maximum {max_mana}"
            ),
        }
    }
}

impl Error for RuntimeMemberError {}

/// Empty item ids are not valid equipped values in runtime state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EquipmentMutationError {
    pub slot: EquipmentSlot,
}

impl fmt::Display for EquipmentMutationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "equipment slot `{}` requires a non-empty item id",
            self.slot.as_str()
        )
    }
}

impl Error for EquipmentMutationError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        scenario_balance::{PositiveInteger, ProgressionBalance},
        scenario_party::{PartyCatalog, PartyMemberData},
        scenario_yaml,
    };

    type InvalidCatalogCase = (fn(&mut PartyMemberData), RuntimeMemberError);

    fn catalog() -> PartyCatalog {
        scenario_yaml::from_str(include_str!(
            "../../../tests/fixtures/party-catalog-shapes.yaml"
        ))
        .expect("invented party catalog should deserialize")
    }

    fn progression(level_cap: u32, experience_cap: u32) -> ProgressionBalance {
        ProgressionBalance {
            level_cap: PositiveInteger::new(level_cap).expect("test level cap is positive"),
            exp_cap: PositiveInteger::new(experience_cap).expect("test EXP cap is positive"),
            hp_growth_con_divisor: PositiveInteger::new(4).expect("test divisor is positive"),
            ..crate::scenario_balance::BalanceData::default().progression
        }
    }

    fn hero_class() -> ClassDefinition {
        scenario_yaml::from_str(include_str!(scenario_file!("data/classes/hero.yaml"))).unwrap()
    }

    fn with_data(member: &mut PartyMember, mutate: impl FnOnce(&mut PartyMemberData)) {
        match member {
            PartyMember::Protagonist(data) | PartyMember::Recruit { member: data, .. } => {
                mutate(data);
            }
        }
    }

    #[test]
    fn a_catalog_member_carries_its_class_threshold_before_earning_any_experience() {
        // The source derives exp_next when it attaches class data, so a member recruited
        // mid-run shows a real requirement immediately instead of `EXP 0 / 0`.
        let party: PartyCatalog =
            scenario_yaml::from_str(include_str!(scenario_file!("data/party.yaml")))
                .expect("the shipped party catalog should deserialize");
        let elise = party
            .party
            .iter()
            .find(|member| member.data().id == "elise")
            .expect("the shipped party has elise");

        let runtime = RuntimeMember::try_from_catalog(
            elise,
            &test_class("cleric"),
            &progression(99, 999_999),
        )
        .expect("the shipped cleric should construct runtime state");

        assert_eq!(runtime.level(), 1);
        assert_eq!(runtime.experience(), 0);
        // cleric.yaml: exp_base 48, exp_factor 2.0 -> 48 * 2^2.
        assert_eq!(runtime.experience_next(), 192);
    }

    #[test]
    fn a_member_already_at_the_level_cap_has_no_next_threshold() {
        let mut source = catalog().party.remove(0);
        with_data(&mut source, |data| data.level = 10);

        let runtime = RuntimeMember::try_from_catalog(
            &source,
            &test_class_of(&source),
            &progression(10, 100),
        )
        .expect("a member at the level cap is valid");

        assert_eq!(runtime.experience_next(), 0);
    }

    #[test]
    fn construction_copies_only_runtime_state_and_keeps_stable_linkage() {
        let source = catalog().party.remove(0);
        let source_before = source.clone();
        let mut runtime = RuntimeMember::try_from_catalog(
            &source,
            &test_class_of(&source),
            &progression(100, 1_000_000),
        )
        .expect("valid invented member should construct runtime state");

        assert_eq!(runtime.id(), "ember");
        assert_eq!(runtime.name(), "Ember");
        assert!(runtime.is_protagonist());
        assert_eq!(runtime.class_id(), "vanguard");
        assert_eq!(runtime.level(), 1);
        assert_eq!(runtime.experience(), 0);
        assert_eq!((runtime.health(), runtime.max_health()), (22, 22));
        assert_eq!((runtime.mana(), runtime.max_mana()), (12, 12));
        assert_eq!(runtime.stats().strength(), 28);
        assert_eq!(runtime.stats().dexterity(), 17);
        assert_eq!(runtime.stats().constitution(), 28);
        assert_eq!(runtime.stats().intelligence(), 5);
        assert_eq!(runtime.row(), PartyRow::Front);
        assert_eq!(
            runtime.equipment().get(EquipmentSlot::Weapon),
            Some("iron_blade")
        );
        assert_eq!(runtime.equipment().get(EquipmentSlot::Accessory), None);

        assert_eq!(runtime.apply_damage(5), 5);
        runtime
            .equip(EquipmentSlot::Weapon, "invented_blade")
            .expect("non-empty equipment should be accepted at the value boundary");
        assert_eq!(
            source, source_before,
            "runtime mutation changed catalog data"
        );
    }

    #[test]
    fn class_threshold_and_one_level_growth_follow_the_stat_and_rescaled_hp_formulas() {
        let class = hero_class();
        assert_eq!(experience_required(&class, 2), 204);
        assert_eq!(experience_required(&class, 3), 459);
        assert_eq!(experience_required(&class, 10), 5_100);

        let source: PartyCatalog =
            scenario_yaml::from_str(include_str!(scenario_file!("data/party.yaml"))).unwrap();
        let mut member = RuntimeMember::try_from_catalog(
            &source.party[0],
            &test_class_of(&source.party[0]),
            &progression(100, 1_000_000),
        )
        .unwrap();
        member.apply_damage(10);
        member.spend_mana(10);
        let result = member.apply_experience_progression(204, &class, &progression(100, 1_000_000));

        assert_eq!(result.added, 204);
        assert_eq!(result.level_ups.len(), 1);
        let level = &result.level_ups[0];
        assert_eq!((level.old_level, level.new_level), (1, 2));
        assert_eq!(
            (
                level.strength,
                level.dexterity,
                level.constitution,
                level.intelligence,
            ),
            (2, 1, 2, 1)
        );
        // With the default knobs the MP gain is `int + 6`. The HP gain divides post-growth CON,
        // so this is `30 / 4 + 6 = 13` rather than `con + 6 = 36`: raw CON would inflate
        // level-22 HP to ~1,280 against an 88-ATK final boss.
        assert_eq!((level.health, level.mana), (13, 12));
        assert_eq!((member.max_health(), member.max_mana()), (35, 24));
        assert_eq!((member.health(), member.mana()), (35, 24));
        assert_eq!(member.experience_next(), 459);
    }

    #[test]
    fn level_migration_keeps_the_pool_fraction_a_knockout_and_a_sliver_of_health() {
        assert_eq!(keep_ratio(39, 78, 81), 41);
        assert_eq!(keep_ratio(78, 78, 81), 81);
        assert_eq!(keep_ratio(0, 78, 81), 0);
        assert_eq!(keep_ratio(1, 1_000, 10), 1);
        assert_eq!(keep_ratio(0, 0, 7), 7);
        assert_eq!(keep_ratio(5, 10, 0), 0);
    }

    #[test]
    fn default_growth_knobs_reproduce_the_former_integer_hp_and_mp_gains() {
        let defaults = progression(100, 1_000_000);
        for stat in 0..=2_000 {
            assert_eq!(
                level_gain(
                    stat,
                    f64::from(defaults.hp_growth_con_divisor.get()),
                    defaults.hp_growth_flat.get(),
                ),
                stat / 4 + 6,
                "HP gain at CON {stat}"
            );
            assert_eq!(
                level_gain(
                    stat,
                    defaults.mp_growth_int_divisor.get(),
                    defaults.mp_growth_flat.get(),
                ),
                stat + 6,
                "MP gain at INT {stat}"
            );
        }
        assert_eq!(level_gain(u32::MAX, 0.5, 6.0), u32::MAX);
    }

    #[test]
    fn authored_growth_knobs_floor_the_fractional_hp_and_mp_gains() {
        let class = hero_class();
        let source: PartyCatalog =
            scenario_yaml::from_str(include_str!(scenario_file!("data/party.yaml"))).unwrap();
        let tuned = ProgressionBalance {
            hp_growth_con_divisor: PositiveInteger::new(5).unwrap(),
            hp_growth_flat: crate::scenario_class::PositiveFinite::new(3.5).unwrap(),
            mp_growth_int_divisor: crate::scenario_class::PositiveFinite::new(1.45).unwrap(),
            mp_growth_flat: crate::scenario_class::PositiveFinite::new(4.8).unwrap(),
            ..progression(100, 1_000_000)
        };
        let mut member = RuntimeMember::try_from_catalog(&source.party[0], &class, &tuned).unwrap();
        let before = member.stats().clone();
        let threshold = experience_required(&class, 2);
        let result = member.apply_experience_progression(threshold, &class, &tuned);
        let level = &result.level_ups[0];
        let (con, int) = (
            before.constitution + level.constitution,
            before.intelligence + level.intelligence,
        );
        let expected_health = (f64::from(con) / 5.0 + 3.5).floor() as u32;
        let expected_mana = (f64::from(int) / 1.45 + 4.8).floor() as u32;
        assert_eq!((level.health, level.mana), (expected_health, expected_mana));
    }

    /// Level-curve stretch factor (Phase 0b): the shipped curve reaches each story point at
    /// `round(STRETCH * L)` where the pre-stretch curve was at level `L`.
    const STRETCH: f64 = 1.4;

    /// One pinned (level, [STR, DEX, CON, INT, max HP, max MP]) row.
    type PinnedLevel = (u32, [u32; 6]);

    /// Innate (STR, DEX, CON, INT, max HP, max MP) of each shipped member at levels 5, 10, 15
    /// and 20 under the pre-stretch data (`exp_base` 90-110, the old growth cycles, HP
    /// `CON / 4 + 6` and MP `INT + 6` per level). Pinned because that data no longer ships.
    const PRE_STRETCH: [(&str, [PinnedLevel; 4]); 5] = [
        (
            "aric",
            [
                (5, [38, 25, 38, 10, 78, 69]),
                (10, [52, 35, 49, 17, 162, 171]),
                (15, [65, 45, 61, 23, 260, 304]),
                (20, [79, 55, 72, 30, 373, 471]),
            ],
        ),
        (
            "elise",
            [
                (5, [31, 32, 36, 34, 73, 160]),
                (10, [38, 38, 48, 49, 155, 405]),
                (15, [44, 45, 60, 64, 252, 725]),
                (20, [51, 51, 72, 79, 364, 1120]),
            ],
        ),
        (
            "reiya",
            [
                (5, [22, 25, 23, 38, 65, 174]),
                (10, [27, 35, 29, 55, 127, 445]),
                (15, [32, 45, 35, 73, 195, 804]),
                (20, [37, 55, 41, 90, 272, 1250]),
            ],
        ),
        (
            "jep",
            [
                (5, [26, 41, 24, 9, 67, 64]),
                (10, [36, 58, 32, 14, 131, 154]),
                (15, [46, 76, 39, 19, 204, 269]),
                (20, [56, 93, 47, 24, 287, 409]),
            ],
        ),
        (
            "kael",
            [
                (5, [49, 12, 50, 9, 90, 64]),
                (10, [63, 18, 65, 14, 192, 154]),
                (15, [77, 24, 80, 19, 313, 269]),
                (20, [91, 30, 95, 24, 452, 409]),
            ],
        ),
    ];

    #[test]
    fn the_stretched_curve_keeps_stats_hp_and_mp_within_five_percent_per_story_point() {
        let source: PartyCatalog =
            scenario_yaml::from_str(include_str!(scenario_file!("data/party.yaml"))).unwrap();
        let balance: crate::scenario_balance::BalanceData =
            scenario_yaml::from_str(include_str!(scenario_file!("data/balance.yaml"))).unwrap();
        let progression = &balance.progression;
        for (member_id, rows) in PRE_STRETCH {
            let catalog = source
                .party
                .iter()
                .find(|member| member.data().id == member_id)
                .expect("pinned member ships");
            let class = test_class_of(catalog);
            for (old_level, old) in rows {
                let level = (STRETCH * f64::from(old_level)).round() as u32;
                let mut member =
                    RuntimeMember::try_from_catalog(catalog, &class, progression).unwrap();
                member.rebuild_to_level(level, &class, progression);
                assert_eq!(member.level(), level);
                let stats = member.stats();
                let new = [
                    stats.strength(),
                    stats.dexterity(),
                    stats.constitution(),
                    stats.intelligence(),
                    member.max_health(),
                    member.max_mana(),
                ];
                for ((name, old), new) in ["STR", "DEX", "CON", "INT", "HP", "MP"]
                    .into_iter()
                    .zip(old)
                    .zip(new)
                {
                    let drift = (f64::from(new) - f64::from(old)).abs() / f64::from(old);
                    assert!(
                        drift <= 0.05,
                        "{member_id} {name} at L{level} is {new}; L{old_level} was {old}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_production_class_threshold_curve_matches_the_source_values() {
        let fixtures = [
            (
                include_str!(scenario_file!("data/classes/cleric.yaml")),
                [192, 432, 4_800],
            ),
            (
                include_str!(scenario_file!("data/classes/hero.yaml")),
                [204, 459, 5_100],
            ),
            (
                include_str!(scenario_file!("data/classes/rogue.yaml")),
                [184, 414, 4_600],
            ),
            (
                include_str!(scenario_file!("data/classes/sorcerer.yaml")),
                [192, 432, 4_800],
            ),
            (
                include_str!(scenario_file!("data/classes/warrior.yaml")),
                [224, 504, 5_600],
            ),
        ];
        for (document, expected) in fixtures {
            let class: ClassDefinition = scenario_yaml::from_str(document).unwrap();
            assert_eq!(
                [
                    experience_required(&class, 2),
                    experience_required(&class, 3),
                    experience_required(&class, 10),
                ],
                expected,
                "{} threshold curve",
                class.class_id
            );
        }
    }

    #[test]
    fn one_experience_award_applies_every_crossed_level_once() {
        let class = hero_class();
        let source: PartyCatalog =
            scenario_yaml::from_str(include_str!(scenario_file!("data/party.yaml"))).unwrap();
        let mut member = RuntimeMember::try_from_catalog(
            &source.party[0],
            &test_class_of(&source.party[0]),
            &progression(100, 1_000_000),
        )
        .unwrap();

        let result = member.apply_experience_progression(816, &class, &progression(100, 1_000_000));

        assert_eq!(member.level(), 4);
        assert_eq!(
            result
                .level_ups
                .iter()
                .map(|growth| (growth.old_level, growth.new_level))
                .collect::<Vec<_>>(),
            [(1, 2), (2, 3), (3, 4)]
        );
        assert_eq!(member.experience_next(), 1_275);
    }

    #[test]
    fn constructor_rejects_inconsistent_catalog_pools_and_progression() {
        let cases: [InvalidCatalogCase; 5] = [
            (
                |data| data.level = 0,
                RuntimeMemberError::LevelOutsideBalance {
                    member_id: "ember".to_owned(),
                    level: 0,
                    level_cap: 10,
                },
            ),
            (
                |data| data.exp = 101,
                RuntimeMemberError::ExperienceAboveBalance {
                    member_id: "ember".to_owned(),
                    experience: 101,
                    experience_cap: 100,
                },
            ),
            (
                |data| data.hp_max = 0,
                RuntimeMemberError::ZeroMaxHealth {
                    member_id: "ember".to_owned(),
                },
            ),
            (
                |data| data.hp = data.hp_max + 1,
                RuntimeMemberError::HealthAboveMaximum {
                    member_id: "ember".to_owned(),
                    health: 23,
                    max_health: 22,
                },
            ),
            (
                |data| data.mp = data.mp_max + 1,
                RuntimeMemberError::ManaAboveMaximum {
                    member_id: "ember".to_owned(),
                    mana: 13,
                    max_mana: 12,
                },
            ),
        ];

        for (mutate, expected) in cases {
            let mut member = catalog().party.remove(0);
            with_data(&mut member, mutate);
            assert_eq!(
                RuntimeMember::try_from_catalog(
                    &member,
                    &test_class_of(&member),
                    &progression(10, 100)
                ),
                Err(expected)
            );
        }

        let mut above_level_cap = catalog().party.remove(0);
        with_data(&mut above_level_cap, |data| data.level = 11);
        assert!(matches!(
            RuntimeMember::try_from_catalog(
                &above_level_cap,
                &test_class_of(&above_level_cap),
                &progression(10, 100)
            ),
            Err(RuntimeMemberError::LevelOutsideBalance { level: 11, .. })
        ));
    }

    #[test]
    fn health_and_mana_mutations_clamp_and_plain_healing_does_not_revive() {
        let source = catalog().party.remove(0);
        let mut runtime = RuntimeMember::try_from_catalog(
            &source,
            &test_class_of(&source),
            &progression(100, 1_000_000),
        )
        .expect("valid invented member should construct runtime state");

        assert_eq!(runtime.apply_damage(7), 7);
        assert_eq!(runtime.health(), 15);
        assert_eq!(runtime.restore_health(u32::MAX), 7);
        assert_eq!(runtime.health(), 22);
        assert_eq!(runtime.apply_damage(u32::MAX), 22);
        assert!(runtime.is_knocked_out());
        assert_eq!(runtime.restore_health(10), 0);
        assert_eq!(runtime.health(), 0);

        assert_eq!(runtime.spend_mana(5), 5);
        assert_eq!(runtime.mana(), 7);
        assert_eq!(runtime.restore_mana(u32::MAX), 5);
        assert_eq!(runtime.mana(), 12);
        assert_eq!(runtime.spend_mana(u32::MAX), 12);
        assert_eq!(runtime.spend_mana(1), 0);
    }

    #[test]
    fn experience_accumulates_to_balance_cap_but_not_at_level_cap() {
        let mut source = catalog().party.remove(0);
        with_data(&mut source, |data| data.exp = 90);
        let balance = progression(10, 100);
        let mut runtime =
            RuntimeMember::try_from_catalog(&source, &test_class_of(&source), &balance)
                .expect("valid invented member should construct runtime state");

        assert_eq!(runtime.add_experience(7, &balance), 7);
        assert_eq!(runtime.add_experience(u32::MAX, &balance), 3);
        assert_eq!(runtime.experience(), 100);
        assert_eq!(runtime.add_experience(1, &balance), 0);

        let mut capped_source = catalog().party.remove(0);
        with_data(&mut capped_source, |data| data.level = 10);
        let mut capped = RuntimeMember::try_from_catalog(
            &capped_source,
            &test_class_of(&capped_source),
            &balance,
        )
        .expect("member at level cap is valid");
        assert_eq!(capped.add_experience(50, &balance), 0);
        assert_eq!(capped.experience(), 0);
    }

    #[test]
    fn equipment_mutation_uses_options_and_rejects_empty_item_ids() {
        let source = catalog().party.remove(1);
        let mut runtime = RuntimeMember::try_from_catalog(
            &source,
            &test_class_of(&source),
            &progression(100, 1_000_000),
        )
        .expect("valid invented recruit should construct runtime state");

        assert!(!runtime.is_protagonist());
        assert_eq!(runtime.class_id(), "mystic");
        assert_eq!(runtime.equipment().get(EquipmentSlot::Shield), None);
        assert_eq!(
            runtime.equip(EquipmentSlot::Shield, "willow_buckler"),
            Ok(None)
        );
        assert_eq!(
            runtime.equipment().get(EquipmentSlot::Shield),
            Some("willow_buckler")
        );
        assert_eq!(
            runtime.equip(EquipmentSlot::Shield, "silver_buckler"),
            Ok(Some("willow_buckler".to_owned()))
        );
        assert_eq!(
            runtime.unequip(EquipmentSlot::Shield),
            Some("silver_buckler".to_owned())
        );
        assert_eq!(runtime.equipment().get(EquipmentSlot::Shield), None);

        assert_eq!(
            runtime.equip(EquipmentSlot::Shield, ""),
            Err(EquipmentMutationError {
                slot: EquipmentSlot::Shield
            })
        );
        assert_eq!(runtime.equipment().get(EquipmentSlot::Shield), None);
    }
}
