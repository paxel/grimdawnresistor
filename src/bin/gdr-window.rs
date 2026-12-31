//! The window alone, for the Windows Start menu: a program without a
//! console, so none opens beside the window. `gdr` stays the command.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    match grimdawnresistor::ui::run(Default::default()) {
        Ok(()) => ExitCode::SUCCESS,
        // There is no console to say it on; `gdr` in a terminal says why.
        Err(_) => ExitCode::FAILURE,
    }
}
