//! The damage goal: a weighted sum of the damage stats that fit a build.
//!
//! This is no simulation. The player names the damage types of the build;
//! every matching bonus of the items is multiplied by a weight and added up.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::tough::Toughness;

use crate::item::Stats;
use crate::{Error, Result};

/// A damage type a build can be about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DamageType {
    Physical,
    Pierce,
    Fire,
    Cold,
    Lightning,
    Acid,
    Vitality,
    Aether,
    Chaos,
    InternalTrauma,
    Bleeding,
    Burn,
    Frostburn,
    Electrocute,
    Poison,
    VitalityDecay,
    /// Not a type of its own: the damage the pets deal, whatever its type.
    Pets,
}

/// Summed item values keep the bonuses to pets under their field names with this in front.
pub const PET_PREFIX: &str = "pet:";

impl DamageType {
    /// Every damage type the tool knows.
    pub const ALL: [DamageType; 17] = [
        Self::Physical,
        Self::Pierce,
        Self::Fire,
        Self::Cold,
        Self::Lightning,
        Self::Acid,
        Self::Vitality,
        Self::Aether,
        Self::Chaos,
        Self::InternalTrauma,
        Self::Bleeding,
        Self::Burn,
        Self::Frostburn,
        Self::Electrocute,
        Self::Poison,
        Self::VitalityDecay,
        Self::Pets,
    ];

    /// The name used in options, profiles and output.
    pub fn name(self) -> &'static str {
        match self {
            Self::Physical => "physical",
            Self::Pierce => "pierce",
            Self::Fire => "fire",
            Self::Cold => "cold",
            Self::Lightning => "lightning",
            Self::Acid => "acid",
            Self::Vitality => "vitality",
            Self::Aether => "aether",
            Self::Chaos => "chaos",
            Self::InternalTrauma => "internal-trauma",
            Self::Bleeding => "bleeding",
            Self::Burn => "burn",
            Self::Frostburn => "frostburn",
            Self::Electrocute => "electrocute",
            Self::Poison => "poison",
            Self::VitalityDecay => "vitality-decay",
            Self::Pets => "pets",
        }
    }

    /// The damage types behind a name; "elemental" stands for fire, cold and lightning.
    pub fn parse(name: &str) -> Result<Vec<Self>> {
        let wanted = name.trim().to_ascii_lowercase().replace(['_', ' '], "-");
        let wanted = match wanted.as_str() {
            "elemental" => return Ok(vec![Self::Fire, Self::Cold, Self::Lightning]),
            "bleed" => "bleeding",
            "trauma" | "internaltrauma" => "internal-trauma",
            "decay" | "vitalitydecay" => "vitality-decay",
            "pet" => "pets",
            other => other,
        };
        Self::ALL
            .into_iter()
            .find(|t| t.name() == wanted)
            .map(|t| vec![t])
            .ok_or_else(|| {
                let known: Vec<&str> = Self::ALL.iter().map(|t| t.name()).collect();
                Error::Input(format!(
                    "unknown damage type {name}; known: elemental, {}",
                    known.join(", ")
                ))
            })
    }

    /// The name of the type inside database field names, and whether it is damage over time.
    fn field_part(self) -> (&'static str, bool) {
        match self {
            Self::Physical => ("Physical", false),
            Self::Pierce => ("Pierce", false),
            Self::Fire => ("Fire", false),
            Self::Cold => ("Cold", false),
            Self::Lightning => ("Lightning", false),
            Self::Acid => ("Poison", false),
            Self::Vitality => ("Life", false),
            Self::Aether => ("Aether", false),
            Self::Chaos => ("Chaos", false),
            Self::InternalTrauma => ("Physical", true),
            Self::Bleeding => ("Bleeding", true),
            Self::Burn => ("Fire", true),
            Self::Frostburn => ("Cold", true),
            Self::Electrocute => ("Lightning", true),
            Self::Poison => ("Poison", true),
            Self::VitalityDecay => ("Life", true),
            Self::Pets => ("", false),
        }
    }

    /// Moves a share of the flat damage of this type in these values to
    /// another type: what a conversion does to the hits of one skill.
    pub fn turn(self, to: Self, share: f32, stats: &mut Stats) {
        let ((from, slow), (into, slower)) = (self.field_part(), to.field_part());
        if slow || slower || self == to {
            return;
        }
        for end in ["Min", "Max"] {
            let moved = share.clamp(0.0, 1.0) * stats.get(&format!("offensive{from}{end}"));
            if moved != 0.0 {
                stats.add(&format!("offensive{from}{end}"), -moved);
                stats.add(&format!("offensive{into}{end}"), moved);
            }
        }
    }

    /// What the enemy's resistance to this damage loses by these values of
    /// a skill, in percent points: what a debuff takes from it and what
    /// an attack reduces.
    pub fn resistance_reduction(self, stats: &Stats) -> f32 {
        if self == Self::Pets {
            return 0.0;
        }
        let part = match self {
            Self::Bleeding => "Bleeding",
            other => other.field_part().0,
        };
        let on_enemy = |field: &str| stats.get(&format!("{}{field}", crate::skills::ENEMY_PREFIX));
        // A debuff lowers a resistance by a negative value of its own.
        let lowered = |field: &str| -on_enemy(field).min(0.0);
        // An attack reduces it, whether the record is a debuff or not.
        let reduced = |field: &str| stats.get(field) + on_enemy(field);
        let mut lost = lowered(&format!("defensive{part}"))
            + lowered("defensiveAllResistance")
            + reduced(&format!("offensive{part}ResistanceReductionAbsoluteMin"))
            + reduced("offensiveTotalResistanceReductionAbsoluteMin")
            + reduced("offensiveTotalResistanceReductionPercentMin") / 2.0;
        if ["Fire", "Cold", "Lightning"].contains(&part) {
            lost += lowered("defensiveElementalResistance")
                + reduced("offensiveElementalResistanceReductionAbsoluteMin");
        }
        lost
    }

    fn is_elemental(self) -> bool {
        matches!(self, Self::Fire | Self::Cold | Self::Lightning)
    }

    /// The bonus to this type in percent.
    pub fn percent(self, stats: &Stats) -> f32 {
        if self == Self::Pets {
            return stats.get(&format!("{PET_PREFIX}offensiveTotalDamageModifier"));
        }
        let (part, over_time) = self.field_part();
        let own = if over_time {
            stats.get(&format!("offensiveSlow{part}Modifier"))
        } else {
            stats.get(&format!("offensive{part}Modifier"))
        };
        let elemental = if self.is_elemental() {
            stats.get("offensiveElementalModifier")
        } else {
            0.0
        };
        own + elemental + stats.get("offensiveTotalDamageModifier")
    }

    /// The flat damage of this type: the middle of each range, and for damage
    /// over time the damage per second times its duration.
    pub fn flat(self, stats: &Stats) -> f32 {
        if self == Self::Pets {
            return 0.0;
        }
        let (part, over_time) = self.field_part();
        if over_time {
            let per_second = middle(stats, &format!("offensiveSlow{part}"));
            let duration = stats.get(&format!("offensiveSlow{part}DurationMin")).max(1.0);
            return per_second * duration;
        }
        let mut flat =
            middle(stats, &format!("offensive{part}")) + middle(stats, &format!("offensiveBase{part}"));
        if self == Self::Physical {
            flat += middle(stats, "offensiveBonusPhysical");
        }
        if self.is_elemental() {
            flat += middle(stats, "offensiveElemental") / 3.0;
        }
        flat
    }
}

/// The middle of the `…Min`/`…Max` range of a damage field.
fn middle(stats: &Stats, field: &str) -> f32 {
    let min = stats.get(&format!("{field}Min"));
    let max = stats.get(&format!("{field}Max"));
    if max > min { (min + max) / 2.0 } else { min }
}

impl fmt::Display for DamageType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// How much one point of each stat is worth in the damage sum.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Weights {
    /// Per 1 % more damage of a chosen type.
    pub percent_damage: f32,
    /// Per point of flat damage of a chosen type.
    pub flat_damage: f32,
    /// Per 1 % attack speed.
    pub attack_speed: f32,
    /// Per 1 % casting speed.
    pub cast_speed: f32,
    /// Per point of offensive ability.
    pub offensive_ability: f32,
    /// Per 1 % offensive ability.
    pub offensive_ability_percent: f32,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            percent_damage: 1.0,
            flat_damage: 1.0,
            attack_speed: 3.0,
            cast_speed: 3.0,
            offensive_ability: 0.1,
            offensive_ability_percent: 3.0,
        }
    }
}

/// What the damage score is made of: the damage types and the weights.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    /// Names of the damage types the build deals.
    pub damage_types: Vec<String>,
    pub weights: Weights,
    /// The weights of the toughness sum, for the tank mode.
    pub toughness: Toughness,
}

impl Profile {
    /// The damage goal this profile describes.
    pub fn goal(&self) -> Result<DamageGoal> {
        let mut types = Vec::new();
        for name in &self.damage_types {
            for damage_type in DamageType::parse(name)? {
                if !types.contains(&damage_type) {
                    types.push(damage_type);
                }
            }
        }
        if types.is_empty() {
            return Err(Error::Input(
                "no damage type given; name the main damage type of the build".to_string(),
            ));
        }
        if types.contains(&DamageType::Pets) && types.len() > 1 {
            return Err(Error::Input(
                "pets cannot be combined with other damage types: the damage score rates either the character or the pets"
                    .to_string(),
            ));
        }
        Ok(DamageGoal {
            types,
            second: Vec::new(),
            dealt: Default::default(),
            weights: self.weights,
        })
    }
}

/// What a second damage source counts beside the main one.
pub const SECOND: f32 = 0.5;

/// What a second damage type counts beside a main one: 150 % to 200 %.
pub const SECOND_TYPE: f32 = 0.75;

/// What a damage type that is not named counts beside a main one: 100 %
/// to 200 %. A build is never about one type alone.
pub const OTHER_TYPE: f32 = 0.5;

/// What benefits the attack a build holds down counts beside a main
/// damage type: 250 % to 200 %.
pub const MAIN_ATTACK: f32 = 1.25;

/// What a build deals, measured: by damage type, and by the attack it
/// holds down.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dealt {
    /// The share each damage type has in what the build deals; they add
    /// up to 1. Empty: nothing is measured.
    pub shares: Vec<(DamageType, f32)>,
    /// The part of all the build deals that the main attack deals in
    /// each damage type, after what the gear converts.
    pub held: Vec<(DamageType, f32)>,
    /// The part of all the build deals that the main attack deals with
    /// hits of the weapon: flat damage and attack speed of the gear go
    /// into those.
    pub hit: f32,
    /// The name of the main attack.
    pub attack: Option<String>,
}

/// What "DPS" means for one run.
#[derive(Debug, Clone, PartialEq)]
pub struct DamageGoal {
    pub types: Vec<DamageType>,
    /// The damage types that come along: they count three quarters. Every
    /// type named in neither list counts half.
    pub second: Vec<DamageType>,
    /// What the build deals. A bonus in percent to a type counts by the
    /// share of that type, since it multiplies only what is dealt, and
    /// what goes into the main attack counts more. Nothing measured: the
    /// named types stand in.
    pub dealt: Dealt,
    pub weights: Weights,
}

impl DamageGoal {
    /// The weighted sum for the given summed item values; higher is better.
    /// For pets, speed and offensive ability are those the items give to
    /// the pets, not to the character.
    pub fn score(&self, stats: &Stats) -> f32 {
        let w = &self.weights;
        let prefix = if self.types.contains(&DamageType::Pets) {
            PET_PREFIX
        } else {
            ""
        };
        let get = |field: &str| stats.get(&format!("{prefix}{field}"));
        let total_speed = get("characterTotalSpeedModifier");
        self.typed(stats)
            + self.held_up() * w.attack_speed * (get("characterAttackSpeedModifier") + total_speed)
            + w.cast_speed * (get("characterSpellCastSpeedModifier") + total_speed)
            + w.offensive_ability * get("characterOffensiveAbility")
            + w.offensive_ability_percent * get("characterOffensiveAbilityModifier")
    }
}

impl DamageGoal {
    /// What flat damage of a type counts: a main one all, a second one
    /// three quarters, any other half. The pets are rated alone, and nothing
    /// else beside them.
    pub fn factor(&self, kind: DamageType) -> f32 {
        if self.types.contains(&kind) {
            1.0
        } else if self.types.contains(&DamageType::Pets) || kind == DamageType::Pets {
            0.0
        } else if self.second.contains(&kind) {
            SECOND_TYPE
        } else {
            OTHER_TYPE
        }
    }

    /// The part of the score that is of no damage type: speed and
    /// offensive ability.
    pub fn pace(&self, stats: &Stats) -> f32 {
        self.score(stats) - self.typed(stats)
    }

    /// The part of the score that is of the damage types.
    fn typed(&self, stats: &Stats) -> f32 {
        let w = &self.weights;
        DamageType::ALL
            .iter()
            .map(|t| {
                self.percent_factor(*t) * w.percent_damage * t.percent(stats)
                    + self.flat_factor(*t) * w.flat_damage * t.flat(stats)
            })
            .sum()
    }

    /// What a bonus in percent to a damage type counts: what the type
    /// counts, times its share of what the build deals, since a bonus in
    /// percent multiplies only what is dealt.
    ///
    /// The part of the type that the main attack deals counts as the
    /// main attack does, whatever the type.
    pub fn percent_factor(&self, kind: DamageType) -> f32 {
        let held = self.held(kind).min(self.share(kind));
        self.scale() * (self.factor(kind) * (self.share(kind) - held) + MAIN_ATTACK * held)
    }

    /// What a bonus to all damage counted before the shares were there:
    /// once for every main type, three quarters for every second one.
    /// The bonuses in percent keep that weight beside flat damage and
    /// staying alive; the shares say how it lies on the types.
    fn scale(&self) -> f32 {
        (self.types.len() as f32 + SECOND_TYPE * self.second.len() as f32).max(1.0)
    }

    /// What flat damage of a type counts when it is added to every hit,
    /// as the gear and passive skills add it: the hits of the main
    /// attack count as the main attack does.
    pub fn flat_factor(&self, kind: DamageType) -> f32 {
        let plain = self.factor(kind);
        match kind == DamageType::Pets || self.types.contains(&DamageType::Pets) {
            true => plain,
            false => plain + (MAIN_ATTACK - plain) * self.dealt.hit.clamp(0.0, 1.0),
        }
    }

    /// What attack speed counts more for the hits of the main attack.
    fn held_up(&self) -> f32 {
        match self.types.contains(&DamageType::Pets) {
            true => 1.0,
            false => 1.0 + (MAIN_ATTACK - 1.0) * self.dealt.hit.clamp(0.0, 1.0),
        }
    }

    /// The part of all the build deals that the main attack deals in
    /// this damage type.
    fn held(&self, kind: DamageType) -> f32 {
        self.dealt
            .held
            .iter()
            .find(|(have, _)| *have == kind)
            .map_or(0.0, |(_, part)| *part)
    }

    /// The share a damage type has in what the build deals. For a build
    /// that is not measured the named types stand in: a main one with 2
    /// parts, a second one with 1.5.
    pub fn share(&self, kind: DamageType) -> f32 {
        if self.types.contains(&DamageType::Pets) {
            return if kind == DamageType::Pets { 1.0 } else { 0.0 };
        }
        if !self.dealt.shares.is_empty() {
            return self
                .dealt
                .shares
                .iter()
                .find(|(have, _)| *have == kind)
                .map_or(0.0, |(_, share)| *share);
        }
        let parts = |kind: DamageType| {
            if self.types.contains(&kind) {
                2.0
            } else if self.second.contains(&kind) {
                1.5
            } else {
                0.0
            }
        };
        let all: f32 = DamageType::ALL.iter().map(|kind| parts(*kind)).sum();
        match all > 0.0 {
            true => parts(kind) / all,
            false => 0.0,
        }
    }
}

/// Parses `fire,burn`: a list of damage type names, checked.
pub fn parse_types(text: &str) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        DamageType::parse(part)?;
        names.push(part.to_string());
    }
    Ok(names)
}
