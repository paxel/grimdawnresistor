//! The database of the game: its tables, then every record in it.
#![no_main]

use grimdawnresistor::arz::Database;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let path = std::env::temp_dir().join(format!("gdr-fuzz-{}", std::process::id()));
    if std::fs::write(&path, data).is_err() {
        return;
    }
    if let Ok(database) = Database::open(&[&path]) {
        for name in database.record_names() {
            let _ = database.record(name);
        }
    }
});
