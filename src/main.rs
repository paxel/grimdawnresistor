//! The `gdr` command.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use grimdawnresistor::form::FieldId;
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

    /// The same for the second weapon set of the build; default: the mode of the run
    #[arg(long, value_name = "MODE")]
    second_mode: Option<String>,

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
    /// search, for the character
    #[arg(long, conflicts_with = "tui", requires = "character")]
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

    /// Wizard: the masteries a character without both of them is to take, e.g. soldier,occultist; default: proposed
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

    /// Wizard: the weapons of the second set, which the gear search then proposes too
    #[arg(long, value_name = "SETUP")]
    second_weapons: Option<String>,

    /// Wizard: the main damage types, e.g. physical or fire,burn; elemental is fire, cold and lightning
    #[arg(long, value_name = "TYPE")]
    main_damage: Option<String>,

    /// Wizard: the second damage types, which count three quarters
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

    /// Wizard: the form the character fights in, or none
    #[arg(long, value_name = "FORM")]
    stance: Option<String>,

    /// Wizard: the attack the build holds down, or propose
    #[arg(long, value_name = "ATTACK")]
    main_attack: Option<String>,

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
    let given = PathSettings {
        game_dir: cli.game_dir.clone(),
        save_dir: cli.save_dir.clone(),
    };
    let text = |value: &Option<String>| value.clone().unwrap_or_default();
    // The answers of this run: they come on top of the description that
    // is kept for the character, and are not saved.
    let given_answers: Vec<(FieldId, String)> = [
        (FieldId::BuildMasteries, &cli.masteries),
        (FieldId::BuildSource, &cli.source),
        (FieldId::BuildSecondSource, &cli.second_source),
        (FieldId::BuildWeapons, &cli.build_weapons),
        (FieldId::BuildSecondWeapons, &cli.second_weapons),
        (FieldId::BuildDamage, &cli.main_damage),
        (FieldId::BuildSecondDamage, &cli.second_damage),
        (FieldId::BuildSurvive, &cli.survive),
        (FieldId::BuildSecondSurvive, &cli.second_survive),
        (FieldId::BuildStyle, &cli.buttons),
        (FieldId::BuildFocus, &cli.focus),
        (FieldId::BuildContent, &cli.content),
        (FieldId::BuildKeep, &cli.keep),
        (FieldId::BuildStance, &cli.stance),
        (FieldId::BuildMainAttack, &cli.main_attack),
        (FieldId::BuildAround, &cli.build_around),
    ]
    .into_iter()
    .filter_map(|(id, value)| value.clone().map(|value| (id, value)))
    .collect();
    let mut build = Questions::default();
    for (id, value) in &given_answers {
        build.set(*id, value);
    }
    let mut form = Form {
        mode: cli.mode.clone(),
        second_mode: text(&cli.second_mode),
        difficulty: cli.difficulty.clone(),
        resist_goal: cli.resist_goal.clone(),
        base_resist: text(&cli.base_resist),
        overcap: cli.overcap.to_string(),
        sacrifice: cli.sacrifice.to_string(),
        target: cli.target.map(|t| t.to_string()).unwrap_or_default(),
        resistances: text(&cli.resistances),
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
    // The description of the character: the kept one, or what the
    // character shows, with the answers of this run on top.
    let described = |paths: &GamePaths, name: &str| {
        grimdawnresistor::infer::described(env.characters_file().as_deref(), paths, name, &given_answers)
    };
    if cli.wizard {
        let name = cli.character.as_deref().unwrap_or_default();
        let paths = locate()?;
        let plan = guide::run(&paths, &described(&paths, name)?, name)?;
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
    let paths = locate()?;
    form.build = described(&paths, &character)?;
    // A gear search that is given answers is one for a character with a plan.
    form.build.planned |= !given_answers.is_empty();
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
