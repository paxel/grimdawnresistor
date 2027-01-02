//! An archive of the game, read whole and piece by piece.
#![no_main]

use grimdawnresistor::arc::{Texts, read_pieces};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let path = std::env::temp_dir().join(format!("gdr-fuzz-{}", std::process::id()));
    if std::fs::write(&path, data).is_err() {
        return;
    }
    let _ = Texts::open(&[&path]);
    let _ = read_pieces(&path, "", |_| true);
});
