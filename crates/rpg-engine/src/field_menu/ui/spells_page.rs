use super::*;
use crate::{
    field_menu_domain::ability_rank,
    scenario_class::AbilityElement,
    spell_images::{spawn_rank_badge, spawn_spell_image},
};

#[expect(
    clippy::too_many_arguments,
    reason = "the spells page coordinates the shared menu root, portraits, and live ability catalog"
)]
pub(in crate::field_menu) fn sync_spells_page(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    root: Res<ScenarioRoot>,
    inventory: Res<ScenarioInventory>,
    state: Res<FieldMenuState>,
    catalog: Res<FieldMenuCatalog>,
    game: Option<Res<GameState>>,
    options: Option<Res<PlayerOptions>>,
    menu_roots: Query<Entity, With<FieldMenuRoot>>,
    pages: Query<Entity, With<FieldMenuSpellsPage>>,
) {
    let PageSync::Rebuild(PageRebuild { menu_root, font }) = begin_page_sync::<FieldMenuSpellsPage>(
        &mut commands,
        state.open
            && state.screen == FieldMenuScreen::Spells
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
        spawn_spells_page(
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

pub(in crate::field_menu) fn spawn_spells_page(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    portraits: &StatusPortraitAssets,
    bindings: &InputBindings,
) {
    parent
        .spawn((
            Node {
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                row_gap: px(14),
                ..default()
            },
            FieldMenuSpellsPage,
            Name::new("Spells page"),
        ))
        .with_children(|page| {
            spawn_spells_header(page, font, state, game);
            page.spawn(Node {
                width: percent(100),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                column_gap: px(STATUS_COLUMN_GAP),
                ..default()
            })
            .with_children(|columns| {
                let party_focused = state.mode == FieldMenuMode::Browse;
                spawn_party_column(
                    columns,
                    font,
                    state,
                    game,
                    catalog,
                    portraits,
                    party_focused,
                    Some(PartyColumnTag::Spells(SpellsPanelTag(SpellsPanel::Caster))),
                );
                spawn_spellbook_column(columns, font, state, game, catalog, !party_focused);
                if party_focused {
                    columns.spawn(Node {
                        width: px(ITEMS_DETAIL_WIDTH),
                        ..default()
                    });
                } else if let Some(member) = member_at(game, state.member_index) {
                    let abilities = learned_abilities(member, game, catalog);
                    let selected = selected_spell_index(state, &abilities);
                    if let Some(editor) = state.favorite_editor {
                        spawn_favorites(
                            columns,
                            font,
                            member,
                            &abilities,
                            abilities.get(selected),
                            editor,
                        );
                        return;
                    }
                    spawn_spell_detail(
                        columns,
                        font,
                        member,
                        abilities.get(selected),
                        catalog,
                        bindings,
                    );
                }
            });
            spawn_status_text(
                page,
                if let Some(editor) = state.favorite_editor {
                    let action = if editor.replacing {
                        "REPLACE"
                    } else if editor.moving.is_some() {
                        "PLACE"
                    } else {
                        "MOVE"
                    };
                    let mut hints: Vec<HintSegment<'_>> =
                        vec![(&[UP_DOWN], "CHOOSE SLOT"), (&[CONFIRM], action)];
                    if action == "MOVE" {
                        hints.push((&[HintKey::Fixed("F")], "REMOVE"));
                    }
                    hints.push((&[BACK], "BACK"));
                    menu_hint(bindings, &FIELD_MENU_HINTS, &hints)
                } else {
                    spells_page_hint(state.mode, bindings)
                },
                font,
                15.0,
                status_muted(),
            );
            if !state.message.is_empty() {
                spawn_items_message(page, font, &state.message);
            }
            spawn_spell_overlay(page, font, state, game, catalog);
        });
}

/// The Spells-page panel that currently has the input, if any.
pub(in crate::field_menu) fn spells_panel_focused(state: &FieldMenuState) -> Option<SpellsPanel> {
    if !state.open || state.screen != FieldMenuScreen::Spells {
        return None;
    }
    if state.favorite_editor.is_some() {
        return Some(SpellsPanel::Target);
    }
    match state.mode {
        FieldMenuMode::Browse => Some(SpellsPanel::Caster),
        FieldMenuMode::SpellList => Some(SpellsPanel::Spellbook),
        FieldMenuMode::SpellTarget => Some(SpellsPanel::Target),
        _ => None,
    }
}

/// Pulses the focused Spells panel's frame gold and rests the others at the plain border.
pub(in crate::field_menu) fn pulse_spells_panel_frames(
    state: Res<FieldMenuState>,
    time: Res<Time>,
    tags: Query<(&SpellsPanelTag, &ChildOf)>,
    mut frames: Query<(&mut BorderColor, Option<&mut Outline>), Without<SpellsPanelTag>>,
) {
    let focused = spells_panel_focused(&state);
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

/// The spells footer. The spellbook grid and the column hand-off read raw arrow keys, so
/// `ARROWS`, `RIGHT` and `LEFT EDGE` stay fixed.
pub(in crate::field_menu) fn spells_page_hint(
    mode: FieldMenuMode,
    bindings: &InputBindings,
) -> String {
    use HintKey::Fixed;

    let segments: &[HintSegment<'_>] = match mode {
        FieldMenuMode::SpellTarget => &[
            (&[UP_DOWN], "CHOOSE"),
            (&[CONFIRM], "CONFIRM"),
            (&[BACK], "SPELLBOOK"),
            (&[Fixed("M")], "CLOSE"),
        ],
        FieldMenuMode::SpellList => &[
            (&[Fixed("ARROWS")], "SELECT SPELL"),
            (&[CONFIRM], "CAST WHEN READY"),
            (&[Fixed("F")], "FAVORITE"),
            (&[Fixed("R")], "MANAGE FAVORITES"),
            (&[Fixed("LEFT EDGE"), BACK], "CASTER"),
        ],
        _ => &[
            (&[UP_DOWN], "CHANGE CASTER"),
            (&[RIGHT, CONFIRM], "SPELLBOOK"),
            (&[BACK], "BACK"),
        ],
    };
    menu_hint(bindings, &FIELD_MENU_HINTS, segments)
}

pub(in crate::field_menu) fn spawn_spells_header(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
) {
    let caster = member_at(game, state.member_index);
    parent
        .spawn(Node {
            width: percent(100),
            height: px(64),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|header| {
            spawn_header_bars(header, 46.0, 15.0);
            header
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    ..default()
                })
                .with_children(|title| {
                    spawn_status_text(title, "SPELLS", font, 31.0, status_ink());
                    spawn_status_text(
                        title,
                        "FIELD MAGIC AND FORBIDDEN ARTS",
                        font,
                        14.0,
                        status_muted(),
                    );
                });
            spawn_status_text(
                header,
                caster.map_or_else(
                    || "NO CASTER".to_owned(),
                    |member| {
                        format!(
                            "{}    MP  {}/{}",
                            member.name(),
                            member.mana(),
                            member.max_mana()
                        )
                    },
                ),
                font,
                16.0,
                status_gold(),
            );
        });
}

pub(in crate::field_menu) fn spawn_spellbook_column(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    focused: bool,
) {
    let Some(member) = member_at(game, state.member_index) else {
        return;
    };
    let abilities = learned_abilities(member, game, catalog);
    let selected = selected_spell_index(state, &abilities);
    spawn_focus_panel(
        parent,
        Node {
            height: percent(100),
            flex_basis: px(0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            row_gap: px(8),
            padding: UiRect::all(px(16)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(6)),
            overflow: Overflow::clip(),
            ..default()
        },
        "SPELLBOOK",
        font,
        focused,
        |panel| {
            panel.spawn(SpellsPanelTag(SpellsPanel::Spellbook));
            panel
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    right: px(16),
                    top: px(15),
                    column_gap: px(6),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|counter| {
                    crate::spell_images::favorite_star(counter);
                    spawn_status_text(
                        counter,
                        format!("Favorites   {} / 7", member.favorites.len()),
                        font,
                        15.,
                        status_gold(),
                    );
                });
            let ranked = abilities
                .into_iter()
                .map(|ability| {
                    let rank = ability_rank(member, &ability.id, catalog);
                    (ability, rank)
                })
                .collect::<Vec<_>>();
            spawn_spell_list(panel, font, state, member, &ranked, selected, focused);
        },
    );
}

pub(in crate::field_menu) fn spawn_spell_list(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    member: &crate::runtime_member::RuntimeMember,
    abilities: &[(Ability, u8)],
    selected_index: usize,
    focused: bool,
) {
    parent
        .spawn(Node {
            width: percent(100),
            flex_basis: px(0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            row_gap: px(7),
            ..default()
        })
        .with_children(|list| {
            if abilities.is_empty() {
                spawn_status_text(
                    list,
                    "No learned field abilities.",
                    font,
                    18.0,
                    status_muted(),
                );
                spawn_status_text(
                    list,
                    "New arts appear here as the caster grows.",
                    font,
                    14.0,
                    status_faint(),
                );
                return;
            }
            // Scroll whole grid rows so the two columns never trade places.
            let window = state.scroll.window(
                "spellbook",
                selected_index / 2,
                abilities.len().div_ceil(2),
                SPELLBOOK_VISIBLE_ROWS,
            );
            spawn_scroll_list(list, window, scroll_list_node(8.0), |list| {
                for grid_row in window.indices() {
                    list.spawn(Node {
                        width: percent(100),
                        height: px(SPELL_CARD_HEIGHT),
                        flex_shrink: 0.0,
                        column_gap: px(12),
                        ..default()
                    })
                    .with_children(|row| {
                        for column in 0..2 {
                            let index = grid_row * 2 + column;
                            if let Some((ability, rank)) = abilities.get(index) {
                                spawn_spell_card(
                                    row,
                                    font,
                                    member,
                                    ability,
                                    *rank,
                                    focused && index == selected_index,
                                );
                            } else {
                                row.spawn(Node {
                                    flex_basis: px(0),
                                    flex_grow: 1.0,
                                    ..default()
                                });
                            }
                        }
                    });
                }
            });
        });
}

fn spawn_spell_card(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    member: &crate::runtime_member::RuntimeMember,
    ability: &Ability,
    rank: u8,
    selected: bool,
) {
    let affordable = member.mana() >= ability.mp_cost;
    let mut card = parent.spawn((
        Node {
            flex_basis: px(0),
            flex_grow: 1.0,
            min_width: px(0),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(px(4)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(4)),
            overflow: Overflow::clip(),
            ..default()
        },
        selectable_card_colors(selected),
        SpellbookRow,
        Name::new(format!("Spell card: {}", ability.id)),
    ));
    if selected {
        card.insert((
            SelectedSpellbookRow,
            Outline {
                width: px(1),
                offset: px(0),
                color: status_border_active(),
            },
        ));
    }
    card.with_children(|card| {
        if let Some(index) = member.favorites.iter().position(|id| id == &ability.id) {
            card.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(5),
                    top: px(5),
                    padding: UiRect::axes(px(4), px(2)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(4)),
                    column_gap: px(4),
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(33, 27, 22)),
                BorderColor::all(status_border()),
            ))
            .with_children(|badge| {
                crate::spell_images::favorite_star(badge);
                spawn_status_text(badge, (index + 1).to_string(), font, 15., status_gold());
            });
        }
        card.spawn((
            Text::new(&ability.name),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(17.0),
                ..default()
            },
            TextColor(status_ink()),
            TextLayout::new(Justify::Center, LineBreak::WordBoundary),
            Node {
                width: percent(100),
                height: px(24),
                flex_shrink: 0.0,
                ..default()
            },
        ));
        // Only the second row is split: artwork 55%, metadata 45%.
        card.spawn(Node {
            width: percent(100),
            flex_grow: 1.0,
            min_height: px(0),
            ..default()
        })
        .with_children(|body| {
            body.spawn(Node {
                width: percent(55),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|art| {
                art.spawn(Node {
                    width: px(88),
                    height: px(88),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|frame| {
                    spawn_spell_image(frame, &ability.id, 88.0);
                    spawn_rank_badge(frame, rank, font, 88.0);
                });
            });
            body.spawn(Node {
                width: percent(45),
                height: percent(100),
                padding: UiRect::right(px(10)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceEvenly,
                ..default()
            })
            .with_children(|meta| {
                spawn_centered_spell_text(
                    meta,
                    font,
                    format!("MP {}", ability.mp_cost),
                    14.0,
                    if affordable {
                        status_teal()
                    } else {
                        status_ember()
                    },
                );
                spawn_spell_element_pill(meta, font, ability);
                spawn_centered_spell_text(
                    meta,
                    font,
                    spell_availability(ability, affordable),
                    11.0,
                    if field_castable(ability) && affordable {
                        status_teal()
                    } else {
                        status_muted()
                    },
                );
            });
        });
    });
}

fn spawn_centered_spell_text(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    text: impl Into<String>,
    size: f32,
    color: Color,
) {
    parent.spawn((
        Text::new(text),
        TextFont {
            font: font.clone().into(),
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        TextLayout::new(Justify::Center, LineBreak::NoWrap),
    ));
}

fn spell_availability(ability: &Ability, affordable: bool) -> &'static str {
    if !field_castable(ability) {
        "BATTLE ONLY"
    } else if affordable {
        "READY"
    } else {
        "LOW MP"
    }
}

fn spell_element(ability: &Ability) -> (&'static str, Color, Color) {
    let element = match &ability.kind {
        AbilityKind::Spell(value) => Some(value.element),
        AbilityKind::Heal(value) => value.element,
        AbilityKind::Buff(value) => value.element,
        _ => None,
    };
    let (label, ink, background) = match element {
        Some(AbilityElement::Fire) => ("FIRE", (239, 170, 118), (68, 43, 35)),
        Some(AbilityElement::Water) => ("WATER", (143, 200, 242), (36, 55, 71)),
        Some(AbilityElement::Wind) => ("WIND", (137, 211, 188), (36, 61, 53)),
        Some(AbilityElement::Earth) => ("EARTH", (221, 189, 128), (64, 54, 38)),
        Some(AbilityElement::Holy) => ("HOLY", (239, 220, 158), (65, 57, 35)),
        None => match ability.kind {
            AbilityKind::Heal(_) => ("HEAL", (137, 211, 188), (36, 61, 53)),
            AbilityKind::Utility(UtilityAbility::Warp { .. }) => {
                ("TRAVEL", (186, 165, 239), (48, 39, 69))
            }
            _ => ("UTILITY", (184, 174, 142), (49, 46, 39)),
        },
    };
    (
        label,
        Color::srgb_u8(ink.0, ink.1, ink.2),
        Color::srgb_u8(background.0, background.1, background.2),
    )
}

fn spawn_spell_element_pill(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    ability: &Ability,
) {
    let (label, ink, background) = spell_element(ability);
    parent
        .spawn((
            Node {
                width: px(68),
                max_width: percent(100),
                height: px(23),
                flex_shrink: 0.0,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(background),
        ))
        .with_children(|pill| spawn_centered_spell_text(pill, font, label, 11.0, ink));
}

pub(in crate::field_menu) fn spawn_spell_detail(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    member: &crate::runtime_member::RuntimeMember,
    ability: Option<&Ability>,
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
        |detail| {
            let Some(ability) = ability else {
                spawn_status_text(
                    detail,
                    "Choose a caster with learned field magic.",
                    font,
                    16.0,
                    status_muted(),
                );
                return;
            };
            let affordable = member.mana() >= ability.mp_cost;
            detail
                .spawn(Node {
                    width: percent(100),
                    min_height: px(128),
                    flex_shrink: 0.0,
                    column_gap: px(12),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|header| {
                    header
                        .spawn(Node {
                            width: px(128),
                            height: px(128),
                            flex_shrink: 0.0,
                            ..default()
                        })
                        .with_children(|frame| {
                            spawn_spell_image(frame, &ability.id, 128.0);
                            spawn_rank_badge(
                                frame,
                                ability_rank(member, &ability.id, catalog),
                                font,
                                128.0,
                            );
                        });
                    header
                        .spawn(Node {
                            flex_basis: px(0),
                            flex_grow: 1.0,
                            min_width: px(0),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(12),
                            ..default()
                        })
                        .with_children(|copy| {
                            spawn_status_text(copy, &ability.name, font, 25.0, status_gold());
                            spawn_spell_element_pill(copy, font, ability);
                            spawn_status_text(
                                copy,
                                format!("MP {}", ability.mp_cost),
                                font,
                                17.0,
                                if affordable {
                                    status_teal()
                                } else {
                                    status_ember()
                                },
                            );
                        });
                });
            spawn_section_rule(detail);
            spawn_status_text(detail, &ability.description, font, 16.0, status_ink());
            spawn_status_text(
                detail,
                rank_progress(member, &ability.id, catalog),
                font,
                13.0,
                status_muted(),
            );
            if let Some(index) = member.favorites.iter().position(|id| id == &ability.id) {
                spawn_status_text(
                    detail,
                    format!("Battle favorite   {} / 7", index + 1),
                    font,
                    15.,
                    status_gold(),
                );
            }
            spawn_section_rule(detail);
            spawn_status_text(
                detail,
                spell_target_label(ability),
                font,
                13.0,
                status_muted(),
            );
            spawn_status_text(
                detail,
                spell_availability(ability, affordable),
                font,
                14.0,
                if field_castable(ability) && affordable {
                    status_teal()
                } else {
                    status_muted()
                },
            );
            spawn_status_text(
                detail,
                if !field_castable(ability) {
                    "Cannot cast from the field.".to_owned()
                } else if !affordable {
                    "Not enough MP.".to_owned()
                } else if crate::field_menu_domain::heals_whole_party(ability) {
                    menu_hint(bindings, &DASH_HINTS, &[(&[CONFIRM], "CAST ON PARTY")])
                } else {
                    menu_hint(bindings, &DASH_HINTS, &[(&[CONFIRM], "CHOOSE TARGET")])
                },
                font,
                14.0,
                if field_castable(ability) && affordable {
                    status_teal()
                } else {
                    status_muted()
                },
            );
        },
    );
}

/// "Bronze · 12 / 25 battle uses" (just "3 / 8 battle uses" before the first badge), or
/// "Mastered" once there is no next rank.
pub(in crate::field_menu) fn rank_progress(
    member: &crate::runtime_member::RuntimeMember,
    ability_id: &str,
    catalog: &FieldMenuCatalog,
) -> String {
    let rank = ability_rank(member, ability_id, catalog);
    let name = rpg_content::ability_rank::rank_name(rank);
    match catalog.ability_rank_tuning().uses_for_next_rank(rank) {
        Some(next) => {
            let uses = format!(
                "{} / {next} battle uses",
                member.ability_use_count(ability_id)
            );
            match name {
                Some(name) => format!("{name} · {uses}"),
                None => uses,
            }
        }
        None => name.unwrap_or("Mastered").to_owned(),
    }
}

pub(in crate::field_menu) fn spawn_spell_overlay(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
    catalog: &FieldMenuCatalog,
) {
    if state.mode != FieldMenuMode::SpellTarget {
        return;
    }
    let title = state
        .pending_id
        .as_deref()
        .and_then(|id| {
            member_at(game, state.member_index)
                .and_then(|member| ability_by_id(game, catalog, member.id(), id))
        })
        .map_or_else(|| "CAST SPELL".to_owned(), |ability| ability.name);
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(0),
                bottom: px(0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba_u8(2, 2, 6, 160)),
        ))
        .with_children(|overlay| {
            spawn_status_panel(
                overlay,
                Node {
                    width: px(440),
                    min_height: px(210),
                    max_height: px(520),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(9),
                    padding: UiRect::all(px(16)),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(7)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                &title.to_uppercase(),
                font,
                |modal| {
                    modal.spawn(SpellTargetOverlay);
                    modal.spawn(SpellsPanelTag(SpellsPanel::Target));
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
                },
            );
        });
}

pub(in crate::field_menu) fn selected_spell_index(
    state: &FieldMenuState,
    abilities: &[Ability],
) -> usize {
    if abilities.is_empty() {
        return 0;
    }
    if state.selected_is_list_cursor() {
        return state.selected.min(abilities.len() - 1);
    }
    state
        .pending_id
        .as_deref()
        .and_then(|pending| abilities.iter().position(|ability| ability.id == pending))
        .unwrap_or(0)
}

pub(in crate::field_menu) fn spell_target_label(ability: &Ability) -> &'static str {
    match &ability.kind {
        AbilityKind::Physical(value) => ability_target_label(value.target),
        AbilityKind::Spell(value) => ability_target_label(value.target),
        AbilityKind::Heal(value) => ability_target_label(value.target),
        AbilityKind::Utility(UtilityAbility::RemoveStatus { target, .. })
        | AbilityKind::Utility(UtilityAbility::Steal { target, .. })
        | AbilityKind::Utility(UtilityAbility::Warp { target, .. }) => {
            ability_target_label(*target)
        }
        AbilityKind::Buff(_) | AbilityKind::Debuff(_) => "TARGET  SPECIAL",
    }
}

pub(in crate::field_menu) fn ability_target_label(
    target: crate::scenario_class::AbilityTarget,
) -> &'static str {
    use crate::scenario_class::AbilityTarget;
    match target {
        AbilityTarget::SingleEnemy => "TARGET  ONE ENEMY",
        AbilityTarget::AllEnemies => "TARGET  ALL ENEMIES",
        AbilityTarget::GroupEnemies => "TARGET  ENEMY GROUP",
        AbilityTarget::SingleAlly => "TARGET  ONE ALLY",
        AbilityTarget::SelfTarget => "TARGET  SELF",
        AbilityTarget::AllAllies => "TARGET  ALL ALLIES",
    }
}

fn spawn_favorites(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    member: &crate::runtime_member::RuntimeMember,
    abilities: &[Ability],
    selected: Option<&Ability>,
    editor: super::super::state::FavoriteEditor,
) {
    let title = if editor.replacing {
        "REPLACE A FAVORITE"
    } else {
        "BATTLE FAVORITES"
    };
    spawn_focus_panel(
        parent,
        Node {
            width: px(ITEMS_DETAIL_WIDTH),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(px(16)),
            row_gap: px(6),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        title,
        font,
        true,
        |panel| {
            panel.spawn(SpellsPanelTag(SpellsPanel::Target));
            let find = |i: usize| {
                member
                    .favorites
                    .get(i)
                    .and_then(|id| abilities.iter().find(|a| &a.id == id))
            };
            let prompt = if editor.replacing {
                format!("Make room for {}", selected.map_or("", |a| a.name.as_str()))
            } else if let Some(a) = editor.moving.and_then(find) {
                format!("Move {} to slot {}", a.name, editor.slot + 1)
            } else {
                "Choose a spell to move".to_string()
            };
            spawn_status_text(panel, prompt, font, 18., status_ink());
            for (index, a) in (0..member.favorites.len()).filter_map(find).enumerate() {
                panel
                    .spawn((
                        Node {
                            height: px(60),
                            align_items: AlignItems::Center,
                            column_gap: px(12),
                            padding: UiRect::horizontal(px(12)),
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(4)),
                            ..default()
                        },
                        selectable_card_colors(index == editor.slot),
                    ))
                    .with_children(|row| {
                        spawn_status_text(row, (index + 1).to_string(), font, 18., status_gold());
                        spawn_spell_image(row, &a.id, 46.);
                        row.spawn(Node {
                            flex_grow: 1.,
                            ..default()
                        })
                        .with_children(|label| {
                            spawn_status_text(label, &a.name, font, 18., status_ink())
                        });
                        spawn_status_text(
                            row,
                            format!("{} MP", a.mp_cost),
                            font,
                            16.,
                            status_teal(),
                        );
                    });
            }
            let note = if editor.replacing {
                "The replaced spell stays in All Spells."
            } else {
                "This is the order shown in battle."
            };
            spawn_status_text(panel, note, font, 16., status_muted());
        },
    );
}
