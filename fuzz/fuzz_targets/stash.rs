//! The files beside the savegames: the shared stash and the storage of
//! materials, both in the cipher of the savegame, and the learned recipes.
#![no_main]

use grimdawnresistor::recipes::Recipes;
use grimdawnresistor::stash::{Materials, SharedStash};
use libfuzzer_sys::fuzz_target;

fn read(data: &[u8]) {
    let _ = SharedStash::parse(data, "fuzz");
    let _ = Materials::parse(data, "fuzz");
    let _ = Recipes::parse(data, "fuzz");
}

fuzz_target!(|data: &[u8]| {
    read(data);
    // The savegame's first four bytes are its key. This key leaves the bytes
    // behind it as they are and every checksum at 0, so the fuzzer reaches
    // the blocks instead of being stopped by the cipher.
    let mut plain = b"UUUU".to_vec();
    plain.extend_from_slice(data);
    read(&plain);
});
