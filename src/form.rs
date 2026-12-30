//! The options of a run as text, the way they are typed: on the command
//! line and in the forms of the window and the terminal front end. One
//! place turns them into what the search is asked to do.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::damage::{DamageType, Profile, parse_types};
use crate::item::Slot;
use crate::optimize::{Mode, WeaponSetup, parse_slots};
use crate::pool::Mules;
use crate::report::{DEFAULT_TIME_LIMIT, Options, default_threads};
use crate::resist::{Difficulty, Prefer, ResistGoal, Resistance, parse_base, parse_list};
use crate::save::ItemKey;
use crate::wizard::{self, Questions};
use crate::{Error, Result};

/// An item that must not be chosen, with the name it is listed under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuledOut {
    pub name: String,
    pub key: ItemKey,
}

/// Every option of a run. An empty text means "not given".
/// Percent of the second goal that may be given up for resistance.
pub const DEFAULT_SACRIFICE: f32 = 5.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Form {
    /// `damage`, `skills` or `tank`.
    pub mode: String,
    /// The damage types, e.g. `fire,burn`; empty takes those of the profile.
    pub damage: String,
    /// A profile file; empty takes the built-in profile.
    pub profile: String,
    /// `normal`, `elite` or `ultimate`.
    pub difficulty: String,
    /// `capped` or `balanced`: what comes first among the resistances.
    pub resist_goal: String,
    /// Resistances from skills and devotions, e.g. `fire=20,cold=15`.
    pub base_resist: String,
    /// Points above the cap that still count.
    pub overcap: String,
    /// Percent of the second goal that may be given up for resistance.
    pub sacrifice: String,
    /// The value that is enough for every counted resistance; empty is the cap.
    pub target: String,
    /// The resistances that count; empty is the nine damage resistances.
    pub resistances: String,
    /// The weapon setup; empty keeps what the character holds.
    pub weapons: String,
    /// The mode for the second weapon set; empty leaves that set alone.
    pub second_set: String,
    /// The weapon setup of the second set; empty keeps what it holds.
    pub second_weapons: String,
    /// The other characters whose worn items may be taken.
    pub mules: String,
    /// What every other character wears may be taken.
    pub mules_all: bool,
    /// Slots that keep their item, e.g. `ring1,relic`.
    pub lock: String,
    pub replace_components: bool,
    pub respec: bool,
    /// Seconds the search may take.
    pub time_limit: String,
    /// Threads the search uses; empty takes half the cores.
    pub threads: String,
    /// Front ends only: search by itself when the savegames change, and
    /// beep when that brings a better outfit.
    pub auto: bool,
    /// Items that must not be chosen.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ruled_out: Vec<RuledOut>,
    /// The answers to the build wizard's questions.
    pub build: Questions,
    /// The filters of the item database and what was remembered there.
    pub shop: Shop,
    /// Which quests the list of quests shows.
    pub journal: Journal,
}

/// Which quests the list of quests shows.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Journal {
    /// `normal`, `elite` or `ultimate`; empty: the highest difficulty the
    /// character has quests on.
    pub difficulty: String,
    /// Every quest with its state, not only what is open.
    pub all: bool,
}

/// What the item database is asked for, as it is typed, and the items
/// and sets remembered for the character.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shop {
    /// A line of words, see [`crate::itemdb::Filter::parse`].
    pub query: String,
    /// The kind of item, or `set`; empty: any.
    pub kind: String,
    /// `epic` or `legendary`; empty: both.
    pub rarity: String,
    /// The highest level to wear it; empty: the level of the character,
    /// `0`: the level does not count.
    pub level: String,
    /// Only what the savegames hold.
    pub owned: bool,
    /// The features an item must have, with commas between them.
    pub features: String,
    /// `name`, `level` or `feature`.
    pub sort: String,
    /// The names of the remembered items and sets.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remembered: Vec<String>,
}

impl Shop {
    /// What the fixed filters and the line of words ask for together.
    /// `level` is the level of the character: it counts when neither the
    /// field nor the line of words names one.
    pub fn filter(&self, level: Option<u32>) -> Result<crate::itemdb::Filter> {
        use crate::itemdb::{Feature, Filter, Sort};
        let words = Filter::parse(&self.query)?;
        let level = match given(&self.level) {
            Some(text) => Some(number::<u32>("level", text)?).filter(|level| *level > 0),
            None if words.level.is_none() => level,
            None => None,
        };
        let fixed = Filter {
            kinds: given(&self.kind).map(str::to_string).into_iter().collect(),
            rarity: match given(&self.rarity) {
                Some("epic") => Some(crate::item::Rarity::Epic),
                Some("legendary") => Some(crate::item::Rarity::Legendary),
                _ => None,
            },
            level,
            owned: self.owned,
            features: self
                .features
                .split(',')
                .filter_map(|name| given(name))
                .map(|name| {
                    Feature::parse(name).ok_or_else(|| Error::Input(format!("unknown feature {name}")))
                })
                .collect::<Result<_>>()?,
            sort: Sort::parse(&self.sort)?,
            ..Filter::default()
        };
        Ok(fixed.and(words))
    }
}

impl Default for Form {
    fn default() -> Self {
        Self {
            mode: "damage".to_string(),
            damage: String::new(),
            profile: String::new(),
            difficulty: "ultimate".to_string(),
            resist_goal: Prefer::default().name().to_string(),
            base_resist: String::new(),
            overcap: "0".to_string(),
            sacrifice: DEFAULT_SACRIFICE.to_string(),
            target: String::new(),
            resistances: String::new(),
            weapons: String::new(),
            second_set: String::new(),
            second_weapons: String::new(),
            mules: String::new(),
            mules_all: false,
            lock: String::new(),
            replace_components: false,
            respec: false,
            time_limit: DEFAULT_TIME_LIMIT.as_secs().to_string(),
            threads: String::new(),
            auto: false,
            ruled_out: Vec::new(),
            build: Questions::default(),
            shop: Shop::default(),
            journal: Journal::default(),
        }
    }
}

/// The text when something is in it.
fn given(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty()).then_some(text)
}

fn number<T: std::str::FromStr>(what: &str, text: &str) -> Result<T> {
    text.trim()
        .parse()
        .map_err(|_| Error::Input(format!("{what}: {text} is not a number")))
}

const ITEM_KINDS: &[(&str, &str)] = &[
    ("", "any"),
    ("head", "head"),
    ("shoulders", "shoulders"),
    ("chest", "chest"),
    ("hands", "hands"),
    ("waist", "waist"),
    ("legs", "legs"),
    ("feet", "feet"),
    ("amulet", "amulet"),
    ("ring", "ring"),
    ("medal", "medal"),
    ("relic", "relic"),
    ("one-hand", "one-handed weapon"),
    ("two-hand", "two-handed weapon"),
    ("ranged-one-hand", "one-handed ranged weapon"),
    ("ranged-two-hand", "two-handed ranged weapon"),
    ("shield", "shield"),
    ("off-hand", "caster off-hand"),
    ("set", "set"),
];
const RARITIES: &[(&str, &str)] = &[
    ("", "epic and legendary"),
    ("epic", "epic"),
    ("legendary", "legendary"),
];
const ORDERS: &[(&str, &str)] = &[
    ("", "by name"),
    ("level", "by level"),
    ("feature", "by the first feature"),
];

const PLAYED: &[(&str, &str)] = &[
    ("", "the highest one played"),
    ("normal", "normal"),
    ("elite", "elite"),
    ("ultimate", "ultimate"),
];

/// The options of the list of quests.
pub const QUEST_FIELDS: [Field; 2] = [
    Field {
        id: FieldId::QuestDifficulty,
        label: "Difficulty",
        hint: "the difficulty whose quests are listed; read again after a change",
        kind: Kind::Choice(PLAYED),
    },
    Field {
        id: FieldId::QuestAll,
        label: "Show all",
        hint: "every quest with its state, the bounties too; read again after a change",
        kind: Kind::Flag,
    },
];

/// The filters of the item database, in the order they are shown.
pub const SHOP_FIELDS: [Field; 7] = [
    Field {
        id: FieldId::ShopQuery,
        label: "Search",
        hint: "words: a part of the name, ring, fire, pets, level<50, owned, set, sort:level",
        kind: Kind::Text,
    },
    Field {
        id: FieldId::ShopKind,
        label: "Kind",
        hint: "the kind of item, or a set",
        kind: Kind::Choice(ITEM_KINDS),
    },
    Field {
        id: FieldId::ShopRarity,
        label: "Rarity",
        hint: "epic, legendary or both",
        kind: Kind::Choice(RARITIES),
    },
    Field {
        id: FieldId::ShopLevel,
        label: "Wearable up to level",
        hint: "the highest level an item may ask for; empty: the character's level, 0: any",
        kind: Kind::Text,
    },
    Field {
        id: FieldId::ShopOwned,
        label: "Only owned",
        hint: "only what a character or the shared stash holds",
        kind: Kind::Flag,
    },
    Field {
        id: FieldId::ShopFeatures,
        label: "Features",
        hint: "what the item must give, every one of them",
        kind: Kind::Pick(List::Features),
    },
    Field {
        id: FieldId::ShopSort,
        label: "Order",
        hint: "by name, by level, or the most of the first feature first",
        kind: Kind::Choice(ORDERS),
    },
];

/// The questions of the build wizard, in the order they are asked.
pub const WIZARD_FIELDS: [Field; 13] = [
    Field {
        id: FieldId::BuildMasteries,
        label: "Masteries",
        hint: "new character only: one or two masteries, e.g. soldier,occultist, or propose",
        kind: Kind::Text,
    },
    Field {
        id: FieldId::BuildSource,
        label: "Main damage source",
        hint: "where most of the damage comes from",
        kind: Kind::Choice(wizard::SOURCES),
    },
    Field {
        id: FieldId::BuildSecondSource,
        label: "Second damage source",
        hint: "what helps the main source, if anything",
        kind: Kind::Choice(wizard::SECOND_SOURCES),
    },
    Field {
        id: FieldId::BuildWeapons,
        label: "Build weapons",
        hint: "what the build holds in its hands",
        kind: Kind::Choice(wizard::BUILD_WEAPONS),
    },
    Field {
        id: FieldId::BuildDamage,
        label: "Main damage type",
        hint: "the damage type the build is about",
        kind: Kind::Choice(wizard::DAMAGE),
    },
    Field {
        id: FieldId::BuildSecondDamage,
        label: "Second damage type",
        hint: "a damage type that comes along, if any",
        kind: Kind::Choice(wizard::SECOND_DAMAGE),
    },
    Field {
        id: FieldId::BuildSurvive,
        label: "Staying alive",
        hint: "the first way of staying alive",
        kind: Kind::Choice(wizard::SURVIVE),
    },
    Field {
        id: FieldId::BuildSecondSurvive,
        label: "Staying alive, second",
        hint: "a second way of staying alive, if any",
        kind: Kind::Choice(wizard::SECOND_SURVIVE),
    },
    Field {
        id: FieldId::BuildStyle,
        label: "Buttons",
        hint: "how many skills the build presses, each with a job of its own",
        kind: Kind::Choice(wizard::BUTTONS),
    },
    Field {
        id: FieldId::BuildFocus,
        label: "Area or single target",
        hint: "what the build is to kill first",
        kind: Kind::Choice(wizard::FOCUS),
    },
    Field {
        id: FieldId::BuildContent,
        label: "Content",
        hint: "farming, or hard content where staying alive counts more",
        kind: Kind::Choice(wizard::CONTENT),
    },
    Field {
        id: FieldId::BuildKeep,
        label: "Skills to keep",
        hint: "skills the plan never takes out, and fills",
        kind: Kind::Pick(List::Skills),
    },
    Field {
        id: FieldId::BuildAround,
        label: "Build around",
        hint: "items or sets the build is made for; * marks what you own; type to search",
        kind: Kind::Pick(List::Items),
    },
];

impl Form {
    /// Sets the options of the gear search that the wizard's answers
    /// decide: the damage types and the weapons.
    pub fn take_build(&mut self) -> Result<()> {
        let answers = self.build.answers()?;
        self.damage = answers.gear_damage().join(",");
        self.weapons = answers.weapons.name().to_string();
        Ok(())
    }

    /// What a run for `character` is asked to do with these options.
    pub fn options(&self, character: &str) -> Result<Options> {
        let mut profile = match given(&self.profile) {
            Some(file) => Profile::load(Path::new(file))?,
            None => Profile::default(),
        };
        if let Some(types) = given(&self.damage) {
            profile.damage_types = parse_types(types)?;
        }
        let overcap: f32 = match given(&self.overcap) {
            Some(text) => number("overcap", text)?,
            None => 0.0,
        };
        if overcap < 0.0 {
            return Err(Error::Input("--overcap cannot be negative".to_string()));
        }
        let sacrifice: f32 = match given(&self.sacrifice) {
            Some(text) => number("sacrifice", text)?,
            None => DEFAULT_SACRIFICE,
        };
        if !(0.0..=100.0).contains(&sacrifice) {
            return Err(Error::Input("--sacrifice is a share from 0 to 100".to_string()));
        }
        let mut resist = ResistGoal {
            sacrifice: Some(sacrifice),
            prefer: Prefer::parse(&self.resist_goal)?,
            difficulty: Difficulty::parse(&self.difficulty)?,
            overcap,
            target: given(&self.target)
                .map(|text| number("target", text))
                .transpose()?,
            ..ResistGoal::default()
        };
        if let Some(base) = given(&self.base_resist) {
            resist.base = parse_base(base)?;
        }
        if let Some(list) = given(&self.resistances) {
            resist.resistances = parse_list(list)?;
        }
        let second_set = given(&self.second_set).map(Mode::parse).transpose()?;
        if given(&self.second_weapons).is_some() && second_set.is_none() {
            return Err(Error::Input(
                "--second-weapons needs --second-set with the mode for the second weapon set".to_string(),
            ));
        }
        let mules = match given(&self.mules) {
            Some(_) if self.mules_all => {
                return Err(Error::Input(
                    "name the mules or take all of them, not both".to_string(),
                ));
            }
            Some(list) => Mules::parse(list)?,
            None if self.mules_all => Mules::All,
            None => Mules::None,
        };
        let seconds: u64 = match given(&self.time_limit) {
            Some(text) => number("time limit", text)?,
            None => DEFAULT_TIME_LIMIT.as_secs(),
        };
        let threads: usize = match given(&self.threads) {
            Some(text) => number("threads", text)?,
            None => default_threads(),
        };
        if threads == 0 {
            return Err(Error::Input("--threads needs at least 1".to_string()));
        }
        Ok(Options {
            character: character.to_string(),
            mode: Mode::parse(&self.mode)?,
            resist,
            damage: profile.goal()?,
            toughness: profile.toughness,
            weapons: given(&self.weapons).map(WeaponSetup::parse).transpose()?,
            locked: given(&self.lock)
                .map(parse_slots)
                .transpose()?
                .unwrap_or_default(),
            mules,
            excluded: self.ruled_out.iter().map(|r| r.key.clone()).collect(),
            replace_components: self.replace_components,
            respec: self.respec,
            plan: match self.build.planned {
                true => Some(crate::plan::attribute_shares(&self.build.answers()?)),
                false => None,
            },
            second_set,
            second_weapons: given(&self.second_weapons).map(WeaponSetup::parse).transpose()?,
            time_limit: Duration::from_secs(seconds),
            threads,
        })
    }
}

/// The fields of the form, for the front ends to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldId {
    Mode,
    Damage,
    Profile,
    Difficulty,
    BaseResist,
    Overcap,
    Sacrifice,
    Target,
    Resistances,
    Weapons,
    SecondSet,
    SecondWeapons,
    Mules,
    MulesAll,
    Lock,
    ReplaceComponents,
    Respec,
    TimeLimit,
    Threads,
    Auto,
    ResistGoal,
    BuildMasteries,
    BuildSource,
    BuildSecondSource,
    BuildWeapons,
    BuildDamage,
    BuildSecondDamage,
    BuildSurvive,
    BuildSecondSurvive,
    BuildStyle,
    BuildFocus,
    BuildContent,
    BuildKeep,
    BuildAround,
    ShopQuery,
    ShopKind,
    ShopRarity,
    ShopLevel,
    ShopOwned,
    ShopFeatures,
    ShopSort,
    QuestDifficulty,
    QuestAll,
}

/// How a field is filled in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Free text.
    Text,
    /// One of these values, each with the words it is shown as.
    Choice(&'static [(&'static str, &'static str)]),
    /// On or off.
    Flag,
    /// Any number of the names of a known list, kept as text with commas
    /// between them; the front ends offer the names in a menu.
    Pick(List),
}

/// A list of names a field picks from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    DamageTypes,
    Resistances,
    Slots,
    /// The other characters; only the session knows them.
    Mules,
    /// The skills of the masteries a plan can take; only the session
    /// knows them.
    Skills,
    /// The items and sets a build can be made around; only the session
    /// knows them.
    Items,
    /// What an item of the item database can give.
    Features,
}

impl List {
    /// The names of the list, as far as they are the same for everybody.
    pub fn names(self) -> Vec<String> {
        match self {
            Self::DamageTypes => ["elemental"]
                .into_iter()
                .chain(DamageType::ALL.iter().map(|kind| kind.name()))
                .map(str::to_string)
                .collect(),
            Self::Resistances => Resistance::ALL.iter().map(|r| r.name().to_string()).collect(),
            Self::Slots => Slot::ALL.iter().map(|slot| slot.name().to_string()).collect(),
            Self::Features => crate::itemdb::Feature::all()
                .into_iter()
                .map(|feature| feature.name())
                .collect(),
            Self::Mules | Self::Skills | Self::Items => Vec::new(),
        }
    }
}

/// One field of the form as the front ends show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub id: FieldId,
    pub label: &'static str,
    /// What to type, in a few words.
    pub hint: &'static str,
    pub kind: Kind,
}

const MODES: &[(&str, &str)] = &[("damage", "damage"), ("skills", "skills"), ("tank", "tank")];
const DIFFICULTIES: &[(&str, &str)] = &[("normal", "normal"), ("elite", "elite"), ("ultimate", "ultimate")];
const SETUPS: &[(&str, &str)] = &[
    ("", "as held"),
    ("shield", "shield"),
    ("offhand", "offhand"),
    ("two-hand", "two-hand"),
    ("dual", "dual"),
];
const SECOND_MODES: &[(&str, &str)] = &[
    ("", "off"),
    ("damage", "damage"),
    ("skills", "skills"),
    ("tank", "tank"),
];

/// Every field, in the order the front ends show them.
const RESIST_GOALS: &[(&str, &str)] = &[("capped", "prefer more capped"), ("balanced", "balanced")];

pub const FIELDS: [Field; 21] = [
    Field {
        id: FieldId::Mode,
        label: "Mode",
        hint: "what comes after the resistances",
        kind: Kind::Choice(MODES),
    },
    Field {
        id: FieldId::Damage,
        label: "Damage types",
        hint: "the damage types of the build; none: those of the profile",
        kind: Kind::Pick(List::DamageTypes),
    },
    Field {
        id: FieldId::ResistGoal,
        label: "Resistance goal",
        hint: "as many resistances at the cap as possible, or as few points missing in total",
        kind: Kind::Choice(RESIST_GOALS),
    },
    Field {
        id: FieldId::Difficulty,
        label: "Difficulty",
        hint: "the resistance penalty that applies",
        kind: Kind::Choice(DIFFICULTIES),
    },
    Field {
        id: FieldId::Target,
        label: "Target",
        hint: "value that is enough for every resistance, e.g. 70; empty: the cap",
        kind: Kind::Text,
    },
    Field {
        id: FieldId::Overcap,
        label: "Overcap",
        hint: "points above the cap that still count",
        kind: Kind::Text,
    },
    Field {
        id: FieldId::Sacrifice,
        label: "Sacrifice",
        hint: "percent of today's damage that may go for more resistance",
        kind: Kind::Text,
    },
    Field {
        id: FieldId::BaseResist,
        label: "Base resistances",
        hint: "from skills and devotions, e.g. fire=20,cold=15",
        kind: Kind::Text,
    },
    Field {
        id: FieldId::Resistances,
        label: "Counted resistances",
        hint: "the resistances that count; none: the nine damage resistances",
        kind: Kind::Pick(List::Resistances),
    },
    Field {
        id: FieldId::Weapons,
        label: "Weapons",
        hint: "the weapon setup of the set in hand",
        kind: Kind::Choice(SETUPS),
    },
    Field {
        id: FieldId::SecondSet,
        label: "Second set",
        hint: "also propose the other weapon set, by this mode",
        kind: Kind::Choice(SECOND_MODES),
    },
    Field {
        id: FieldId::SecondWeapons,
        label: "Second weapons",
        hint: "the weapon setup of the second set",
        kind: Kind::Choice(SETUPS),
    },
    Field {
        id: FieldId::Mules,
        label: "Mules",
        hint: "other characters whose worn items may be taken",
        kind: Kind::Pick(List::Mules),
    },
    Field {
        id: FieldId::MulesAll,
        label: "All mules",
        hint: "what every other character wears may be taken",
        kind: Kind::Flag,
    },
    Field {
        id: FieldId::Lock,
        label: "Locked slots",
        hint: "slots that keep their item",
        kind: Kind::Pick(List::Slots),
    },
    Field {
        id: FieldId::ReplaceComponents,
        label: "Replace components",
        hint: "a loose component may replace an inserted one; the old one is lost",
        kind: Kind::Flag,
    },
    Field {
        id: FieldId::Respec,
        label: "Respec",
        hint: "the set may ask for attribute points to be moved",
        kind: Kind::Flag,
    },
    Field {
        id: FieldId::TimeLimit,
        label: "Time limit",
        hint: "seconds the search may take",
        kind: Kind::Text,
    },
    Field {
        id: FieldId::Threads,
        label: "Threads",
        hint: "cores the search uses; empty takes half of them",
        kind: Kind::Text,
    },
    Field {
        id: FieldId::Auto,
        label: "Auto mode",
        hint: "search when the savegames change, and beep at a better outfit",
        kind: Kind::Flag,
    },
    Field {
        id: FieldId::Profile,
        label: "Profile file",
        hint: "a file with damage types and weights; empty: built in",
        kind: Kind::Text,
    },
];

impl Form {
    /// The text of a field; a flag has none.
    pub fn text(&self, id: FieldId) -> &str {
        match id {
            FieldId::Mode => &self.mode,
            FieldId::Damage => &self.damage,
            FieldId::Profile => &self.profile,
            FieldId::Difficulty => &self.difficulty,
            FieldId::ResistGoal => &self.resist_goal,
            FieldId::BaseResist => &self.base_resist,
            FieldId::Overcap => &self.overcap,
            FieldId::Sacrifice => &self.sacrifice,
            FieldId::BuildMasteries => &self.build.masteries,
            FieldId::BuildSource => &self.build.source,
            FieldId::BuildSecondSource => &self.build.second_source,
            FieldId::BuildWeapons => &self.build.weapons,
            FieldId::BuildDamage => &self.build.damage,
            FieldId::BuildSecondDamage => &self.build.second_damage,
            FieldId::BuildSurvive => &self.build.survive,
            FieldId::BuildSecondSurvive => &self.build.second_survive,
            FieldId::BuildStyle => &self.build.buttons,
            FieldId::BuildFocus => &self.build.focus,
            FieldId::BuildContent => &self.build.content,
            FieldId::BuildKeep => &self.build.keep,
            FieldId::BuildAround => &self.build.around,
            FieldId::ShopQuery => &self.shop.query,
            FieldId::ShopKind => &self.shop.kind,
            FieldId::ShopRarity => &self.shop.rarity,
            FieldId::ShopLevel => &self.shop.level,
            FieldId::ShopFeatures => &self.shop.features,
            FieldId::ShopSort => &self.shop.sort,
            FieldId::QuestDifficulty => &self.journal.difficulty,
            FieldId::Target => &self.target,
            FieldId::Resistances => &self.resistances,
            FieldId::Weapons => &self.weapons,
            FieldId::SecondSet => &self.second_set,
            FieldId::SecondWeapons => &self.second_weapons,
            FieldId::Mules => &self.mules,
            FieldId::Lock => &self.lock,
            FieldId::TimeLimit => &self.time_limit,
            FieldId::Threads => &self.threads,
            FieldId::MulesAll
            | FieldId::ReplaceComponents
            | FieldId::Respec
            | FieldId::Auto
            | FieldId::ShopOwned
            | FieldId::QuestAll => "",
        }
    }

    /// The text of a field, to write into; a flag has none.
    pub fn text_mut(&mut self, id: FieldId) -> Option<&mut String> {
        Some(match id {
            FieldId::Mode => &mut self.mode,
            FieldId::Damage => &mut self.damage,
            FieldId::Profile => &mut self.profile,
            FieldId::Difficulty => &mut self.difficulty,
            FieldId::ResistGoal => &mut self.resist_goal,
            FieldId::BaseResist => &mut self.base_resist,
            FieldId::Overcap => &mut self.overcap,
            FieldId::Sacrifice => &mut self.sacrifice,
            FieldId::BuildMasteries => &mut self.build.masteries,
            FieldId::BuildSource => &mut self.build.source,
            FieldId::BuildSecondSource => &mut self.build.second_source,
            FieldId::BuildWeapons => &mut self.build.weapons,
            FieldId::BuildDamage => &mut self.build.damage,
            FieldId::BuildSecondDamage => &mut self.build.second_damage,
            FieldId::BuildSurvive => &mut self.build.survive,
            FieldId::BuildSecondSurvive => &mut self.build.second_survive,
            FieldId::BuildStyle => &mut self.build.buttons,
            FieldId::BuildFocus => &mut self.build.focus,
            FieldId::BuildContent => &mut self.build.content,
            FieldId::BuildKeep => &mut self.build.keep,
            FieldId::BuildAround => &mut self.build.around,
            FieldId::ShopQuery => &mut self.shop.query,
            FieldId::ShopKind => &mut self.shop.kind,
            FieldId::ShopRarity => &mut self.shop.rarity,
            FieldId::ShopLevel => &mut self.shop.level,
            FieldId::ShopFeatures => &mut self.shop.features,
            FieldId::ShopSort => &mut self.shop.sort,
            FieldId::QuestDifficulty => &mut self.journal.difficulty,
            FieldId::Target => &mut self.target,
            FieldId::Resistances => &mut self.resistances,
            FieldId::Weapons => &mut self.weapons,
            FieldId::SecondSet => &mut self.second_set,
            FieldId::SecondWeapons => &mut self.second_weapons,
            FieldId::Mules => &mut self.mules,
            FieldId::Lock => &mut self.lock,
            FieldId::TimeLimit => &mut self.time_limit,
            FieldId::Threads => &mut self.threads,
            FieldId::MulesAll
            | FieldId::ReplaceComponents
            | FieldId::Respec
            | FieldId::Auto
            | FieldId::ShopOwned
            | FieldId::QuestAll => return None,
        })
    }

    /// A flag of the form, to switch; a text field has none.
    pub fn flag_mut(&mut self, id: FieldId) -> Option<&mut bool> {
        match id {
            FieldId::MulesAll => Some(&mut self.mules_all),
            FieldId::ReplaceComponents => Some(&mut self.replace_components),
            FieldId::Respec => Some(&mut self.respec),
            FieldId::Auto => Some(&mut self.auto),
            FieldId::ShopOwned => Some(&mut self.shop.owned),
            FieldId::QuestAll => Some(&mut self.journal.all),
            _ => None,
        }
    }

    /// Whether a flag is on; false for a text field.
    pub fn flag(&self, id: FieldId) -> bool {
        match id {
            FieldId::MulesAll => self.mules_all,
            FieldId::ReplaceComponents => self.replace_components,
            FieldId::Respec => self.respec,
            FieldId::Auto => self.auto,
            FieldId::ShopOwned => self.shop.owned,
            FieldId::QuestAll => self.journal.all,
            _ => false,
        }
    }

    /// The names a pick field holds.
    pub fn picked(&self, id: FieldId) -> Vec<String> {
        self.text(id)
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// Adds a name to a pick field, or takes it off when it is there.
    pub fn toggle(&mut self, id: FieldId, name: &str) {
        let mut picked = self.picked(id);
        match picked.iter().position(|have| have.eq_ignore_ascii_case(name)) {
            Some(at) => {
                picked.remove(at);
            }
            None => picked.push(name.to_string()),
        }
        if let Some(text) = self.text_mut(id) {
            *text = picked.join(",");
        }
    }

    /// The words a field shows for what it holds: the label of a choice,
    /// `yes` or `no` for a flag, the text itself otherwise.
    pub fn shown(&self, field: &Field) -> String {
        match field.kind {
            Kind::Text => self.text(field.id).to_string(),
            Kind::Pick(_) => self.picked(field.id).join(", "),
            Kind::Flag => if self.flag(field.id) { "yes" } else { "no" }.to_string(),
            Kind::Choice(values) => {
                let now = self.text(field.id).trim();
                values
                    .iter()
                    .find(|(value, _)| value.eq_ignore_ascii_case(now))
                    .map_or(now, |(_, label)| label)
                    .to_string()
            }
        }
    }

    /// Moves a choice to its next value, or the one before; switches a flag.
    pub fn step(&mut self, field: &Field, forward: bool) {
        match field.kind {
            Kind::Text | Kind::Pick(_) => {}
            Kind::Flag => {
                if let Some(flag) = self.flag_mut(field.id) {
                    *flag = !*flag;
                }
            }
            Kind::Choice(values) => {
                let now = self.text(field.id).trim().to_string();
                let at = values
                    .iter()
                    .position(|(value, _)| value.eq_ignore_ascii_case(&now))
                    .unwrap_or(0);
                let next = if forward {
                    (at + 1) % values.len()
                } else {
                    (at + values.len() - 1) % values.len()
                };
                if let (Some(text), Some((value, _))) = (self.text_mut(field.id), values.get(next)) {
                    *text = (*value).to_string();
                }
            }
        }
    }
}
