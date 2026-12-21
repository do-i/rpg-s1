use super::*;
use crate::battle::badge;
/// Lays out the combatant's status pills where [`BadgeAnchor`] puts them.
///
/// Every slot is spawned up front and hidden; [`sync_status_badges`] only ever toggles and
/// updates their artwork or fallback text. The absolute stack never changes the card's layout.
///
/// The stack sits inside its own parent, so it is layered with a plain [`ZIndex`] and not a
/// `GlobalZIndex` — see [`BATTLE_ROOT_Z`] for why the global form would have hidden it behind the
/// battle screen entirely.
pub(super) fn spawn_status_badges(
    parent: &mut ChildSpawnerCommands<'_>,
    key: CombatantKey,
    anchor: BadgeAnchor,
    font: &Handle<Font>,
) {
    let (icon_size, node) = match anchor {
        BadgeAnchor::FrameCorner => (
            STATUS_ICON_SIZE,
            Node {
                position_type: PositionType::Absolute,
                top: px(BADGE_INSET),
                right: px(BADGE_INSET),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: px(2),
                ..default()
            },
        ),
        BadgeAnchor::SpriteTopCenter { sprite_size } => (
            (sprite_size * 0.20).floor().max(16.0),
            Node {
                position_type: PositionType::Absolute,
                top: px(0),
                left: px(0),
                width: percent(100),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                column_gap: px(1),
                ..default()
            },
        ),
    };
    parent
        .spawn((node, ZIndex(BADGE_Z), Pickable::IGNORE))
        .with_children(|stack| {
            for slot in 0..badge::MAX_BADGES {
                stack
                    .spawn((
                        Node {
                            display: Display::None,
                            padding: UiRect::axes(px(4), px(1)),
                            border_radius: BorderRadius::all(px(3)),
                            ..default()
                        },
                        BackgroundColor(Color::NONE),
                        ImageNode {
                            color: Color::NONE,
                            ..default()
                        },
                        BattleStatusBadge {
                            key,
                            slot,
                            icon_size,
                        },
                    ))
                    .with_children(|pill| {
                        spawn_battle_text(
                            pill,
                            "",
                            font,
                            (icon_size * 0.38).max(11.0),
                            battle_ink(),
                            Justify::Center,
                        )
                        .insert(BattleStatusBadgeLabel {
                            key,
                            slot,
                            icon_size,
                        });
                    });
            }
        });
}

/// Shows active statuses as icons, retaining text for effects without artwork.
///
/// Runs off the same `is_changed` gate as the other sync systems: statuses only move when the
/// resolver writes them, so there is nothing to recompute on a quiet frame.
pub(super) fn sync_status_badges(
    state: Option<Res<BattleState>>,
    asset_server: Option<Res<AssetServer>>,
    root: Option<Res<ScenarioRoot>>,
    inventory: Option<Res<ScenarioInventory>>,
    mut pills: Query<(
        &BattleStatusBadge,
        &mut Node,
        &mut BackgroundColor,
        &mut ImageNode,
    )>,
    mut labels: Query<
        (
            &BattleStatusBadgeLabel,
            &mut Text,
            &mut TextColor,
            &mut Node,
            &mut TextFont,
        ),
        Without<BattleStatusBadge>,
    >,
) {
    let Some(state) = state else { return };
    if !state.is_changed() {
        return;
    }
    let badges_for = |key: CombatantKey| {
        state
            .actor(key)
            .map(|actor| {
                if actor.is_alive() {
                    badge::badges(&actor.status_effects)
                } else if key.side == BattleSide::Party {
                    vec![badge::knocked_out_badge()]
                } else {
                    Vec::new()
                }
            })
            .unwrap_or_default()
    };
    let image_for = |badge: badge::StatusBadge| -> Option<Handle<Image>> {
        let path = inventory.as_ref()?.status_images.get(badge.icon_id()?)?;
        Some(asset_server.as_ref()?.load(root.as_ref()?.resolve(path)))
    };
    for (marker, mut node, mut background, mut image) in &mut pills {
        let badge = badges_for(marker.key).get(marker.slot).copied();
        let handle = badge.and_then(image_for);
        let has_image = handle.is_some();
        node.display = if badge.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        node.width = if has_image {
            px(marker.icon_size)
        } else {
            Val::Auto
        };
        node.height = if has_image {
            px(marker.icon_size)
        } else {
            Val::Auto
        };
        node.flex_shrink = 0.0;
        node.padding = if has_image {
            UiRect::ZERO
        } else {
            UiRect::axes(px(4), px(1))
        };
        image.image = handle.unwrap_or_default();
        image.color = if has_image { Color::WHITE } else { Color::NONE };
        background.0 = if has_image {
            Color::srgba(0.0, 0.0, 0.0, 0.5)
        } else {
            badge.map_or(Color::NONE, |badge| badge.fill)
        };
    }
    for (marker, mut text, mut color, mut node, mut font) in &mut labels {
        let badge = badges_for(marker.key).get(marker.slot).copied();
        let has_image = badge.and_then(image_for).is_some();
        font.font_size = if has_image {
            (marker.icon_size * 0.38).max(11.0)
        } else {
            11.0
        }
        .into();
        text.0 = match badge {
            Some(badge) if has_image => badge
                .remaining_turns
                .map(|turns| turns.to_string())
                .unwrap_or_default(),
            Some(badge) => badge
                .remaining_turns
                .map(|turns| format!("{} {turns}", badge.label))
                .unwrap_or_else(|| badge.label.to_owned()),
            None => String::new(),
        };
        node.position_type = if has_image {
            PositionType::Absolute
        } else {
            PositionType::Relative
        };
        node.bottom = if has_image { px(0) } else { Val::Auto };
        node.right = if has_image { px(2) } else { Val::Auto };
        color.0 = if has_image {
            Color::WHITE
        } else {
            badge.map_or(Color::NONE, |badge| badge.ink)
        };
    }
}
