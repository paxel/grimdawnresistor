//! The beep of auto mode: a short tone, played by a program the desktop
//! brings along. No audio library, so nothing to install or link.

use std::process::{Command, Stdio};

const RATE: u32 = 22_050;
const HERTZ: f32 = 880.0;
const SECONDS: f32 = 0.18;

/// The programs that can play a sound file, the first that starts wins.
pub const PLAYERS: [&[&str]; 3] = [&["pw-play"], &["paplay"], &["aplay", "-q"]];

/// The tone as a WAV file: mono, 16 bit, fading out.
pub fn wav() -> Vec<u8> {
    let count = (RATE as f32 * SECONDS) as u32;
    let mut samples = Vec::with_capacity((count as usize).saturating_mul(2));
    for n in 0..count {
        let time = n as f32 / RATE as f32;
        let fade = 1.0 - n as f32 / count as f32;
        let value = (time * HERTZ * std::f32::consts::TAU).sin() * fade * 0.4;
        samples.extend_from_slice(&((value * f32::from(i16::MAX)) as i16).to_le_bytes());
    }
    let data = samples.len() as u32;
    let mut file = Vec::with_capacity(samples.len().saturating_add(44));
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&data.saturating_add(36).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    // PCM, one channel.
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&RATE.to_le_bytes());
    file.extend_from_slice(&(RATE * 2).to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&data.to_le_bytes());
    file.extend_from_slice(&samples);
    file
}

/// Plays the tone and does not wait for it. False when no player started.
pub fn play() -> bool {
    let file = std::env::temp_dir().join(format!("gdr-beep-{}.wav", std::process::id()));
    if !file.exists() && std::fs::write(&file, wav()).is_err() {
        return false;
    }
    PLAYERS.iter().any(|player| {
        let Some((program, arguments)) = player.split_first() else {
            return false;
        };
        let child = Command::new(program)
            .args(arguments)
            .arg(&file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match child {
            Ok(mut child) => {
                // Collect the player when it is done, so none is left behind.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                true
            }
            Err(_) => false,
        }
    })
}
