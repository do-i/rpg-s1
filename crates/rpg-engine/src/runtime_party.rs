//! Ordered runtime ownership of active party members.
//!
//! Party list order is the presentation order, and the first protagonist is returned as leader.
//! This type preserves that ordering while rejecting duplicate identities and multiple protagonists,
//! which the save compatibility contract identifies as malformed state. An empty party remains available through
//! [`Default`] for staged new-game construction; [`RuntimeParty::try_from_members`] validates a
//! complete party and therefore requires exactly one protagonist.
//!
//! Battle row remains stored only on [`RuntimeMember`]. This resource performs member lookup and
//! delegates row changes to that state rather than maintaining a parallel row collection.

use std::{error::Error, fmt};

use bevy::prelude::Resource;

use crate::{runtime_member::RuntimeMember, scenario_party::PartyRow};

/// The active party in stable insertion, authored, or save-file order.
#[derive(Clone, Debug, Default, Eq, PartialEq, Resource)]
pub struct RuntimeParty {
    members: Vec<RuntimeMember>,
}

impl RuntimeParty {
    /// The most members the game can hold at once.
    ///
    /// This is a presentation limit, not a design one: the battle UI seats exactly this many
    /// cards (`battle::ui::PARTY_SLOT_COUNT`, bound to `CombatantKey::party(0..N)`) and the field
    /// menu's status column is sized for the same count. `build_battle_entry` makes a combatant
    /// of *every* member, so an over-cap member would take turns and be targetable with no card
    /// on screen. Refusing the add is the honest failure; the two surfaces read this constant so
    /// they cannot drift from it.
    pub const MAX_MEMBERS: usize = 5;

    /// Builds a complete party, rejecting duplicate ids and invalid protagonist cardinality.
    pub fn try_from_members(
        members: impl IntoIterator<Item = RuntimeMember>,
    ) -> Result<Self, RuntimePartyError> {
        let mut party = Self::default();
        for member in members {
            party.try_add(member)?;
        }
        if party.protagonist().is_none() {
            return Err(RuntimePartyError::MissingProtagonist);
        }
        Ok(party)
    }

    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// Iterates members in stable party order without permitting callers to reorder them.
    pub fn members(&self) -> impl ExactSizeIterator<Item = &RuntimeMember> {
        self.members.iter()
    }

    pub(crate) fn members_mut(&mut self) -> impl ExactSizeIterator<Item = &mut RuntimeMember> {
        self.members.iter_mut()
    }

    pub fn contains(&self, member_id: &str) -> bool {
        self.member(member_id).is_some()
    }

    pub fn member(&self, member_id: &str) -> Option<&RuntimeMember> {
        self.members.iter().find(|member| member.id() == member_id)
    }

    pub(crate) fn member_mut(&mut self, member_id: &str) -> Option<&mut RuntimeMember> {
        self.members
            .iter_mut()
            .find(|member| member.id() == member_id)
    }

    pub fn protagonist(&self) -> Option<&RuntimeMember> {
        self.members.iter().find(|member| member.is_protagonist())
    }

    /// Renames the sole runtime protagonist without changing any catalog definition.
    pub(crate) fn rename_protagonist(
        &mut self,
        name: impl Into<String>,
    ) -> Result<(), RuntimePartyError> {
        let member = self
            .members
            .iter_mut()
            .find(|member| member.is_protagonist())
            .ok_or(RuntimePartyError::MissingProtagonist)?;
        member.rename(name);
        Ok(())
    }

    /// Adds a member at the end of the party without changing existing state on failure.
    ///
    /// Duplicate ids are rejected rather than ignored: silently treating a second member as an
    /// idempotent add would discard potentially different mutable member state.
    pub fn try_add(&mut self, member: RuntimeMember) -> Result<(), RuntimePartyError> {
        if self.contains(member.id()) {
            return Err(RuntimePartyError::DuplicateMemberId {
                member_id: member.id().to_owned(),
            });
        }

        if member.is_protagonist()
            && let Some(existing) = self.protagonist()
        {
            return Err(RuntimePartyError::MultipleProtagonists {
                existing_id: existing.id().to_owned(),
                rejected_id: member.id().to_owned(),
            });
        }

        // Checked last so an already-present member still reports the duplicate rather than the
        // capacity: re-running a recruit on a full party is a different mistake from over-filling
        // one.
        if self.members.len() >= Self::MAX_MEMBERS {
            return Err(RuntimePartyError::PartyFull {
                capacity: Self::MAX_MEMBERS,
                rejected_id: member.id().to_owned(),
            });
        }

        self.members.push(member);
        Ok(())
    }

    /// Reorders members to follow the authored roster, so every menu and battle lists them the
    /// same way however the party was recruited or saved. Ids the roster does not name keep
    /// their relative order after the authored ones.
    pub fn arrange_in_authored_order<'a>(&mut self, authored: impl IntoIterator<Item = &'a str>) {
        let authored = authored.into_iter().collect::<Vec<_>>();
        self.members.sort_by_key(|member| {
            authored
                .iter()
                .position(|id| *id == member.id())
                .unwrap_or(authored.len())
        });
    }

    /// Dismisses every companion while preserving the sole protagonist and their complete state.
    pub(crate) fn retain_protagonist(&mut self) -> usize {
        let previous_len = self.members.len();
        self.members.retain(RuntimeMember::is_protagonist);
        previous_len - self.members.len()
    }

    pub fn row_of(&self, member_id: &str) -> Option<PartyRow> {
        self.member(member_id).map(RuntimeMember::row)
    }

    /// Changes one member's row and returns its previous row.
    pub fn set_row(
        &mut self,
        member_id: &str,
        row: PartyRow,
    ) -> Result<PartyRow, RuntimePartyError> {
        let member = self
            .members
            .iter_mut()
            .find(|member| member.id() == member_id)
            .ok_or_else(|| RuntimePartyError::MemberNotFound {
                member_id: member_id.to_owned(),
            })?;
        Ok(member.set_row(row))
    }
}

/// Invalid runtime party construction or mutation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RuntimePartyError {
    DuplicateMemberId {
        member_id: String,
    },
    MissingProtagonist,
    MultipleProtagonists {
        existing_id: String,
        rejected_id: String,
    },
    MemberNotFound {
        member_id: String,
    },
    /// The party already seats [`RuntimeParty::MAX_MEMBERS`].
    PartyFull {
        capacity: usize,
        rejected_id: String,
    },
}

impl fmt::Display for RuntimePartyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateMemberId { member_id } => {
                write!(
                    formatter,
                    "party contains duplicate member id `{member_id}`"
                )
            }
            Self::MissingProtagonist => write!(formatter, "party requires one protagonist"),
            Self::MultipleProtagonists {
                existing_id,
                rejected_id,
            } => write!(
                formatter,
                "party protagonist `{existing_id}` conflicts with `{rejected_id}`"
            ),
            Self::MemberNotFound { member_id } => {
                write!(formatter, "party member `{member_id}` was not found")
            }
            Self::PartyFull {
                capacity,
                rejected_id,
            } => write!(
                formatter,
                "party is full at {capacity} members; `{rejected_id}` cannot join"
            ),
        }
    }
}

impl Error for RuntimePartyError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        runtime_member::RuntimeMember,
        scenario_balance::{PositiveInteger, ProgressionBalance},
        scenario_party::{PartyCatalog, PartyMember},
        scenario_yaml,
    };

    fn catalog() -> PartyCatalog {
        scenario_yaml::from_str(include_str!(
            "../../../tests/fixtures/party-catalog-shapes.yaml"
        ))
        .expect("invented party catalog should deserialize")
    }

    fn progression() -> ProgressionBalance {
        ProgressionBalance {
            level_cap: PositiveInteger::new(100).expect("test level cap is positive"),
            exp_cap: PositiveInteger::new(1_000_000).expect("test EXP cap is positive"),
            hp_growth_con_divisor: PositiveInteger::new(4).expect("test divisor is positive"),
            ..crate::scenario_balance::BalanceData::default().progression
        }
    }

    fn runtime(member: &PartyMember) -> RuntimeMember {
        RuntimeMember::try_from_catalog(
            member,
            &crate::runtime_member::test_class_of(member),
            &progression(),
        )
        .expect("invented member should construct runtime state")
    }

    #[test]
    fn renaming_the_runtime_protagonist_preserves_catalog_identity_and_other_state() {
        let catalog = catalog();
        let source = &catalog.party[0];
        let mut party = RuntimeParty::try_from_members([runtime(source)]).unwrap();
        let before = party.protagonist().unwrap().clone();

        party.rename_protagonist("Chosen Name").unwrap();

        let renamed = party.protagonist().unwrap();
        assert_eq!(renamed.name(), "Chosen Name");
        assert_eq!(renamed.id(), before.id());
        assert_eq!(renamed.class_id(), before.class_id());
        assert_eq!(renamed.stats(), before.stats());
        assert_eq!(renamed.equipment(), before.equipment());
        assert_eq!(source.data().name, "Ember");
    }

    fn with_id(member: &mut PartyMember, id: &str) {
        match member {
            PartyMember::Protagonist(data) | PartyMember::Recruit { member: data, .. } => {
                data.id = id.to_owned();
            }
        }
    }

    #[test]
    fn complete_construction_preserves_order_and_finds_the_protagonist() {
        let source = catalog();
        let party = RuntimeParty::try_from_members(source.party.iter().map(runtime))
            .expect("invented party should be complete");

        assert_eq!(party.len(), 2);
        assert!(!party.is_empty());
        assert_eq!(
            party.members().map(RuntimeMember::id).collect::<Vec<_>>(),
            ["ember", "mira"]
        );
        assert_eq!(party.protagonist().map(RuntimeMember::id), Some("ember"));
    }

    #[test]
    fn arranging_follows_the_authored_roster_whatever_the_join_order() {
        let source = catalog();
        let mut party = RuntimeParty::default();
        party.try_add(runtime(&source.party[1])).unwrap();
        party.try_add(runtime(&source.party[0])).unwrap();

        party
            .arrange_in_authored_order(source.party.iter().map(|member| member.data().id.as_str()));

        assert_eq!(
            party.members().map(RuntimeMember::id).collect::<Vec<_>>(),
            ["ember", "mira"]
        );
    }

    #[test]
    fn staged_add_supports_membership_and_rejects_duplicate_ids_atomically() {
        let source = catalog();
        let mut party = RuntimeParty::default();
        assert!(party.is_empty());

        party
            .try_add(runtime(&source.party[1]))
            .expect("first recruit should be accepted");
        party
            .try_add(runtime(&source.party[0]))
            .expect("first protagonist should be accepted");
        assert!(party.contains("mira"));
        assert!(party.contains("ember"));
        assert!(!party.contains("unknown"));
        assert_eq!(party.member("mira").map(RuntimeMember::name), Some("Mira"));

        let before = party.clone();
        assert_eq!(
            party.try_add(runtime(&source.party[0])),
            Err(RuntimePartyError::DuplicateMemberId {
                member_id: "ember".to_owned()
            })
        );
        assert_eq!(party, before, "a rejected duplicate changed the party");
    }

    #[test]
    fn retaining_the_protagonist_dismisses_companions_idempotently() {
        let source = catalog();
        let mut party = RuntimeParty::try_from_members(source.party.iter().map(runtime)).unwrap();

        assert_eq!(party.retain_protagonist(), 1);
        assert_eq!(
            party.members().map(RuntimeMember::id).collect::<Vec<_>>(),
            ["ember"]
        );
        assert_eq!(party.retain_protagonist(), 0);
    }

    #[test]
    fn the_party_refuses_a_member_past_capacity_without_changing_state() {
        let source = catalog();
        let mut party = RuntimeParty::try_from_members([runtime(&source.party[0])]).unwrap();
        for index in 1..RuntimeParty::MAX_MEMBERS {
            let mut recruit = source.party[1].clone();
            with_id(&mut recruit, &format!("recruit_{index}"));
            party
                .try_add(runtime(&recruit))
                .expect("a recruit below the cap should be accepted");
        }
        assert_eq!(party.len(), RuntimeParty::MAX_MEMBERS);

        let mut overflow = source.party[1].clone();
        with_id(&mut overflow, "one_too_many");
        let before = party.clone();
        assert_eq!(
            party.try_add(runtime(&overflow)),
            Err(RuntimePartyError::PartyFull {
                capacity: RuntimeParty::MAX_MEMBERS,
                rejected_id: "one_too_many".to_owned()
            })
        );
        assert_eq!(party, before, "a refused member changed the party");

        // A full party still reports a re-added member as the duplicate it is.
        assert_eq!(
            party.try_add(runtime(&source.party[0])),
            Err(RuntimePartyError::DuplicateMemberId {
                member_id: "ember".to_owned()
            })
        );
    }

    #[test]
    fn complete_party_requires_exactly_one_protagonist() {
        let source = catalog();
        assert_eq!(
            RuntimeParty::try_from_members([runtime(&source.party[1])]),
            Err(RuntimePartyError::MissingProtagonist)
        );

        let mut second_protagonist = source.party[0].clone();
        with_id(&mut second_protagonist, "second_hero");
        let original = runtime(&source.party[0]);
        let second = runtime(&second_protagonist);
        assert_eq!(
            RuntimeParty::try_from_members([original, second]),
            Err(RuntimePartyError::MultipleProtagonists {
                existing_id: "ember".to_owned(),
                rejected_id: "second_hero".to_owned()
            })
        );
    }

    #[test]
    fn row_changes_live_on_members_and_leave_catalog_data_immutable() {
        let source = catalog();
        let source_before = source.clone();
        let mut party = RuntimeParty::try_from_members(source.party.iter().map(runtime))
            .expect("invented party should be complete");

        assert_eq!(party.row_of("ember"), Some(PartyRow::Front));
        assert_eq!(party.set_row("ember", PartyRow::Back), Ok(PartyRow::Front));
        assert_eq!(party.row_of("ember"), Some(PartyRow::Back));
        assert_eq!(
            party.member("ember").map(RuntimeMember::row),
            Some(PartyRow::Back)
        );
        assert_eq!(
            party.set_row("unknown", PartyRow::Front),
            Err(RuntimePartyError::MemberNotFound {
                member_id: "unknown".to_owned()
            })
        );
        assert_eq!(
            source, source_before,
            "runtime row change mutated catalog data"
        );
    }
}
