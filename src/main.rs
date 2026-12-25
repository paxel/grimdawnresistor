//! The `gdr` command.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;
use grimdawnresistor::damage::{Profile, parse_types};
use grimdawnresistor::optimize::{Mode, WeaponSetup, parse_slots};
use grimdawnresistor::paths::{Environment, GamePaths, PathSettings};
use grimdawnresistor::pool::Mules;
use grimdawnresistor::report::{self, Options};
use grimdawnresistor::resist::{Difficulty, ResistGoal, parse_base, parse_list};
use grimdawnresistor::{Error, Result};

/// Picks the best equipment for a Grim Dawn character from everything the
/// characters and stashes hold.
#[derive(Debug, Parser)]
#[command(name = "gdr", version, about)]
struct Cli {
    /// The character to equip; without it the characters found are listed
    character: Option<String>,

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

    /// Resistances from skills and devotions, e.g. fire=20,cold=15
    #[arg(long)]
    base_resist: Option<String>,

    /// Points above the cap that still count
    #[arg(long, default_value_t = 0.0)]
    overcap: f32,

    /// The value that is enough for every counted resistance, e.g. 70; default: the cap
    #[arg(long)]
    target: Option<f32>,

    /// The resistances that count, e.g. fire,cold,stun; default: the nine damage resistances
    #[arg(long)]
    resistances: Option<String>,

    /// Weapon setup: shield, offhand, two-hand or dual; default: what the character holds
    #[arg(long)]
    weapons: Option<String>,

    /// Also propose the hands of the weapon set that is not in use, chosen by this mode:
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
    let env = Environment::current();
    let given = PathSettings {
        game_dir: cli.game_dir.clone(),
        save_dir: cli.save_dir.clone(),
    };
    let settings = match env.config_file() {
        Some(file) => given.or(PathSettings::load(&file)?),
        None => given,
    };
    let paths = GamePaths::locate(&settings, &env)?;
    let Some(character) = cli.character.clone() else {
        let names = report::character_names(&paths)?;
        return Ok(format!(
            "Name the character to equip. Found: {}\n",
            names.join(", ")
        ));
    };

    let mut profile = match &cli.profile {
        Some(file) => Profile::load(file)?,
        None => Profile::default(),
    };
    if let Some(types) = &cli.damage {
        profile.damage_types = parse_types(types)?;
    }
    let mut resist = ResistGoal {
        difficulty: Difficulty::parse(&cli.difficulty)?,
        overcap: cli.overcap,
        target: cli.target,
        ..ResistGoal::default()
    };
    if cli.overcap < 0.0 {
        return Err(Error::Input("--overcap cannot be negative".to_string()));
    }
    if let Some(base) = &cli.base_resist {
        resist.base = parse_base(base)?;
    }
    if let Some(list) = &cli.resistances {
        resist.resistances = parse_list(list)?;
    }
    if cli.second_weapons.is_some() && cli.second_set.is_none() {
        return Err(Error::Input(
            "--second-weapons needs --second-set with the mode for the second weapon set".to_string(),
        ));
    }
    let options = Options {
        character,
        mode: Mode::parse(&cli.mode)?,
        resist,
        damage: profile.goal()?,
        toughness: profile.toughness,
        weapons: cli.weapons.as_deref().map(WeaponSetup::parse).transpose()?,
        locked: cli
            .lock
            .as_deref()
            .map(parse_slots)
            .transpose()?
            .unwrap_or_default(),
        mules: match &cli.mules {
            Some(list) => Mules::parse(list)?,
            None if cli.mules_all => Mules::All,
            None => Mules::None,
        },
        excluded: Vec::new(),
        replace_components: cli.replace_components,
        respec: cli.respec,
        second_set: cli.second_set.as_deref().map(Mode::parse).transpose()?,
        second_weapons: cli
            .second_weapons
            .as_deref()
            .map(WeaponSetup::parse)
            .transpose()?,
        time_limit: Duration::from_secs(cli.time_limit),
    };
    report::run(&paths, &options)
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
