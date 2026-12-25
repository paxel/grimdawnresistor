//! The options of a run as text, the way they are typed: on the command
//! line and in the forms of the window and the terminal front end. One
//! place turns them into what the search is asked to do.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::damage::{Profile, parse_types};
use crate::optimize::{Mode, WeaponSetup, parse_slots};
use crate::pool::Mules;
use crate::report::{DEFAULT_TIME_LIMIT, Options};
use crate::resist::{Difficulty, ResistGoal, parse_base, parse_list};
use crate::save::ItemKey;
use crate::{Error, Result};

/// An item that must not be chosen, with the name it is listed under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuledOut {
    pub name: String,
    pub key: ItemKey,
}

/// Every option of a run. An empty text means "not given".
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
    /// Resistances from skills and devotions, e.g. `fire=20,cold=15`.
    pub base_resist: String,
    /// Points above the cap that still count.
    pub overcap: String,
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
    /// Items that must not be chosen.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ruled_out: Vec<RuledOut>,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            mode: "damage".to_string(),
            damage: String::new(),
            profile: String::new(),
            difficulty: "ultimate".to_string(),
            base_resist: String::new(),
            overcap: "0".to_string(),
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
            ruled_out: Vec::new(),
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

impl Form {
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
        let mut resist = ResistGoal {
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
            second_set,
            second_weapons: given(&self.second_weapons).map(WeaponSetup::parse).transpose()?,
            time_limit: Duration::from_secs(seconds),
        })
    }
}
