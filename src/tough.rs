//! Toughness: how much a set adds to health, armor, defensive ability and
//! shield block, as one weighted sum. The tank mode rates it second, after
//! the resistances.

use serde::{Deserialize, Serialize};

use crate::item::Stats;

/// How much one point of each stat is worth in the toughness sum. The
/// defaults put the usual values of one item into the range of its damage
/// score.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Toughness {
    /// Per point of health.
    pub health: f32,
    /// Per 1 % health.
    pub health_percent: f32,
    /// Per point of armor.
    pub armor: f32,
    /// Per 1 % armor.
    pub armor_percent: f32,
    /// Per point of defensive ability.
    pub defensive_ability: f32,
    /// Per 1 % defensive ability.
    pub defensive_ability_percent: f32,
    /// Per point of damage a shield blocks.
    pub block: f32,
    /// Per 1 % chance to block.
    pub block_chance: f32,
}

impl Default for Toughness {
    fn default() -> Self {
        Self {
            health: 0.05,
            health_percent: 3.0,
            armor: 0.02,
            armor_percent: 1.0,
            defensive_ability: 0.2,
            defensive_ability_percent: 3.0,
            block: 0.01,
            block_chance: 1.0,
        }
    }
}

impl Toughness {
    /// The weighted sum for the given summed item values; higher is better.
    pub fn score(&self, stats: &Stats) -> f32 {
        self.health * stats.get("characterLife")
            + self.health_percent * stats.get("characterLifeModifier")
            + self.armor * stats.get("defensiveProtection")
            + self.armor_percent * stats.get("defensiveProtectionModifier")
            + self.defensive_ability * stats.get("characterDefensiveAbility")
            + self.defensive_ability_percent * stats.get("characterDefensiveAbilityModifier")
            + self.block * stats.get("defensiveBlock")
            + self.block_chance * stats.get("defensiveBlockChance")
    }
}
