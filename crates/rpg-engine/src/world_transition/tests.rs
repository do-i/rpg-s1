use super::*;
use crate::{
    scenario_path::ScenarioRelativePath,
    tmx_header::{TmxLayerRole, parse_tmx_map_document},
};

#[test]
fn editor_hidden_portal_objects_and_groups_remain_active() {
    let xml = r#"<map orientation="orthogonal" width="4" height="4" tilewidth="32" tileheight="32">
            <group id="900" name="Game Logic"><group id="901" name="Triggers"><objectgroup id="1" name="portals" visible="0">
                <object id="1" x="32" y="0" width="32" height="16" visible="0">
                    <properties>
                        <property name="target_map" value="town"/>
                        <property name="target_position_x" type="int" value="3"/>
                        <property name="target_position_y" type="int" value="4"/>
                    </properties>
                </object>
            </objectgroup></group></group>
        </map>"#;
    let owner = ScenarioRelativePath::try_from("media/maps/shrine.tmx").unwrap();
    let document = parse_tmx_map_document(xml, &owner).unwrap();
    let portals = runtime_portals(&document).unwrap();
    assert_eq!(portals.len(), 1);
    assert_eq!(portals[0].target_map().as_str(), "town");
    assert_eq!(portals[0].target_position(), Position::new(3, 4));
    assert!(
        portals[0]
            .bounds()
            .is_triggered_by(rect(40.0, 0.0, 20.0, 18.0))
    );
}

#[test]
fn python_editor_rectangles_points_and_authored_edges_round_trip_runtime_extraction() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let python = std::env::var_os(crate::env_switches::EDITOR_TEST_PYTHON)
        .unwrap_or_else(|| "python3".into());
    let output = std::process::Command::new(python)
        .current_dir(root)
        .args([
            "-c",
            r#"
from pathlib import Path
from tempfile import TemporaryDirectory
from tools.map_editor.edit.tmx_writer import create_portal, save_portal_target

with TemporaryDirectory(prefix="rpg-editor-runtime-test-") as directory:
    path = Path(directory) / "source.tmx"
    xml = Path("tools/map_editor/tests/fixtures/source.tmx").read_text()
    xml = xml.replace('tilewidth="32" tileheight="32"', 'tilewidth="16" tileheight="24"')
    xml = xml.replace('x="32" y="32" width="32" height="32"',
                      'x="-3.5" y="30.25" width="9.75" height="32.125"')
    path.write_text(xml)
    create_portal(path, (16, 24, 24, 24), "target", (2, 1))
    print(path.read_text(), end="\0")
    point = create_portal(path, (48, 48, 0, 0), "target", (3, 3))
    print(path.read_text(), end="\0")
    save_portal_target(path, point, "source", (1, 2), None)
    print(path.read_text(), end="\0")
    save_portal_target(path, point, "target", (0, 0), (64, 96, 0, 0))
    print(path.read_text(), end="\0")
"#,
        ])
        .output()
        .expect("python3 (or RPG_S1_EDITOR_TEST_PYTHON) must run the stdlib-only editor writer");
    assert!(
        output.status.success(),
        "Python writer failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let xml = String::from_utf8(output.stdout).unwrap();
    let owner = ScenarioRelativePath::try_from("media/maps/source.tmx").unwrap();
    let documents = xml
        .split_terminator('\0')
        .map(|xml| parse_tmx_map_document(xml, &owner).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(documents.len(), 4);
    for (index, document) in documents.iter().enumerate() {
        assert_eq!(document.header().tile_width(), 16);
        assert_eq!(document.header().tile_height(), 24);
        let portals = runtime_portals(document).unwrap();
        assert_eq!(portals.len(), if index == 0 { 2 } else { 3 });
        assert_eq!(
            portals[0].bounds(),
            PortalBounds {
                x: -3.5,
                y: 30.25,
                width: 9.75,
                height: 32.125
            }
        );
        assert_eq!(portals[1].object_id(), 2);
        assert_eq!(
            portals[1].bounds(),
            PortalBounds {
                x: 16.0,
                y: 24.0,
                width: 24.0,
                height: 24.0
            }
        );
        assert_eq!(portals[1].target_position(), Position::new(2, 1));
        if index == 0 {
            continue;
        }
        let point = &portals[2];
        assert_eq!(point.object_id(), 3);
        let (x, y, target, tile) = match index {
            1 => (48.0, 48.0, "target", Position::new(3, 3)),
            2 => (48.0, 48.0, "source", Position::new(1, 2)),
            _ => (64.0, 96.0, "target", Position::new(0, 0)),
        };
        assert_eq!(
            point.bounds(),
            PortalBounds {
                x,
                y,
                width: 0.0,
                height: 0.0
            }
        );
        assert_eq!(point.target_map().as_str(), target);
        assert_eq!(point.target_position(), tile);
        assert!(
            point
                .bounds()
                .is_triggered_by(rect(x as f32 - 10.0, y as f32 - 10.0, 10.0, 10.0))
        );
        assert!(!point.bounds().is_triggered_by(rect(
            x as f32 - 11.0,
            y as f32 - 11.0,
            10.0,
            10.0
        )));
    }
}

fn portals_for(map_id: &str, document: &str) -> Vec<RuntimePortal> {
    let owner = ScenarioRelativePath::try_from(crate::scenario_map_path::map_tmx_relative(
        "media/maps",
        map_id,
    ))
    .unwrap();
    let document = parse_tmx_map_document(document, &owner).unwrap();
    runtime_portals(&document).unwrap()
}

fn ardel_portals() -> Vec<RuntimePortal> {
    portals_for(
        "town_01_ardel",
        include_str!(scenario_file!("media/maps/town_01/town_01_ardel.tmx")),
    )
}

#[test]
fn stair_portals_override_the_approach_direction() {
    let document = include_str!(scenario_file!(
        "media/maps/zone_10/zone_10_hearth_descent_04.tmx"
    ));
    for portal in portals_for("zone_10_hearth_descent_04", document) {
        let mut transition = WorldTransition {
            phase: TransitionPhase::Idle,
            ..default()
        };
        assert!(transition.request(&portal, CardinalDirection::Up));
        assert_eq!(
            transition.pending().unwrap().facing,
            CardinalDirection::Down
        );
    }
    let mut transition = WorldTransition {
        phase: TransitionPhase::Idle,
        ..default()
    };
    assert!(transition.request(&ardel_portals()[0], CardinalDirection::Up));
    assert_eq!(transition.pending().unwrap().facing, CardinalDirection::Up);
}

fn assert_reversible_link(
    source_map: &str,
    source_document: &str,
    destination_map: &str,
    destination_document: &str,
) {
    let outgoing = portals_for(source_map, source_document);
    assert!(
        outgoing
            .iter()
            .any(|portal| portal.target_map().as_str() == destination_map),
        "{source_map} must link to {destination_map}"
    );
    let returning = portals_for(destination_map, destination_document);
    assert!(
        returning
            .iter()
            .any(|portal| portal.target_map().as_str() == source_map),
        "{destination_map} must link back to {source_map}"
    );
}

#[test]
fn sunken_cave_region_portals_cross_opposite_edges_with_safe_inward_landings() {
    use crate::scenario_spatial::collision_occupancy::CollisionOccupancy;

    let maps = [
        (
            "zone_06_mountain_pass_03",
            include_str!(scenario_file!(
                "media/maps/zone_06/zone_06_mountain_pass_03.tmx"
            )),
        ),
        (
            "town_05_ashenveil",
            include_str!(scenario_file!("media/maps/town_05/town_05_ashenveil.tmx")),
        ),
        (
            "zone_07_sunken_cave",
            include_str!(scenario_file!("media/maps/zone_07/zone_07_sunken_cave.tmx")),
        ),
        (
            "zone_08_corrupted_forest",
            include_str!(scenario_file!(
                "media/maps/zone_08/zone_08_corrupted_forest.tmx"
            )),
        ),
        (
            "zone_09_volcanic_region",
            include_str!(scenario_file!(
                "media/maps/zone_09/zone_09_volcanic_region.tmx"
            )),
        ),
        (
            "zone_09_marshal_camp",
            include_str!(scenario_file!(
                "media/maps/zone_09/zone_09_marshal_camp.tmx"
            )),
        ),
    ];
    // Vectors are outward travel in Tiled's y-down coordinate space.
    for (a, b, direction) in [
        (0, 1, Vec2::X),
        (1, 2, Vec2::NEG_Y),
        (2, 3, Vec2::NEG_Y),
        (3, 4, Vec2::X),
        (4, 5, Vec2::X),
    ] {
        for (source, destination, outward) in [(a, b, direction), (b, a, -direction)] {
            let (source_id, source_xml) = maps[source];
            let (destination_id, destination_xml) = maps[destination];
            let parse = |id: &str, xml: &str| {
                let owner = ScenarioRelativePath::try_from(
                    crate::scenario_map_path::map_tmx_relative("media/maps", id),
                )
                .unwrap();
                parse_tmx_map_document(xml, &owner).unwrap()
            };
            let source_doc = parse(source_id, source_xml);
            let destination_doc = parse(destination_id, destination_xml);
            let outgoing = runtime_portals(&source_doc).unwrap();
            let returning = runtime_portals(&destination_doc).unwrap();
            let links = outgoing
                .iter()
                .filter(|p| p.target_map().as_str() == destination_id)
                .collect::<Vec<_>>();
            let returns = returning
                .iter()
                .filter(|p| p.target_map().as_str() == source_id)
                .collect::<Vec<_>>();
            assert_eq!(
                links.len(),
                1,
                "{source_id} needs one exit to {destination_id}"
            );
            assert_eq!(
                returns.len(),
                1,
                "{destination_id} needs one return to {source_id}"
            );
            let portal = links[0];
            let back = returns[0];
            for (doc, bounds, side) in [
                (&source_doc, portal.bounds(), outward),
                (&destination_doc, back.bounds(), -outward),
            ] {
                let width = f64::from(doc.header().width() * doc.header().tile_width());
                let height = f64::from(doc.header().height() * doc.header().tile_height());
                let on_side = if side.x < 0.0 {
                    bounds.x <= 8.0
                } else if side.x > 0.0 {
                    bounds.x + bounds.width >= width - 8.0
                } else if side.y < 0.0 {
                    bounds.y <= 8.0
                } else {
                    bounds.y + bounds.height >= height - 8.0
                };
                assert!(
                    on_side,
                    "{source_id} -> {destination_id}: mismatched edge {bounds:?}"
                );
            }
            let occupancy = CollisionOccupancy::from_tmx_document(&destination_doc).unwrap();
            let arrival = WorldPlayerMotion::from_tile(portal.target_position());
            let assert_clear = |motion: &WorldPlayerMotion| {
                let feet = motion.collision_rect();
                assert!(
                    !occupancy.is_rect_blocked(feet.x, feet.y, feet.width, feet.height),
                    "{source_id} -> {destination_id}: blocked approach at {feet:?}"
                );
            };
            assert_clear(&arrival);
            assert!(
                returning
                    .iter()
                    .all(|p| !p.bounds().is_triggered_by(arrival.collision_rect())),
                "{source_id} -> {destination_id}: arrival overlaps a portal"
            );

            // Facing survives the transition. Continuing in the same direction must
            // move farther into the destination, with a full clear tile ahead.
            let mut inward = arrival;
            for _ in 0..16 {
                inward.set_top_left(inward.top_left() + outward * 2.0);
                assert_clear(&inward);
                assert!(
                    returning
                        .iter()
                        .all(|p| !p.bounds().is_triggered_by(inward.collision_rect()))
                );
            }
            // Reversing direction must walk back through the matching return portal.
            let mut reverse = arrival;
            let mut entered = false;
            for _ in 0..96 {
                assert_clear(&reverse);
                if back.bounds().is_triggered_by(reverse.collision_rect()) {
                    entered = true;
                    break;
                }
                reverse.set_top_left(reverse.top_left() - outward * 2.0);
            }
            assert!(
                entered,
                "{destination_id}: return to {source_id} cannot be entered"
            );
        }
    }
}

#[test]
fn snowbound_monster_house_has_walkable_arrivals_and_five_reachable_spawns() {
    use crate::scenario_spatial::collision_occupancy::CollisionOccupancy;
    let field = include_str!(scenario_file!(
        "media/maps/zone_06/zone_06_mountain_pass_01.tmx"
    ));
    let house = include_str!(scenario_file!(
        "media/maps/zone_06/zone_06_mountain_pass_01_house.tmx"
    ));
    assert_reversible_link(
        "zone_06_mountain_pass_01",
        field,
        "zone_06_mountain_pass_01_house",
        house,
    );
    for (map_id, xml, arrival, direction, steps) in [
        (
            "zone_06_mountain_pass_01",
            field,
            Position::new(19, 35),
            Vec2::new(0.0, -5.0),
            8,
        ),
        (
            "zone_06_mountain_pass_01_house",
            house,
            Position::new(10, 13),
            Vec2::new(0.0, 5.0),
            24,
        ),
    ] {
        let owner = ScenarioRelativePath::try_from(crate::scenario_map_path::map_tmx_relative(
            "media/maps",
            map_id,
        ))
        .unwrap();
        let doc = parse_tmx_map_document(xml, &owner).unwrap();
        let occupancy = CollisionOccupancy::from_tmx_document(&doc).unwrap();
        let links = runtime_portals(&doc).unwrap();
        let mut motion = WorldPlayerMotion::from_tile(arrival);
        let feet = motion.collision_rect();
        assert!(!occupancy.is_rect_blocked(feet.x, feet.y, feet.width, feet.height));
        assert!(
            links.iter().all(|p| !p.bounds().is_triggered_by(feet)),
            "arrival immediately exits {map_id}"
        );
        let mut entered = false;
        for _ in 0..steps {
            let feet = motion.collision_rect();
            assert!(!occupancy.is_rect_blocked(feet.x, feet.y, feet.width, feet.height));
            if links.iter().any(|p| p.bounds().is_triggered_by(feet)) {
                entered = true;
                break;
            }
            motion.set_top_left(motion.top_left() + direction);
        }
        assert!(entered, "cannot walk through {map_id} doorway");
        if map_id.ends_with("_house") {
            let mut reached = BTreeSet::from([(10, 13)]);
            let mut pending = vec![(10, 13)];
            while let Some((x, y)) = pending.pop() {
                for next in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                    let feet = WorldPlayerMotion::from_tile(Position::new(next.0, next.1))
                        .collision_rect();
                    if !occupancy.is_rect_blocked(feet.x, feet.y, feet.width, feet.height)
                        && reached.insert(next)
                    {
                        pending.push(next);
                    }
                }
            }
            let spawn = doc
                .tile_layers()
                .iter()
                .find(|l| l.name() == "spawn_tile")
                .unwrap();
            let positions = spawn
                .gids()
                .iter()
                .enumerate()
                .filter(|(_, gid)| gid.global_id() != 0)
                .map(|(i, _)| {
                    (
                        (i as u32 % spawn.width()) as i32,
                        (i as u32 / spawn.width()) as i32,
                    )
                })
                .collect::<Vec<_>>();
            assert_eq!(positions.len(), 5);
            assert!(
                positions.iter().all(|p| reached.contains(p)),
                "unreachable spawn"
            );
            assert!(
                positions
                    .iter()
                    .all(|&(x, y)| (x - 10).abs() + (y - 13).abs() >= 5),
                "spawn too close to arrival"
            );
        }
    }
}

#[test]
fn ardel_runtime_portals_use_inset_doorway_bounds_and_preserve_destinations() {
    let portals = ardel_portals();
    assert_eq!(portals.len(), 9);
    let house = portals
        .iter()
        .find(|portal| portal.target_map().as_str() == "town_01_ardel_house_01")
        .unwrap();
    assert_eq!(house.object_id(), 7);
    assert_eq!(house.name(), Some("house_cheif"));
    assert_eq!(
        house.bounds(),
        PortalBounds {
            x: 68.0,
            y: 152.0,
            width: 56.0,
            height: 6.0
        }
    );
    assert_eq!(house.target_map().as_str(), "town_01_ardel_house_01");
    assert_eq!(house.target_position(), Position::new(10, 11));
}

#[test]
fn every_ardel_outgoing_destination_has_a_return_portal() {
    let portals = ardel_portals();
    let destinations = portals
        .iter()
        .map(|portal| portal.target_map().as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        destinations,
        [
            "zone_01_starting_forest",
            "town_01_ardel_house_01",
            "town_01_ardel_shop_01",
            "town_01_ardel_inn_01",
            "town_01_ardel_shrine",
            "town_01_ardel_shop_weapon",
            "town_01_ardel_shop_item",
            "town_01_ardel_shop_mc",
            "town_01_ardel_shop_armor",
        ]
    );

    let return_documents = [
        (
            "town_01_ardel_shop_weapon",
            include_str!(scenario_file!(
                "media/maps/town_01/town_01_ardel_shop_weapon.tmx"
            )),
        ),
        (
            "town_01_ardel_shop_armor",
            include_str!(scenario_file!(
                "media/maps/town_01/town_01_ardel_shop_armor.tmx"
            )),
        ),
        (
            "town_01_ardel_shop_item",
            include_str!(scenario_file!(
                "media/maps/town_01/town_01_ardel_shop_item.tmx"
            )),
        ),
        (
            "town_01_ardel_shop_mc",
            include_str!(scenario_file!(
                "media/maps/town_01/town_01_ardel_shop_mc.tmx"
            )),
        ),
        (
            "town_01_ardel_house_01",
            include_str!(scenario_file!(
                "media/maps/town_01/town_01_ardel_house_01.tmx"
            )),
        ),
        (
            "town_01_ardel_shop_01",
            include_str!(scenario_file!(
                "media/maps/town_01/town_01_ardel_shop_01.tmx"
            )),
        ),
        (
            "town_01_ardel_inn_01",
            include_str!(scenario_file!(
                "media/maps/town_01/town_01_ardel_inn_01.tmx"
            )),
        ),
        (
            "town_01_ardel_shrine",
            include_str!(scenario_file!(
                "media/maps/town_01/town_01_ardel_shrine.tmx"
            )),
        ),
        (
            "zone_01_starting_forest",
            include_str!(scenario_file!(
                "media/maps/zone_01/zone_01_starting_forest.tmx"
            )),
        ),
    ];
    for (map_id, document) in return_documents {
        let returns_to_ardel = portals_for(map_id, document)
            .into_iter()
            .filter(|portal| portal.target_map().as_str() == "town_01_ardel")
            .count();
        assert!(
            returns_to_ardel > 0,
            "{map_id} must have a loadable return portal to Ardel"
        );
    }
}

#[test]
fn ardel_house_portal_is_a_reversible_link() {
    assert_reversible_link(
        "town_01_ardel",
        include_str!(scenario_file!("media/maps/town_01/town_01_ardel.tmx")),
        "town_01_ardel_house_01",
        include_str!(scenario_file!(
            "media/maps/town_01/town_01_ardel_house_01.tmx"
        )),
    );
    let returns = portals_for(
        "town_01_ardel_house_01",
        include_str!(scenario_file!(
            "media/maps/town_01/town_01_ardel_house_01.tmx"
        )),
    );
    // The second portal is the stair up to Elise's room.
    assert_eq!(returns.len(), 2);
    let street = returns
        .iter()
        .find(|portal| portal.target_map().as_str() == "town_01_ardel")
        .unwrap();
    assert_eq!(street.target_position(), Position::new(3, 5));
    assert_reversible_link(
        "town_01_ardel_house_01",
        include_str!(scenario_file!(
            "media/maps/town_01/town_01_ardel_house_01.tmx"
        )),
        "town_01_ardel_house_02",
        include_str!(scenario_file!(
            "media/maps/town_01/town_01_ardel_house_02.tmx"
        )),
    );
}

#[test]
fn ardel_shop_portal_is_a_reversible_link() {
    assert_reversible_link(
        "town_01_ardel",
        include_str!(scenario_file!("media/maps/town_01/town_01_ardel.tmx")),
        "town_01_ardel_shop_01",
        include_str!(scenario_file!(
            "media/maps/town_01/town_01_ardel_shop_01.tmx"
        )),
    );
    let returns = portals_for(
        "town_01_ardel_shop_01",
        include_str!(scenario_file!(
            "media/maps/town_01/town_01_ardel_shop_01.tmx"
        )),
    );
    assert_eq!(returns.len(), 1);
    assert_eq!(returns[0].target_position(), Position::new(15, 4));
}

#[test]
fn ardel_inn_portal_is_a_reversible_link() {
    assert_reversible_link(
        "town_01_ardel",
        include_str!(scenario_file!("media/maps/town_01/town_01_ardel.tmx")),
        "town_01_ardel_inn_01",
        include_str!(scenario_file!(
            "media/maps/town_01/town_01_ardel_inn_01.tmx"
        )),
    );
    let returns = portals_for(
        "town_01_ardel_inn_01",
        include_str!(scenario_file!(
            "media/maps/town_01/town_01_ardel_inn_01.tmx"
        )),
    );
    assert_eq!(returns.len(), 1);
    assert_eq!(returns[0].target_position(), Position::new(24, 4));
}

/// The camp is not optional scenery: it sits *in* the road, so
/// zone 9 does not reach the stronghold directly and the stronghold does not reach
/// zone 9. Every run passes the Cinder Marshal.
#[test]
fn the_marshal_camp_sits_between_the_volcanic_region_and_the_final_stronghold() {
    const VOLCANIC: &str = include_str!(scenario_file!(
        "media/maps/zone_09/zone_09_volcanic_region.tmx"
    ));
    const CAMP: &str = include_str!(scenario_file!(
        "media/maps/zone_09/zone_09_marshal_camp.tmx"
    ));
    const STRONGHOLD: &str = include_str!(scenario_file!(
        "media/maps/zone_10/zone_10_final_stronghold.tmx"
    ));

    assert_reversible_link(
        "zone_09_volcanic_region",
        VOLCANIC,
        "zone_09_marshal_camp",
        CAMP,
    );
    assert_reversible_link(
        "zone_09_marshal_camp",
        CAMP,
        "zone_10_final_stronghold",
        STRONGHOLD,
    );

    let volcanic = portals_for("zone_09_volcanic_region", VOLCANIC);
    assert!(
        !volcanic
            .iter()
            .any(|portal| portal.target_map().as_str() == "zone_10_final_stronghold"),
        "the old direct road must be gone, or the camp can be walked past"
    );
    let stronghold = portals_for("zone_10_final_stronghold", STRONGHOLD);
    assert!(
        !stronghold
            .iter()
            .any(|portal| portal.target_map().as_str() == "zone_09_volcanic_region"),
        "and gone in the returning direction too"
    );

    // Two ways in and out, and the eastern one is the single tile the Marshal stands in.
    let camp = portals_for("zone_09_marshal_camp", CAMP);
    assert_eq!(camp.len(), 2);
}

#[test]
fn ardel_shrine_portal_is_a_reversible_link() {
    assert_reversible_link(
        "town_01_ardel",
        include_str!(scenario_file!("media/maps/town_01/town_01_ardel.tmx")),
        "town_01_ardel_shrine",
        include_str!(scenario_file!(
            "media/maps/town_01/town_01_ardel_shrine.tmx"
        )),
    );
    let returns = portals_for(
        "town_01_ardel_shrine",
        include_str!(scenario_file!(
            "media/maps/town_01/town_01_ardel_shrine.tmx"
        )),
    );
    assert_eq!(returns.len(), 1);
    assert_eq!(returns[0].target_position(), Position::new(52, 5));
}

#[test]
fn starting_forest_portals_cover_the_ardel_return_and_reversible_plains_boundary() {
    let forest_document = include_str!(scenario_file!(
        "media/maps/zone_01/zone_01_starting_forest.tmx"
    ));
    let forest = portals_for("zone_01_starting_forest", forest_document);
    assert_eq!(forest.len(), 2);
    let destinations = forest
        .iter()
        .map(|portal| (portal.target_map().as_str(), portal.target_position()))
        .collect::<Vec<_>>();
    assert_eq!(
        destinations,
        [
            ("zone_02_open_plains", Position::new(58, 6)),
            ("town_01_ardel", Position::new(20, 15)),
        ]
    );
    assert_eq!(
        ardel_portals()
            .iter()
            .filter(|portal| portal.target_map().as_str() == "zone_01_starting_forest")
            .map(|portal| portal.target_position())
            .collect::<Vec<_>>(),
        [Position::new(28, 1)]
    );
    assert_reversible_link(
        "zone_01_starting_forest",
        forest_document,
        "zone_02_open_plains",
        include_str!(scenario_file!("media/maps/zone_02/zone_02_open_plains.tmx")),
    );
}

fn open_plains_document() -> &'static str {
    include_str!(scenario_file!("media/maps/zone_02/zone_02_open_plains.tmx"))
}

fn open_plains_portals() -> Vec<RuntimePortal> {
    portals_for("zone_02_open_plains", open_plains_document())
}

fn millhaven_document() -> &'static str {
    include_str!(scenario_file!("media/maps/town_02/town_02_millhaven.tmx"))
}

fn millhaven_portals() -> Vec<RuntimePortal> {
    portals_for("town_02_millhaven", millhaven_document())
}

#[test]
fn open_plains_portals_cover_all_four_authored_exits() {
    let portals = open_plains_portals();
    let destinations = portals
        .iter()
        .map(|portal| (portal.target_map().as_str(), portal.target_position()))
        .collect::<Vec<_>>();
    assert_eq!(
        destinations,
        [
            ("zone_02_open_plains_cave_02", Position::new(8, 27)),
            ("zone_01_starting_forest", Position::new(1, 26)),
            ("town_02_millhaven", Position::new(19, 39)),
            ("zone_03_marshland", Position::new(40, 1)),
        ]
    );
}

#[test]
fn open_plains_cave_chain_links_plains_and_cave_02_and_cave_01_with_no_direct_plains_cave_01_link()
{
    let cave_01_document = include_str!(scenario_file!(
        "media/maps/zone_02/zone_02_open_plains_cave_01.tmx"
    ));
    let cave_02_document = include_str!(scenario_file!(
        "media/maps/zone_02/zone_02_open_plains_cave_02.tmx"
    ));
    let cave_01 = portals_for("zone_02_open_plains_cave_01", cave_01_document);
    let cave_02 = portals_for("zone_02_open_plains_cave_02", cave_02_document);

    // Cave_01's sole exit leads deeper into cave_02, never directly back to the plains.
    assert_eq!(cave_01.len(), 1);
    assert_eq!(
        cave_01[0].target_map().as_str(),
        "zone_02_open_plains_cave_02"
    );
    assert_eq!(cave_01[0].target_position(), Position::new(58, 19));
    assert!(
        !cave_01
            .iter()
            .any(|portal| portal.target_map().as_str() == "zone_02_open_plains")
    );

    // Cave_02 is the hinge: one exit returns to the plains, the other continues to cave_01.
    assert_eq!(cave_02.len(), 2);
    let cave_02_destinations = cave_02
        .iter()
        .map(|portal| (portal.target_map().as_str(), portal.target_position()))
        .collect::<Vec<_>>();
    assert_eq!(
        cave_02_destinations,
        [
            ("zone_02_open_plains", Position::new(55, 3)),
            ("zone_02_open_plains_cave_01", Position::new(1, 3)),
        ]
    );

    assert_reversible_link(
        "zone_02_open_plains",
        open_plains_document(),
        "zone_02_open_plains_cave_02",
        cave_02_document,
    );
    assert_reversible_link(
        "zone_02_open_plains_cave_01",
        cave_01_document,
        "zone_02_open_plains_cave_02",
        cave_02_document,
    );
}

#[test]
fn millhaven_portals_cover_every_interior_with_reversible_return_links() {
    let destinations = millhaven_portals()
        .iter()
        .map(|portal| {
            (
                portal.target_map().as_str().to_owned(),
                portal.target_position(),
            )
        })
        .collect::<Vec<_>>();
    let expected = [
        ("town_02_millhaven_mill", Position::new(10, 11)),
        ("town_02_millhaven_inn", Position::new(5, 9)),
        ("zone_02_open_plains", Position::new(2, 1)),
        ("town_02_millhaven_shop_weapon", Position::new(7, 10)),
        ("town_02_millhaven_shop_armor", Position::new(7, 10)),
        ("town_02_millhaven_shop", Position::new(7, 10)),
        ("town_02_millhaven_shop_mc", Position::new(7, 10)),
        ("town_02_millhaven_house_01", Position::new(7, 9)),
        ("town_02_millhaven_house_02", Position::new(4, 7)),
    ]
    .map(|(id, position)| (id.to_owned(), position));
    assert_eq!(destinations, expected);
    let interiors = [
        (
            "town_02_millhaven_mill",
            include_str!(scenario_file!(
                "media/maps/town_02/town_02_millhaven_mill.tmx"
            )),
            Position::new(20, 16),
        ),
        (
            "town_02_millhaven_inn",
            include_str!(scenario_file!(
                "media/maps/town_02/town_02_millhaven_inn.tmx"
            )),
            Position::new(9, 35),
        ),
        (
            "town_02_millhaven_shop_weapon",
            include_str!(scenario_file!(
                "media/maps/town_02/town_02_millhaven_shop_weapon.tmx"
            )),
            Position::new(9, 6),
        ),
        (
            "town_02_millhaven_shop_armor",
            include_str!(scenario_file!(
                "media/maps/town_02/town_02_millhaven_shop_armor.tmx"
            )),
            Position::new(18, 6),
        ),
        (
            "town_02_millhaven_shop",
            include_str!(scenario_file!(
                "media/maps/town_02/town_02_millhaven_shop.tmx"
            )),
            Position::new(27, 6),
        ),
        (
            "town_02_millhaven_shop_mc",
            include_str!(scenario_file!(
                "media/maps/town_02/town_02_millhaven_shop_mc.tmx"
            )),
            Position::new(36, 6),
        ),
        (
            "town_02_millhaven_house_01",
            include_str!(scenario_file!(
                "media/maps/town_02/town_02_millhaven_house_01.tmx"
            )),
            Position::new(36, 16),
        ),
        (
            "town_02_millhaven_house_02",
            include_str!(scenario_file!(
                "media/maps/town_02/town_02_millhaven_house_02.tmx"
            )),
            Position::new(35, 36),
        ),
    ];
    for (map_id, document, expected_return_position) in interiors {
        assert_reversible_link("town_02_millhaven", millhaven_document(), map_id, document);
        let returns = portals_for(map_id, document);
        assert_eq!(returns.len(), 1);
        assert_eq!(returns[0].target_map().as_str(), "town_02_millhaven");
        assert_eq!(returns[0].target_position(), expected_return_position);
    }
    assert_reversible_link(
        "town_02_millhaven",
        millhaven_document(),
        "zone_02_open_plains",
        open_plains_document(),
    );
}

fn marshland_document() -> &'static str {
    include_str!(scenario_file!("media/maps/zone_03/zone_03_marshland.tmx"))
}

fn marshland_portals() -> Vec<RuntimePortal> {
    portals_for("zone_03_marshland", marshland_document())
}

fn harborgate_document() -> &'static str {
    include_str!(scenario_file!("media/maps/town_03/town_03_harborgate.tmx"))
}

fn harborgate_portals() -> Vec<RuntimePortal> {
    portals_for("town_03_harborgate", harborgate_document())
}

#[test]
fn marshland_portals_cover_all_three_authored_exits_including_the_w12_4_boundary() {
    let portals = marshland_portals();
    let destinations = portals
        .iter()
        .map(|portal| (portal.target_map().as_str(), portal.target_position()))
        .collect::<Vec<_>>();
    assert_eq!(
        destinations,
        [
            ("zone_02_open_plains", Position::new(3, 38)),
            ("zone_04_ancient_ruins_01_gate", Position::new(70, 29)),
            ("town_03_harborgate", Position::new(4, 1)),
        ]
    );

    // The plains-to-Marshland boundary is reversible: the plains' Marshland exit lands back on
    // this same portal's return position.
    assert_reversible_link(
        "zone_03_marshland",
        marshland_document(),
        "zone_02_open_plains",
        open_plains_document(),
    );
    let plains_to_marshland = open_plains_portals()
        .into_iter()
        .find(|portal| portal.target_map().as_str() == "zone_03_marshland")
        .unwrap();
    assert_eq!(plains_to_marshland.target_position(), Position::new(40, 1));

    // The Ancient Ruins boundary only needs to parse here; the destination
    // map is out of this test's scope and asserting a reverse link would be a false
    // claim about content it does not own.
    assert!(
        portals
            .iter()
            .any(|portal| portal.target_map().as_str() == "zone_04_ancient_ruins_01_gate")
    );
}

#[test]
fn harborgate_authored_doors_have_reversible_interior_links() {
    let destinations = harborgate_portals()
        .iter()
        .map(|portal| {
            (
                portal.target_map().as_str().to_owned(),
                portal.target_position(),
            )
        })
        .collect::<Vec<_>>();
    let expected = [
        ("town_03_harborgate_inn", Position::new(5, 9)),
        ("town_03_harborgate_harbormaster", Position::new(10, 11)),
        ("zone_03_marshland", Position::new(57, 58)),
        ("town_03_harborgate_shop_weapon", Position::new(7, 10)),
        ("town_03_harborgate_shop_armor", Position::new(7, 10)),
        ("town_03_harborgate_shop_item", Position::new(7, 10)),
        ("town_03_harborgate_shop_mc", Position::new(7, 10)),
        ("town_03_harborgate_shop", Position::new(7, 9)),
        ("town_03_harborgate_house_02", Position::new(4, 7)),
        ("town_03_harborgate_storage", Position::new(7, 11)),
        ("town_03_harborgate_quarantine", Position::new(5, 13)),
    ]
    .map(|(id, position)| (id.to_owned(), position));
    assert_eq!(destinations, expected);
    let interiors = [
        (
            "town_03_harborgate_inn",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_harborgate_inn.tmx"
            )),
            Position::new(9, 25),
        ),
        (
            "town_03_harborgate_harbormaster",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_harborgate_harbormaster.tmx"
            )),
            Position::new(35, 26),
        ),
        (
            "town_03_harborgate_shop_weapon",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_harborgate_shop_weapon.tmx"
            )),
            Position::new(6, 37),
        ),
        (
            "town_03_harborgate_shop_armor",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_harborgate_shop_armor.tmx"
            )),
            Position::new(15, 37),
        ),
        (
            "town_03_harborgate_shop_item",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_harborgate_shop_item.tmx"
            )),
            Position::new(24, 37),
        ),
        (
            "town_03_harborgate_shop_mc",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_harborgate_shop_mc.tmx"
            )),
            Position::new(33, 37),
        ),
        (
            "town_03_harborgate_shop",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_harborgate_shop.tmx"
            )),
            Position::new(20, 6),
        ),
        (
            "town_03_harborgate_house_02",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_harborgate_house_02.tmx"
            )),
            Position::new(36, 6),
        ),
        (
            "town_03_harborgate_storage",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_harborgate_storage.tmx"
            )),
            Position::new(7, 16),
        ),
        (
            "town_03_harborgate_quarantine",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_harborgate_quarantine.tmx"
            )),
            Position::new(31, 14),
        ),
    ];
    for (map_id, document, expected_return_position) in interiors {
        assert_reversible_link(
            "town_03_harborgate",
            harborgate_document(),
            map_id,
            document,
        );
        let returns = portals_for(map_id, document);
        assert_eq!(returns.len(), 1);
        assert_eq!(returns[0].target_map().as_str(), "town_03_harborgate");
        assert_eq!(returns[0].target_position(), expected_return_position);
    }
    assert_reversible_link(
        "town_03_harborgate",
        harborgate_document(),
        "zone_03_marshland",
        marshland_document(),
    );
}

fn ancient_ruins_gate_document() -> &'static str {
    include_str!(scenario_file!(
        "media/maps/zone_04/zone_04_ancient_ruins_01_gate.tmx"
    ))
}

fn ancient_ruins_courtyard_document() -> &'static str {
    include_str!(scenario_file!(
        "media/maps/zone_04/zone_04_ancient_ruins_02_courtyard.tmx"
    ))
}

fn ancient_ruins_sanctum_document() -> &'static str {
    include_str!(scenario_file!(
        "media/maps/zone_04/zone_04_ancient_ruins_03_sanctum.tmx"
    ))
}

fn ruinwatch_document() -> &'static str {
    include_str!(scenario_file!("media/maps/town_03/town_03_ruinwatch.tmx"))
}

#[test]
fn ancient_ruins_portals_close_the_marshland_gate_courtyard_and_sanctum_graph() {
    let gate = portals_for(
        "zone_04_ancient_ruins_01_gate",
        ancient_ruins_gate_document(),
    );
    assert_eq!(
        gate.iter()
            .map(|portal| (portal.target_map().as_str(), portal.target_position()))
            .collect::<Vec<_>>(),
        [
            ("zone_04_ancient_ruins_02_courtyard", Position::new(66, 24),),
            ("zone_03_marshland", Position::new(1, 43)),
            ("town_03_ruinwatch", Position::new(19, 29)),
        ]
    );
    assert_reversible_link(
        "zone_04_ancient_ruins_01_gate",
        ancient_ruins_gate_document(),
        "zone_03_marshland",
        marshland_document(),
    );
    assert_reversible_link(
        "zone_04_ancient_ruins_01_gate",
        ancient_ruins_gate_document(),
        "zone_04_ancient_ruins_02_courtyard",
        ancient_ruins_courtyard_document(),
    );

    let courtyard = portals_for(
        "zone_04_ancient_ruins_02_courtyard",
        ancient_ruins_courtyard_document(),
    );
    assert_eq!(
        courtyard
            .iter()
            .map(|portal| (portal.target_map().as_str(), portal.target_position()))
            .collect::<Vec<_>>(),
        [
            ("zone_04_ancient_ruins_01_gate", Position::new(1, 29),),
            ("zone_04_ancient_ruins_03_sanctum", Position::new(58, 34),),
        ]
    );
    assert_reversible_link(
        "zone_04_ancient_ruins_02_courtyard",
        ancient_ruins_courtyard_document(),
        "zone_04_ancient_ruins_03_sanctum",
        ancient_ruins_sanctum_document(),
    );

    let sanctum = portals_for(
        "zone_04_ancient_ruins_03_sanctum",
        ancient_ruins_sanctum_document(),
    );
    assert_eq!(
        sanctum
            .iter()
            .map(|portal| (portal.target_map().as_str(), portal.target_position()))
            .collect::<Vec<_>>(),
        [
            ("zone_04_ancient_ruins_02_courtyard", Position::new(1, 24),),
            ("zone_05_mountain_foothills_01", Position::new(12, 56),),
        ]
    );
}

#[test]
fn ruinwatch_portals_cover_every_interior_with_reversible_return_links() {
    let portals = portals_for("town_03_ruinwatch", ruinwatch_document());
    assert_eq!(
        portals
            .iter()
            .map(|portal| (portal.target_map().as_str(), portal.target_position()))
            .collect::<Vec<_>>(),
        [
            ("town_03_ruinwatch_shop_weapon", Position::new(7, 9)),
            ("town_03_ruinwatch_shop_armor", Position::new(7, 9)),
            ("town_03_ruinwatch_inn", Position::new(7, 5)),
            ("town_03_ruinwatch_shop_mc", Position::new(7, 9)),
            ("zone_04_ancient_ruins_01_gate", Position::new(53, 1),),
            ("town_03_ruinwatch_monastery_vaults", Position::new(11, 20)),
            ("town_03_ruinwatch_storage", Position::new(4, 8)),
            ("town_03_ruinwatch_shop", Position::new(7, 9)),
            ("town_03_ruinwatch_shop_apothecary", Position::new(7, 9)),
        ]
    );

    let interiors = [
        (
            "town_03_ruinwatch_inn",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_ruinwatch_inn.tmx"
            )),
            Position::new(9, 25),
        ),
        (
            "town_03_ruinwatch_shop",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_ruinwatch_shop.tmx"
            )),
            Position::new(54, 7),
        ),
        (
            "town_03_ruinwatch_monastery_vaults",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_ruinwatch_monastery_vaults.tmx"
            )),
            Position::new(45, 16),
        ),
        (
            "town_03_ruinwatch_shop_weapon",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_ruinwatch_shop_weapon.tmx"
            )),
            Position::new(20, 6),
        ),
        (
            "town_03_ruinwatch_shop_armor",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_ruinwatch_shop_armor.tmx"
            )),
            Position::new(36, 6),
        ),
        (
            "town_03_ruinwatch_shop_mc",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_ruinwatch_shop_mc.tmx"
            )),
            Position::new(35, 26),
        ),
        (
            "town_03_ruinwatch_storage",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_ruinwatch_storage.tmx"
            )),
            Position::new(55, 25),
        ),
        (
            "town_03_ruinwatch_shop_apothecary",
            include_str!(scenario_file!(
                "media/maps/town_03/town_03_ruinwatch_shop_apothecary.tmx"
            )),
            Position::new(45, 6),
        ),
    ];
    for (map_id, document, expected_return_position) in interiors {
        assert_reversible_link("town_03_ruinwatch", ruinwatch_document(), map_id, document);
        let returns = portals_for(map_id, document);
        assert_eq!(returns.len(), 1);
        assert_eq!(returns[0].target_map().as_str(), "town_03_ruinwatch");
        assert_eq!(returns[0].target_position(), expected_return_position);
    }

    assert_reversible_link(
        "town_03_ruinwatch",
        ruinwatch_document(),
        "zone_04_ancient_ruins_01_gate",
        ancient_ruins_gate_document(),
    );
}

// Follow cardinal waypoints one pixel at a time. Each leg must begin clear
// of triggers and reach only the intended exit on its final segment.
fn walk(id: &str, xml: &str, start: Position, path: &[(i32, i32)], target: &str) -> Position {
    use crate::scenario_spatial::collision_occupancy::CollisionOccupancy;
    let owner = ScenarioRelativePath::try_from(crate::scenario_map_path::map_tmx_relative(
        "media/maps",
        id,
    ))
    .unwrap();
    let doc = parse_tmx_map_document(xml, &owner).unwrap();
    let collision = CollisionOccupancy::from_tmx_document(&doc).unwrap();
    let portals = runtime_portals(&doc).unwrap();
    let mut motion = WorldPlayerMotion::from_tile(start);
    let mut previous = start;
    for (segment, &(x, y)) in path.iter().enumerate() {
        let dx = x - previous.x;
        let dy = y - previous.y;
        assert!(dx == 0 || dy == 0);
        let step = Vec2::new(dx.signum() as f32, dy.signum() as f32);
        for pixel in 0..=32 * (dx.abs() + dy.abs()) {
            if pixel > 0 {
                motion.set_top_left(motion.top_left() + step);
            }
            let feet = motion.collision_rect();
            assert!(
                !collision.is_rect_blocked(feet.x, feet.y, feet.width, feet.height),
                "{id}: {feet:?}"
            );
            if let Some(p) = portals.iter().find(|p| p.bounds().is_triggered_by(feet)) {
                assert!(
                    pixel > 0 && segment + 1 == path.len(),
                    "early trigger in {id}"
                );
                assert_eq!(p.target_map().as_str(), target);
                return p.target_position();
            }
        }
        previous = Position::new(x, y);
    }
    panic!("missed {id} -> {target}");
}

#[test]
fn plains_exits_can_be_walked_in_both_directions_from_their_landing_tiles() {
    let plains = "zone_02_open_plains";
    for (id, xml, start, exit, back) in [
        (
            "zone_01_starting_forest",
            include_str!(scenario_file!(
                "media/maps/zone_01/zone_01_starting_forest.tmx"
            )),
            Position::new(58, 6),
            (60, 6),
            (-1, 26),
        ),
        (
            "town_02_millhaven",
            millhaven_document(),
            Position::new(2, 1),
            (2, -1),
            (19, 41),
        ),
        (
            "zone_02_open_plains_cave_02",
            include_str!(scenario_file!(
                "media/maps/zone_02/zone_02_open_plains_cave_02.tmx"
            )),
            Position::new(55, 3),
            (55, 1),
            (8, 30),
        ),
        (
            "zone_03_marshland",
            marshland_document(),
            Position::new(3, 38),
            (3, 40),
            (40, -1),
        ),
    ] {
        let landing = walk(plains, open_plains_document(), start, &[exit], id);
        assert_eq!(walk(id, xml, landing, &[back], plains), start);
    }
}

#[test]
fn palace_and_quarantine_routes_walk_to_the_npcs_and_back_without_bouncing() {
    let town = "town_04_frostholm";
    let palace = "town_04_frostholm_palace";
    let vault = "town_04_frostholm_vault";
    let town_xml = include_str!(scenario_file!("media/maps/town_04/town_04_frostholm.tmx"));
    let palace_xml = include_str!(scenario_file!(
        "media/maps/town_04/town_04_frostholm_palace.tmx"
    ));
    let vault_xml = include_str!(scenario_file!(
        "media/maps/town_04/town_04_frostholm_vault.tmx"
    ));
    let door = Position::new(30, 11);
    let entry = walk(
        town,
        town_xml,
        Position::new(20, 23),
        &[(20, 24), (30, 24), (30, 10)],
        palace,
    );
    let chamber = "town_04_frostholm_antechamber";
    let chamber_xml = include_str!(scenario_file!(
        "media/maps/town_04/town_04_frostholm_antechamber.tmx"
    ));
    // Both doors lead to the same room. Walk across it and leave by the opposite door.
    for (hall_x, arrival_x, exit_x, return_x) in [(6, 3, 14, 18), (18, 14, 3, 6)] {
        let arrival = walk(
            palace,
            palace_xml,
            entry,
            &[(12, 7), (12, 9), (hall_x, 9), (hall_x, 4)],
            chamber,
        );
        assert_eq!(arrival, Position::new(arrival_x, 9));
        let stairs = walk(chamber, chamber_xml, arrival, &[(8, 9), (8, 2)], vault);
        // Approach Warden Hild at (8,4) before returning down the corridor.
        let back = walk(
            vault,
            vault_xml,
            stairs,
            &[(5, 5), (8, 5), (5, 5), (5, 11)],
            chamber,
        );
        assert_eq!(back, Position::new(8, 3));
        let hall = walk(
            chamber,
            chamber_xml,
            back,
            &[(8, 9), (exit_x, 9), (exit_x, 11)],
            palace,
        );
        assert_eq!(hall, Position::new(return_x, 5));
        let landing = walk(
            palace,
            palace_xml,
            hall,
            &[(return_x, 9), (12, 9), (12, 17)],
            town,
        );
        assert_eq!(landing, door);
    }
    walk(
        town,
        town_xml,
        door,
        &[(30, 24), (20, 24), (20, 22)],
        "town_04_frostholm_house_02",
    );

    let harbor = "town_03_harborgate";
    let ward = "town_03_harborgate_quarantine";
    let entry = walk(
        harbor,
        harborgate_document(),
        Position::new(7, 16),
        &[(11, 16), (11, 15), (31, 15), (31, 13)],
        ward,
    );
    // Approach Maren from below and Edda from the west before leaving.
    let landing = walk(
        ward,
        include_str!(scenario_file!(
            "media/maps/town_03/town_03_harborgate_quarantine.tmx"
        )),
        entry,
        &[(5, 7), (8, 7), (8, 6), (14, 6), (14, 7), (5, 7), (5, 15)],
        harbor,
    );
    assert_eq!(landing, Position::new(31, 14));
    walk(
        harbor,
        harborgate_document(),
        landing,
        &[(31, 15), (20, 15), (20, 6), (20, 5)],
        "town_03_harborgate_shop",
    );
}

#[test]
fn town_building_doorways_allow_sideways_passing_and_trigger_on_walking_in() {
    let towns = [
        (
            "town_01_ardel",
            include_str!(scenario_file!("media/maps/town_01/town_01_ardel.tmx")),
            8,
            9,
        ),
        (
            "town_02_millhaven",
            include_str!(scenario_file!("media/maps/town_02/town_02_millhaven.tmx")),
            8,
            8,
        ),
        (
            "town_03_harborgate",
            include_str!(scenario_file!("media/maps/town_03/town_03_harborgate.tmx")),
            10,
            10,
        ),
        (
            "town_03_ruinwatch",
            include_str!(scenario_file!("media/maps/town_03/town_03_ruinwatch.tmx")),
            8,
            8,
        ),
        (
            "town_04_frostholm",
            include_str!(scenario_file!("media/maps/town_04/town_04_frostholm.tmx")),
            9,
            9,
        ),
        (
            "town_05_ashenveil",
            include_str!(scenario_file!("media/maps/town_05/town_05_ashenveil.tmx")),
            11,
            12,
        ),
    ];
    for (map_id, xml, expected_entrances, expected_door_tiles) in towns {
        assert_town_doorway_passage(map_id, xml, expected_entrances, expected_door_tiles);
    }
}

fn assert_town_doorway_passage(
    map_id: &str,
    xml: &str,
    expected_entrances: usize,
    expected_door_tiles: usize,
) {
    use crate::scenario_spatial::collision_occupancy::CollisionOccupancy;

    let owner = ScenarioRelativePath::try_from(crate::scenario_map_path::map_tmx_relative(
        "media/maps",
        map_id,
    ))
    .unwrap();
    let document = parse_tmx_map_document(xml, &owner).unwrap();
    let occupancy = CollisionOccupancy::from_tmx_document(&document).unwrap();
    let portals = runtime_portals(&document).unwrap();
    let entrances = portals
        .iter()
        .filter(|portal| {
            portal
                .target_map()
                .as_str()
                .strip_prefix(map_id)
                .is_some_and(|suffix| suffix.starts_with('_'))
        })
        .collect::<Vec<_>>();
    assert_eq!(entrances.len(), expected_entrances, "{map_id}");
    let door_first_gid = document
        .external_tilesets()
        .iter()
        .find(|tileset| tileset.source().as_str().ends_with("/door.tsx"))
        .unwrap()
        .first_gid();
    let mut door_count = 0;
    for layer in document.tile_layers() {
        if layer.role().is_some_and(TmxLayerRole::is_game_logic) {
            continue;
        }
        for (index, gid) in layer.gids().iter().enumerate() {
            let Some(local_id) = gid.global_id().checked_sub(door_first_gid) else {
                continue;
            };
            if !matches!(local_id, 8..=15 | 24) {
                continue;
            }
            door_count += 1;
            let column = index as u32 % layer.width();
            let row = index as u32 / layer.width();
            let left = (column * occupancy.tile_width()) as f32;
            let bottom = ((row + 1) * occupancy.tile_height()) as f32;
            assert_eq!(occupancy.is_open(column as i32, row as i32), Some(true));

            // Pass in either direction along the pavement, including exact wall contact.
            for y_offset in [0.0, 0.5, 1.0, 7.0, 16.0, 32.0] {
                for x_offset in -32..=64 {
                    let feet = collision_rect(left + x_offset as f32, bottom + y_offset);
                    assert!(
                        entrances
                            .iter()
                            .all(|portal| !portal.bounds().is_triggered_by(feet)),
                        "{map_id}: sideways passage triggered a portal at door {column},{row}"
                    );
                }
            }

            // Walk north from the pavement using the live player's foot rectangle.
            let mut motion =
                WorldPlayerMotion::from_tile(Position::new(column as i32, row as i32 + 1));
            let mut entered = false;
            for _ in 0..8 {
                let feet = motion.collision_rect();
                assert!(!occupancy.is_rect_blocked(feet.x, feet.y, feet.width, feet.height));
                if entrances
                    .iter()
                    .any(|portal| portal.bounds().is_triggered_by(feet))
                {
                    assert!(
                        (bottom - 8.0..bottom).contains(&feet.y),
                        "{map_id}: entrance must trigger just inside the bottom of the door"
                    );
                    entered = true;
                    break;
                }
                motion.set_top_left(motion.top_left() - Vec2::new(0.0, 5.0));
            }
            assert!(
                entered,
                "{map_id}: door {column},{row} cannot be entered from the pavement"
            );
        }
    }
    assert_eq!(
        door_count, expected_door_tiles,
        "{map_id}: include every door leaf"
    );
}

/// A player collision rect (the live 20x18 source-pixel size) at an arbitrary top-left.
fn collision_rect(x: f32, y: f32) -> CharacterCollisionRect {
    rect(x, y, 20.0, 18.0)
}

/// A collision rect of an arbitrary size, for boundary-touching assertions that need a size
/// other than the player's own 20x18.
fn rect(x: f32, y: f32, width: f32, height: f32) -> CharacterCollisionRect {
    CharacterCollisionRect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn entry_detector_emits_once_until_player_leaves_and_reenters() {
    let portals = ardel_portals();
    let mut detector = PortalEntryDetector::default();
    // This rect overlaps only the relocated house doorway among Ardel's ten portals.
    let on_house = collision_rect(100.0, 150.0);
    // Far from every authored Ardel portal (shop/inn/hole/shrine/to_zone_01 included).
    let away = collision_rect(300.0, 300.0);
    assert_eq!(
        detector
            .entered(&portals, on_house)
            .map(RuntimePortal::object_id),
        Some(7)
    );
    assert!(detector.entered(&portals, away).is_none());
    assert!(detector.entered(&portals, away).is_none());
    assert_eq!(
        detector
            .entered(&portals, on_house)
            .map(RuntimePortal::object_id),
        Some(7)
    );
}

#[test]
fn destination_portal_contact_is_seeded_until_the_player_exits() {
    let portals = ardel_portals();
    let house = portals
        .iter()
        .find(|portal| portal.target_map().as_str() == "town_01_ardel_house_01")
        .unwrap();
    let mut transition = WorldTransition {
        phase: TransitionPhase::Publishing,
        pending: Some(PendingTransition {
            target_map: RuntimeMapId::try_new("town_01_ardel").unwrap(),
            target_position: Position::new(3, 5),
            facing: CardinalDirection::Down,
        }),
        ..default()
    };

    transition.destination_published();
    transition.phase = TransitionPhase::Idle;
    let on_house = collision_rect(100.0, 150.0);
    let away = collision_rect(300.0, 300.0);
    assert!(transition.suppress_destination_overlap(&portals, on_house));
    assert!(transition.suppress_destination_overlap(&portals, on_house));
    assert!(transition.suppress_destination_overlap(&portals, away));
    assert!(!transition.suppress_destination_overlap(&portals, away));
    assert_eq!(
        transition
            .detector
            .entered(&portals, on_house)
            .map(RuntimePortal::object_id),
        Some(house.object_id())
    );
}

/// Pins `PortalBounds::is_triggered_by`: edges are inclusive, and a zero-size point portal (a
/// Tiled point object, `width`/`height` both 0) still triggers on exact touch.
#[test]
fn portal_trigger_matches_source_inclusive_edge_and_point_portal_semantics() {
    let point = PortalBounds {
        x: 100.0,
        y: 100.0,
        width: 0.0,
        height: 0.0,
    };
    // Rect's bottom-right corner lands exactly on the point: touches, so it triggers.
    assert!(point.is_triggered_by(rect(90.0, 90.0, 10.0, 10.0)));
    // One pixel short on each axis: no longer reaches the point.
    assert!(!point.is_triggered_by(rect(89.0, 89.0, 10.0, 10.0)));

    let portal = PortalBounds {
        x: 50.0,
        y: 50.0,
        width: 20.0,
        height: 20.0,
    };
    // Rect's left edge lands exactly on the portal's right edge (x = 70): the
    // `<=`/`>=` comparison counts this as a trigger, unlike a strict-inequality tile-box test.
    assert!(portal.is_triggered_by(rect(70.0, 55.0, 10.0, 10.0)));
    // Symmetric case on the portal's left edge (x = 50).
    assert!(portal.is_triggered_by(rect(30.0, 55.0, 20.0, 10.0)));
    // Half a pixel further out no longer touches either edge.
    assert!(!portal.is_triggered_by(rect(70.5, 55.0, 10.0, 10.0)));
}

#[test]
fn fade_locks_input_and_request_cannot_duplicate() {
    let portal = &ardel_portals()[1];
    let mut transition = WorldTransition::default();
    transition.destination_published();
    assert!(transition.input_locked());
    transition.advance_fade(1.0);
    assert_eq!(transition.phase(), TransitionPhase::Idle);
    assert!(!transition.input_locked());
    assert!(transition.request(portal, CardinalDirection::Up));
    assert!(!transition.request(portal, CardinalDirection::Down));
    transition.advance_fade(1.0);
    assert_eq!(transition.phase(), TransitionPhase::Loading);
    assert!(transition.input_locked());
    assert_eq!(transition.pending().unwrap().facing, CardinalDirection::Up);
    transition.destination_committed();
    transition.destination_published();
    assert_eq!(transition.phase(), TransitionPhase::FadingIn);
    transition.advance_fade(1.0);
    assert_eq!(transition.phase(), TransitionPhase::Idle);
    assert!(!transition.input_locked());
}

#[test]
fn direct_destination_uses_the_same_transaction_and_rejects_while_busy() {
    let destination = RuntimeMapId::try_new("zone_01_starting_forest").unwrap();
    let position = Position::new(29, 1);
    let mut transition = WorldTransition {
        phase: TransitionPhase::Idle,
        alpha: 0.0,
        ..default()
    };

    assert!(transition.request_destination(destination.clone(), position, CardinalDirection::Down));
    assert!(!transition.request_destination(destination.clone(), position, CardinalDirection::Up));
    assert_eq!(transition.phase(), TransitionPhase::FadingOut);
    assert_eq!(transition.pending().unwrap().target_map, destination);
    assert_eq!(transition.pending().unwrap().target_position, position);
    assert_eq!(
        transition.pending().unwrap().facing,
        CardinalDirection::Down
    );
}

#[test]
fn failed_destination_keeps_source_location_and_visited_history_unchanged() {
    let source = RuntimeMapId::try_new("town_01_ardel").unwrap();
    let mut map = crate::runtime_map::RuntimeMapState::new(
        source.clone(),
        Position::new(2, 3),
        CardinalDirection::Up,
    );
    let portal = ardel_portals()
        .into_iter()
        .find(|portal| portal.target_map().as_str() == "town_01_ardel_house_01")
        .unwrap();
    let mut transition = WorldTransition {
        phase: TransitionPhase::Idle,
        alpha: 0.0,
        ..default()
    };
    assert!(transition.request(&portal, CardinalDirection::Up));
    transition.advance_fade(1.0);
    transition.destination_failed("invented load failure");

    assert_eq!(map.current(), Some(&source));
    assert_eq!(map.position(), Position::new(2, 3));
    assert_eq!(map.visited().count(), 0);
    assert_eq!(transition.failure(), Some("invented load failure"));

    let pending = PendingTransition {
        target_map: RuntimeMapId::try_new("town_01_ardel_house_01").unwrap(),
        target_position: Position::new(10, 11),
        facing: CardinalDirection::Up,
    };
    map.move_to(pending.target_map, pending.target_position, pending.facing);
    assert!(map.has_visited(&source));
    assert_eq!(map.position(), Position::new(10, 11));
}

#[test]
fn a_denied_contact_retries_live_flags_but_only_notifies_once_per_approach() {
    use crate::{runtime_flags::RuntimeFlags, scenario_condition::FlagConditions};
    let portals = ardel_portals();
    let on_house = collision_rect(100.0, 150.0);
    let away = collision_rect(300.0, 300.0);
    let rule = FlagConditions {
        requires: vec!["boss_defeated".into(), "chief_permission".into()],
        excludes: vec!["bridge_broken".into()],
    };
    let mut flags = RuntimeFlags::default();
    let mut detector = PortalEntryDetector::default();
    let mut attempt = |rect, flags: &RuntimeFlags| {
        detector
            .entered_with_access(&portals, rect, |_| flags.satisfies(&rule))
            .map(|(portal, allowed)| (portal.object_id(), allowed))
    };
    assert_eq!(attempt(on_house, &flags), Some((7, false)));
    for _ in 0..10 {
        assert_eq!(attempt(on_house, &flags), None);
    }
    flags.set("boss_defeated");
    assert_eq!(
        attempt(on_house, &flags),
        None,
        "all requirements are needed"
    );
    flags.set("chief_permission");
    flags.set("bridge_broken");
    assert_eq!(attempt(on_house, &flags), None, "any exclusion blocks");
    flags.unset("bridge_broken");
    assert_eq!(
        attempt(on_house, &flags),
        Some((7, true)),
        "unlock while overlapping"
    );
    flags.unset("chief_permission");
    assert_eq!(
        attempt(on_house, &flags),
        None,
        "no second locked message this approach"
    );
    assert_eq!(attempt(away, &flags), None);
    assert_eq!(attempt(on_house, &flags), Some((7, false)));
}
