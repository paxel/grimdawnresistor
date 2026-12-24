//! The `gdr` command.

use clap::Parser;

/// Picks the best equipment for a Grim Dawn character.
#[derive(Debug, Parser)]
#[command(name = "gdr", version, about)]
struct Cli {}

fn main() {
    let _cli = Cli::parse();
}
