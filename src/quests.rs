//! The quests of the game and how far a character is with them. The
//! quest archives name each quest with its heading in the journal, its
//! title and its steps; the savegame keeps, for each difficulty, the
//! state of every step.

use std::collections::HashMap;
use std::path::Path;

use crate::arc::read_archive;
use crate::character::Character;
use crate::paths::GamePaths;
use crate::save::SaveReader;
use crate::shrines::DIFFICULTIES;
use crate::{Error, Result};

/// "QST2", the start of a quest file.
const QUEST_MAGIC: &[u8] = b"QST2";
/// The only layout of a quest file that is known.
const QUEST_VERSION: u32 = 9;
/// "QSTX", the start of the quests of a savegame.
const SAVE_MAGIC: u32 = 0x5854_5351;
/// The blocks of the quests of a savegame: the tokens, then the quests.
const TOKENS: u32 = 10;
const QUESTS: u32 = 11;
/// The only layout of the block of quests that is known.
const QUESTS_VERSION: u32 = 4;
/// The states of a step in the savegame.
const ACTIVE: u32 = 2;
const DONE: u32 = 3;
/// The heading of the journal for the tasks the factions give again and again.
const BOUNTIES: &str = "Bounties";

/// A quest of the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quest {
    pub id: u32,
    /// The heading the journal of the game files the quest under.
    pub heading: String,
    pub title: String,
    /// True for a quest of the main story.
    pub main: bool,
    /// How many steps the quest has.
    pub steps: usize,
    /// The name of the first step and what the journal says about it.
    /// The texts of the later steps are not read: where they stand in
    /// the file depends on parts of it whose layout is not known.
    pub first: (String, String),
}

/// How far a character is with a quest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    NotStarted,
    /// At the step with that number, counted from 1.
    Active(usize),
    Done,
}

/// A quest with its state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub quest: Quest,
    pub state: State,
}

/// The quests of a character on one difficulty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// The number of the difficulty: 0 is normal.
    pub difficulty: usize,
    /// By heading, the main story first, then by title.
    pub entries: Vec<Entry>,
}

fn number(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// The text of the journal without the marks of the game for colours
/// and line breaks: `{^n}` and `^y` become a blank or nothing.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'^') => {
                for inner in chars.by_ref() {
                    if inner == '}' {
                        break;
                    }
                }
                out.push(' ');
            }
            '^' => {
                chars.next();
            }
            c if c.is_whitespace() => out.push(' '),
            c => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reads a quest file; `None` for a file of another layout. The file
/// holds its id, whether it belongs to the main story and the number of
/// its steps at its start, and its texts in a table at its end: the
/// heading, the title, then the name and the text of the first step.
pub fn parse_quest(data: &[u8]) -> Option<Quest> {
    if !data.starts_with(QUEST_MAGIC) || number(data, 4)? != QUEST_VERSION {
        return None;
    }
    let mut at = number(data, 8)? as usize;
    let languages = number(data, at)?;
    if languages == 0 {
        return None;
    }
    // The first language is the one of the game files that are read.
    let name = number(data, at + 4)? as usize;
    at = at.checked_add(8)?.checked_add(name)?;
    let count = number(data, at)? as usize;
    at += 4;
    let mut texts = Vec::new();
    for _ in 0..count.min(4) {
        let len = number(data, at)? as usize;
        let end = at.checked_add(4)?.checked_add(len)?;
        texts.push(plain(&String::from_utf8_lossy(data.get(at + 4..end)?)));
        at = end;
    }
    let mut texts = texts.into_iter();
    let mut next = || texts.next().unwrap_or_default();
    Some(Quest {
        id: number(data, 12)?,
        main: number(data, 16)? != 0,
        steps: number(data, 20)? as usize,
        heading: next(),
        title: next(),
        first: (next(), next()),
    })
}

/// The quests of the game by their ids, from the quest archives of the
/// base game and its expansions.
pub fn game_quests(paths: &GamePaths) -> Result<HashMap<u32, Quest>> {
    let archives = paths.quest_archives();
    if archives.is_empty() {
        return Err(Error::Input(format!(
            "no quest archive in {}",
            paths.game_dir.display()
        )));
    }
    let mut quests = HashMap::new();
    for archive in archives {
        let data = std::fs::read(&archive).map_err(|e| Error::io(&archive, e))?;
        for (_, file) in read_archive(&data, &archive.display().to_string())? {
            if let Some(quest) = parse_quest(&file) {
                quests.insert(quest.id, quest);
            }
        }
    }
    Ok(quests)
}

/// The quests of a savegame: the id of each with the states of its steps.
pub fn parse_saved(data: &[u8], file: &str) -> Result<Vec<(u32, Vec<u32>)>> {
    let unknown = |what: &str| Error::format(file, format!("{what}; the layout of the quests is not known"));
    let mut reader = SaveReader::new(data, file)?;
    if reader.u32()? != SAVE_MAGIC {
        return Err(Error::format(file, "not the quests of a savegame"));
    }
    let _version = reader.u32()?;
    reader.bytes(16)?;
    let (id, end) = reader.block_start()?;
    if id != TOKENS {
        return Err(unknown("no block of tokens"));
    }
    reader.skip_to(end)?;
    reader.block_end(end)?;
    let (id, end) = reader.block_start()?;
    if id != QUESTS || reader.u32()? != QUESTS_VERSION {
        return Err(unknown("another block of quests"));
    }
    let count = reader.u32()?;
    let mut quests = Vec::new();
    for _ in 0..count {
        let quest = reader.u32()?;
        reader.bytes(16)?;
        let (_, quest_end) = reader.block_start()?;
        let steps = reader.u32()?;
        let mut states = Vec::new();
        for _ in 0..steps {
            let _step = reader.u32()?;
            reader.bytes(16)?;
            let (_, step_end) = reader.block_start()?;
            states.push(reader.u32()?);
            // What follows counts the goals of the step.
            reader.skip_to(step_end)?;
            reader.block_end(step_end)?;
        }
        reader.block_end(quest_end)?;
        quests.push((quest, states));
    }
    reader.block_end(end)?;
    Ok(quests)
}

/// The state of a quest from the states of its steps: a quest under way
/// has exactly one step that is active, with the done ones before it.
fn state(steps: &[u32]) -> State {
    match steps.iter().position(|step| *step == ACTIVE) {
        Some(at) => State::Active(at + 1),
        None if !steps.is_empty() && steps.iter().all(|step| *step == DONE) => State::Done,
        None => State::NotStarted,
    }
}

/// The file with the quests of a character on a difficulty.
fn saved_file(character: &Path, difficulty: usize) -> std::path::PathBuf {
    character
        .with_file_name("levels_world001.map")
        .join(DIFFICULTIES[difficulty])
        .join("quests.gdd")
}

/// The quests of the character with that name. Without a difficulty it
/// is the highest one the character has quests on.
pub fn listing(paths: &GamePaths, name: &str, difficulty: Option<usize>) -> Result<Listing> {
    let mut found = None;
    let mut names = Vec::new();
    for file in paths.character_files() {
        let hero = Character::open(&file)?;
        if hero.name.eq_ignore_ascii_case(name) {
            found = Some(file);
            break;
        }
        names.push(hero.name);
    }
    let Some(file) = found else {
        return Err(Error::Input(format!(
            "no character named {name}; found: {}",
            names.join(", ")
        )));
    };
    let read = |difficulty: usize| -> Result<Vec<(u32, Vec<u32>)>> {
        let path = saved_file(&file, difficulty);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let data = std::fs::read(&path).map_err(|e| Error::io(&path, e))?;
        parse_saved(&data, &path.display().to_string())
    };
    let (difficulty, saved) = match difficulty {
        Some(difficulty) => (difficulty, read(difficulty)?),
        None => {
            let mut latest = (0, Vec::new());
            for difficulty in (0..DIFFICULTIES.len()).rev() {
                let saved = read(difficulty)?;
                if !saved.is_empty() {
                    latest = (difficulty, saved);
                    break;
                }
            }
            latest
        }
    };
    let quests = game_quests(paths)?;
    let saved: HashMap<u32, Vec<u32>> = saved.into_iter().collect();
    // A quest the savegame does not name yet is not started.
    let mut entries: Vec<Entry> = quests
        .into_values()
        .filter(|quest| !quest.title.is_empty())
        .map(|quest| Entry {
            state: saved
                .get(&quest.id)
                .map_or(State::NotStarted, |steps| state(steps)),
            quest,
        })
        .collect();
    entries.sort_by(|a, b| {
        let key = |entry: &Entry| {
            (
                entry.quest.heading.to_lowercase(),
                !entry.quest.main,
                entry.quest.title.to_lowercase(),
                entry.quest.id,
            )
        };
        key(a).cmp(&key(b))
    });
    Ok(Listing { difficulty, entries })
}

/// The longest line of the text of a step.
const WIDTH: usize = 96;

/// The text in lines of at most [`WIDTH`] characters, each behind `indent`.
fn wrapped(text: &str, indent: &str) -> String {
    let mut out = String::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > WIDTH {
            out += &format!("{indent}{line}\n");
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        out += &format!("{indent}{line}\n");
    }
    out
}

/// The list as text. By default what is open: the quests under way, and
/// the ones not started under the headings of the journal the character
/// has begun; the tasks the factions give again and again are left out.
/// With `all`, every quest with its state.
pub fn report(name: &str, listing: &Listing, all: bool) -> String {
    let difficulty = DIFFICULTIES[listing.difficulty].to_lowercase();
    let mut out = format!("Quests of {name}, {difficulty}\n");
    let begun = |heading: &str| {
        listing
            .entries
            .iter()
            .any(|entry| entry.quest.heading == heading && entry.state != State::NotStarted)
    };
    let shown = |entry: &&Entry| all || entry.quest.heading != BOUNTIES;
    let kind = |quest: &Quest| if quest.main { "main story" } else { "side quest" };

    let active: Vec<&Entry> = listing
        .entries
        .iter()
        .filter(shown)
        .filter(|entry| matches!(entry.state, State::Active(_)))
        .collect();
    out += &format!("\nUnder way: {}\n", active.len());
    for entry in active {
        let quest = &entry.quest;
        let State::Active(step) = entry.state else {
            continue;
        };
        out += &format!(
            "  {}: {} ({}), step {step} of {}",
            quest.heading,
            quest.title,
            kind(quest),
            quest.steps
        );
        if step == 1 {
            out += &format!(": {}\n", quest.first.0);
            out += &wrapped(&quest.first.1, "      ");
        } else {
            out += "\n      (the text of this step is not read from the quest file)\n";
        }
    }

    let open: Vec<&Entry> = listing
        .entries
        .iter()
        .filter(shown)
        .filter(|entry| entry.state == State::NotStarted && (all || begun(&entry.quest.heading)))
        .collect();
    out += &match all {
        true => format!("\nNot started: {}\n", open.len()),
        false => format!(
            "\nNot started, under the headings of the journal that are begun: {}\n",
            open.len()
        ),
    };
    for entry in open {
        let quest = &entry.quest;
        out += &format!(
            "  {}: {} ({}); starts with: {}\n",
            quest.heading,
            quest.title,
            kind(quest),
            quest.first.0
        );
    }

    if all {
        let done: Vec<&Entry> = listing
            .entries
            .iter()
            .filter(|entry| entry.state == State::Done)
            .collect();
        out += &format!("\nDone: {}\n", done.len());
        for entry in done {
            let quest = &entry.quest;
            out += &format!("  {}: {} ({})\n", quest.heading, quest.title, kind(quest));
        }
    } else {
        out += "\nThe quests that are done, the headings not begun and the bounties are left out.\n";
    }
    out
}

/// The list of the character with that name, as text.
pub fn run(paths: &GamePaths, name: &str, difficulty: Option<usize>, all: bool) -> Result<String> {
    let listing = listing(paths, name, difficulty)?;
    // The name as the savegame writes it.
    let name = paths
        .character_files()
        .iter()
        .filter_map(|file| Character::open(file).ok())
        .map(|hero| hero.name)
        .find(|have| have.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| name.to_string());
    Ok(report(&name, &listing, all))
}

/// The number of a difficulty by its name; `None` for an empty name.
pub fn difficulty(name: &str) -> Result<Option<usize>> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(None);
    }
    DIFFICULTIES
        .iter()
        .position(|have| have.eq_ignore_ascii_case(name))
        .map(Some)
        .ok_or_else(|| Error::Input(format!("{name} is no difficulty: normal, elite or ultimate; the character goes first: gdr NAME --quests")))
}
