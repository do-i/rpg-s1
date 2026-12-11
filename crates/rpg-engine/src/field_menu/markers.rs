//! Marker components tagging the field menu's UI entities.

use bevy::prelude::*;

#[derive(Component)]
pub(super) struct FieldMenuRoot;

#[derive(Component)]
pub(super) struct FieldMenuTitle;

#[derive(Component)]
pub(super) struct FieldMenuBody;

#[derive(Component)]
pub(super) struct FieldMenuHint;

#[derive(Component)]
pub(super) struct FieldMenuGenericContent;

#[derive(Component)]
pub(super) struct FieldMenuMainPage;

/// The section frame around the main page's command list; it pulses while the list has input.
#[derive(Component)]
pub(super) struct MainCommandsFrame;

/// Which Items-page panel a [`ItemsPanelTag`] child belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ItemsPanel {
    Pouch,
    List,
    Actions,
    Target,
    /// The tag editor, manager, discard quantity and party-wide confirm modals.
    Overlay,
}

/// Bare child of an Items-page panel; its parent's frame pulses while that panel has input.
#[derive(Component)]
pub(super) struct ItemsPanelTag(pub(super) ItemsPanel);

/// Which Spells-page panel a [`SpellsPanelTag`] child belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SpellsPanel {
    Caster,
    Spellbook,
    Target,
}

/// Bare child of a Spells-page panel; its parent's frame pulses while that panel has input.
#[derive(Component)]
pub(super) struct SpellsPanelTag(pub(super) SpellsPanel);

/// Which Equipment-page panel an [`EquipmentPanelTag`] child belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum EquipmentPanel {
    Party,
    Slots,
    Inventory,
    Compare,
}

/// Bare child of an Equipment-page panel; its parent's frame pulses while that panel has input.
#[derive(Component)]
pub(super) struct EquipmentPanelTag(pub(super) EquipmentPanel);

/// Which Status-page panel a [`StatusPanelTag`] child belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum StatusPanel {
    Roster,
    Position,
    Sprite,
}

/// Bare child of a Status-page panel; its parent's frame pulses while that panel has input.
#[derive(Component)]
pub(super) struct StatusPanelTag(pub(super) StatusPanel);

/// A pulsing panel on one of the remaining pages or overlays.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum PagePanel {
    BattleParty,
    BattleOrders,
    BattleLog,
    SettingsCards,
    SettingsOptions,
    SaveSlots,
    SaveOverwrite,
    QuitConfirm,
    CharacterSwitch,
    QuestList,
    RecipeList,
}

/// Bare child of a [`PagePanel`] frame; its parent's frame pulses while that panel has input.
#[derive(Component)]
pub(super) struct PagePanelTag(pub(super) PagePanel);

/// The page-specific pulse tag the shared party column carries.
pub(super) enum PartyColumnTag {
    Spells(SpellsPanelTag),
    Equipment(EquipmentPanelTag),
}

#[derive(Component)]
pub(super) struct MainCommandRow;

/// The drawn icon inside a command's badge frame, when the scenario ships an icon sheet.
#[derive(Component)]
pub(super) struct MainCommandIcon;

#[derive(Component)]
pub(super) struct SelectedMainCommandRow;

#[derive(Component)]
pub(super) struct FieldMenuQuitModal;

#[derive(Component)]
pub(super) struct FieldMenuCharacterModal;

#[derive(Component)]
pub(super) struct FieldMenuStatusPage;

#[derive(Component)]
pub(super) struct FieldMenuItemsPage;

#[derive(Component)]
pub(super) struct ItemPouchRow;

#[derive(Component)]
pub(super) struct ItemListRow;

#[derive(Component)]
pub(super) struct SelectedItemListRow;

#[derive(Component)]
pub(super) struct ItemActionModal;

#[derive(Component)]
pub(super) struct FieldMenuEquipmentPage;

#[derive(Component)]
pub(super) struct EquipmentSlotRow;

#[derive(Component)]
pub(super) struct SelectedEquipmentSlotRow;

#[derive(Component)]
pub(super) struct EquipmentPickerRow;

#[derive(Component)]
pub(super) struct SelectedEquipmentPickerRow;

#[derive(Component)]
pub(super) struct EquipmentCommitButton;

#[derive(Component)]
pub(super) struct FieldMenuSpellsPage;

#[derive(Component)]
pub(super) struct SpellbookRow;

#[derive(Component)]
pub(super) struct SelectedSpellbookRow;

#[derive(Component)]
pub(super) struct SpellTargetOverlay;

#[derive(Component)]
pub(super) struct FieldMenuQuestsPage;

#[derive(Component)]
pub(super) struct FieldMenuRecipesPage;

#[derive(Component)]
pub(super) struct FieldMenuBattlePage;

#[derive(Component)]
pub(super) struct BattleTacticsRow;

#[derive(Component)]
pub(super) struct SelectedBattleTacticsRow;

#[derive(Component)]
pub(super) struct RecipeBookRow;

#[derive(Component)]
pub(super) struct SelectedRecipeBookRow;

#[derive(Component)]
pub(super) struct QuestBoardRow;

#[derive(Component)]
pub(super) struct SelectedQuestBoardRow;

#[derive(Component)]
pub(super) struct FieldMenuSavePage;

#[derive(Component)]
pub(super) struct FieldSaveSlotRow;

#[derive(Component)]
pub(super) struct SelectedFieldSaveSlotRow;

#[derive(Component)]
pub(super) struct SaveOverwriteModal;

#[derive(Component)]
pub(super) struct StatusMemberCard;

#[derive(Component)]
pub(super) struct SelectedStatusMemberCard;

#[derive(Component)]
pub(super) struct FieldMenuSettingsPage;

#[derive(Component)]
pub(super) struct SettingsRow;

#[derive(Component)]
pub(super) struct SelectedSettingsRow;

#[derive(Component)]
pub(super) struct ItemEquipMemberCard;

#[derive(Component)]
pub(super) struct SelectedItemEquipMemberCard;
