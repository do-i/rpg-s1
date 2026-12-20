//! Where a map's TMX lives beneath the manifest's `refs.tmx` directory.
//!
//! Maps are grouped by town or zone number: `town_01_ardel_house_02` is
//! `town_01/town_01_ardel_house_02.tmx` and `zone_10_hearth_descent_03` is
//! `zone_10/zone_10_hearth_descent_03.tmx`. A `poc-` proof of a grouped map sits beside
//! it: `poc-zone_10_hearth_descent_04` is `zone_10/poc-zone_10_hearth_descent_04.tmx`.
//! Any other id stays in the TMX root.
//! Map ids themselves, and so saves, are unchanged by the grouping.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// The group folder of a map id: `town_NN` or `zone_NN`, else `None`.
pub fn map_group(map_id: &str) -> Option<&str> {
    let map_id = map_id.strip_prefix("poc-").unwrap_or(map_id);
    let mut parts = map_id.splitn(3, '_');
    let kind = parts.next()?;
    let number = parts.next()?;
    let grouped = matches!(kind, "town" | "zone")
        && !number.is_empty()
        && number.bytes().all(|byte| byte.is_ascii_digit());
    grouped.then(|| &map_id[..kind.len() + 1 + number.len()])
}

/// The scenario-relative TMX path of `map_id` beneath `tmx_root`.
pub fn map_tmx_relative(tmx_root: &str, map_id: &str) -> String {
    match map_group(map_id) {
        Some(group) => format!("{tmx_root}/{group}/{map_id}.tmx"),
        None => format!("{tmx_root}/{map_id}.tmx"),
    }
}

/// Every `.tmx` file in `tmx_dir` and in its group folders, sorted. Other folders, such as
/// `map_patterns`, are not maps the scenario loads.
pub fn map_tmx_files(tmx_dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(tmx_dir)? {
        let path = entry?.path();
        if path.is_dir() {
            let is_group = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| map_group(name) == Some(name));
            if is_group {
                for inner in fs::read_dir(&path)? {
                    let inner = inner?.path();
                    if inner.is_file() && is_tmx(&inner) {
                        files.push(inner);
                    }
                }
            }
        } else if path.is_file() && is_tmx(&path) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn is_tmx(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "tmx")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn towns_and_zones_group_by_number_and_other_ids_stay_in_the_root() {
        assert_eq!(map_group("town_01_ardel_house_02"), Some("town_01"));
        assert_eq!(map_group("zone_10_hearth_descent_03"), Some("zone_10"));
        assert_eq!(map_group("town_07"), Some("town_07"));
        assert_eq!(map_group("poc-pattern-test-abc"), None);
        assert_eq!(map_group("poc-zone_10_hearth_descent_04"), Some("zone_10"));
        assert_eq!(map_group("township_01_x"), None);
        assert_eq!(map_group("town_x1_y"), None);
        assert_eq!(
            map_tmx_relative("media/maps", "zone_02_open_plains"),
            "media/maps/zone_02/zone_02_open_plains.tmx"
        );
        assert_eq!(
            map_tmx_relative("media/maps", "source"),
            "media/maps/source.tmx"
        );
    }

    #[test]
    fn listing_reads_the_root_and_group_folders_but_not_other_folders() {
        let root = std::env::temp_dir().join(format!("rpg-map-path-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in ["town_01", "map_patterns"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in [
            "loose.tmx",
            "notes.txt",
            "town_01/town_01_ardel.tmx",
            "map_patterns/01-straight-wall.tmx",
        ] {
            fs::write(root.join(file), "").unwrap();
        }
        let names: Vec<_> = map_tmx_files(&root)
            .unwrap()
            .iter()
            .map(|path| path.strip_prefix(&root).unwrap().to_owned())
            .collect();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            names,
            [
                PathBuf::from("loose.tmx"),
                PathBuf::from("town_01/town_01_ardel.tmx")
            ]
        );
    }
}
