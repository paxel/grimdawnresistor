mod common;

use common::{character, game, shrine_id, world_map};
use grimdawnresistor::character::Character;
use grimdawnresistor::game::GameData;
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::shrines::{find_shrines, report, run, shrines};

#[test]
fn a_shrine_is_found_by_the_id_in_front_of_its_record() {
    let map = world_map(&[
        (1, "records/interactive/devotionshrinea01.dbr"),
        (2, "records/interactive/devotionshrineb07.dbr"),
    ]);
    assert_eq!(
        find_shrines(&map),
        vec![
            (
                shrine_id(1),
                "records/interactive/devotionshrinea01.dbr".to_string()
            ),
            (
                shrine_id(2),
                "records/interactive/devotionshrineb07.dbr".to_string()
            ),
        ]
    );
    // Other records and a name that is cut off are left out.
    assert!(find_shrines(&world_map(&[(1, "records/interactive/door.dbr")])).is_empty());
    let second = map
        .windows(7)
        .position(|w| w == b"b07.dbr")
        .expect("the second shrine");
    let cut = &map[..second + 2];
    assert_eq!(find_shrines(cut).len(), 1);
}

fn setup(name: &str) -> (GamePaths, GameData, Character) {
    let mut g = game(name);
    g.shrine_records();
    g.write();
    let mut hero = character("Hero");
    hero.shrines = [vec![1, 4], vec![1, 5, 6], vec![9]];
    let file = hero.write(&g.save_dir());
    let paths = GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    };
    let data = GameData::open(&paths).unwrap();
    (paths, data, Character::open(&file).unwrap())
}

#[test]
fn the_savegame_tells_the_restored_shrines_of_each_difficulty() {
    let (_, _, hero) = setup("shrines-save");
    let restored = hero.shrines.unwrap();
    assert_eq!(restored[0], vec![shrine_id(1), shrine_id(4)]);
    assert_eq!(restored[1], vec![shrine_id(1), shrine_id(5), shrine_id(6)]);
    assert_eq!(restored[2], vec![shrine_id(9)]);
}

#[test]
fn shrines_come_in_story_order_with_marks_and_what_they_want() {
    let (paths, data, hero) = setup("shrines-list");
    let listing = shrines(&paths, &data, &hero).unwrap();
    let list = &listing.shrines;
    let rows: Vec<(&str, &str, [bool; 3], Option<String>)> = list
        .iter()
        .map(|s| (s.part.as_str(), s.area.as_str(), s.restored, s.wants()))
        .collect();
    assert_eq!(
        rows,
        vec![
            // Restored on normal and elite: ultimate's offering is next.
            (
                "Act 1",
                "Burial Hill",
                [true, true, false],
                Some("2 Shard".to_string())
            ),
            // No offering is a fight.
            (
                "Act 1",
                "Foggy Bank",
                [false, false, false],
                Some("fight".to_string())
            ),
            // The shrine stands twice in the world; one of the two is
            // restored. Its name is hidden, so the record's note names it.
            (
                "Act 2",
                "Old Town",
                [true, false, false],
                Some("fight".to_string())
            ),
            // Restored on elite, where no shrine of act 2 is.
            (
                "Act 7",
                "Far Realm",
                [false, true, false],
                Some("fight".to_string())
            ),
        ]
    );
    // Foggy Bank is open on normal, where a shrine of act 2 is restored. On
    // elite the only later shrine is one of act 7, with a gap before it:
    // nothing is missed there.
    let missed: Vec<[bool; 3]> = list.iter().map(|s| s.missed).collect();
    assert_eq!(
        missed,
        vec![[false; 3], [true, false, false], [false; 3], [false; 3]]
    );
    // The shrine of the quest gives no point and is not listed; a restored
    // shrine the map does not know is counted.
    assert_eq!(listing.unplaced, [0, 0, 1]);
    let text = report(&hero.name, &listing);
    assert!(text.contains("Normal: 2 of 4 restored"), "{text}");
    assert!(text.contains("Elite: 2 of 4 restored"), "{text}");
    assert!(text.contains("Normal: 2 of 4 restored, 1 missed"), "{text}");
    assert!(
        text.contains("Ultimate: 0 of 4 restored, and 1 more that the world map does not place"),
        "{text}"
    );
    assert!(text.contains(" x x .  Act 1   Burial Hill  2 Shard"), "{text}");
    assert!(text.contains(" ! . .  Act 1   Foggy Bank   fight"), "{text}");
}

#[test]
fn the_world_map_places_its_objects_through_the_pieces_of_the_world() {
    use common::placed_world_map;
    use grimdawnresistor::world::World;
    let map = placed_world_map(
        &[
            (1, "Records/Thing/A.dbr", 10, [10.0, 3.0, 0.0]),
            (2, "records/thing/b.dbr", 11, [0.0, 0.0, 10.0]),
            (3, "records/thing/c.dbr", 12, [0.0; 3]),
            (4, "records/other/d.dbr", 10, [0.0; 3]),
        ],
        &[
            (10, [100, 0, 0], "Records/Zone/Town.dbr", "Levels/Region0A001.lvl"),
            (11, [100, 5, 0], "", "Levels/Undergrounds/RegionUG_Cave.lvl"),
        ],
    );
    let world = World::parse(&map).unwrap();
    let things = world.objects("records/thing/");
    let records: Vec<&str> = things.iter().map(|object| object.record.as_str()).collect();
    assert_eq!(
        records,
        [
            "records/thing/a.dbr",
            "records/thing/b.dbr",
            "records/thing/c.dbr"
        ]
    );
    assert_eq!((things[0].id, things[0].local), ([1; 16], [10.0, 3.0, 0.0]));
    // The place in the world is the place of the piece plus the place in
    // it, turned the way the map of the game shows the world.
    let a = world.place(&things[0]).unwrap();
    let b = world.place(&things[1]).unwrap();
    assert!(a.surface && !b.surface);
    assert_eq!((a.zone.as_str(), b.zone.as_str()), ("records/zone/town.dbr", ""));
    assert!((a.metres_from(&b) - 200.0_f32.sqrt()).abs() < 0.01);
    // More x and less z is east on the map, more of both is south.
    assert_eq!(a.direction_from(&b), "east");
    assert_eq!(b.direction_from(&a), "west");
    let south = world.place(&grimdawnresistor::world::Object {
        local: [20.0, 0.0, 10.0],
        ..things[0].clone()
    });
    assert_eq!(south.unwrap().direction_from(&a), "south");
    // An object of a piece that is not in the list has no place.
    assert_eq!(world.place(&things[2]), None);
    // A map without a list of pieces still names its objects, and one
    // without a list of objects is no world.
    let bare = World::parse(&world_map(&[(1, "records/thing/a.dbr")])).unwrap();
    assert_eq!(bare.objects("records/thing/").len(), 1);
    assert_eq!(bare.place(&bare.objects("records/thing/")[0]), None);
    assert!(World::parse(b"MAP\x09\0\0\0\0").is_none());
}

#[test]
fn an_open_shrine_has_a_way_from_a_riftgate() {
    let (paths, data, hero) = setup("shrines-ways");
    let listing = shrines(&paths, &data, &hero).unwrap();
    let names: Vec<&str> = listing.gates.iter().map(|gate| gate.name.as_str()).collect();
    assert_eq!(names, ["Town Rift", "Hill Rift"]);
    // The character plays on normal and elite.
    assert_eq!(listing.started(), [true, true, false]);
    let open: Vec<bool> = listing.shrines.iter().map(|s| listing.is_open(s)).collect();
    assert_eq!(open, [false, true, true, true]);
    let text = report(&hero.name, &listing);
    let ways = &text[text.find("Ways to the open shrines").expect("the ways")..];
    assert_eq!(
        ways,
        "Ways to the open shrines, by riftgate\n\
         \n\
         Hill Rift\n   \
         N E -  Act 1   Foggy Bank  300 m north-west, in the area of Town Rift\n\
         \n\
         Town Rift\n   \
         - E -  Act 2   Old Town    through 1 entrance:\n            \
         50 m south: Cave Entrance -> to Old Town\n            \
         40 m north-east: the shrine, in Old Town\n\
         \n\
         No riftgate known\n   \
         N - -  Act 7   Far Realm\n\
         \n\
         N, E, U: open on normal, elite, ultimate. The metres are a straight line from the\n\
         riftgate, and behind an entrance from where it lets out: walls are not known.\n"
    );
    // The cave mouth is the one entrance of the world: its other end is
    // no way in, and a group with one end is no entrance.
    assert_eq!(listing.doors.len(), 1);
    let door = &listing.doors[0];
    assert_eq!(
        (door.name.as_str(), door.leads.as_str()),
        ("Cave Entrance", "Old Town")
    );
    assert!(!door.locked);
    assert_eq!((door.at.len(), door.out.len()), (1, 1));
}

/// A shrine with the route that `shrines` would give it for these
/// riftgates and entrances: the listing is made by hand, the way is
/// told by `chain`.
#[test]
fn a_way_goes_through_the_fewest_entrances_and_says_what_is_not_told() {
    use common::{MapGroup, grouped_world_map};
    use grimdawnresistor::shrines::chain;
    let mut g = game("shrines-chain");
    g.shrine_records();
    for (name, class, tag, locked) in [
        ("rift", "DynamicTeleporter", "tagRiftDoor", 0),
        ("gate", "DungeonEntrance", "tagIron", 1),
        ("mouth", "SetPiece", "", 0),
        ("glow", "DungeonEntrance", "tagCave", 0),
    ] {
        let mut fields = vec![("Class", common::text(class)), ("locked", common::int(locked))];
        if !tag.is_empty() {
            fields.push(("description", common::text(tag)));
        }
        g.arz.record(&format!("records/doors/{name}.dbr"), &fields);
    }
    g.texts.push_str("tagRiftDoor=Dark Rift\ntagIron=Iron Door\n");
    let town = "records/ui/riftgatemap/locations/riftgatemap1a_town.dbr";
    let door = |id: u8, record: &'static str, level: u8, x: f32| (id, record, level, [x, 0.0, 0.0]);
    let groups: Vec<MapGroup> = vec![
        // A rift at one of two places leads to one of two places of the
        // first deep.
        (
            "Rift_In",
            "Any Entity",
            vec![
                door(40, "records/doors/rift.dbr", 10, 30.0),
                door(41, "records/doors/rift.dbr", 10, 60.0),
            ],
            210,
            vec![211],
        ),
        (
            "Rift_Out",
            "Any Entity",
            vec![
                door(42, "records/doors/rift.dbr", 20, 0.0),
                door(43, "records/doors/rift.dbr", 20, 10.0),
            ],
            211,
            vec![210],
        ),
        // From there a cave mouth that stands at one place leads on.
        (
            "Door_Deep_A",
            "Dungeon Entrances",
            vec![door(44, "records/doors/mouth.dbr", 20, 50.0)],
            212,
            vec![213],
        ),
        (
            "Door_Deep_B",
            "Dungeon Entrances",
            vec![door(45, "records/doors/glow.dbr", 21, 0.0)],
            213,
            vec![212],
        ),
        // A locked door leads from the town straight to the last deep:
        // one entrance, but locked.
        (
            "Door_Locked",
            "Dungeon Entrances",
            vec![
                door(46, "records/doors/gate.dbr", 10, 100.0),
                door(47, "records/doors/glow.dbr", 21, 20.0),
            ],
            214,
            Vec::new(),
        ),
    ];
    let map = grouped_world_map(
        &[
            (
                1,
                "records/interactive/devotionshrinea01.dbr",
                21,
                [40.0, 0.0, 0.0],
            ),
            (
                20,
                "records/ui/riftgatemap/locations/riftgatea_town.dbr",
                10,
                [0.0; 3],
            ),
        ],
        &groups,
        &[
            (10, [0, 0, 0], town, "Levels/Region0A001.lvl"),
            (20, [3000, 0, 3000], "", "Levels/Void/RegionVoid_FirstDeepA01.lvl"),
            (21, [6000, 0, 6000], "", "Levels/Void/RegionUG_LastDeep_B02.lvl"),
        ],
        &[],
    );
    common::write_arc_bytes(
        &g.game_dir().join("resources/Levels.arc"),
        &[("mainmenu/mainmenu.map", b"MAP"), ("world001.map", &map)],
        true,
    );
    g.write();
    let file = character("Hero").write(&g.save_dir());
    let hero = Character::open(&file).unwrap();
    let paths = GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    };
    let data = GameData::open(&paths).unwrap();
    let listing = shrines(&paths, &data, &hero).unwrap();
    let shrine = &listing.shrines[0];
    assert_eq!(shrine.area, "Burial Hill");
    // The way around the locked door is taken: two open entrances. An
    // area without a shrine is called like its piece of the world.
    assert_eq!(
        chain(&listing, shrine),
        [
            "at one of 2 places, 30 m south-east or 60 m south-east: Dark Rift -> to First Deep",
            "where the game data does not tell: Cave Entrance -> to Burial Hill",
            "40 m south-east: the shrine, in Burial Hill",
        ]
    );
    let locked = listing
        .doors
        .iter()
        .find(|door| door.locked)
        .expect("the locked door");
    assert_eq!(locked.name, "Iron Door");
}

#[test]
fn a_part_of_the_story_with_a_shrine_above_the_ground_has_a_sketch() {
    use grimdawnresistor::shrines::{DotKind, sketches};
    let (paths, data, hero) = setup("shrines-sketch");
    let listing = shrines(&paths, &data, &hero).unwrap();
    let all = sketches(&listing);
    // Act 2 has its shrine below the ground, with the entrance to it
    // above; act 7 has no place.
    assert_eq!(all.len(), 2);
    let sketch = &all[0];
    assert_eq!(sketch.part, "Act 1");
    let dots: Vec<(DotKind, &str)> = sketch
        .dots
        .iter()
        .map(|dot| (dot.kind, dot.name.as_str()))
        .collect();
    assert_eq!(
        dots,
        [
            (DotKind::Gate, "Town Rift"),
            (DotKind::Gate, "Hill Rift"),
            (DotKind::Restored, "Burial Hill"),
            (DotKind::Open, "Foggy Bank"),
            // The entrance on the way to the open shrine of act 2, with
            // the area it leads to.
            (DotKind::Way, "Old Town"),
        ]
    );
    assert_eq!(sketch.dots[4].leads, Some(0));
    // Everything lies inside the sketch, and the one line goes from the
    // riftgate of the hill to the open shrine, 300 m long.
    for dot in &sketch.dots {
        assert!((0.0..=sketch.size[0]).contains(&dot.at[0]), "{dot:?}");
        assert!((0.0..=sketch.size[1]).contains(&dot.at[1]), "{dot:?}");
    }
    assert_eq!(sketch.lines, [(sketch.dots[1].at, sketch.dots[3].at)]);
    let (from, to) = sketch.lines[0];
    assert!(((from[0] - to[0]).hypot(from[1] - to[1]) - 300.0).abs() < 0.01);
    // The shrine lies north-west of the riftgate: left of it and above.
    assert!(to[0] < from[0] && to[1] < from[1]);
    // Act 2 has no shrine above the ground: the way to its open shrine
    // has a sketch of its own, with the riftgate of the way and the leg
    // to the entrance, 50 m long.
    let sketch = &all[1];
    assert_eq!(sketch.part, "Act 2, to Old Town");
    let dots: Vec<(DotKind, &str)> = sketch
        .dots
        .iter()
        .map(|dot| (dot.kind, dot.name.as_str()))
        .collect();
    assert_eq!(dots, [(DotKind::Gate, "Town Rift"), (DotKind::Way, "Old Town")]);
    assert_eq!(sketch.lines, [(sketch.dots[0].at, sketch.dots[1].at)]);
    let (from, to) = sketch.lines[0];
    assert!(((from[0] - to[0]).hypot(from[1] - to[1]) - 50.0).abs() < 0.1);
}

#[test]
fn the_area_behind_an_entrance_has_a_sketch_of_its_own() {
    use grimdawnresistor::shrines::{DotKind, area_sketch};
    let (paths, data, hero) = setup("shrines-area");
    let listing = shrines(&paths, &data, &hero).unwrap();
    let sketch = area_sketch(&listing, 0).expect("the area behind the cave mouth");
    assert_eq!(sketch.part, "Old Town");
    let dots: Vec<(DotKind, &str)> = sketch
        .dots
        .iter()
        .map(|dot| (dot.kind, dot.name.as_str()))
        .collect();
    // Where the entrance lets out, and the shrine. The way back is no
    // way in, so the area has no entrance of its own.
    assert_eq!(
        dots,
        [
            (DotKind::Arrival, "in: Cave Entrance"),
            (DotKind::Open, "Old Town")
        ]
    );
    // The last leg of the way, 40 m, and room around the two.
    assert_eq!(sketch.lines, [(sketch.dots[0].at, sketch.dots[1].at)]);
    let (from, to) = sketch.lines[0];
    assert!(((from[0] - to[0]).hypot(from[1] - to[1]) - 40.0).abs() < 0.1);
    for dot in &sketch.dots {
        assert!((0.0..=sketch.size[0]).contains(&dot.at[0]), "{dot:?}");
        assert!((0.0..=sketch.size[1]).contains(&dot.at[1]), "{dot:?}");
    }
    assert!(area_sketch(&listing, 7).is_none());
}

#[test]
fn the_list_is_made_for_a_character_by_name() {
    let (paths, _, _) = setup("shrines-run");
    assert!(run(&paths, "hero").unwrap().starts_with("Shrines of Hero"));
    let error = run(&paths, "Nobody").unwrap_err().to_string();
    assert!(error.contains("no character named Nobody"), "{error}");
}
