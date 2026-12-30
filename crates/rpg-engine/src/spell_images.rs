//! Optional ability artwork shared by field and battle menus.

use std::collections::BTreeMap;

use bevy::{ecs::hierarchy::ChildSpawnerCommands, prelude::*};

use crate::{scenario_inventory::ScenarioInventory, scenario_root::ScenarioRoot};

#[derive(Component, PartialEq, Eq)]
pub(crate) struct SpellIcon(String);

impl SpellIcon {
    pub(crate) fn new(id: &str) -> Self {
        Self(id.to_owned())
    }
}

#[derive(Component)]
pub(crate) struct SpellIconFallback(Handle<Image>);

pub(crate) struct SpellImagesPlugin;
impl Plugin for SpellImagesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            (resolve_spell_icons, resolve_rank_badges).before(bevy::ui::UiSystems::Prepare),
        );
    }
}

pub(crate) fn spawn_spell_image(parent: &mut ChildSpawnerCommands<'_>, id: &str, size: f32) {
    spawn_spell_image_with_fallback(parent, id, size, None);
}

pub(crate) fn spawn_spell_image_with_fallback(
    parent: &mut ChildSpawnerCommands<'_>,
    id: &str,
    size: f32,
    fallback: Option<&Handle<Image>>,
) {
    let mut image = parent.spawn((
        SpellIcon(id.to_owned()),
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        Name::new(format!("Spell image: {id}")),
    ));
    if let Some(fallback) = fallback {
        image.insert(SpellIconFallback(fallback.clone()));
    }
    image.with_children(|image| {
        image.spawn((
            Node {
                width: px(size * 0.35),
                height: px(size * 0.35),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(4)),
                ..default()
            },
            BorderColor::all(crate::menu_chrome::status_muted()),
            Name::new("Spell artwork placeholder"),
        ));
    });
}

/// Marks an ability rank badge; holds the rank (2 = II to 5 = V).
#[derive(Component, Debug, PartialEq, Eq)]
pub(crate) struct RankBadge(pub(crate) u8);

/// Spawns a spell icon of `size` with its rank badge (II-V) on the bottom-right corner; rank I
/// shows the plain icon. The badge is a sibling of the icon inside a same-sized frame, because
/// [`resolve_spell_icons`] clears the icon's own children when its artwork arrives.
pub(crate) fn spawn_ranked_spell_icon(
    parent: &mut ChildSpawnerCommands<'_>,
    id: &str,
    rank: u8,
    size: f32,
    font: &Handle<Font>,
) {
    parent
        .spawn((
            Node {
                width: px(size),
                height: px(size),
                flex_shrink: 0.0,
                ..default()
            },
            Name::new("Ranked spell icon"),
        ))
        .with_children(|frame| {
            frame.spawn((
                SpellIcon::new(id),
                Node {
                    width: px(size),
                    height: px(size),
                    ..default()
                },
            ));
            spawn_rank_badge(frame, rank, font, size);
        });
}

/// The rank badge itself: the rank name's initial in the game font, which
/// [`resolve_rank_badges`] replaces with the scenario's badge art when it ships.
pub(crate) fn spawn_rank_badge(
    parent: &mut ChildSpawnerCommands<'_>,
    rank: u8,
    font: &Handle<Font>,
    icon_size: f32,
) {
    let Some(initial) = rpg_content::ability_rank::rank_name(rank).and_then(|name| name.get(..1))
    else {
        return;
    };
    let gold = Color::srgb_u8(240, 202, 110);
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(-2),
                bottom: px(-2),
                padding: UiRect::axes(px(2), px(0)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(3)),
                ..default()
            },
            BackgroundColor(Color::srgba_u8(24, 18, 12, 230)),
            BorderColor::all(gold),
            // Plain ZIndex: a GlobalZIndex would hoist the badge out of its menu frame.
            ZIndex(1),
            RankBadge(rank),
            Name::new("Rank badge"),
        ))
        .with_children(|badge| {
            badge.spawn((
                Text::new(initial),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px((icon_size * 0.3).max(10.0)),
                    ..default()
                },
                TextColor(gold),
                TextLayout::new(Justify::Center, LineBreak::NoWrap),
            ));
        });
}

/// Swaps each new numeral badge for the scenario's badge art when the package ships all four
/// images; without them the numeral stays.
pub(crate) fn resolve_rank_badges(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    root: Res<ScenarioRoot>,
    inventory: Res<ScenarioInventory>,
    mut badges: Query<(Entity, &RankBadge, &mut Node), Added<RankBadge>>,
    mut handles: Local<BTreeMap<String, Handle<Image>>>,
) {
    let Some(art) = &inventory.rank_badges else {
        return;
    };
    for (entity, rank, mut node) in &mut badges {
        let Some(path) = art.get(usize::from(rank.0.saturating_sub(2))) else {
            continue;
        };
        let path = root.resolve(path);
        let handle = handles
            .entry(path.clone())
            .or_insert_with(|| asset_server.load(path));
        node.width = percent(45);
        node.height = percent(45);
        node.padding = UiRect::ZERO;
        node.border = UiRect::ZERO;
        commands
            .entity(entity)
            .despawn_children()
            .remove::<(BackgroundColor, BorderColor)>()
            .insert(ImageNode::new(handle.clone()));
    }
}

pub(crate) fn resolve_spell_icons(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    root: Res<ScenarioRoot>,
    inventory: Res<ScenarioInventory>,
    icons: Query<(Entity, &SpellIcon, Option<&SpellIconFallback>), Changed<SpellIcon>>,
    mut handles: Local<BTreeMap<String, Handle<Image>>>,
) {
    for (entity, icon, fallback) in &icons {
        let Some(path) = inventory.spell_images.get(&icon.0) else {
            if let Some(fallback) = fallback {
                commands
                    .entity(entity)
                    .despawn_children()
                    .insert(ImageNode::new(fallback.0.clone()));
            } else {
                commands.entity(entity).remove::<ImageNode>();
            }
            continue;
        };
        let path = root.resolve(path);
        let handle = handles
            .entry(path.clone())
            .or_insert_with(|| asset_server.load(path));
        commands
            .entity(entity)
            .despawn_children()
            .insert(ImageNode::new(handle.clone()));
    }
}

// Philosopher has no star glyph. Draw a small gold star in logical pixels.
pub(crate) fn favorite_star(parent: &mut ChildSpawnerCommands<'_>) {
    parent
        .spawn(Node {
            width: px(15),
            height: px(14),
            flex_shrink: 0.,
            ..default()
        })
        .with_children(|star| {
            for (y, row) in [
                0x80u16, 0x80, 0x1c0, 0x1c0, 0x7fff, 0x3ffe, 0x1ffc, 0xff8, 0x7f0, 0x7f0, 0xe38,
                0xc18, 0x180c, 0x1004,
            ]
            .into_iter()
            .enumerate()
            {
                let mut bits = row;
                while bits != 0 {
                    let x = bits.trailing_zeros();
                    let width = (bits >> x).trailing_ones();
                    star.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(x as f32),
                            top: px(y as f32),
                            width: px(width as f32),
                            height: px(1),
                            ..default()
                        },
                        BackgroundColor(Color::srgb_u8(255, 205, 98)),
                    ));
                    bits &= !(((1 << width) - 1) << x);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_badges_show_the_rank_initial_from_rank_two_and_survive_icon_resolution() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
        ))
        .insert_resource(ScenarioRoot::default())
        .insert_resource(ScenarioInventory::default())
        .add_systems(Update, resolve_spell_icons);
        let mut queue = bevy::ecs::world::CommandQueue::default();
        Commands::new(&mut queue, app.world())
            .spawn(Node::default())
            .with_children(|parent| {
                for rank in 1..=5 {
                    spawn_ranked_spell_icon(parent, "fireball", rank, 40.0, &Handle::default());
                }
            });
        queue.apply(app.world_mut());
        app.update();
        let world = app.world_mut();
        let mut badges = world
            .query::<(&RankBadge, &Children, Has<GlobalZIndex>)>()
            .iter(world)
            .map(|(badge, children, global)| {
                assert!(
                    !global,
                    "a GlobalZIndex would hoist the badge out of its frame"
                );
                (badge.0, children[0])
            })
            .collect::<Vec<_>>();
        badges.sort();
        let numerals = badges
            .iter()
            .map(|(_, text)| world.get::<Text>(*text).unwrap().0.clone())
            .collect::<Vec<_>>();
        assert_eq!(numerals, ["B", "S", "G", "M"]);
        assert_eq!(world.query::<&SpellIcon>().iter(world).count(), 5);
    }

    #[test]
    fn shipped_badge_art_replaces_the_numeral() {
        let inventory = ScenarioInventory {
            rank_badges: Some([2, 3, 4, 5].map(|rank| {
                rpg_content::scenario_path::ScenarioRelativePath::try_from(format!(
                    "rank_{rank}.png"
                ))
                .unwrap()
            })),
            ..Default::default()
        };
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
        ))
        .insert_resource(ScenarioRoot::default())
        .insert_resource(inventory)
        .add_systems(Update, (resolve_spell_icons, resolve_rank_badges));
        let mut queue = bevy::ecs::world::CommandQueue::default();
        Commands::new(&mut queue, app.world())
            .spawn(Node::default())
            .with_children(|parent| {
                spawn_ranked_spell_icon(parent, "fireball", 4, 40.0, &Handle::default());
            });
        queue.apply(app.world_mut());
        app.update();
        let world = app.world_mut();
        let (entity, badge) = world
            .query_filtered::<(Entity, &RankBadge), With<ImageNode>>()
            .single(world)
            .unwrap();
        assert_eq!(badge.0, 4);
        assert!(
            world
                .get::<Children>(entity)
                .is_none_or(|children| children.is_empty()),
            "the numeral text is gone"
        );
    }

    #[test]
    fn missing_spell_art_uses_the_provided_fallback_image() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
        ))
        .insert_resource(ScenarioRoot::default())
        .insert_resource(ScenarioInventory::default())
        .add_systems(Update, resolve_spell_icons);
        let fallback = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        let mut queue = bevy::ecs::world::CommandQueue::default();
        Commands::new(&mut queue, app.world())
            .spawn(Node::default())
            .with_children(|parent| {
                spawn_spell_image_with_fallback(parent, "unknown", 40.0, Some(&fallback));
            });
        queue.apply(app.world_mut());
        app.update();
        let world = app.world_mut();
        let (entity, image) = world
            .query_filtered::<(Entity, &ImageNode), With<SpellIcon>>()
            .single(world)
            .unwrap();
        assert_eq!(image.image, fallback);
        assert!(
            world
                .get::<Children>(entity)
                .is_none_or(|children| children.is_empty())
        );
    }
}
