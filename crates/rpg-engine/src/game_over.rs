//! Retry, native-load, and title routing after total party defeat.

use bevy::{prelude::*, ui::ColorStop};

use crate::{
    action_input::{ActionState, AppAction},
    app_state::{AppState, AppStateTransitionRequest},
    encounter::BattleEntry,
    game_state::GameState,
    gameplay_canvas::fixed_gameplay_camera,
    save_ui::OpenTitleLoadPicker,
    scenario_inventory::ScenarioInventory,
    scenario_path::ScenarioRelativePath,
    scenario_root::ScenarioRoot,
    sfx_cue::{MenuSfx, PlaySfx},
    ui_theme::UiTheme,
};

const OPTIONS: [(&str, &str); 3] = [
    ("Retry Battle", "Start this battle again"),
    ("Load Game", "Choose a saved game"),
    ("Title Screen", "Return to the main menu"),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GameOverAction {
    Retry,
    Load,
    Title,
}

const fn selected_action(selected: usize) -> GameOverAction {
    match selected {
        0 => GameOverAction::Retry,
        1 => GameOverAction::Load,
        _ => GameOverAction::Title,
    }
}

pub(crate) struct GameOverPlugin;

impl Plugin for GameOverPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PlaySfx>()
            .init_resource::<GameOverMenu>()
            .add_systems(OnEnter(AppState::GameOver), enter_game_over)
            .add_systems(
                Update,
                (handle_game_over_input, sync_game_over_ui)
                    .chain()
                    .run_if(in_state(AppState::GameOver)),
            )
            .add_systems(OnExit(AppState::GameOver), cleanup_game_over);
    }
}

#[derive(Debug, Default, Resource)]
struct GameOverMenu {
    selected: usize,
}

#[derive(Component)]
struct GameOverUi;

#[derive(Component)]
struct GameOverOption(usize);

fn option_colors(focused: bool) -> (BackgroundColor, BorderColor) {
    if focused {
        (
            BackgroundColor(Color::srgb_u8(65, 35, 32)),
            BorderColor::all(Color::srgb_u8(227, 174, 114)),
        )
    } else {
        (
            BackgroundColor(Color::srgb_u8(27, 21, 23)),
            BorderColor::all(Color::srgb_u8(78, 59, 57)),
        )
    }
}

fn enter_game_over(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    root: Res<ScenarioRoot>,
    inventory: Res<ScenarioInventory>,
    theme: Res<UiTheme>,
    entry: Option<Res<BattleEntry>>,
    mut menu: ResMut<GameOverMenu>,
) {
    *menu = GameOverMenu::default();
    let camera = commands.spawn((fixed_gameplay_camera(), GameOverUi)).id();
    let font = inventory
        .font
        .as_ref()
        .map(|path| asset_server.load(root.resolve(path)))
        .unwrap_or_default();
    let battlefield = entry
        .as_ref()
        .and_then(|entry| ScenarioRelativePath::try_from(entry.background_asset.as_str()).ok())
        .map(|path| asset_server.load(root.resolve(&path)));
    let landscape = || Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        height: px(468),
        top: px(0),
        left: px(0),
        ..default()
    };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(35),
                ..default()
            },
            BackgroundColor(UiTheme::GAME_OVER_BACKDROP),
            UiTargetCamera(camera),
            GlobalZIndex(6_000),
            GameOverUi,
        ))
        .with_children(|screen| {
            if let Some(image) = battlefield {
                screen.spawn((
                    landscape(),
                    ImageNode::new(image).with_mode(NodeImageMode::Stretch),
                ));
            }
            screen.spawn((
                landscape(),
                BackgroundGradient(vec![
                    LinearGradient::to_bottom(vec![
                        ColorStop::new(Color::srgba(0.08, 0.025, 0.025, 0.40), percent(0)),
                        ColorStop::new(Color::srgba(0.06, 0.02, 0.025, 0.78), percent(45)),
                        ColorStop::new(UiTheme::GAME_OVER_BACKDROP, percent(100)),
                    ])
                    .into(),
                ]),
            ));
            screen
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(8),
                    ..default()
                })
                .with_children(|heading| {
                    heading.spawn((
                        Text::new("Game Over"),
                        TextFont {
                            font: font.clone().into(),
                            font_size: FontSize::Px(theme.scaled(88.0)),
                            ..default()
                        },
                        TextColor(Color::srgb_u8(249, 224, 199)),
                    ));
                    heading.spawn((
                        Text::new("Your party has fallen."),
                        TextFont {
                            font: font.clone().into(),
                            font_size: FontSize::Px(theme.scaled(25.0)),
                            ..default()
                        },
                        TextColor(Color::srgb_u8(232, 178, 157)),
                    ));
                });
            screen
                .spawn(Node {
                    width: percent(80),
                    max_width: px(490),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(10),
                    ..default()
                })
                .with_children(|actions| {
                    for (index, (label, detail)) in OPTIONS.into_iter().enumerate() {
                        let (background, border) = option_colors(index == menu.selected);
                        actions
                            .spawn((
                                Node {
                                    flex_direction: FlexDirection::Column,
                                    padding: UiRect::axes(px(20), px(10)),
                                    border: UiRect {
                                        left: px(4),
                                        ..UiRect::all(px(1))
                                    },
                                    border_radius: BorderRadius::all(px(4)),
                                    ..default()
                                },
                                background,
                                border,
                                GameOverOption(index),
                            ))
                            .with_children(|row| {
                                row.spawn((
                                    Text::new(label),
                                    TextFont {
                                        font: font.clone().into(),
                                        font_size: FontSize::Px(theme.scaled(29.0)),
                                        ..default()
                                    },
                                    TextColor(Color::srgb_u8(251, 230, 209)),
                                ));
                                row.spawn((
                                    Text::new(detail),
                                    TextFont {
                                        font: font.clone().into(),
                                        font_size: FontSize::Px(theme.scaled(20.0)),
                                        ..default()
                                    },
                                    TextColor(Color::srgb_u8(208, 184, 176)),
                                ));
                            });
                    }
                });
        });
}

fn handle_game_over_input(
    mut commands: Commands,
    actions: Res<ActionState>,
    mut menu: ResMut<GameOverMenu>,
    mut transitions: MessageWriter<AppStateTransitionRequest>,
    mut menu_sfx: MenuSfx,
) {
    if let Some(movement) = actions.menu_navigation() {
        menu.selected =
            (menu.selected as isize + movement).rem_euclid(OPTIONS.len() as isize) as usize;
        menu_sfx.hover();
    }
    if !actions.just_pressed(AppAction::Confirm) {
        return;
    }
    menu_sfx.confirm();
    match selected_action(menu.selected) {
        GameOverAction::Retry => {
            transitions.write(AppStateTransitionRequest::new(AppState::Battle));
        }
        GameOverAction::Load => {
            commands.remove_resource::<BattleEntry>();
            commands.remove_resource::<GameState>();
            commands.insert_resource(OpenTitleLoadPicker);
            transitions.write(AppStateTransitionRequest::new(AppState::Title));
        }
        GameOverAction::Title => {
            commands.remove_resource::<BattleEntry>();
            commands.remove_resource::<GameState>();
            transitions.write(AppStateTransitionRequest::new(AppState::Title));
        }
    };
}

fn sync_game_over_ui(
    menu: Res<GameOverMenu>,
    mut options: Query<(&GameOverOption, &mut BackgroundColor, &mut BorderColor)>,
) {
    if menu.is_changed() {
        for (option, mut background, mut border) in &mut options {
            (*background, *border) = option_colors(option.0 == menu.selected);
        }
    }
}

fn cleanup_game_over(mut commands: Commands, entities: Query<Entity, With<GameOverUi>>) {
    for entity in &entities {
        commands.entity(entity).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_over_contract_exposes_retry_load_and_title_in_source_order() {
        assert_eq!(
            OPTIONS.map(|(label, _)| label),
            ["Retry Battle", "Load Game", "Title Screen"]
        );
        assert_eq!(selected_action(0), GameOverAction::Retry);
        assert_eq!(selected_action(1), GameOverAction::Load);
        assert_eq!(selected_action(2), GameOverAction::Title);
    }
}
