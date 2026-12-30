//! Versioned native save envelope and validated runtime-state conversion.

use std::{collections::BTreeMap, error::Error, fmt};

use serde::{Deserialize, Serialize};

use crate::{
    battle_tactics::BattleTactics,
    game_state::{GameState, GameStateParts},
    gameplay_rng::GameplayRng,
    playtime::Playtime,
    runtime_flags::RuntimeFlags,
    runtime_map::{RuntimeMapId, RuntimeMapState},
    runtime_member::{EquipmentSlot, RuntimeMember, RuntimeMemberParts},
    runtime_opened_boxes::{OpenedBoxKey, RuntimeOpenedBoxes},
    runtime_party::RuntimeParty,
    runtime_repository::{RuntimeRepository, RuntimeRepositoryItemParts},
    scenario_balance::{BalanceData, ProgressionBalance},
    scenario_class::ClassDefinition,
    scenario_item::ItemStatus,
    scenario_party::{PartyCatalog, PartyRow},
    scenario_spatial::{CardinalDirection, Position},
};

pub(crate) const NATIVE_SAVE_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct NativeSaveEnvelope {
    pub format_version: u32,
    pub scenario_id: String,
    pub scenario_version: String,
    pub saved_at_unix_seconds: u64,
    pub metadata: SaveMetadata,
    pub payload: SavePayload,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_provenance: Option<ImportProvenance>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct SaveMetadata {
    pub protagonist_name: String,
    pub protagonist_level: u32,
    pub location: String,
    pub playtime_seconds: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ImportProvenance {
    pub source_kind: String,
    pub adapter_commit: String,
    pub source_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_timestamp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_location: Option<String>,
    pub checksum_verified: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavePayload {
    pub flags: Vec<String>,
    pub party: Vec<SaveMember>,
    pub repository: SaveRepository,
    pub map: SaveMap,
    pub opened_boxes: Vec<SaveOpenedBox>,
    pub controlled_member_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protagonist_sprite_variant: Option<String>,
    pub rng_state: u64,
    pub playtime_seconds: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct SaveMember {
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
    pub stats: SaveStats,
    pub row: PartyRow,
    /// Absent in saves written before battle tactics existed; those members load as manual.
    /// Left out while still the default so all-manual saves keep their earlier shape.
    #[serde(default, skip_serializing_if = "is_default_tactics")]
    pub tactics: BattleTactics,
    pub equipment: SaveEquipment,
    pub status_effects: Vec<ItemStatus>,
    /// Battle casts per class ability id, which decide ability ranks. Absent in saves written
    /// before ranks existed (every ability loads at rank I) and left out while empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ability_uses: BTreeMap<String, u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub favorites: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct SaveStats {
    pub strength: u32,
    pub dexterity: u32,
    pub constitution: u32,
    pub intelligence: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct SaveEquipment {
    pub weapon: Option<String>,
    pub shield: Option<String>,
    pub helmet: Option<String>,
    pub body: Option<String>,
    pub accessory: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct SaveRepository {
    pub gp: u32,
    pub items: Vec<SaveRepositoryItem>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct SaveRepositoryItem {
    pub id: String,
    pub quantity: u32,
    pub tags: Vec<String>,
    pub locked: bool,
    pub is_loot: bool,
    pub loot_batch: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct SaveMap {
    pub current: String,
    pub position: Position,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_bridge: bool,
    pub facing: CardinalDirection,
    pub visited: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct SaveOpenedBox {
    pub map_id: String,
    pub box_id: String,
}

impl NativeSaveEnvelope {
    pub(crate) fn from_game_state(
        game: &GameState,
        scenario_id: impl Into<String>,
        scenario_version: impl Into<String>,
        saved_at_unix_seconds: u64,
        location: impl Into<String>,
    ) -> Result<Self, NativeSaveError> {
        let protagonist = game
            .party()
            .protagonist()
            .ok_or_else(|| NativeSaveError::InvalidState("party has no protagonist".to_owned()))?;
        let playtime_seconds = game.playtime().to_seconds();
        Ok(Self {
            format_version: NATIVE_SAVE_FORMAT_VERSION,
            scenario_id: scenario_id.into(),
            scenario_version: scenario_version.into(),
            saved_at_unix_seconds,
            metadata: SaveMetadata {
                protagonist_name: protagonist.name().to_owned(),
                protagonist_level: protagonist.level(),
                location: location.into(),
                playtime_seconds,
            },
            payload: SavePayload::from_game_state(game)?,
            import_provenance: None,
        })
    }

    pub(crate) fn encode(&self) -> Result<Vec<u8>, NativeSaveError> {
        serde_yaml_ng::to_string(self)
            .map(String::into_bytes)
            .map_err(|error| NativeSaveError::Encode(error.to_string()))
    }

    pub(crate) fn decode(
        bytes: &[u8],
        expected_scenario_id: &str,
        expected_scenario_version: &str,
        balance: &BalanceData,
    ) -> Result<(Self, GameState), NativeSaveError> {
        let document = std::str::from_utf8(bytes)
            .map_err(|error| NativeSaveError::Decode(format!("save is not UTF-8: {error}")))?;
        #[derive(Deserialize)]
        struct VersionProbe {
            format_version: Option<u32>,
        }
        let probe: VersionProbe = serde_yaml_ng::from_str(document)
            .map_err(|error| NativeSaveError::Decode(error.to_string()))?;
        if probe.format_version != Some(NATIVE_SAVE_FORMAT_VERSION) {
            return Err(NativeSaveError::UnsupportedVersion(probe.format_version));
        }
        let deserializer = serde_yaml_ng::Deserializer::from_str(document);
        let mut envelope: Self = serde_path_to_error::deserialize(deserializer)
            .map_err(|error| NativeSaveError::Decode(error.to_string()))?;
        if envelope.scenario_id != expected_scenario_id
            || envelope.scenario_version != expected_scenario_version
        {
            return Err(NativeSaveError::ScenarioMismatch {
                found_id: envelope.scenario_id,
                found_version: envelope.scenario_version,
                expected_id: expected_scenario_id.to_owned(),
                expected_version: expected_scenario_version.to_owned(),
            });
        }
        if envelope.scenario_id == "my_rpg_story" {
            envelope.migrate_legacy_harborgate_map_ids();
            envelope.migrate_legacy_gendered_item_ids();
            envelope.restore_missing_recruit_flags();
        }
        let game = envelope.payload.clone().into_game_state(balance)?;
        envelope.validate_metadata(&game)?;
        Ok((envelope, game))
    }

    fn validate_metadata(&self, game: &GameState) -> Result<(), NativeSaveError> {
        let protagonist = game
            .party()
            .protagonist()
            .expect("state boundary validated");
        if self.metadata.protagonist_name != protagonist.name()
            || self.metadata.protagonist_level != protagonist.level()
            || self.metadata.playtime_seconds != game.playtime().to_seconds()
        {
            return Err(NativeSaveError::InvalidState(
                "slot metadata does not match its payload".to_owned(),
            ));
        }
        if self.metadata.location.is_empty() {
            return Err(NativeSaveError::InvalidState(
                "slot location metadata must not be empty".to_owned(),
            ));
        }
        Ok(())
    }

    fn migrate_legacy_harborgate_map_ids(&mut self) {
        self.payload.map.current = migrate_legacy_harborgate_map_id(&self.payload.map.current);
        self.payload.map.visited = self
            .payload
            .map
            .visited
            .drain(..)
            .map(|id| migrate_legacy_harborgate_map_id(&id))
            .collect();
        for opened_box in &mut self.payload.opened_boxes {
            opened_box.map_id = migrate_legacy_harborgate_map_id(&opened_box.map_id);
        }
        self.metadata.location = migrate_legacy_harborgate_map_id(&self.metadata.location);
    }

    /// A recruit in the roster without its joined flag (found in a real save with Jep) loses
    /// the flag's gates: Jep's enemy-map dots and his vault NPC's removal. The roster is the truth.
    fn restore_missing_recruit_flags(&mut self) {
        for (member_id, flag) in RECRUIT_JOINED_FLAGS {
            let recruited = self
                .payload
                .party
                .iter()
                .any(|member| member.id == member_id);
            if recruited && !self.payload.flags.iter().any(|saved| saved == flag) {
                self.payload.flags.push(flag.to_owned());
                self.payload.flags.sort();
            }
        }
    }

    /// Gendered body armor gained `_f`/`_m` ids. A worn piece follows its wearer; a carried one
    /// becomes the variant the shops and drops hand out. Forge levels and cracks carry over.
    fn migrate_legacy_gendered_item_ids(&mut self) {
        for member in &mut self.payload.party {
            let female = matches!(member.id.as_str(), "elise" | "reiya");
            for slot in [
                &mut member.equipment.weapon,
                &mut member.equipment.shield,
                &mut member.equipment.helmet,
                &mut member.equipment.body,
                &mut member.equipment.accessory,
            ]
            .into_iter()
            .flatten()
            {
                *slot = migrate_legacy_gendered_item_id(slot, female);
            }
        }
        let mut merged: Vec<SaveRepositoryItem> =
            Vec::with_capacity(self.payload.repository.items.len());
        for mut item in self.payload.repository.items.drain(..) {
            item.id = migrate_legacy_gendered_item_id(&item.id, false);
            match merged.iter_mut().find(|kept| kept.id == item.id) {
                Some(kept) => kept.quantity = kept.quantity.saturating_add(item.quantity),
                None => merged.push(item),
            }
        }
        self.payload.repository.items = merged;
    }
}

/// Load-time migration for a changed level curve (the 2026-12 stretch roughly halved
/// `exp_base`). A member whose stored EXP reaches a higher level on its class's current curve is
/// rebuilt from its authored start with class growth up to that level, keeping EXP and its
/// HP/MP fraction. It runs after [`NativeSaveEnvelope::decode`] because it needs the party
/// catalog and class definitions, which the decoder does not receive.
///
/// Play never leaves a member below its EXP level, so this is idempotent: a migrated save, or
/// any save written by the current build, loads unchanged. `format_version` stays 1 because no
/// field changes shape. Members without a catalog entry or class are left as saved. Returns the
/// number of members rebuilt.
pub(crate) fn migrate_levels_to_current_curve<'a>(
    game: &mut GameState,
    party: &PartyCatalog,
    class_of: impl Fn(&str) -> Option<&'a ClassDefinition>,
    progression: &ProgressionBalance,
) -> Result<usize, NativeSaveError> {
    let mut migrated = 0;
    for member in game.party_mut().members_mut() {
        let Some(catalog) = party
            .party
            .iter()
            .find(|catalog| catalog.data().id == member.id())
        else {
            continue;
        };
        let Some(class) = class_of(member.class_id()) else {
            continue;
        };
        if member
            .migrate_to_experience_level(catalog, class, progression)
            .map_err(invalid)?
        {
            migrated += 1;
        }
    }
    Ok(migrated)
}

/// Rusted Kingdoms recruits and the flag their join dialogue sets (`party.yaml` `joined_flag`).
const RECRUIT_JOINED_FLAGS: [(&str, &str); 4] = [
    ("elise", "npc_elise_joined"),
    ("reiya", "npc_reiya_joined"),
    ("jep", "npc_jep_joined"),
    ("kael", "npc_kael_joined"),
];

pub(crate) fn migrate_legacy_gendered_item_id(id: &str, female: bool) -> String {
    let parsed = crate::forge::parse_id(id);
    let base = parsed.as_ref().map_or(id, |parsed| parsed.base);
    let renamed = match (base, female) {
        ("chainmail", false) => "chainmail_full_sleeve_m",
        ("chainmail", true) => "chainmail_f",
        ("studded_leather", false) => "studded_leather_jerkin_m",
        ("studded_leather", true) => "studded_leather_f",
        ("ghostweave_tunic", false) => "ghostweave_battle_tunic_m",
        ("ghostweave_tunic", true) => "ghostweave_tunic_f",
        ("wardens_mail", false) => "wardens_mail_hauberk_m",
        ("wardens_mail", true) => "wardens_mail_f",
        ("ember_scale_vest", false) => "ember_scale_hauberk_m",
        ("ember_scale_vest", true) => "ember_scale_vest_f",
        ("rimeguard_coat", false) => "rimeguard_coat_m",
        ("rimeguard_coat", true) => "rimeguard_coat_f",
        ("galeweave_robe", false) => "galeweave_battle_coat_m",
        ("galeweave_robe", true) => "galeweave_robe_f",
        ("astral_robe", _) => "astral_robe_f",
        ("hiiroikane_mail", _) => "hiiroikane_mail_f",
        ("leather_vest", _) => "leather_vest_f",
        ("quilted_dress", _) => "quilted_dress_f",
        ("scale_hauberk", _) => "scale_hauberk_f",
        ("shadowweave_vest", _) => "shadowweave_vest_f",
        ("vestments_of_light", _) => "vestments_of_light_f",
        ("adamantite_mail", _) => "adamantite_mail_m",
        ("brigandine", _) => "brigandine_m",
        ("cutpurse_jerkin", _) => "cutpurse_jerkin_m",
        ("duskrunner_coat", _) => "duskrunner_coat_m",
        ("gravewalk_brigandine", _) => "gravewalk_brigandine_m",
        ("hollowstep_harness", _) => "hollowstep_harness_m",
        ("padded_jerkin", _) => "padded_jerkin_m",
        ("sanctum_habit", _) => "sanctum_habit_m",
        _ => return id.to_owned(),
    };
    match parsed {
        Some(parsed) => crate::forge::variant_id(renamed, parsed.level, parsed.cracked),
        None => renamed.to_owned(),
    }
}

pub(crate) fn migrate_legacy_harborgate_map_id(id: &str) -> String {
    match id {
        "port_town_harborgate" => "town_03_harborgate".to_owned(),
        "port_town_harborgate_harbormaster" => "town_03_harborgate_harbormaster".to_owned(),
        "port_town_harborgate_inn" => "town_03_harborgate_inn".to_owned(),
        "port_town_harborgate_quarantine" => "town_03_harborgate_quarantine".to_owned(),
        "port_town_harborgate_shop" => "town_03_harborgate_shop".to_owned(),
        _ => id.to_owned(),
    }
}

impl SavePayload {
    pub(crate) fn from_game_state(game: &GameState) -> Result<Self, NativeSaveError> {
        let current = game
            .map()
            .current()
            .ok_or_else(|| NativeSaveError::InvalidState("map has no current id".to_owned()))?;
        Ok(Self {
            flags: game.flags().iter().map(str::to_owned).collect(),
            party: game.party().members().map(SaveMember::from).collect(),
            repository: SaveRepository {
                gp: game.repository().gp(),
                items: game
                    .repository()
                    .item_counts()
                    .map(|(id, quantity)| SaveRepositoryItem {
                        id: id.to_owned(),
                        quantity,
                        tags: game.repository().item_tags(id).map(str::to_owned).collect(),
                        locked: game.repository().is_locked(id),
                        is_loot: game.repository().is_loot(id),
                        loot_batch: game.repository().item_loot_batch(id).unwrap_or(0),
                    })
                    .collect(),
            },
            map: SaveMap {
                current: current.as_str().to_owned(),
                position: game.map().position(),
                on_bridge: game.map().on_bridge(),
                facing: game.map().facing(),
                visited: game
                    .map()
                    .visited()
                    .map(|id| id.as_str().to_owned())
                    .collect(),
            },
            opened_boxes: game
                .opened_boxes()
                .iter()
                .map(|key| SaveOpenedBox {
                    map_id: key.map_id().as_str().to_owned(),
                    box_id: key.box_id().to_owned(),
                })
                .collect(),
            controlled_member_id: game.controlled_member_id().to_owned(),
            protagonist_sprite_variant: game.protagonist_sprite_variant().map(str::to_owned),
            rng_state: game.rng().state(),
            playtime_seconds: game.playtime().to_seconds(),
        })
    }

    pub(crate) fn into_game_state(
        self,
        balance: &BalanceData,
    ) -> Result<GameState, NativeSaveError> {
        let mut flags = std::collections::BTreeSet::new();
        for flag in self.flags {
            if flag.is_empty() {
                return Err(NativeSaveError::InvalidState(
                    "flag id must not be empty".to_owned(),
                ));
            }
            if !flags.insert(flag.clone()) {
                return Err(NativeSaveError::InvalidState(format!(
                    "flag `{flag}` appears more than once"
                )));
            }
        }
        let party = RuntimeParty::try_from_members(
            self.party
                .into_iter()
                .map(|member| {
                    RuntimeMember::try_from_saved(member.into_parts(), &balance.progression)
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(invalid)?,
        )
        .map_err(invalid)?;
        let repository = RuntimeRepository::try_from_saved(
            &balance.economy,
            self.repository.gp,
            self.repository
                .items
                .into_iter()
                .map(SaveRepositoryItem::into_parts),
        )
        .map_err(invalid)?;
        let current = RuntimeMapId::try_new(self.map.current).map_err(invalid)?;
        let visited = self
            .map
            .visited
            .into_iter()
            .map(RuntimeMapId::try_new)
            .collect::<Result<Vec<_>, _>>()
            .map_err(invalid)?;
        let mut map =
            RuntimeMapState::try_from_saved(current, self.map.position, self.map.facing, visited)
                .map_err(invalid)?;
        map.set_walk_position(self.map.position, self.map.on_bridge);
        let mut opened_boxes = RuntimeOpenedBoxes::default();
        for saved in self.opened_boxes {
            let key = OpenedBoxKey::try_new(
                RuntimeMapId::try_new(saved.map_id).map_err(invalid)?,
                saved.box_id,
            )
            .map_err(invalid)?;
            if !opened_boxes.record(key) {
                return Err(NativeSaveError::InvalidState(
                    "opened item-box identity appears more than once".to_owned(),
                ));
            }
        }
        let mut game = GameState::try_from_parts(GameStateParts {
            flags: RuntimeFlags::from_bootstrap(flags),
            party,
            repository,
            map,
            opened_boxes,
            controlled_member_id: self.controlled_member_id,
            rng: GameplayRng::from_state(self.rng_state),
            playtime: Playtime::from_seconds(self.playtime_seconds),
        })
        .map_err(invalid)?;
        game.set_protagonist_sprite_variant(self.protagonist_sprite_variant)
            .map_err(invalid)?;
        Ok(game)
    }
}

fn is_default_tactics(tactics: &BattleTactics) -> bool {
    *tactics == BattleTactics::default()
}

impl From<&RuntimeMember> for SaveMember {
    fn from(member: &RuntimeMember) -> Self {
        Self {
            id: member.id().to_owned(),
            name: member.name().to_owned(),
            protagonist: member.is_protagonist(),
            class_id: member.class_id().to_owned(),
            level: member.level(),
            experience: member.experience(),
            experience_next: member.experience_next(),
            health: member.health(),
            max_health: member.max_health(),
            mana: member.mana(),
            max_mana: member.max_mana(),
            stats: SaveStats {
                strength: member.stats().strength(),
                dexterity: member.stats().dexterity(),
                constitution: member.stats().constitution(),
                intelligence: member.stats().intelligence(),
            },
            row: member.row(),
            tactics: member.tactics(),
            equipment: SaveEquipment {
                weapon: member
                    .equipment()
                    .get(EquipmentSlot::Weapon)
                    .map(str::to_owned),
                shield: member
                    .equipment()
                    .get(EquipmentSlot::Shield)
                    .map(str::to_owned),
                helmet: member
                    .equipment()
                    .get(EquipmentSlot::Helmet)
                    .map(str::to_owned),
                body: member
                    .equipment()
                    .get(EquipmentSlot::Body)
                    .map(str::to_owned),
                accessory: member
                    .equipment()
                    .get(EquipmentSlot::Accessory)
                    .map(str::to_owned),
            },
            status_effects: member.status_effects().collect(),
            favorites: member.favorites.clone(),
            ability_uses: member.ability_uses().clone(),
        }
    }
}

impl SaveMember {
    fn into_parts(self) -> RuntimeMemberParts {
        RuntimeMemberParts {
            id: self.id,
            name: self.name,
            protagonist: self.protagonist,
            class_id: self.class_id,
            level: self.level,
            experience: self.experience,
            experience_next: self.experience_next,
            health: self.health,
            max_health: self.max_health,
            mana: self.mana,
            max_mana: self.max_mana,
            stats: [
                self.stats.strength,
                self.stats.dexterity,
                self.stats.constitution,
                self.stats.intelligence,
            ],
            row: self.row,
            tactics: self.tactics,
            equipment: [
                self.equipment.weapon,
                self.equipment.shield,
                self.equipment.helmet,
                self.equipment.body,
                self.equipment.accessory,
            ],
            status_effects: self.status_effects,
            favorites: self.favorites,
            ability_uses: self.ability_uses,
        }
    }
}

impl SaveRepositoryItem {
    fn into_parts(self) -> RuntimeRepositoryItemParts {
        RuntimeRepositoryItemParts {
            id: self.id,
            quantity: self.quantity,
            tags: self.tags,
            locked: self.locked,
            is_loot: self.is_loot,
            loot_batch: self.loot_batch,
        }
    }
}

fn invalid(error: impl fmt::Display) -> NativeSaveError {
    NativeSaveError::InvalidState(error.to_string())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum NativeSaveError {
    Encode(String),
    Decode(String),
    UnsupportedVersion(Option<u32>),
    ScenarioMismatch {
        found_id: String,
        found_version: String,
        expected_id: String,
        expected_version: String,
    },
    InvalidState(String),
}

impl fmt::Display for NativeSaveError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Encode(reason) => write!(formatter, "could not encode native save: {reason}"),
            Self::Decode(reason) => write!(formatter, "could not decode native save: {reason}"),
            Self::UnsupportedVersion(Some(version)) => write!(
                formatter,
                "native save format version {version} is unsupported; migration is required"
            ),
            Self::UnsupportedVersion(None) => formatter.write_str(
                "unversioned save is unsupported; use the explicit Python save converter",
            ),
            Self::ScenarioMismatch {
                found_id,
                found_version,
                expected_id,
                expected_version,
            } => write!(
                formatter,
                "save targets scenario {found_id} {found_version}, but this game provides {expected_id} {expected_version}"
            ),
            Self::InvalidState(reason) => {
                write!(formatter, "native save state is invalid: {reason}")
            }
        }
    }
}

impl Error for NativeSaveError {}

#[cfg(test)]
pub(crate) mod tests {
    use crate::runtime_member::test_class;
    use std::time::Duration;

    use super::*;
    use crate::{
        new_game::{NewGameScenario, build_new_game_state},
        runtime_opened_boxes::OpenedBoxKey,
        scenario_manifest::Manifest,
        scenario_party::PartyCatalog,
        scenario_quest::{QuestDefinition, QuestKind},
        scenario_yaml,
    };

    pub(crate) fn fixture_balance() -> BalanceData {
        scenario_yaml::from_str(include_str!(scenario_file!("data/balance.yaml"))).unwrap()
    }

    pub(crate) fn fixture_game() -> GameState {
        let mut manifest: Manifest =
            scenario_yaml::from_str(include_str!(scenario_file!("manifest.yaml"))).unwrap();
        // The golden save visited Ardel before the opening moved indoors; keep its visited list.
        manifest.start.map = "town_01_ardel".to_owned();
        let party: PartyCatalog =
            scenario_yaml::from_str(include_str!(scenario_file!("data/party.yaml"))).unwrap();
        let balance = fixture_balance();
        let mut game = build_new_game_state(
            NewGameScenario {
                manifest: &manifest,
                party: &party,
                balance: &balance,
                protagonist_class: &test_class(&manifest.protagonist.class),
            },
            Duration::ZERO,
        )
        .unwrap();
        game.party_mut().rename_protagonist("Golden Aric").unwrap();
        game.party_mut()
            .member_mut("aric")
            .unwrap()
            .add_status(ItemStatus::Poison);
        game.flags_mut().set("golden_quest_complete");
        let _ = game.repository_mut().add_gp(345).unwrap();
        let batch = game.repository_mut().start_loot_batch();
        let _ = game
            .repository_mut()
            .add_item_in_batch("potion", 3, batch)
            .unwrap();
        game.repository_mut().set_locked("potion", true);
        game.repository_mut().set_hidden("potion", true);
        game.map_mut().move_to(
            RuntimeMapId::try_new("zone_01_starting_forest").unwrap(),
            Position::new(29, 1),
            CardinalDirection::Up,
        );
        game.opened_boxes_mut().record(
            OpenedBoxKey::try_new(RuntimeMapId::try_new("town_01_ardel").unwrap(), "box_01")
                .unwrap(),
        );
        let _ = game.rng_mut().next_u64();
        *game.playtime_mut() = Playtime::from_seconds(3_661);
        game
    }

    pub(crate) fn fixture_envelope() -> NativeSaveEnvelope {
        NativeSaveEnvelope::from_game_state(
            &fixture_game(),
            "my_rpg_story",
            "1.0.0",
            1_700_000_000,
            "Starting Forest",
        )
        .unwrap()
    }

    #[test]
    fn bridge_save_round_trip_preserves_the_surface_and_old_saves_default_to_floor() {
        let mut envelope = fixture_envelope();
        let old_save = envelope.encode().unwrap();
        assert!(
            !std::str::from_utf8(&old_save)
                .unwrap()
                .contains("on_bridge")
        );
        let (_, floor) =
            NativeSaveEnvelope::decode(&old_save, "my_rpg_story", "1.0.0", &fixture_balance())
                .unwrap();

        envelope.payload.map.on_bridge = true;
        let save = envelope.encode().unwrap();
        let (_, deck) =
            NativeSaveEnvelope::decode(&save, "my_rpg_story", "1.0.0", &fixture_balance()).unwrap();

        assert_eq!(floor.map().position(), deck.map().position());
        assert!(!floor.map().on_bridge());
        assert!(deck.map().on_bridge());
    }

    #[test]
    fn complete_persisted_state_round_trips_and_session_visibility_resets() {
        let envelope = fixture_envelope();
        let encoded = envelope.encode().unwrap();
        let (decoded, restored) =
            NativeSaveEnvelope::decode(&encoded, "my_rpg_story", "1.0.0", &fixture_balance())
                .unwrap();
        assert_eq!(decoded, envelope);
        assert_eq!(
            SavePayload::from_game_state(&restored).unwrap(),
            envelope.payload
        );
        let quest = QuestDefinition {
            id: "golden_quest".to_owned(),
            name: "Golden Quest".to_owned(),
            kind: QuestKind::Sub,
            location: "Ardel".to_owned(),
            description: "Save round trip".to_owned(),
            started_flag: "story_quest_started".to_owned(),
            completed_flag: "golden_quest_complete".to_owned(),
        };
        assert_eq!(
            restored.quest_status(&quest),
            crate::runtime_quest::QuestStatus::Completed
        );
        assert_eq!(restored.rng().state(), envelope.payload.rng_state);
        assert_eq!(restored.playtime().to_seconds(), 3_661);
        assert!(restored.repository().is_locked("potion"));
        assert!(!restored.repository().is_hidden("potion"));
        assert_eq!(restored.repository().item_loot_batch("potion"), Some(1));
        assert!(
            restored
                .opened_boxes()
                .iter()
                .any(|key| key.box_id() == "box_01")
        );
    }

    #[test]
    fn battle_tactics_survive_a_save_and_load() {
        let tactics = BattleTactics {
            auto: true,
            command: crate::battle_tactics::AutoCommand::Spell,
        };
        let mut game = fixture_game();
        game.party_mut()
            .member_mut("aric")
            .unwrap()
            .set_tactics(tactics);

        let encoded = NativeSaveEnvelope::from_game_state(
            &game,
            "my_rpg_story",
            "1.0.0",
            1_700_000_000,
            "Starting Forest",
        )
        .unwrap()
        .encode()
        .unwrap();
        let (_, restored) =
            NativeSaveEnvelope::decode(&encoded, "my_rpg_story", "1.0.0", &fixture_balance())
                .unwrap();

        assert_eq!(restored.party().member("aric").unwrap().tactics(), tactics);
    }

    #[test]
    fn ability_uses_round_trip_and_older_saves_load_at_rank_one() {
        let game = fixture_game();
        let plain = NativeSaveEnvelope::from_game_state(
            &game,
            "my_rpg_story",
            "1.0.0",
            1_700_000_000,
            "Starting Forest",
        )
        .unwrap()
        .encode()
        .unwrap();
        assert!(
            !String::from_utf8_lossy(&plain).contains("ability_uses"),
            "a member with no casts keeps the earlier save shape"
        );

        let mut game = fixture_game();
        let aric = game.party_mut().member_mut("aric").unwrap();
        aric.favorites.push("power_strike".into());
        aric.add_ability_uses("power_strike", 24);
        aric.add_ability_uses("power_strike", 1);
        let encoded = NativeSaveEnvelope::from_game_state(
            &game,
            "my_rpg_story",
            "1.0.0",
            1_700_000_000,
            "Starting Forest",
        )
        .unwrap()
        .encode()
        .unwrap();
        assert!(
            String::from_utf8_lossy(&encoded).contains("ability_uses:\n      power_strike: 25")
        );
        let (_, restored) =
            NativeSaveEnvelope::decode(&encoded, "my_rpg_story", "1.0.0", &fixture_balance())
                .unwrap();
        let aric = restored.party().member("aric").unwrap();
        assert_eq!(aric.ability_use_count("power_strike"), 25);
        assert_eq!(aric.favorites, ["power_strike"]);
        assert_eq!(aric.ability_use_count("fire_bolt"), 0);

        // The level-curve migration rebuilds stats but keeps the casts.
        let old = String::from_utf8(encoded).unwrap().replacen(
            "    level: 1\n    experience: 0\n",
            "    level: 1\n    experience: 2500\n",
            1,
        );
        let (game, migrated) = load_and_migrate(old.as_bytes());
        assert_eq!(migrated, 1);
        let aric = game.party().member("aric").unwrap();
        assert!(aric.level() > 1);
        assert_eq!(aric.ability_use_count("power_strike"), 25);
    }

    #[test]
    fn sprite_variants_round_trip_while_older_saves_keep_the_default() {
        let mut game = fixture_game();
        for choice in [None, Some("classic"), Some("traveler")] {
            game.set_protagonist_sprite_variant(choice.map(str::to_owned))
                .unwrap();
            let encoded = NativeSaveEnvelope::from_game_state(
                &game,
                "my_rpg_story",
                "1.0.0",
                1_700_000_000,
                "Starting Forest",
            )
            .unwrap()
            .encode()
            .unwrap();
            assert_eq!(
                String::from_utf8_lossy(&encoded).contains("protagonist_sprite_variant:"),
                choice.is_some()
            );
            let (_, restored) =
                NativeSaveEnvelope::decode(&encoded, "my_rpg_story", "1.0.0", &fixture_balance())
                    .unwrap();
            assert_eq!(restored.protagonist_sprite_variant(), choice);
            assert_eq!(
                SavePayload::from_game_state(&restored).unwrap(),
                SavePayload::from_game_state(&game).unwrap()
            );
        }
        let mut payload = SavePayload::from_game_state(&game).unwrap();
        payload.protagonist_sprite_variant = Some("../../outside".to_owned());
        assert!(payload.into_game_state(&fixture_balance()).is_err());
    }

    #[test]
    fn a_member_moved_to_the_back_row_keeps_that_row_across_a_save_and_load() {
        let mut game = fixture_game();
        assert_eq!(game.party().row_of("aric"), Some(PartyRow::Front));
        game.party_mut().set_row("aric", PartyRow::Back).unwrap();

        let encoded = NativeSaveEnvelope::from_game_state(
            &game,
            "my_rpg_story",
            "1.0.0",
            1_700_000_000,
            "Starting Forest",
        )
        .unwrap()
        .encode()
        .unwrap();
        let (_, restored) =
            NativeSaveEnvelope::decode(&encoded, "my_rpg_story", "1.0.0", &fixture_balance())
                .unwrap();

        assert_eq!(restored.party().row_of("aric"), Some(PartyRow::Back));
    }

    #[test]
    fn legacy_gendered_item_ids_follow_the_wearer_and_keep_forge_marks() {
        let migrate = migrate_legacy_gendered_item_id;
        assert_eq!(migrate("galeweave_robe", true), "galeweave_robe_f");
        assert_eq!(migrate("galeweave_robe", false), "galeweave_battle_coat_m");
        assert_eq!(migrate("chainmail+2!", false), "chainmail_full_sleeve_m+2!");
        assert_eq!(migrate("brigandine+3", true), "brigandine_m+3");
        assert_eq!(migrate("leather_vest", false), "leather_vest_f");
        assert_eq!(
            migrate("gravewalk_brigandine", false),
            "gravewalk_brigandine_m"
        );
        assert_eq!(migrate("iron_sword+2", false), "iron_sword+2");
        assert_eq!(migrate("galeweave_robe_f", false), "galeweave_robe_f");

        let mut envelope = fixture_envelope();
        let worn = envelope.payload.party[0].id.clone();
        envelope.payload.party[0].equipment.body = Some("chainmail+1".to_owned());
        let template = envelope.payload.repository.items[0].clone();
        envelope.payload.repository.items.clear();
        for (id, quantity) in [
            ("chainmail", 1),
            ("chainmail_full_sleeve_m", 2),
            ("quilted_dress+2!", 1),
        ] {
            envelope.payload.repository.items.push(SaveRepositoryItem {
                id: id.to_owned(),
                quantity,
                ..template.clone()
            });
        }
        let (_, restored) = NativeSaveEnvelope::decode(
            &envelope.encode().unwrap(),
            "my_rpg_story",
            "1.0.0",
            &fixture_balance(),
        )
        .unwrap();
        assert_eq!(
            restored.repository().item_count("chainmail_full_sleeve_m"),
            3
        );
        assert_eq!(restored.repository().item_count("chainmail"), 0);
        assert_eq!(restored.repository().item_count("quilted_dress_f+2!"), 1);
        let member = restored.party().member(&worn).unwrap();
        let expected = if matches!(worn.as_str(), "elise" | "reiya") {
            "chainmail_f+1"
        } else {
            "chainmail_full_sleeve_m+1"
        };
        assert_eq!(
            member
                .equipment()
                .get(crate::runtime_member::EquipmentSlot::Body),
            Some(expected)
        );
    }

    #[test]
    fn forge_variant_ids_round_trip_in_the_pack_and_on_a_member() {
        let mut game = fixture_game();
        let _ = game.repository_mut().add_item("iron_sword+2!", 1).unwrap();
        let member = game.party().members().next().unwrap().id().to_owned();
        let _ = game
            .party_mut()
            .member_mut(&member)
            .unwrap()
            .equip(crate::runtime_member::EquipmentSlot::Weapon, "iron_sword+3")
            .unwrap();
        let encoded = NativeSaveEnvelope::from_game_state(
            &game,
            "my_rpg_story",
            "1.0.0",
            1_700_000_000,
            "Ruinwatch",
        )
        .unwrap()
        .encode()
        .unwrap();
        let (_, restored) =
            NativeSaveEnvelope::decode(&encoded, "my_rpg_story", "1.0.0", &fixture_balance())
                .unwrap();
        assert_eq!(restored.repository().item_count("iron_sword+2!"), 1);
        let restored_member = restored.party().members().next().unwrap();
        assert_eq!(
            restored_member
                .equipment()
                .get(crate::runtime_member::EquipmentSlot::Weapon),
            Some("iron_sword+3")
        );
    }

    #[test]
    fn ember_atlas_unlocks_crystal_claim_and_visited_destinations_need_no_save_schema_change() {
        let mut game = fixture_game();
        for flag in [
            "transport_sail_unlocked",
            "transport_fly_unlocked",
            "vault_flame_claimed",
        ] {
            game.flags_mut().set(flag);
        }
        let _ = game.repository_mut().add_item("sky_crystal", 1).unwrap();
        game.map_mut().move_to(
            RuntimeMapId::try_new("town_04_frostholm").unwrap(),
            Position::new(9, 25),
            CardinalDirection::Down,
        );
        let encoded = NativeSaveEnvelope::from_game_state(
            &game,
            "my_rpg_story",
            "1.0.0",
            1_700_000_000,
            "Frostholm",
        )
        .unwrap()
        .encode()
        .unwrap();
        let (_, restored) =
            NativeSaveEnvelope::decode(&encoded, "my_rpg_story", "1.0.0", &fixture_balance())
                .unwrap();

        for flag in [
            "transport_sail_unlocked",
            "transport_fly_unlocked",
            "vault_flame_claimed",
        ] {
            assert!(restored.flags().is_set(flag));
        }
        assert_eq!(restored.repository().item_count("sky_crystal"), 1);
        use crate::transport_domain::{TransportDomain, TravelAvailability, TravelMode};
        let transport = TransportDomain::try_from_catalog(
            scenario_yaml::from_str(include_str!(scenario_file!("data/transport.yaml"))).unwrap(),
        )
        .unwrap();
        assert_eq!(
            transport.availability(TravelMode::Fly, restored.map(), restored.flags()),
            TravelAvailability::Available
        );
        assert!(
            restored
                .map()
                .has_visited(&RuntimeMapId::try_new("zone_01_starting_forest").unwrap())
        );
        assert_eq!(
            NativeSaveEnvelope::decode(&encoded, "my_rpg_story", "1.0.0", &fixture_balance())
                .unwrap()
                .0
                .format_version,
            NATIVE_SAVE_FORMAT_VERSION
        );
    }

    #[test]
    fn rusted_kingdoms_harborgate_map_rename_migrates_existing_native_saves() {
        let mut envelope = fixture_envelope();
        envelope.metadata.location = "port_town_harborgate".to_owned();
        envelope.payload.map.current = "port_town_harborgate".to_owned();
        envelope.payload.map.visited = vec![
            "port_town_harborgate_harbormaster".to_owned(),
            "port_town_harborgate_inn".to_owned(),
            "port_town_harborgate_quarantine".to_owned(),
            "port_town_harborgate_shop".to_owned(),
        ];
        envelope.payload.opened_boxes[0].map_id = "port_town_harborgate_inn".to_owned();

        let (decoded, restored) = NativeSaveEnvelope::decode(
            &envelope.encode().unwrap(),
            "my_rpg_story",
            "1.0.0",
            &fixture_balance(),
        )
        .unwrap();

        assert_eq!(decoded.metadata.location, "town_03_harborgate");
        assert_eq!(decoded.payload.map.current, "town_03_harborgate");
        assert_eq!(
            decoded.payload.map.visited,
            [
                "town_03_harborgate_harbormaster",
                "town_03_harborgate_inn",
                "town_03_harborgate_quarantine",
                "town_03_harborgate_shop",
            ]
        );
        assert_eq!(
            restored.map().current().unwrap().as_str(),
            "town_03_harborgate"
        );
        assert_eq!(
            restored
                .opened_boxes()
                .iter()
                .next()
                .unwrap()
                .map_id()
                .as_str(),
            "town_03_harborgate_inn"
        );
    }

    #[test]
    fn a_recruit_in_the_roster_gets_its_missing_joined_flag_back_on_load() {
        let mut envelope = fixture_envelope();
        let mut jep = envelope.payload.party[0].clone();
        jep.id = "jep".to_owned();
        jep.name = "Jep".to_owned();
        jep.protagonist = false;
        envelope.payload.party.push(jep);
        envelope
            .payload
            .flags
            .retain(|flag| flag != "npc_jep_joined");

        let (decoded, restored) = NativeSaveEnvelope::decode(
            &envelope.encode().unwrap(),
            "my_rpg_story",
            "1.0.0",
            &fixture_balance(),
        )
        .unwrap();

        assert!(decoded.payload.flags.iter().any(|f| f == "npc_jep_joined"));
        assert!(restored.flags().is_set("npc_jep_joined"));
        assert!(!restored.flags().is_set("npc_kael_joined"));
    }

    #[test]
    fn harmless_unknown_fields_are_forward_tolerant() {
        let encoded = String::from_utf8(fixture_envelope().encode().unwrap()).unwrap();
        let extended = encoded
            .replacen(
                "format_version: 1\n",
                "format_version: 1\nfuture_note: harmless\n",
                1,
            )
            .replacen("  flags:\n", "  future_payload_value: 99\n  flags:\n", 1);
        NativeSaveEnvelope::decode(
            extended.as_bytes(),
            "my_rpg_story",
            "1.0.0",
            &fixture_balance(),
        )
        .unwrap();
    }

    #[test]
    fn old_unversioned_and_wrong_scenario_saves_route_without_partial_state() {
        let envelope = fixture_envelope();
        let old = String::from_utf8(envelope.encode().unwrap())
            .unwrap()
            .replacen("format_version: 1", "format_version: 0", 1);
        assert_eq!(
            NativeSaveEnvelope::decode(old.as_bytes(), "my_rpg_story", "1.0.0", &fixture_balance(),),
            Err(NativeSaveError::UnsupportedVersion(Some(0)))
        );
        let unversioned = old.replacen("format_version: 0\n", "", 1);
        assert_eq!(
            NativeSaveEnvelope::decode(
                unversioned.as_bytes(),
                "my_rpg_story",
                "1.0.0",
                &fixture_balance(),
            ),
            Err(NativeSaveError::UnsupportedVersion(None))
        );
        assert!(matches!(
            NativeSaveEnvelope::decode(
                &envelope.encode().unwrap(),
                "another_story",
                "1.0.0",
                &fixture_balance(),
            ),
            Err(NativeSaveError::ScenarioMismatch { .. })
        ));
    }

    #[test]
    fn malformed_duplicate_collections_are_rejected_instead_of_normalized() {
        let encoded = String::from_utf8(fixture_envelope().encode().unwrap()).unwrap();
        for malformed in [
            encoded.replacen(
                "  - golden_quest_complete\n",
                "  - golden_quest_complete\n  - golden_quest_complete\n",
                1,
            ),
            encoded.replacen(
                "      tags: []\n",
                "      tags:\n      - repeated\n      - repeated\n",
                1,
            ),
            encoded.replacen(
                "    status_effects:\n    - poison\n",
                "    status_effects:\n    - poison\n    - poison\n",
                1,
            ),
            encoded.replacen(
                "      tags: []\n",
                "      tags:\n      - one\n      - two\n      - three\n      - four\n      - five\n      - six\n",
                1,
            ),
        ] {
            assert!(matches!(
                NativeSaveEnvelope::decode(
                    malformed.as_bytes(),
                    "my_rpg_story",
                    "1.0.0",
                    &fixture_balance(),
                ),
                Err(NativeSaveError::InvalidState(_))
            ));
        }
    }

    /// Decodes a save, then runs the title load's level migration with the shipped catalog.
    fn load_and_migrate(bytes: &[u8]) -> (GameState, usize) {
        let party: PartyCatalog =
            scenario_yaml::from_str(include_str!(scenario_file!("data/party.yaml"))).unwrap();
        let classes = ["hero", "cleric", "sorcerer", "rogue", "warrior"].map(test_class);
        let balance = fixture_balance();
        let (_, mut game) =
            NativeSaveEnvelope::decode(bytes, "my_rpg_story", "1.0.0", &balance).unwrap();
        let migrated = migrate_levels_to_current_curve(
            &mut game,
            &party,
            |id| classes.iter().find(|class| class.class_id == id),
            &balance.progression,
        )
        .unwrap();
        (game, migrated)
    }

    #[test]
    fn a_pre_stretch_save_is_rebuilt_to_its_exp_level_once_and_keeps_its_hp_fraction() {
        // Aric as the pre-stretch curve left him: L5 on 2,500 EXP (old hero exp_base 100), with
        // the old growth (STR 38, DEX 25, CON 38, INT 10, 78 HP, 69 MP) and half his HP.
        let current = String::from_utf8(fixture_envelope().encode().unwrap()).unwrap();
        let old = current
            .replacen("  protagonist_level: 1\n", "  protagonist_level: 5\n", 1)
            .replacen(
                "    level: 1\n    experience: 0\n    experience_next: 204\n    health: 22\n    \
                 max_health: 22\n    mana: 12\n    max_mana: 12\n    stats:\n      strength: 28\n      \
                 dexterity: 17\n      constitution: 28\n      intelligence: 5\n",
                "    level: 5\n    experience: 2500\n    experience_next: 3600\n    health: 39\n    \
                 max_health: 78\n    mana: 69\n    max_mana: 69\n    stats:\n      strength: 38\n      \
                 dexterity: 25\n      constitution: 38\n      intelligence: 10\n",
                1,
            );
        assert_ne!(
            old, current,
            "the fixture member block should have been replaced"
        );

        let (game, migrated) = load_and_migrate(old.as_bytes());
        assert_eq!(migrated, 1);
        let aric = game.party().member("aric").unwrap();
        // 2,500 EXP is L7 on the new hero curve (51 * 7^2 = 2,499); the stats are the shipped
        // growth from L1 to L7 and match what a member levelled there normally would have.
        assert_eq!((aric.level(), aric.experience()), (7, 2_500));
        assert_eq!(aric.experience_next(), 51 * 64);
        let stats = aric.stats();
        assert_eq!(
            (
                stats.strength(),
                stats.dexterity(),
                stats.constitution(),
                stats.intelligence()
            ),
            (39, 25, 38, 10)
        );
        assert_eq!((aric.max_health(), aric.max_mana()), (81, 72));
        // 39 / 78 of 81 rounds to 41; full MP stays full.
        assert_eq!((aric.health(), aric.mana()), (41, 72));
        assert_eq!(aric.name(), "Golden Aric");
        assert!(aric.has_status(ItemStatus::Poison));
        let fresh = test_member_at_level("aric", 7);
        assert_eq!(aric.stats(), fresh.stats());
        assert_eq!(
            (aric.max_health(), aric.max_mana()),
            (fresh.max_health(), fresh.max_mana())
        );

        // Idempotent: a save written after the migration loads unchanged.
        let resaved = NativeSaveEnvelope::from_game_state(
            &game,
            "my_rpg_story",
            "1.0.0",
            1_700_000_000,
            "Starting Forest",
        )
        .unwrap()
        .encode()
        .unwrap();
        let (again, migrated) = load_and_migrate(&resaved);
        assert_eq!(migrated, 0);
        assert_eq!(again.party(), game.party());
    }

    #[test]
    fn a_save_from_the_current_curve_needs_no_level_migration() {
        let (game, migrated) = load_and_migrate(&fixture_envelope().encode().unwrap());
        assert_eq!(migrated, 0);
        assert_eq!(game.party(), fixture_game().party());
    }

    /// A shipped member levelled normally from its authored start.
    fn test_member_at_level(id: &str, level: u32) -> RuntimeMember {
        let party: PartyCatalog =
            scenario_yaml::from_str(include_str!(scenario_file!("data/party.yaml"))).unwrap();
        let catalog = party
            .party
            .iter()
            .find(|member| member.data().id == id)
            .unwrap();
        let class = crate::runtime_member::test_class_of(catalog);
        let progression = fixture_balance().progression;
        let mut member = RuntimeMember::try_from_catalog(catalog, &class, &progression).unwrap();
        member.rebuild_to_level(level, &class, &progression);
        member
    }

    #[test]
    fn native_schema_golden_is_stable() {
        let actual = String::from_utf8(fixture_envelope().encode().unwrap()).unwrap();
        assert_eq!(
            actual,
            include_str!("../../../tests/fixtures/native-save-v1.yaml")
        );
    }
}
