//! How well a skill or a devotion star serves the wizard's answers: every
//! value it gives times a weight the answers decide, added up, the way the
//! gear search rates items. Nothing is simulated.

use crate::damage::{DamageGoal, DamageType, Weights};
use crate::item::Stats;
use crate::optimize::WeaponSetup;
use crate::tree::{SkillKind, SkillNode};
use crate::wizard::{Answers, Focus, Source, Style, Survive};

/// What the second answer to a question counts against the first.
const SECOND: f32 = 0.5;
/// What every way of staying alive counts that the answers did not name.
const OTHER: f32 = 0.15;
/// What a point of flat damage of an attack counts.
const ATTACK_FLAT: f32 = 0.15;
/// What a percent of weapon damage of an attack counts.
const WEAPON_DAMAGE: f32 = 0.25;
/// What an attack counts whose source the answers did not name.
const OFF_SOURCE: f32 = 0.3;
/// What a pet is worth by itself, and per level, for a build about pets.
const PET: f32 = 60.0;
const PET_LEVEL: f32 = 8.0;

/// The fields each way of staying alive counts, with the worth of a point.
fn fields(way: Survive) -> &'static [(&'static str, f32)] {
    match way {
        Survive::Armor => &[
            ("defensiveProtection", 0.02),
            ("defensiveProtectionModifier", 1.0),
            ("defensiveBlockModifier", 1.0),
            ("defensiveBlockAmountModifier", 1.0),
            ("characterDefensiveBlockRecoveryReduction", 1.0),
            ("defensiveAbsorptionModifier", 2.0),
            ("damageAbsorptionPercent", 3.0),
        ],
        Survive::Life => &[("characterLife", 0.05), ("characterLifeModifier", 3.0)],
        Survive::Regeneration => &[
            ("characterLifeRegen", 1.0),
            ("characterLifeRegenModifier", 1.0),
            ("characterHealIncreasePercent", 1.0),
        ],
        Survive::Leech => &[("offensiveLifeLeechMin", 6.0), ("offensiveSlowLifeLeachMin", 0.1)],
        Survive::Dodge => &[
            ("characterDodgePercent", 5.0),
            ("characterDeflectProjectile", 5.0),
            ("characterDefensiveAbility", 0.2),
            ("characterDefensiveAbilityModifier", 3.0),
        ],
    }
}

const WAYS: [Survive; 5] = [
    Survive::Armor,
    Survive::Life,
    Survive::Regeneration,
    Survive::Leech,
    Survive::Dodge,
];

/// The weights the answers give to what skills and stars bring.
#[derive(Debug, Clone)]
pub struct Weighting {
    answers: Answers,
    main: DamageGoal,
    second: Option<DamageGoal>,
    pets: DamageGoal,
}

impl Weighting {
    pub fn of(answers: &Answers) -> Self {
        let goal = |kind: DamageType| DamageGoal {
            types: vec![kind],
            weights: Weights::default(),
        };
        Self {
            answers: answers.clone(),
            main: goal(answers.damage),
            second: answers.second_damage.map(goal),
            pets: goal(DamageType::Pets),
        }
    }

    /// What the pets count for the build: all, half or nothing.
    fn pet_share(&self) -> f32 {
        if self.answers.source == Source::Pets {
            1.0
        } else if self.answers.second_source == Some(Source::Pets) {
            SECOND
        } else {
            0.0
        }
    }

    /// What the character's own damage counts.
    fn own_share(&self) -> f32 {
        if self.answers.source == Source::Pets {
            match self.answers.second_source {
                Some(_) => SECOND,
                None => OTHER,
            }
        } else {
            1.0
        }
    }

    /// What staying alive is worth in these values.
    pub fn alive(&self, stats: &Stats) -> f32 {
        WAYS.iter()
            .map(|way| {
                let share = if *way == self.answers.survive {
                    1.0
                } else if Some(*way) == self.answers.second_survive {
                    SECOND
                } else {
                    OTHER
                };
                // Only a shield blocks.
                let shield = self.answers.weapons == WeaponSetup::Shield;
                let sum: f32 = fields(*way)
                    .iter()
                    .filter(|(field, _)| shield || !field.contains("Block"))
                    .map(|(field, worth)| worth * stats.get(field))
                    .sum();
                share * sum
            })
            .sum()
    }

    /// What the damage of the build gains from these values.
    pub fn damage(&self, stats: &Stats) -> f32 {
        let own = self.main.score(stats)
            + self
                .second
                .as_ref()
                .map_or(0.0, |goal| SECOND * goal.score(stats));
        self.own_share() * own + self.pet_share() * self.pets.score(stats)
    }

    /// The weighted sum of values that are simply there: a passive skill,
    /// an aura, a devotion star.
    pub fn stats(&self, stats: &Stats) -> f32 {
        self.damage(stats) + self.alive(stats)
    }

    /// False when the build cannot use the skill with the weapons it holds.
    pub fn usable(&self, node: &SkillNode) -> bool {
        let dual = self.answers.weapons == WeaponSetup::Dual;
        if node.dual_only && !dual {
            return false;
        }
        if node.weapons.is_empty() {
            return true;
        }
        let ranged = self.answers.source == Source::Ranged;
        let one_hand: &[&str] = if ranged {
            &["Ranged1h"]
        } else {
            &["Axe", "Mace", "Sword", "Dagger", "Scepter"]
        };
        let held: Vec<&str> = match self.answers.weapons {
            WeaponSetup::TwoHand if ranged => vec!["Ranged2h"],
            WeaponSetup::TwoHand => vec!["Axe2h", "Mace2h", "Sword2h", "Spear2h"],
            WeaponSetup::Shield => one_hand.iter().copied().chain(["Shield"]).collect(),
            WeaponSetup::OffHand => one_hand.iter().copied().chain(["Offhand"]).collect(),
            WeaponSetup::Dual => one_hand.to_vec(),
        };
        node.weapons.iter().any(|flag| held.contains(flag))
    }

    /// What an attack of these values is worth when it is pressed: its
    /// flat damage and its share of the weapon's damage, by how well it
    /// fits the damage source, the area and the buttons the answers want.
    fn attack(&self, node: &SkillNode, stats: &Stats, weapon: f32) -> f32 {
        let types = [Some(self.answers.damage), self.answers.second_damage];
        let flat: f32 = types
            .iter()
            .enumerate()
            .filter_map(|(n, kind)| Some((n, (*kind)?)))
            .map(|(n, kind)| {
                if n == 0 {
                    kind.flat(stats)
                } else {
                    SECOND * kind.flat(stats)
                }
            })
            .sum();
        let swings = weapon > 0.0;
        let wanted = |source: Source| match source {
            Source::Melee | Source::Ranged => swings,
            Source::Spells => !swings,
            Source::Pets => false,
        };
        let fit = if wanted(self.answers.source) {
            1.0
        } else if self.answers.second_source.is_some_and(wanted) {
            SECOND
        } else {
            OFF_SOURCE
        };
        let reach = match (self.answers.focus, node.radius > 0.0) {
            (Focus::Area, true) => 1.0 + node.radius.min(8.0) / 8.0,
            (Focus::Single, false) => 1.25,
            _ => 1.0,
        };
        // A skill that waits long between two uses does less of its damage.
        let often = 1.0 / (1.0 + node.cooldown / 4.0);
        fit * reach * often * (ATTACK_FLAT * flat + WEAPON_DAMAGE * weapon.max(0.0))
    }

    /// What `level` points in the skill are worth to the build; 0 for a
    /// skill the build cannot use.
    pub fn skill(&self, node: &SkillNode, level: u32) -> f32 {
        if level == 0 || !self.usable(node) {
            return 0.0;
        }
        let at = (level.min(node.max_level) - 1) as usize;
        let Some(stats) = node.stats.get(at) else {
            return 0.0;
        };
        let weapon = node.weapon_damage.get(at).copied().unwrap_or(0.0);
        let buttons = match (self.answers.style, node.kind) {
            (Style::Few, SkillKind::Passive | SkillKind::Aura) => 1.2,
            (Style::Many, SkillKind::Attack | SkillKind::Buff) => 1.2,
            _ => 1.0,
        };
        let worth = match node.kind {
            // Flat damage of an attack is dealt when it is pressed; what
            // else it has (a debuff, a bonus while it lasts) is simply there.
            SkillKind::Attack => self.attack(node, stats, weapon) + self.alive(stats),
            SkillKind::Pet => {
                // A pet is worth what the build makes of pets: nothing
                // for a build without them.
                self.pet_share() * (PET + PET_LEVEL * level as f32 + self.stats(stats))
            }
            SkillKind::Passive | SkillKind::Aura | SkillKind::Buff => {
                self.stats(stats) + self.attack(node, &Stats::default(), weapon)
            }
            // A modifier adds to the skill it hangs on: flat damage and
            // weapon damage count as that skill's do.
            // What a pet learns counts like more levels of the pet.
            SkillKind::PetModifier => self.pet_share() * PET_LEVEL * level as f32,
            SkillKind::Modifier | SkillKind::Transmuter => {
                self.stats(stats).max(self.attack(node, stats, weapon))
            }
        };
        // A form is what the attacks it gives do: the best of them counts.
        let given = node
            .gives
            .iter()
            .map(|given| self.skill(given, level))
            .fold(0.0, f32::max);
        buttons * worth + given
    }

    /// What the celestial power of a star is worth: an attack that fires
    /// by itself now and then.
    pub fn power(&self, stats: &Stats, weapon: f32) -> f32 {
        let types = [Some(self.answers.damage), self.answers.second_damage];
        let flat: f32 = types
            .iter()
            .enumerate()
            .filter_map(|(n, kind)| Some((n, (*kind)?)))
            .map(|(n, kind)| {
                if n == 0 {
                    kind.flat(stats)
                } else {
                    SECOND * kind.flat(stats)
                }
            })
            .sum();
        self.own_share() * SECOND * (ATTACK_FLAT * flat + WEAPON_DAMAGE * weapon.max(0.0)) + self.alive(stats)
    }
}
