//! The build wizard: questions about a build, and the answers to them.
//!
//! The answers are all a plan is made from: the same answers give the same
//! plan, and a changed answer gives a new one.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::damage::{DamageGoal, DamageType, Weights};
use crate::optimize::WeaponSetup;
use crate::{Error, Result};

/// Where the damage of a build comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Melee,
    Ranged,
    Spells,
    Pets,
}

/// A way of staying alive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Survive {
    /// Armor and shield block.
    Armor,
    /// A large pool of health.
    Life,
    /// Health regeneration.
    Regeneration,
    /// Health taken back from the damage dealt.
    Leech,
    /// Dodged and deflected attacks.
    Dodge,
}

/// What the build is to kill first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// Groups of enemies.
    Area,
    /// One strong enemy.
    Single,
}

/// What the build is played against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Content {
    /// Farming: fights the build wins anyway, the faster the better.
    Farming,
    /// Hard content: Shattered Realm, bosses. Staying alive counts more.
    Hard,
}

/// The values a question takes, each with the words it is shown as.
pub type Choices = &'static [(&'static str, &'static str)];

pub const SOURCES: Choices = &[
    ("melee", "melee"),
    ("ranged", "ranged"),
    ("spells", "spells"),
    ("pets", "pets"),
];
pub const SECOND_SOURCES: Choices = &[
    ("", "none"),
    ("melee", "melee"),
    ("ranged", "ranged"),
    ("spells", "spells"),
    ("pets", "pets"),
];
pub const BUILD_WEAPONS: Choices = &[
    ("two-hand", "two-handed"),
    ("shield", "one-handed and shield"),
    ("dual", "dual wield"),
    ("offhand", "caster off-hand"),
];
pub const SECOND_WEAPONS: Choices = &[
    ("", "none"),
    ("two-hand", "two-handed"),
    ("shield", "one-handed and shield"),
    ("dual", "dual wield"),
    ("offhand", "caster off-hand"),
];
pub const DAMAGE: Choices = &[
    ("physical", "physical"),
    ("pierce", "pierce"),
    ("fire", "fire"),
    ("cold", "cold"),
    ("lightning", "lightning"),
    ("acid", "acid"),
    ("vitality", "vitality"),
    ("aether", "aether"),
    ("chaos", "chaos"),
    ("internal-trauma", "internal trauma"),
    ("bleeding", "bleeding"),
    ("burn", "burn"),
    ("frostburn", "frostburn"),
    ("electrocute", "electrocute"),
    ("poison", "poison"),
    ("vitality-decay", "vitality decay"),
];
pub const SURVIVE: Choices = &[
    ("armor", "armor and block"),
    ("life", "life"),
    ("regeneration", "regeneration"),
    ("leech", "leech"),
    ("dodge", "dodge and deflect"),
];
pub const SECOND_SURVIVE: Choices = &[
    ("", "none"),
    ("armor", "armor and block"),
    ("life", "life"),
    ("regeneration", "regeneration"),
    ("leech", "leech"),
    ("dodge", "dodge and deflect"),
];
pub const BUTTONS: Choices = &[
    ("2", "2"),
    ("3", "3"),
    ("4", "4"),
    ("5", "5"),
    ("6", "6"),
    ("7", "7"),
    ("8", "8"),
];
pub const FOCUS: Choices = &[("area", "area first"), ("single", "single target first")];

pub const CONTENT: Choices = &[("farming", "farming"), ("hard", "hard content")];

/// What marks an item the player owns in the menu of "Build around".
pub const OWNED: &str = "* ";

/// The word for "let the wizard choose" in the question for the masteries.
pub const PROPOSE: &str = "propose";

/// The answers as the player types or picks them, kept with the form
/// of the character.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Questions {
    /// For a character without both masteries: the two masteries, e.g. `soldier,occultist`,
    /// one of them, or `propose`. A character that has masteries keeps them.
    pub masteries: String,
    /// `melee`, `ranged`, `spells` or `pets`.
    pub source: String,
    /// The same, or empty for none.
    pub second_source: String,
    /// `two-hand`, `shield`, `dual` or `offhand`.
    pub weapons: String,
    /// The weapons of the second set, the same; empty when the build
    /// has none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub second_weapons: String,
    /// The form the character fights in, by name; empty when it fights
    /// with its weapons.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub stance: String,
    /// The attack the build holds down, by name; empty when the plan
    /// proposes it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub main_attack: String,
    /// The damage types the build is about, with commas between them:
    /// those the gear search knows, without the pets; `elemental` is
    /// fire, cold and lightning.
    pub damage: String,
    /// The damage types that come along, the same; empty for none.
    pub second_damage: String,
    /// `armor`, `life`, `regeneration`, `leech` or `dodge`.
    pub survive: String,
    /// The same, or empty for none.
    pub second_survive: String,
    /// How many skills the player wants to press, `2` to `8`.
    #[serde(alias = "style")]
    pub buttons: String,
    /// `area` or `single`.
    pub focus: String,
    /// `farming` or `hard`.
    pub content: String,
    /// Skills the plan keeps and fills, by name, separated by commas.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub keep: String,
    /// Items and sets the build is made around, by name, separated by
    /// commas; they take the place of what is worn in their slots.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub around: String,
    /// True once the wizard made a plan from these answers: from then on
    /// the gear search shows attribute moves as deviations from the plan.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub planned: bool,
    /// True once the answers were read from the character: one that is
    /// seen for the first time is read.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub described: bool,
    /// True once the stance was read from the character or looked at:
    /// answers kept from before there was a stance have it read once.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stance_known: bool,
    /// The same for the main attack.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub main_attack_known: bool,
    /// What was read from the character, by the name of the question.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub read: BTreeMap<String, Read>,
}

/// An answer that was read from the character, and what it was read from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Read {
    pub value: String,
    pub reason: String,
}

impl Default for Questions {
    fn default() -> Self {
        Self {
            masteries: PROPOSE.to_string(),
            source: "melee".to_string(),
            second_source: String::new(),
            weapons: "two-hand".to_string(),
            second_weapons: String::new(),
            stance: String::new(),
            main_attack: String::new(),
            damage: "physical".to_string(),
            second_damage: String::new(),
            survive: "armor".to_string(),
            second_survive: String::new(),
            buttons: "5".to_string(),
            focus: "area".to_string(),
            content: "farming".to_string(),
            keep: String::new(),
            around: String::new(),
            planned: false,
            described: false,
            stance_known: false,
            main_attack_known: false,
            read: BTreeMap::new(),
        }
    }
}

/// The answers, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answers {
    /// The masteries the player named, as typed; empty lets the wizard
    /// propose them.
    pub masteries: Vec<String>,
    pub source: Source,
    pub second_source: Option<Source>,
    pub weapons: WeaponSetup,
    /// The weapons of the second set, when the build has one.
    pub second_weapons: Option<WeaponSetup>,
    /// The form the character fights in, as typed; `None` when it
    /// fights with its weapons.
    pub stance: Option<String>,
    /// The attack the build holds down; `None`: the plan proposes it. A
    /// build that deals its damage through pets has none.
    pub main_attack: Option<String>,
    /// The damage types the build is about: each counts full.
    pub damage: Vec<DamageType>,
    /// The damage types that come along: each counts half.
    pub second_damage: Vec<DamageType>,
    pub survive: Survive,
    pub second_survive: Option<Survive>,
    /// How many skills the player wants to press.
    pub buttons: u32,
    pub focus: Focus,
    pub content: Content,
    /// The skills the player wants kept and filled, as typed.
    pub keep: Vec<String>,
    /// The items and sets the build is made around, as typed.
    pub around: Vec<String>,
}

fn known(what: &str, text: &str, choices: Choices) -> Result<&'static str> {
    let wanted = text.trim().to_ascii_lowercase().replace(['_', ' '], "-");
    choices
        .iter()
        .map(|(value, _)| *value)
        .find(|value| *value == wanted)
        .ok_or_else(|| {
            let names: Vec<&str> = choices
                .iter()
                .map(|(value, _)| if value.is_empty() { "none" } else { value })
                .collect();
            Error::Input(format!(
                "{what}: unknown answer {text}; known: {}",
                names.join(", ")
            ))
        })
}

fn source(name: &str) -> Source {
    match name {
        "ranged" => Source::Ranged,
        "spells" => Source::Spells,
        "pets" => Source::Pets,
        _ => Source::Melee,
    }
}

fn survive(name: &str) -> Survive {
    match name {
        "life" => Survive::Life,
        "regeneration" => Survive::Regeneration,
        "leech" => Survive::Leech,
        "dodge" => Survive::Dodge,
        _ => Survive::Armor,
    }
}

/// The damage types a list names, each once.
fn damage(what: &str, list: &str) -> Result<Vec<DamageType>> {
    let mut types = Vec::new();
    for name in list.split(',').map(str::trim).filter(|name| !name.is_empty()) {
        let named = match name.eq_ignore_ascii_case("elemental") {
            true => DamageType::parse("elemental")?,
            false => DamageType::parse(known(what, name, DAMAGE)?)?,
        };
        for kind in named {
            if !types.contains(&kind) {
                types.push(kind);
            }
        }
    }
    Ok(types)
}

impl Answers {
    /// The damage the gear search is to rate: the pets alone when they
    /// are the main source, the build's own types otherwise, the second
    /// ones for half.
    pub fn gear_damage(&self) -> DamageGoal {
        let (types, second) = match self.source {
            Source::Pets => (vec![DamageType::Pets], Vec::new()),
            _ => (self.damage.clone(), self.second_damage.clone()),
        };
        DamageGoal {
            types,
            second,
            dealt: Default::default(),
            weights: Weights::default(),
        }
    }

    /// The main damage types by name, for a sentence.
    pub fn damage_names(&self) -> String {
        let names: Vec<&str> = self.damage.iter().map(|kind| kind.name()).collect();
        names.join(" and ")
    }
}

impl Questions {
    /// The answers behind the texts, or what is wrong with one of them.
    pub fn answers(&self) -> Result<Answers> {
        let masteries: Vec<String> = self
            .masteries
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case(PROPOSE))
            .map(str::to_string)
            .collect();
        if masteries.len() > 2 {
            return Err(Error::Input(
                "masteries: a character has two masteries at most".to_string(),
            ));
        }
        let first = source(known("main damage source", &self.source, SOURCES)?);
        let second = known("second damage source", &self.second_source, SECOND_SOURCES)?;
        let second_source = (!second.is_empty())
            .then(|| source(second))
            .filter(|s| *s != first);
        let main = damage("main damage type", &self.damage)?;
        if main.is_empty() {
            return Err(Error::Input(
                "main damage type: name at least one damage type".to_string(),
            ));
        }
        let mut second_damage = damage("second damage type", &self.second_damage)?;
        second_damage.retain(|kind| !main.contains(kind));
        let alive = survive(known("first way of staying alive", &self.survive, SURVIVE)?);
        let also = known(
            "second way of staying alive",
            &self.second_survive,
            SECOND_SURVIVE,
        )?;
        let stance = self.stance.trim();
        if stance.contains(',') {
            return Err(Error::Input(format!(
                "stance: one form or none, not several: {stance}"
            )));
        }
        let attack = self.main_attack.trim();
        if attack.contains(',') {
            return Err(Error::Input(format!(
                "main attack: one attack or propose, not several: {attack}"
            )));
        }
        Ok(Answers {
            main_attack: (!attack.is_empty()
                && !attack.eq_ignore_ascii_case(PROPOSE)
                && first != Source::Pets)
                .then(|| attack.to_string()),
            stance: (!stance.is_empty() && !stance.eq_ignore_ascii_case("none")).then(|| stance.to_string()),
            around: self
                .around
                .split(',')
                .map(|name| name.trim().trim_start_matches(OWNED).trim())
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect(),
            keep: self
                .keep
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect(),
            masteries,
            source: first,
            second_source,
            weapons: WeaponSetup::parse(known("weapons", &self.weapons, BUILD_WEAPONS)?)?,
            second_weapons: match known("second weapons", &self.second_weapons, SECOND_WEAPONS)? {
                "" => None,
                name => Some(WeaponSetup::parse(name)?),
            },
            damage: main,
            second_damage,
            survive: alive,
            second_survive: (!also.is_empty()).then(|| survive(also)).filter(|s| *s != alive),
            // Answers kept from before the buttons had a number.
            buttons: match self.buttons.trim() {
                "few" => 3,
                "many" => 6,
                text => known("buttons", text, BUTTONS)?.parse().unwrap_or(5),
            },
            focus: match known("area or single target", &self.focus, FOCUS)? {
                "single" => Focus::Single,
                _ => Focus::Area,
            },
            content: match known("content", &self.content, CONTENT)? {
                "hard" => Content::Hard,
                _ => Content::Farming,
            },
        })
    }
}
