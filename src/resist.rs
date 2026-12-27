//! The resistance goal: how far a set is from filling every resistance.

use std::collections::BTreeMap;
use std::fmt;

use crate::item::Stats;
use crate::{Error, Result};

/// The cap of every resistance before bonuses to the maximum.
pub const BASE_CAP: f32 = 80.0;

/// A resistance of the character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Resistance {
    Fire,
    Cold,
    Lightning,
    Poison,
    Pierce,
    Bleeding,
    Vitality,
    Aether,
    Chaos,
    Physical,
    Stun,
    Freeze,
    Slow,
    Entrapment,
    Petrify,
    Disruption,
    Reflect,
    LifeLeech,
}

impl Resistance {
    /// Every resistance the tool knows.
    pub const ALL: [Resistance; 18] = [
        Self::Fire,
        Self::Cold,
        Self::Lightning,
        Self::Poison,
        Self::Pierce,
        Self::Bleeding,
        Self::Vitality,
        Self::Aether,
        Self::Chaos,
        Self::Physical,
        Self::Stun,
        Self::Freeze,
        Self::Slow,
        Self::Entrapment,
        Self::Petrify,
        Self::Disruption,
        Self::Reflect,
        Self::LifeLeech,
    ];

    /// The nine capped damage resistances, the default goal.
    pub const DEFAULT: [Resistance; 9] = [
        Self::Fire,
        Self::Cold,
        Self::Lightning,
        Self::Poison,
        Self::Pierce,
        Self::Bleeding,
        Self::Vitality,
        Self::Aether,
        Self::Chaos,
    ];

    /// The name used in options, profiles and output.
    pub fn name(self) -> &'static str {
        match self {
            Self::Fire => "fire",
            Self::Cold => "cold",
            Self::Lightning => "lightning",
            Self::Poison => "poison",
            Self::Pierce => "pierce",
            Self::Bleeding => "bleeding",
            Self::Vitality => "vitality",
            Self::Aether => "aether",
            Self::Chaos => "chaos",
            Self::Physical => "physical",
            Self::Stun => "stun",
            Self::Freeze => "freeze",
            Self::Slow => "slow",
            Self::Entrapment => "entrapment",
            Self::Petrify => "petrify",
            Self::Disruption => "disruption",
            Self::Reflect => "reflect",
            Self::LifeLeech => "lifeleech",
        }
    }

    /// The resistance of that name; "acid" and "bleed" are understood too.
    pub fn parse(name: &str) -> Result<Self> {
        let wanted = name.trim().to_ascii_lowercase().replace(['-', '_', ' ', '&'], "");
        let wanted = match wanted.as_str() {
            "acid" | "poisonacid" | "poisonandacid" => "poison",
            "bleed" => "bleeding",
            "trap" => "entrapment",
            other => other,
        };
        Self::ALL.into_iter().find(|r| r.name() == wanted).ok_or_else(|| {
            let known: Vec<&str> = Self::ALL.iter().map(|r| r.name()).collect();
            Error::Input(format!("unknown resistance {name}; known: {}", known.join(", ")))
        })
    }

    /// True for the nine damage resistances the difficulty lowers.
    pub fn is_damage(self) -> bool {
        Self::DEFAULT.contains(&self)
    }

    /// The database fields that add to this resistance.
    fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Fire => &[
                "defensiveFire",
                "defensiveElementalResistance",
                "defensiveAllResistance",
            ],
            Self::Cold => &[
                "defensiveCold",
                "defensiveElementalResistance",
                "defensiveAllResistance",
            ],
            Self::Lightning => &[
                "defensiveLightning",
                "defensiveElementalResistance",
                "defensiveAllResistance",
            ],
            Self::Poison => &["defensivePoison", "defensiveAllResistance"],
            Self::Pierce => &["defensivePierce", "defensiveAllResistance"],
            Self::Bleeding => &["defensiveBleeding", "defensiveAllResistance"],
            Self::Vitality => &["defensiveLife", "defensiveAllResistance"],
            Self::Aether => &["defensiveAether", "defensiveAllResistance"],
            Self::Chaos => &["defensiveChaos", "defensiveAllResistance"],
            Self::Physical => &["defensivePhysical"],
            Self::Stun => &["defensiveStun"],
            Self::Freeze => &["defensiveFreeze"],
            Self::Slow => &["defensiveTotalSpeedResistance"],
            Self::Entrapment => &["defensiveTrap"],
            Self::Petrify => &["defensivePetrify"],
            Self::Disruption => &["defensiveDisruption"],
            Self::Reflect => &["defensivePercentReflectionResistance"],
            Self::LifeLeech => &["defensiveSlowLifeLeach"],
        }
    }

    /// The database fields that raise the cap of this resistance.
    fn cap_fields(self) -> &'static [&'static str] {
        match self {
            Self::Fire => &["defensiveFireMaxResist", "defensiveAllMaxResist"],
            Self::Cold => &["defensiveColdMaxResist", "defensiveAllMaxResist"],
            Self::Lightning => &["defensiveLightningMaxResist", "defensiveAllMaxResist"],
            Self::Poison => &["defensivePoisonMaxResist", "defensiveAllMaxResist"],
            Self::Pierce => &["defensivePierceMaxResist", "defensiveAllMaxResist"],
            Self::Bleeding => &["defensiveBleedingMaxResist", "defensiveAllMaxResist"],
            Self::Vitality => &["defensiveLifeMaxResist", "defensiveAllMaxResist"],
            Self::Aether => &["defensiveAetherMaxResist", "defensiveAllMaxResist"],
            Self::Chaos => &["defensiveChaosMaxResist", "defensiveAllMaxResist"],
            _ => &[],
        }
    }
}

impl fmt::Display for Resistance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The difficulty the character plays on; it lowers the damage resistances.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Difficulty {
    Normal,
    Elite,
    #[default]
    Ultimate,
}

impl Difficulty {
    /// The difficulty of that name.
    pub fn parse(name: &str) -> Result<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "normal" => Ok(Self::Normal),
            "elite" => Ok(Self::Elite),
            "ultimate" => Ok(Self::Ultimate),
            _ => Err(Error::Input(format!(
                "unknown difficulty {name}; known: normal, elite, ultimate"
            ))),
        }
    }

    /// The name used in options and output.
    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Elite => "elite",
            Self::Ultimate => "ultimate",
        }
    }

    /// Points taken off every damage resistance.
    pub fn penalty(self) -> f32 {
        match self {
            Self::Normal => 0.0,
            Self::Elite => 25.0,
            Self::Ultimate => 50.0,
        }
    }
}

/// One resistance of a set: what it reaches and where it is capped.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResistValue {
    pub resistance: Resistance,
    /// Base value plus items minus the penalty of the difficulty; not capped.
    pub value: f32,
    pub cap: f32,
}

impl ResistValue {
    /// What the game shows: the value, at most the cap.
    pub fn shown(&self) -> f32 {
        self.value.min(self.cap)
    }
}

/// What comes first among the resistances.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Prefer {
    /// As many resistances at the cap as possible, then as few points
    /// missing as possible.
    #[default]
    Capped,
    /// As few points missing in total as possible.
    Balanced,
}

impl Prefer {
    pub fn parse(name: &str) -> Result<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "capped" => Ok(Self::Capped),
            "balanced" => Ok(Self::Balanced),
            other => Err(Error::Input(format!(
                "unknown resistance goal {other}; known: capped, balanced"
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Capped => "capped",
            Self::Balanced => "balanced",
        }
    }
}

/// What "resistances max" means for one run.
#[derive(Debug, Clone, PartialEq)]
pub struct ResistGoal {
    /// What comes first: more resistances at the cap, or fewer points missing.
    pub prefer: Prefer,
    /// The resistances that count.
    pub resistances: Vec<Resistance>,
    pub difficulty: Difficulty,
    /// Points above the cap that still count, against resistance reduction.
    pub overcap: f32,
    /// The value that is enough for every counted resistance, when less
    /// than the cap will do; points above it count nothing.
    pub target: Option<f32>,
    /// Resistance from skills and devotions, given by hand.
    pub base: BTreeMap<Resistance, f32>,
    /// With [`Prefer::Capped`]: up to where the points of each resistance
    /// come before the other goals, as a rule its value with what is worn
    /// now. Points above it only decide between sets that are equal in
    /// everything else. Empty: every point up to the limit comes first.
    pub keep: BTreeMap<Resistance, f32>,
    /// The share of the second goal, in percent, that may be given up for
    /// resistance points above [`Self::keep`]; `None`: nothing of it.
    pub sacrifice: Option<f32>,
    /// Up to where the second goal comes before the resistance points
    /// above [`Self::keep`], or before all of them with the balanced way:
    /// as a rule what is worn now reaches of it, less [`Self::sacrifice`].
    /// `None`: all of it comes before the points above [`Self::keep`], and
    /// after every point with the balanced way.
    pub floor: Option<f32>,
}

impl Default for ResistGoal {
    fn default() -> Self {
        Self {
            prefer: Prefer::default(),
            resistances: Resistance::DEFAULT.to_vec(),
            difficulty: Difficulty::default(),
            overcap: 0.0,
            target: None,
            base: BTreeMap::new(),
            keep: BTreeMap::new(),
            sacrifice: None,
            floor: None,
        }
    }
}

impl ResistGoal {
    /// Up to where a resistance with the given cap counts: the cap plus
    /// the overcap buffer, or the target when that is lower.
    pub fn limit(&self, cap: f32) -> f32 {
        let limit = cap + self.overcap;
        self.target.map_or(limit, |target| limit.min(target))
    }

    /// Up to where the points of a resistance with the given cap come
    /// before the other goals: its limit, or what [`Self::keep`] holds
    /// for it when that is lower.
    pub fn kept(&self, resistance: Resistance, cap: f32) -> f32 {
        let limit = self.limit(cap);
        match (self.prefer, self.keep.get(&resistance)) {
            (Prefer::Capped, Some(keep)) => limit.min(*keep),
            // The balanced way keeps no points back from the floor.
            (Prefer::Balanced, _) if self.floor.is_some() => limit.min(0.0),
            _ => limit,
        }
    }

    /// True when not every point comes before the other goals: those
    /// above [`Self::keep`], or with the balanced way and a
    /// [`Self::floor`] all of them.
    pub fn keeps(&self) -> bool {
        match self.prefer {
            Prefer::Capped => !self.keep.is_empty(),
            Prefer::Balanced => self.floor.is_some(),
        }
    }

    /// Up to where the second goal comes before the points above
    /// [`Self::keep`], when it does so only in part.
    pub fn floored(&self) -> Option<f32> {
        self.floor.filter(|_| self.keeps())
    }

    /// The value a resistance has to reach to count as capped: the cap
    /// every character has, or the target when that is lower. A cap that
    /// an item raised does not move it, so more resistance never loses a
    /// capped one.
    pub fn capped_at(&self) -> f32 {
        self.target.map_or(BASE_CAP, |target| target.min(BASE_CAP))
    }

    /// The counted resistances of a set with the given summed item values.
    pub fn values(&self, stats: &Stats) -> Vec<ResistValue> {
        self.resistances
            .iter()
            .map(|resistance| {
                let items: f32 = resistance.fields().iter().map(|f| stats.get(f)).sum();
                let raised: f32 = resistance.cap_fields().iter().map(|f| stats.get(f)).sum();
                let penalty = if resistance.is_damage() {
                    self.difficulty.penalty()
                } else {
                    0.0
                };
                ResistValue {
                    resistance: *resistance,
                    value: self.base.get(resistance).copied().unwrap_or(0.0) + items - penalty,
                    cap: BASE_CAP + raised,
                }
            })
            .collect()
    }

    /// What the items with the given values add to one resistance.
    pub fn gain(&self, resistance: Resistance, stats: &Stats) -> f32 {
        resistance.fields().iter().map(|f| stats.get(f)).sum()
    }

    /// What the items with the given values add to the cap of one resistance.
    pub fn cap_gain(&self, resistance: Resistance, stats: &Stats) -> f32 {
        resistance.cap_fields().iter().map(|f| stats.get(f)).sum()
    }

    /// The value of a resistance before any item: the base value given by
    /// hand minus the penalty of the difficulty.
    pub fn start(&self, resistance: Resistance) -> f32 {
        let penalty = if resistance.is_damage() {
            self.difficulty.penalty()
        } else {
            0.0
        };
        self.base.get(&resistance).copied().unwrap_or(0.0) - penalty
    }

    /// The points missing up to the limit, over all counted resistances.
    /// 0 is a perfect set; lower is better.
    pub fn missing(&self, stats: &Stats) -> f32 {
        self.values(stats)
            .iter()
            .map(|v| (self.limit(v.cap) - v.value).max(0.0))
            .sum()
    }
}

/// Parses `fire=20,cold=15`: base values per resistance.
pub fn parse_base(text: &str) -> Result<BTreeMap<Resistance, f32>> {
    let mut base = BTreeMap::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (name, value) = part
            .split_once('=')
            .ok_or_else(|| Error::Input(format!("expected resistance=value, got {part}")))?;
        let value: f32 = value
            .trim()
            .parse()
            .map_err(|_| Error::Input(format!("{value} is not a number in {part}")))?;
        base.insert(Resistance::parse(name)?, value);
    }
    Ok(base)
}

/// Parses `fire,cold,stun`: a list of resistances.
pub fn parse_list(text: &str) -> Result<Vec<Resistance>> {
    let mut list = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let resistance = Resistance::parse(part)?;
        if !list.contains(&resistance) {
            list.push(resistance);
        }
    }
    if list.is_empty() {
        return Err(Error::Input("the list of resistances is empty".to_string()));
    }
    Ok(list)
}
