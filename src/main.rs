//! The `gdr` command.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use grimdawnresistor::damage::Profile;
use grimdawnresistor::form::Form;
use grimdawnresistor::paths::{Environment, GamePaths, PathSettings};
use grimdawnresistor::report;
use grimdawnresistor::{Error, Result, tui, ui};
use std::io::IsTerminal;

/// Picks the best equipment for a Grim Dawn character from everything the
/// characters and stashes hold.
#[derive(Debug, Parser)]
#[command(name = "gdr", version, about)]
struct Cli {
    /// The character to equip; without it the window opens
    character: Option<String>,

    /// Open the terminal front end instead of the window
    #[arg(long, conflicts_with = "character")]
    tui: bool,

    /// What comes after the resistances: damage (then skills), skills (levels of the
    /// character's skills, then damage) or tank (toughness, then damage)
    #[arg(long, default_value = "damage")]
    mode: String,

    /// The damage types of the build, e.g. fire,burn or elemental, or pets for a pet build; overrides the profile
    #[arg(long)]
    damage: Option<String>,

    /// A profile file with damage types and the weights of the damage and toughness sums
    #[arg(long)]
    profile: Option<PathBuf>,

    /// Print the built-in profile as a starting point for a profile file
    #[arg(long)]
    print_profile: bool,

    /// normal, elite or ultimate
    #[arg(long, default_value = "ultimate")]
    difficulty: String,

    /// What comes first among the resistances: capped (as many at the
    /// cap as possible) or balanced (as few points missing as possible)
    #[arg(long, default_value = "capped")]
    resist_goal: String,

    /// Resistances from skills and devotions, e.g. fire=20,cold=15
    #[arg(long)]
    base_resist: Option<String>,

    /// Points above the cap that still count
    #[arg(long, default_value_t = 0.0)]
    overcap: f32,

    /// Percent of the damage worn now that may be given up for more resistance
    #[arg(long, default_value_t = grimdawnresistor::form::DEFAULT_SACRIFICE)]
    sacrifice: f32,

    /// The value that is enough for every counted resistance, e.g. 70; default: the cap
    #[arg(long)]
    target: Option<f32>,

    /// The resistances that count, e.g. fire,cold,stun; default: the nine damage resistances
    #[arg(long)]
    resistances: Option<String>,

    /// Weapon setup: shield, offhand, two-hand or dual; default: what the character holds
    #[arg(long)]
    weapons: Option<String>,

    /// Also propose the hands of weapon set 2, chosen by this mode:
    /// damage, skills or tank
    #[arg(long, value_name = "MODE")]
    second_set: Option<String>,

    /// Weapon setup of the second set: shield, offhand, two-hand or dual; default: what it holds
    #[arg(long, value_name = "SETUP")]
    second_weapons: Option<String>,

    /// Other characters whose worn items may be taken too, e.g. "Bank One, Bank2"
    #[arg(long, value_name = "LIST", conflicts_with = "mules_all")]
    mules: Option<String>,

    /// What every other character wears may be taken too
    #[arg(long)]
    mules_all: bool,

    /// Slots that keep their item, e.g. ring1,relic
    #[arg(long)]
    lock: Option<String>,

    /// Let a better loose component replace an inserted one; the old one is lost
    #[arg(short = 'R', long)]
    replace_components: bool,

    /// Let the set ask for attribute points to be moved, so that more items can be worn
    #[arg(long)]
    respec: bool,

    /// Seconds the search may take
    #[arg(long, default_value_t = report::DEFAULT_TIME_LIMIT.as_secs())]
    time_limit: u64,

    /// Threads the search uses; default: half the cores
    #[arg(long, value_name = "N")]
    threads: Option<usize>,

    /// The game installation; default: found on its own
    #[arg(long)]
    game_dir: Option<PathBuf>,

    /// The savegame folder; default: found on its own
    #[arg(long)]
    save_dir: Option<PathBuf>,
}

fn run(cli: &Cli) -> Result<String> {
    if cli.print_profile {
        return Profile::default().to_toml();
    }
    let given = PathSettings {
        game_dir: cli.game_dir.clone(),
        save_dir: cli.save_dir.clone(),
    };
    let text = |value: &Option<String>| value.clone().unwrap_or_default();
    let form = Form {
        mode: cli.mode.clone(),
        damage: text(&cli.damage),
        profile: cli
            .profile
            .as_ref()
            .map(|file| file.display().to_string())
            .unwrap_or_default(),
        difficulty: cli.difficulty.clone(),
        resist_goal: cli.resist_goal.clone(),
        base_resist: text(&cli.base_resist),
        overcap: cli.overcap.to_string(),
        sacrifice: cli.sacrifice.to_string(),
        target: cli.target.map(|t| t.to_string()).unwrap_or_default(),
        resistances: text(&cli.resistances),
        weapons: text(&cli.weapons),
        second_set: text(&cli.second_set),
        second_weapons: text(&cli.second_weapons),
        mules: text(&cli.mules),
        mules_all: cli.mules_all,
        lock: text(&cli.lock),
        replace_components: cli.replace_components,
        respec: cli.respec,
        time_limit: cli.time_limit.to_string(),
        threads: cli.threads.map(|n| n.to_string()).unwrap_or_default(),
        auto: false,
        ruled_out: Vec::new(),
        build: Default::default(),
    };
    let Some(character) = cli.character.clone() else {
        // The front ends take their options from their form.
        if form != Form::default() {
            return Err(Error::Input(
                "options for a search need the character to equip; without one gdr opens the window, or the terminal front end with --tui"
                    .to_string(),
            ));
        }
        if cli.tui {
            tui::run(given).map_err(|e| Error::Input(format!("the terminal front end failed: {e}")))?;
        } else {
            ui::run(given).map_err(|e| {
                Error::Input(format!(
                    "cannot open the window: {e}; gdr --tui opens the terminal front end, gdr CHARACTER prints the report"
                ))
            })?;
        }
        return Ok(String::new());
    };
    let env = Environment::current();
    let settings = match env.config_file() {
        Some(file) => given.or(PathSettings::load(&file)?),
        None => given,
    };
    let paths = GamePaths::locate(&settings, &env)?;
    let options = form.options(&character)?;
    // Colours only where somebody looks at them: a file or a pipe gets plain text.
    if std::io::stdout().is_terminal() {
        report::run_painted(&paths, &options)
    } else {
        report::run(&paths, &options)
    }
}

fn main() -> ExitCode {
    match run(&Cli::parse()) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("gdr: {error}");
            ExitCode::FAILURE
        }
    }
}
