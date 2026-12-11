//! Retry, native-load, and title routing after total party defeat.

use bevy::prelude::*;

use crate::{
    action_input::{ActionState, AppAction},
    app_state::{AppState, AppStateTransitionRequest},
    encounter::BattleEntry,
    game_state::GameState,
    gameplay_canvas::fixed_gameplay_camera,
    save_ui::OpenTitleLoadPicker,
    scenario_inventory::ScenarioInventory,
    scenario_root::ScenarioRoot,
    sfx_cue::{MenuSfx, PlaySfx},
    ui_theme::UiTheme,
};

const OPTIONS: [&str; 3] = ["Retry Battle", "Load Game", "Title Screen"];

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
                (
                    handle_game_over_input,
                    sync_game_over_ui,
                    pulse_game_over_frame,
                )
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
struct GameOverOptions;

#[derive(Component)]
struct GameOverFrame;

fn rest_border() -> Color {
    crate::menu_chrome::status_border()
}

/// The options panel takes input whenever the cursor is on a real option.
const fn options_panel_focused(selected: usize) -> bool {
    selected < OPTIONS.len()
}

fn pulse_game_over_frame(
    menu: Res<GameOverMenu>,
    time: Res<Time>,
    mut frames: Query<&mut BorderColor, With<GameOverFrame>>,
) {
    let on = options_panel_focused(menu.selected);
    for mut border in &mut frames {
        border.set_all(if on {
            crate::menu_chrome::pulsing_border(time.elapsed_secs(), rest_border())
        } else {
            rest_border()
        });
    }
}

fn enter_game_over(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    root: Res<ScenarioRoot>,
    inventory: Res<ScenarioInventory>,
    theme: Res<UiTheme>,
    mut menu: ResMut<GameOverMenu>,
) {
    *menu = GameOverMenu::default();
    commands.spawn((fixed_gameplay_camera(), GameOverUi));
    let Some(font_path) = inventory.font.as_ref() else {
        return;
    };
    let font = asset_server.load(root.resolve(font_path));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: px(32),
                ..default()
            },
            BackgroundColor(UiTheme::GAME_OVER_BACKDROP),
            GlobalZIndex(6_000),
            GameOverUi,
        ))
        .with_children(|root| {
            root.spawn((
                Text::new("GAME OVER"),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(theme.scaled(64.0)),
                    ..default()
                },
                TextColor(Color::srgb_u8(190, 55, 55)),
            ));
            // New frame around the options: 2 px border plus 14/30 px padding.
            root.spawn((
                Node {
                    padding: UiRect::axes(px(30), px(14)),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(6)),
                    ..default()
                },
                BorderColor::all(rest_border()),
                GameOverFrame,
            ))
            .with_children(|frame| {
                frame.spawn((
                    Text::new(""),
                    TextFont {
                        font: font.into(),
                        font_size: FontSize::Px(theme.menu_font_size),
                        ..default()
                    },
                    TextColor(theme.name_entry_input_color),
                    TextLayout::justify(Justify::Center),
                    GameOverOptions,
                ));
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
    mut options: Query<&mut Text, With<GameOverOptions>>,
) {
    let Ok(mut text) = options.single_mut() else {
        return;
    };
    text.0 = OPTIONS
        .iter()
        .enumerate()
        .map(|(index, label)| {
            format!(
                "{}{}",
                if index == menu.selected { "> " } else { "  " },
                label
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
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
    fn options_panel_pulses_while_it_takes_input() {
        assert!(options_panel_focused(0));
        assert!(options_panel_focused(OPTIONS.len() - 1));
        assert!(!options_panel_focused(OPTIONS.len()));
    }

    #[test]
    fn game_over_contract_exposes_retry_load_and_title_in_source_order() {
        assert_eq!(OPTIONS, ["Retry Battle", "Load Game", "Title Screen"]);
        assert_eq!(selected_action(0), GameOverAction::Retry);
        assert_eq!(selected_action(1), GameOverAction::Load);
        assert_eq!(selected_action(2), GameOverAction::Title);
    }
}
