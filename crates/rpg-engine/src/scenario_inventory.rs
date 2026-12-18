//! Filesystem inventory for one selected scenario package.

use std::{
    fmt, fs,
    path::{Path, PathBuf},
};

use bevy::prelude::Resource;

use crate::{
    scenario_enemy::{BossMoveSet, EnemyCatalogFile},
    scenario_item::{FieldUseCatalogFile, ItemCatalogFile},
    scenario_manifest::{Manifest, ManifestSpriteVariant},
    scenario_party::PartyCatalog,
    scenario_path::ScenarioRelativePath,
    scenario_root::ScenarioRoot,
    scenario_yaml,
};

#[derive(Clone, Debug, Default, Resource)]
pub(crate) struct ScenarioInventory {
    pub(crate) transport: Option<ScenarioRelativePath>,
    pub(crate) font: Option<ScenarioRelativePath>,
    pub(crate) menu_backdrop: Option<ScenarioRelativePath>,
    /// The command deck's icon sheet; `None` keeps the letter badges.
    pub(crate) menu_icons: Option<ScenarioRelativePath>,
    /// Optional artwork used only in the load picker's heading.
    pub(crate) load_icon: Option<ScenarioRelativePath>,
    /// Optional item artwork, keyed by the catalog id matching each PNG's filename.
    pub(crate) item_images: std::collections::BTreeMap<String, ScenarioRelativePath>,
    /// Optional ability rank badge art, `bronze.png`, `silver.png`, `gold.png` and `mastered.png`. Listed
    /// only when all four exist; `None` keeps the numeral badges.
    pub(crate) rank_badges: Option<[ScenarioRelativePath; 4]>,
    /// Optional spell artwork, keyed by ability id.
    pub(crate) spell_images: std::collections::BTreeMap<String, ScenarioRelativePath>,
    /// Optional battle status artwork, keyed by each PNG's filename stem.
    pub(crate) status_images: std::collections::BTreeMap<String, ScenarioRelativePath>,
    /// The optional v2 enemy battler sheets that exist on disk. Only these are requested, so an
    /// enemy still on its v1 sheet never asks the asset server for a file it would report missing.
    pub(crate) enemy_battler_sheets: std::collections::BTreeSet<ScenarioRelativePath>,
    /// Optional one-frame boss field standees that exist on disk, one `{boss_id}.png` each. A boss
    /// is drawn in the World only when its standee is listed; every other field enemy, and a boss
    /// without one, stays invisible. Listing keeps an absent file from ever being requested.
    pub(crate) enemy_standees: std::collections::BTreeSet<ScenarioRelativePath>,
    /// Keeper faces and recipe-status icons the service overlays draw.
    pub(crate) service_art: ServiceArt,
    pub(crate) map_directory: Option<ScenarioRelativePath>,
    pub(crate) encounter_directory: Option<ScenarioRelativePath>,
    /// Map ids that ship a `data/encount/<id>.yaml` zone. Towns, inns and some caves have none;
    /// knowing that up front lets the world skip requesting a file the asset server would only
    /// report as missing.
    pub(crate) encounter_zones: std::collections::BTreeSet<String>,
    /// Authored dialogue file stems, used to select optional position-specific sign text.
    pub(crate) dialogue_ids: std::collections::BTreeSet<String>,
    pub(crate) tmx_directory: Option<ScenarioRelativePath>,
    pub(crate) battle_backgrounds: Option<ScenarioRelativePath>,
    pub(crate) party: Option<ScenarioRelativePath>,
    /// Walk-cycle TSX per party member, in authored `party.yaml` order.
    ///
    /// The protagonist uses the explicit manifest sprite. Companions use the
    /// `{NN}_{id}_walk.tsx` / `{id}_walk.tsx` convention; absent sheets are omitted.
    pub(crate) party_sprites: Vec<(String, ScenarioRelativePath)>,
    pub(crate) protagonist_sprite_variants: Vec<ManifestSpriteVariant>,
    pub(crate) balance: Option<ScenarioRelativePath>,
    pub(crate) item_catalogs: Vec<ScenarioRelativePath>,
    pub(crate) field_use: Option<ScenarioRelativePath>,
    pub(crate) classes: Vec<ScenarioRelativePath>,
    pub(crate) maps: Vec<(String, ScenarioRelativePath, Option<ScenarioRelativePath>)>,
    pub(crate) recipes: Vec<ScenarioRelativePath>,
    pub(crate) enemy_catalogs: Vec<ScenarioRelativePath>,
    pub(crate) boss_move_sets: Vec<(String, ScenarioRelativePath)>,
    pub(crate) quests: Option<ScenarioRelativePath>,
    pub(crate) failure: Option<String>,
}

/// The manifest-declared presentation assets belonging to the field services.
///
/// The manifest has always named these; nothing consumed them until the service overlays were
/// rebuilt as drawn screens. Each is optional so a scenario package that omits a service still
/// loads — the overlay falls back to its lettered placeholder frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct ServiceArt {
    pub(crate) apothecary_keeper: Option<ScenarioRelativePath>,
    pub(crate) inn_keeper: Option<ScenarioRelativePath>,
    pub(crate) item_shop_keeper: Option<ScenarioRelativePath>,
    pub(crate) weapon_shop_keeper: Option<ScenarioRelativePath>,
    pub(crate) armor_shop_keeper: Option<ScenarioRelativePath>,
}

/// Where the optional boss field standees live, relative to the scenario package.
pub(crate) const ENEMY_STANDEE_DIRECTORY: &str = "media/sprites/enemies/standee";

impl ScenarioInventory {
    /// The standee image for `boss_id`, when the package ships one.
    pub(crate) fn enemy_standee(&self, boss_id: &str) -> Option<ScenarioRelativePath> {
        let path = ScenarioRelativePath::try_from(
            format!("{ENEMY_STANDEE_DIRECTORY}/{boss_id}.png").as_str(),
        )
        .ok()?;
        self.enemy_standees.contains(&path).then_some(path)
    }

    pub(crate) fn sprite_variant_index(&self, game: &crate::game_state::GameState) -> usize {
        self.protagonist_sprite_variants
            .iter()
            .position(|variant| Some(variant.id.as_str()) == game.protagonist_sprite_variant())
            .or_else(|| {
                self.protagonist_sprite_variants.iter().position(|variant| {
                    self.party_sprites.iter().any(|(id, path)| {
                        game.party()
                            .protagonist()
                            .is_some_and(|member| member.id() == id)
                            && *path == variant.sprite
                    })
                })
            })
            .unwrap_or(0)
    }

    pub(crate) fn party_sprite<'a>(
        &'a self,
        game: &crate::game_state::GameState,
        member_id: &str,
    ) -> Option<&'a ScenarioRelativePath> {
        if game
            .party()
            .protagonist()
            .is_some_and(|member| member.id() == member_id)
            && let Some(variant) = game.protagonist_sprite_variant().and_then(|id| {
                self.protagonist_sprite_variants
                    .iter()
                    .find(|variant| variant.id == id)
            })
        {
            return Some(&variant.sprite);
        }
        self.party_sprites
            .iter()
            .find(|(id, _)| id == member_id)
            .map(|(_, path)| path)
    }

    pub(crate) fn discover(asset_base: &Path, root: &ScenarioRoot) -> Self {
        match discover(asset_base, root) {
            Ok(inventory) => inventory,
            Err(error) => Self {
                failure: Some(error.to_string()),
                ..Default::default()
            },
        }
    }

    pub(crate) fn map_metadata_path(&self, map_id: &str) -> Option<ScenarioRelativePath> {
        self.file_in(self.map_directory.as_ref()?, &format!("{map_id}.yaml"))
    }

    pub(crate) fn encounter_path(&self, map_id: &str) -> Option<ScenarioRelativePath> {
        self.file_in(
            self.encounter_directory.as_ref()?,
            &format!("{map_id}.yaml"),
        )
    }

    pub(crate) fn has_encounter_zone(&self, map_id: &str) -> bool {
        self.encounter_zones.contains(map_id)
    }

    pub(crate) fn tmx_path(&self, map_id: &str) -> Option<ScenarioRelativePath> {
        let directory = self.tmx_directory.as_ref()?;
        ScenarioRelativePath::try_from(crate::scenario_map_path::map_tmx_relative(
            directory.as_str(),
            map_id,
        ))
        .ok()
    }

    fn file_in(
        &self,
        directory: &ScenarioRelativePath,
        filename: &str,
    ) -> Option<ScenarioRelativePath> {
        ScenarioRelativePath::try_from(format!("{}/{filename}", directory.as_str())).ok()
    }
}

#[derive(Debug)]
struct InventoryError(String);

impl fmt::Display for InventoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

fn discover(asset_base: &Path, root: &ScenarioRoot) -> Result<ScenarioInventory, InventoryError> {
    let package = asset_base.join("scenarios").join(root.package_key());
    let manifest_document = fs::read_to_string(package.join("manifest.yaml"))
        .map_err(|_| InventoryError("scenario manifest is unavailable for inventory".into()))?;
    let manifest: Manifest = scenario_yaml::from_str(&manifest_document).map_err(|error| {
        InventoryError(format!("scenario manifest inventory parse failed: {error}"))
    })?;

    let mut inventory = ScenarioInventory {
        transport: manifest.refs.transport.clone(),
        font: Some(manifest.font.path.clone()),
        menu_backdrop: Some(manifest.ui.menu_backdrop.clone()),
        menu_icons: manifest.ui.menu_icons.clone(),
        service_art: ServiceArt {
            apothecary_keeper: Some(manifest.apothecary.sprite.clone()),
            inn_keeper: Some(manifest.inn.sprite.clone()),
            item_shop_keeper: Some(manifest.item_shop.sprite.clone()),
            weapon_shop_keeper: Some(manifest.weapon_shop.sprite.clone()),
            armor_shop_keeper: Some(manifest.armor_shop.sprite.clone()),
        },
        map_directory: Some(manifest.refs.maps.as_relative_path().clone()),
        encounter_directory: Some(manifest.refs.encount.as_relative_path().clone()),
        tmx_directory: Some(manifest.refs.tmx.as_relative_path().clone()),
        battle_backgrounds: Some(manifest.refs.battle_backgrounds.clone()),
        party: Some(manifest.refs.party.clone()),
        protagonist_sprite_variants: manifest.protagonist.sprite_variants.clone(),
        balance: Some(manifest.refs.balance.clone()),
        ..Default::default()
    };
    for path in yaml_files(&package, manifest.refs.items.as_relative_path())? {
        let document = fs::read_to_string(package.join(path.as_str()))
            .map_err(|_| InventoryError(format!("{} is unreadable", path.as_str())))?;
        if scenario_yaml::from_str::<ItemCatalogFile>(&document).is_ok() {
            inventory.item_catalogs.push(path);
        } else if scenario_yaml::from_str::<FieldUseCatalogFile>(&document).is_ok()
            && inventory.field_use.replace(path).is_some()
        {
            return Err(InventoryError(
                "scenario has multiple field-use catalogs".into(),
            ));
        }
    }
    inventory.classes = yaml_files(&package, manifest.refs.classes.as_relative_path())?;
    inventory.recipes = yaml_files(&package, manifest.refs.recipe.as_relative_path())?;
    if package.join(manifest.refs.dialogue.as_str()).is_dir() {
        inventory.dialogue_ids = yaml_files(&package, manifest.refs.dialogue.as_relative_path())?
            .iter()
            .filter_map(|path| {
                Path::new(path.as_str())
                    .file_stem()?
                    .to_str()
                    .map(str::to_owned)
            })
            .collect();
    }

    inventory.encounter_zones = yaml_files(&package, manifest.refs.encount.as_relative_path())?
        .iter()
        .filter_map(|path| {
            Path::new(path.as_str())
                .file_stem()?
                .to_str()
                .map(str::to_owned)
        })
        .collect();

    let metadata = yaml_files(&package, manifest.refs.maps.as_relative_path())?;
    let tmx = map_tmx_files(&package, manifest.refs.tmx.as_relative_path())?;
    let mut tmx_by_stem = std::collections::BTreeMap::new();
    for path in tmx {
        if let Some(stem) = Path::new(path.as_str())
            .file_stem()
            .and_then(|stem| stem.to_str())
        {
            tmx_by_stem.insert(stem.to_owned(), path);
        }
    }
    for path in metadata {
        let stem = Path::new(path.as_str())
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| InventoryError(format!("{} has no portable stem", path.as_str())))?
            .to_owned();
        inventory
            .maps
            .push((stem.clone(), path, tmx_by_stem.remove(&stem)));
    }

    for path in yaml_files_recursive(&package, manifest.refs.enemies.as_relative_path())? {
        let document = fs::read_to_string(package.join(path.as_str()))
            .map_err(|_| InventoryError(format!("{} is unreadable", path.as_str())))?;
        if EnemyCatalogFile::from_yaml_stream(&document).is_ok() {
            inventory.enemy_catalogs.push(path);
        } else if scenario_yaml::from_str::<BossMoveSet>(&document).is_ok() {
            let prefix = format!("{}/", manifest.refs.enemies.as_str());
            let logical = path
                .as_str()
                .strip_prefix(&prefix)
                .unwrap_or(path.as_str())
                .to_owned();
            inventory.boss_move_sets.push((logical, path));
        }
    }
    inventory.quests = Some(manifest.refs.quests.clone());
    let load_icon = ScenarioRelativePath::try_from("media/images/icons/menu/load.png")
        .expect("the load icon is scenario-relative");
    if package.join(load_icon.as_str()).is_file() {
        inventory.load_icon = Some(load_icon);
    }
    let rank_badges = (2..=5)
        .filter_map(rpg_content::ability_rank::rank_name)
        .map(|name| {
            ScenarioRelativePath::try_from(format!(
                "media/images/icons/ranks/{}.png",
                name.to_lowercase()
            ))
            .expect("the rank badge art is scenario-relative")
        })
        .filter(|path| package.join(path.as_str()).is_file())
        .collect::<Vec<_>>();
    inventory.rank_badges = rank_badges.try_into().ok();
    let item_images = ScenarioRelativePath::try_from("media/images/icons/items")
        .expect("the item image directory is scenario-relative");
    if package.join(item_images.as_str()).is_dir() {
        inventory.item_images = discover_item_images(&package, &item_images)?;
    }
    let spell_images = ScenarioRelativePath::try_from("media/images/icons/spells")
        .expect("the spell image directory is scenario-relative");
    if package.join(spell_images.as_str()).is_dir() {
        for path in extension_files(&package, &spell_images, "png")? {
            if let Some(id) = Path::new(path.as_str())
                .file_stem()
                .and_then(|id| id.to_str())
            {
                inventory.spell_images.insert(id.to_owned(), path);
            }
        }
    }
    let status_images = ScenarioRelativePath::try_from("media/images/icons/status")
        .expect("the status image directory is scenario-relative");
    if package.join(status_images.as_str()).is_dir() {
        for path in extension_files(&package, &status_images, "png")? {
            if let Some(id) = Path::new(path.as_str())
                .file_stem()
                .and_then(|id| id.to_str())
            {
                inventory.status_images.insert(id.to_owned(), path);
            }
        }
    }
    let enemy_battlers = ScenarioRelativePath::try_from("media/sprites/enemies/v2")
        .expect("the v2 enemy battler directory is scenario-relative");
    if package.join(enemy_battlers.as_str()).is_dir() {
        inventory.enemy_battler_sheets = extension_files(&package, &enemy_battlers, "tsx")?
            .into_iter()
            .collect();
    }
    let standees = ScenarioRelativePath::try_from(ENEMY_STANDEE_DIRECTORY)
        .expect("the enemy standee directory is scenario-relative");
    if package.join(standees.as_str()).is_dir() {
        inventory.enemy_standees = extension_files(&package, &standees, "png")?
            .into_iter()
            .collect();
    }
    for id in ["haste", "slow", "regen"] {
        if let Some(path) = inventory.status_images.get(id) {
            inventory
                .spell_images
                .entry(id.to_owned())
                .or_insert_with(|| path.clone());
        }
    }
    inventory.party_sprites = party_sprites(&package, &manifest);
    Ok(inventory)
}

/// Resolves each party member's walk sheet beside the manifest's protagonist sprite.
///
/// Deliberately non-fatal: a package that ships no party catalog, or a member with no sheet, loses
/// the switch-modal thumbnail and falls back to the protagonist sprite in the World rather than
/// failing the whole inventory.
fn party_sprites(package: &Path, manifest: &Manifest) -> Vec<(String, ScenarioRelativePath)> {
    let Some(directory) = Path::new(manifest.protagonist.sprite.as_str())
        .parent()
        .and_then(|parent| parent.to_str())
    else {
        return Vec::new();
    };
    let Ok(document) = fs::read_to_string(package.join(manifest.refs.party.as_str())) else {
        return Vec::new();
    };
    let Ok(catalog) = scenario_yaml::from_str::<PartyCatalog>(&document) else {
        return Vec::new();
    };
    catalog
        .party
        .iter()
        .enumerate()
        .filter_map(|(index, member)| {
            let id = member.data().id.as_str();
            if id == manifest.protagonist.id {
                return Some((id.to_owned(), manifest.protagonist.sprite.clone()));
            }
            let candidates = [
                format!("{directory}/{:02}_{id}_walk.tsx", index + 1),
                format!("{directory}/{id}_walk.tsx"),
            ];
            let path = candidates
                .into_iter()
                .filter_map(|candidate| ScenarioRelativePath::try_from(candidate).ok())
                .find(|candidate| package.join(candidate.as_str()).is_file())?;
            Some((id.to_owned(), path))
        })
        .collect()
}

fn yaml_files(
    package: &Path,
    directory: &ScenarioRelativePath,
) -> Result<Vec<ScenarioRelativePath>, InventoryError> {
    extension_files(package, directory, "yaml")
}

fn yaml_files_recursive(
    package: &Path,
    directory: &ScenarioRelativePath,
) -> Result<Vec<ScenarioRelativePath>, InventoryError> {
    let mut files = Vec::new();
    collect_recursive(
        package,
        &package.join(directory.as_str()),
        "yaml",
        &mut files,
    )?;
    files.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    Ok(files)
}

/// Every map TMX beneath the TMX directory, its group folders included.
fn map_tmx_files(
    package: &Path,
    directory: &ScenarioRelativePath,
) -> Result<Vec<ScenarioRelativePath>, InventoryError> {
    let paths = crate::scenario_map_path::map_tmx_files(&package.join(directory.as_str()))
        .map_err(|_| InventoryError(format!("{} directory is unavailable", directory.as_str())))?;
    let mut files = paths
        .iter()
        .map(|path| relative_path(package, path))
        .collect::<Result<Vec<_>, _>>()?;
    files.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    Ok(files)
}

fn extension_files(
    package: &Path,
    directory: &ScenarioRelativePath,
    extension: &str,
) -> Result<Vec<ScenarioRelativePath>, InventoryError> {
    let absolute = package.join(directory.as_str());
    let entries = fs::read_dir(&absolute)
        .map_err(|_| InventoryError(format!("{} directory is unavailable", directory.as_str())))?;
    let mut files = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|_| InventoryError("scenario directory entry is unreadable".into()))?
            .path();
        if path.is_file() && path.extension().and_then(|value| value.to_str()) == Some(extension) {
            files.push(relative_path(package, &path)?);
        }
    }
    files.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    Ok(files)
}

/// Maps each item id to its icon. The folders below `directory` are authoring metadata
/// (`scripts/sync_item_icons.py`), so an icon is found by file name alone and names must be unique.
fn discover_item_images(
    package: &Path,
    directory: &ScenarioRelativePath,
) -> Result<std::collections::BTreeMap<String, ScenarioRelativePath>, InventoryError> {
    let mut paths = Vec::new();
    collect_recursive(
        package,
        &package.join(directory.as_str()),
        "png",
        &mut paths,
    )?;
    paths.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    let mut images = std::collections::BTreeMap::new();
    for path in paths {
        if let Some(id) = Path::new(path.as_str())
            .file_stem()
            .and_then(|id| id.to_str())
            && let Some(previous) = images.insert(id.to_owned(), path.clone())
        {
            return Err(InventoryError(format!(
                "item image `{id}` exists twice: {} and {}",
                previous.as_str(),
                path.as_str()
            )));
        }
    }
    Ok(images)
}

fn collect_recursive(
    package: &Path,
    directory: &Path,
    extension: &str,
    files: &mut Vec<ScenarioRelativePath>,
) -> Result<(), InventoryError> {
    for entry in fs::read_dir(directory)
        .map_err(|_| InventoryError("scenario catalog directory is unavailable".into()))?
    {
        let path = entry
            .map_err(|_| InventoryError("scenario directory entry is unreadable".into()))?
            .path();
        if path.is_dir() {
            collect_recursive(package, &path, extension, files)?;
        } else if path.extension().and_then(|value| value.to_str()) == Some(extension) {
            files.push(relative_path(package, &path)?);
        }
    }
    Ok(())
}

fn relative_path(package: &Path, path: &Path) -> Result<ScenarioRelativePath, InventoryError> {
    let relative: PathBuf = path
        .strip_prefix(package)
        .map_err(|_| InventoryError("scenario inventory path escaped its package".into()))?
        .to_owned();
    let portable = relative
        .to_str()
        .ok_or_else(|| InventoryError("scenario inventory path is not UTF-8".into()))?;
    ScenarioRelativePath::try_from(portable)
        .map_err(|error| InventoryError(format!("invalid inventory path: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_item_has_artwork_under_its_catalog_id() {
        let asset_base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let root = ScenarioRoot::default();
        let inventory = ScenarioInventory::discover(&asset_base, &root);
        assert!(inventory.failure.is_none(), "{:?}", inventory.failure);
        let package = asset_base.join(root.logical_root());
        let mut item_ids = std::collections::BTreeSet::new();
        for path in &inventory.item_catalogs {
            let document = fs::read_to_string(package.join(path.as_str())).unwrap();
            let catalog: ItemCatalogFile = scenario_yaml::from_str(&document).unwrap();
            for item in catalog.0 {
                let id = item.id();
                let image = inventory
                    .item_images
                    .get(id)
                    .unwrap_or_else(|| panic!("missing image for item {id}"));
                assert!(package.join(image.as_str()).is_file(), "{id}: {image}");
                item_ids.insert(id.to_owned());
            }
        }
        assert!(!item_ids.is_empty());
        assert_eq!(item_ids, inventory.item_images.keys().cloned().collect());
    }

    #[test]
    fn item_images_are_found_below_subfolders_and_must_have_unique_names() {
        let package = std::env::temp_dir().join(format!(
            "rpg-item-images-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let icons = package.join("icons");
        fs::create_dir_all(icons.join("equipment/female")).unwrap();
        fs::create_dir_all(icons.join("non_equipment")).unwrap();
        fs::write(icons.join("equipment/female/gown.png"), "").unwrap();
        fs::write(icons.join("non_equipment/pelt.png"), "").unwrap();
        let directory = ScenarioRelativePath::try_from("icons").unwrap();

        let images = discover_item_images(&package, &directory).unwrap();
        assert_eq!(images["gown"].as_str(), "icons/equipment/female/gown.png");
        assert_eq!(images["pelt"].as_str(), "icons/non_equipment/pelt.png");

        fs::write(icons.join("non_equipment/gown.png"), "").unwrap();
        let error = discover_item_images(&package, &directory).unwrap_err();
        assert!(error.0.contains("`gown` exists twice"), "{}", error.0);
        fs::remove_dir_all(&package).unwrap();
    }

    #[test]
    fn a_boss_standee_is_found_only_when_its_file_is_listed() {
        let asset_base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut inventory = ScenarioInventory::discover(&asset_base, &ScenarioRoot::default());
        assert!(inventory.failure.is_none(), "{:?}", inventory.failure);
        // Whatever standees the package ships, an empty listing gives no boss a standee.
        inventory.enemy_standees.clear();
        assert!(inventory.enemy_standee("grik_the_grin").is_none());
        let listed =
            ScenarioRelativePath::try_from("media/sprites/enemies/standee/grik_the_grin.png")
                .unwrap();
        inventory.enemy_standees.insert(listed.clone());
        assert_eq!(inventory.enemy_standee("grik_the_grin"), Some(listed));
        assert!(inventory.enemy_standee("wolf_beast_black_fur").is_none());
    }

    #[test]
    fn lists_only_the_v2_enemy_battler_sheets_that_exist() {
        let asset_base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let root = ScenarioRoot::default();
        let inventory = ScenarioInventory::discover(&asset_base, &root);
        assert!(inventory.failure.is_none(), "{:?}", inventory.failure);
        let package = asset_base.join(root.logical_root());
        assert!(!inventory.enemy_battler_sheets.is_empty());
        for sheet in &inventory.enemy_battler_sheets {
            assert!(
                sheet.as_str().starts_with("media/sprites/enemies/v2/"),
                "{sheet}"
            );
            assert!(package.join(sheet.as_str()).is_file(), "{sheet}");
        }
    }

    #[test]
    fn resolves_the_authored_protagonist_and_numbered_companion_walk_sheets() {
        let asset_base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let root = ScenarioRoot::try_for_package_key("rusted_kingdoms").unwrap();

        let inventory = ScenarioInventory::discover(&asset_base, &root);

        assert!(inventory.failure.is_none(), "{:?}", inventory.failure);
        let sprites = inventory
            .party_sprites
            .iter()
            .map(|(id, path)| (id.as_str(), path.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            sprites,
            vec![
                ("aric", "media/sprites/party/01_aric_armored_walk.tsx"),
                ("elise", "media/sprites/party/02_elise_walk.tsx"),
                ("reiya", "media/sprites/party/03_reiya_walk.tsx"),
                ("jep", "media/sprites/party/04_jep_walk.tsx"),
                ("kael", "media/sprites/party/05_kael_walk.tsx"),
            ]
        );
    }

    #[test]
    fn discovers_an_invented_package_without_rusted_kingdoms_catalog_names() {
        let asset_base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let root = ScenarioRoot::try_for_package_key("minimal_demo").unwrap();

        let inventory = ScenarioInventory::discover(&asset_base, &root);

        assert!(inventory.failure.is_none(), "{:?}", inventory.failure);
        assert!(inventory.item_catalogs.is_empty());
        assert!(inventory.item_images.is_empty());
        assert!(inventory.classes.is_empty());
        assert!(inventory.maps.is_empty());
        assert!(inventory.enemy_catalogs.is_empty());
        assert_eq!(
            inventory.font.as_ref().map(ScenarioRelativePath::as_str),
            Some("assets/font.ttf")
        );
        assert_eq!(
            inventory
                .map_metadata_path("invented_map")
                .as_ref()
                .map(ScenarioRelativePath::as_str),
            Some("records/places/invented_map.yaml")
        );
        assert_eq!(
            inventory.quests.as_ref().map(ScenarioRelativePath::as_str),
            Some("records/quests.yaml")
        );
    }
}
