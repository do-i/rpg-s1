//! Generic scenario-package primitives shared by the game runtime and content tools.

// Declared before every other module so `scenario_asset!` is textually in scope for their tests.
#[cfg(test)]
#[macro_use]
mod test_support;

pub mod ability_rank;
pub mod engine_config;
pub mod manifest_path_validation;
pub mod scenario_audio;
pub mod scenario_balance;
pub mod scenario_battle_background;
pub mod scenario_class;
pub mod scenario_condition;
pub mod scenario_cross_reference;
pub mod scenario_dialogue;
pub mod scenario_duplicate_id;
pub mod scenario_encounter;
pub mod scenario_enemy;
pub mod scenario_item;
pub mod scenario_item_box;
pub mod scenario_manifest;
pub mod scenario_map;
pub mod scenario_map_path;
pub mod scenario_party;
pub mod scenario_path;
pub mod scenario_quest;
pub mod scenario_recipe;
pub mod scenario_root;
pub mod scenario_spatial;
pub mod scenario_transport;
pub mod scenario_validation_baseline;
pub mod scenario_yaml;
pub mod tmx_header;
pub mod tsx_metadata;
