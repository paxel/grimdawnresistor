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
    /// The steps in their order; empty for a file whose parts could not
    /// be followed to its end.
    pub tasks: Vec<Step>,
}

/// A step of a quest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub name: String,
    /// What the journal says about the step.
    pub text: String,
    /// What the journal lists to do in the step.
    pub goals: Vec<String>,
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
    crate::bytes::number_at(data, at)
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

/// What a condition of a quest file holds behind its kind: `B` is a
/// byte, `I` a number, `S` a text, `L` a count and that many texts.
const CONDITIONS: [(u32, &str); 14] = [
    (1, "BISIB"),
    (3, "BII"),
    (4, "BII"),
    (5, "BIB"),
    (6, "BISI"),
    (7, "BISB"),
    (9, "BISIB"),
    (10, "BILI"),
    (14, "BISIB"),
    (17, "BI"),
    (18, "BISB"),
    (28, "BIIII"),
    (29, "BIIII"),
    (0, ""),
];
/// What an action of a quest file holds behind its kind; `A` is a count
/// and that many values for a script, each two numbers, a byte and a
/// text.
const ACTIONS: [(u32, &str); 17] = [
    (1, "BSI"),
    (2, "BS"),
    (3, "BSI"),
    (4, "BI"),
    (5, "BSI"),
    (6, "BSI"),
    (8, "BI"),
    (9, "BS"),
    (10, "BS"),
    (11, "BSA"),
    (15, "BI"),
    (17, "BS"),
    (18, "BI"),
    (19, "BS"),
    (20, "BSI"),
    (25, "BI"),
    (0, ""),
];

/// What a step owns of the texts of its quest: the place of its name,
/// the number of the blocks that run when it is taken, and the number of
/// its goals.
type Owned = (usize, usize, usize);

/// A walk over the steps of a quest file. Every read is `None` at the
/// end of the part or at something that is not known.
struct Walk<'a> {
    data: &'a [u8],
    at: usize,
}

impl Walk<'_> {
    fn number(&mut self) -> Option<u32> {
        let value = number(self.data, self.at)?;
        self.at = self.at.checked_add(4)?;
        Some(value)
    }

    fn byte(&mut self) -> Option<u8> {
        let value = *self.data.get(self.at)?;
        self.at = self.at.checked_add(1)?;
        Some(value)
    }

    fn text(&mut self) -> Option<()> {
        let len = self.number()? as usize;
        self.at = self.at.checked_add(len).filter(|end| *end <= self.data.len())?;
        Some(())
    }

    /// A condition or an action: its kind, then what the table says.
    fn node(&mut self, table: &[(u32, &str)]) -> Option<()> {
        let kind = self.number()?;
        let (_, layout) = table
            .iter()
            .find(|(have, layout)| *have == kind && !layout.is_empty())?;
        for field in layout.chars() {
            match field {
                'B' => {
                    self.byte()?;
                }
                'I' => {
                    self.number()?;
                }
                'S' => self.text()?,
                'L' => {
                    for _ in 0..self.number()? {
                        self.text()?;
                    }
                }
                _ => {
                    for _ in 0..self.number()? {
                        self.number()?;
                        self.number()?;
                        self.byte()?;
                        self.text()?;
                    }
                }
            }
        }
        Some(())
    }

    /// A list of conditions: their count and, when there are any, how
    /// they are joined.
    fn conditions(&mut self) -> Option<()> {
        let count = self.number()?;
        if count > 0 {
            self.number()?;
        }
        for _ in 0..count {
            self.node(&CONDITIONS)?;
        }
        Some(())
    }

    /// A list of blocks, each with its conditions and its actions; the
    /// number of the blocks.
    fn blocks(&mut self) -> Option<usize> {
        let count = self.number()?;
        for _ in 0..count {
            self.number()?;
            self.conditions()?;
            for _ in 0..self.number()? {
                self.node(&ACTIONS)?;
            }
        }
        Some(count as usize)
    }

    /// The steps of the quest: for each the place of its name among the
    /// texts and the number of its goals, whose texts follow the name,
    /// the text of the step and one text for each block that runs when
    /// the step is taken. `None` unless the walk ends at `end`.
    fn steps(&mut self, count: usize, end: usize) -> Option<(Vec<Owned>, usize)> {
        // The heading and the title come first.
        let mut texts = 2usize;
        let mut steps = Vec::new();
        for _ in 0..count {
            let _id = self.number()?;
            self.number()?;
            let name = texts;
            let taken = self.blocks()?;
            let goals = self.number()? as usize;
            for _ in 0..goals {
                let _id = self.number()?;
                self.number()?;
                self.conditions()?;
                for _ in 0..self.number()? {
                    self.node(&ACTIONS)?;
                }
            }
            let done = self.blocks()?;
            self.byte()?;
            self.byte()?;
            steps.push((name, taken, goals));
            for more in [2, taken, goals, done] {
                texts = texts.checked_add(more)?;
            }
        }
        (self.at == end).then_some((steps, texts))
    }
}

/// Reads a quest file; `None` for a file of another layout. The file
/// holds its id, whether it belongs to the main story and the number of
/// its steps at its start, then the steps with their goals, conditions
/// and actions, and its texts in a table at its end: the heading, the
/// title, then the texts of the steps in the order of the parts that
/// own them. The steps are told only when their parts can be followed
/// exactly to the table and own exactly the texts it has.
pub fn parse_quest(data: &[u8]) -> Option<Quest> {
    if !data.starts_with(QUEST_MAGIC) || number(data, 4)? != QUEST_VERSION {
        return None;
    }
    let table = number(data, 8)? as usize;
    let mut at = table;
    let languages = number(data, at)?;
    if languages == 0 {
        return None;
    }
    // The first language is the one of the game files that are read.
    let name = number(data, at.checked_add(4)?)? as usize;
    at = at.checked_add(8)?.checked_add(name)?;
    let count = number(data, at)? as usize;
    at = at.checked_add(4)?;
    let mut texts = Vec::new();
    for _ in 0..count {
        let len = number(data, at)? as usize;
        let start = at.checked_add(4)?;
        let end = start.checked_add(len)?;
        texts.push(plain(&String::from_utf8_lossy(data.get(start..end)?)));
        at = end;
    }
    let text = |at: usize| texts.get(at).cloned().unwrap_or_default();
    let steps = number(data, 20)? as usize;
    let mut walk = Walk {
        data: data.get(..table)?,
        at: 24,
    };
    let tasks = match walk.steps(steps, table) {
        Some((places, owned)) if owned == texts.len() => places
            .into_iter()
            .map(|(name, taken, goals)| Step {
                name: text(name),
                text: text(name.saturating_add(1)),
                goals: (0..goals)
                    .map(|goal| text(name.saturating_add(2).saturating_add(taken).saturating_add(goal)))
                    .filter(|goal| !goal.is_empty())
                    .collect(),
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(Quest {
        id: number(data, 12)?,
        main: number(data, 16)? != 0,
        steps,
        heading: text(0),
        title: text(1),
        tasks,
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
        Some(at) => State::Active(at.saturating_add(1)),
        None if !steps.is_empty() && steps.iter().all(|step| *step == DONE) => State::Done,
        None => State::NotStarted,
    }
}

/// The file with the quests of a character on a difficulty.
fn saved_file(character: &Path, difficulty: usize) -> std::path::PathBuf {
    character
        .with_file_name("levels_world001.map")
        .join(DIFFICULTIES.get(difficulty).copied().unwrap_or_default())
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
        if !line.is_empty() && line.chars().count().saturating_add(word.chars().count()) >= WIDTH {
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
    let difficulty = DIFFICULTIES
        .get(listing.difficulty)
        .copied()
        .unwrap_or_default()
        .to_lowercase();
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
        match quest.tasks.get(step.saturating_sub(1)) {
            Some(task) => {
                out += &format!(": {}\n", task.name);
                out += &wrapped(&task.text, "      ");
                for goal in &task.goals {
                    out += &wrapped(goal, "      - ");
                }
            }
            None => out += "\n      (the texts of this quest could not be read from its file)\n",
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
        out += &format!("  {}: {} ({})", quest.heading, quest.title, kind(quest));
        out += &match quest.tasks.first() {
            Some(task) => format!("; starts with: {}\n", task.name),
            None => "\n".to_string(),
        };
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
