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
        app.add_systems(Startup, load_uat_rank_badges).add_systems(
            PostUpdate,
            (resolve_spell_icons, swap_in_uat_rank_badges).before(bevy::ui::UiSystems::Prepare),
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

/// The rank badge itself: a small Roman numeral in the game font. Placeholder until badge art
/// exists; swapping in the four images changes only this function.
pub(crate) fn spawn_rank_badge(
    parent: &mut ChildSpawnerCommands<'_>,
    rank: u8,
    font: &Handle<Font>,
    icon_size: f32,
) {
    if rank <= 1 {
        return;
    }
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
                Text::new(rpg_content::ability_rank::rank_numeral(rank)),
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

/// UAT-only badge art from `RPG_S1_RANK_BADGES` (index 0 = rank II). Read straight from disk so
/// the candidate sets can stay in `temp/`, outside the asset root.
#[derive(Resource)]
struct UatRankBadges([Handle<Image>; 4]);

fn load_uat_rank_badges(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let Some(dir) = std::env::var_os(crate::env_switches::RANK_BADGES) else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let mut handles = Vec::new();
    for rank in 2..=5 {
        let path = dir.join(format!("rank_{rank}.png"));
        let image = std::fs::read(&path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                Image::from_buffer(
                    &bytes,
                    bevy::image::ImageType::Extension("png"),
                    bevy::image::CompressedImageFormats::NONE,
                    true,
                    bevy::image::ImageSampler::Default,
                    bevy::asset::RenderAssetUsages::default(),
                )
                .map_err(|error| error.to_string())
            });
        match image {
            Ok(image) => handles.push(images.add(image)),
            Err(error) => {
                warn!(
                    "RPG_S1_RANK_BADGES: {}: {error}; keeping numeral badges",
                    path.display()
                );
                return;
            }
        }
    }
    if let Ok(handles) = handles.try_into() {
        commands.insert_resource(UatRankBadges(handles));
    }
}

fn swap_in_uat_rank_badges(
    mut commands: Commands,
    art: Option<Res<UatRankBadges>>,
    mut badges: Query<(Entity, &RankBadge, &mut Node), Added<RankBadge>>,
) {
    let Some(art) = art else {
        return;
    };
    for (entity, rank, mut node) in &mut badges {
        let Some(handle) = art.0.get(usize::from(rank.0.saturating_sub(2))) else {
            continue;
        };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_badges_show_roman_numerals_from_rank_two_and_survive_icon_resolution() {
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
        assert_eq!(numerals, ["II", "III", "IV", "V"]);
        assert_eq!(world.query::<&SpellIcon>().iter(world).count(), 5);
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
