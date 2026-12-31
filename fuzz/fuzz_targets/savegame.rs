//! The savegame of a character.
#![no_main]

use grimdawnresistor::character::Character;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = Character::parse(data, "fuzz");
    // The savegame's first four bytes are its key. This key leaves the bytes
    // behind it as they are and every checksum at 0, so the fuzzer reaches
    // the blocks instead of being stopped by the cipher.
    let mut plain = b"UUUU".to_vec();
    plain.extend_from_slice(data);
    let _ = Character::parse(&plain, "fuzz");
});
