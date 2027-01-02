//! The devotion tree as the game database describes it: constellations,
//! the affinity they ask for and give, their stars and how the stars hang
//! on each other, and the celestial powers.

use crate::Result;
use crate::game::GameData;
use crate::item::Stats;

/// The kinds of affinity, in the order of an [`Affinity`].
pub const AFFINITIES: [&str; 5] = ["Ascendant", "Chaos", "Eldritch", "Order", "Primordial"];

/// Points of each kind of affinity, in the order of [`AFFINITIES`].
pub type Affinity = [u32; 5];

/// The level a celestial power is rated at. A power grows with use, not
/// with points, so the plan counts it grown.
const POWER_LEVEL: usize = 999;

/// What makes a celestial power fire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// The character attacks.
    Attack,
    /// The character lands a critical hit.
    Crit,
    /// The character kills an enemy.
    Kill,
    /// The character is hit.
    Hit,
    /// The character blocks.
    Block,
    /// The character's life is low.
    LowHealth,
    Other,
}

impl Trigger {
    /// The trigger a controller record stands for, by its name.
    pub fn of(controller: &str) -> Self {
        let name = controller.rsplit('/').next().unwrap_or(controller).to_lowercase();
        if name.contains("onattackcrit") || name.contains("onhitcritical") {
            Self::Crit
        } else if name.contains("onattack") {
            Self::Attack
        } else if name.contains("onkill") {
            Self::Kill
        } else if name.contains("onblock") {
            Self::Block
        } else if name.contains("health") {
            Self::LowHealth
        } else if name.contains("hit") {
            Self::Hit
        } else {
            Self::Other
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Attack => "on attack",
            Self::Crit => "on a critical hit",
            Self::Kill => "on a kill",
            Self::Hit => "when hit",
            Self::Block => "on block",
            Self::LowHealth => "at low life",
            Self::Other => "by itself",
        }
    }
}

/// A celestial power: a skill a star gives, bound to a skill of the
/// character and fired by what that skill does.
#[derive(Debug, Clone, PartialEq)]
pub struct Power {
    pub name: String,
    pub trigger: Trigger,
    /// What the power deals and gives when it fires.
    pub stats: Stats,
    /// The share of the weapon's damage it deals, in percent.
    pub weapon_damage: f32,
}

/// A star of a constellation.
#[derive(Debug, Clone, PartialEq)]
pub struct Star {
    /// The database record of the star's skill.
    pub record: String,
    /// What the star gives while it is taken.
    pub stats: Stats,
    pub power: Option<Power>,
    /// The star of the same constellation this one hangs on.
    pub link: Option<usize>,
}

/// A constellation of the devotion tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Constellation {
    pub record: String,
    pub name: String,
    /// The affinity needed while a star of it is taken.
    pub requires: Affinity,
    /// The affinity it gives once every star of it is taken.
    pub gives: Affinity,
    pub stars: Vec<Star>,
}

impl GameData {
    /// The most devotion points a character gets.
    pub fn devotion_points(&self) -> Result<u32> {
        let levels = self.db.record("records/creatures/pc/playerlevels.dbr")?;
        Ok(levels.map_or(0.0, |levels| levels.number("maxDevotionPoints")) as u32)
    }

    /// The constellations of the game.
    pub fn constellations(&self) -> Result<Vec<Constellation>> {
        let mut constellations = Vec::new();
        for number in 1..=300 {
            let name = format!("records/ui/skills/devotion/constellations/constellation{number:02}.dbr");
            let Some(record) = self.db.record(&name)? else {
                continue;
            };
            let affinity = |kind: &str| {
                let mut points: Affinity = [0; 5];
                for n in 1..=5 {
                    let named = record.text(&format!("affinity{kind}Name{n}")).unwrap_or_default();
                    let at = AFFINITIES.iter().position(|a| a.eq_ignore_ascii_case(named));
                    if let Some(sum) = at.and_then(|at| points.get_mut(at)) {
                        *sum = sum.saturating_add(record.number(&format!("affinity{kind}{n}")) as u32);
                    }
                }
                points
            };
            let mut stars = Vec::new();
            // The numbers the game gives the stars, for the links between them.
            let mut numbers = Vec::new();
            for n in 1..=30 {
                let Some(button) = record.text(&format!("devotionButton{n}")) else {
                    continue;
                };
                let Some(skill) = self
                    .db
                    .record(button)?
                    .and_then(|b| b.text("skillName").map(str::to_string))
                else {
                    continue;
                };
                let Some(star) = self.star(&skill)? else {
                    continue;
                };
                numbers.push((n, record.number(&format!("devotionLinks{n}")) as usize));
                stars.push(star);
            }
            for (at, (star, (_, on))) in stars.iter_mut().zip(&numbers).enumerate() {
                star.link = numbers
                    .iter()
                    .position(|(n, _)| n == on)
                    .filter(|link| *link != at);
            }
            if stars.is_empty() {
                continue;
            }
            constellations.push(Constellation {
                record: crate::arz::normalize(&name),
                name: record
                    .text("constellationDisplayTag")
                    .map_or_else(|| name.clone(), |tag| self.text(tag)),
                requires: affinity("Required"),
                gives: affinity("Given"),
                stars,
            });
        }
        // Constellations that share a name, as the five Crossroads do,
        // are told apart by the affinity they give.
        let names: Vec<String> = constellations.iter().map(|c| c.name.clone()).collect();
        for constellation in &mut constellations {
            if names.iter().filter(|name| **name == constellation.name).count() > 1 {
                let gives: Vec<&str> = AFFINITIES
                    .iter()
                    .zip(constellation.gives)
                    .filter(|(_, points)| *points > 0)
                    .map(|(kind, _)| *kind)
                    .collect();
                if !gives.is_empty() {
                    constellation.name = format!("{} ({})", constellation.name, gives.join(", "));
                }
            }
        }
        Ok(constellations)
    }

    fn star(&self, name: &str) -> Result<Option<Star>> {
        let Some(record) = self.db.record(name)? else {
            return Ok(None);
        };
        let mut stats = Stats::default();
        let Some(controller) = record.text("templateAutoCast") else {
            self.add_stats(&mut stats, &record, 0)?;
            return Ok(Some(Star {
                record: crate::arz::normalize(name),
                stats,
                power: None,
                link: None,
            }));
        };
        self.add_skill_stats(&mut stats, &record, POWER_LEVEL)?;
        if let Some(buff) = record.text("buffSkillName")
            && let Some(buff) = self.db.record(buff)?
        {
            self.add_skill_stats(&mut stats, &buff, POWER_LEVEL)?;
        }
        let weapon = record.numbers("weaponDamagePct");
        Ok(Some(Star {
            record: crate::arz::normalize(name),
            stats: Stats::default(),
            power: Some(Power {
                name: record
                    .text("skillDisplayName")
                    .map_or_else(|| name.to_string(), |tag| self.text(tag)),
                trigger: Trigger::of(controller),
                stats,
                weapon_damage: weapon.last().copied().unwrap_or(0.0),
            }),
            link: None,
        }))
    }
}
