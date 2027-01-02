//! What the window and the terminal front end have in common: the
//! characters, the form of the chosen one, the search running in the
//! background and its proposal. The front ends only draw this and pass
//! on what the user does.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime};

use crate::copies;
use crate::form::{
    FIELDS, Field, Form, Journal, Kind, List, QUEST_FIELDS, RuledOut, SHOP_FIELDS, Shop, WIZARD_FIELDS,
};
use crate::guide::{self, Guide, Line, LineKind};
use crate::item::Slot;
use crate::itemdb;
use crate::locked;
use crate::optimize::Score;
use crate::paths::{Environment, GamePaths, PathSettings};
use crate::quests;
use crate::report::{self, Proposal};
use crate::save::ItemKey;
use crate::settings::Settings;
use crate::shrines;
use crate::wizard::Questions;
use crate::{Error, Result};

/// How often the savegames are looked at for changes.
const SAVE_CHECK: Duration = Duration::from_secs(2);

/// A search that runs in the background.
struct Job {
    result: Receiver<Result<Proposal>>,
    stop: Arc<AtomicBool>,
    started: Instant,
}

/// What a page shows, made in the background.
enum Loaded {
    /// The plan of the build wizard, with the answers it was made from
    /// and for whom.
    Plan(Result<Guide>, Box<Questions>, String),
    Shrines(Result<(String, shrines::Listing)>),
    Locked(Result<String>),
    Duplicates(Result<String>),
    Quests(Result<String>),
    /// The item database, with the level of every character.
    Items(Result<Vec<itemdb::Entry>>, Vec<(String, u32)>),
}

/// The content of a page that is being made in the background.
struct Loading {
    /// What is being done, as the front ends say it.
    what: &'static str,
    result: Receiver<Loaded>,
    started: Instant,
}

/// The build of a character that is being read in the background.
struct BuildReading {
    /// What the character shows, with whose it is and the description
    /// as it stood when the reading began.
    result: Receiver<(Result<Vec<crate::infer::Reading>>, String, Box<Questions>)>,
    /// The fields that are taken of it; none: all of them.
    only: Vec<crate::form::FieldId>,
    started: Instant,
}

/// What gdr does, as the start screen offers it: the name, and what it
/// is in two halves of a sentence. [`Session::open_entry`] opens one by
/// its number.
pub const START: [(&str, &str, &str); 7] = [
    (
        "Gear search",
        "Propose the best equipment for a character",
        "from everything it owns, in bags, stash and on mules.",
    ),
    (
        "Build wizard",
        "Plan skills and devotion for a character",
        "from a few questions, level by level and point by point.",
    ),
    (
        "Shrines",
        "List the devotion shrines a character has restored",
        "and the open ones, in the order of the story.",
    ),
    (
        "Duplicates",
        "List the blue items you own more than once,",
        "with where each copy lies.",
    ),
    (
        "Item database",
        "Search the epic and legendary items and sets of the game",
        "by what they give, and remember some to build around.",
    ),
    (
        "Quests",
        "List the quests of a character that are open,",
        "with what the journal says about the step it is at.",
    ),
    (
        "Locked places",
        "List the doors and spots that ask for an item,",
        "such as a Skeleton Key, and where you hold it.",
    ),
];

/// The most names the menu of items shows beside the ticked ones.
const MENU_ITEMS: usize = 200;

/// One front end session.
pub struct Session {
    env: Environment,
    /// The folders given on the command line; they win over the configuration file.
    given: PathSettings,
    /// The game installation as the form shows it; empty is "find it".
    pub game_dir: String,
    /// The savegame folder as the form shows it; empty is "find it".
    pub save_dir: String,
    paths: Option<GamePaths>,
    /// The names of the characters found.
    pub characters: Vec<String>,
    /// The chosen character, as a number in `characters`.
    pub selected: Option<usize>,
    /// The options of the chosen character.
    pub form: Form,
    settings: Settings,
    /// False when `characters.toml` could not be read: it is then left
    /// alone, so that what it holds is not overwritten.
    settings_usable: bool,
    /// The same for the configuration file.
    config_usable: bool,
    /// True while the front end shows its start screen, which offers the
    /// gear search and the build wizard.
    pub start_screen: bool,
    /// True while the build wizard is shown in place of the gear search.
    pub wizard: bool,
    /// True while the list of shrines is shown: it takes the place of the
    /// wizard's plan, so `wizard` is true as well.
    pub shrines: bool,
    /// True while the list shown in that place is the one of the
    /// duplicates of blue items, so `shrines` is true as well; it needs
    /// no character.
    pub duplicates: bool,
    /// True while the list shown in that place is the one of the quests
    /// of the chosen character, so `shrines` is true as well.
    pub quests: bool,
    /// True while the list shown in that place is the one of the locked
    /// places, so `shrines` is true as well.
    pub locked: bool,
    /// True while the item database is shown; `wizard` is false then.
    pub items: bool,
    /// The item database, once read.
    catalog: Option<Vec<itemdb::Entry>>,
    /// The entries the filters of the form take, by their number in the
    /// database, and the filters they were found with.
    found: Vec<usize>,
    found_for: Option<(Shop, Option<u32>)>,
    /// True when the message tells what is wrong with the filters.
    filter_failed: bool,
    /// The level of every character, read with the item database.
    levels: Vec<(String, u32)>,
    /// The name of the item or set whose card is open.
    pub card: Option<String>,
    /// The plan the wizard made last.
    pub guide: Option<Guide>,
    /// The list of shrines of the chosen character.
    shrine_list: Option<Guide>,
    /// The same shrines with their places, for the sketches of the window.
    shrine_map: Option<shrines::Listing>,
    /// The entrances the player went through in the sketches, the last
    /// one last: the sketch of the area behind it is shown.
    shrine_areas: Vec<usize>,
    /// What that plan was made from: the answers, and for whom.
    planned: Option<(Questions, Option<String>)>,
    /// The skills the menu of "Skills to keep" offers, and for whom.
    skill_names: std::cell::RefCell<Option<(Option<String>, Vec<String>)>>,
    /// The forms the menu of "Stance" offers, and for whom.
    form_names: std::cell::RefCell<Option<(Option<String>, Vec<String>)>>,
    /// The same for the attacks of those masteries.
    attack_names: std::cell::RefCell<Option<(Option<String>, Vec<String>)>>,
    /// The names of the items a build can be made around, once read.
    item_names: std::cell::RefCell<Option<Vec<String>>>,
    /// What is typed into the open menu of items: only names with it show.
    pub menu_filter: String,
    /// The result of the last search.
    pub proposal: Option<Proposal>,
    /// What went wrong last, for the user to read.
    pub message: Option<String>,
    /// What was copied last, for the user to read; gone with the next run.
    pub copied: Option<&'static str>,
    job: Option<Job>,
    /// What the open page waits for.
    loading: Option<Loading>,
    /// The build of the chosen character, while it is read.
    reading: Option<BuildReading>,
    /// How long the last search took.
    pub took: Option<Duration>,
    /// When the savegames the last search read were written.
    searched_at: Option<SystemTime>,
    /// True when the savegames were written after the last search read them.
    pub saves_changed: bool,
    /// When the savegames were written as the chosen character came up:
    /// what auto mode compares with before the first search.
    opened_at: Option<SystemTime>,
    /// True while the running search was started by auto mode.
    auto_search: bool,
    /// True when auto mode found a better outfit and nobody has beeped yet.
    beep: bool,
    /// The form the running or last search was started with, auto mode aside.
    searched: Form,
    /// What a search of auto mode has to beat to beep: the scores of the
    /// best proposal so far, and the form they were searched with.
    mark: Option<(Form, Vec<Score>)>,
    last_check: Instant,
}

/// One line of the form as the front ends list it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// The character to equip.
    Character,
    /// Reads the description of the build from the character again.
    ReadBuild,
    /// An option of the search.
    Field(&'static Field),
    /// The ruled-out item with that number.
    RuledOut(usize),
    /// The game installation.
    GameDir,
    /// The savegame folder.
    SaveDir,
}

impl Session {
    /// Starts a session on this machine. `given` holds the folders of the
    /// command line.
    pub fn start(env: Environment, given: PathSettings) -> Self {
        let mut session = Self {
            env,
            given,
            game_dir: String::new(),
            save_dir: String::new(),
            paths: None,
            characters: Vec::new(),
            selected: None,
            form: Form::default(),
            settings: Settings::default(),
            settings_usable: true,
            config_usable: true,
            start_screen: true,
            wizard: false,
            copied: None,
            shrines: false,
            duplicates: false,
            quests: false,
            locked: false,
            items: false,
            catalog: None,
            found: Vec::new(),
            found_for: None,
            filter_failed: false,
            levels: Vec::new(),
            card: None,
            guide: None,
            shrine_list: None,
            shrine_map: None,
            shrine_areas: Vec::new(),
            planned: None,
            skill_names: std::cell::RefCell::new(None),
            form_names: std::cell::RefCell::new(None),
            attack_names: std::cell::RefCell::new(None),
            item_names: std::cell::RefCell::new(None),
            menu_filter: String::new(),
            proposal: None,
            message: None,
            job: None,
            loading: None,
            reading: None,
            took: None,
            searched_at: None,
            saves_changed: false,
            opened_at: None,
            auto_search: false,
            beep: false,
            searched: Form::default(),
            mark: None,
            last_check: Instant::now(),
        };
        let stored = match session.env.config_file().map(|file| PathSettings::load(&file)) {
            Some(Ok(stored)) => stored,
            Some(Err(error)) => {
                session.message = Some(error.to_string());
                session.config_usable = false;
                PathSettings::default()
            }
            None => PathSettings::default(),
        };
        let folders = session.given.clone().or(stored);
        let text = |dir: &Option<PathBuf>| dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default();
        session.game_dir = text(&folders.game_dir);
        session.save_dir = text(&folders.save_dir);
        match session.env.characters_file().map(|file| Settings::load(&file)) {
            Some(Ok(settings)) => session.settings = settings,
            Some(Err(error)) => {
                session.message = Some(error.to_string());
                session.settings_usable = false;
            }
            None => {}
        }
        let unreadable = session.message.take();
        session.read_characters();
        // What could not be read is said first.
        if unreadable.is_some() {
            session.message = unreadable;
        }
        session
    }

    /// The folders as the form gives them.
    fn folders(&self) -> PathSettings {
        let dir = |text: &str| {
            let text = text.trim();
            (!text.is_empty()).then(|| PathBuf::from(text))
        };
        PathSettings {
            game_dir: dir(&self.game_dir),
            save_dir: dir(&self.save_dir),
        }
    }

    /// Finds the game and lists the characters; keeps the chosen one when
    /// it is still there.
    fn read_characters(&mut self) {
        let chosen = self.character().map(str::to_string);
        self.paths = None;
        self.characters.clear();
        self.selected = None;
        let found = GamePaths::locate(&self.folders(), &self.env).and_then(|paths| {
            let names = report::character_names(&paths)?;
            Ok((paths, names))
        });
        match found {
            Ok((paths, names)) => {
                self.paths = Some(paths);
                self.characters = names;
                let index = chosen
                    .and_then(|name| self.characters.iter().position(|c| *c == name))
                    .or((!self.characters.is_empty()).then_some(0));
                if let Some(index) = index {
                    self.selected = Some(index);
                    self.load_form(index);
                }
                self.opened_at = self.paths.as_ref().and_then(GamePaths::saves_changed_at);
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    /// Takes the two folders of the form into use and keeps them in the
    /// configuration file.
    pub fn apply_folders(&mut self) {
        self.message = None;
        self.proposal = None;
        self.read_characters();
        if self.paths.is_none() || !self.config_usable {
            return;
        }
        if let Some(file) = self.env.config_file()
            && let Err(error) = self.folders().save(&file)
        {
            self.message = Some(error.to_string());
        }
    }

    /// The name of the chosen character.
    pub fn character(&self) -> Option<&str> {
        self.selected
            .and_then(|index| self.characters.get(index))
            .map(String::as_str)
    }

    /// Chooses another character: its own form comes up, and the form of
    /// the one before is kept.
    pub fn select(&mut self, index: usize) {
        if index >= self.characters.len() || self.selected == Some(index) || self.searching().is_some() {
            return;
        }
        self.remember();
        // What was being read of the character before is dropped.
        self.reading = None;
        self.selected = Some(index);
        self.load_form(index);
        self.proposal = None;
        self.guide = None;
        self.planned = None;
        self.mark = None;
        self.saves_changed = false;
        self.searched_at = None;
        self.opened_at = self.paths.as_ref().and_then(GamePaths::saves_changed_at);
        if self.shrines && !self.duplicates && !self.locked && !self.start_screen {
            self.plan();
        }
    }

    /// Takes the form that is kept for a character. One that is seen for
    /// the first time has its build read from its skills, devotion and gear.
    fn load_form(&mut self, index: usize) {
        let Some(character) = self.characters.get(index) else {
            return;
        };
        self.form = self.settings.form(character);
        // Answers a plan was made from are the player's.
        if !self.form.build.described && !self.form.build.planned {
            self.read_build();
        } else if !self.form.build.lacking().is_empty() {
            // Answers kept from before a field was there.
            self.read(self.form.build.lacking());
        }
    }

    /// Reads the description of the build from the chosen character, in
    /// the background, and overwrites what is there; what a savegame
    /// does not show stays, and so does a field the player changes
    /// while the character is read.
    pub fn read_build(&mut self) {
        self.read(Vec::new());
    }

    /// Reads the build of the chosen character in the background; with
    /// fields in `only`, only those are taken.
    fn read(&mut self, only: Vec<crate::form::FieldId>) {
        let (Some(paths), Some(name)) = (self.paths.clone(), self.character().map(str::to_string)) else {
            return;
        };
        let before = Box::new(self.form.build.clone());
        let (sender, result) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("gdr-read".to_string())
            .spawn(move || {
                crate::idle::step_back();
                let read = crate::infer::read(&paths, &name);
                // Nobody listens when another character was chosen by then.
                let _ = sender.send((read, name, before));
            });
        match spawned {
            Ok(_) => {
                self.reading = Some(BuildReading {
                    result,
                    only,
                    started: Instant::now(),
                });
            }
            Err(error) => self.message = Some(format!("cannot start reading: {error}")),
        }
    }

    /// Takes in the build that was read of a character, when that one
    /// is still the chosen one.
    fn take_build(
        &mut self,
        read: Result<Vec<crate::infer::Reading>>,
        name: &str,
        before: &Questions,
        only: &[crate::form::FieldId],
    ) {
        if self.character() != Some(name) {
            return;
        }
        match read {
            Ok(readings) => {
                // A field the player changed meanwhile is the player's.
                let untouched: Vec<crate::infer::Reading> = readings
                    .into_iter()
                    .filter(|reading| self.form.build.answer(reading.id) == before.answer(reading.id))
                    .collect();
                match only.is_empty() {
                    true => self.form.build.take(&untouched),
                    false => self.form.build.take_only(&untouched, only),
                }
            }
            Err(error) => self.message = Some(format!("cannot read the build of {name}: {error}")),
        }
    }

    /// The lines of the form, in the order both front ends show them.
    /// The main page holds the character, the description of its build
    /// and the folders; an entry holds only what steers its own run.
    pub fn entries(&self) -> Vec<Entry> {
        if self.start_screen {
            let mut entries = vec![Entry::Character, Entry::ReadBuild];
            entries.extend(WIZARD_FIELDS.iter().map(Entry::Field));
            entries.push(Entry::GameDir);
            entries.push(Entry::SaveDir);
            return entries;
        }
        if self.items {
            return SHOP_FIELDS.iter().map(Entry::Field).collect();
        }
        if self.duplicates || self.locked {
            return Vec::new();
        }
        if self.quests {
            return QUEST_FIELDS.iter().map(Entry::Field).collect();
        }
        if self.shrines || self.wizard {
            return Vec::new();
        }
        let mut entries: Vec<Entry> = FIELDS.iter().map(Entry::Field).collect();
        entries.extend((0..self.form.ruled_out.len()).map(Entry::RuledOut));
        entries
    }

    /// Goes back to the main page. What the page was waiting for is
    /// dropped: it starts anew when the page is opened again.
    pub fn leave(&mut self) {
        self.loading = None;
        self.start_screen = true;
    }

    /// Makes the content of the open page in the background; whatever
    /// the page waited for before is dropped.
    fn load(&mut self, what: &'static str, make: impl FnOnce() -> Loaded + Send + 'static) {
        let (sender, result) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("gdr-read".to_string())
            .spawn(move || {
                // The game keeps the cores, as with a search.
                crate::idle::step_back();
                // Nobody listens when the page was left by then.
                let _ = sender.send(make());
            });
        match spawned {
            Ok(_) => {
                self.loading = Some(Loading {
                    what,
                    result,
                    started: Instant::now(),
                });
            }
            Err(error) => self.message = Some(format!("cannot start reading: {error}")),
        }
    }

    /// What the open page waits for, and for how long already; `None`
    /// when it waits for nothing.
    pub fn loading(&self) -> Option<(&'static str, Duration)> {
        let page = self
            .loading
            .as_ref()
            .map(|loading| (loading.what, loading.started.elapsed()));
        let build = self
            .reading
            .as_ref()
            .map(|reading| ("Reading the build from the character", reading.started.elapsed()));
        page.or(build)
    }

    /// Takes in what was made for the open page.
    fn take(&mut self, loaded: Loaded) {
        match loaded {
            Loaded::Plan(Ok(guide), answers, name) => {
                self.guide = Some(guide);
                self.form.build.planned = true;
                self.remember();
                // The plan holds for the answers it was made from.
                self.planned = Some((
                    Questions {
                        planned: true,
                        ..*answers
                    },
                    Some(name),
                ));
            }
            Loaded::Plan(Err(error), ..) => self.message = Some(error.to_string()),
            Loaded::Shrines(read) => self.list_shrines(read),
            Loaded::Locked(text) => self.list_locked(text),
            Loaded::Duplicates(text) => self.list_duplicates(text),
            Loaded::Quests(text) => self.list_quests(text),
            Loaded::Items(entries, levels) => {
                self.levels = levels;
                self.found_for = None;
                self.found.clear();
                match entries {
                    Ok(entries) => self.catalog = Some(entries),
                    Err(error) => self.message = Some(error.to_string()),
                }
            }
        }
    }

    /// Leaves the start screen for the gear search or the build wizard.
    pub fn open(&mut self, wizard: bool) {
        self.loading = None;
        self.wizard = wizard;
        self.shrines = false;
        self.duplicates = false;
        self.quests = false;
        self.locked = false;
        self.items = false;
        self.start_screen = false;
    }

    /// Leaves the start screen for one of the lists that take the place
    /// of the wizard's plan; the list is made at once.
    fn open_list(&mut self, duplicates: bool, quests: bool, locked: bool) {
        self.open(true);
        self.shrines = true;
        self.duplicates = duplicates;
        self.quests = quests;
        self.locked = locked;
        self.plan();
    }

    /// Leaves the start screen for the doors that ask for an item.
    pub fn open_locked(&mut self) {
        self.open_list(false, false, true);
    }

    /// The doors that ask for an item, as the lines of a plan: an item
    /// that nobody holds stands out.
    fn list_locked(&mut self, text: Result<String>) {
        match text {
            Ok(text) => {
                let lines = text
                    .lines()
                    .enumerate()
                    .map(|(n, line)| Line {
                        kind: match line {
                            _ if n == 0 => LineKind::Title,
                            row if row.ends_with(" - not owned") => LineKind::Turn,
                            row if row.starts_with("     ") => LineKind::Note,
                            row if row.starts_with("  ") => LineKind::Step,
                            row if row.starts_with("Act ") || row.starts_with("No area ") => LineKind::Title,
                            _ => LineKind::Note,
                        },
                        text: line.to_string(),
                    })
                    .collect();
                self.shrine_list = Some(Guide {
                    lines,
                    ends: Vec::new(),
                    main_attack: None,
                });
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    /// Leaves the start screen for the quests of the chosen character.
    pub fn open_quests(&mut self) {
        self.open_list(false, true, false);
    }

    /// The name of the list that is shown in place of a plan, and what
    /// it is; `None` for the wizard and the gear search.
    pub fn list(&self) -> Option<(&'static str, &'static str)> {
        if !self.shrines {
            None
        } else if self.duplicates {
            Some((
                "Duplicates",
                "The blue items that are there more than once, with every copy.",
            ))
        } else if self.quests {
            Some(("Quests", "The quests of the chosen character on one difficulty."))
        } else if self.locked {
            Some(("Locked places", "What asks for an item, and where you hold it."))
        } else {
            Some((
                "Shrines",
                "The shrines of the chosen character; a missed one stands out.",
            ))
        }
    }

    /// Leaves the start screen for the entry with that number in [`START`].
    pub fn open_entry(&mut self, entry: usize) {
        match entry {
            2 => self.open_shrines(),
            3 => self.open_duplicates(),
            4 => self.open_items(),
            5 => self.open_quests(),
            6 => self.open_locked(),
            entry => self.open(entry == 1),
        }
    }

    /// Leaves the start screen for the item database, which is read when
    /// it was not read before.
    pub fn open_items(&mut self) {
        self.open(false);
        self.items = true;
        self.card = None;
        if self.catalog.is_none() {
            self.read_items();
        }
    }

    /// Reads the item database with what the savegames hold now.
    pub fn read_items(&mut self) {
        self.message = None;
        self.copied = None;
        self.loading = None;
        self.found_for = None;
        self.found.clear();
        let Some(paths) = self.paths.clone() else {
            self.message = Some("no game to read the items from".to_string());
            return;
        };
        self.load("Reading the item database", move || {
            let levels = itemdb::levels(&paths);
            Loaded::Items(itemdb::load(&paths), levels)
        });
    }

    /// The items and sets the filters of the form take, in their order.
    /// The front ends call this before they draw: the list is made again
    /// only when a filter changed.
    pub fn found(&mut self) -> Vec<&itemdb::Entry> {
        let level = self.level();
        if self.found_for.as_ref() != Some(&(self.form.shop.clone(), level)) {
            self.found_for = Some((self.form.shop.clone(), level));
            self.found.clear();
            let all = self.catalog.as_deref().unwrap_or_default();
            match self.form.shop.filter(level) {
                Ok(filter) => {
                    self.found = filter.positions(all);
                    // Only the message about the filters goes with them.
                    if std::mem::take(&mut self.filter_failed) {
                        self.message = None;
                    }
                }
                Err(error) => {
                    self.message = Some(error.to_string());
                    self.filter_failed = true;
                }
            }
        }
        let all = self.catalog.as_deref().unwrap_or_default();
        self.found.iter().filter_map(|index| all.get(*index)).collect()
    }

    /// The level of the chosen character, once the item database is read.
    pub fn level(&self) -> Option<u32> {
        let name = self.character()?;
        self.levels
            .iter()
            .find(|(have, _)| have == name)
            .map(|(_, level)| *level)
    }

    /// The item or set whose card is open.
    pub fn open_card(&self) -> Option<&itemdb::Entry> {
        let name = self.card.as_ref()?;
        self.catalog.as_ref()?.iter().find(|entry| &entry.name == name)
    }

    /// True when the item or set is remembered for the chosen character.
    pub fn is_remembered(&self, name: &str) -> bool {
        self.form
            .shop
            .remembered
            .iter()
            .any(|have| have.eq_ignore_ascii_case(name))
    }

    /// Remembers an item or set for the chosen character, or forgets it
    /// when it is remembered; "Build around" then offers the remembered
    /// ones only.
    pub fn toggle_remembered(&mut self, name: &str) {
        if self.character().is_none() {
            self.message = Some("choose the character to remember it for".to_string());
            return;
        }
        let remembered = &mut self.form.shop.remembered;
        match remembered.iter().position(|have| have.eq_ignore_ascii_case(name)) {
            Some(at) => {
                remembered.remove(at);
            }
            None => remembered.push(name.to_string()),
        }
        // The filters are the same: the list stays as it is.
        self.found_for = Some((self.form.shop.clone(), self.level()));
        self.remember();
    }

    /// Leaves the start screen for the list of shrines of the chosen
    /// character, which is made at once.
    pub fn open_shrines(&mut self) {
        self.open_list(false, false, false);
    }

    /// Leaves the start screen for the list of the blue items that are
    /// there more than once, which is made at once.
    pub fn open_duplicates(&mut self) {
        self.open_list(true, false, false);
    }

    /// The quests of the chosen character, as the lines of a plan: a
    /// quest under way stands out, the text of its step is faint.
    fn list_quests(&mut self, text: Result<String>) {
        match text {
            Ok(text) => {
                let mut active = false;
                let lines = text
                    .lines()
                    .enumerate()
                    .map(|(n, line)| {
                        if !line.starts_with(' ') {
                            active = line.starts_with("Under way");
                        }
                        Line {
                            kind: match line {
                                _ if n == 0 || (!line.starts_with(' ') && line.contains(": ")) => {
                                    LineKind::Title
                                }
                                row if row.starts_with("      ") => LineKind::Note,
                                row if row.starts_with("  ") && active => LineKind::Turn,
                                row if row.starts_with("  ") => LineKind::Step,
                                _ => LineKind::Note,
                            },
                            text: line.to_string(),
                        }
                    })
                    .collect();
                self.shrine_list = Some(Guide {
                    lines,
                    ends: Vec::new(),
                    main_attack: None,
                });
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    /// The list of duplicates, as the lines of a plan: the name of an
    /// item stands out above its copies.
    fn list_duplicates(&mut self, text: Result<String>) {
        match text {
            Ok(text) => {
                let lines = text
                    .lines()
                    .enumerate()
                    .map(|(n, line)| Line {
                        kind: match line {
                            _ if n == 0 => LineKind::Title,
                            row if row.starts_with("     ") => LineKind::Note,
                            row if row.starts_with(' ') => LineKind::Step,
                            row if row.ends_with(" copies") => LineKind::Turn,
                            _ => LineKind::Note,
                        },
                        text: line.to_string(),
                    })
                    .collect();
                self.shrine_list = Some(Guide {
                    lines,
                    ends: Vec::new(),
                    main_attack: None,
                });
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    /// The list of shrines of the chosen character, as the lines of a plan:
    /// an open shrine stands out.
    fn list_shrines(&mut self, read: Result<(String, shrines::Listing)>) {
        match read {
            Ok((name, listing)) => {
                let text = shrines::report(&name, &listing);
                self.shrine_map = Some(listing);
                let lines = text
                    .lines()
                    .enumerate()
                    .map(|(n, line)| Line {
                        kind: match line {
                            _ if n == 0 || line.starts_with("Ways to") => LineKind::Title,
                            // A way to an open shrine, under its riftgate.
                            row if row.starts_with("   ") && !row.trim().is_empty() => LineKind::Step,
                            row if row.get(..7).is_some_and(|marks| marks.contains('!')) => LineKind::Turn,
                            row if row.starts_with(" x ") || row.starts_with(" . ") => LineKind::Step,
                            _ => LineKind::Note,
                        },
                        text: line.to_string(),
                    })
                    .collect();
                self.shrine_list = Some(Guide {
                    lines,
                    ends: Vec::new(),
                    main_attack: None,
                });
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    /// The sketch of the area behind the entrance the player chose last
    /// in the sketches; nothing while the parts of the story are shown.
    pub fn area_sketch(&self) -> Option<shrines::Sketch> {
        let listing = self.shrine_map.as_ref()?;
        shrines::area_sketch(listing, *self.shrine_areas.last()?)
    }

    /// Opens the sketch of the area behind an entrance of a sketch.
    pub fn open_area(&mut self, door: usize) {
        self.shrine_areas.push(door);
    }

    /// Goes back to the sketch the player came from.
    pub fn leave_area(&mut self) {
        self.shrine_areas.pop();
    }

    /// The sketches of the shrines that are listed: one for each part of
    /// the story with a shrine above the ground.
    pub fn sketches(&self) -> Vec<shrines::Sketch> {
        match &self.shrine_map {
            Some(listing) if self.shrines && !self.duplicates && !self.quests && !self.locked => {
                shrines::sketches(listing)
            }
            _ => Vec::new(),
        }
    }

    /// What the plan half of the screen shows: the list of shrines, or
    /// the plan of the wizard.
    pub fn shown(&self) -> Option<&Guide> {
        match self.shrines {
            true => self.shrine_list.as_ref(),
            false => self.guide.as_ref(),
        }
    }

    /// What is shown, as text for the clipboard: all of it, or only what
    /// the player has to do, under the name of the character. `None` when
    /// nothing is shown. The front end that copies it calls
    /// [`Self::note_copied`].
    pub fn copy_text(&self, all: bool) -> Option<String> {
        let name = self.character().unwrap_or_default();
        if self.items {
            return None;
        }
        let text = if self.wizard {
            let guide = self.shown()?;
            let lines = guide
                .lines
                .iter()
                .filter(|line| all || line.kind == LineKind::Turn)
                .map(|line| line.text.as_str());
            match all {
                true => lines.collect::<Vec<_>>().join("\n"),
                false => std::iter::once(name).chain(lines).collect::<Vec<_>>().join("\n"),
            }
        } else {
            let proposal = self.proposal.as_ref()?;
            match all {
                true => proposal.text(),
                false => format!("{name}\n{}", proposal.tasks()),
            }
        };
        Some(text)
    }

    /// Notes for the status line that the tasks, or all, were copied.
    pub fn note_copied(&mut self, all: bool) {
        self.copied = Some(match all {
            true => "Copied all of it to the clipboard.",
            false => "Copied the tasks to the clipboard.",
        });
    }

    /// The names the menu of a pick field offers.
    pub fn choices(&self, field: &Field) -> Vec<String> {
        match field.kind {
            Kind::Pick(List::Skills) => {
                let who = self.planned_for();
                let mut known = self.skill_names.borrow_mut();
                if known.as_ref().is_none_or(|(of, _)| *of != who) {
                    let names = self
                        .paths
                        .as_ref()
                        .and_then(|paths| guide::skill_names(paths, who.as_deref()).ok())
                        .unwrap_or_default();
                    *known = Some((who, names));
                }
                known.as_ref().map(|(_, names)| names.clone()).unwrap_or_default()
            }
            Kind::Pick(List::Forms) => {
                let who = self.planned_for();
                let mut known = self.form_names.borrow_mut();
                if known.as_ref().is_none_or(|(of, _)| *of != who) {
                    let names = self
                        .paths
                        .as_ref()
                        .and_then(|paths| guide::form_names(paths, who.as_deref()).ok())
                        .unwrap_or_default();
                    *known = Some((who, names));
                }
                known.as_ref().map(|(_, names)| names.clone()).unwrap_or_default()
            }
            Kind::Pick(List::Attacks) => {
                let who = self.planned_for();
                let mut known = self.attack_names.borrow_mut();
                if known.as_ref().is_none_or(|(of, _)| *of != who) {
                    let names = self
                        .paths
                        .as_ref()
                        .and_then(|paths| guide::attack_names(paths, who.as_deref()).ok())
                        .unwrap_or_default();
                    *known = Some((who, names));
                }
                known.as_ref().map(|(_, names)| names.clone()).unwrap_or_default()
            }
            Kind::Pick(List::Items) => {
                let mut known = self.item_names.borrow_mut();
                if known.is_none() {
                    *known = Some(
                        self.paths
                            .as_ref()
                            .and_then(|paths| guide::item_names(paths).ok())
                            .unwrap_or_default(),
                    );
                }
                // The ticked names first, then what fits the typed text;
                // no more than a screen can hold a search for.
                let picked = self.form.picked(field.id);
                let ticked = |name: &String| picked.iter().any(|have| have.eq_ignore_ascii_case(name));
                let wanted = self.menu_filter.to_lowercase();
                // With items remembered in the item database, only those.
                let plain = |name: &str| name.trim_start_matches(crate::wizard::OWNED).to_lowercase();
                let remembered: Vec<String> = self
                    .form
                    .shop
                    .remembered
                    .iter()
                    .map(|name| name.replace(',', "").to_lowercase())
                    .collect();
                let all: Vec<String> = known
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .filter(|name| remembered.is_empty() || remembered.contains(&plain(name)) || ticked(name))
                    .cloned()
                    .collect();
                let mut names: Vec<String> = all.iter().filter(|name| ticked(name)).cloned().collect();
                names.extend(
                    all.iter()
                        .filter(|name| !ticked(name) && name.to_lowercase().contains(&wanted))
                        .take(MENU_ITEMS)
                        .cloned(),
                );
                names
            }
            Kind::Pick(List::Mules) => self
                .characters
                .iter()
                .filter(|name| Some(name.as_str()) != self.character())
                .cloned()
                .collect(),
            Kind::Pick(list) => list.names(),
            _ => Vec::new(),
        }
    }

    /// True once, when auto mode has found a better outfit: the front end
    /// that asks makes the sound.
    pub fn take_beep(&mut self) -> bool {
        std::mem::take(&mut self.beep)
    }

    /// Keeps the form of the chosen character for the next start.
    pub fn remember(&mut self) {
        let Some(name) = self.character().map(str::to_string) else {
            return;
        };
        if self.settings.characters.get(&name) == Some(&self.form) {
            return;
        }
        self.settings.characters.insert(name, self.form.clone());
        if !self.settings_usable {
            return;
        }
        if let Some(file) = self.env.characters_file()
            && let Err(error) = self.settings.save(&file)
        {
            self.message = Some(error.to_string());
        }
    }

    /// For whom the wizard plans: the chosen character.
    fn planned_for(&self) -> Option<String> {
        self.character().map(str::to_string)
    }

    /// Makes the plan of the build from the answers of the form: for the
    /// chosen character. The answers are kept.
    pub fn plan(&mut self) {
        self.message = None;
        self.copied = None;
        self.loading = None;
        let Some(paths) = self.paths.clone() else {
            self.message = Some("no game to read the skills from".to_string());
            return;
        };
        // A list is made anew; the plan before stays until the next is there.
        if self.shrines {
            self.shrine_list = None;
        }
        if self.duplicates {
            self.load("Reading the duplicates", move || {
                Loaded::Duplicates(copies::run(&paths))
            });
            return;
        }
        if self.locked {
            self.load("Reading the locked places", move || {
                Loaded::Locked(locked::run(&paths))
            });
            return;
        }
        let name = self.planned_for();
        if self.quests {
            let Some(name) = name else {
                self.message = Some("choose the character whose quests to list".to_string());
                return;
            };
            let Journal { difficulty, all } = self.form.journal.clone();
            self.load("Reading the quests", move || {
                Loaded::Quests(
                    quests::difficulty(&difficulty)
                        .and_then(|difficulty| quests::run(&paths, &name, difficulty, all)),
                )
            });
            return;
        }
        if self.shrines {
            let Some(name) = name else {
                self.message = Some("choose the character whose shrines to list".to_string());
                return;
            };
            self.shrine_map = None;
            self.shrine_areas.clear();
            self.load("Reading the shrines", move || {
                Loaded::Shrines(shrines::read(&paths, &name))
            });
            return;
        }
        let Some(name) = name else {
            self.message = Some("no character to plan for; create one in the game first".to_string());
            return;
        };
        let answers = self.form.build.clone();
        self.load("Making the plan", move || {
            let guide = guide::run(&paths, &answers, &name);
            Loaded::Plan(guide, Box::new(answers), name)
        });
    }

    /// True when the answers, or for whom they are, changed since the plan
    /// that is shown was made.
    pub fn plan_changed(&self) -> bool {
        self.planned.as_ref().is_some_and(|(answers, name)| {
            let same = Questions {
                planned: answers.planned,
                ..self.form.build.clone()
            };
            same != *answers || *name != self.planned_for()
        })
    }

    /// Starts the search for the chosen character with the form as it is.
    pub fn search(&mut self) {
        if self.job.is_some() {
            return;
        }
        self.message = None;
        self.copied = None;
        let (Some(paths), Some(name)) = (self.paths.clone(), self.character().map(str::to_string)) else {
            self.message = Some("no character to equip".to_string());
            return;
        };
        let options = match self.form.options(&name) {
            Ok(options) => options,
            Err(error) => {
                self.message = Some(error.to_string());
                return;
            }
        };
        self.remember();
        // The item database is no option of the search.
        self.searched = Form {
            auto: false,
            shop: Shop::default(),
            journal: Journal::default(),
            ..self.form.clone()
        };
        self.searched_at = paths.saves_changed_at();
        self.saves_changed = false;
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, result) = mpsc::channel();
        let flag = Arc::clone(&stop);
        let spawned = std::thread::Builder::new()
            .name("gdr-search".to_string())
            .spawn(move || {
                // Nobody listens when the front end is gone by then.
                let _ = sender.send(report::propose(&paths, &options, Some(&flag)));
            });
        match spawned {
            Ok(_) => {
                self.job = Some(Job {
                    result,
                    stop,
                    started: Instant::now(),
                });
            }
            Err(error) => self.message = Some(format!("cannot start the search: {error}")),
        }
    }

    /// How long the running search has been at it; `None` when none runs.
    pub fn searching(&self) -> Option<Duration> {
        self.job.as_ref().map(|job| job.started.elapsed())
    }

    /// Ends the running search early: its best set so far becomes the proposal.
    pub fn stop(&self) {
        if let Some(job) = &self.job {
            job.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Takes in what happened in the background: a finished search, and
    /// now and then whether the savegames changed. True when something
    /// changed that a front end shows.
    pub fn poll(&mut self) -> bool {
        // A field the player changed is no longer one that was read. What
        // changed in the form is kept at once, not only on leaving.
        self.form.build.forget_changed();
        self.remember();
        let mut changed = false;
        let finished = match &self.job {
            Some(job) => match job.result.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    Some(Err(Error::Input("the search ended without a result".to_string())))
                }
            },
            None => None,
        };
        if let Some(result) = finished {
            self.took = self.job.take().map(|job| job.started.elapsed());
            let automatic = std::mem::take(&mut self.auto_search);
            match result {
                Ok(proposal) => self.show(proposal, automatic),
                Err(error) => self.message = Some(error.to_string()),
            }
            changed = true;
        }
        let loaded = match &self.loading {
            Some(loading) => match loading.result.try_recv() {
                Ok(loaded) => Some(Ok(loaded)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err(())),
            },
            None => None,
        };
        if let Some(loaded) = loaded {
            self.loading = None;
            match loaded {
                Ok(loaded) => self.take(loaded),
                Err(()) => self.message = Some("the reading ended without a result".to_string()),
            }
            changed = true;
        }
        let read = match &self.reading {
            Some(reading) => match reading.result.try_recv() {
                Ok(read) => Some(Some(read)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(None),
            },
            None => None,
        };
        if let Some(read) = read {
            let only = self
                .reading
                .take()
                .map(|reading| reading.only)
                .unwrap_or_default();
            if let Some((read, name, before)) = read {
                self.take_build(read, &name, &before, &only);
            }
            changed = true;
        }
        if self.last_check.elapsed() >= SAVE_CHECK {
            changed |= self.check_saves();
        }
        changed
    }

    /// Takes the proposal of a finished search in; `automatic` says that
    /// auto mode started that search.
    pub fn show(&mut self, proposal: Proposal, automatic: bool) {
        // The scores to beat hold for the form they were searched with.
        let mark = self.mark.take().filter(|(form, _)| *form == self.searched);
        let better = mark.as_ref().is_none_or(|(_, best)| proposal.better_than(best));
        // A better outfit: something to change, not what was shown
        // already, and better than every proposal before it. A search that
        // ends unproven gives another set of the same worth, or a worse
        // one, from run to run; that is no news.
        let shown = self.proposal.as_ref();
        let new = proposal.changes() > 0 && !shown.is_some_and(|shown| shown.same_outfit(&proposal));
        self.beep = automatic && new && better;
        // A proven proposal is the best there is now, also when it is
        // worse than one before: something was sold or put away.
        self.mark = Some(match mark {
            Some(mark) if !better && !proposal.proven => mark,
            _ => (self.searched.clone(), proposal.scores.clone()),
        });
        self.proposal = Some(proposal);
    }

    /// Looks whether the savegames were written since the last search read
    /// them. True when that is news.
    pub fn check_saves(&mut self) -> bool {
        self.last_check = Instant::now();
        if self.search_when_saves_changed() {
            return true;
        }
        let (Some(paths), Some(read)) = (&self.paths, self.searched_at) else {
            return false;
        };
        let newer = paths.saves_changed_at().is_some_and(|now| now > read);
        let news = newer && !self.saves_changed;
        self.saves_changed = newer;
        news
    }

    /// Auto mode: starts a search when the savegames were written since
    /// they were last read and no search runs. True when one started.
    fn search_when_saves_changed(&mut self) -> bool {
        if !self.form.auto || self.job.is_some() {
            return false;
        }
        let Some(read) = self.searched_at.into_iter().chain(self.opened_at).max() else {
            return false;
        };
        let newer = self
            .paths
            .as_ref()
            .and_then(GamePaths::saves_changed_at)
            .is_some_and(|now| now > read);
        if !newer {
            return false;
        }
        self.search();
        // A form that makes no sense must not be tried again and again.
        self.opened_at = self.paths.as_ref().and_then(GamePaths::saves_changed_at);
        self.auto_search = self.job.is_some();
        self.auto_search
    }

    /// The slots the form locks; names it does not know are left out.
    pub fn locked(&self) -> Vec<Slot> {
        self.form
            .lock
            .split(',')
            .filter_map(|name| Slot::parse(name.trim()))
            .collect()
    }

    /// Locks `slot`, or frees it when it is locked.
    pub fn toggle_lock(&mut self, slot: Slot) {
        let mut locked = self.locked();
        match locked.iter().position(|s| *s == slot) {
            Some(index) => {
                locked.remove(index);
            }
            None => locked.push(slot),
        }
        let names: Vec<&str> = locked.iter().map(|s| s.name()).collect();
        self.form.lock = names.join(",");
    }

    /// Rules out an item: no later search chooses it.
    pub fn rule_out(&mut self, name: &str, key: &ItemKey) {
        if !self.form.ruled_out.iter().any(|r| r.key == *key) {
            self.form.ruled_out.push(RuledOut {
                name: name.to_string(),
                key: key.clone(),
            });
        }
    }

    /// Takes the ruled-out item with that number off the list again.
    pub fn restore(&mut self, index: usize) {
        if index < self.form.ruled_out.len() {
            self.form.ruled_out.remove(index);
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
        self.remember();
    }
}
