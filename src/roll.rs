//! The values an item rolled. The savegame keeps only a seed per item; the
//! game draws the values from it with a random stream, stat by stat in a
//! fixed order. This module replays that stream for an item that is only
//! its base record, as every blue item is, and for its bonus to all pets.
//!
//! The order of the draws and the way a value is drawn are facts about
//! the game that players have measured against tooltips; they are
//! described in the project GrimDawnItemStats of marius00 on GitHub.

use crate::arz::Record;

/// The share of a value an item's own record rolls around it, in percent.
const JITTER: f64 = 20.0;

/// One rolled value of an item, as the game shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Rolled {
    /// The field of the game database, with `pet` in front for a bonus to
    /// all pets.
    pub field: String,
    pub value: f64,
    /// Where the value lies in the range it could have rolled: 0 is the
    /// low end, 1 the high end. `None` for a value with no range.
    pub share: Option<f64>,
}

/// What an item rolled, in the order the game draws it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Roll {
    pub stats: Vec<Rolled>,
    /// Stats of the item the draw order does not know. With one of them
    /// the values after it can be wrong, so the roll is not to be used.
    pub unknown: Vec<String>,
}

impl Roll {
    /// The rolled values of an item of `base` alone with `seed`, and of
    /// the bonus to all pets its record names, when it names one.
    pub fn of(base: &Record, pets: Option<&Record>, seed: u32) -> Roll {
        let mut roll = Roll::default();
        let scale = f64::from(base.number("attributeScalePercent"));
        Source {
            record: base,
            pet: false,
        }
        .draw(seed, scale, &mut roll);
        if let Some(pets) = pets {
            // The bonus to all pets has a stream of its own from the same
            // seed and is not scaled.
            Source {
                record: pets,
                pet: true,
            }
            .draw(seed, 0.0, &mut roll);
        }
        roll
    }

    /// The average of the shares: how good the item rolled, from 0 to 1.
    /// `None` when nothing of it has a range, or a stat is unknown.
    pub fn quality(&self) -> Option<f64> {
        if !self.unknown.is_empty() {
            return None;
        }
        let shares: Vec<f64> = self.stats.iter().filter_map(|stat| stat.share).collect();
        if shares.is_empty() {
            return None;
        }
        Some(shares.iter().sum::<f64>() / shares.len() as f64)
    }

    /// The value of a field, when the item rolled it.
    pub fn value(&self, field: &str) -> Option<f64> {
        self.stats
            .iter()
            .find(|stat| stat.field == field)
            .map(|stat| stat.value)
    }
}

/// The random stream of the game: the "minimal standard" generator.
struct Stream(i64);

impl Stream {
    /// The stream of an item; the game steps once before the first draw.
    fn new(seed: u32) -> Self {
        Stream(Self::step(i64::from(seed)))
    }

    #[expect(
        clippy::arithmetic_side_effects,
        reason = "a state is below 2^32, far from the end of an i64"
    )]
    fn step(state: i64) -> i64 {
        const MODULUS: i64 = 2_147_483_647;
        let next = 16_807 * (state % 127_773) - 2_836 * (state / 127_773);
        if next < 0 { next + MODULUS } else { next }
    }

    fn next(&mut self) -> i64 {
        self.0 = Self::step(self.0);
        self.0
    }
}

/// A drawn value and where in its range it lies.
type Drawn = (f64, Option<f64>);

/// A whole number around `value`, at most `JITTER` percent away and at
/// least one. Nothing is drawn for a value of 0. `strict` is the way of
/// most stats; the stats of skills draw even when the range is nothing.
fn whole(value: f64, stream: &mut Stream, strict: bool) -> Drawn {
    if value == 0.0 {
        return (value, None);
    }
    let mut spread = (value * JITTER * 0.01).trunc() as i64;
    if strict && spread == 0 {
        spread = 1;
    }
    let width = match spread.saturating_mul(2).saturating_add(1) {
        0 => 1,
        width => width,
    };
    let step = stream.next().checked_rem(width).unwrap_or(0);
    let rolled = step.saturating_sub(spread) as f64 + value;
    if rolled.abs() < 1.0 {
        // The game keeps the record's value then; the draw is spent.
        return (value, None);
    }
    let steps = width.saturating_abs().saturating_sub(1);
    (rolled, (steps > 0).then_some(step as f64 / steps as f64))
}

/// The item's scale on a drawn value, in the single precision of the
/// game, cut to a whole number.
fn scaled(value: f64, scale: f64) -> f64 {
    let product = value as f32 * (100.0 + scale) as f32;
    f64::from((f64::from(product) / 100.0) as f32).trunc()
}

/// Rounds half away from zero.
fn round(value: f64) -> f64 {
    value.round()
}

/// What is done to a drawn value before it is shown.
#[derive(Clone, Copy)]
enum Shape {
    /// As drawn.
    Plain,
    /// With the item's scale.
    Scaled,
    /// Rounded.
    Round,
}

/// How a stat is drawn.
#[derive(Clone, Copy)]
enum Draw {
    /// One value in the field itself.
    One(Shape),
    /// One value in the field with `Min` behind it.
    Min(Shape),
    /// A low end and the way up to the high end, `Min` and `Max`.
    Pair { scaled: bool },
    /// Damage over time: a pair that an off-hand does not roll.
    Lasting,
    /// Seconds of a stun and the like: rounded, a pair when `Max` is there.
    Seconds,
    /// A share of damage turned into another type.
    Convert,
    /// A stat of skills.
    Skill,
}

use Draw::{Convert, Lasting, Min, One, Pair, Seconds, Skill};
use Shape::{Plain, Round, Scaled};

/// The stats in the order the game draws them.
const ORDER: &[(Draw, &[&str])] = &[
    (
        One(Plain),
        &[
            "characterStrength",
            "characterDexterity",
            "characterIntelligence",
            "characterLife",
            "characterMana",
            "characterStrengthModifier",
            "characterDexterityModifier",
            "characterIntelligenceModifier",
            "characterLifeModifier",
            "characterManaModifier",
            "characterLifeMultModifier",
            "characterOffensiveAbility",
            "characterDefensiveAbility",
            "characterOffensiveAbilityModifier",
            "characterDefensiveAbilityModifier",
            "characterLifeRegen",
            "characterLifeRegenModifier",
            "characterManaRegenModifier",
            "characterConstitutionModifier",
            "characterHealIncreasePercent",
            "characterTotalSpeedModifier",
            "characterAttackSpeedModifier",
            "characterAttackSpeedMaxModifier",
            "characterSpellCastSpeedModifier",
            "characterSpellCastSpeedMaxModifier",
            "characterRunSpeedModifier",
            "characterRunSpeedMaxModifier",
            "characterDefensiveBlockRecoveryReduction",
            "characterEnergyAbsorptionPercent",
            "characterDodgePercent",
            "characterDeflectProjectile",
            "characterManaLimitReserve",
            "characterManaLimitReserveModifier",
        ],
    ),
    (
        Pair { scaled: true },
        &[
            "offensivePhysical",
            "offensiveBonusPhysical",
            "offensivePierce",
            "offensiveFire",
            "offensiveCold",
            "offensiveLightning",
            "offensivePoison",
            "offensiveLife",
            "offensiveAether",
            "offensiveChaos",
            "offensiveElemental",
            "offensivePercentCurrentLife",
        ],
    ),
    (
        Lasting,
        &[
            "offensiveSlowPhysical",
            "offensiveSlowBleeding",
            "offensiveSlowFire",
            "offensiveSlowCold",
            "offensiveSlowLightning",
            "offensiveSlowPoison",
            "offensiveSlowLife",
            "offensiveSlowAether",
            "offensiveSlowChaos",
            "offensiveSlowLifeLeach",
            "offensiveSlowManaLeach",
        ],
    ),
    (Min(Scaled), &["offensiveManaBurnDrain"]),
    (One(Scaled), &["offensiveTotalDamageModifier"]),
    (One(Plain), &["offensiveCritDamageModifier"]),
    (
        One(Scaled),
        &[
            "offensivePhysicalModifier",
            "offensivePierceModifier",
            "offensiveFireModifier",
            "offensiveColdModifier",
            "offensiveLightningModifier",
            "offensivePoisonModifier",
            "offensiveLifeModifier",
            "offensiveAetherModifier",
            "offensiveChaosModifier",
            "offensiveElementalModifier",
            "offensiveSlowPhysicalModifier",
            "offensiveSlowPhysicalDurationModifier",
            "offensiveSlowBleedingModifier",
            "offensiveSlowBleedingDurationModifier",
            "offensiveSlowFireModifier",
            "offensiveSlowFireDurationModifier",
            "offensiveSlowColdModifier",
            "offensiveSlowColdDurationModifier",
            "offensiveSlowLightningModifier",
            "offensiveSlowLightningDurationModifier",
            "offensiveSlowPoisonModifier",
            "offensiveSlowPoisonDurationModifier",
            "offensiveSlowLifeModifier",
            "offensiveSlowLifeDurationModifier",
            "offensiveSlowAetherModifier",
            "offensiveSlowChaosModifier",
        ],
    ),
    (Min(Plain), &["offensiveLifeLeech"]),
    (
        Seconds,
        &[
            "offensiveStun",
            "offensiveKnockdown",
            "offensiveSleep",
            "offensiveFreeze",
            "offensivePetrify",
        ],
    ),
    (Pair { scaled: false }, &["offensiveConfusion"]),
    (One(Scaled), &["offensiveStunModifier"]),
    (
        Min(Scaled),
        &[
            "offensiveSlowTotalSpeed",
            "offensiveSlowAttackSpeed",
            "offensiveSlowSpellCastSpeed",
            "offensiveSlowRunSpeed",
        ],
    ),
    (
        Min(Round),
        &["offensiveSlowOffensiveAbility", "offensiveSlowDefensiveAbility"],
    ),
    (
        Min(Plain),
        &[
            "offensiveSlowDefensiveReduction",
            "offensivePhysicalReductionPercent",
            "offensiveElementalReductionPercent",
            "offensiveTotalDamageReductionPercent",
            "offensiveTotalDamageReductionAbsolute",
            "offensiveTotalResistanceReductionPercent",
            "offensiveTotalResistanceReductionAbsolute",
            "offensivePhysicalResistanceReductionPercent",
            "offensivePhysicalResistanceReductionAbsolute",
            "offensiveElementalResistanceReductionPercent",
            "offensiveElementalResistanceReductionAbsolute",
        ],
    ),
    (Seconds, &["offensiveFumble"]),
    (
        Pair { scaled: false },
        &[
            "retaliationPhysical",
            "retaliationPierce",
            "retaliationFire",
            "retaliationCold",
            "retaliationLightning",
            "retaliationPoison",
            "retaliationLife",
            "retaliationAether",
            "retaliationChaos",
            "retaliationElemental",
        ],
    ),
    (
        Min(Round),
        &[
            "retaliationSlowPhysical",
            "retaliationSlowPierce",
            "retaliationSlowFire",
            "retaliationSlowCold",
            "retaliationSlowLightning",
            "retaliationSlowPoison",
            "retaliationSlowLife",
            "retaliationSlowAether",
            "retaliationSlowChaos",
            "retaliationSlowBleeding",
            "retaliationSlowManaLeach",
        ],
    ),
    (
        One(Plain),
        &[
            "retaliationTotalDamageModifier",
            "retaliationPhysicalModifier",
            "retaliationPierceModifier",
            "retaliationFireModifier",
            "retaliationColdModifier",
            "retaliationLightningModifier",
            "retaliationPoisonModifier",
            "retaliationLifeModifier",
            "retaliationAetherModifier",
            "retaliationChaosModifier",
            "retaliationElementalModifier",
        ],
    ),
    (
        Min(Round),
        &["retaliationSlowAttackSpeed", "retaliationSlowRunSpeed"],
    ),
    (
        Min(Plain),
        &[
            "retaliationStun",
            "retaliationFreeze",
            "retaliationConfusion",
            "retaliationFear",
        ],
    ),
    (
        One(Plain),
        &[
            "defensiveBlockModifier",
            "defensiveBlockAmountModifier",
            "defensiveProtectionModifier",
            "defensiveAbsorptionModifier",
            "defensivePhysical",
            "defensivePierce",
            "defensiveFire",
            "defensiveCold",
            "defensiveLightning",
            "defensivePoison",
            "defensiveLife",
            "defensiveAether",
            "defensiveChaos",
            "defensiveElementalResistance",
            "defensiveBleeding",
            "defensiveSlowLifeLeach",
            "defensiveSlowManaLeach",
            "defensiveManaBurn",
            "defensiveAllResistance",
            "defensivePhysicalModifier",
            "defensivePierceModifier",
            "defensiveFireModifier",
            "defensiveColdModifier",
            "defensiveLightningModifier",
            "defensivePoisonModifier",
            "defensiveLifeModifier",
            "defensiveAetherModifier",
            "defensiveChaosModifier",
            "defensiveElementalModifier",
            "defensiveBleedingModifier",
            "defensiveSlowLifeLeachModifier",
            "defensiveSlowManaLeachModifier",
            "defensivePhysicalDuration",
            "defensiveFireDuration",
            "defensiveColdDuration",
            "defensiveLightningDuration",
            "defensivePoisonDuration",
            "defensiveLifeDuration",
            "defensiveAetherDuration",
            "defensiveChaosDuration",
            "defensiveBleedingDuration",
            "defensiveSlowLifeLeachDuration",
            "defensiveSlowManaLeachDuration",
            "defensivePhysicalDurationModifier",
            "defensiveFireDurationModifier",
            "defensiveColdDurationModifier",
            "defensiveLightningDurationModifier",
            "defensivePoisonDurationModifier",
            "defensiveLifeDurationModifier",
            "defensiveAetherDurationModifier",
            "defensiveChaosDurationModifier",
            "defensiveBleedingDurationModifier",
            "defensiveSlowLifeLeachDurationModifier",
            "defensiveSlowManaLeachDurationModifier",
            "defensiveDisruption",
            "defensiveStun",
            "defensiveStunModifier",
            "defensiveFreeze",
            "defensiveTrap",
            "defensivePetrify",
            "defensiveSleep",
            "defensiveSleepModifier",
            "defensiveKnockdown",
            "defensiveKnockdownModifier",
            "defensiveTaunt",
            "defensiveFear",
            "defensiveConfusion",
            "defensiveConvert",
            "defensiveTotalSpeedResistance",
            "defensiveCrowdControl",
            "defensiveReflect",
            "defensiveReflectModifier",
            "defensivePercentCurrentLife",
            "defensivePercentReflectionResistance",
            "retaliationDamageMultModifier",
        ],
    ),
    (Convert, &["conversionPercentage", "conversionPercentage2"]),
    (
        Skill,
        &[
            "skillCooldownReduction",
            "skillManaCostReduction",
            "skillComboChargeSpendReduction",
            "skillProjectileSpeedModifier",
            "skillCooldownReductionModifier",
            "skillManaCostReductionModifier",
        ],
    ),
];

/// Stats the game takes from the record as they are, without a draw.
const FIXED: &[&str] = &[
    "characterBaseAttackSpeed",
    "characterManaRegen",
    "characterConstitution",
    "characterAttackSpeed",
    "characterSpellCastSpeed",
    "characterRunSpeed",
    "characterIncreasedExperience",
    "characterIncreasedGold",
    "characterLightRadius",
    "characterModifierPoints",
    "defensiveProtection",
    "defensiveBlock",
    "defensiveBlockChance",
    "blockAbsorption",
    "blockRecoveryTime",
    "offensiveGlobalChance",
    "retaliationGlobalChance",
];

/// The starts of the names of stats.
const STATS: &[&str] = &[
    "offensive",
    "defensive",
    "retaliation",
    "character",
    "skill",
    "blockAbsorption",
    "blockRecovery",
];

/// True for a stat the game does not roll.
fn fixed(field: &str) -> bool {
    let starts = |start: &str| field.starts_with(start);
    let ends = |end: &str| field.ends_with(end);
    FIXED.contains(&field)
        || (starts("character") && ends("ReqReduction"))
        || (starts("offensiveBase") && (ends("Min") || ends("Max")))
        || (starts("offensiveSlow") && ends("DurationMin"))
        || (starts("offensive") && ends("RatioMin"))
        || ((starts("offensive") || starts("retaliation") || starts("skill")) && ends("Chance"))
        || ((starts("offensive") || starts("retaliation")) && ends("Global"))
}

/// The fields of a stat that the draw of it reads.
fn fields(draw: Draw, stat: &str) -> Vec<String> {
    let with = |ends: &[&str]| ends.iter().map(|end| format!("{stat}{end}")).collect();
    match draw {
        One(_) | Convert | Skill => with(&[""]),
        Min(_) => with(&["Min", "DurationMin", "Chance"]),
        Pair { .. } | Lasting | Seconds => with(&["Min", "Max", "DurationMin", "Chance"]),
    }
}

/// A record the values are drawn from: an item's own, or the bonus to all
/// pets. The fields of that one are named like an item's, or have `pet`
/// in front; what it rolls is told apart by `pet` in front.
struct Source<'a> {
    record: &'a Record,
    pet: bool,
}

impl Source<'_> {
    fn name(&self, field: &str) -> String {
        if self.pet {
            format!("pet{field}")
        } else {
            field.to_string()
        }
    }

    /// The value of a field; a field of 0 is like one that is not there.
    fn number(&self, field: &str) -> Option<f64> {
        let plain = f64::from(self.record.number(field));
        let value = match self.pet && plain == 0.0 {
            true => f64::from(self.record.number(&self.name(field))),
            false => plain,
        };
        (value != 0.0).then_some(value)
    }

    fn text(&self, field: &str) -> Option<&str> {
        self.record
            .text(field)
            .or_else(|| self.record.text(&self.name(field)).filter(|_| self.pet))
    }

    fn draw(&self, seed: u32, scale: f64, roll: &mut Roll) {
        let mut stream = Stream::new(seed);
        let class = self.record.text("Class").unwrap_or_default();
        let mut put = |field: String, (value, share): Drawn| {
            roll.stats.push(Rolled {
                field: self.name(&field),
                value,
                share,
            });
        };
        let shaped = |shape: Shape, value: f64| match shape {
            Plain => value,
            Scaled => scaled(value, scale),
            Round => round(value),
        };
        for (draw, stats) in ORDER {
            for stat in *stats {
                let low = self.number(&format!("{stat}Min"));
                let high = self.number(&format!("{stat}Max"));
                // The way from the low end up to the high end.
                let up = (high.unwrap_or(0.0) - low.unwrap_or(0.0)).max(0.0);
                match *draw {
                    One(shape) => {
                        if let Some(value) = self.number(stat) {
                            let (value, share) = whole(value, &mut stream, true);
                            put(stat.to_string(), (shaped(shape, value), share));
                        }
                    }
                    Min(shape) => {
                        if let Some(value) = low {
                            let (value, share) = whole(value, &mut stream, true);
                            put(format!("{stat}Min"), (shaped(shape, value), share));
                        }
                    }
                    Pair { .. } | Lasting => {
                        // The damage of a weapon itself is not rolled.
                        let weapon = *stat == "offensivePhysical" && class.starts_with("Weapon");
                        let lasting = matches!(draw, Lasting);
                        let no_time = low.is_some() && self.number(&format!("{stat}DurationMin")).is_none();
                        let off_hand = class == "WeaponArmor_Offhand";
                        if weapon || (lasting && (no_time || off_hand)) || (low.is_none() && high.is_none()) {
                            continue;
                        }
                        let (bottom, share) = whole(low.unwrap_or(0.0), &mut stream, true);
                        let (rise, rise_share) = whole(up, &mut stream, true);
                        let bottom = match *draw {
                            Pair { scaled: false } => bottom,
                            _ => scaled(bottom, scale),
                        };
                        // Damage over time is drawn for a second and
                        // shown, as in the game, for all its seconds.
                        let seconds = match lasting {
                            true => self.number(&format!("{stat}DurationMin")).unwrap_or(1.0),
                            false => 1.0,
                        };
                        put(format!("{stat}Min"), (bottom.trunc() * seconds, share));
                        put(
                            format!("{stat}Max"),
                            ((bottom + rise).trunc() * seconds, rise_share),
                        );
                    }
                    Seconds => {
                        let Some(value) = low else { continue };
                        let (bottom, share) = whole(value, &mut stream, true);
                        put(format!("{stat}Min"), (round(bottom), share));
                        if high.is_some() {
                            let (rise, rise_share) = whole(up, &mut stream, true);
                            put(format!("{stat}Max"), (round(bottom) + round(rise), rise_share));
                        }
                    }
                    Convert => {
                        let types = stat.replace("conversionPercentage", "conversionInType");
                        let (Some(value), Some(_)) = (self.number(stat), self.text(&types)) else {
                            continue;
                        };
                        // A share of the range, not a whole number: in the
                        // single precision of the game.
                        let part = JITTER * 0.01;
                        let at = stream.next() as f64 * 2f64.powi(-31);
                        let factor = f64::from((at * (2.0 * part) + (1.0 - part)) as f32);
                        put(stat.to_string(), ((value * factor).clamp(0.0, 100.0), Some(at)));
                    }
                    Skill => {
                        if let Some(value) = self.number(stat) {
                            put(stat.to_string(), whole(value, &mut stream, false));
                        }
                    }
                }
            }
        }
        self.unknown(roll);
    }

    /// Notes the stats of the record that are neither drawn nor fixed.
    fn unknown(&self, roll: &mut Roll) {
        let known: Vec<String> = ORDER
            .iter()
            .flat_map(|(draw, stats)| stats.iter().flat_map(|stat| fields(*draw, stat)))
            .collect();
        let mut unknown: Vec<String> = self
            .record
            .field_names()
            .filter_map(|name| {
                let field = name.strip_prefix("pet").filter(|_| self.pet).unwrap_or(name);
                let stat = STATS.iter().any(|start| field.starts_with(start));
                let there = self.record.number(name) != 0.0;
                (stat && there && !fixed(field) && !known.iter().any(|k| k == field))
                    .then(|| name.to_string())
            })
            .collect();
        unknown.sort();
        roll.unknown.extend(unknown);
    }
}
