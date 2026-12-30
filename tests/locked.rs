mod common;

use std::collections::HashMap;

use common::{character, game, item};
use grimdawnresistor::locked::{functions, listing, report, run};
use grimdawnresistor::paths::GamePaths;

#[test]
fn a_script_is_cut_into_its_functions() {
    let mut all = HashMap::new();
    functions(
        "game/questsgdx2/some.lua",
        "local x = 1\nfunction gd.A.One(a)\n\tx = 2\nend\n\nfunction gd.A.Two()\nend\n",
        &mut all,
    );
    assert_eq!(all.len(), 2);
    let one = &all["gd.a.one"];
    assert_eq!(one.pack, 2);
    assert_eq!(one.body, "function gd.A.One(a)\n\tx = 2\nend\n\n");
    assert_eq!(all["gd.a.two"].body, "function gd.A.Two()\nend\n");
    // A script of the base game.
    functions("game/quests/other.lua", "function gd.B.One()\nend", &mut all);
    assert_eq!(all["gd.b.one"].pack, 0);
}

#[test]
fn the_doors_that_ask_for_an_item_are_listed_with_where_it_lies() {
    let mut g = game("locked-list");
    g.locked_records();
    g.write();
    let mut hero = character("Hero");
    hero.bags = vec![vec![item("records/items/vaultkey.dbr")]];
    hero.write(&g.save_dir());
    let paths = GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    };
    let doors = listing(&paths).unwrap();
    // The two looks of the vault are one door; the leftover and the door
    // that asks for nothing are not there. The lever has no name.
    assert_eq!(doors.len(), 3);
    assert!(doors[0].wants[0].taken);
    assert!(!doors[2].wants[0].taken);
    assert_eq!(
        report(&doors),
        "Locked places: what asks for an item\n\
         \n\
         Base game\n  \
         Spot without a name (lever)\n     \
         takes Vault Key - owned: Hero, bag 1\n     \
         the game says: The vault is open.\n  \
         Vault Door - on the door: Sealed (Needs a Vault Key)\n     \
         takes Vault Key - owned: Hero, bag 1\n     \
         the game says: The vault is open.\n\
         \n\
         Expansion 1\n  \
         Cellar hatch\n     \
         needs Old Bone - not owned\n\
         \n\
         Listed is what asks for an item when it is used or walked into. What a conversation\n\
         or a quest asks for, and a door that opens by a quest alone, is not listed.\n"
    );
    assert_eq!(run(&paths).unwrap(), report(&doors));
}

#[test]
fn a_game_without_scripts_says_so() {
    let g = game("locked-none");
    g.write();
    let paths = GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    };
    let error = run(&paths).unwrap_err().to_string();
    assert!(error.contains("no script archive"), "{error}");
    assert!(report(&[]).contains("names nothing"));
}
