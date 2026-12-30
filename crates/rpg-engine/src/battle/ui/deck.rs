//! Party, commands, paged spells and scrolling items.
use super::*;
use crate::battle::SPELL_PAGE_SIZE;
use crate::{
    menu_chrome::{ScrollIndicator, ScrollMemory, scroll_list_node, spawn_scroll_list},
    scenario_class::{Ability, AbilityElement, AbilityKind, BuffEffect, UtilityAbility},
};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};

pub(super) const DETAIL_WIDTH: f32 = 216.0;
pub(super) const SPELL_FRAME_WIDTH: f32 = 254.0;
/// Change only these alpha values to calibrate the two translucent surfaces.
pub(super) const LOG_OVERLAY_OPACITY: f32 = 0.60;

const LOG_WIDTH: f32 = 282.0;
const VISIBLE_ROWS: usize = 4;
const ROW_HEIGHT: f32 = 61.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SpellGroup {
    #[default]
    Fire,
    Water,
    Wind,
    Earth,
    Holy,
    Heal,
    Utility,
}

impl SpellGroup {
    fn label(self) -> &'static str {
        match self {
            Self::Fire => "Fire",
            Self::Water => "Water",
            Self::Wind => "Wind",
            Self::Earth => "Earth",
            Self::Holy => "Holy",
            Self::Heal => "Heal",
            Self::Utility => "Utility",
        }
    }

    pub(super) fn of(ability: &Ability) -> Self {
        // Healing is a purpose, including holy healing; it must never disappear into Holy.
        let element = match &ability.kind {
            AbilityKind::Heal(_) => return Self::Heal,
            AbilityKind::Utility(UtilityAbility::RemoveStatus { .. }) => return Self::Heal,
            AbilityKind::Buff(value) if matches!(value.effect, BuffEffect::Regeneration(_)) => {
                return Self::Heal;
            }
            AbilityKind::Spell(value) => Some(value.element),
            AbilityKind::Buff(value) => value.element,
            _ => None,
        };
        match element {
            Some(AbilityElement::Fire) => Self::Fire,
            Some(AbilityElement::Water) => Self::Water,
            Some(AbilityElement::Wind) => Self::Wind,
            Some(AbilityElement::Earth) => Self::Earth,
            Some(AbilityElement::Holy) => Self::Holy,
            None => Self::Utility,
        }
    }
}

#[derive(Default, Resource)]
pub(super) struct BattleDeck {
    page: usize,
    pages: Vec<Vec<usize>>,
    has_favorites: bool,
    last: std::collections::HashMap<String, (usize, usize)>,
    /// 0 = left, 1 = right, 2 = hidden. History continues recording in every position.
    pub(super) log_position: u8,
    pointer_confirm: bool,
    scroll: ScrollMemory,
}

impl BattleDeck {
    fn choices(&self) -> &[usize] {
        self.pages.get(self.page).map_or(&[], Vec::as_slice)
    }
    pub(super) fn open(&mut self, state: &mut BattleState, favorites: &[String]) {
        let all = state.battle_ability_indices();
        self.pages.clear();
        self.page = 0;
        self.has_favorites = false;
        let Some(actor) = state.active() else { return };
        let mut pinned = Vec::new();
        for id in favorites.iter().take(SPELL_PAGE_SIZE) {
            if let Some(&index) = all.iter().find(|&&i| actor.abilities[i].id == *id)
                && !pinned.contains(&index)
            {
                pinned.push(index);
            }
        }
        if !pinned.is_empty() && all.len() > SPELL_PAGE_SIZE {
            self.pages.push(pinned);
            self.has_favorites = true;
        }
        self.pages
            .extend(all.chunks(SPELL_PAGE_SIZE).map(<[usize]>::to_vec));
        let (page, row) = self.last.get(&actor.id).copied().unwrap_or_default();
        if page < self.pages.len() {
            self.page = page;
        }
        self.select(state, row);
    }
    fn select(&self, state: &mut BattleState, row: usize) {
        let choices = self.choices();
        if let Some(next) = choices.get(row).or(choices.first()) {
            state.ability_index = state
                .battle_ability_indices()
                .iter()
                .position(|i| i == next)
                .unwrap_or_default();
        }
    }
    pub(super) fn remember(&mut self, state: &BattleState) {
        if let Some(actor) = state.active() {
            self.last.insert(
                actor.id.clone(),
                (self.page, self.selected(state, self.choices())),
            );
        }
    }
    pub(super) fn move_page(&mut self, state: &mut BattleState, delta: isize) {
        if self.pages.len() > 1 {
            self.page = wrap_index(self.page, delta, self.pages.len());
            self.select(state, 0);
        }
    }
    pub(super) fn move_spell(&self, state: &mut BattleState, delta: isize) {
        let choices = self.choices();
        if !choices.is_empty() {
            self.select(
                state,
                wrap_index(self.selected(state, choices), delta, choices.len()),
            );
        }
    }
    fn selected(&self, state: &BattleState, choices: &[usize]) -> usize {
        let all = state.battle_ability_indices();
        all.get(state.ability_index)
            .and_then(|selected| choices.iter().position(|index| index == selected))
            .unwrap_or(0)
    }

    pub(super) fn take_pointer_confirm(&mut self) -> bool {
        std::mem::take(&mut self.pointer_confirm)
    }
}

#[derive(Component)]
pub(super) struct PageButton(isize);
#[derive(Component)]
pub(super) struct Picker;
#[derive(Component)]
pub(super) struct PickerRow(usize);
#[derive(Component)]
pub(super) struct LogOverlay;
#[derive(Component)]
pub(super) struct PartyLevel(pub(super) usize);
#[derive(Component)]
pub(super) struct ExperienceFill(usize);
#[derive(Component)]
pub(super) struct ExperienceText(usize);

pub(super) fn spawn_panels(
    parent: &mut ChildSpawnerCommands<'_>,
    entry: &BattleEntry,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    asset_server: &AssetServer,
    root: &ScenarioRoot,
    font: &Handle<Font>,
) {
    let party: Vec<_> = entry
        .participants
        .iter()
        .filter(|actor| actor.side == BattleSide::Party)
        .collect();
    parent
        .spawn(Node {
            width: percent(100),
            flex_grow: 1.0,
            min_height: px(298),
            padding: UiRect::all(px(8)),
            column_gap: px(8),
            ..default()
        })
        .with_children(|bottom| {
            bottom
                .spawn(Node {
                    width: px(party_panel_width()),
                    height: percent(100),
                    flex_shrink: 0.0,
                    flex_direction: FlexDirection::Column,
                    row_gap: px(8),
                    ..default()
                })
                .with_children(|left| {
                    left.spawn(Node {
                        width: percent(100),
                        flex_grow: 1.0,
                        ..default()
                    })
                    .with_children(|party_row| {
                        spawn_party_cards(
                            party_row,
                            &party,
                            game,
                            catalog,
                            asset_server,
                            root,
                            font,
                        );
                    });
                    spawn_command_rows(left, font);
                });
            bottom.spawn((
                Node {
                    width: px(SPELL_FRAME_WIDTH + DETAIL_WIDTH + 8.),
                    height: percent(100),
                    column_gap: px(8.),
                    flex_shrink: 0.,
                    ..default()
                },
                Picker,
            ));
        });
}
pub(super) fn spawn_log_overlay(parent: &mut ChildSpawnerCommands<'_>, font: &Handle<Font>) {
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: px(LOG_WIDTH),
                height: px(ENEMY_AREA_HEIGHT),
                padding: UiRect::axes(px(15), px(13)),
                ..default()
            },
            BackgroundColor(Color::srgba(
                22.0 / 255.0,
                22.0 / 255.0,
                28.0 / 255.0,
                LOG_OVERLAY_OPACITY,
            )),
            ZIndex(2),
            LogOverlay,
        ))
        .with_children(spawn_message_log);
    // Keep prompts visible even when the player hides the history overlay.
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(10),
                bottom: px(298),
                width: px(485),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                ..default()
            },
            ZIndex(3),
        ))
        .with_children(|prompt| {
            spawn_battle_text(prompt, "", font, 12.0, battle_ink(), Justify::Right)
                .insert(BattleMessageText);
            spawn_battle_text(prompt, "", font, 12.0, battle_violet(), Justify::Right)
                .insert(BattleTargetText);
            spawn_battle_text(
                prompt,
                "L  LOG: LEFT / RIGHT / HIDE",
                font,
                10.0,
                battle_ink(),
                Justify::Right,
            );
        });
}

pub(super) fn sync_log_overlay(
    deck: Option<Res<BattleDeck>>,
    mut overlays: Query<&mut Node, With<LogOverlay>>,
) {
    let Some(deck) = deck else { return };
    if !deck.is_changed() {
        return;
    }
    for mut node in &mut overlays {
        node.display = if deck.log_position == 2 {
            Display::None
        } else {
            Display::Flex
        };
        node.left = if deck.log_position == 1 {
            Val::Auto
        } else {
            px(0)
        };
        node.right = if deck.log_position == 1 {
            px(0)
        } else {
            Val::Auto
        };
    }
}

#[derive(Component)]
pub(super) struct ListFrame;
pub(super) fn pulse_focused_frames(
    state: Option<Res<BattleState>>,
    time: Res<Time>,
    mut frames: Query<&mut BorderColor, With<ListFrame>>,
) {
    if state.is_some_and(|s| matches!(s.phase, BattlePhase::Ability | BattlePhase::Item)) {
        for mut border in &mut frames {
            border.set_all(crate::menu_chrome::pulsing_border(
                time.elapsed_secs(),
                battle_border(),
            ));
        }
    }
}
pub(super) fn sync_picker(
    mut commands: Commands,
    state: Option<Res<BattleState>>,
    deck: Option<Res<BattleDeck>>,
    assets: Option<Res<BattleAssetState>>,
    pickers: Query<(Entity, Option<&Children>), With<Picker>>,
) {
    let (Some(state), Some(deck), Some(assets)) = (state, deck, assets) else {
        return;
    };
    if !state.is_changed() && !deck.is_changed() {
        return;
    }
    let abilities = state.phase == BattlePhase::Ability
        || (state.phase == BattlePhase::Target && state.pending_ability.is_some());
    let items = state.phase == BattlePhase::Item
        || (state.phase == BattlePhase::Target && state.pending_item.is_some());
    for (picker, children) in &pickers {
        if let Some(children) = children {
            for child in children.iter() {
                commands.entity(child).despawn();
            }
        }
        commands.entity(picker).with_children(|panel| {
            if abilities {
                spawn_spells(panel, &state, &deck, &assets.font);
                return;
            }
            panel
                .spawn(frame(SPELL_FRAME_WIDTH + DETAIL_WIDTH + 8., 8.))
                .insert(ListFrame)
                .with_children(|list| {
                    if items {
                        let window = deck.scroll.window(
                            "battle-items",
                            state.item_index,
                            state.item_choices.len(),
                            VISIBLE_ROWS,
                        );
                        spawn_scroll_list(list, window, scroll_list_node(6.), |list| {
                            for index in window.indices() {
                                if let Some(item) = state.item_choices.get(index) {
                                    spawn_item_row(
                                        list,
                                        item,
                                        index,
                                        state.item_index == index,
                                        &assets.font,
                                    );
                                }
                            }
                        });
                    } else {
                        let text = match state.phase {
                            BattlePhase::Command => "Choose an action.",
                            BattlePhase::Victory | BattlePhase::Rewards => "Victory",
                            BattlePhase::Target => "Choose a target.",
                            _ => "",
                        };
                        spawn_battle_text(
                            list,
                            text,
                            &assets.font,
                            16.,
                            battle_ink(),
                            Justify::Left,
                        );
                    }
                });
        });
    }
}
fn frame(width: f32, padding: f32) -> impl Bundle {
    (
        Node {
            width: px(width),
            height: percent(100),
            flex_shrink: 0.,
            padding: UiRect::horizontal(px(padding)),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(6)),
            flex_direction: FlexDirection::Column,
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(battle_panel().with_alpha(1.)),
        BorderColor::all(battle_border()),
    )
}
fn spawn_spells(
    parent: &mut ChildSpawnerCommands<'_>,
    state: &BattleState,
    deck: &BattleDeck,
    font: &Handle<Font>,
) {
    let Some(actor) = state.active() else { return };
    let choices = deck.choices();
    let selected = deck.selected(state, choices);
    let gold = battle_border_active();
    let violet = Color::srgb_u8(196, 181, 223);
    parent
        .spawn((frame(SPELL_FRAME_WIDTH, 5.), ListFrame))
        .with_children(|list| {
            list.spawn(Node {
                height: px(36),
                flex_shrink: 0.,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceEvenly,
                ..default()
            })
            .with_children(|header| {
                let offset = usize::from(deck.has_favorites);
                for (delta, label) in [(-1, "‹"), (1, "›")] {
                    if delta == 1 {
                        let title = if deck.page < offset {
                            crate::spell_images::favorite_star(header);
                            "FAVORITES".to_string()
                        } else {
                            format!(
                                "ALL SPELLS   {} / {}",
                                deck.page + 1 - offset,
                                deck.pages.len() - offset
                            )
                        };
                        spawn_battle_text(header, title, font, 16., gold, Justify::Center);
                    }
                    if deck.pages.len() > 1 {
                        spawn_battle_text(header, label, font, 26., gold, Justify::Center).insert(
                            (
                                PageButton(delta),
                                Node {
                                    width: px(38),
                                    ..default()
                                },
                            ),
                        );
                    }
                }
            });
            for (row, &i) in choices.iter().enumerate() {
                let a = &actor.abilities[i];
                let affordable = actor.mana >= a.mp_cost;
                spawn_picker_row(list, row, row == selected)
                    .insert(Node {
                        height: px(34),
                        padding: UiRect::horizontal(px(4)),
                        column_gap: px(8),
                        ..row_node()
                    })
                    .with_children(|line| {
                        crate::spell_images::spawn_spell_image(line, &a.id, ABILITY_ICON_SIZE);
                        spawn_battle_text(
                            line,
                            &a.name,
                            font,
                            18.,
                            battle_ink().with_alpha(if affordable { 1. } else { 0.5 }),
                            Justify::Left,
                        )
                        .insert((
                            Node {
                                flex_grow: 1.,
                                min_width: px(0),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                            TextLayout::new(Justify::Left, LineBreak::NoWrap),
                        ));
                        spawn_battle_text(
                            line,
                            format!("{} MP", a.mp_cost),
                            font,
                            16.,
                            if affordable {
                                violet
                            } else {
                                Color::srgb_u8(219, 132, 117)
                            },
                            Justify::Right,
                        )
                        .insert(Node {
                            flex_shrink: 0.,
                            ..default()
                        });
                    });
            }
        });
    let Some(&i) = choices.get(selected) else {
        return;
    };
    let a = &actor.abilities[i];
    parent
        .spawn(frame(DETAIL_WIDTH, 12.))
        .with_children(|detail| {
            detail
                .spawn(Node {
                    width: percent(100),
                    height: px(94),
                    flex_shrink: 0.,
                    align_items: AlignItems::End,
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|art| {
                    crate::spell_images::spawn_ranked_spell_icon(
                        art,
                        &a.id,
                        actor.ability_rank(i),
                        84.,
                        font,
                    );
                });
            spawn_battle_text(detail, &a.name, font, 22., battle_ink(), Justify::Center);
            spawn_battle_text(
                detail,
                SpellGroup::of(a).label().to_uppercase(),
                font,
                14.,
                gold,
                Justify::Center,
            );
            let size = if a.description.chars().count() > 80 {
                14.
            } else {
                16.
            };
            spawn_battle_text(
                detail,
                &a.description,
                font,
                size,
                battle_ink(),
                Justify::Center,
            )
            .insert(Node {
                flex_grow: 1.,
                min_height: px(0),
                overflow: Overflow::clip(),
                margin: UiRect::top(px(5)),
                ..default()
            });
            detail
                .spawn((
                    Node {
                        height: px(35),
                        flex_shrink: 0.,
                        border: UiRect::top(px(1)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    },
                    BorderColor::all(battle_border()),
                ))
                .with_children(|footer| {
                    spawn_battle_text(
                        footer,
                        target_label(a),
                        font,
                        15.,
                        battle_ink(),
                        Justify::Left,
                    );
                    let mp = actor.mana.checked_sub(a.mp_cost).map_or_else(
                        || "Low MP".into(),
                        |left| format!("MP {} > {left}", actor.mana),
                    );
                    spawn_battle_text(footer, mp, font, 14., violet, Justify::Right);
                });
        });
}
fn row_node() -> Node {
    Node {
        width: percent(100),
        height: px(ROW_HEIGHT),
        flex_shrink: 0.0,
        padding: UiRect::all(px(4)),
        border: UiRect::all(px(1)),
        border_radius: BorderRadius::all(px(4)),
        column_gap: px(6),
        align_items: AlignItems::Center,
        ..default()
    }
}

fn target_label(ability: &Ability) -> &'static str {
    if let AbilityKind::Spell(value) = &ability.kind {
        match value.target {
            crate::scenario_class::AbilityTarget::AllEnemies => return "All enemies",
            crate::scenario_class::AbilityTarget::GroupEnemies => return "Enemy group",
            _ => {}
        }
    }
    match target_plan(ability) {
        AbilityTargetPlan::Select {
            group: TargetGroup::Enemy,
            ..
        } => "One enemy",
        AbilityTargetPlan::Select { .. } => "One ally",
        AbilityTargetPlan::All {
            side: BattleSide::Enemy,
            ..
        } => "Enemy group",
        AbilityTargetPlan::All { .. } => "All allies",
        AbilityTargetPlan::SelfTarget => "Self",
    }
}

/// The shared shell of every picker row; callers fill in the contents.
fn spawn_picker_row<'a>(
    parent: &'a mut ChildSpawnerCommands<'_>,
    index: usize,
    selected: bool,
) -> EntityCommands<'a> {
    parent.spawn((
        row_node(),
        BackgroundColor(if selected {
            battle_row_active()
        } else {
            battle_row()
        }),
        BorderColor::all(if selected {
            battle_border_active()
        } else {
            battle_row_border()
        }),
        PickerRow(index),
    ))
}

/// The square, non-shrinking box an icon sits in at the start of a picker row.
fn picker_icon_node(size: f32) -> Node {
    Node {
        width: px(size),
        height: px(size),
        flex_shrink: 0.0,
        ..default()
    }
}

fn spawn_item_row(
    parent: &mut ChildSpawnerCommands<'_>,
    item: &BattleItemChoice,
    index: usize,
    selected: bool,
    font: &Handle<Font>,
) {
    spawn_picker_row(parent, index, selected).with_children(|row| {
        row.spawn((
            crate::item_images::ItemIcon::new(&item.id),
            picker_icon_node(36.0),
        ));
        spawn_battle_text(row, &item.name, font, 16.0, battle_ink(), Justify::Left).insert(Node {
            flex_grow: 1.0,
            ..default()
        });
        spawn_battle_text(
            row,
            format!("×{}", item.quantity),
            font,
            16.0,
            battle_ink(),
            Justify::Right,
        );
    });
}

#[derive(SystemParam)]
pub(super) struct DeckPointer<'w, 's> {
    pointer: Option<Res<'w, crate::gameplay_canvas::pointer::CanvasPointer>>,
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    wheel: MessageReader<'w, 's, MouseWheel>,
    pages: Query<
        'w,
        's,
        (
            &'static PageButton,
            &'static ComputedNode,
            &'static UiGlobalTransform,
        ),
    >,
    rows: Query<
        'w,
        's,
        (
            &'static PickerRow,
            &'static ComputedNode,
            &'static UiGlobalTransform,
        ),
    >,
    commands: Query<
        'w,
        's,
        (
            &'static BattleCommandRow,
            &'static ComputedNode,
            &'static UiGlobalTransform,
        ),
    >,
    pickers: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform), With<Picker>>,
    arrows: Query<
        'w,
        's,
        (
            &'static ScrollIndicator,
            &'static ComputedNode,
            &'static UiGlobalTransform,
        ),
    >,
}

pub(super) fn handle_pointer(
    mut input: DeckPointer,
    state: Option<ResMut<BattleState>>,
    deck: Option<ResMut<BattleDeck>>,
) {
    let (Some(mut state), Some(mut deck)) = (state, deck) else {
        input.wheel.clear();
        return;
    };
    if input
        .keys
        .as_ref()
        .is_some_and(|keys| keys.just_pressed(KeyCode::KeyL))
    {
        deck.log_position = (deck.log_position + 1) % 3;
    }
    let wheel: f32 = input
        .wheel
        .read()
        .map(|event| {
            event.y
                * if event.unit == MouseScrollUnit::Line {
                    1.0
                } else {
                    1.0 / 40.0
                }
        })
        .sum();
    let Some(pointer) = input.pointer.as_deref() else {
        return;
    };
    if wheel != 0.0
        && input
            .pickers
            .iter()
            .any(|(node, transform)| pointer.is_over(node, transform))
    {
        let delta = if wheel < 0.0 { 1 } else { -1 };
        if state.phase == BattlePhase::Ability {
            deck.move_spell(&mut state, delta);
        } else if state.phase == BattlePhase::Item {
            state.item_index = wrap_index(state.item_index, delta, state.item_choices.len());
        }
    }
    if !pointer.just_clicked() {
        return;
    }
    if matches!(state.phase, BattlePhase::Ability | BattlePhase::Item) {
        for (arrow, node, transform) in &input.arrows {
            if !pointer.is_over(node, transform) {
                continue;
            }
            let delta = match arrow {
                ScrollIndicator::Up => -1,
                ScrollIndicator::Down => 1,
                ScrollIndicator::Thumb => continue,
            };
            if state.phase == BattlePhase::Ability {
                deck.move_spell(&mut state, delta);
            } else if !state.item_choices.is_empty() {
                state.item_index = wrap_index(state.item_index, delta, state.item_choices.len());
            }
            return;
        }
    }
    if matches!(
        state.phase,
        BattlePhase::Command | BattlePhase::Ability | BattlePhase::Item
    ) {
        for (command, node, transform) in &input.commands {
            if pointer.is_over(node, transform) {
                state.command_index = command.0;
                state.phase = BattlePhase::Command;
                deck.pointer_confirm = true;
                return;
            }
        }
    }
    if state.phase == BattlePhase::Ability {
        for (button, node, transform) in &input.pages {
            if pointer.is_over(node, transform) {
                deck.move_page(&mut state, button.0);
                return;
            }
        }
    }
    if matches!(state.phase, BattlePhase::Ability | BattlePhase::Item) {
        for (row, node, transform) in &input.rows {
            if !pointer.is_over(node, transform) {
                continue;
            }
            if state.phase == BattlePhase::Ability {
                if let Some(choice) = deck.choices().get(row.0) {
                    state.ability_index = state
                        .battle_ability_indices()
                        .iter()
                        .position(|index| index == choice)
                        .unwrap_or(0);

                    deck.pointer_confirm = true;
                }
            } else {
                state.item_index = row.0;
                deck.pointer_confirm = true;
            }
            return;
        }
    }
}

fn progress(member: &crate::runtime_member::RuntimeMember, catalog: &FieldMenuCatalog) -> f32 {
    if member.experience_next() == 0 {
        return 100.0;
    }
    let floor = if member.level() <= 1 {
        0
    } else {
        catalog.class(member.class_id()).map_or(0, |class| {
            crate::runtime_member::experience_required(class, member.level())
        })
    };
    meter_percent(
        member.experience().saturating_sub(floor),
        member.experience_next().saturating_sub(floor),
    )
}

pub(super) fn spawn_experience(
    parent: &mut ChildSpawnerCommands<'_>,
    index: usize,
    id: &str,
    game: &GameState,
    catalog: &FieldMenuCatalog,
    font: &Handle<Font>,
) {
    let fraction = game
        .party()
        .member(id)
        .map_or(0.0, |member| progress(member, catalog));
    parent
        .spawn((
            Node {
                width: percent(100),
                height: px(14),
                flex_shrink: 0.0,
                position_type: PositionType::Relative,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::srgb_u8(48, 43, 35)),
        ))
        .with_children(|bar| {
            bar.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    width: percent(fraction),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(Color::srgb_u8(167, 133, 69)),
                ExperienceFill(index),
            ));
            spawn_battle_text(
                bar,
                format!("EXP {fraction:.0}%"),
                font,
                10.0,
                battle_ink(),
                Justify::Center,
            )
            .insert(ExperienceText(index));
        });
}

pub(super) fn sync_progress(
    game: Option<Res<GameState>>,
    catalog: Res<FieldMenuCatalog>,
    state: Option<Res<BattleState>>,
    mut levels: Query<(&PartyLevel, &mut Text), Without<ExperienceText>>,
    mut fills: Query<(&ExperienceFill, &mut Node)>,
    mut labels: Query<(&ExperienceText, &mut Text), Without<PartyLevel>>,
) {
    let (Some(game), Some(state)) = (game, state) else {
        return;
    };
    if !game.is_changed() && !state.is_added() {
        return;
    }
    let member_at = |index| {
        state
            .actor(CombatantKey::party(index))
            .and_then(|actor| game.party().member(&actor.id))
    };
    for (marker, mut text) in &mut levels {
        if let Some(member) = member_at(marker.0) {
            text.0 = format!("Lv {}", member.level());
        }
    }
    for (marker, mut node) in &mut fills {
        if let Some(member) = member_at(marker.0) {
            node.width = percent(progress(member, &catalog));
        }
    }
    for (marker, mut text) in &mut labels {
        if let Some(member) = member_at(marker.0) {
            text.0 = if member.experience_next() == 0 {
                "MAX LEVEL".to_owned()
            } else {
                format!("EXP {:.0}%", progress(member, &catalog))
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::tests::{actor, state_with};

    fn ability(id: &str) -> Ability {
        let catalog = FieldMenuCatalog::production_class_fixture();
        ["cleric", "hero", "rogue", "sorcerer", "warrior"]
            .into_iter()
            .find_map(|class| {
                catalog
                    .class(class)?
                    .abilities
                    .iter()
                    .find(|ability| ability.id == id)
                    .cloned()
            })
            .unwrap_or_else(|| panic!("missing authored ability {id}"))
    }

    fn state(ids: &[&str]) -> BattleState {
        let mut caster = actor(BattleSide::Party, 0, 100, 100);
        caster.abilities = ids.iter().map(|id| ability(id)).collect();
        state_with(vec![caster])
    }

    #[test]
    fn healing_and_recovery_take_priority_over_their_element_or_effect_kind() {
        for id in [
            "heal",
            "heal_all",
            "revive",
            "kindred_light",
            "cure",
            "regen",
        ] {
            assert_eq!(SpellGroup::of(&ability(id)), SpellGroup::Heal, "{id}");
        }
        assert_eq!(SpellGroup::of(&ability("barrier")), SpellGroup::Holy);
        assert_eq!(SpellGroup::of(&ability("taunt")), SpellGroup::Utility);
        assert_eq!(SpellGroup::of(&ability("fireball")), SpellGroup::Fire);
    }

    #[test]

    fn favorites_page_preserves_real_indices_and_wraps() {
        let mut state = state(&[
            "fireball",
            "fire_bolt",
            "flame_burst",
            "flame_wall",
            "meteor",
            "aqua_shot",
            "ice_storm",
            "blizzard",
        ]);
        let mut deck = BattleDeck::default();
        deck.open(&mut state, &["blizzard".into(), "fireball".into()]);
        assert_eq!(deck.choices(), [7, 0]);
        assert_eq!(state.ability_index, 7);
        deck.move_spell(&mut state, -1);
        assert_eq!(state.ability_index, 0);
        deck.move_page(&mut state, 1);
        assert_eq!(deck.choices(), [0, 1, 2, 3, 4, 5, 6]);
        deck.move_page(&mut state, 1);
        assert_eq!(deck.choices(), [7]);
        deck.move_page(&mut state, 1);
        assert_eq!(deck.choices(), [7, 0]);
    }
}
