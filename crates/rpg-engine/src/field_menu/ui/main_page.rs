use super::*;

/// Whether the main page's command list is what Up/Down/Confirm currently steer.
pub(in crate::field_menu) fn main_commands_focused(state: &FieldMenuState) -> bool {
    state.open && state.screen == FieldMenuScreen::Main && state.mode == FieldMenuMode::Browse
}

/// Pulses the command list's frame gold while it has the player's input, and rests it otherwise.
pub(in crate::field_menu) fn pulse_main_commands_frame(
    state: Res<FieldMenuState>,
    time: Res<Time>,
    mut frames: Query<&mut BorderColor, With<MainCommandsFrame>>,
) {
    let color = if main_commands_focused(&state) {
        crate::menu_chrome::pulsing_border(time.elapsed_secs(), status_border())
    } else {
        status_border()
    };
    for mut border in &mut frames {
        border.set_all(color);
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "Bevy menu synchronization keeps each resource and query boundary explicit"
)]
pub(in crate::field_menu) fn sync_main_menu_page(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    root: Res<ScenarioRoot>,
    inventory: Res<ScenarioInventory>,
    state: Res<FieldMenuState>,
    game: Option<Res<GameState>>,
    walk_sheets: Res<PartyWalkSheets>,
    atlases: Res<Assets<TsxAtlasAsset>>,
    transport: Option<Res<TransportDomain>>,
    options: Option<Res<PlayerOptions>>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
    mut icons: Local<Option<MainCommandIcons>>,
    menu_roots: Query<Entity, With<FieldMenuRoot>>,
    pages: Query<Entity, With<FieldMenuMainPage>>,
) {
    let PageSync::Rebuild(PageRebuild { menu_root, font }) = begin_page_sync::<FieldMenuMainPage>(
        &mut commands,
        state.open && state.screen == FieldMenuScreen::Main && game.is_some(),
        // The switch overlay draws sprite frames, so it also rebuilds as those sheets finish loading.
        state.is_changed()
            || atlases.is_changed()
            || transport.as_ref().is_some_and(|domain| domain.is_changed())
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
    if icons.is_none()
        && let Some(path) = inventory.menu_icons.as_ref()
    {
        *icons = Some(MainCommandIcons::load(
            &asset_server,
            &root,
            path,
            &mut layouts,
        ));
    }
    let thumbnails = PartyWalkThumbnails::resolve(&walk_sheets, &atlases, &game, &inventory);
    commands.entity(menu_root).with_children(|parent| {
        let default = PlayerOptions::default();
        let options = options.as_deref().unwrap_or(&default);
        spawn_main_menu_page(
            parent,
            &font,
            icons.as_ref(),
            &state,
            &game,
            &thumbnails,
            transport
                .as_deref()
                .is_some_and(|domain| domain.any_convenience_unlocked(game.flags())),
            &options.bindings,
        );
    });
}

/// The idle down-facing frame of each party member's walk sheet, once its TSX has loaded.
type WalkSpriteFrame = (Handle<Image>, Handle<TextureAtlasLayout>);

#[derive(Default)]
pub(in crate::field_menu) struct PartyWalkThumbnails {
    frames: std::collections::BTreeMap<String, WalkSpriteFrame>,
    variants: Vec<(String, Option<WalkSpriteFrame>)>,
}

impl PartyWalkThumbnails {
    pub(in crate::field_menu) fn resolve(
        sheets: &PartyWalkSheets,
        atlases: &Assets<TsxAtlasAsset>,
        game: &GameState,
        inventory: &ScenarioInventory,
    ) -> Self {
        let mut thumbnails = Self::default();
        for member in game.party().members() {
            let selected_variant = if member.is_protagonist() {
                game.protagonist_sprite_variant()
            } else {
                None
            };
            let Some(atlas) = selected_variant
                .and_then(|id| sheets.variant(id))
                .or_else(|| sheets.sheet(member.id()))
                .and_then(|handle| atlases.get(handle))
            else {
                continue;
            };
            thumbnails.frames.insert(
                member.id().to_owned(),
                (atlas.image().clone(), atlas.layout().clone()),
            );
        }
        thumbnails.variants = inventory
            .protagonist_sprite_variants
            .iter()
            .map(|variant| {
                let frame = sheets
                    .variant(&variant.id)
                    .and_then(|handle| atlases.get(handle))
                    .map(|atlas| (atlas.image().clone(), atlas.layout().clone()));
                (variant.name.clone(), frame)
            })
            .collect();
        thumbnails
    }

    pub(in crate::field_menu) fn variant_frame(&self, index: usize) -> Option<ImageNode> {
        let (_, frame) = self.variants.get(index)?;
        let (image, layout) = frame.as_ref()?;
        Some(ImageNode::from_atlas_image(
            image.clone(),
            TextureAtlas {
                layout: layout.clone(),
                index: WALK_SHEET_IDLE_DOWN_TILE,
            },
        ))
    }

    pub(in crate::field_menu) fn frame(&self, member_id: &str) -> Option<ImageNode> {
        let (image, layout) = self.frames.get(member_id)?;
        Some(ImageNode::from_atlas_image(
            image.clone(),
            TextureAtlas {
                layout: layout.clone(),
                index: WALK_SHEET_IDLE_DOWN_TILE,
            },
        ))
    }
}

/// Edge of one square cell in the scenario's command icon sheet.
const MAIN_COMMAND_ICON_CELL: u32 = 64;
const MAIN_COMMAND_ICON_SIZE: f32 = 96.0;
const MAIN_SYSTEM_ICON_SIZE: f32 = 48.0;
const MAIN_SYSTEM_CARD_HEIGHT: f32 = 76.0;
/// Painted main-menu image opacity: 0.0 is invisible, 1.0 is fully opaque.
const MAIN_COMMAND_IMAGE_OPACITY: f32 = 0.7;

/// Painted command images in deck order, all from the menu icon directory.
const MAIN_COMMAND_IMAGES: [&str; MAIN_COMMANDS.len()] = [
    "media/images/icons/menu/status.png",
    "media/images/icons/menu/spells.png",
    "media/images/icons/menu/items.png",
    "media/images/icons/menu/quit.png",
    "media/images/icons/menu/save.png",
    "media/images/icons/menu/equipment.png",
    "media/images/icons/menu/quests.png",
    "media/images/icons/menu/party.png",
    "media/images/icons/menu/recipes.png",
    "media/images/icons/menu/battle.png",
    "media/images/icons/menu/options.png",
];

/// Painted command images, with the scenario's icon sheet as a fallback.
pub(in crate::field_menu) struct MainCommandIcons {
    image: Handle<Image>,
    layout: Handle<TextureAtlasLayout>,
    painted: [Option<Handle<Image>>; MAIN_COMMANDS.len()],
}

impl MainCommandIcons {
    fn load(
        asset_server: &AssetServer,
        root: &ScenarioRoot,
        path: &ScenarioRelativePath,
        layouts: &mut Assets<TextureAtlasLayout>,
    ) -> Self {
        let columns = MAIN_COMMANDS.len() as u32;
        Self {
            image: asset_server.load(root.resolve(path)),
            layout: layouts.add(TextureAtlasLayout::from_grid(
                UVec2::splat(MAIN_COMMAND_ICON_CELL),
                columns,
                1,
                None,
                None,
            )),
            painted: MAIN_COMMAND_IMAGES.map(|path| load_status_image(asset_server, root, path)),
        }
    }

    /// Keep painted artwork's original colors; tint only the monochrome sheet fallback.
    fn node(&self, command: &MainCommand, accent: Color) -> ImageNode {
        if let Some(image) = &self.painted[command.icon] {
            return ImageNode::new(image.clone())
                .with_color(Color::WHITE.with_alpha(MAIN_COMMAND_IMAGE_OPACITY));
        }
        ImageNode::from_atlas_image(
            self.image.clone(),
            TextureAtlas {
                layout: self.layout.clone(),
                index: command.icon,
            },
        )
        .with_color(accent)
    }
}

#[cfg(test)]
impl MainCommandIcons {
    pub(in crate::field_menu) fn test_stub() -> Self {
        Self {
            image: Handle::default(),
            layout: Handle::default(),
            painted: std::array::from_fn(|_| None),
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "the deck page takes the shared font, icons, state, party, thumbnails, atlas flag, and bindings"
)]
pub(in crate::field_menu) fn spawn_main_menu_page(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    icons: Option<&MainCommandIcons>,
    state: &FieldMenuState,
    game: &GameState,
    thumbnails: &PartyWalkThumbnails,
    show_atlas_hint: bool,
    bindings: &InputBindings,
) {
    parent
        .spawn((
            Node {
                width: percent(100),
                height: percent(100),
                min_height: px(0),
                flex_direction: FlexDirection::Column,
                row_gap: px(14),
                padding: UiRect::all(px(18)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(10)),
                ..default()
            },
            BackgroundColor(Color::srgba_u8(17, 19, 26, 230)),
            BorderColor::all(status_border()),
            FieldMenuMainPage,
            Name::new("Icon gallery field menu page"),
        ))
        .with_children(|page| {
            spawn_main_menu_header(page, font);
            page.spawn(Node {
                width: percent(100),
                min_height: px(0),
                flex_basis: px(0),
                flex_grow: 1.0,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|body| {
                spawn_main_commands_panel(body, font, icons, state);
            });
            spawn_status_text(
                page,
                main_page_hint(show_atlas_hint, bindings),
                font,
                15.0,
                status_muted(),
            );

            if state.mode == FieldMenuMode::QuitConfirm {
                spawn_field_menu_quit_modal(page, font, bindings);
            }
            if state.mode == FieldMenuMode::CharacterSwitch {
                spawn_field_menu_character_modal(page, font, state, game, thumbnails, bindings);
            }
        });
}

/// The deck footer. The arrows move the deck through raw keys and `M` closes it directly; the
/// Ember Atlas opens on the bound Travel action.
pub(in crate::field_menu) fn main_page_hint(
    show_atlas_hint: bool,
    bindings: &InputBindings,
) -> String {
    use HintKey::{Action, Fixed};

    let atlas: &[HintSegment<'_>] = if show_atlas_hint {
        &[(&[Action(AppAction::Travel)], "EMBER ATLAS")]
    } else {
        &[]
    };
    let segments = [
        &[(&[Fixed("ARROWS")][..], "SELECT"), (&[CONFIRM], "CONFIRM")][..],
        atlas,
        &[(&[Fixed("M"), BACK], "CLOSE")],
    ]
    .concat();
    menu_hint(bindings, &FIELD_MENU_HINTS, &segments)
}

pub(in crate::field_menu) fn spawn_main_menu_header(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
) {
    parent
        .spawn(Node {
            width: percent(100),
            height: px(64),
            flex_shrink: 0.0,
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
                    spawn_status_text(title, "FIELD MENU", font, 31.0, status_ink());
                    spawn_status_text(title, "PARTY COMMAND DECK", font, 14.0, status_muted());
                });
            spawn_status_text(
                header,
                format!("{:02} COMMANDS", MAIN_COMMANDS.len()),
                font,
                16.0,
                status_gold(),
            );
        });
}

pub(in crate::field_menu) fn spawn_main_commands_panel(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    icons: Option<&MainCommandIcons>,
    state: &FieldMenuState,
) {
    parent
        .spawn((
            Node {
                width: percent(100),
                max_width: px(MAIN_DECK_WIDTH),
                height: percent(100),
                min_height: px(0),
                flex_direction: FlexDirection::Column,
                row_gap: px(12),
                padding: UiRect::all(px(4)),
                border: UiRect::all(px(2)),
                border_radius: BorderRadius::all(px(6)),
                ..default()
            },
            BorderColor::all(status_border()),
            MainCommandsFrame,
            Name::new("Main command gallery"),
        ))
        .with_children(|panel| {
            spawn_status_text(panel, "ADVENTURE", font, 14.0, status_gold());
            panel
                .spawn((
                    Node {
                        width: percent(100),
                        min_height: px(0),
                        flex_basis: px(0),
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        row_gap: px(MAIN_DECK_COLUMN_GAP),
                        ..default()
                    },
                    Name::new("Adventure commands"),
                ))
                .with_children(|grid| {
                    for commands in &MAIN_COMMAND_GRID[..2] {
                        grid.spawn(Node {
                            width: percent(100),
                            min_height: px(0),
                            flex_basis: px(0),
                            flex_grow: 1.0,
                            column_gap: px(MAIN_DECK_COLUMN_GAP),
                            ..default()
                        })
                        .with_children(|row| {
                            for &index in *commands {
                                spawn_main_command_card(row, font, icons, state, index, false);
                            }
                        });
                    }
                });
            spawn_status_text(panel, "JOURNEY & SYSTEM", font, 14.0, status_gold());
            panel
                .spawn((
                    Node {
                        width: percent(100),
                        height: px(MAIN_SYSTEM_CARD_HEIGHT),
                        flex_shrink: 0.0,
                        column_gap: px(MAIN_DECK_COLUMN_GAP),
                        ..default()
                    },
                    Name::new("Journey & system commands"),
                ))
                .with_children(|row| {
                    for &index in MAIN_COMMAND_GRID[2] {
                        spawn_main_command_card(row, font, icons, state, index, true);
                    }
                });
        });
}

fn spawn_main_command_card(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    icons: Option<&MainCommandIcons>,
    state: &FieldMenuState,
    index: usize,
    compact: bool,
) {
    let command = &MAIN_COMMANDS[index];
    let selected = index == state.main_command_cursor();
    let accent = main_command_accent(index);
    let mut row = parent.spawn((
        Node {
            flex_basis: px(0),
            flex_grow: 1.0,
            min_width: px(0),
            min_height: px(0),
            flex_direction: if compact {
                FlexDirection::Row
            } else {
                FlexDirection::Column
            },
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            column_gap: px(12),
            row_gap: px(8),
            padding: UiRect::all(px(12)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(7)),
            ..default()
        },
        BackgroundColor(if selected {
            Color::srgba_u8(83, 55, 31, 238)
        } else {
            Color::srgba_u8(34, 34, 42, 245)
        }),
        BorderColor::all(if selected {
            status_border_active()
        } else {
            status_border()
        }),
        MainCommandRow,
        Name::new(format!("{} command", command.label)),
    ));
    if selected {
        row.insert(SelectedMainCommandRow);
    }
    row.with_children(|row| {
        let size = if compact {
            MAIN_SYSTEM_ICON_SIZE
        } else {
            MAIN_COMMAND_ICON_SIZE
        };
        spawn_main_command_image(row, font, icons, command, accent, size);
        row.spawn(Node {
            width: if compact { auto() } else { percent(100) },
            min_width: px(0),
            flex_direction: FlexDirection::Column,
            flex_grow: if compact { 1.0 } else { 0.0 },
            row_gap: px(6),
            ..default()
        })
        .with_children(|copy| {
            for (text, size, color) in [
                (
                    command.label,
                    if compact { 20.0 } else { 23.0 },
                    if selected {
                        status_gold()
                    } else {
                        status_ink()
                    },
                ),
                (command.description, 12.0, status_muted()),
            ] {
                copy.spawn((
                    Text::new(text),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(size),
                        ..default()
                    },
                    TextColor(color),
                    TextLayout::new(
                        if compact {
                            Justify::Left
                        } else {
                            Justify::Center
                        },
                        LineBreak::WordOrCharacter,
                    ),
                    Node {
                        width: percent(100),
                        ..default()
                    },
                ));
            }
        });
    });
}

fn spawn_main_command_image(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    icons: Option<&MainCommandIcons>,
    command: &MainCommand,
    accent: Color,
    size: f32,
) {
    let node = Node {
        width: px(size),
        height: px(size),
        flex_shrink: 0.0,
        ..default()
    };
    if let Some(icons) = icons {
        parent.spawn((node, icons.node(command, accent), MainCommandIcon));
    } else {
        parent
            .spawn(Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..node
            })
            .with_children(|badge| spawn_status_text(badge, command.badge, font, 28.0, accent));
    }
}

pub(in crate::field_menu) fn spawn_field_menu_quit_modal(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    bindings: &InputBindings,
) {
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.01, 0.03, 0.72)),
            FieldMenuQuitModal,
            Name::new("Quit game modal"),
        ))
        .with_children(|overlay| {
            overlay
                .spawn((
                    Node {
                        width: px(410),
                        min_height: px(170),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(12),
                        padding: UiRect::all(px(18)),
                        border: UiRect::all(px(2)),
                        border_radius: BorderRadius::all(px(7)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb_u8(22, 22, 28)),
                    BorderColor::all(status_border_active()),
                ))
                .with_children(|modal| {
                    modal.spawn(PagePanelTag(PagePanel::QuitConfirm));
                    spawn_status_text(modal, "QUIT GAME?", font, 14.0, status_gold());
                    spawn_section_rule(modal);
                    spawn_status_text(modal, "Exit to desktop?", font, 20.0, status_ink());
                    spawn_status_text(
                        modal,
                        "Unsaved progress will be lost.",
                        font,
                        14.0,
                        status_muted(),
                    );
                    spawn_section_rule(modal);
                    spawn_status_text(
                        modal,
                        menu_hint(
                            bindings,
                            &FIELD_MENU_HINTS,
                            &[
                                (&[CONFIRM, HintKey::Fixed("Y")], "CONFIRM"),
                                (&[BACK, HintKey::Fixed("N")], "CANCEL"),
                            ],
                        ),
                        font,
                        14.0,
                        status_gold(),
                    );
                });
        });
}

/// Roster overlay for choosing which member the World sprite follows.
///
/// Ports `switch_character_scene.render`: one row per member with their idle walk frame, and an
/// `ACTIVE` badge on whoever is currently controlled.
pub(in crate::field_menu) fn spawn_field_menu_character_modal(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    game: &GameState,
    thumbnails: &PartyWalkThumbnails,
    bindings: &InputBindings,
) {
    let has_choices = member_at(game, state.selected).is_some_and(|member| member.is_protagonist())
        && !thumbnails.variants.is_empty();
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.01, 0.03, 0.72)),
            FieldMenuCharacterModal,
            Name::new("Switch character modal"),
        ))
        .with_children(|overlay| {
            overlay
                .spawn((
                    Node {
                        width: px(if has_choices { 620 } else { 460 }),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(8),
                        padding: UiRect::all(px(18)),
                        border: UiRect::all(px(2)),
                        border_radius: BorderRadius::all(px(7)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb_u8(22, 22, 28)),
                    BorderColor::all(status_border_active()),
                ))
                .with_children(|modal| {
                    modal.spawn(PagePanelTag(PagePanel::CharacterSwitch));
                    spawn_status_text(modal, "SWITCH CHARACTER", font, 14.0, status_gold());
                    spawn_section_rule(modal);
                    for (index, member) in game.party().members().enumerate() {
                        let selected = index == state.selected;
                        let active = member.id() == game.controlled_member_id();
                        spawn_character_row(
                            modal,
                            font,
                            member.name(),
                            if selected && has_choices {
                                thumbnails.variant_frame(state.sprite_choice)
                            } else {
                                thumbnails.frame(member.id())
                            },
                            selected,
                            active,
                        );
                    }
                    if has_choices {
                        spawn_character_sprite_choices(modal, font, state, thumbnails);
                    }
                    spawn_section_rule(modal);
                    spawn_status_text(
                        modal,
                        if has_choices {
                            menu_hint(
                                bindings,
                                &MODAL_HINTS,
                                &[
                                    (&[UP_DOWN], "CHARACTER"),
                                    (&[PAGE], "SPRITE"),
                                    (&[CONFIRM], "APPLY"),
                                    (&[BACK], "CANCEL"),
                                ],
                            )
                        } else {
                            menu_hint(
                                bindings,
                                &FIELD_MENU_HINTS,
                                &[
                                    (&[UP_DOWN], "SELECT"),
                                    (&[CONFIRM], "CONFIRM"),
                                    (&[BACK], "CANCEL"),
                                ],
                            )
                        },
                        font,
                        14.0,
                        status_gold(),
                    );
                });
        });
}

fn spawn_character_sprite_choices(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    state: &FieldMenuState,
    thumbnails: &PartyWalkThumbnails,
) {
    spawn_section_rule(parent);
    spawn_status_text(parent, "SPRITE", font, 14.0, status_gold());
    parent
        .spawn(Node {
            width: percent(100),
            column_gap: px(10),
            ..default()
        })
        .with_children(|choices| {
            for (index, (name, _)) in thumbnails.variants.iter().enumerate() {
                let selected = state.sprite_choice == index;
                choices
                    .spawn((
                        Node {
                            flex_grow: 1.0,
                            flex_basis: px(0),
                            height: px(108),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            border: UiRect::all(px(if selected { 2 } else { 1 })),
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
                        Name::new(format!("Sprite choice {name}")),
                    ))
                    .with_children(|card| {
                        if let Some(frame) = thumbnails.variant_frame(index) {
                            card.spawn((
                                frame,
                                Node {
                                    width: px(80),
                                    height: px(80),
                                    ..default()
                                },
                            ));
                        }
                        spawn_status_text(
                            card,
                            name,
                            font,
                            17.0,
                            if selected {
                                status_gold()
                            } else {
                                status_muted()
                            },
                        );
                    });
            }
        });
}

fn spawn_character_row(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    name: &str,
    frame: Option<ImageNode>,
    selected: bool,
    active: bool,
) {
    parent
        .spawn((
            Node {
                width: percent(100),
                height: px(54),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(12),
                padding: UiRect::axes(px(8), px(6)),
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
        ))
        .with_children(|row| {
            let sprite_frame = Node {
                width: px(40),
                height: px(40),
                flex_shrink: 0.0,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                overflow: Overflow::clip(),
                ..default()
            };
            if let Some(frame) = frame {
                row.spawn((frame, sprite_frame));
            } else {
                // The sheet has not finished loading, or the member ships none.
                row.spawn(sprite_frame).with_children(|placeholder| {
                    spawn_status_text(placeholder, member_emblem(name), font, 15.0, status_muted());
                });
            }
            spawn_status_text(
                row,
                name,
                font,
                19.0,
                if selected {
                    status_ink()
                } else {
                    status_muted()
                },
            );
            row.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            if active {
                spawn_status_text(
                    row,
                    "ACTIVE",
                    font,
                    13.0,
                    if selected {
                        status_gold()
                    } else {
                        status_faint()
                    },
                );
            }
        });
}

pub(in crate::field_menu) fn main_command_accent(index: usize) -> Color {
    match index {
        0 => status_teal(),
        1 => status_violet(),
        2 => status_ember(),
        3 => status_gold(),
        4 => Color::srgb_u8(91, 143, 183),
        5 => Color::srgb_u8(124, 158, 116),
        _ => Color::srgb_u8(190, 72, 66),
    }
}

#[cfg(test)]
mod appearance_tests {
    use super::*;

    #[test]
    fn gallery_renders_eight_large_icons_and_a_separate_save_settings_quit_group() {
        let mut app = App::new();
        app.insert_resource(crate::save_data::tests::fixture_game());
        app.add_systems(Update, |mut commands: Commands, game: Res<GameState>| {
            commands.spawn(Node::default()).with_children(|parent| {
                spawn_main_menu_page(
                    parent,
                    &Handle::default(),
                    Some(&MainCommandIcons::test_stub()),
                    &FieldMenuState {
                        selected: 5,
                        ..default()
                    },
                    &game,
                    &PartyWalkThumbnails::default(),
                    false,
                    &InputBindings::default(),
                );
            });
        });
        app.update();
        let world = app.world_mut();
        let groups = world
            .query::<(&Name, &Children)>()
            .iter(world)
            .filter(|(name, _)| {
                matches!(
                    name.as_str(),
                    "Adventure commands" | "Journey & system commands"
                )
            })
            .map(|(name, children)| (name.to_string(), children.iter().collect::<Vec<_>>()))
            .collect::<Vec<_>>();
        assert_eq!(groups.len(), 2);
        for (name, children) in groups {
            if name == "Adventure commands" {
                let names = children
                    .into_iter()
                    .map(|row| {
                        world
                            .get::<Children>(row)
                            .unwrap()
                            .iter()
                            .map(|card| world.get::<Name>(card).unwrap().to_string())
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    names,
                    [
                        [
                            "Status command",
                            "Spells command",
                            "Items command",
                            "Equipment command"
                        ],
                        [
                            "Quests command",
                            "Character command",
                            "Recipes command",
                            "Battle command"
                        ],
                    ]
                );
            } else {
                assert_eq!(
                    children
                        .into_iter()
                        .map(|card| world.get::<Name>(card).unwrap().to_string())
                        .collect::<Vec<_>>(),
                    ["Save command", "Settings command", "Quit command"]
                );
            }
        }
        let sizes = world
            .query_filtered::<&Node, With<MainCommandIcon>>()
            .iter(world)
            .map(|node| (node.width, node.height))
            .collect::<Vec<_>>();
        assert_eq!(
            sizes
                .iter()
                .filter(|&&size| size == (px(96), px(96)))
                .count(),
            8
        );
        assert_eq!(
            sizes
                .iter()
                .filter(|&&size| size == (px(48), px(48)))
                .count(),
            3
        );
        let selected = world
            .query_filtered::<&Name, With<SelectedMainCommandRow>>()
            .iter(world)
            .map(|name| name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(selected, ["Equipment command"]);
    }

    #[test]
    fn main_menu_images_are_unique_assets_from_the_menu_directory() {
        let asset_root = crate::test_support::scenario_package_dir();
        let mut paths = std::collections::BTreeSet::new();
        for path in MAIN_COMMAND_IMAGES {
            assert!(path.starts_with("media/images/icons/menu/"), "{path}");
            assert!(paths.insert(path), "duplicate main-menu image: {path}");
            let bytes = std::fs::read(asset_root.join(path)).expect("main-menu image must exist");
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "{path}");
        }
    }

    #[test]
    fn character_overlay_shows_the_three_sprite_choices_and_controls() {
        let mut app = App::new();
        app.insert_resource(crate::save_data::tests::fixture_game());
        app.add_systems(Update, |mut commands: Commands, game: Res<GameState>| {
            let state = FieldMenuState {
                open: true,
                mode: FieldMenuMode::CharacterSwitch,
                sprite_choice: 1,
                ..default()
            };
            let thumbnails = PartyWalkThumbnails {
                variants: ["Armored", "Classic", "Traveler"]
                    .into_iter()
                    .map(|name| (name.to_owned(), None))
                    .collect(),
                ..default()
            };
            commands.spawn(Node::default()).with_children(|parent| {
                spawn_field_menu_character_modal(
                    parent,
                    &Handle::default(),
                    &state,
                    &game,
                    &thumbnails,
                    &InputBindings::default(),
                );
            });
        });
        app.update();
        let world = app.world_mut();
        let names = world
            .query::<&Name>()
            .iter(world)
            .map(|name| name.as_str().to_owned())
            .collect::<Vec<_>>();
        for name in ["Armored", "Classic", "Traveler"] {
            assert!(names.contains(&format!("Sprite choice {name}")));
        }
        let text = world
            .query::<&Text>()
            .iter(world)
            .map(|text| text.0.clone())
            .collect::<Vec<_>>();
        assert!(text.iter().any(|line| line.contains("LEFT/RIGHT SPRITE")));
        assert!(text.iter().any(|line| line.contains("ESC CANCEL")));
        assert!(
            world
                .resource::<GameState>()
                .protagonist_sprite_variant()
                .is_none()
        );
    }
}
