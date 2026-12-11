use super::*;
use crate::item_images::{ITEM_IMAGE_SIZE, ItemIcon, spawn_item_icon, spawn_item_image};

/// Scenario-relative artwork attached after the page's nodes have been spawned.
#[derive(Component)]
pub(in crate::field_menu) struct ItemsMenuIcon {
    path: &'static str,
    opacity: f32,
}

pub(in crate::field_menu) fn resolve_items_menu_icons(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    root: Res<ScenarioRoot>,
    icons: Query<(Entity, &ItemsMenuIcon), Without<ImageNode>>,
) {
    for (entity, icon) in &icons {
        if let Some(image) = load_status_image(&asset_server, &root, icon.path) {
            commands.entity(entity).insert(ImageNode {
                color: Color::WHITE.with_alpha(icon.opacity),
                ..ImageNode::new(image)
            });
        }
    }
}

pub(in crate::field_menu) fn spawn_items_menu_icon(
    parent: &mut ChildSpawnerCommands<'_>,
    path: &'static str,
    size: f32,
    gap: f32,
) {
    spawn_items_menu_icon_with_opacity(parent, path, size, gap, 1.0);
}

pub(in crate::field_menu) fn spawn_items_menu_icon_with_opacity(
    parent: &mut ChildSpawnerCommands<'_>,
    path: &'static str,
    size: f32,
    gap: f32,
    opacity: f32,
) {
    parent.spawn((
        ItemsMenuIcon { path, opacity },
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.0,
            margin: UiRect::right(px(gap)),
            ..default()
        },
        Name::new(format!("Items menu icon: {path}")),
    ));
}

fn pouch_icon_path(tab: InventoryTab) -> &'static str {
    match tab {
        InventoryTab::All | InventoryTab::New | InventoryTab::Full => {
            "media/images/icons/menu/items.png"
        }
        InventoryTab::Recovery => "media/images/icons/categories/consumable.png",
        InventoryTab::Status => "media/images/icons/menu/status.png",
        InventoryTab::Battle => "media/images/icons/slots/weapon.png",
        InventoryTab::Equipment => "media/images/icons/menu/equipment.png",
        InventoryTab::Material => "media/images/icons/categories/material.png",
        InventoryTab::Core => "media/images/icons/categories/magic_core.png",
        InventoryTab::Key => "media/images/icons/categories/key.png",
    }
}

fn item_category_icon_path(item: &ItemDefinition) -> &'static str {
    match item {
        ItemDefinition::Consumable(_) => "media/images/icons/categories/consumable.png",
        ItemDefinition::Material(_) => "media/images/icons/categories/material.png",
        ItemDefinition::Key(_) => "media/images/icons/categories/key.png",
        ItemDefinition::MagicCore(_) => "media/images/icons/categories/magic_core.png",
        ItemDefinition::Weapon(_) => "media/images/icons/slots/weapon.png",
        ItemDefinition::Shield(_) => "media/images/icons/slots/shield.png",
        ItemDefinition::Helmet(_) => "media/images/icons/slots/helmet.png",
        ItemDefinition::Body(_) => "media/images/icons/slots/body.png",
        ItemDefinition::Accessory(_) => "media/images/icons/slots/accessory.png",
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "the items page coordinates the shared menu root and live inventory catalog"
)]
pub(in crate::field_menu) fn sync_items_page(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    root: Res<ScenarioRoot>,
    inventory: Res<ScenarioInventory>,
    state: Res<FieldMenuState>,
    catalog: Res<FieldMenuCatalog>,
    game: Option<Res<GameState>>,
    options: Option<Res<PlayerOptions>>,
    menu_roots: Query<Entity, With<FieldMenuRoot>>,
    pages: Query<Entity, With<FieldMenuItemsPage>>,
) {
    let PageSync::Rebuild(PageRebuild { menu_root, font }) = begin_page_sync::<FieldMenuItemsPage>(
        &mut commands,
        state.open
            && state.screen == FieldMenuScreen::Items
            && catalog.status() == CatalogStatus::Ready
            && game.is_some(),
        state.is_changed()
            || catalog.is_changed()
            || game.as_ref().is_some_and(|game| game.is_changed())
            || options.as_ref().is_some_and(|options| options.is_changed()),
        &menu_roots,
        &pages,
        &asset_server,
        &root,
        &inventory,
    ) else {
        return;
    };
    let Some(game) = game else {
        return;
    };
    let portraits = StatusPortraitAssets::load(&asset_server, &root, &game);
    commands.entity(menu_root).with_children(|parent| {
        let default = PlayerOptions::default();
        let options = options.as_deref().unwrap_or(&default);
        spawn_items_page(
            parent,
            &font,
            &state,
            &game,
            &catalog,
            &portraits,
            &options.bindings,
        );
    });
}

pub(in crate::field_menu) fn spawn_items_page(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    portraits: &StatusPortraitAssets,
    bindings: &InputBindings,
) {
    let tab = InventoryTab::ALL[state.tab_index];
    let ids = inventory_ids(game, catalog, tab);
    let list_index = selected_inventory_index(state, &ids);

    parent
        .spawn((
            Node {
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                row_gap: px(14),
                ..default()
            },
            FieldMenuItemsPage,
            Name::new("Items page"),
        ))
        .with_children(|page| {
            spawn_items_header(page, font, tab, game.repository().gp());
            page.spawn(Node {
                width: percent(100),
                flex_grow: 1.0,
                flex_basis: px(0),
                min_height: px(0),
                flex_direction: FlexDirection::Row,
                column_gap: px(ITEMS_COLUMN_GAP),
                ..default()
            })
            .with_children(|columns| {
                // Browse is the pouch column; every other mode belongs to the item list or a
                // modal opened from it.
                let pouch_focused = state.mode == FieldMenuMode::Browse;
                spawn_pouch_column(columns, font, state, game, catalog, pouch_focused);
                spawn_item_list_column(
                    columns,
                    font,
                    state,
                    game,
                    catalog,
                    &ids,
                    list_index,
                    !pouch_focused,
                    bindings,
                );
                // Detail describes the list cursor, which does not exist until the list has
                // focus; hold the column's width so the other columns stay put.
                if pouch_focused {
                    columns.spawn(Node {
                        width: px(ITEMS_DETAIL_WIDTH),
                        ..default()
                    });
                } else if state.mode == FieldMenuMode::ItemEquipTarget {
                    spawn_item_equip_preview_column(columns, font, state, game, catalog, bindings);
                } else {
                    spawn_item_detail_column(
                        columns, font, state, game, catalog, &ids, list_index, bindings,
                    );
                }
            });

            let hint = items_page_hint(state.mode, bindings);
            spawn_status_text(page, hint, font, 15.0, status_muted());
            if !state.message.is_empty() {
                spawn_items_message(page, font, &state.message);
            }
            spawn_item_modal(page, font, state, game, catalog, portraits, bindings);
        });
}

/// The Items-page panel that currently has Up/Down/Confirm, if any of the four pulsing ones.
pub(in crate::field_menu) fn items_panel_focused(state: &FieldMenuState) -> Option<ItemsPanel> {
    if !state.open || state.screen != FieldMenuScreen::Items {
        return None;
    }
    match state.mode {
        FieldMenuMode::Browse => Some(ItemsPanel::Pouch),
        FieldMenuMode::ItemList => Some(ItemsPanel::List),
        FieldMenuMode::ItemActions => Some(ItemsPanel::Actions),
        FieldMenuMode::ItemTarget | FieldMenuMode::ItemEquipTarget => Some(ItemsPanel::Target),
        FieldMenuMode::ItemTags
        | FieldMenuMode::ItemNewTag
        | FieldMenuMode::ItemManage
        | FieldMenuMode::DiscardQuantity
        | FieldMenuMode::ItemAoeConfirm => Some(ItemsPanel::Overlay),
        _ => None,
    }
}

/// Pulses the focused Items panel's frame gold and rests the others at the plain border.
pub(in crate::field_menu) fn pulse_items_panel_frames(
    state: Res<FieldMenuState>,
    time: Res<Time>,
    tags: Query<(&ItemsPanelTag, &ChildOf)>,
    mut frames: Query<(&mut BorderColor, Option<&mut Outline>), Without<ItemsPanelTag>>,
) {
    let focused = items_panel_focused(&state);
    let pulse = crate::menu_chrome::pulsing_border(time.elapsed_secs(), status_border());
    for (tag, parent) in &tags {
        let Ok((mut border, outline)) = frames.get_mut(parent.parent()) else {
            continue;
        };
        let on = focused == Some(tag.0);
        border.set_all(if on { pulse } else { status_border() });
        if let Some(mut outline) = outline {
            outline.color = if on { pulse } else { Color::NONE };
        }
    }
}

/// The items page footer. Left and Right are read as raw arrow keys by the item screens, so they
/// stay fixed; `H`, `I` and typing are raw too.
pub(in crate::field_menu) fn items_page_hint(
    mode: FieldMenuMode,
    bindings: &InputBindings,
) -> String {
    use HintKey::Fixed;

    let segments: &[HintSegment<'_>] = match mode {
        FieldMenuMode::Browse => &[
            (&[UP_DOWN], "POUCH"),
            (&[RIGHT, CONFIRM], "ITEMS"),
            (&[Fixed("H")], "SHOW/HIDE"),
            (&[BACK], "BACK"),
        ],
        FieldMenuMode::ItemList => &[
            (&[UP_DOWN], "BROWSE"),
            (&[CONFIRM], "ACTIONS"),
            (&[Fixed("H")], "SHOW/HIDE"),
            (&[LEFT, BACK], "POUCH"),
        ],
        FieldMenuMode::ItemNewTag => &[
            (&[Fixed("TYPE")], "a-z 0-9 _"),
            (&[CONFIRM], "ADD"),
            (&[BACK], "BACK"),
        ],
        _ => &[
            (&[UP_DOWN], "CHOOSE"),
            (&[CONFIRM], "CONFIRM"),
            (&[BACK], "CANCEL"),
            (&[Fixed("I")], "CLOSE"),
        ],
    };
    menu_hint(bindings, &FIELD_MENU_HINTS, segments)
}

pub(in crate::field_menu) fn spawn_items_header(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    tab: InventoryTab,
    gp: u32,
) {
    parent
        .spawn(Node {
            width: percent(100),
            height: px(64),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|header| {
            spawn_items_menu_icon(header, "media/images/icons/menu/items.png", 46.0, 15.0);
            header
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    ..default()
                })
                .with_children(|title| {
                    spawn_status_text(title, "ITEMS", font, 31.0, status_ink());
                    spawn_status_text(
                        title,
                        format!("{} POUCH", tab.label().to_uppercase()),
                        font,
                        14.0,
                        status_muted(),
                    );
                });
            spawn_items_menu_icon(header, "media/images/icons/stats/gold.png", 24.0, 7.0);
            spawn_status_text(header, format!("GP  {gp}"), font, 18.0, status_gold());
        });
}

pub(in crate::field_menu) fn spawn_pouch_column(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    focused: bool,
) {
    spawn_focus_panel(
        parent,
        Node {
            width: px(ITEMS_POUCH_WIDTH),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            row_gap: px(7),
            padding: UiRect::all(px(14)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        "POUCH",
        font,
        focused,
        |panel| {
            panel.spawn(ItemsPanelTag(ItemsPanel::Pouch));
            for (index, tab) in InventoryTab::ALL.into_iter().enumerate() {
                let selected = index == state.tab_index;
                let count = inventory_ids(game, catalog, tab).len();
                panel
                    .spawn((
                        Node {
                            width: percent(100),
                            height: px(48),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            padding: UiRect::horizontal(px(10)),
                            border: UiRect::all(px(if selected { 2 } else { 1 })),
                            border_radius: BorderRadius::all(px(4)),
                            ..default()
                        },
                        selectable_card_colors(selected),
                        ItemPouchRow,
                    ))
                    .with_children(|row| {
                        spawn_items_menu_icon(row, pouch_icon_path(tab), 24.0, 10.0);
                        row.spawn(Node {
                            flex_grow: 1.0,
                            ..default()
                        })
                        .with_children(|label| {
                            spawn_status_text(
                                label,
                                tab.label(),
                                font,
                                17.0,
                                if count == 0 {
                                    status_faint()
                                } else {
                                    status_ink()
                                },
                            );
                        });
                        spawn_status_text(row, count.to_string(), font, 14.0, status_muted());
                    });
            }
        },
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "the item list reads the menu's scroll memory alongside the filtered inventory"
)]
pub(in crate::field_menu) fn spawn_item_list_column(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    ids: &[&str],
    list_index: usize,
    focused: bool,
    bindings: &InputBindings,
) {
    spawn_focus_panel(
        parent,
        Node {
            height: percent(100),
            min_height: px(0),
            flex_basis: px(0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            row_gap: px(5),
            padding: UiRect::all(px(14)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(6)),
            overflow: Overflow::clip(),
            ..default()
        },
        "ITEMS",
        font,
        focused,
        |panel| {
            panel.spawn(ItemsPanelTag(ItemsPanel::List));
            if ids.is_empty() {
                spawn_status_text(panel, "Pouch is empty.", font, 18.0, status_muted());
                spawn_status_text(
                    panel,
                    format!(
                        "Choose another pouch with {}.",
                        menu_hint_keys(bindings, &FIELD_MENU_HINTS, &[UP_DOWN])
                    ),
                    font,
                    14.0,
                    status_faint(),
                );
                return;
            }
            let window = inventory_window(state, ids.len(), list_index);
            // Eight equal tracks fill the available height and keep short lists the same size.
            let cards_node = Node {
                display: Display::Grid,
                width: percent(100),
                flex_grow: 1.0,
                flex_basis: px(0),
                min_height: px(0),
                grid_template_rows: RepeatedGridTrack::flex(INVENTORY_PAGE_ROWS as u16, 1.0),
                grid_template_columns: RepeatedGridTrack::flex(1, 1.0),
                row_gap: px(5),
                ..default()
            };
            spawn_scroll_list(panel, window, cards_node, |panel| {
                for index in window.indices() {
                    let id = &ids[index];
                    let item = catalog.item(id).expect("filtered inventory item exists");
                    // The cursor shows only once the list, not the pouch, has focus.
                    let selected = focused && index == list_index;
                    let mut row = panel.spawn((
                        Node {
                            width: percent(100),
                            min_height: px(ITEM_CARD_HEIGHT),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            padding: UiRect::horizontal(px(9)),
                            border: UiRect::all(px(if selected { 2 } else { 1 })),
                            border_radius: BorderRadius::all(px(4)),
                            ..default()
                        },
                        selectable_card_colors(selected),
                        ItemListRow,
                    ));
                    if selected {
                        row.insert(SelectedItemListRow);
                    }
                    row.with_children(|row| {
                        spawn_item_icon(row, id, 48.0);
                        row.spawn(Node {
                            flex_grow: 1.0,
                            ..default()
                        })
                        .with_children(|name| {
                            spawn_status_text(name, item_name(item), font, 16.0, status_ink());
                        });
                        if game.repository().is_new_item(id) {
                            spawn_status_text(row, "NEW", font, 11.0, status_ember());
                        }
                        let count = game.repository().item_count(id);
                        let flag = stack_fill_flag(count, game.repository().item_quantity_cap());
                        if let Some((label, color)) = flag {
                            spawn_status_text(row, label, font, 11.0, color);
                        }
                        spawn_status_text(
                            row,
                            format!("  x{count}"),
                            font,
                            14.0,
                            flag.map_or_else(status_muted, |(_, color)| color),
                        );
                    });
                }
            });
            spawn_status_text(
                panel,
                format!("ITEM {:02} / {:02}", list_index + 1, ids.len()),
                font,
                12.0,
                status_faint(),
            );
        },
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "the detail column takes the page's shared font, state, party, catalog, list, and bindings"
)]
pub(in crate::field_menu) fn spawn_item_detail_column(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    ids: &[&str],
    list_index: usize,
    bindings: &InputBindings,
) {
    spawn_status_panel(
        parent,
        Node {
            width: px(ITEMS_DETAIL_WIDTH),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            row_gap: px(11),
            padding: UiRect::all(px(16)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        "DETAIL",
        font,
        |panel| {
            let Some(id) = selected_inventory_id(state, ids, list_index) else {
                spawn_status_text(
                    panel,
                    "Select a pouch containing items to view details.",
                    font,
                    16.0,
                    status_muted(),
                );
                return;
            };
            let Some(item) = catalog.item(id) else {
                return;
            };
            let cost = catalog.shop_buy_price(id);
            let value = sale_value(item)
                .map(|value| format!("{value} GP"))
                .or_else(|| {
                    matches!(item, ItemDefinition::MagicCore(_)).then(|| "Crafting only".to_owned())
                });
            panel
                .spawn(Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(12),
                    ..default()
                })
                .with_children(|heading| {
                    heading
                        .spawn((
                            ItemIcon::new(id),
                            Node {
                                width: px(ITEM_IMAGE_SIZE),
                                height: px(ITEM_IMAGE_SIZE),
                                flex_shrink: 0.0,
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border_radius: BorderRadius::all(px(6)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba_u8(10, 10, 14, 188)),
                            BorderColor::all(item_accent(item)),
                        ))
                        .with_children(|icon| {
                            spawn_status_text(
                                icon,
                                item_kind_abbreviation(item),
                                font,
                                15.0,
                                item_accent(item),
                            );
                        });
                    heading
                        .spawn(Node {
                            flex_direction: FlexDirection::Column,
                            flex_basis: px(0),
                            flex_grow: 1.0,
                            min_width: px(0),
                            row_gap: px(5),
                            ..default()
                        })
                        .with_children(|title| {
                            spawn_status_text(title, item_name(item), font, 23.0, status_gold());
                            let count = game.repository().item_count(id);
                            let flag =
                                stack_fill_flag(count, game.repository().item_quantity_cap());
                            let quantity = match flag {
                                Some((label, _)) => format!("QUANTITY  x{count}  {label}"),
                                None => format!("QUANTITY  x{count}"),
                            };
                            spawn_status_text(
                                title,
                                quantity,
                                font,
                                13.0,
                                flag.map_or_else(status_muted, |(_, color)| color),
                            );
                            if let Some(value) = value {
                                spawn_quest_meta_row(title, font, "VALUE", &value);
                            }
                            if let Some(cost) = cost {
                                spawn_quest_meta_row(title, font, "COST", &format!("{cost} GP"));
                            }
                        });
                });
            spawn_section_rule(panel);
            spawn_status_text(panel, "DESCRIPTION", font, 13.0, status_gold());
            spawn_status_text(panel, item_description(item), font, 16.0, status_ink());
            spawn_section_rule(panel);
            spawn_item_chips(panel, font, game, catalog, id, item);
            if let Some(slot) = equipment_slot(item) {
                spawn_section_rule(panel);
                spawn_equippable_by(panel, font, game, catalog, id, slot);
            }
            spawn_status_text(
                panel,
                menu_hint(bindings, &DASH_HINTS, &[(&[CONFIRM], "ACTIONS")]),
                font,
                14.0,
                status_muted(),
            );
        },
    );
}

/// Every party member with whether they can wear this item, so gear can be routed at a glance.
pub(in crate::field_menu) fn spawn_equippable_by(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    id: &str,
    slot: EquipmentSlot,
) {
    spawn_status_text(parent, "EQUIPPABLE BY", font, 13.0, status_gold());
    for member in game.party().members() {
        let allowed = equip_refusal(member, id, catalog).is_none();
        let (verdict, verdict_color) = if member.equipment().get(slot) == Some(id) {
            ("EQUIPPED", status_teal())
        } else if allowed {
            ("CAN EQUIP", status_ready())
        } else {
            ("CAN'T", status_ember())
        };
        parent
            .spawn(Node {
                width: percent(100),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(8),
                ..default()
            })
            .with_children(|row| {
                row.spawn(Node {
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Baseline,
                    column_gap: px(8),
                    ..default()
                })
                .with_children(|who| {
                    spawn_status_text(
                        who,
                        member.name(),
                        font,
                        15.0,
                        if allowed {
                            status_ink()
                        } else {
                            status_faint()
                        },
                    );
                    spawn_status_text(
                        who,
                        class_name(member.class_id(), catalog).to_uppercase(),
                        font,
                        11.0,
                        status_muted(),
                    );
                });
                spawn_status_text(row, verdict, font, 12.0, verdict_color);
            });
    }
}

/// The detail column while the equip picker is open: what the highlighted member would gain or
/// lose by wearing the pending item, or why they cannot.
pub(in crate::field_menu) fn spawn_item_equip_preview_column(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    bindings: &InputBindings,
) {
    spawn_status_panel(
        parent,
        Node {
            width: px(ITEMS_DETAIL_WIDTH),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            row_gap: px(11),
            padding: UiRect::all(px(16)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        "DETAIL",
        font,
        |panel| {
            let Some(id) = state.pending_id.as_deref() else {
                return;
            };
            let (Some(item), Some(member)) = (catalog.item(id), member_at(game, state.selected))
            else {
                return;
            };
            let Some(slot) = equipment_slot(item) else {
                return;
            };
            panel
                .spawn(Node {
                    width: percent(100),
                    align_items: AlignItems::Center,
                    column_gap: px(12),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|heading| {
                    spawn_item_image(heading, id);
                    heading
                        .spawn(Node {
                            flex_grow: 1.0,
                            min_width: px(0),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(8),
                            ..default()
                        })
                        .with_children(|copy| {
                            spawn_status_text(copy, item_name(item), font, 23.0, status_gold());
                            spawn_status_text(
                                copy,
                                format!(
                                    "{}    {} SLOT",
                                    item_kind_label(item),
                                    slot.as_str().to_uppercase()
                                ),
                                font,
                                13.0,
                                status_muted(),
                            );
                        });
                });
            spawn_section_rule(panel);
            spawn_status_text(panel, "STATUS CHANGE", font, 13.0, status_gold());
            spawn_status_text(
                panel,
                format!(
                    "{}    {}",
                    member.name(),
                    class_name(member.class_id(), catalog).to_uppercase()
                ),
                font,
                18.0,
                status_ink(),
            );
            let current = member.equipment().get(slot).and_then(|id| catalog.item(id));
            spawn_quest_meta_row(panel, font, "NOW", current.map_or("—", item_name));
            spawn_quest_meta_row(panel, font, "NEW", item_name(item));
            if let Some(refusal) = equip_refusal(member, id, catalog) {
                spawn_section_rule(panel);
                spawn_status_text(
                    panel,
                    "CAN'T EQUIP - CLASS RESTRICTED",
                    font,
                    14.0,
                    status_ember(),
                );
                spawn_status_text(panel, refusal, font, 14.0, status_muted());
                return;
            }
            spawn_stat_change_grid(
                panel,
                font,
                derived_stats(member, catalog),
                preview_stats(member, catalog, slot, Some(id)),
            );
            let summary = equipment_preview_summary(member, catalog, slot, Some(id));
            spawn_status_text(
                panel,
                if summary.is_empty() {
                    "No attribute change.".to_owned()
                } else {
                    summary
                },
                font,
                13.0,
                status_muted(),
            );
            spawn_section_rule(panel);
            spawn_status_text(
                panel,
                menu_hint(bindings, &DASH_HINTS, &[(&[CONFIRM], "EQUIP")]),
                font,
                14.0,
                status_muted(),
            );
        },
    );
}

pub(in crate::field_menu) fn spawn_item_chips(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    id: &str,
    item: &ItemDefinition,
) {
    parent
        .spawn(Node {
            width: percent(100),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: px(7),
            row_gap: px(7),
            ..default()
        })
        .with_children(|chips| {
            chips
                .spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: px(7),
                    ..default()
                })
                .with_children(|category| {
                    spawn_items_menu_icon(category, item_category_icon_path(item), 24.0, 0.0);
                    spawn_item_chip(category, font, item_kind_label(item), item_accent(item));
                });
            if catalog.field_use(id).is_some() {
                spawn_item_chip(chips, font, "FIELD USE", status_teal());
            }
            if game.repository().is_new_item(id) {
                spawn_item_chip(chips, font, "NEW", status_ember());
            }
            if game.repository().is_locked(id) {
                spawn_item_chip(chips, font, "LOCKED", status_violet());
            }
            let kind_tags = item_kind_tags(item);
            for tag in game
                .repository()
                .item_tags(id)
                .filter(|tag| !kind_tags.contains(tag))
            {
                spawn_item_chip(
                    chips,
                    font,
                    &tag.replace('_', " ").to_uppercase(),
                    status_gold(),
                );
            }
        });
}

pub(in crate::field_menu) fn spawn_item_chip(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    color: Color,
) {
    parent
        .spawn((
            Node {
                padding: UiRect::axes(px(9), px(4)),
                border_radius: BorderRadius::all(px(11)),
                ..default()
            },
            BackgroundColor(color),
        ))
        .with_children(|chip| {
            spawn_status_text(chip, label, font, 11.0, Color::srgb_u8(20, 17, 12));
        });
}

pub(in crate::field_menu) fn spawn_items_message(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    message: &str,
) {
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(360),
                right: px(360),
                bottom: px(40),
                justify_content: JustifyContent::Center,
                padding: UiRect::axes(px(14), px(8)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(5)),
                ..default()
            },
            BackgroundColor(Color::srgba_u8(22, 22, 28, 244)),
            BorderColor::all(status_border_active()),
        ))
        .with_children(|banner| {
            spawn_status_text(banner, message, font, 14.0, status_ink());
        });
}

pub(in crate::field_menu) fn spawn_item_modal(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    portraits: &StatusPortraitAssets,
    bindings: &InputBindings,
) {
    // Only the item's own modals draw here; the pouch and the list are the page itself.
    if state.selected_is_list_cursor() {
        return;
    }
    // The equip picker leaves the detail column uncovered, since that is where it previews the
    // highlighted member's stat change.
    let equip_picker = state.mode == FieldMenuMode::ItemEquipTarget;
    let title = match state.mode {
        FieldMenuMode::ItemManage => "MANAGE POUCH",
        _ => state
            .pending_id
            .as_deref()
            .and_then(|id| catalog.item(id))
            .map_or("ITEM ACTION", item_name),
    };
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(if equip_picker {
                    ITEMS_DETAIL_WIDTH + ITEMS_COLUMN_GAP
                } else {
                    0.0
                }),
                top: px(0),
                bottom: px(0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba_u8(2, 2, 6, 150)),
        ))
        .with_children(|overlay| {
            spawn_status_panel(
                overlay,
                Node {
                    width: px(if equip_picker { 460 } else { 390 }),
                    min_height: px(190),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(9),
                    padding: UiRect::all(px(16)),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(7)),
                    ..default()
                },
                &title.to_uppercase(),
                font,
                |modal| {
                    modal.spawn(ItemActionModal);
                    modal.spawn(ItemsPanelTag(match state.mode {
                        FieldMenuMode::ItemTarget | FieldMenuMode::ItemEquipTarget => {
                            ItemsPanel::Target
                        }
                        FieldMenuMode::ItemActions => ItemsPanel::Actions,
                        _ => ItemsPanel::Overlay,
                    }));
                    match state.mode {
                        FieldMenuMode::ItemActions => {
                            let id = state
                                .pending_id
                                .as_deref()
                                .expect("this mode is only entered after pending_id is set (ItemList/SpellList confirm)");
                            for index in 0..ITEM_ACTIONS.len() {
                                let (label, subtitle) = item_action_row(index, game, catalog, id);
                                spawn_item_modal_row(
                                    modal,
                                    font,
                                    label,
                                    subtitle,
                                    index == state.selected,
                                );
                            }
                        }
                        FieldMenuMode::ItemTags => spawn_tag_editor(modal, font, state, game),
                        FieldMenuMode::ItemNewTag => {
                            spawn_new_tag_prompt(modal, font, state, bindings);
                        }
                        FieldMenuMode::ItemManage => {
                            spawn_manage_rows(modal, font, state, game, catalog, bindings);
                        }
                        FieldMenuMode::DiscardQuantity => {
                            spawn_status_text(
                                modal,
                                "DISCARD QUANTITY",
                                font,
                                13.0,
                                status_muted(),
                            );
                            spawn_status_text(
                                modal,
                                format!("{:02}", state.quantity),
                                font,
                                34.0,
                                status_gold(),
                            );
                            spawn_status_text(
                                modal,
                                menu_hint(
                                    bindings,
                                    &NOTE_HINTS,
                                    &[
                                        (&[LEFT], "one"),
                                        (&[RIGHT], "whole stack"),
                                        (&[UP_DOWN], "adjust"),
                                    ],
                                ),
                                font,
                                14.0,
                                status_muted(),
                            );
                        }
                        FieldMenuMode::ItemTarget => {
                            spawn_status_text(modal, "CHOOSE A TARGET", font, 13.0, status_muted());
                            for (index, member) in game.party().members().enumerate() {
                                spawn_item_modal_row(
                                    modal,
                                    font,
                                    member.name(),
                                    &format!(
                                        "HP {}/{}    MP {}/{}",
                                        member.health(),
                                        member.max_health(),
                                        member.mana(),
                                        member.max_mana()
                                    ),
                                    index == state.selected,
                                );
                            }
                        }
                        FieldMenuMode::ItemEquipTarget => {
                            spawn_equip_member_cards(
                                modal, font, state, game, catalog, portraits, bindings,
                            );
                        }
                        FieldMenuMode::ItemAoeConfirm => {
                            spawn_status_text(
                                modal,
                                "USE ON THE WHOLE PARTY?",
                                font,
                                13.0,
                                status_muted(),
                            );
                            for member in game
                                .party()
                                .members()
                                .filter(|member| !member.is_knocked_out())
                            {
                                spawn_item_modal_row(
                                    modal,
                                    font,
                                    member.name(),
                                    &format!(
                                        "HP {}/{}    MP {}/{}",
                                        member.health(),
                                        member.max_health(),
                                        member.mana(),
                                        member.max_mana()
                                    ),
                                    false,
                                );
                            }
                            spawn_status_text(
                                modal,
                                menu_hint(
                                    bindings,
                                    &NOTE_HINTS,
                                    &[
                                        (&[HintKey::Fixed("Y"), CONFIRM], "use"),
                                        (&[HintKey::Fixed("N"), BACK], "cancel"),
                                    ],
                                ),
                                font,
                                14.0,
                                status_muted(),
                            );
                        }
                        _ => {}
                    }
                },
            );
        });
}

/// The equip picker's party cards, laid out like the Equipment page's party column: portrait,
/// name and level, class, and what the member wears in the item's slot today.
fn spawn_equip_member_cards(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    portraits: &StatusPortraitAssets,
    bindings: &InputBindings,
) {
    let Some(id) = state.pending_id.as_deref() else {
        return;
    };
    let Some(slot) = catalog.item(id).and_then(equipment_slot) else {
        return;
    };
    spawn_status_text(parent, "CHOOSE WHO EQUIPS IT", font, 13.0, status_muted());
    for (index, member) in game.party().members().enumerate() {
        let selected = index == state.selected;
        let refused = equip_refusal(member, id, catalog).is_some();
        let worn = member.equipment().get(slot).and_then(|id| catalog.item(id));
        let mut card = parent.spawn((
            Node {
                width: percent(100),
                height: px(ITEM_EQUIP_CARD_HEIGHT),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Stretch,
                column_gap: px(12),
                padding: UiRect::all(px(7)),
                border: UiRect::all(px(if selected { 2 } else { 1 })),
                border_radius: BorderRadius::all(px(5)),
                ..default()
            },
            BackgroundColor(if selected {
                Color::srgba_u8(79, 51, 38, 214)
            } else {
                Color::srgba_u8(30, 30, 38, 164)
            }),
            BorderColor::all(if selected {
                status_border_active()
            } else {
                status_border()
            }),
            ItemEquipMemberCard,
            Name::new(format!("Equip card: {}", member.name())),
        ));
        if selected {
            card.insert(SelectedItemEquipMemberCard);
        }
        card.with_children(|card| {
            spawn_portrait_frame(
                card,
                font,
                member.name(),
                portraits.profile(member.id()),
                selected,
                "Equip portrait",
            );
            card.spawn(Node {
                flex_grow: 1.0,
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                row_gap: px(2),
                ..default()
            })
            .with_children(|summary| {
                spawn_status_text(
                    summary,
                    format!("{}     LV {}", member.name(), member.level()),
                    font,
                    17.0,
                    if refused {
                        status_faint()
                    } else {
                        status_ink()
                    },
                );
                spawn_status_text(
                    summary,
                    class_name(member.class_id(), catalog).to_uppercase(),
                    font,
                    12.0,
                    status_gold(),
                );
                if refused {
                    spawn_status_text(
                        summary,
                        "CAN'T EQUIP - CLASS RESTRICTED",
                        font,
                        12.0,
                        status_ember(),
                    );
                } else {
                    spawn_status_text(
                        summary,
                        format!(
                            "{}  {}",
                            slot.as_str().to_uppercase(),
                            worn.map_or("—", item_name)
                        ),
                        font,
                        12.0,
                        status_muted(),
                    );
                }
            });
        });
    }
    spawn_status_text(
        parent,
        menu_hint(
            bindings,
            &FIELD_MENU_HINTS,
            &[
                (&[UP_DOWN], "MEMBER"),
                (&[CONFIRM], "EQUIP"),
                (&[BACK], "BACK"),
            ],
        ),
        font,
        13.0,
        status_muted(),
    );
}

/// Tag editor rows: the curatorial set, this item's own tags, then the free-text prompt.
///
/// Ports the `M_TAGS` modal from `item_scene`. A held tag reads `ON` so one glance shows what the
/// item already carries, and custom tags are marked so the player can tell them from the fixed set.
fn spawn_tag_editor(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
) {
    let Some(id) = state.pending_id.as_deref() else {
        return;
    };
    spawn_status_text(parent, "EDIT TAGS", font, 13.0, status_muted());
    let rows = tag_editor_rows(game, id);
    let window = state.scroll.window(
        "item_tags",
        state.selected,
        rows.len(),
        TAG_EDITOR_VISIBLE_ROWS,
    );
    spawn_scroll_list(parent, window, scroll_list_node(9.0), |parent| {
        for index in window.indices() {
            let row = rows[index].clone();
            let selected = index == state.selected;
            match row {
                TagEditorRow::New => {
                    spawn_item_modal_row(parent, font, "New tag…", "type a custom tag", selected);
                }
                TagEditorRow::Tag(tag) => {
                    let held = game
                        .repository()
                        .item_tags(id)
                        .any(|current| current == tag);
                    let custom = !EDITABLE_SYSTEM_TAGS.contains(&tag.as_str());
                    let subtitle = match (held, custom) {
                        (true, true) => "ON    custom",
                        (true, false) => "ON",
                        (false, true) => "custom",
                        (false, false) => "OFF",
                    };
                    spawn_item_modal_row(parent, font, &tag, subtitle, selected);
                }
            }
        }
    });
}

/// Free-text prompt for a new custom tag, with a live character budget.
fn spawn_new_tag_prompt(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    bindings: &InputBindings,
) {
    spawn_status_text(parent, "NEW TAG", font, 13.0, status_muted());
    parent
        .spawn((
            Node {
                width: percent(100),
                min_height: px(46),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::axes(px(11), px(6)),
                border: UiRect::all(px(2)),
                border_radius: BorderRadius::all(px(4)),
                ..default()
            },
            BackgroundColor(Color::srgba_u8(10, 10, 14, 200)),
            BorderColor::all(status_border_active()),
        ))
        .with_children(|field| {
            spawn_status_text(
                field,
                format!("{}_", state.text_input),
                font,
                22.0,
                status_gold(),
            );
        });
    spawn_status_text(
        parent,
        format!(
            "{}/{CUSTOM_TAG_MAX_LENGTH}    a-z 0-9 _",
            state.text_input.chars().count()
        ),
        font,
        12.0,
        status_muted(),
    );
    spawn_status_text(
        parent,
        menu_hint(
            bindings,
            &FIELD_MENU_HINTS,
            &[(&[CONFIRM], "ADD"), (&[BACK], "BACK")],
        ),
        font,
        13.0,
        status_muted(),
    );
}

/// The show/hide manager: every owned item, hidden ones included, so any of them can come back.
fn spawn_manage_rows(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    bindings: &InputBindings,
) {
    let ids = manage_ids(game, catalog);
    spawn_status_text(parent, "SHOW / HIDE", font, 13.0, status_muted());
    let window = state.scroll.window(
        "item_manage",
        state.selected,
        ids.len(),
        ITEM_MANAGE_VISIBLE_ROWS,
    );
    spawn_scroll_list(parent, window, scroll_list_node(9.0), |parent| {
        for index in window.indices() {
            let id = &ids[index];
            let name = catalog.item(id).map_or(*id, item_name);
            let hidden = game.repository().is_hidden(id);
            spawn_item_modal_row(
                parent,
                font,
                name,
                if hidden { "HIDDEN" } else { "shown" },
                index == state.selected,
            );
        }
    });
    spawn_status_text(
        parent,
        menu_hint(
            bindings,
            &FIELD_MENU_HINTS,
            &[
                (&[CONFIRM], "TOGGLE"),
                (&[HintKey::Fixed("H"), BACK], "BACK"),
            ],
        ),
        font,
        13.0,
        status_muted(),
    );
}

pub(in crate::field_menu) fn spawn_item_modal_row(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    subtitle: &str,
    selected: bool,
) {
    crate::menu_chrome::spawn_choice_row(
        parent,
        font,
        label,
        subtitle,
        selected,
        48.0,
        JustifyContent::DEFAULT,
    );
}
