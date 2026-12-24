mod common;

use common::{ArzBuilder, int, num, text};
use grimdawnresistor::arz::{Database, Value};

#[test]
fn reads_fields_of_a_record() {
    let dir = common::temp_dir("arz-fields");
    let path = dir.join("database.arz");
    ArzBuilder::new()
        .record(
            "Records/Items/Helm.dbr",
            &[
                ("defensiveFire", num(24.0)),
                ("levelRequirement", int(40)),
                ("itemNameTag", text("tagHelm")),
            ],
        )
        .write(&path);

    let db = Database::open(&[&path]).unwrap();
    assert_eq!(db.len(), 1);
    let record = db.record("records/items/helm.dbr").unwrap().unwrap();
    assert_eq!(record.number("defensiveFire"), 24.0);
    assert_eq!(record.number("levelRequirement"), 40.0);
    assert_eq!(record.text("itemNameTag"), Some("tagHelm"));
    assert_eq!(record.get("levelRequirement"), Some(&Value::Int(vec![40])));
    assert_eq!(record.number("missing"), 0.0);
}

#[test]
fn record_names_ignore_case_and_backslashes() {
    let dir = common::temp_dir("arz-names");
    let path = dir.join("database.arz");
    ArzBuilder::new()
        .record("Records/Items/Helm.dbr", &[("a", int(1))])
        .write(&path);
    let db = Database::open(&[&path]).unwrap();
    assert!(db.contains("RECORDS\\items\\helm.DBR"));
    assert!(db.record("records/items/other.dbr").unwrap().is_none());
}

#[test]
fn an_expansion_replaces_a_record_of_the_base_game() {
    let dir = common::temp_dir("arz-override");
    let base = dir.join("database.arz");
    let expansion = dir.join("GDX1.arz");
    ArzBuilder::new()
        .record("records/a.dbr", &[("value", num(1.0))])
        .record("records/b.dbr", &[("value", num(2.0))])
        .write(&base);
    ArzBuilder::new()
        .record("records/a.dbr", &[("value", num(10.0))])
        .record("records/c.dbr", &[("value", num(3.0))])
        .write(&expansion);

    let db = Database::open(&[&base, &expansion]).unwrap();
    assert_eq!(db.len(), 3);
    assert_eq!(db.record("records/a.dbr").unwrap().unwrap().number("value"), 10.0);
    assert_eq!(db.record("records/b.dbr").unwrap().unwrap().number("value"), 2.0);
    assert_eq!(db.record("records/c.dbr").unwrap().unwrap().number("value"), 3.0);
}

#[test]
fn a_truncated_file_is_an_error_not_a_panic() {
    let dir = common::temp_dir("arz-truncated");
    let path = dir.join("database.arz");
    ArzBuilder::new()
        .record("records/a.dbr", &[("value", num(1.0))])
        .write(&path);
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() - 6]).unwrap();
    assert!(Database::open(&[&path]).is_err());
}

#[test]
fn reads_the_installed_game_database() {
    let Some(game) = common::real_game_dir() else {
        return;
    };
    let db = Database::open(&[game.join("database/database.arz")]).unwrap();
    assert!(db.len() > 10_000);
    let name = db
        .record_names()
        .find(|n| n.starts_with("records/items/gearhead/"))
        .unwrap()
        .to_string();
    let record = db.record(&name).unwrap().unwrap();
    assert!(record.field_names().count() > 0);
}
