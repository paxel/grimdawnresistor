//! The `gdr` command.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use grimdawnresistor::damage::Profile;
use grimdawnresistor::form::Form;
use grimdawnresistor::paths::{Environment, GamePaths, PathSettings};
use grimdawnresistor::report;
use grimdawnresistor::wizard::Questions;
use grimdawnresistor::{Error, Result, guide, tui, ui};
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

    /// Print the build plan for skills and devotions in place of the gear
    /// search: for the character, or without one for a new character
    #[arg(long, conflicts_with = "tui")]
    wizard: bool,

    /// Print the shrines the character has restored and the open ones, in
    /// place of the gear search
    #[arg(long, conflicts_with_all = ["tui", "wizard"])]
    shrines: bool,

    /// Print the blue items that are there more than once, with where each
    /// copy lies, in place of the gear search
    #[arg(long, conflicts_with_all = ["tui", "wizard", "shrines"])]
    duplicates: bool,

    /// Print the epic and legendary items and sets of the game that a
    /// query finds, e.g. "ring fire level<50 pets owned"; one hit is shown
    /// with all its values
    #[arg(long, value_name = "QUERY", num_args = 0..=1, default_missing_value = "", conflicts_with_all = ["tui", "wizard", "shrines", "duplicates"])]
    items: Option<String>,

    /// Print the quests of the character that are open, in place of the
    /// gear search: on the highest difficulty it plays, or on the one named
    #[arg(long, value_name = "DIFFICULTY", num_args = 0..=1, default_missing_value = "", conflicts_with_all = ["tui", "wizard", "shrines", "duplicates", "items"])]
    quests: Option<String>,

    /// Print the doors and spots of the game that ask for an item, with
    /// where you hold that item, in place of the gear search
    #[arg(long, conflicts_with_all = ["tui", "wizard", "shrines", "duplicates", "items", "quests"])]
    locked: bool,

    /// With --quests: every quest with its state, the bounties too
    #[arg(long, requires = "quests")]
    all_quests: bool,

    /// Wizard: one or two masteries of a new character, e.g. soldier,occultist; default: proposed
    #[arg(long, value_name = "NAMES")]
    masteries: Option<String>,

    /// Wizard: main damage source: melee, ranged, spells or pets
    #[arg(long, value_name = "SOURCE")]
    source: Option<String>,

    /// Wizard: second damage source
    #[arg(long, value_name = "SOURCE")]
    second_source: Option<String>,

    /// Wizard: the weapons of the build: two-hand, shield, dual or offhand
    #[arg(long, value_name = "SETUP")]
    build_weapons: Option<String>,

    /// Wizard: main damage type, e.g. physical
    #[arg(long, value_name = "TYPE")]
    main_damage: Option<String>,

    /// Wizard: second damage type
    #[arg(long, value_name = "TYPE")]
    second_damage: Option<String>,

    /// Wizard: first way of staying alive: armor, life, regeneration, leech or dodge
    #[arg(long, value_name = "WAY")]
    survive: Option<String>,

    /// Wizard: second way of staying alive
    #[arg(long, value_name = "WAY")]
    second_survive: Option<String>,

    /// Wizard: how many skills the build presses, 2 to 8
    #[arg(long, value_name = "N")]
    buttons: Option<String>,

    /// Wizard: what comes first: area or single (target)
    #[arg(long)]
    focus: Option<String>,

    /// Wizard: what the build is played against: farming or hard (content)
    #[arg(long)]
    content: Option<String>,

    /// Wizard: skills the plan keeps and fills, separated by commas
    #[arg(long)]
    keep: Option<String>,

    /// Wizard: items or sets the build is made around, separated by commas
    #[arg(long, value_name = "LIST")]
    build_around: Option<String>,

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
    // The answers for the wizard: what is not given keeps its default.
    let answer = |given: &Option<String>, default: String| given.clone().unwrap_or(default);
    let defaults = Questions::default();
    let answers = [
        &cli.masteries,
        &cli.source,
        &cli.second_source,
        &cli.build_weapons,
        &cli.main_damage,
        &cli.second_damage,
        &cli.survive,
        &cli.second_survive,
        &cli.buttons,
        &cli.focus,
        &cli.content,
        &cli.keep,
        &cli.build_around,
    ];
    let answered = answers.iter().any(|answer| answer.is_some());
    let build = Questions {
        masteries: answer(&cli.masteries, defaults.masteries),
        source: answer(&cli.source, defaults.source),
        second_source: answer(&cli.second_source, defaults.second_source),
        weapons: answer(&cli.build_weapons, defaults.weapons),
        damage: answer(&cli.main_damage, defaults.damage),
        second_damage: answer(&cli.second_damage, defaults.second_damage),
        survive: answer(&cli.survive, defaults.survive),
        second_survive: answer(&cli.second_survive, defaults.second_survive),
        buttons: answer(&cli.buttons, defaults.buttons),
        focus: answer(&cli.focus, defaults.focus),
        content: answer(&cli.content, defaults.content),
        keep: answer(&cli.keep, defaults.keep),
        around: answer(&cli.build_around, defaults.around),
        // A gear search that is given answers is one for a character with a plan.
        planned: answered && !cli.wizard,
    };
    let mut form = Form {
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
        build,
        shop: Default::default(),
        journal: Default::default(),
    };
    let env = Environment::current();
    let locate = || {
        let settings = match env.config_file() {
            Some(file) => given.clone().or(PathSettings::load(&file)?),
            None => given.clone(),
        };
        GamePaths::locate(&settings, &env)
    };
    if cli.wizard {
        let plan = guide::run(&locate()?, &form.build, cli.character.as_deref())?;
        return Ok(match std::io::stdout().is_terminal() {
            true => plan.painted(),
            false => plan.text(),
        });
    }
    if cli.duplicates {
        return grimdawnresistor::copies::run(&locate()?);
    }
    if let Some(query) = &cli.items {
        return grimdawnresistor::itemdb::run(&locate()?, query);
    }
    if cli.locked {
        return grimdawnresistor::locked::run(&locate()?);
    }
    if let Some(difficulty) = &cli.quests {
        // First, so that a name behind --quests is told to be no difficulty.
        let difficulty = grimdawnresistor::quests::difficulty(difficulty)?;
        let Some(name) = &cli.character else {
            return Err(Error::Input(
                "--quests needs the character whose quests to list: gdr NAME --quests".to_string(),
            ));
        };
        return grimdawnresistor::quests::run(&locate()?, name, difficulty, cli.all_quests);
    }
    if cli.shrines {
        let Some(name) = cli.character.as_deref() else {
            return Err(Error::Input(
                "--shrines needs the character whose shrines to list".to_string(),
            ));
        };
        return grimdawnresistor::shrines::run(&locate()?, name);
    }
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
    // The answers set what the gear search was not told itself.
    if answered {
        let answers = form.build.answers()?;
        if cli.damage.is_none() {
            form.damage = answers.gear_damage().join(",");
        }
        if cli.weapons.is_none() {
            form.weapons = answers.weapons.name().to_string();
        }
    }
    let paths = locate()?;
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
