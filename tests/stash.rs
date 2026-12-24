mod common;

use common::{item, materials_bytes, recipes_bytes, shared_stash_bytes};
use grimdawnresistor::recipes::Recipes;
use grimdawnresistor::stash::{Materials, SharedStash};

#[test]
fn reads_tabs_with_items_and_positions() {
    let tabs = vec![
        vec![
            item("records/items/a.dbr").at(2, 3),
            item("records/items/b.dbr").component("records/comp.dbr"),
        ],
        vec![],
        vec![item("records/items/c.dbr").at(8, 17).stack(5)],
    ];
    let stash = SharedStash::parse(&shared_stash_bytes(&tabs, 11), "test").unwrap();
    assert_eq!(stash.tabs.len(), 3);
    assert_eq!(stash.tabs[0].len(), 2);
    assert_eq!((stash.tabs[0][0].x, stash.tabs[0][0].y), (2, 3));
    assert_eq!(stash.tabs[0][1].item.component, "records/comp.dbr");
    assert!(stash.tabs[1].is_empty());
    let c = &stash.tabs[2][0];
    assert_eq!(
        (c.item.base.as_str(), c.x, c.y, c.item.stack),
        ("records/items/c.dbr", 8, 17, 5)
    );
}

#[test]
fn reads_the_short_item_layout_of_older_versions() {
    let tabs = vec![vec![
        item("records/items/a.dbr").at(1, 2),
        item("records/items/b.dbr").at(3, 4),
    ]];
    // Version 5 is written in the short layout, version 8 in the extended one.
    for version in [5, 8] {
        let stash = SharedStash::parse(&shared_stash_bytes(&tabs, version), "test").unwrap();
        assert_eq!(stash.tabs[0].len(), 2);
        assert_eq!(stash.tabs[0][1].item.base, "records/items/b.dbr");
        assert_eq!((stash.tabs[0][1].x, stash.tabs[0][1].y), (3, 4));
    }
}

#[test]
fn softcore_and_hardcore_have_their_own_file() {
    assert_eq!(SharedStash::file_name(false), "transfer.gst");
    assert_eq!(SharedStash::file_name(true), "transfer.gsh");
}

#[test]
fn a_character_file_is_not_a_stash() {
    let bytes = common::character("X").bytes();
    assert!(SharedStash::parse(&bytes, "test").is_err());
    assert!(SharedStash::parse(&[1, 2, 3], "test").is_err());
}

#[test]
fn reads_the_installed_shared_stashes() {
    let Some(saves) = common::real_save_dir() else {
        return;
    };
    let mut count = 0;
    for entry in std::fs::read_dir(&saves).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_lowercase();
        if name.starts_with("transfer.") {
            let stash = SharedStash::open(&path).unwrap();
            assert!(!stash.tabs.is_empty(), "{name}");
            count += 1;
        }
    }
    assert!(count > 0);
}

#[test]
fn reads_the_material_storage() {
    let entries = [
        ("records/items/materia/ember.dbr", 318),
        ("records/items/crafting/scrap.dbr", 0),
    ];
    let materials = Materials::parse(&materials_bytes(&entries), "test").unwrap();
    assert_eq!(
        materials.entries,
        vec![
            ("records/items/materia/ember.dbr".to_string(), 318),
            ("records/items/crafting/scrap.dbr".to_string(), 0)
        ]
    );
    assert_eq!(Materials::file_name(false), "reagents.gst");
    assert_eq!(Materials::file_name(true), "reagents.gsh");
    assert!(Materials::parse(&shared_stash_bytes(&[], 11), "test").is_err());
}

#[test]
fn reads_the_installed_material_storage() {
    let Some(saves) = common::real_save_dir() else {
        return;
    };
    let path = saves.join(Materials::file_name(false));
    if path.exists() {
        assert!(!Materials::open(&path).unwrap().entries.is_empty());
    }
}

#[test]
fn reads_the_learned_recipes() {
    let blueprints = ["records/items/crafting/blueprints/a.dbr", "records/b lue.dbr"];
    let recipes = Recipes::parse(&recipes_bytes(&blueprints), "test").unwrap();
    assert_eq!(recipes.learned, blueprints);
    assert_eq!(Recipes::file_name(false), "formulas.gst");
    assert_eq!(Recipes::file_name(true), "formulas.gsh");
}

#[test]
fn a_file_that_is_no_recipe_file_is_an_error() {
    let mut bytes = recipes_bytes(&["records/a.dbr"]);
    assert!(Recipes::parse(&bytes[..bytes.len() - 2], "test").is_err());
    bytes.extend([3, 0, 0, 0, b'n', b'e', b'w', 1, 0, 0, 0]);
    assert!(Recipes::parse(&bytes, "test").is_err());
    assert!(Recipes::parse(&materials_bytes(&[]), "test").is_err());
}

#[test]
fn reads_the_installed_recipes() {
    let Some(saves) = common::real_save_dir() else {
        return;
    };
    let path = saves.join(Recipes::file_name(false));
    if path.exists() {
        assert!(!Recipes::open(&path).unwrap().learned.is_empty());
    }
}
