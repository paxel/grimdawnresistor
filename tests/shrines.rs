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
    let cut = &map[..map.len() - 60];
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
fn the_list_is_made_for_a_character_by_name() {
    let (paths, _, _) = setup("shrines-run");
    assert!(run(&paths, "hero").unwrap().starts_with("Shrines of Hero"));
    let error = run(&paths, "Nobody").unwrap_err().to_string();
    assert!(error.contains("no character named Nobody"), "{error}");
}
