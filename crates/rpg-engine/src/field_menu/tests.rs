use bevy::{input::keyboard::KeyboardInput, prelude::*};

use super::{
    assets::*, battle::*, equipment::*, input::*, main_deck::*, markers::*, state::*, ui::*,
};
use crate::battle_tactics::AutoCommand;
use crate::save_data::tests::{fixture_balance, fixture_game};
use crate::{
    action_input::ActionState,
    battle_log::LastBattleLog,
    battle_tactics::{TACTIC_CHOICES, TurnPause},
    engine_settings::EngineSettings,
    field_menu_domain::{
        FieldMenuCatalog, InventoryTab, inventory_ids, item_name, learned_abilities,
    },
    game_state::GameState,
    options_store::{OptionsLoadStatus, OptionsStore, PlayerOptions},
    persistence_status::PersistenceStatus,
    runtime_member::EquipmentSlot,
    save_store::{FIRST_PLAYER_SLOT, SaveSlot, SaveSlotState, SaveStore},
    save_ui::SaveSlotCatalog,
    scenario_class::{AbilityKind, UtilityAbility},
    service_ui::ServiceUiState,
    sfx_cue::PlaySfx,
    world_interaction::WorldInteractionState,
    world_transition::WorldTransition,
};

/// A new game starts with the protagonist alone; the switch overlay needs someone to switch to.
pub(super) fn fixture_game_with_recruit() -> GameState {
    let catalog: crate::scenario_party::PartyCatalog =
        crate::scenario_yaml::from_str(include_str!(scenario_file!("data/party.yaml"))).unwrap();
    let elise = catalog
        .party
        .iter()
        .find(|member| member.data().id == "elise")
        .expect("the shipped party has elise");
    let mut game = fixture_game();
    game.party_mut()
        .try_add(
            crate::runtime_member::RuntimeMember::try_from_catalog(
                elise,
                &crate::runtime_member::test_class("cleric"),
                &fixture_balance().progression,
            )
            .unwrap(),
        )
        .unwrap();
    game
}

fn spawn_fixture_main_page(
    mut commands: Commands,
    state: Res<FieldMenuState>,
    game: Res<GameState>,
) {
    commands.spawn(Node::default()).with_children(|parent| {
        spawn_main_menu_page(
            parent,
            &Handle::<Font>::default(),
            None,
            &state,
            &game,
            &PartyWalkThumbnails::default(),
            false,
            &crate::input_bindings::InputBindings::default(),
        );
    });
}

fn spawn_fixture_status_page(
    mut commands: Commands,
    state: Res<FieldMenuState>,
    game: Res<GameState>,
    catalog: Res<FieldMenuCatalog>,
) {
    commands.spawn(Node::default()).with_children(|parent| {
        spawn_status_page(
            parent,
            &Handle::<Font>::default(),
            &state,
            &game,
            &catalog,
            &StatusPageArt {
                portraits: &StatusPortraitAssets::default(),
                thumbnails: &PartyWalkThumbnails::default(),
                inventory: None,
            },
            &crate::input_bindings::InputBindings::default(),
        );
    });
}

fn spawn_fixture_items_page(
    mut commands: Commands,
    state: Res<FieldMenuState>,
    game: Res<GameState>,
    catalog: Res<FieldMenuCatalog>,
) {
    commands.spawn(Node::default()).with_children(|parent| {
        spawn_items_page(
            parent,
            &Handle::<Font>::default(),
            &state,
            &game,
            &catalog,
            &StatusPortraitAssets::default(),
            &crate::input_bindings::InputBindings::default(),
        );
    });
}

fn spawn_fixture_recipes_page(
    mut commands: Commands,
    state: Res<FieldMenuState>,
    game: Res<GameState>,
    catalog: Res<FieldMenuCatalog>,
) {
    commands.spawn(Node::default()).with_children(|parent| {
        spawn_recipes_page(
            parent,
            &Handle::<Font>::default(),
            &state,
            &game,
            &catalog,
            &crate::input_bindings::InputBindings::default(),
        );
    });
}

fn spawn_fixture_battle_page(
    mut commands: Commands,
    state: Res<FieldMenuState>,
    game: Res<GameState>,
    catalog: Res<FieldMenuCatalog>,
    battle_log: Option<Res<LastBattleLog>>,
) {
    commands.spawn(Node::default()).with_children(|parent| {
        spawn_battle_page(
            parent,
            &Handle::<Font>::default(),
            &state,
            &game,
            &catalog,
            &PlayerOptions::default(),
            battle_log.as_deref().unwrap_or(LastBattleLog::empty()),
        );
    });
}

fn spawn_fixture_equipment_page(
    mut commands: Commands,
    state: Res<FieldMenuState>,
    game: Res<GameState>,
    catalog: Res<FieldMenuCatalog>,
) {
    commands.spawn(Node::default()).with_children(|parent| {
        spawn_equipment_page(
            parent,
            &Handle::<Font>::default(),
            &state,
            &game,
            &catalog,
            &StatusPortraitAssets::default(),
            &crate::input_bindings::InputBindings::default(),
        );
    });
}

fn spawn_fixture_spells_page(
    mut commands: Commands,
    state: Res<FieldMenuState>,
    game: Res<GameState>,
    catalog: Res<FieldMenuCatalog>,
) {
    commands.spawn(Node::default()).with_children(|parent| {
        spawn_spells_page(
            parent,
            &Handle::<Font>::default(),
            &state,
            &game,
            &catalog,
            &StatusPortraitAssets::default(),
            &crate::input_bindings::InputBindings::default(),
        );
    });
}

fn spawn_fixture_save_page(
    mut commands: Commands,
    state: Res<FieldMenuState>,
    game: Res<GameState>,
    saves: Res<SaveSlotCatalog>,
) {
    commands.spawn(Node::default()).with_children(|parent| {
        spawn_save_page(
            parent,
            &Handle::<Font>::default(),
            &state,
            &game,
            &saves,
            &crate::input_bindings::InputBindings::default(),
        );
    });
}

fn spawn_fixture_valid_save_row(mut commands: Commands) {
    let slot = SaveSlot {
        index: 3,
        state: SaveSlotState::Valid,
        metadata: Some(crate::save_data::SaveMetadata {
            protagonist_name: "Aric".to_owned(),
            protagonist_level: 7,
            location: "Ardel".to_owned(),
            playtime_seconds: 3_661,
        }),
        saved_at_unix_seconds: Some(1_700_000_000),
    };
    commands.spawn(Node::default()).with_children(|parent| {
        spawn_field_save_slot_row(parent, &Handle::<Font>::default(), &slot, true);
    });
}

/// The field-menu content box: the 766px logical canvas less the menu root's 30px padding
/// on each edge (`spawn_field_menu_overlay`). A centred modal gets all of it.
const MENU_CONTENT_HEIGHT: usize = 766 - 30 * 2;

/// What a page's columns row is left with: the content box less the fixed 64px page header,
/// the ~18px hint line under it, and the page's two 14px row gaps.
const PAGE_COLUMN_HEIGHT: usize = MENU_CONTENT_HEIGHT - 64 - 18 - 14 * 2;

/// Chrome a `spawn_status_panel` adds around its rows: padding and border from the caller's
/// node, then the panel's own title line (~1.2x its font size) and the 1px rule under it with
/// its 2px bottom margin, plus one row gap before and after that pair.
const fn panel_chrome(padding: usize, border: usize, title: usize, row_gap: usize) -> usize {
    padding * 2 + border * 2 + title + 3 + row_gap * 2
}

/// Every scrolling list has to fit the box it is drawn in, or it paints over its neighbour.
///
/// This is arithmetic rather than a layout assertion because none of these lists is measured
/// anywhere — the row heights, gaps and paddings are literals spread across the page modules,
/// and the only thing tying them to the canvas is the visible-row constant each list windows
/// by. Each row below states its chrome explicitly so a changed padding shows up as a failure
/// here instead of as content drawn outside a border.
#[test]
fn custom_menu_row_budgets_fit_the_baseline_canvas() {
    // Eight taller item cards leave room for 48px thumbnails and the inventory footer.
    let items = INVENTORY_PAGE_ROWS * ITEM_CARD_HEIGHT as usize
        + (INVENTORY_PAGE_ROWS - 1) * 5
        + 15
        + panel_chrome(14, 1, 17, 5);
    // The shelf is above the split inventory/comparison row; images live outside the list.
    let equipment = EQUIPMENT_PICKER_VISIBLE_ROWS * 52
        + (EQUIPMENT_PICKER_VISIBLE_ROWS - 1) * 8
        + panel_chrome(14, 1, 17, 8);
    // Spellbook: four grid rows of two 122px cards, over 8px gaps.
    let spellbook = SPELLBOOK_VISIBLE_ROWS * SPELL_CARD_HEIGHT as usize
        + (SPELLBOOK_VISIBLE_ROWS - 1) * 8
        + panel_chrome(16, 1, 17, 8);
    // Quest register: 54px rows over 7px gaps plus the "QUEST nn OF nn" footer.
    let quests =
        QUEST_VISIBLE_ROWS * 54 + (QUEST_VISIBLE_ROWS - 1) * 7 + 13 + panel_chrome(16, 1, 17, 7);
    assert!(items <= PAGE_COLUMN_HEIGHT, "pouch list: {items}px");
    assert!(
        equipment + EQUIPMENT_SHELF_HEIGHT as usize + 16 <= PAGE_COLUMN_HEIGHT,
        "equipment picker: {equipment}px"
    );
    assert!(spellbook <= PAGE_COLUMN_HEIGHT, "spellbook: {spellbook}px");
    assert!(quests <= PAGE_COLUMN_HEIGHT, "quest register: {quests}px");
    // Recipe book: the quest register's geometry.
    let recipes =
        RECIPE_VISIBLE_ROWS * 54 + (RECIPE_VISIBLE_ROWS - 1) * 7 + 13 + panel_chrome(16, 1, 17, 7);
    assert!(recipes <= PAGE_COLUMN_HEIGHT, "recipe book: {recipes}px");
    // Battle party list: a full party's 54px rows, the 5px rule, four 46px settings rows,
    // all over 7px gaps.
    let battle_rows = crate::runtime_party::RuntimeParty::MAX_MEMBERS + 1 + 4;
    let battle = crate::runtime_party::RuntimeParty::MAX_MEMBERS * 54
        + 5
        + 4 * 46
        + (battle_rows - 1) * 7
        + panel_chrome(16, 1, 17, 7);
    assert!(
        battle <= PAGE_COLUMN_HEIGHT,
        "battle party list: {battle}px"
    );
    // Battle log: the range line, then one 14px line (~17px) per visible entry, 4px apart.
    let log = 15
        + BATTLE_LOG_VISIBLE_LINES * 17
        + BATTLE_LOG_VISIBLE_LINES * 4
        + panel_chrome(16, 1, 17, 4);
    assert!(log <= PAGE_COLUMN_HEIGHT, "battle log: {log}px");

    // Centred modals are drawn over the whole content box rather than inside a column.
    let save = SAVE_VISIBLE_ROWS * 54 + (SAVE_VISIBLE_ROWS - 1) * 6 + 146;
    // Item management and the tag editor share the 48px modal row and its 9px gap.
    let manage = ITEM_MANAGE_VISIBLE_ROWS * 48
        + (ITEM_MANAGE_VISIBLE_ROWS - 1) * 9
        + 16
        + panel_chrome(16, 2, 17, 9);
    let tags = TAG_EDITOR_VISIBLE_ROWS * 48
        + (TAG_EDITOR_VISIBLE_ROWS - 1) * 9
        + 16
        + panel_chrome(16, 2, 17, 9);
    assert!(save <= MENU_CONTENT_HEIGHT, "save slots: {save}px");
    assert!(manage <= MENU_CONTENT_HEIGHT, "item management: {manage}px");
    assert!(tags <= MENU_CONTENT_HEIGHT, "tag editor: {tags}px");
}

#[test]
fn status_visual_helpers_handle_empty_names_and_portrait_paths() {
    assert_eq!(member_emblem("Aric"), "AR");
    assert_eq!(member_emblem("Aric Vale"), "AV");
    assert_eq!(member_emblem("  "), "?");
    assert_eq!(
        profile_portrait_path("aric"),
        "media/images/aric_profile.png"
    );
    assert_eq!(
        large_status_portrait_path("aric"),
        "media/images/party_portraits_large/aric_status_portrait.webp"
    );
    let package = crate::test_support::scenario_package_dir();
    for id in ["aric", "elise", "reiya", "jep", "kael"] {
        for path in [
            profile_portrait_path(id),
            small_profile_portrait_path(id),
            large_status_portrait_path(id),
        ] {
            assert!(package.join(&path).is_file(), "missing {path}");
        }
    }
}

#[test]
fn status_page_builds_one_card_per_member_and_one_selection() {
    let game = fixture_game();
    let party_len = game.party().len();
    let mut app = App::new();
    app.insert_resource(game)
        .insert_resource(FieldMenuCatalog::default())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Status,
            ..default()
        })
        .add_systems(Update, spawn_fixture_status_page);

    app.update();

    let world = app.world_mut();
    let cards = world.query::<&StatusMemberCard>().iter(world).count();
    let selected = world
        .query::<&SelectedStatusMemberCard>()
        .iter(world)
        .count();
    assert_eq!(cards, party_len);
    assert_eq!(selected, usize::from(party_len > 0));
}

#[test]
fn the_tag_and_manage_modals_render_their_rows() {
    let mut game = fixture_game();
    game.repository_mut()
        .add_tags("potion", ["favorite"])
        .unwrap();
    let mut app = App::new();
    app.insert_resource(game)
        .insert_resource(crate::field_menu_domain::tests::catalog())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Items,
            mode: FieldMenuMode::ItemTags,
            pending_id: Some("potion".to_owned()),
            ..default()
        })
        .add_systems(Update, spawn_fixture_items_page);

    app.update();

    let world = app.world_mut();
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "EDIT TAGS"));
    assert!(labels.iter().any(|label| label == "rare"));
    assert!(labels.iter().any(|label| label == "favorite"));
    assert!(labels.iter().any(|label| label == "New tag…"));
    assert!(labels.iter().any(|label| label == "ON"));

    app.world_mut().resource_mut::<FieldMenuState>().mode = FieldMenuMode::ItemManage;
    app.update();
    let world = app.world_mut();
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "SHOW / HIDE"));
    // The fixture's potion is hidden, so the manager is the only place it still appears.
    assert!(labels.iter().any(|label| label == "HIDDEN"));
    assert!(labels.iter().any(|label| label == "Potion"));
}

#[test]
fn items_page_builds_the_original_three_column_pouch_structure() {
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(FieldMenuCatalog::default())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Items,
            ..default()
        })
        .add_systems(Update, spawn_fixture_items_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(
        world.query::<&ItemPouchRow>().iter(world).count(),
        InventoryTab::ALL.len()
    );
    assert_eq!(world.query::<&ItemListRow>().iter(world).count(), 0);
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"POUCH"));
    assert!(labels.contains(&"ITEMS"));
    assert!(!labels.contains(&"DETAIL"));
    assert!(labels.contains(&"Pouch is empty."));
}

#[test]
fn item_detail_stays_hidden_until_the_list_has_focus() {
    let labels_in = |mode| {
        let mut game = fixture_game();
        // The save fixture hides its potion; the list only shows visible items.
        game.repository_mut().set_hidden("potion", false);
        let mut app = App::new();
        app.insert_resource(game)
            .insert_resource(crate::field_menu_domain::tests::catalog_with_item_shop())
            .insert_resource(FieldMenuState {
                open: true,
                screen: FieldMenuScreen::Items,
                mode,
                ..default()
            })
            .add_systems(Update, spawn_fixture_items_page);
        app.update();
        let world = app.world_mut();
        world
            .query::<&Text>()
            .iter(world)
            .map(|text| text.0.clone())
            .collect::<Vec<_>>()
    };

    let browse = labels_in(FieldMenuMode::Browse);
    assert!(!browse.iter().any(|label| label == "DETAIL"));
    assert!(!browse.iter().any(|label| label == "DESCRIPTION"));

    let list = labels_in(FieldMenuMode::ItemList);
    assert!(list.iter().any(|label| label == "DETAIL"));
    assert!(list.iter().any(|label| label == "DESCRIPTION"));
}

#[test]
fn items_action_mode_uses_a_focused_modal_without_losing_the_columns() {
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(FieldMenuCatalog::default())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Items,
            mode: FieldMenuMode::ItemActions,
            pending_id: Some("potion".to_owned()),
            ..default()
        })
        .add_systems(Update, spawn_fixture_items_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&ItemActionModal>().iter(world).count(), 1);
    assert_eq!(
        world.query::<&ItemPouchRow>().iter(world).count(),
        InventoryTab::ALL.len()
    );
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"Use"));
    assert!(labels.contains(&"Discard"));
    assert!(labels.contains(&"Hide"));
    assert!(labels.contains(&"Unlock"));
}

#[test]
fn item_details_show_repository_tags_and_locked_actions_offer_unlock() {
    let mut game = fixture_game();
    game.repository_mut()
        .add_tags("potion", ["travel"])
        .unwrap();
    game.repository_mut().set_locked("potion", true);
    let mut app = App::new();
    app.insert_resource(game)
        .insert_resource(crate::field_menu_domain::tests::catalog())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Items,
            mode: FieldMenuMode::ItemActions,
            pending_id: Some("potion".to_owned()),
            ..default()
        })
        .add_systems(Update, spawn_fixture_items_page);

    app.update();

    let world = app.world_mut();
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"TRAVEL"));
    assert!(labels.contains(&"LOCKED"));
    assert!(labels.contains(&"Unlock"));
}

#[test]
fn item_details_mark_unexchangeable_cores_as_crafting_only() {
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(crate::field_menu_domain::tests::catalog_with_item_shop())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Items,
            mode: FieldMenuMode::ItemActions,
            pending_id: Some("mc_m".to_owned()),
            ..default()
        })
        .add_systems(Update, spawn_fixture_items_page);

    app.update();

    let world = app.world_mut();
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"VALUE"));
    assert!(labels.contains(&"Crafting only"));
    assert!(!labels.contains(&"COST"));
}

#[test]
fn item_details_show_shop_cost_and_sale_value() {
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(crate::field_menu_domain::tests::catalog_with_item_shop())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Items,
            mode: FieldMenuMode::ItemActions,
            pending_id: Some("potion".to_owned()),
            ..default()
        })
        .add_systems(Update, spawn_fixture_items_page);

    app.update();

    let world = app.world_mut();
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"Potion"));
    assert!(labels.contains(&"COST"));
    assert!(labels.contains(&"100 GP"));
    assert!(labels.contains(&"VALUE"));
    assert!(labels.contains(&"50 GP"));
}

#[test]
fn equipment_focus_moves_without_reflowing_any_of_the_four_panels() {
    for mode in [
        FieldMenuMode::Browse,
        FieldMenuMode::EquipmentSlots,
        FieldMenuMode::EquipmentPicker,
        FieldMenuMode::EquipmentConfirm,
    ] {
        let mut app = App::new();
        app.insert_resource(fixture_game())
            .insert_resource(FieldMenuCatalog::default())
            .insert_resource(FieldMenuState {
                open: true,
                screen: FieldMenuScreen::Equipment,
                mode,
                quantity: 1,
                ..default()
            })
            .add_systems(Update, spawn_fixture_equipment_page);
        app.update();

        let world = app.world_mut();
        let frames = world
            .query::<(&Node, &Outline)>()
            .iter(world)
            .map(|(node, outline)| (node.border.top, outline.color))
            .collect::<Vec<_>>();
        assert_eq!(
            frames.len(),
            4,
            "{mode:?}: party, equipped, inventory, details"
        );
        // Focus is the outline alone: every frame keeps the same 1px border, so nothing
        // inside reflows, and exactly one frame carries the bright rim.
        assert!(
            frames.iter().all(|(border, _)| *border == px(1)),
            "{mode:?}"
        );
        assert_eq!(
            frames
                .iter()
                .filter(|(_, color)| *color != Color::NONE)
                .count(),
            1,
            "{mode:?}"
        );
    }
}

#[test]
fn the_slot_cursor_appears_once_the_slot_column_has_focus() {
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(FieldMenuCatalog::default())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Equipment,
            mode: FieldMenuMode::EquipmentSlots,
            selected: 2,
            ..default()
        })
        .add_systems(Update, spawn_fixture_equipment_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(
        world
            .query::<&SelectedEquipmentSlotRow>()
            .iter(world)
            .count(),
        1
    );
}

#[test]
fn equipment_page_reuses_party_cards_and_starts_without_slot_or_inventory_cursors() {
    let game = fixture_game();
    let party_len = game.party().len();
    let mut app = App::new();
    app.insert_resource(game)
        .insert_resource(FieldMenuCatalog::default())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Equipment,
            ..default()
        })
        .add_systems(Update, spawn_fixture_equipment_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(
        world.query::<&StatusMemberCard>().iter(world).count(),
        party_len
    );
    assert_eq!(
        world.query::<&EquipmentSlotRow>().iter(world).count(),
        EquipmentSlot::ALL.len()
    );
    // The party column has focus, so no slot shows a cursor yet.
    assert_eq!(
        world
            .query::<&SelectedEquipmentSlotRow>()
            .iter(world)
            .count(),
        0
    );
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"PARTY"));
    assert!(labels.contains(&"EQUIPPED"));
    assert!(labels.contains(&"INVENTORY"));
    assert!(labels.contains(&"DETAILS"));
    assert!(labels.contains(&"CHARACTER TOTALS"));
    assert_eq!(
        world
            .query::<&SelectedEquipmentPickerRow>()
            .iter(world)
            .count(),
        0
    );
}

#[test]
fn equipment_picker_keeps_the_slot_context_and_renders_a_preview() {
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(FieldMenuCatalog::default())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Equipment,
            mode: FieldMenuMode::EquipmentPicker,
            quantity: 1,
            ..default()
        })
        .add_systems(Update, spawn_fixture_equipment_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&EquipmentPickerRow>().iter(world).count(), 1);
    assert_eq!(
        world
            .query::<&SelectedEquipmentSlotRow>()
            .iter(world)
            .count(),
        1
    );
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"(Unequip)"));
    assert!(labels.contains(&"COMPARE"));
    assert_eq!(
        world
            .query::<&SelectedEquipmentPickerRow>()
            .iter(world)
            .count(),
        1
    );
}

#[test]
fn equipment_shelf_keeps_all_five_images_at_native_size_and_leaves_inventory_unselected() {
    let mut game = fixture_game();
    for (slot, id) in EquipmentSlot::ALL.into_iter().zip([
        "iron_sword",
        "buckler",
        "leather_hat",
        "leather_vest_f",
        "silver_ring",
    ]) {
        game.party_mut()
            .member_mut("aric")
            .unwrap()
            .equip(slot, id)
            .unwrap();
    }
    let _ = game.repository_mut().add_item("steel_sword", 1).unwrap();
    let mut app = App::new();
    app.insert_resource(game)
        .insert_resource(crate::field_menu_domain::tests::catalog())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Equipment,
            mode: FieldMenuMode::EquipmentSlots,
            ..default()
        })
        .add_systems(Update, spawn_fixture_equipment_page);
    app.update();
    let world = app.world_mut();
    let cards = world
        .query_filtered::<&Children, With<EquipmentSlotRow>>()
        .iter(world)
        .map(|children| children.iter().collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(cards.len(), 5);
    for children in cards {
        let images = children
            .into_iter()
            .filter(|entity| world.get::<crate::item_images::ItemIcon>(*entity).is_some())
            .collect::<Vec<_>>();
        assert_eq!(images.len(), 1);
        let image = world.get::<Node>(images[0]).unwrap();
        assert_eq!(
            (image.width, image.height, image.flex_shrink),
            (px(128), px(128), 0.0)
        );
    }
    assert!(world.query::<&EquipmentPickerRow>().iter(world).count() > 0);
    assert_eq!(
        world
            .query::<&SelectedEquipmentPickerRow>()
            .iter(world)
            .count(),
        0
    );
    assert_eq!(
        world.query::<&EquipmentCommitButton>().iter(world).count(),
        0
    );
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|t| t.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"DETAILS"));
    assert!(labels.contains(&"Iron Sword"));
    assert!(!labels.contains(&"COMPARE"));
}

#[test]
fn spells_page_reuses_party_cards_and_hides_details_while_choosing_a_caster() {
    let game = fixture_game();
    let party_len = game.party().len();
    let mut app = App::new();
    app.insert_resource(game)
        .insert_resource(FieldMenuCatalog::default())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Spells,
            ..default()
        })
        .add_systems(Update, spawn_fixture_spells_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(
        world.query::<&StatusMemberCard>().iter(world).count(),
        party_len
    );
    assert_eq!(world.query::<&SpellbookRow>().iter(world).count(), 0);
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"PARTY"));
    assert!(labels.contains(&"SPELLBOOK"));
    assert!(!labels.contains(&"DETAIL"));
    assert!(labels.contains(&"No learned field abilities."));
}

#[test]
fn spell_details_follow_spellbook_focus_and_remain_visible_while_targeting() {
    for mode in [
        FieldMenuMode::Browse,
        FieldMenuMode::SpellList,
        FieldMenuMode::SpellTarget,
    ] {
        let game = fixture_game_with_recruit();
        let catalog = crate::field_menu_domain::tests::catalog();
        let member = super::member_at(&game, 1).unwrap();
        let ability = learned_abilities(member, &game, &catalog)[0].clone();
        let description = ability.description.clone();
        let pending_id = Some(ability.id.clone());
        let mut app = App::new();
        app.insert_resource(game)
            .insert_resource(catalog)
            .insert_resource(FieldMenuState {
                open: true,
                screen: FieldMenuScreen::Spells,
                mode,
                member_index: 1,
                pending_id,
                ..default()
            })
            .add_systems(Update, spawn_fixture_spells_page);

        app.update();

        let world = app.world_mut();
        let labels = world
            .query::<&Text>()
            .iter(world)
            .map(|text| text.0.as_str())
            .collect::<Vec<_>>();
        let show_details = mode != FieldMenuMode::Browse;
        assert_eq!(labels.contains(&"DETAIL"), show_details, "{mode:?}");
        assert_eq!(
            labels.contains(&description.as_str()),
            show_details,
            "{mode:?}"
        );
        if show_details {
            let mut title_parent = |title: &str| {
                world
                    .query::<(&Text, &ChildOf)>()
                    .iter(world)
                    .find_map(|(text, parent)| (text.0 == title).then_some(parent.parent()))
                    .unwrap()
            };
            let party = title_parent("PARTY");
            let spellbook = title_parent("SPELLBOOK");
            let detail = title_parent("DETAIL");
            let columns = world.get::<ChildOf>(spellbook).unwrap().parent();
            assert_eq!(world.get::<ChildOf>(party).unwrap().parent(), columns);
            assert_eq!(world.get::<ChildOf>(detail).unwrap().parent(), columns);
            let detail_node = world.get::<Node>(detail).unwrap();
            assert_eq!(detail_node.width, px(ITEMS_DETAIL_WIDTH));
            assert_eq!(detail_node.height, percent(100));
        }
    }
}

#[test]
fn spell_target_mode_uses_a_party_overlay_without_hiding_the_spellbook() {
    let party_len = fixture_game().party().len();
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(FieldMenuCatalog::default())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Spells,
            mode: FieldMenuMode::SpellTarget,
            pending_id: Some("heal".to_owned()),
            ..default()
        })
        .add_systems(Update, spawn_fixture_spells_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&SpellTargetOverlay>().iter(world).count(), 1);
    assert_eq!(
        world.query::<&StatusMemberCard>().iter(world).count(),
        party_len
    );
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"CHOOSE A TARGET"));
    assert!(labels.contains(&"SPELLBOOK"));
}

#[test]
fn save_page_builds_the_centered_modal_and_loading_state() {
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(SaveSlotCatalog::default())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Save,
            selected: FIRST_PLAYER_SLOT,
            ..default()
        })
        .add_systems(Update, spawn_fixture_save_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&FieldMenuSavePage>().iter(world).count(), 1);
    assert_eq!(world.query::<&FieldSaveSlotRow>().iter(world).count(), 0);
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"SAVE GAME"));
    assert!(labels.contains(&"Discovering native save slots..."));
    assert!(labels.contains(&"SLOT 01 / 100"));
}

#[test]
fn save_slot_card_renders_metadata_and_selection() {
    let mut app = App::new();
    app.add_systems(Update, spawn_fixture_valid_save_row);

    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&FieldSaveSlotRow>().iter(world).count(), 1);
    assert_eq!(
        world
            .query::<&SelectedFieldSaveSlotRow>()
            .iter(world)
            .count(),
        1
    );
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"SLOT 03"));
    assert!(labels.contains(&"Ardel    (Aric)"));
    assert!(labels.contains(&"LV 7      PLAYTIME 00d 01h 01m 01s"));
    assert!(labels.contains(&"SAVED"));
}

#[test]
fn save_overwrite_confirmation_uses_a_focused_modal() {
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(SaveSlotCatalog::default())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Save,
            mode: FieldMenuMode::SaveConfirm,
            selected: 4,
            ..default()
        })
        .add_systems(Update, spawn_fixture_save_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&SaveOverwriteModal>().iter(world).count(), 1);
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"OVERWRITE SAVE?"));
    assert!(labels.contains(&"Slot 04"));
}

#[test]
fn save_page_footer_matches_the_shipped_text_under_default_bindings() {
    let bindings = crate::input_bindings::InputBindings::default();
    assert_eq!(
        save_page_hint(FieldMenuMode::Browse, &bindings),
        "UP/DOWN   SELECT SLOT      LEFT/RIGHT   PAGE      ENTER   SAVE      ESC   BACK      M   CLOSE"
    );
    assert_eq!(
        save_page_hint(FieldMenuMode::SaveConfirm, &bindings),
        "ENTER / Y   OVERWRITE      ESC / N   CANCEL"
    );
}

#[test]
fn save_page_footer_follows_a_rebound_confirm() {
    use crate::input_bindings::{AppAction, BindingTarget, InputBindings};

    let mut bindings = InputBindings::default();
    bindings
        .set_keys(BindingTarget::Menu(AppAction::Confirm), vec![KeyCode::KeyG])
        .expect("a nonempty row");
    assert_eq!(
        save_page_hint(FieldMenuMode::Browse, &bindings),
        "UP/DOWN   SELECT SLOT      LEFT/RIGHT   PAGE      G   SAVE      ESC   BACK      M   CLOSE"
    );
    assert_eq!(
        save_page_hint(FieldMenuMode::SaveConfirm, &bindings),
        "G / Y   OVERWRITE      ESC / N   CANCEL"
    );
}

#[test]
fn save_window_indexes_player_slots_and_ends_on_the_last_one() {
    let mut state = FieldMenuState {
        selected: FIRST_PLAYER_SLOT,
        ..default()
    };
    assert_eq!(save_window(&state).first, 0);
    // The cursor walks down the first window without scrolling it.
    state.selected = FIRST_PLAYER_SLOT + SAVE_VISIBLE_ROWS - 2;
    assert_eq!(save_window(&state).first, 0);
    // The last slot sits at the bottom of a full window.
    state.selected = crate::save_store::LAST_PLAYER_SLOT;
    let window = save_window(&state);
    assert_eq!(
        window.indices().end,
        crate::save_store::LAST_PLAYER_SLOT - FIRST_PLAYER_SLOT + 1
    );
    assert_eq!(window.indices().len(), SAVE_VISIBLE_ROWS);
}

#[test]
fn status_keeps_portrait_and_combined_stats_visible_with_no_spells() {
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(FieldMenuCatalog::default())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Status,
            status_page: StatusPage::Sprite,
            ..default()
        })
        .add_systems(Update, spawn_fixture_status_page);

    app.update();

    let world = app.world_mut();
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "EXP"));
    assert!(labels.iter().any(|label| label == "HP"));
    assert!(!labels.iter().any(|label| label == "Spells"));
    assert!(labels.iter().any(|label| label == "POSITION"));
    assert!(labels.iter().any(|label| label == "FIELD SPRITE"));
    assert!(
        world
            .query::<&Name>()
            .iter(world)
            .any(|name| name.as_str() == "Full status portrait")
    );
}

#[test]
fn the_position_page_lists_both_rows_and_tags_the_current_one() {
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(FieldMenuCatalog::default())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Status,
            status_page: StatusPage::Position,
            ..default()
        })
        .add_systems(Update, spawn_fixture_status_page);

    app.update();

    let world = app.world_mut();
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "Front"));
    assert!(labels.iter().any(|label| label == "Back"));
    // The row controls stay inline while the portrait and equipment remain visible.
    assert!(!labels.iter().any(|label| label == "FIELD ARTS"));
}

#[test]
fn the_switch_overlay_lists_the_party_and_badges_the_controlled_member() {
    let mut app = App::new();
    app.insert_resource(fixture_game_with_recruit())
        .insert_resource(FieldMenuState {
            open: true,
            selected: 1,
            mode: FieldMenuMode::CharacterSwitch,
            ..default()
        })
        .add_systems(Update, spawn_fixture_main_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(
        world
            .query::<&FieldMenuCharacterModal>()
            .iter(world)
            .count(),
        1
    );
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "SWITCH CHARACTER"));
    assert!(labels.iter().any(|label| label == "Golden Aric"));
    assert!(labels.iter().any(|label| label == "Elise"));
    // Only the protagonist is controlled, so exactly one row carries the badge.
    assert_eq!(labels.iter().filter(|label| *label == "ACTIVE").count(), 1);
}

/// The reported bug: the deck showing through the switch overlay's translucent backdrop moved
/// too. `selected` is one cursor shared by every mode, so a roster index of 1 lit up command 1
/// behind the modal, and walking the party walked the deck's highlight down with it.
#[test]
fn the_deck_behind_the_switch_overlay_stays_on_the_character_command() {
    let highlighted = |member: usize| {
        let mut app = App::new();
        app.insert_resource(fixture_game_with_recruit())
            .insert_resource(FieldMenuState {
                open: true,
                selected: member,
                mode: FieldMenuMode::CharacterSwitch,
                ..default()
            })
            .add_systems(Update, spawn_fixture_main_page);
        app.update();

        let world = app.world_mut();
        world
            .query::<(&SelectedMainCommandRow, &Name)>()
            .iter(world)
            .map(|(_, name)| name.to_string())
            .collect::<Vec<_>>()
    };

    for member in 0..2 {
        assert_eq!(
            highlighted(member),
            vec!["Character command".to_owned()],
            "roster row {member} must not drag the deck's highlight with it"
        );
    }

    // Browsing still steers the deck itself — the pin is scoped to the modal.
    let mut app = App::new();
    app.insert_resource(fixture_game_with_recruit())
        .insert_resource(FieldMenuState {
            open: true,
            selected: 1,
            ..default()
        })
        .add_systems(Update, spawn_fixture_main_page);
    app.update();
    let world = app.world_mut();
    let browsing = world
        .query::<(&SelectedMainCommandRow, &Name)>()
        .iter(world)
        .map(|(_, name)| name.to_string())
        .collect::<Vec<_>>();
    assert_eq!(
        browsing,
        vec![format!("{} command", MAIN_COMMANDS[1].label)]
    );
}

#[test]
fn main_page_matches_the_source_command_deck_structure() {
    // The first eight are the original deck in order. `Recipes` is appended rather than
    // inserted so every index the deck constants pin stays where it was.
    assert_eq!(
        MAIN_COMMANDS.map(|command| command.label),
        [
            "Status",
            "Spells",
            "Items",
            "Quit",
            "Save",
            "Equipment",
            "Quests",
            "Character",
            "Recipes",
            "Battle",
            "Settings"
        ]
    );
    assert_eq!(MAIN_COMMANDS[QUIT_COMMAND_INDEX].label, "Quit");
    assert_eq!(MAIN_COMMANDS[SAVE_COMMAND_INDEX].label, "Save");
    assert_eq!(MAIN_COMMANDS[CHARACTER_COMMAND_INDEX].label, "Character");

    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(FieldMenuState {
            open: true,
            selected: 1,
            ..default()
        })
        .add_systems(Update, spawn_fixture_main_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&FieldMenuMainPage>().iter(world).count(), 1);
    assert_eq!(
        world.query::<&MainCommandRow>().iter(world).count(),
        MAIN_COMMANDS.len()
    );
    assert_eq!(
        world.query::<&SelectedMainCommandRow>().iter(world).count(),
        1
    );
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"FIELD MENU"));
    assert!(labels.contains(&"PARTY COMMAND DECK"));
    assert!(labels.contains(&"cast field magic and utilities"));
    assert!(labels.contains(&"exit the game to desktop"));
    // No icon sheet: every command keeps its letter badge.
    assert!(labels.contains(&"ST"));
    assert!(labels.contains(&"BT"));
    assert_eq!(world.query::<&MainCommandIcon>().iter(world).count(), 0);
}

fn spawn_fixture_main_page_with_icons(
    mut commands: Commands,
    state: Res<FieldMenuState>,
    game: Res<GameState>,
) {
    commands.spawn(Node::default()).with_children(|parent| {
        spawn_main_menu_page(
            parent,
            &Handle::<Font>::default(),
            Some(&MainCommandIcons::test_stub()),
            &state,
            &game,
            &PartyWalkThumbnails::default(),
            false,
            &crate::input_bindings::InputBindings::default(),
        );
    });
}

#[test]
fn an_icon_sheet_replaces_every_letter_badge_with_its_own_tinted_cell() {
    // Each command owns a distinct cell, in deck order, so the sheet is authored once.
    assert_eq!(
        MAIN_COMMANDS.map(|command| command.icon),
        std::array::from_fn(|index| index)
    );

    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(FieldMenuState {
            open: true,
            ..default()
        })
        .add_systems(Update, spawn_fixture_main_page_with_icons);

    app.update();

    let world = app.world_mut();
    let mut cells = world
        .query_filtered::<&ImageNode, With<MainCommandIcon>>()
        .iter(world)
        .map(|image| {
            (
                image.texture_atlas.as_ref().map(|atlas| atlas.index),
                image.color,
            )
        })
        .collect::<Vec<_>>();
    cells.sort_by_key(|(index, _)| *index);
    assert_eq!(cells.len(), MAIN_COMMANDS.len());
    for (index, (cell, color)) in cells.into_iter().enumerate() {
        assert_eq!(cell, Some(index));
        assert_eq!(color, main_command_accent(index));
    }
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(!labels.contains(&"ST"));
    assert!(!labels.contains(&"BT"));
}

#[test]
fn the_battle_page_lists_each_member_with_mode_and_command() {
    let mut game = fixture_game_with_recruit();
    game.party_mut().member_mut("elise").unwrap().set_tactics(
        crate::battle_tactics::BattleTactics {
            auto: true,
            command: crate::battle_tactics::AutoCommand::Smart,
        },
    );
    let mut app = App::new();
    app.insert_resource(game)
        .insert_resource(crate::field_menu_domain::tests::catalog())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Battle,
            selected: 1,
            mode: FieldMenuMode::BattleTacticPicker,
            battle_choice: 2,
            ..default()
        })
        .add_systems(Update, spawn_fixture_battle_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&FieldMenuBattlePage>().iter(world).count(), 1);
    // Two members, then Enemy turns, Turn pause, After victory, and Last battle.
    assert_eq!(world.query::<&BattleTacticsRow>().iter(world).count(), 6);
    assert_eq!(
        world
            .query::<&SelectedBattleTacticsRow>()
            .iter(world)
            .count(),
        1
    );
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "BATTLE TACTICS"));
    assert!(labels.iter().any(|label| label == "Enemy turns"));
    assert!(labels.iter().any(|label| label == "Turn pause"));
    assert!(labels.iter().any(|label| label == "1S"));
    assert!(labels.iter().any(|label| label == "SHOW REWARDS"));
    assert!(labels.iter().any(|label| label == "NO BATTLE FOUGHT YET"));
    assert!(labels.iter().any(|label| label == "MANUAL"));
    assert!(labels.iter().any(|label| label == "AUTO - SMART"));
    // The picker lists every choice, with the highlighted one's explanation beneath.
    for choice in TACTIC_CHOICES {
        assert!(labels.contains(&crate::battle_tactics::choice_label(choice)));
    }
    assert!(
        labels
            .iter()
            .any(|label| label == AutoCommand::Spell.description())
    );
}

fn quest_board_indicators(selected: usize) -> (usize, Vec<crate::menu_chrome::ScrollIndicator>) {
    fn spawn_board(
        mut commands: Commands,
        state: Res<FieldMenuState>,
        game: Res<GameState>,
        catalog: Res<FieldMenuCatalog>,
    ) {
        commands.spawn(Node::default()).with_children(|parent| {
            spawn_quests_page(
                parent,
                &Handle::<Font>::default(),
                &state,
                &game,
                &catalog,
                None,
                &crate::input_bindings::InputBindings::default(),
            );
        });
    }
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(crate::field_menu_domain::tests::catalog_with_quests())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Quests,
            selected,
            ..default()
        })
        .add_systems(Update, spawn_board);
    app.update();
    let world = app.world_mut();
    let rows = world.query::<&QuestBoardRow>().iter(world).count();
    let mut indicators = world
        .query::<&crate::menu_chrome::ScrollIndicator>()
        .iter(world)
        .copied()
        .collect::<Vec<_>>();
    indicators.sort_by_key(|indicator| *indicator as u8);
    (rows, indicators)
}

#[test]
fn a_scrolled_quest_board_fills_its_window_and_marks_the_edges_with_hidden_cards() {
    use crate::menu_chrome::ScrollIndicator::{Down, Thumb, Up};
    let len = crate::field_menu_domain::tests::catalog_with_quests()
        .quests()
        .len();
    assert!(len > QUEST_VISIBLE_ROWS, "the shipped register must scroll");

    // Top of the list: a full window, with an arrow only toward the cards below.
    assert_eq!(
        quest_board_indicators(0),
        (QUEST_VISIBLE_ROWS, vec![Down, Thumb])
    );
    // Mid-list: cards hidden on both sides.
    assert_eq!(
        quest_board_indicators(QUEST_VISIBLE_ROWS),
        (QUEST_VISIBLE_ROWS, vec![Up, Down, Thumb])
    );
    // End of the list: only the cards above are hidden.
    assert_eq!(
        quest_board_indicators(len - 1),
        (QUEST_VISIBLE_ROWS, vec![Up, Thumb])
    );
}

fn fixture_battle_log(lines: usize) -> LastBattleLog {
    let mut log = LastBattleLog::default();
    for index in 0..lines {
        log.push(crate::battle_log::BattleLogLine {
            text: format!("Line {}", index + 1),
            enemy: index % 2 == 1,
            kind: crate::battle_log::LogKind::Info,
            enemy_names: Vec::new(),
        });
    }
    log
}

#[test]
fn the_last_battle_row_previews_the_end_of_the_log() {
    let game = fixture_game_with_recruit();
    let last_row = battle_row_count(&game) - 1;
    let mut app = App::new();
    app.insert_resource(game)
        .insert_resource(crate::field_menu_domain::tests::catalog())
        .insert_resource(fixture_battle_log(25))
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Battle,
            selected: last_row,
            ..default()
        })
        .add_systems(Update, spawn_fixture_battle_page);

    app.update();

    let world = app.world_mut();
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "LAST BATTLE"));
    assert!(labels.iter().any(|label| label == "25 LOG LINES"));
    assert!(labels.iter().any(|label| label == "LINES 2-25 OF 25"));
    assert!(labels.iter().any(|label| label == "Line 25"));
    assert!(!labels.iter().any(|label| label == "Line 1"));
    // The log replaces the orders panel rather than sitting beside it.
    assert!(!labels.iter().any(|label| label == "ORDERS"));
}

#[test]
fn reading_the_log_starts_at_its_top_and_scrolls_no_further_than_its_end() {
    let game = fixture_game_with_recruit();
    let last_row = battle_row_count(&game) - 1;
    let mut app = App::new();
    app.insert_resource(game)
        .insert_resource(crate::field_menu_domain::tests::catalog())
        .insert_resource(fixture_battle_log(25))
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Battle,
            selected: last_row,
            mode: FieldMenuMode::BattleLog,
            ..default()
        })
        .add_systems(Update, spawn_fixture_battle_page);

    app.update();

    let world = app.world_mut();
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "LINES 1-24 OF 25"));
    assert!(labels.iter().any(|label| label == "Line 1"));
    assert!(!labels.iter().any(|label| label == "Line 25"));

    assert_eq!(battle_log_last_scroll(25), 1);
    assert_eq!(battle_log_last_scroll(BATTLE_LOG_VISIBLE_LINES), 0);
    assert_eq!(battle_log_last_scroll(0), 0);
    let mut state = FieldMenuState {
        open: true,
        screen: FieldMenuScreen::Battle,
        mode: FieldMenuMode::BattleLog,
        ..default()
    };
    state.back();
    assert_eq!(state.mode, FieldMenuMode::Browse);
    assert_eq!(state.screen, FieldMenuScreen::Battle);
}

/// Every recipe is listed so the tally is honest, but an unmet unlock flag keeps the formula
/// itself unreadable. A new game bootstraps `story_quest_started`, so the Act 1 recipes are
/// already legible while the later acts stay sealed.
#[test]
fn the_recipe_book_lists_the_catalog_and_withholds_sealed_formulae() {
    let catalog = crate::field_menu_domain::tests::catalog();
    let recipe_count = catalog.recipes().len();
    assert!(recipe_count > 0, "the shipped catalog must carry recipes");

    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(catalog)
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Recipes,
            ..default()
        })
        .add_systems(Update, spawn_fixture_recipes_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(
        world.query::<&FieldMenuRecipesPage>().iter(world).count(),
        1
    );
    assert_eq!(
        world.query::<&RecipeBookRow>().iter(world).count(),
        RECIPE_VISIBLE_ROWS.min(recipe_count)
    );
    assert_eq!(
        world.query::<&SelectedRecipeBookRow>().iter(world).count(),
        1
    );
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "RECIPE BOOK"));
    assert!(labels.iter().any(|label| label == "Sealed Formula"));
    assert!(labels.iter().any(|label| label == "SEALED"));
    assert!(
        labels
            .iter()
            .any(|label| label == "Brewing is done at an apothecary."),
        "the book must say where crafting actually happens"
    );
    // Act 1 is bootstrapped, so its formula reads normally.
    assert!(labels.iter().any(|label| label == "Purging Salve"));
    // Act 2 is not, so its scroll name must not appear anywhere on the page.
    assert!(
        !labels.iter().any(|label| label == "Vital Brew"),
        "a sealed formula must not leak its scroll name: {labels:?}"
    );
}

#[test]
fn an_unsealed_recipe_shows_its_ingredients_against_what_the_party_carries() {
    let mut game = fixture_game();
    game.flags_mut().set("story_quest_started");
    let mut app = App::new();
    app.insert_resource(game)
        .insert_resource(crate::field_menu_domain::tests::catalog())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Recipes,
            ..default()
        })
        .add_systems(Update, spawn_fixture_recipes_page);

    app.update();

    let world = app.world_mut();
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "Purging Salve"));
    // The fixture carries none of the salve's inputs, so both read as carried zero.
    for expected in ["Venom Sac", "NEED 2", "HAVE 0"] {
        assert!(
            labels.iter().any(|label| label == expected),
            "ingredient rows must show the required and carried counts: {labels:?}"
        );
    }
}

/// The acceptance condition for the recipe book: the book is a reference, not a second workshop.
#[test]
fn confirming_in_the_recipe_book_never_crafts_anything() {
    use crate::action_input::ActionInputPlugin;

    let mut game = fixture_game();
    // Unseal an Act 1 recipe and stock every input, so the only thing standing between the
    // player and a craft is the absence of a crafting path on this screen.
    game.flags_mut().set("story_quest_started");
    let batch = game.repository_mut().start_loot_batch();
    let _ = game
        .repository_mut()
        .add_item_in_batch("venom_sac", 9, batch)
        .unwrap();
    let _ = game
        .repository_mut()
        .add_item_in_batch("herb_red", 9, batch)
        .unwrap();
    let before_gp = game.repository().gp();
    let before_remedy = game.repository().item_count("remedy");
    let before_venom = game.repository().item_count("venom_sac");

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins(ActionInputPlugin)
        .insert_resource(crate::field_menu_domain::tests::catalog())
        .insert_resource(WorldInteractionState::default())
        .init_resource::<EngineSettings>()
        .insert_resource(WorldTransition::idle_for_test())
        .insert_resource(game)
        .insert_resource(SaveStore::new(
            std::env::temp_dir().join("rpg-s1-recipe-book-test-unused"),
        ))
        .insert_resource(SaveSlotCatalog::default())
        .insert_resource(Time::<Real>::default())
        .init_resource::<ServiceUiState>()
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Recipes,
            ..default()
        })
        .add_message::<AppExit>()
        .add_message::<PlaySfx>()
        .add_message::<KeyboardInput>()
        .add_systems(Update, handle_field_menu_input);

    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Enter);
    app.update();

    let state = app.world().resource::<FieldMenuState>();
    assert_eq!(
        state.screen,
        FieldMenuScreen::Recipes,
        "Confirm must not navigate out of the book"
    );
    assert_eq!(
        state.mode,
        FieldMenuMode::Browse,
        "Confirm must not open a crafting mode"
    );
    let repository = app.world().resource::<GameState>().repository();
    assert_eq!(repository.gp(), before_gp, "Confirm must not spend GP");
    assert_eq!(
        repository.item_count("remedy"),
        before_remedy,
        "Confirm must not produce the recipe output"
    );
    assert_eq!(
        repository.item_count("venom_sac"),
        before_venom,
        "Confirm must not consume ingredients"
    );
}

#[test]
fn the_recipe_book_cursor_wraps_across_the_whole_catalog() {
    use crate::action_input::ActionInputPlugin;

    let catalog = crate::field_menu_domain::tests::catalog();
    let last = catalog.recipes().len() - 1;
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins(ActionInputPlugin)
        .insert_resource(catalog)
        .insert_resource(WorldInteractionState::default())
        .init_resource::<EngineSettings>()
        .insert_resource(WorldTransition::idle_for_test())
        .insert_resource(fixture_game())
        .insert_resource(SaveStore::new(
            std::env::temp_dir().join("rpg-s1-recipe-cursor-test-unused"),
        ))
        .insert_resource(SaveSlotCatalog::default())
        .insert_resource(Time::<Real>::default())
        .init_resource::<ServiceUiState>()
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Recipes,
            ..default()
        })
        .add_message::<AppExit>()
        .add_message::<PlaySfx>()
        .add_message::<KeyboardInput>()
        .add_systems(Update, handle_field_menu_input);

    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ArrowUp);
    app.update();

    assert_eq!(
        app.world().resource::<FieldMenuState>().selected,
        last,
        "stepping up from the first recipe wraps to the last"
    );
}

/// The field menu's input system alone, over `game`, starting from `state`.
fn menu_input_app(game: GameState, state: FieldMenuState) -> App {
    use crate::action_input::ActionInputPlugin;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins(ActionInputPlugin)
        .insert_resource(crate::field_menu_domain::tests::catalog())
        .insert_resource(WorldInteractionState::default())
        .init_resource::<EngineSettings>()
        .insert_resource(WorldTransition::idle_for_test())
        .insert_resource(game)
        .insert_resource(SaveStore::new(
            std::env::temp_dir().join("rpg-s1-menu-nav-test-unused"),
        ))
        .insert_resource(SaveSlotCatalog::default())
        .insert_resource(Time::<Real>::default())
        .init_resource::<ServiceUiState>()
        .insert_resource(state)
        .add_message::<AppExit>()
        .add_message::<PlaySfx>()
        .add_message::<KeyboardInput>()
        .add_systems(Update, handle_field_menu_input);
    app.update();
    app
}

#[test]
fn character_sprite_choice_is_previewed_then_confirmed_or_cancelled() {
    let inventory = crate::scenario_inventory::ScenarioInventory::discover(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
        &crate::scenario_root::ScenarioRoot::default(),
    );
    let mut app = menu_input_app(
        fixture_game_with_recruit(),
        FieldMenuState {
            open: true,
            selected: CHARACTER_COMMAND_INDEX,
            ..default()
        },
    );
    app.insert_resource(inventory);
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::ArrowRight);
    assert_eq!(app.world().resource::<FieldMenuState>().sprite_choice, 1);
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .protagonist_sprite_variant(),
        None
    );
    tap(&mut app, KeyCode::Escape);
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .protagonist_sprite_variant(),
        None
    );
    tap(&mut app, KeyCode::Enter);
    assert_eq!(app.world().resource::<FieldMenuState>().sprite_choice, 0);
    tap(&mut app, KeyCode::ArrowLeft);
    assert_eq!(app.world().resource::<FieldMenuState>().sprite_choice, 2);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .protagonist_sprite_variant(),
        Some("traveler")
    );
    tap(&mut app, KeyCode::Enter);
    assert_eq!(app.world().resource::<FieldMenuState>().sprite_choice, 2);
    tap(&mut app, KeyCode::ArrowRight);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .protagonist_sprite_variant(),
        None
    );
    // Selecting another member keeps the protagonist's appearance independent.
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::ArrowRight);
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::ArrowDown);
    tap(&mut app, KeyCode::ArrowRight);
    tap(&mut app, KeyCode::Enter);
    let game = app.world().resource::<GameState>();
    assert_eq!(game.controlled_member_id(), "elise");
    assert_eq!(game.protagonist_sprite_variant(), Some("classic"));
}

#[test]
fn rejected_options_survive_every_field_menu_battle_setting_change() {
    let root = std::env::temp_dir().join(format!("rpg-s1-rf04-field-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let store = OptionsStore::new(root.clone());
    // A newer document with an unknown row is rejected as Parse by the strict schema.
    let original = b"version: 99\nfuture_option: preserve\n";
    std::fs::write(store.path(), original).unwrap();
    let (options, status) = crate::options_store::load_player_options(&store);
    let game = crate::field_menu_domain::tests::game([]);
    let members = game.party().len();
    let mut app = menu_input_app(game, FieldMenuState::default());
    app.insert_resource(store.clone())
        .insert_resource(options)
        .insert_resource(status);
    for (offset, choice) in [(0, 1), (1, 0), (2, 1)] {
        *app.world_mut().resource_mut::<FieldMenuState>() = FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Battle,
            mode: FieldMenuMode::BattleTacticPicker,
            selected: members + offset,
            battle_choice: choice,
            ..default()
        };
        tap(&mut app, KeyCode::Enter);
        assert_eq!(std::fs::read(store.path()).unwrap(), original);
        let message = &app.world().resource::<FieldMenuState>().message;
        assert!(message.contains("Changes apply only for this session"));
        assert!(message.contains("Reset To Defaults"));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release_all();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        app.update();
    }
    let options = app.world().resource::<PlayerOptions>();
    assert!(options.auto_enemy_turns);
    assert_eq!(options.turn_pause, TurnPause::Instant);
    assert!(options.skip_victory_screen);
    assert_eq!(
        std::fs::read_dir(&root).unwrap().count(),
        1,
        "normal edits must not even create a backup"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn battle_option_write_failure_reports_active_choice_in_persistent_status() {
    let root = std::env::temp_dir().join(format!("rpg-s1-rf05-field-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut store = OptionsStore::new(root.clone());
    store.store(&PlayerOptions::default()).unwrap();
    let original = std::fs::read(store.path()).unwrap();
    store.fail_operation = Some("write temporary options");
    let game = crate::field_menu_domain::tests::game([]);
    let members = game.party().len();
    let mut app = menu_input_app(game, FieldMenuState::default());
    app.insert_resource(store.clone())
        .insert_resource(PlayerOptions::default())
        .init_resource::<OptionsLoadStatus>()
        .init_resource::<PersistenceStatus>();
    for (offset, choice) in [(0, 1), (1, 0), (2, 1)] {
        *app.world_mut().resource_mut::<FieldMenuState>() = FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Battle,
            mode: FieldMenuMode::BattleTacticPicker,
            selected: members + offset,
            battle_choice: choice,
            ..default()
        };
        tap(&mut app, KeyCode::Enter);
        assert_eq!(std::fs::read(store.path()).unwrap(), original);
        let notice = &app.world().resource::<PersistenceStatus>().options;
        assert!(notice.failed);
        assert!(notice.message.contains("active for this session"));
        assert!(notice.message.contains("write temporary options"));
        assert_eq!(
            app.world().resource::<FieldMenuState>().message,
            notice.message
        );
    }
    let options = app.world().resource::<PlayerOptions>();
    assert!(options.auto_enemy_turns);
    assert_eq!(options.turn_pause, TurnPause::Instant);
    assert!(options.skip_victory_screen);
    app.world_mut()
        .resource_mut::<FieldMenuState>()
        .message
        .clear();
    assert!(app.world().resource::<PersistenceStatus>().options.failed);
    std::fs::remove_dir_all(root).unwrap();
}

/// Presses `key` for one frame and reports where the menu landed.
fn tap(app: &mut App, key: KeyCode) -> (FieldMenuScreen, FieldMenuMode, usize, usize) {
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release_all();
        keys.clear();
        keys.press(key);
    }
    app.update();
    let state = app.world().resource::<FieldMenuState>();
    (state.screen, state.mode, state.member_index, state.selected)
}

#[test]
fn equipment_arrows_walk_party_shelf_and_inventory_and_reset_to_weapon_on_reentry() {
    use FieldMenuMode::{Browse, EquipmentPicker, EquipmentSlots};
    use FieldMenuScreen::{Equipment, Main};
    let mut app = menu_input_app(
        fixture_game_with_recruit(),
        FieldMenuState {
            open: true,
            screen: Equipment,
            ..default()
        },
    );
    let slot = |app: &App| state_slot_index(app.world().resource::<FieldMenuState>());

    // The party column takes Up/Down; Right steps into the slots.
    assert_eq!(tap(&mut app, KeyCode::ArrowDown), (Equipment, Browse, 1, 0));
    assert_eq!(
        tap(&mut app, KeyCode::ArrowRight),
        (Equipment, EquipmentSlots, 1, 0)
    );
    assert_eq!(
        tap(&mut app, KeyCode::ArrowRight),
        (Equipment, EquipmentSlots, 1, 1)
    );
    // Down opens inventory; Left returns to the same slot, then walks the shelf to Party.
    assert_eq!(tap(&mut app, KeyCode::ArrowDown).1, EquipmentPicker);
    assert_eq!(slot(&app), 1);
    assert_eq!(
        tap(&mut app, KeyCode::ArrowLeft),
        (Equipment, EquipmentSlots, 1, 1)
    );
    assert_eq!(
        tap(&mut app, KeyCode::ArrowLeft),
        (Equipment, EquipmentSlots, 1, 0)
    );
    assert_eq!(tap(&mut app, KeyCode::ArrowLeft), (Equipment, Browse, 1, 0));
    // Enter also moves right, and Esc retraces the same columns before leaving the page.
    assert_eq!(
        tap(&mut app, KeyCode::Enter),
        (Equipment, EquipmentSlots, 1, 0)
    );
    assert_eq!(tap(&mut app, KeyCode::Escape), (Equipment, Browse, 1, 0));
    assert_eq!(tap(&mut app, KeyCode::Escape).0, Main);
}

#[test]
fn equipment_preview_and_cancel_never_mutate_items_and_only_the_button_commits() {
    let mut game = fixture_game();
    let _ = game.repository_mut().add_item("steel_sword", 1).unwrap();
    let original = game
        .party()
        .member("aric")
        .unwrap()
        .equipment()
        .get(EquipmentSlot::Weapon)
        .map(str::to_owned);
    let mut app = menu_input_app(
        game,
        FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Equipment,
            ..default()
        },
    );
    tap(&mut app, KeyCode::ArrowRight);
    tap(&mut app, KeyCode::ArrowDown);
    let selected_id = {
        let game = app.world().resource::<GameState>();
        equipment_candidates(
            game,
            app.world().resource::<FieldMenuCatalog>(),
            EquipmentSlot::Weapon,
        )[0]
        .clone()
    };
    let count = app
        .world()
        .resource::<GameState>()
        .repository()
        .item_count(&selected_id);
    assert_eq!(
        tap(&mut app, KeyCode::ArrowRight).1,
        FieldMenuMode::EquipmentConfirm
    );
    assert_eq!(
        app.world()
            .resource::<FieldMenuState>()
            .pending_id
            .as_deref(),
        Some(selected_id.as_str())
    );
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .party()
            .member("aric")
            .unwrap()
            .equipment()
            .get(EquipmentSlot::Weapon),
        original.as_deref()
    );
    assert_eq!(
        tap(&mut app, KeyCode::Escape).1,
        FieldMenuMode::EquipmentPicker
    );
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .repository()
            .item_count(&selected_id),
        count
    );
    assert_eq!(
        tap(&mut app, KeyCode::Enter).1,
        FieldMenuMode::EquipmentConfirm
    );
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .party()
            .member("aric")
            .unwrap()
            .equipment()
            .get(EquipmentSlot::Weapon),
        original.as_deref()
    );
    assert_eq!(
        tap(&mut app, KeyCode::Enter).1,
        FieldMenuMode::EquipmentPicker
    );
    let game = app.world().resource::<GameState>();
    assert_eq!(
        game.party()
            .member("aric")
            .unwrap()
            .equipment()
            .get(EquipmentSlot::Weapon),
        Some(selected_id.as_str())
    );
    assert_eq!(game.repository().item_count(&selected_id), count - 1);
    assert_eq!(
        state_slot_index(app.world().resource::<FieldMenuState>()),
        0
    );
    // Returning up out of the first row restores the original equipped-card cursor.
    assert_eq!(
        tap(&mut app, KeyCode::ArrowUp).1,
        FieldMenuMode::EquipmentSlots
    );
}

#[test]
fn equipment_confirmation_keeps_the_previewed_item_if_inventory_order_changes() {
    let mut game = fixture_game();
    let _ = game.repository_mut().add_item("steel_sword", 1).unwrap();
    let mut app = menu_input_app(
        game,
        FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Equipment,
            ..default()
        },
    );
    tap(&mut app, KeyCode::ArrowRight);
    tap(&mut app, KeyCode::ArrowDown);
    tap(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world()
            .resource::<FieldMenuState>()
            .pending_id
            .as_deref(),
        Some("steel_sword")
    );
    // Insert an earlier-sorting candidate after the comparison's button has focus.
    let _ = app
        .world_mut()
        .resource_mut::<GameState>()
        .repository_mut()
        .add_item("iron_sword", 1)
        .unwrap();
    tap(&mut app, KeyCode::Enter);
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .party()
            .member("aric")
            .unwrap()
            .equipment()
            .get(EquipmentSlot::Weapon),
        Some("steel_sword")
    );
}

#[test]
fn equipment_unequip_is_last_and_cancel_preserves_the_slot_and_item_count() {
    let game = fixture_game();
    let old = game
        .party()
        .member("aric")
        .unwrap()
        .equipment()
        .get(EquipmentSlot::Shield)
        .unwrap()
        .to_owned();
    let count = game.repository().item_count(&old);
    let mut app = menu_input_app(
        game,
        FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Equipment,
            mode: FieldMenuMode::EquipmentSlots,
            selected: 1,
            ..default()
        },
    );
    tap(&mut app, KeyCode::ArrowDown);
    let candidates = equipment_candidates(
        app.world().resource::<GameState>(),
        app.world().resource::<FieldMenuCatalog>(),
        EquipmentSlot::Shield,
    );
    for _ in 0..candidates.len() {
        tap(&mut app, KeyCode::ArrowDown);
    }
    assert_eq!(
        tap(&mut app, KeyCode::ArrowRight).1,
        FieldMenuMode::EquipmentConfirm
    );
    assert_eq!(app.world().resource::<FieldMenuState>().pending_id, None);
    assert_eq!(
        tap(&mut app, KeyCode::ArrowLeft).1,
        FieldMenuMode::EquipmentPicker
    );
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .repository()
            .item_count(&old),
        count
    );
    tap(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        tap(&mut app, KeyCode::Enter).1,
        FieldMenuMode::EquipmentPicker
    );
    let game = app.world().resource::<GameState>();
    assert_eq!(
        game.party()
            .member("aric")
            .unwrap()
            .equipment()
            .get(EquipmentSlot::Shield),
        None
    );
    assert_eq!(game.repository().item_count(&old), count + 1);
    assert_eq!(
        state_slot_index(app.world().resource::<FieldMenuState>()),
        1
    );
}

#[test]
fn equipment_restricted_and_empty_choices_cannot_reach_the_commit_button() {
    let mut game = fixture_game_with_recruit();
    let _ = game.repository_mut().add_item("leather_vest_f", 1).unwrap();
    let mut app = menu_input_app(
        game,
        FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Equipment,
            mode: FieldMenuMode::EquipmentSlots,
            member_index: 1,
            selected: 3,
            ..default()
        },
    );
    tap(&mut app, KeyCode::ArrowDown);
    assert_eq!(
        tap(&mut app, KeyCode::ArrowRight).1,
        FieldMenuMode::EquipmentPicker
    );
    assert!(
        app.world()
            .resource::<FieldMenuState>()
            .message
            .contains("can't equip Leather Vest")
    );
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .repository()
            .item_count("leather_vest_f"),
        1
    );
    *app.world_mut().resource_mut::<FieldMenuState>() = FieldMenuState {
        open: true,
        screen: FieldMenuScreen::Equipment,
        mode: FieldMenuMode::EquipmentSlots,
        selected: 4,
        ..default()
    };
    tap(&mut app, KeyCode::ArrowDown);
    assert_eq!(
        tap(&mut app, KeyCode::Enter).1,
        FieldMenuMode::EquipmentPicker
    );
    assert!(
        app.world()
            .resource::<FieldMenuState>()
            .message
            .contains("already empty")
    );
}

#[test]
fn spells_arrows_walk_casters_then_the_spellbook_and_back() {
    use FieldMenuMode::{Browse, SpellList};
    use FieldMenuScreen::{Main, Spells};
    let mut app = menu_input_app(
        fixture_game_with_recruit(),
        FieldMenuState {
            open: true,
            screen: Spells,
            ..default()
        },
    );

    // Up/Down changes caster; Left/Right no longer do.
    assert_eq!(tap(&mut app, KeyCode::ArrowDown), (Spells, Browse, 1, 0));
    assert_eq!(tap(&mut app, KeyCode::ArrowLeft), (Spells, Browse, 1, 0));
    assert_eq!(
        tap(&mut app, KeyCode::ArrowRight),
        (Spells, SpellList, 1, 0)
    );
    assert_eq!(tap(&mut app, KeyCode::ArrowLeft), (Spells, Browse, 1, 0));
    assert_eq!(tap(&mut app, KeyCode::Enter), (Spells, SpellList, 1, 0));
    assert_eq!(tap(&mut app, KeyCode::Escape), (Spells, Browse, 1, 0));
    assert_eq!(tap(&mut app, KeyCode::Escape).0, Main);
}

/// Every `Text` under `entity`, depth first.
fn texts_under(world: &World, entity: Entity) -> Vec<String> {
    let mut texts = world
        .get::<Text>(entity)
        .map(|text| vec![text.0.clone()])
        .unwrap_or_default();
    if let Some(children) = world.get::<Children>(entity) {
        for child in children.iter() {
            texts.extend(texts_under(world, child));
        }
    }
    texts
}

#[test]
fn the_item_list_cursor_highlights_the_item_it_is_on_without_opening_a_modal() {
    let mut game = fixture_game();
    for id in ["potion", "hi_potion"] {
        let _outcome = game.repository_mut().add_item(id, 2).unwrap();
        game.repository_mut().set_hidden(id, false);
    }
    let catalog = crate::field_menu_domain::tests::catalog();
    let ids = inventory_ids(&game, &catalog, InventoryTab::ALL[0]);
    let second = item_name(catalog.item(ids[1]).unwrap()).to_owned();
    let mut app = App::new();
    app.insert_resource(game)
        .insert_resource(catalog)
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Items,
            mode: FieldMenuMode::ItemList,
            selected: 1,
            ..default()
        })
        .add_systems(Update, spawn_fixture_items_page);
    app.update();

    let world = app.world_mut();
    let selected = world
        .query_filtered::<Entity, With<SelectedItemListRow>>()
        .iter(world)
        .collect::<Vec<_>>();
    assert_eq!(selected.len(), 1);
    assert!(texts_under(world, selected[0]).contains(&second));
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    // No actions modal: browsing the list must not open one for the item under the cursor.
    assert!(!labels.iter().any(|label| label == "remove from pouch"));
}

#[test]
fn the_spell_detail_shows_battle_uses_toward_the_next_rank() {
    let catalog = crate::field_menu_domain::tests::catalog();
    let mut game = fixture_game_with_recruit();
    let member = super::member_at(&game, 1).unwrap();
    let id = learned_abilities(member, &game, &catalog)[0].id.clone();
    assert_eq!(rank_progress(member, &id, &catalog), "0 / 8 battle uses");
    let member_id = member.id().to_owned();
    let runtime = game.party_mut().member_mut(&member_id).unwrap();
    runtime.add_ability_uses(&id, 25);
    let member = super::member_at(&game, 1).unwrap();
    assert_eq!(
        rank_progress(member, &id, &catalog),
        "Silver · 25 / 50 battle uses"
    );
    game.party_mut()
        .member_mut(&member_id)
        .unwrap()
        .add_ability_uses(&id, 65);
    let member = super::member_at(&game, 1).unwrap();
    assert_eq!(rank_progress(member, &id, &catalog), "Mastered");
}

#[test]
fn the_spellbook_cursor_follows_the_list_until_a_modal_takes_it() {
    let catalog = crate::field_menu_domain::tests::catalog();
    let class = catalog.class("cleric").expect("the cleric ships");
    let abilities = class.abilities.iter().take(2).cloned().collect::<Vec<_>>();
    assert_eq!(abilities.len(), 2);
    let mut state = FieldMenuState {
        open: true,
        screen: FieldMenuScreen::Spells,
        mode: FieldMenuMode::SpellList,
        selected: 1,
        ..default()
    };
    assert_eq!(selected_spell_index(&state, &abilities), 1);
    // Browsing casters still reads the list cursor.
    state.mode = FieldMenuMode::Browse;
    assert_eq!(selected_spell_index(&state, &abilities), 1);
    // A target modal owns `selected`; the spellbook shows the spell being cast instead.
    state.mode = FieldMenuMode::SpellTarget;
    state.selected = 0;
    state.pending_id = Some(abilities[1].id.clone());
    assert_eq!(selected_spell_index(&state, &abilities), 1);
}

#[test]
fn status_horizontal_chooser_and_tab_focus_keep_the_member_selected() {
    let mut app = menu_input_app(
        fixture_game_with_recruit(),
        FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Status,
            ..default()
        },
    );
    tap(&mut app, KeyCode::ArrowRight);
    assert_eq!(app.world().resource::<FieldMenuState>().member_index, 1);
    tap(&mut app, KeyCode::Tab);
    assert_eq!(
        app.world().resource::<FieldMenuState>().status_page,
        StatusPage::Position
    );
    tap(&mut app, KeyCode::Tab);
    assert_eq!(
        app.world().resource::<FieldMenuState>().status_page,
        StatusPage::Sprite
    );
    tap(&mut app, KeyCode::Escape);
    assert_eq!(
        app.world().resource::<FieldMenuState>().status_page,
        StatusPage::Roster
    );
    assert_eq!(app.world().resource::<FieldMenuState>().member_index, 1);
    tap(&mut app, KeyCode::KeyQ);
    assert_eq!(app.world().resource::<FieldMenuState>().member_index, 0);
    tap(&mut app, KeyCode::KeyE);
    assert_eq!(app.world().resource::<FieldMenuState>().member_index, 1);
}

#[test]
fn status_row_and_sprite_drafts_only_apply_on_confirmation() {
    let inventory = crate::scenario_inventory::ScenarioInventory::discover(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
        &crate::scenario_root::ScenarioRoot::default(),
    );
    let mut app = menu_input_app(
        fixture_game_with_recruit(),
        FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Status,
            ..default()
        },
    );
    app.insert_resource(inventory);
    // Row browsing and cancel leave the party unchanged.
    tap(&mut app, KeyCode::Tab);
    tap(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world().resource::<GameState>().party().row_of("aric"),
        Some(crate::scenario_party::PartyRow::Front)
    );
    tap(&mut app, KeyCode::Escape);
    tap(&mut app, KeyCode::Tab);
    assert_eq!(app.world().resource::<FieldMenuState>().selected, 0);
    tap(&mut app, KeyCode::ArrowRight);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(
        app.world().resource::<GameState>().party().row_of("aric"),
        Some(crate::scenario_party::PartyRow::Back)
    );

    tap(&mut app, KeyCode::Tab);
    tap(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .protagonist_sprite_variant(),
        None
    );
    tap(&mut app, KeyCode::Escape);
    tap(&mut app, KeyCode::Tab);
    tap(&mut app, KeyCode::Tab);
    assert_eq!(app.world().resource::<FieldMenuState>().sprite_choice, 0);
    tap(&mut app, KeyCode::ArrowLeft);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .protagonist_sprite_variant(),
        Some("traveler")
    );
    assert_eq!(
        app.world().resource::<FieldMenuState>().screen,
        FieldMenuScreen::Status
    );
    // Reopening starts on the saved variant. Selecting the default clears the override.
    tap(&mut app, KeyCode::Escape);
    tap(&mut app, KeyCode::Tab);
    tap(&mut app, KeyCode::Tab);
    assert_eq!(app.world().resource::<FieldMenuState>().sprite_choice, 2);
    tap(&mut app, KeyCode::ArrowRight);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .protagonist_sprite_variant(),
        None
    );
    tap(&mut app, KeyCode::ArrowRight);
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::KeyE);
    tap(&mut app, KeyCode::Tab);
    tap(&mut app, KeyCode::Tab);
    tap(&mut app, KeyCode::ArrowLeft);
    assert_eq!(app.world().resource::<FieldMenuState>().sprite_choice, 0);
    tap(&mut app, KeyCode::Enter);
    let game = app.world().resource::<GameState>();
    assert_eq!(game.controlled_member_id(), "elise");
    assert_eq!(game.protagonist_sprite_variant(), Some("classic"));
}

#[test]
fn items_arrows_walk_pouch_then_items_and_actions_return_to_the_same_item() {
    use FieldMenuMode::{Browse, ItemActions, ItemList};
    use FieldMenuScreen::{Items, Main};
    let mut game = fixture_game();
    for id in ["potion", "hi_potion"] {
        let _outcome = game.repository_mut().add_item(id, 2).unwrap();
        // The fixture save hides its potions; this pouch needs them listed.
        game.repository_mut().set_hidden(id, false);
    }
    let catalog = crate::field_menu_domain::tests::catalog();
    let stocked = inventory_ids(&game, &catalog, InventoryTab::ALL[0]).len();
    assert!(
        stocked >= 2,
        "the fixture pouch needs two items to move between"
    );
    let mut app = menu_input_app(
        game,
        FieldMenuState {
            open: true,
            screen: Items,
            ..default()
        },
    );
    let tab = |app: &App| app.world().resource::<FieldMenuState>().tab_index;

    // The pouch column takes Up/Down, which changes the tab.
    assert_eq!(tap(&mut app, KeyCode::ArrowDown).1, Browse);
    assert_eq!(tab(&app), 1);
    assert_eq!(tap(&mut app, KeyCode::ArrowUp).1, Browse);
    assert_eq!(tab(&app), 0);
    // Right enters the list; Up/Down then moves between items, not tabs.
    assert_eq!(tap(&mut app, KeyCode::ArrowRight), (Items, ItemList, 0, 0));
    assert_eq!(tap(&mut app, KeyCode::ArrowDown), (Items, ItemList, 0, 1));
    assert_eq!(tab(&app), 0);
    // Leaving the actions modal puts the cursor back on the item it was opened from.
    assert_eq!(tap(&mut app, KeyCode::Enter).1, ItemActions);
    assert_eq!(tap(&mut app, KeyCode::Escape), (Items, ItemList, 0, 1));
    assert_eq!(tap(&mut app, KeyCode::ArrowLeft), (Items, Browse, 0, 1));
    assert_eq!(tap(&mut app, KeyCode::Escape).0, Main);
}

#[test]
fn quit_confirmation_is_a_focused_desktop_exit_modal() {
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(FieldMenuState {
            open: true,
            selected: QUIT_COMMAND_INDEX,
            mode: FieldMenuMode::QuitConfirm,
            ..default()
        })
        .add_systems(Update, spawn_fixture_main_page);

    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&FieldMenuQuitModal>().iter(world).count(), 1);
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"QUIT GAME?"));
    assert!(labels.contains(&"Exit to desktop?"));
    assert!(labels.contains(&"ENTER / Y   CONFIRM      ESC / N   CANCEL"));
}

/// A Back press that closes an overlay is spent. Before the close latch, the same press
/// reached the world and popped the field menu, so cancelling any shop, inn, apothecary,
/// or dialogue left the player staring at the command deck.
#[test]
fn a_back_press_that_closes_dialogue_or_a_service_never_reaches_the_field_menu() {
    use crate::{
        action_input::ActionInputPlugin,
        scenario_balance::BalanceData,
        scenario_dialogue::DialogueShopKind,
        scenario_party::PartyCatalog,
        service_ui::{ServiceRequest, handle_service_input, reset_service_input_lock},
        world_interaction::{drive_dialogue_session, reset_interaction_input_lock},
    };

    for request in [
        None,
        Some(ServiceRequest::Inn),
        Some(ServiceRequest::Apothecary),
        Some(ServiceRequest::Shop(DialogueShopKind::Item)),
        Some(ServiceRequest::Shop(DialogueShopKind::Weapon)),
        Some(ServiceRequest::Shop(DialogueShopKind::Armor)),
        Some(ServiceRequest::Shop(DialogueShopKind::MagicCore)),
    ] {
        for modal_runs_first in [true, false] {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .init_resource::<ButtonInput<KeyCode>>()
                .add_plugins(ActionInputPlugin)
                .insert_resource(FieldMenuCatalog::default())
                .insert_resource(if request.is_none() {
                    WorldInteractionState::dialogue_open_for_tests()
                } else {
                    WorldInteractionState::default()
                })
                .init_resource::<Assets<PartyCatalog>>()
                .init_resource::<Assets<BalanceData>>()
                .init_resource::<EngineSettings>()
                .insert_resource(WorldTransition::idle_for_test())
                .insert_resource(fixture_game())
                .insert_resource(SaveStore::new(
                    std::env::temp_dir().join("rpg-s1-service-back-test-unused"),
                ))
                .insert_resource(SaveSlotCatalog::default())
                .init_resource::<ServiceUiState>()
                .init_resource::<FieldMenuState>()
                .add_message::<AppExit>()
                .add_message::<PlaySfx>()
                .add_message::<KeyboardInput>()
                .add_systems(
                    PreUpdate,
                    (reset_service_input_lock, reset_interaction_input_lock),
                );
            if modal_runs_first {
                app.add_systems(
                    Update,
                    (
                        drive_dialogue_session,
                        handle_service_input,
                        handle_field_menu_input,
                    )
                        .chain(),
                );
            } else {
                app.add_systems(
                    Update,
                    (
                        handle_field_menu_input,
                        handle_service_input,
                        drive_dialogue_session,
                    )
                        .chain(),
                );
            }
            if let Some(request) = request {
                app.world_mut()
                    .resource_mut::<ServiceUiState>()
                    .open(request);
            }
            app.update();
            let map = app.world().resource::<GameState>().map().clone();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Escape);
            app.update();
            assert!(
                !app.world().resource::<FieldMenuState>().open,
                "Escape opened the field menu after closing {request:?} (modal first: {modal_runs_first})"
            );
            assert!(
                app.world()
                    .resource::<WorldInteractionState>()
                    .session()
                    .is_none()
            );
            assert_eq!(app.world().resource::<GameState>().map(), &map);

            // Holding Escape for more frames cannot open the field menu.
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .clear();
            for _ in 0..3 {
                app.update();
                assert!(!app.world().resource::<FieldMenuState>().open);
            }
            assert!(!app.world().resource::<ServiceUiState>().input_locked());
            assert!(
                !app.world()
                    .resource::<WorldInteractionState>()
                    .input_locked()
            );

            // A separate press from the map can still open the menu normally.
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .release(KeyCode::Escape);
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Escape);
            app.update();
            assert!(app.world().resource::<FieldMenuState>().open);
        }
    }
}

/// The reported bug: casting Teleport showed the Ember Atlas but the destination list could
/// not be steered.
///
/// The Confirm that picked Teleport out of the spell list was still `just_pressed` when
/// `handle_transport_input` ran later in the same `Update`, so the atlas opened and was
/// immediately answered — landing in `TransportPhase::Confirm` on whichever destination
/// happened to be first, a phase that ignores the arrow keys entirely. Both orderings are
/// exercised because nothing between the two plugins declares one.
#[test]
fn the_confirm_that_casts_teleport_does_not_also_answer_the_atlas_it_opens() {
    use crate::{
        action_input::ActionInputPlugin,
        transport_domain::TransportDomain,
        transport_ui::{TransportPhase, TransportUiState, handle_transport_input},
    };

    for field_menu_runs_first in [true, false] {
        let mut game = fixture_game();
        game.flags_mut().set("aric_teleport_unlocked");
        let catalog = FieldMenuCatalog::atlas_warp_fixture();
        let teleport = learned_abilities(game.party().member("aric").unwrap(), &game, &catalog)
            .iter()
            .position(|ability| {
                matches!(
                    ability.kind,
                    AbilityKind::Utility(UtilityAbility::Warp { .. })
                )
            })
            .expect("aric knows Teleport once the flag is set");
        let domain: TransportDomain = TransportDomain::try_from_catalog(
            crate::scenario_yaml::from_str(include_str!(scenario_file!("data/transport.yaml")))
                .unwrap(),
        )
        .unwrap();

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<KeyCode>>()
            .add_plugins(ActionInputPlugin)
            .insert_resource(catalog)
            .insert_resource(domain)
            .insert_resource(WorldInteractionState::default())
            .init_resource::<EngineSettings>()
            .insert_resource(WorldTransition::idle_for_test())
            .insert_resource(game)
            .insert_resource(SaveStore::new(
                std::env::temp_dir().join("rpg-s1-atlas-open-test-unused"),
            ))
            .insert_resource(SaveSlotCatalog::default())
            .insert_resource(Time::<Real>::default())
            .init_resource::<TransportUiState>()
            .insert_resource(FieldMenuState {
                open: true,
                screen: FieldMenuScreen::Spells,
                mode: FieldMenuMode::SpellList,
                selected: teleport,
                ..default()
            })
            .add_message::<AppExit>()
            .add_message::<PlaySfx>()
            .add_message::<KeyboardInput>();
        if field_menu_runs_first {
            app.add_systems(
                Update,
                (handle_field_menu_input, handle_transport_input).chain(),
            );
        } else {
            app.add_systems(
                Update,
                (handle_transport_input, handle_field_menu_input).chain(),
            );
        }

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        app.update();

        let state = app.world().resource::<TransportUiState>();
        assert_eq!(
            state.phase,
            TransportPhase::Browse,
            "the atlas opened already answered (field menu first: {field_menu_runs_first})"
        );
        assert_eq!(state.selected, 0);
    }
}

#[test]
fn confirmed_field_menu_quit_emits_app_exit_without_discarding_the_session() {
    let mut app = App::new();
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(KeyCode::KeyY);
    app.insert_resource(keys)
        .insert_resource(ActionState::default())
        .insert_resource(FieldMenuCatalog::default())
        .insert_resource(WorldInteractionState::default())
        .init_resource::<EngineSettings>()
        .insert_resource(WorldTransition::default())
        .insert_resource(fixture_game())
        .insert_resource(SaveStore::new(
            std::env::temp_dir().join("rpg-s1-field-menu-quit-test-unused"),
        ))
        .insert_resource(SaveSlotCatalog::default())
        .insert_resource(Time::<Real>::default())
        .insert_resource(FieldMenuState {
            open: true,
            mode: FieldMenuMode::QuitConfirm,
            ..default()
        })
        .add_message::<AppExit>()
        .add_message::<PlaySfx>()
        .add_message::<KeyboardInput>()
        .add_systems(Update, handle_field_menu_input);

    let mut exit_cursor = app.world().resource::<Messages<AppExit>>().get_cursor();

    app.update();

    assert!(app.world().contains_resource::<GameState>());
    assert!(!app.world().resource::<FieldMenuState>().open);
    assert_eq!(
        exit_cursor
            .read(app.world().resource::<Messages<AppExit>>())
            .collect::<Vec<_>>(),
        [&AppExit::Success]
    );
}

/// Presses the menu key on the world with the given battle transition and reports whether the
/// field menu opened.
fn menu_key_opens_menu(battle: crate::world_encounter::BattleTransition) -> bool {
    let mut app = App::new();
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(KeyCode::KeyM);
    app.insert_resource(keys)
        .insert_resource(ActionState::default())
        .insert_resource(FieldMenuCatalog::default())
        .insert_resource(WorldInteractionState::default())
        .init_resource::<EngineSettings>()
        .insert_resource(WorldTransition::idle_for_test())
        .insert_resource(battle)
        .insert_resource(fixture_game())
        .insert_resource(SaveStore::new(
            std::env::temp_dir().join("rpg-s1-field-menu-battle-lock-test-unused"),
        ))
        .insert_resource(SaveSlotCatalog::default())
        .insert_resource(Time::<Real>::default())
        .init_resource::<ServiceUiState>()
        .init_resource::<FieldMenuState>()
        .add_message::<AppExit>()
        .add_message::<PlaySfx>()
        .add_message::<KeyboardInput>()
        .add_systems(Update, handle_field_menu_input);
    app.update();
    app.world().resource::<FieldMenuState>().open
}

#[test]
fn the_field_menu_stays_closed_while_a_battle_transition_runs() {
    use crate::world_encounter::BattleTransition;
    assert!(
        menu_key_opens_menu(BattleTransition::default()),
        "positive control: an idle transition lets the menu key open the menu"
    );
    assert!(
        !menu_key_opens_menu(BattleTransition::flashing_for_test()),
        "the menu key must not open the menu during a battle transition"
    );
}

/// A pouch holding one visible Leather Vest, which Aric can wear and Elise cannot.
fn game_with_pouched_vest() -> GameState {
    let mut game = fixture_game_with_recruit();
    let _outcome = game.repository_mut().add_item("leather_vest_f", 1).unwrap();
    game.repository_mut().set_hidden("leather_vest_f", false);
    game
}

fn equipment_tab_index() -> usize {
    InventoryTab::ALL
        .iter()
        .position(|tab| *tab == InventoryTab::Equipment)
        .expect("the pouch lists an equipment tab")
}

#[test]
fn the_equipment_pouch_lists_only_gear() {
    let game = game_with_pouched_vest();
    let catalog = crate::field_menu_domain::tests::catalog();
    let ids = inventory_ids(&game, &catalog, InventoryTab::Equipment);
    assert!(ids.contains(&"leather_vest_f"));
    assert!(
        ids.iter()
            .all(|id| crate::field_menu_domain::is_equipment(catalog.item(id).unwrap()))
    );
}

#[test]
fn equip_from_the_pouch_refuses_the_wrong_class_then_equips_the_chosen_member() {
    use FieldMenuMode::{ItemActions, ItemEquipTarget, ItemList};
    let game = game_with_pouched_vest();
    let catalog = crate::field_menu_domain::tests::catalog();
    let tab_index = equipment_tab_index();
    let vest = inventory_ids(&game, &catalog, InventoryTab::Equipment)
        .iter()
        .position(|id| *id == "leather_vest_f")
        .unwrap();
    let mut app = menu_input_app(
        game,
        FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Items,
            mode: ItemList,
            tab_index,
            selected: vest,
            ..default()
        },
    );
    let state = |app: &App| {
        let state = app.world().resource::<FieldMenuState>();
        (state.mode, state.selected, state.message.clone())
    };

    assert_eq!(tap(&mut app, KeyCode::Enter).1, ItemActions);
    // Gear swaps Use for Equip, and Equip opens on the first member who can wear it.
    assert_eq!(tap(&mut app, KeyCode::Enter).1, ItemEquipTarget);
    assert_eq!(state(&app).1, 0);

    tap(&mut app, KeyCode::ArrowDown);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(
        state(&app),
        (
            ItemEquipTarget,
            1,
            "Elise (Cleric) can't equip Leather Vest.".to_owned()
        )
    );

    // Escape steps back to the action list, not out of the item.
    assert_eq!(tap(&mut app, KeyCode::Escape).1, ItemActions);
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::Enter);
    let (mode, selected, message) = state(&app);
    assert_eq!((mode, selected), (ItemList, vest));
    assert!(
        message.ends_with("equipped Leather Vest; Light Armor returned to the pouch."),
        "{message}"
    );
    let game = app.world().resource::<GameState>();
    assert_eq!(
        game.party()
            .member("aric")
            .unwrap()
            .equipment()
            .get(EquipmentSlot::Body),
        Some("leather_vest_f")
    );
}

#[test]
fn the_equip_picker_shows_party_cards_and_previews_the_highlighted_member() {
    let labels_for = |selected| {
        let mut app = App::new();
        app.insert_resource(game_with_pouched_vest())
            .insert_resource(crate::field_menu_domain::tests::catalog())
            .insert_resource(FieldMenuState {
                open: true,
                screen: FieldMenuScreen::Items,
                mode: FieldMenuMode::ItemEquipTarget,
                tab_index: equipment_tab_index(),
                pending_id: Some("leather_vest_f".to_owned()),
                selected,
                ..default()
            })
            .add_systems(Update, spawn_fixture_items_page);
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world.query::<&ItemEquipMemberCard>().iter(world).count(),
            2,
            "one card per party member"
        );
        assert_eq!(
            world
                .query::<&SelectedItemEquipMemberCard>()
                .iter(world)
                .count(),
            1
        );
        world
            .query::<&Text>()
            .iter(world)
            .map(|text| text.0.clone())
            .collect::<Vec<_>>()
    };

    let aric = labels_for(0);
    assert!(aric.iter().any(|label| label == "STATUS CHANGE"));
    assert!(aric.iter().any(|label| label.contains("->")));
    assert!(aric.iter().any(|label| label == "ENTER  -  EQUIP"));

    let elise = labels_for(1);
    assert!(
        elise
            .iter()
            .any(|label| label == "Elise (Cleric) can't equip Leather Vest.")
    );
    assert!(!elise.iter().any(|label| label == "ENTER  -  EQUIP"));
}

#[test]
fn equipment_detail_names_who_can_equip_it() {
    let mut app = App::new();
    app.insert_resource(game_with_pouched_vest())
        .insert_resource(crate::field_menu_domain::tests::catalog())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Items,
            mode: FieldMenuMode::ItemActions,
            tab_index: equipment_tab_index(),
            pending_id: Some("leather_vest_f".to_owned()),
            ..default()
        })
        .add_systems(Update, spawn_fixture_items_page);
    app.update();
    let world = app.world_mut();
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "EQUIPPABLE BY"));
    assert!(labels.iter().any(|label| label == "CAN'T"));
    assert!(labels.iter().any(|label| label == "Equip"));
    assert!(!labels.iter().any(|label| label == "Use"));
}

#[test]
fn the_save_panel_keeps_its_rows_when_a_message_or_the_overwrite_modal_appears() {
    let save_nodes = |mode, message: &str| {
        let mut app = App::new();
        app.insert_resource(fixture_game())
            .insert_resource(SaveSlotCatalog::default())
            .insert_resource(FieldMenuState {
                open: true,
                screen: FieldMenuScreen::Save,
                mode,
                selected: 4,
                message: message.to_owned(),
                ..default()
            })
            .add_systems(Update, spawn_fixture_save_page);
        app.update();
        let world = app.world_mut();
        let overwrite = world
            .query::<(Entity, &SaveOverwriteModal)>()
            .iter(world)
            .map(|(entity, _)| entity)
            .next();
        // Count the main panel's nodes: everything outside the overwrite modal's overlay.
        let in_modal = |world: &World, mut entity: Entity| loop {
            if Some(entity) == overwrite {
                return true;
            }
            match world.get::<ChildOf>(entity) {
                Some(parent) => entity = parent.parent(),
                None => return false,
            }
        };
        let overlay = overwrite.map(|modal| {
            let mut entity = modal;
            while let Some(parent) = world.get::<ChildOf>(entity) {
                if world.get::<FieldMenuSavePage>(parent.parent()).is_some() {
                    break;
                }
                entity = parent.parent();
            }
            entity
        });
        let entities = world
            .query_filtered::<Entity, With<Node>>()
            .iter(world)
            .collect::<Vec<_>>();
        entities
            .into_iter()
            .filter(|entity| !in_modal(world, *entity))
            .filter(|entity| {
                overlay.is_none_or(|overlay| {
                    let mut current = *entity;
                    loop {
                        if current == overlay {
                            return false;
                        }
                        match world.get::<ChildOf>(current) {
                            Some(parent) => current = parent.parent(),
                            None => return true,
                        }
                    }
                })
            })
            .count()
    };

    let idle = save_nodes(FieldMenuMode::Browse, "");
    assert_eq!(save_nodes(FieldMenuMode::Browse, "Slot 04 saved."), idle);
    assert_eq!(
        save_nodes(FieldMenuMode::SaveConfirm, "Overwrite Slot 04?"),
        idle,
        "opening the overwrite modal must not add or drop a row in the panel behind it"
    );
}

#[test]
fn the_full_pouch_lists_only_stacks_at_ninety_percent_of_the_cap() {
    let mut game = game_with_pouched_vest();
    let catalog = crate::field_menu_domain::tests::catalog();
    let cap = game.repository().item_quantity_cap();
    assert!(inventory_ids(&game, &catalog, InventoryTab::Full).is_empty());

    let _ = game
        .repository_mut()
        .add_item("leather_vest_f", cap - 1)
        .unwrap();
    assert_eq!(
        inventory_ids(&game, &catalog, InventoryTab::Full),
        vec!["leather_vest_f"]
    );
    assert!(inventory_ids(&game, &catalog, InventoryTab::Equipment).contains(&"leather_vest_f"));
}

/// Records which watched resources were marked changed on each update, from a system that runs
/// after the menu's own, so every earlier write in the frame is visible to it.
#[derive(Resource, Default)]
struct ChangedLog(Vec<&'static str>);

fn log_changed_resources(
    state: Res<FieldMenuState>,
    game: Res<GameState>,
    catalog: Res<FieldMenuCatalog>,
    saves: Res<SaveSlotCatalog>,
    transition: Res<WorldTransition>,
    mut log: ResMut<ChangedLog>,
) {
    if state.is_changed() {
        log.0.push("FieldMenuState");
    }
    if game.is_changed() {
        log.0.push("GameState");
    }
    if catalog.is_changed() {
        log.0.push("FieldMenuCatalog");
    }
    if saves.is_changed() {
        log.0.push("SaveSlotCatalog");
    }
    if transition.is_changed() {
        log.0.push("WorldTransition");
    }
}

/// Every page rebuilds when the menu state, the catalog or the game is marked changed, so an
/// open menu that nobody touches must not mark any of them.
#[test]
fn an_idle_open_menu_marks_no_resource_changed() {
    use FieldMenuScreen::{
        Battle, Equipment, Items, Main, Quests, Recipes, Save, Settings, Spells, Status,
    };
    for screen in [
        Main, Status, Items, Equipment, Spells, Quests, Recipes, Battle, Settings, Save,
    ] {
        let mut app = menu_input_app(
            fixture_game_with_recruit(),
            FieldMenuState {
                open: true,
                screen,
                ..default()
            },
        );
        app.init_resource::<ChangedLog>()
            .add_systems(Update, log_changed_resources.after(handle_field_menu_input));
        // The first frames legitimately see the resources as newly added.
        for _ in 0..3 {
            app.update();
        }
        app.world_mut().resource_mut::<ChangedLog>().0.clear();
        for _ in 0..5 {
            app.update();
        }
        let log = &app.world().resource::<ChangedLog>().0;
        assert!(
            log.is_empty(),
            "{screen:?}: idle frames marked changed: {log:?}"
        );
        // The probe itself must see a real change: a key press moves the cursor or the screen.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowDown);
        app.update();
        assert!(
            !app.world().resource::<ChangedLog>().0.is_empty(),
            "{screen:?}: the probe missed a key press"
        );
    }
}

#[test]
fn field_menu_footers_match_the_shipped_text_under_default_bindings() {
    let bindings = crate::input_bindings::InputBindings::default();
    let status = |status_page| FieldMenuState {
        status_page,
        ..default()
    };
    assert_eq!(
        super::status::status_hint(&status(StatusPage::Roster), &bindings),
        "Q/E  CHARACTER    LEFT/RIGHT  SELECT    TAB / ENTER  POSITION    ESC  BACK"
    );
    assert_eq!(
        equipment_hint(FieldMenuMode::EquipmentPicker, &bindings),
        "UP/DOWN   PREVIEW ITEM      RIGHT / ENTER   EQUIP BUTTON      LEFT / ESC   EQUIPPED"
    );
    assert_eq!(
        items_page_hint(FieldMenuMode::Browse, &bindings),
        "UP/DOWN   POUCH      RIGHT / ENTER   ITEMS      H   SHOW/HIDE      ESC   BACK"
    );
    assert_eq!(
        spells_page_hint(FieldMenuMode::SpellList, &bindings),
        "ARROWS   SELECT SPELL      ENTER   CAST WHEN READY      F   FAVORITE      R   MANAGE FAVORITES      LEFT EDGE / ESC   CASTER"
    );
    assert_eq!(
        battle_page_hint(false, FieldMenuMode::BattleLog, false, &bindings),
        "UP/DOWN   SCROLL      LEFT/RIGHT   PAGE      ESC   BACK"
    );
    assert_eq!(
        main_page_hint(true, &bindings),
        "ARROWS   SELECT      ENTER   CONFIRM      T   EMBER ATLAS      M / ESC   CLOSE"
    );
    assert_eq!(
        render_hint(
            &FieldMenuState {
                screen: FieldMenuScreen::Items,
                mode: FieldMenuMode::ItemList,
                ..default()
            },
            &bindings
        ),
        "UP/DOWN item  ENTER actions  H show/hide  LEFT/ESC pouch"
    );
}

#[test]
fn field_menu_footers_follow_a_rebound_confirm() {
    use crate::input_bindings::{AppAction, BindingTarget, InputBindings};

    let mut bindings = InputBindings::default();
    bindings
        .set_keys(BindingTarget::Menu(AppAction::Confirm), vec![KeyCode::KeyG])
        .expect("a nonempty row");
    let fallback = |screen, mode| {
        render_hint(
            &FieldMenuState {
                screen,
                mode,
                ..default()
            },
            &bindings,
        )
    };
    let hints = [
        super::status::status_hint(&FieldMenuState::default(), &bindings),
        equipment_hint(FieldMenuMode::EquipmentSlots, &bindings),
        items_page_hint(FieldMenuMode::ItemList, &bindings),
        spells_page_hint(FieldMenuMode::Browse, &bindings),
        battle_page_hint(false, FieldMenuMode::Browse, false, &bindings),
        main_page_hint(false, &bindings),
        fallback(FieldMenuScreen::Main, FieldMenuMode::Browse),
        fallback(FieldMenuScreen::Save, FieldMenuMode::SaveConfirm),
    ];
    for hint in &hints {
        assert!(!hint.contains("ENTER"), "{hint}");
        assert!(hint.contains('G'), "{hint}");
    }
    assert_eq!(
        items_page_hint(FieldMenuMode::ItemList, &bindings),
        "UP/DOWN   BROWSE      G   ACTIONS      H   SHOW/HIDE      LEFT / ESC   POUCH"
    );
    assert_eq!(
        fallback(FieldMenuScreen::Main, FieldMenuMode::Browse),
        "UP/DOWN choose  G open  M/ESC close"
    );
}

#[test]
fn the_items_detail_prompt_follows_a_rebound_confirm() {
    use crate::input_bindings::{AppAction, BindingTarget, InputBindings};

    let mut bindings = InputBindings::default();
    bindings
        .set_keys(BindingTarget::Menu(AppAction::Confirm), vec![KeyCode::KeyG])
        .expect("a nonempty row");
    let mut app = App::new();
    app.insert_resource(game_with_pouched_vest())
        .insert_resource(crate::field_menu_domain::tests::catalog())
        .insert_resource(FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Items,
            mode: FieldMenuMode::ItemList,
            ..default()
        })
        .add_systems(
            Update,
            move |mut commands: Commands,
                  state: Res<FieldMenuState>,
                  game: Res<GameState>,
                  catalog: Res<FieldMenuCatalog>| {
                commands.spawn(Node::default()).with_children(|parent| {
                    spawn_items_page(
                        parent,
                        &Handle::<Font>::default(),
                        &state,
                        &game,
                        &catalog,
                        &StatusPortraitAssets::default(),
                        &bindings,
                    );
                });
            },
        );
    app.update();
    let world = app.world_mut();
    let labels = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect::<Vec<_>>();
    assert!(labels.iter().any(|label| label == "G  -  ACTIONS"));
    assert!(labels.iter().all(|label| !label.contains("ENTER")));
}

/// Every `Text` the page system spawns for `screen`.
fn footer_texts(
    screen: FieldMenuScreen,
    system: impl System<In = (), Out = ()> + 'static,
) -> Vec<String> {
    let mut app = App::new();
    app.insert_resource(fixture_game())
        .insert_resource(crate::field_menu_domain::tests::catalog_with_quests())
        .insert_resource(FieldMenuState {
            open: true,
            screen,
            ..default()
        })
        .add_systems(Update, system);
    app.update();
    let world = app.world_mut();
    world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect()
}

fn quests_recipes_settings_footers(
    bindings: &crate::input_bindings::InputBindings,
) -> [Vec<String>; 3] {
    let quests = {
        let bindings = bindings.clone();
        footer_texts(
            FieldMenuScreen::Quests,
            IntoSystem::into_system(
                move |mut commands: Commands,
                      state: Res<FieldMenuState>,
                      game: Res<GameState>,
                      catalog: Res<FieldMenuCatalog>| {
                    commands.spawn(Node::default()).with_children(|parent| {
                        spawn_quests_page(
                            parent,
                            &Handle::<Font>::default(),
                            &state,
                            &game,
                            &catalog,
                            None,
                            &bindings,
                        );
                    });
                },
            ),
        )
    };
    let recipes = {
        let bindings = bindings.clone();
        footer_texts(
            FieldMenuScreen::Recipes,
            IntoSystem::into_system(
                move |mut commands: Commands,
                      state: Res<FieldMenuState>,
                      game: Res<GameState>,
                      catalog: Res<FieldMenuCatalog>| {
                    commands.spawn(Node::default()).with_children(|parent| {
                        spawn_recipes_page(
                            parent,
                            &Handle::<Font>::default(),
                            &state,
                            &game,
                            &catalog,
                            &bindings,
                        );
                    });
                },
            ),
        )
    };
    let settings = {
        let options = PlayerOptions {
            bindings: bindings.clone(),
            ..default()
        };
        footer_texts(
            FieldMenuScreen::Settings,
            IntoSystem::into_system(move |mut commands: Commands, state: Res<FieldMenuState>| {
                commands.spawn(Node::default()).with_children(|parent| {
                    spawn_settings_page(parent, &Handle::<Font>::default(), &state, &options);
                });
            }),
        )
    };
    [quests, recipes, settings]
}

#[test]
fn quest_recipe_and_settings_footers_match_the_shipped_text_under_default_bindings() {
    let [quests, recipes, settings] =
        quests_recipes_settings_footers(&crate::input_bindings::InputBindings::default());
    assert!(
        quests
            .iter()
            .any(|t| t == "UP/DOWN   SELECT QUEST      ESC   BACK      M   CLOSE")
    );
    assert!(
        recipes
            .iter()
            .any(|t| t == "UP/DOWN   SELECT RECIPE      ESC   BACK      M   CLOSE")
    );
    assert!(settings.iter().any(|t| t
        == "UP/DOWN   SELECT      ENTER / SPACE   TOGGLE      LEFT/RIGHT   LIST / OPTIONS      ESC   BACK"));
}

#[test]
fn quest_recipe_and_settings_footers_follow_rebound_keys() {
    use crate::input_bindings::{AppAction, BindingTarget, InputBindings};

    let mut bindings = InputBindings::default();
    bindings
        .set_keys(BindingTarget::Menu(AppAction::Back), vec![KeyCode::KeyB])
        .expect("a nonempty row");
    bindings
        .set_keys(BindingTarget::Menu(AppAction::Confirm), vec![KeyCode::KeyG])
        .expect("a nonempty row");
    let [quests, recipes, settings] = quests_recipes_settings_footers(&bindings);
    assert!(
        quests
            .iter()
            .any(|t| t == "UP/DOWN   SELECT QUEST      B   BACK      M   CLOSE")
    );
    assert!(
        recipes
            .iter()
            .any(|t| t == "UP/DOWN   SELECT RECIPE      B   BACK      M   CLOSE")
    );
    assert!(
        settings.iter().any(|t| t
            == "UP/DOWN   SELECT      G   TOGGLE      LEFT/RIGHT   LIST / OPTIONS      B   BACK")
    );
}

#[test]
fn main_commands_pulse_only_while_the_list_has_input() {
    let mut state = FieldMenuState::default();
    assert!(!main_commands_focused(&state), "closed menu");
    state.open(FieldMenuScreen::Main);
    assert!(main_commands_focused(&state));
    state.mode = FieldMenuMode::QuitConfirm;
    assert!(!main_commands_focused(&state), "modal on top");
    state.mode = FieldMenuMode::Browse;
    state.screen = FieldMenuScreen::Items;
    assert!(!main_commands_focused(&state), "sub-screen");
}

#[test]
fn items_panels_pulse_only_where_the_input_is() {
    let mut state = FieldMenuState::default();
    assert_eq!(items_panel_focused(&state), None, "closed menu");
    state.open(FieldMenuScreen::Items);
    for (mode, want) in [
        (FieldMenuMode::Browse, Some(ItemsPanel::Pouch)),
        (FieldMenuMode::ItemList, Some(ItemsPanel::List)),
        (FieldMenuMode::ItemActions, Some(ItemsPanel::Actions)),
        (FieldMenuMode::ItemTarget, Some(ItemsPanel::Target)),
        (FieldMenuMode::ItemEquipTarget, Some(ItemsPanel::Target)),
        (FieldMenuMode::ItemTags, Some(ItemsPanel::Overlay)),
        (FieldMenuMode::ItemNewTag, Some(ItemsPanel::Overlay)),
        (FieldMenuMode::ItemManage, Some(ItemsPanel::Overlay)),
        (FieldMenuMode::DiscardQuantity, Some(ItemsPanel::Overlay)),
        (FieldMenuMode::ItemAoeConfirm, Some(ItemsPanel::Overlay)),
    ] {
        state.mode = mode;
        assert_eq!(items_panel_focused(&state), want, "{mode:?}");
    }
    state.mode = FieldMenuMode::Browse;
    state.screen = FieldMenuScreen::Main;
    assert_eq!(items_panel_focused(&state), None, "other screen");
}

#[test]
fn battle_panels_pulse_only_where_the_input_is() {
    let mut state = FieldMenuState::default();
    assert_eq!(page_panel_focused(&state), None, "closed menu");
    state.open(FieldMenuScreen::Battle);
    for (mode, want) in [
        (FieldMenuMode::Browse, Some(PagePanel::BattleParty)),
        (
            FieldMenuMode::BattleTacticPicker,
            Some(PagePanel::BattleOrders),
        ),
        (FieldMenuMode::BattleLog, Some(PagePanel::BattleLog)),
        (FieldMenuMode::SaveConfirm, None),
    ] {
        state.mode = mode;
        assert_eq!(page_panel_focused(&state), want, "{mode:?}");
    }
    state.mode = FieldMenuMode::Browse;
    state.screen = FieldMenuScreen::Status;
    assert_eq!(page_panel_focused(&state), None, "other screen");
}

#[test]
fn settings_panels_pulse_only_where_the_input_is() {
    let mut state = FieldMenuState::default();
    assert_eq!(page_panel_focused(&state), None, "closed menu");
    state.open(FieldMenuScreen::Settings);
    assert_eq!(page_panel_focused(&state), Some(PagePanel::SettingsCards));
    state.settings_sub = Some(1);
    assert_eq!(page_panel_focused(&state), Some(PagePanel::SettingsOptions));
    state.mode = FieldMenuMode::QuitConfirm;
    assert_eq!(page_panel_focused(&state), None, "modal mode");
    state.mode = FieldMenuMode::Browse;
    state.screen = FieldMenuScreen::Status;
    assert_eq!(page_panel_focused(&state), None, "other screen");
}

#[test]
fn save_and_main_modals_pulse_only_where_the_input_is() {
    let mut state = FieldMenuState::default();
    assert_eq!(page_panel_focused(&state), None, "closed menu");
    state.open(FieldMenuScreen::Save);
    assert_eq!(page_panel_focused(&state), Some(PagePanel::SaveSlots));
    state.mode = FieldMenuMode::SaveConfirm;
    assert_eq!(page_panel_focused(&state), Some(PagePanel::SaveOverwrite));
    state.mode = FieldMenuMode::ItemList;
    assert_eq!(page_panel_focused(&state), None, "foreign mode");
    state.open(FieldMenuScreen::Main);
    assert_eq!(
        page_panel_focused(&state),
        None,
        "main list has its own frame"
    );
    state.mode = FieldMenuMode::QuitConfirm;
    assert_eq!(page_panel_focused(&state), Some(PagePanel::QuitConfirm));
    state.mode = FieldMenuMode::CharacterSwitch;
    assert_eq!(page_panel_focused(&state), Some(PagePanel::CharacterSwitch));
    state.screen = FieldMenuScreen::Items;
    assert_eq!(page_panel_focused(&state), None, "other screen");
}

#[test]
fn quest_and_recipe_lists_pulse_only_where_the_input_is() {
    let mut state = FieldMenuState::default();
    assert_eq!(page_panel_focused(&state), None, "closed menu");
    state.open(FieldMenuScreen::Quests);
    assert_eq!(page_panel_focused(&state), Some(PagePanel::QuestList));
    state.open(FieldMenuScreen::Recipes);
    assert_eq!(page_panel_focused(&state), Some(PagePanel::RecipeList));
    state.mode = FieldMenuMode::ItemTags;
    assert_eq!(page_panel_focused(&state), None, "foreign mode");
    state.mode = FieldMenuMode::Browse;
    state.screen = FieldMenuScreen::Spells;
    assert_eq!(page_panel_focused(&state), None, "other screen");
}

#[test]
fn spells_panels_pulse_only_where_the_input_is() {
    let mut state = FieldMenuState::default();
    assert_eq!(spells_panel_focused(&state), None, "closed menu");
    state.open(FieldMenuScreen::Spells);
    for (mode, want) in [
        (FieldMenuMode::Browse, Some(SpellsPanel::Caster)),
        (FieldMenuMode::SpellList, Some(SpellsPanel::Spellbook)),
        (FieldMenuMode::SpellTarget, Some(SpellsPanel::Target)),
        (FieldMenuMode::QuitConfirm, None),
    ] {
        state.mode = mode;
        assert_eq!(spells_panel_focused(&state), want, "{mode:?}");
    }
    state.mode = FieldMenuMode::Browse;
    state.screen = FieldMenuScreen::Main;
    assert_eq!(spells_panel_focused(&state), None, "other screen");
}

#[test]
fn equipment_panels_pulse_only_where_the_input_is() {
    let mut state = FieldMenuState::default();
    assert_eq!(equipment_panel_focused(&state), None, "closed menu");
    state.open(FieldMenuScreen::Equipment);
    for (mode, want) in [
        (FieldMenuMode::Browse, Some(EquipmentPanel::Party)),
        (FieldMenuMode::EquipmentSlots, Some(EquipmentPanel::Slots)),
        (
            FieldMenuMode::EquipmentPicker,
            Some(EquipmentPanel::Inventory),
        ),
        (
            FieldMenuMode::EquipmentConfirm,
            Some(EquipmentPanel::Compare),
        ),
        (FieldMenuMode::QuitConfirm, None),
    ] {
        state.mode = mode;
        assert_eq!(equipment_panel_focused(&state), want, "{mode:?}");
    }
    state.mode = FieldMenuMode::Browse;
    state.screen = FieldMenuScreen::Main;
    assert_eq!(equipment_panel_focused(&state), None, "other screen");
}

#[test]
fn status_panels_pulse_only_where_the_input_is() {
    let mut state = FieldMenuState::default();
    assert_eq!(status_panel_focused(&state), None, "closed menu");
    state.open(FieldMenuScreen::Status);
    for (page, want) in [
        (StatusPage::Roster, StatusPanel::Roster),
        (StatusPage::Position, StatusPanel::Position),
        (StatusPage::Sprite, StatusPanel::Sprite),
    ] {
        state.status_page = page;
        assert_eq!(status_panel_focused(&state), Some(want), "{page:?}");
    }
    state.mode = FieldMenuMode::QuitConfirm;
    assert_eq!(status_panel_focused(&state), None, "modal");
    state.mode = FieldMenuMode::Browse;
    state.screen = FieldMenuScreen::Main;
    assert_eq!(status_panel_focused(&state), None, "other screen");
}

#[test]
fn spellbook_favorites_replace_move_cancel_and_remove_without_casting() {
    let mut game = fixture_game_with_recruit();
    let catalog = FieldMenuCatalog::production_class_fixture();
    let member = game.party_mut().member_mut("elise").unwrap();
    let _ = member.rebuild_to_level(
        45,
        catalog.class("cleric").unwrap(),
        &fixture_balance().progression,
    );
    let member = game.party().member("elise").unwrap();
    let mana = member.mana();
    let abilities = learned_abilities(member, &game, &catalog);
    let indices: Vec<_> = abilities
        .iter()
        .enumerate()
        .filter(|(_, a)| crate::battle::battle_ability(a))
        .map(|(i, _)| i)
        .take(8)
        .collect();
    assert_eq!(indices.len(), 8);
    let mut app = menu_input_app(
        game,
        FieldMenuState {
            open: true,
            screen: FieldMenuScreen::Spells,
            mode: FieldMenuMode::SpellList,
            member_index: 1,
            ..default()
        },
    );
    app.insert_resource(catalog);
    for &index in &indices {
        app.world_mut().resource_mut::<FieldMenuState>().selected = index;
        tap(&mut app, KeyCode::KeyF);
    }
    assert!(
        app.world()
            .resource::<FieldMenuState>()
            .favorite_editor
            .unwrap()
            .replacing
    );
    let favorites = |app: &App| {
        app.world()
            .resource::<GameState>()
            .party()
            .member("elise")
            .unwrap()
            .favorites
            .clone()
    };
    let original = favorites(&app);
    assert_eq!(original.len(), 7);
    tap(&mut app, KeyCode::Escape);
    assert_eq!(favorites(&app), original);
    tap(&mut app, KeyCode::KeyF);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(favorites(&app)[0], abilities[indices[7]].id);
    tap(&mut app, KeyCode::KeyR);
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::ArrowDown);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(favorites(&app)[1], abilities[indices[7]].id);
    tap(&mut app, KeyCode::KeyF);
    assert_eq!(favorites(&app), original[1..]);
    assert_eq!(tap(&mut app, KeyCode::Escape).1, FieldMenuMode::SpellList);
    let party = app.world().resource::<GameState>().party();
    assert!(party.member("aric").unwrap().favorites.is_empty());
    assert_eq!(party.member("elise").unwrap().mana(), mana);
}
