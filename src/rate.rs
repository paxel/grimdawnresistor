//! How well a skill or a devotion star serves the wizard's answers: every
//! value it gives times a weight the answers decide, added up, the way the
//! gear search rates items. Nothing is simulated.

use crate::damage::{DamageGoal, DamageType, Weights};
use crate::gear::Gear;
use crate::item::Stats;
use crate::optimize::WeaponSetup;
use crate::tree::{SkillKind, SkillNode};
use crate::wizard::{Answers, Content, Focus, Source, Survive};

/// What the second answer to a question counts against the first.
const SECOND: f32 = crate::damage::SECOND;
const SECOND_TYPE: f32 = crate::damage::SECOND_TYPE;
const OTHER_TYPE: f32 = crate::damage::OTHER_TYPE;
const MAIN_ATTACK: f32 = crate::damage::MAIN_ATTACK;
/// What every way of staying alive counts that the answers did not name:
/// a build needs all of them, the answers say which it leans on.
const OTHER: f32 = 0.5;
/// What the second way the answers name counts.
const SECOND_WAY: f32 = 0.75;
/// What staying alive counts against damage.
const ALIVE: f32 = 3.0;
/// What hard content adds to that.
const HARD: f32 = 1.5;
/// What staying alive counts in a skill that fires when the health is
/// low: it is there when it is needed.
const EMERGENCY: f32 = 2.0;
/// The share of what a heal, an aura or a debuff is worth when it is full
/// that its first point brings: the effect is there, more points only
/// make it bigger.
const PRESENCE: f32 = 0.3;
/// The share of the time such a skill is ready when it does not say.
const READY: f32 = 0.5;
/// What a point of an attribute gives: physique life and defensive
/// ability, cunning offensive ability and a bonus to the damage of
/// weapons, spirit a bonus to the damage of magic.
const PHYSIQUE_LIFE: f32 = 2.5;
const PHYSIQUE_DEFENCE: f32 = 0.4;
const CUNNING_OFFENCE: f32 = 0.4;
const ATTRIBUTE_DAMAGE: f32 = 0.33;
/// The resistances of the character a skill can raise, with the worth of
/// a percent point; they count for every build alike.
const RESISTANCES: [(&str, f32); 11] = [
    ("defensivePhysical", 3.0),
    ("defensivePierce", 1.0),
    ("defensiveFire", 1.0),
    ("defensiveCold", 1.0),
    ("defensiveLightning", 1.0),
    ("defensivePoison", 1.0),
    ("defensiveLife", 1.0),
    ("defensiveAether", 1.0),
    ("defensiveChaos", 1.0),
    ("defensiveBleeding", 1.0),
    ("defensiveElementalResistance", 3.0),
];
/// What a point of flat damage of an attack counts.
const ATTACK_FLAT: f32 = 0.15;
/// What a percent of weapon damage of an attack counts.
const WEAPON_DAMAGE: f32 = 0.25;
/// The seconds one use of a skill takes: nothing is used more often.
const USE: f32 = 0.5;
/// The seconds between two uses at which damage counts as it stands.
const PACE: f32 = 2.0;
/// What an attack counts whose source the answers did not name.
const OFF_SOURCE: f32 = 0.3;
/// What a percent of crit damage counts.
const CRIT: f32 = 2.0;
/// What a percent point counts that the enemy's resistance to the build's
/// damage loses: it raises all of the damage, not one bonus among many.
const REDUCTION: f32 = 8.0;
/// What a point counts that the enemy's defensive ability loses.
const SHRED: f32 = 0.1;
/// What the character's own damage counts in a build of pets alone.
const BESIDE_PETS: f32 = 0.2;
/// What a pet is worth by itself, and per level, for a build about pets.
const PET: f32 = 60.0;
const PET_LEVEL: f32 = 8.0;
/// What a bonus to all pets counts against the same bonus to one pet:
/// every pet of the build has it.
const PET_BONUS: f32 = 4.0;
/// What a level of a skill of a pet counts whatever it does.
const PET_SKILL: f32 = 2.0;
/// What keeps the pets alive, with the worth of a point: a dead pet
/// deals no damage.
const PET_ALIVE: [(&str, f32); 6] = [
    ("characterLifeModifier", 1.0),
    ("characterLife", 0.02),
    ("characterDefensiveAbilityModifier", 1.0),
    ("characterDefensiveAbility", 0.05),
    ("defensiveProtectionModifier", 0.5),
    ("characterLifeRegenModifier", 0.3),
];
/// What a percent point of a resistance of the pets counts against one
/// of the character.
const PET_RESISTANCE: f32 = 0.3;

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
            // Points taken off every hit, where armor takes a share.
            ("damageAbsorption", 0.05),
        ],
        Survive::Life => &[
            ("characterLife", 0.05),
            ("characterLifeModifier", 3.0),
            ("characterStrength", 0.05 * PHYSIQUE_LIFE),
        ],
        Survive::Regeneration => &[
            ("characterLifeRegen", 1.0),
            ("characterLifeRegenModifier", 1.0),
            ("characterHealIncreasePercent", 1.0),
            // What a skill heals at once: percent of the life, and points.
            ("skillLifePercent", 3.0),
            ("skillLifeBonus", 0.02),
        ],
        Survive::Leech => &[("offensiveLifeLeechMin", 6.0), ("offensiveSlowLifeLeachMin", 0.1)],
        Survive::Dodge => &[
            ("characterDodgePercent", 5.0),
            ("characterDeflectProjectile", 5.0),
            ("characterDefensiveAbility", 0.2),
            ("characterDefensiveAbilityModifier", 3.0),
            ("characterStrength", 0.2 * PHYSIQUE_DEFENCE),
        ],
    }
}

/// What a way of staying alive gets from these values, by itself; only
/// a shield blocks.
pub fn way_worth(way: Survive, stats: &Stats, shield: bool) -> f32 {
    fields(way)
        .iter()
        .filter(|(field, _)| shield || !field.contains("Block"))
        .map(|(field, worth)| worth * stats.get(field))
        .sum()
}

/// What a skill that is pressed does for the build: its job. A build has
/// one skill for each, and as many second attacks as its buttons allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    /// The attack that is held down.
    Main,
    /// An attack beside it: for the area, or with a wait between uses.
    Second,
    /// Weakens the enemy and deals no damage by itself.
    Debuff,
    /// Heals or shields.
    Heal,
    /// Carries the character to the enemy.
    Movement,
    /// A bonus that lasts some seconds and deals no damage itself.
    Buff,
}

impl Job {
    pub const ALL: [Job; 6] = [
        Job::Main,
        Job::Second,
        Job::Debuff,
        Job::Heal,
        Job::Movement,
        Job::Buff,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Job::Main => "main attack",
            Job::Second => "second attack",
            Job::Debuff => "debuff",
            Job::Heal => "heal",
            Job::Movement => "movement",
            Job::Buff => "buff",
        }
    }
}

/// From how many seconds on a buff counts as kept up, not as a button.
const KEPT_UP: f32 = 30.0;

/// What a skill is worth to a build, split into what the worth comes from.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Parts {
    /// The damage it deals when it is pressed.
    pub pressed: f32,
    /// The bonuses to the damage of the build that are simply there.
    pub bonus: f32,
    /// What it does for staying alive.
    pub alive: f32,
    /// What it does when the health is low.
    pub saves: f32,
    /// What its first point brings by the effect being there at all.
    pub presence: f32,
    /// What it does for the pets.
    pub pets: f32,
    /// What the attacks do that a form gives.
    pub form: f32,
    /// What all but the form counts for the play style the answers want.
    pub buttons: f32,
}

impl Parts {
    pub fn total(&self) -> f32 {
        self.buttons * (self.bonus + self.alive + self.saves + self.presence + self.pressed + self.pets)
            + self.form
    }

    /// The parts that are not nothing, as text: "staying alive 11.1, …".
    pub fn text(&self) -> String {
        let named = [
            ("damage when pressed", self.buttons * self.pressed),
            ("damage bonuses", self.buttons * self.bonus),
            ("staying alive", self.buttons * self.alive),
            ("saving you when low", self.buttons * self.saves),
            ("being there", self.buttons * self.presence),
            ("pets", self.buttons * self.pets),
            ("the attacks of the form", self.form),
        ];
        let parts: Vec<String> = named
            .iter()
            .filter(|(_, worth)| worth.abs() >= 0.05)
            .map(|(name, worth)| format!("{name} {worth:.1}"))
            .collect();
        match parts.is_empty() {
            true => "nothing the answers ask for".to_string(),
            false => parts.join(", "),
        }
    }

    /// The part that counts most, in words; `None` when all are nothing.
    pub fn most(&self) -> Option<&'static str> {
        let named = [
            ("its damage when pressed", self.buttons * self.pressed),
            ("its bonuses to the damage", self.buttons * self.bonus),
            ("staying alive", self.buttons * self.alive),
            ("saving you when the health is low", self.buttons * self.saves),
            ("what its first point brings", self.buttons * self.presence),
            ("the pets", self.buttons * self.pets),
            ("the attacks its form gives", self.form),
        ];
        named
            .iter()
            .filter(|(_, worth)| *worth > 0.0)
            .fold(None, |best: Option<(&str, f32)>, (name, worth)| match best {
                Some((_, most)) if most >= *worth => best,
                _ => Some((name, *worth)),
            })
            .map(|(name, _)| name)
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
    /// The gear the build is made with: what it converts and the levels
    /// it adds to skills.
    gear: Gear,
}

impl Weighting {
    pub fn of(answers: &Answers) -> Self {
        // Speed counts for the source it serves: attacks for weapons,
        // casting for spells.
        let share = |wanted: fn(Source) -> bool| {
            if wanted(answers.source) {
                1.0
            } else if answers.second_source.is_some_and(wanted) {
                SECOND
            } else if answers.source == Source::Pets && answers.second_source.is_none() {
                1.0
            } else {
                0.0
            }
        };
        let defaults = Weights::default();
        let weights = Weights {
            attack_speed: defaults.attack_speed
                * share(|source| matches!(source, Source::Melee | Source::Ranged)),
            cast_speed: defaults.cast_speed * share(|source| source == Source::Spells),
            ..defaults
        };
        let goal = |kinds: &[DamageType], second: &[DamageType]| DamageGoal {
            types: kinds.to_vec(),
            second: second.to_vec(),
            dealt: Default::default(),
            weights,
        };
        Self {
            answers: answers.clone(),
            main: goal(&answers.damage, &answers.second_damage),
            second: (!answers.second_damage.is_empty()).then(|| goal(&answers.second_damage, &[])),
            pets: goal(&[DamageType::Pets], &[]),
            gear: Gear::default(),
        }
    }

    /// The same weights for a build that deals its damage in these
    /// shares of the damage types; none: the named types stand in.
    pub fn measured(mut self, dealt: &crate::damage::Dealt) -> Self {
        self.main.dealt = dealt.clone();
        self
    }

    /// The same weights for a build that wears this gear.
    pub fn with(mut self, gear: &Gear) -> Self {
        self.gear = gear.clone();
        self
    }

    /// What a damage type counts for the build: all for a main one,
    /// three quarters for a second one, half for any other.
    fn asked(&self, kind: DamageType) -> f32 {
        if self.answers.damage.contains(&kind) {
            1.0
        } else if kind == DamageType::Pets {
            0.0
        } else if self.answers.second_damage.contains(&kind) {
            SECOND_TYPE
        } else {
            OTHER_TYPE
        }
    }

    /// What flat damage of a type counts for the build: what stays of it
    /// by what its type counts, and what the gear turns into the types of
    /// the build.
    fn flat_share(&self, kind: DamageType) -> f32 {
        let turned: f32 = DamageType::ALL
            .iter()
            .map(|to| self.gear.becomes(kind, *to) * self.asked(*to))
            .sum();
        self.asked(kind) * (1.0 - self.gear.leaves(kind)) + turned
    }

    /// The percent these values add to the damage of the build's types.
    fn percent(&self, stats: &Stats) -> f32 {
        DamageType::ALL
            .iter()
            .filter(|kind| **kind != DamageType::Pets)
            .map(|kind| self.main.percent_factor(*kind) * kind.percent(stats))
            .sum()
    }

    /// The flat damage in these values that counts for the build.
    fn flat(&self, stats: &Stats) -> f32 {
        DamageType::ALL
            .iter()
            .filter(|kind| **kind != DamageType::Pets)
            .map(|kind| self.flat_share(*kind) * kind.flat(stats))
            .sum()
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

    /// What these values do for keeping the pets alive.
    fn pet_alive(&self, stats: &Stats) -> f32 {
        let pet = |field: &str| stats.get(&format!("{}{field}", crate::damage::PET_PREFIX));
        let alive: f32 = PET_ALIVE.iter().map(|(field, worth)| worth * pet(field)).sum();
        let resisted: f32 = RESISTANCES
            .iter()
            .map(|(field, worth)| worth * pet(field).max(0.0))
            .sum();
        alive + PET_RESISTANCE * resisted
    }

    /// What a skill of a pet does for the pets: its hits, and what it
    /// gives the pet or, as an aura, all of them.
    fn pet_skill(&self, node: &SkillNode, stats: &Stats, weapon: f32) -> f32 {
        let kinds = || DamageType::ALL.iter().filter(|kind| **kind != DamageType::Pets);
        let flat: f32 = kinds().map(|kind| kind.flat(stats)).sum();
        // Pets deal what they deal: the best bonus to a type counts.
        let total = stats.get("offensiveTotalDamageModifier");
        let percent = kinds()
            .map(|kind| kind.percent(stats) - total)
            .fold(0.0, f32::max);
        let mut own = Stats::default();
        for (field, amount) in stats.iter() {
            if !field.starts_with(crate::skills::ENEMY_PREFIX) {
                own.add(&format!("{}{field}", crate::damage::PET_PREFIX), amount);
            }
        }
        let often = 1.0 / (1.0 + node.cooldown.max(0.0) / 4.0);
        often * (WEAPON_DAMAGE * weapon.max(0.0) + ATTACK_FLAT * flat)
            + percent
            + self.pets.score(&own)
            + self.pet_alive(&own)
    }

    /// What a pet of the skill is worth, and how many of them there are
    /// at once at this level.
    fn pet(&self, node: &SkillNode, level: u32) -> (f32, f32) {
        let at = (level as usize).min(node.pets.len().max(1)).saturating_sub(1);
        let limit = node.pets.get(at).copied().unwrap_or(1.0);
        // One that lasts some seconds is there as often as it is called.
        let kept = match node.lasts > 0.0 && node.cooldown > 0.0 {
            true => limit.min(node.lasts / node.cooldown),
            false => limit,
        };
        // What a level gives the creature, where the game says it.
        let own = match node
            .creature
            .get((level as usize).min(node.creature.len().max(1)).saturating_sub(1))
        {
            Some(stats) => {
                let mut own = Stats::default();
                for (field, amount) in stats.iter() {
                    own.add(&format!("{}{field}", crate::damage::PET_PREFIX), amount);
                }
                self.pets.score(&own) + self.pet_alive(&own)
            }
            None => PET_LEVEL * level as f32,
        };
        (PET + own, kept)
    }

    /// What hits with a weapon count for the build: all, part or nothing.
    fn weapon_share(&self) -> f32 {
        let weapons = |source: Source| matches!(source, Source::Melee | Source::Ranged);
        if weapons(self.answers.source) {
            1.0
        } else if self.answers.second_source.is_some_and(weapons) {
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
                None => BESIDE_PETS,
            }
        } else {
            1.0
        }
    }

    /// What staying alive is worth in these values.
    pub fn alive(&self, stats: &Stats) -> f32 {
        let enemy = |field: &str| stats.get(&format!("{}{field}", crate::skills::ENEMY_PREFIX));
        // What the enemy's damage loses, and what the character resists.
        // A share absorbed of every hit is the same to the character.
        let weaker = stats.get("offensiveTotalDamageReductionPercentMin")
            + enemy("offensiveTotalDamageReductionPercentMin")
            + stats.get("damageAbsorptionPercent");
        let resisted: f32 = RESISTANCES
            .iter()
            .map(|(field, worth)| worth * stats.get(field).max(0.0))
            .sum();
        let ways: f32 = WAYS
            .iter()
            .map(|way| {
                let share = if *way == self.answers.survive {
                    1.0
                } else if Some(*way) == self.answers.second_survive {
                    SECOND_WAY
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
            .sum();
        let content = match self.answers.content {
            Content::Farming => 1.0,
            Content::Hard => HARD,
        };
        content * ALIVE * (ways + OTHER * (3.0 * weaker + resisted))
    }

    /// The share of the time a skill that fires at low health can fire.
    fn ready(node: &SkillNode) -> f32 {
        match node.duration > 0.0 {
            true => node.duration / (node.duration + node.cooldown),
            false => READY,
        }
    }

    /// What these values do to the enemy and to the hits that count more
    /// than a bonus: crit damage, the resistance the enemy loses to the
    /// damage of the build, the defensive ability it loses.
    fn offence(&self, stats: &Stats) -> f32 {
        self.own_share() * CRIT * stats.get("offensiveCritDamageModifier") + self.weakened(stats)
    }

    /// What the enemy loses by these values: it helps every hit of the
    /// build, the pets' as well as the character's.
    fn weakened(&self, stats: &Stats) -> f32 {
        let lost: f32 = DamageType::ALL
            .iter()
            .map(|kind| self.asked(*kind) * kind.resistance_reduction(stats))
            .sum();
        let enemy = |field: &str| stats.get(&format!("{}{field}", crate::skills::ENEMY_PREFIX));
        let shred = stats.get("offensiveSlowDefensiveAbilityMin") + enemy("offensiveSlowDefensiveAbilityMin")
            - enemy("characterDefensiveAbility").min(0.0);
        REDUCTION * lost + SHRED * shred
    }

    /// What the gear changes of the flat damage in these values: more
    /// for a type it turns into the build's, less for one it turns away.
    fn turned(&self, stats: &Stats) -> f32 {
        if self.gear.conversions.is_empty() {
            return 0.0;
        }
        let plain: f32 = DamageType::ALL
            .iter()
            .filter(|kind| **kind != DamageType::Pets)
            .map(|kind| self.asked(*kind) * kind.flat(stats))
            .sum();
        Weights::default().flat_damage * (self.flat(stats) - plain)
    }

    /// What cunning and spirit in these values do for the damage: cunning
    /// for a build that hits with weapons, spirit for one of magic.
    fn attributes(&self, stats: &Stats) -> f32 {
        let weapons = |kind: DamageType| {
            matches!(
                kind,
                DamageType::Physical | DamageType::Pierce | DamageType::InternalTrauma | DamageType::Bleeding
            )
        };
        // Several types share what one alone would count.
        let part = |kinds: &[DamageType], wanted: bool| match kinds.len() {
            0 => 0.0,
            all => kinds.iter().filter(|kind| weapons(**kind) == wanted).count() as f32 / all as f32,
        };
        let share = |wanted: bool| {
            part(&self.answers.damage, wanted) + SECOND * part(&self.answers.second_damage, wanted)
        };
        let cunning = stats.get("characterDexterity");
        let spirit = stats.get("characterIntelligence");
        let defaults = Weights::default();
        cunning * (defaults.offensive_ability * CUNNING_OFFENCE + ATTRIBUTE_DAMAGE * share(true))
            + spirit * ATTRIBUTE_DAMAGE * share(false)
    }

    /// What the damage of the build gains from these values.
    pub fn damage(&self, stats: &Stats) -> f32 {
        let own = self.main.score(stats)
            + self.second.as_ref().map_or(0.0, |goal| SECOND * goal.pace(stats))
            + CRIT * stats.get("offensiveCritDamageModifier")
            + self.attributes(stats)
            + self.turned(stats);
        self.own_share() * own
            + self.pet_share() * PET_BONUS * (self.pets.score(stats) + self.pet_alive(stats))
            + self.weakened(stats)
    }

    /// The weighted sum of values that are simply there: a passive skill,
    /// an aura, a devotion star.
    pub fn stats(&self, stats: &Stats) -> f32 {
        self.damage(stats) + self.alive(stats)
    }

    /// The job of a skill that is pressed; `None` for one that is simply
    /// there: a passive, an aura, a modifier, a form, a buff kept up.
    /// Whether what these values deal most of is a damage type the
    /// answers name, by itself or by what the gear turns it into. True
    /// for values that deal nothing by themselves.
    fn named(&self, stats: &Stats) -> bool {
        let most = DamageType::ALL
            .iter()
            .map(|kind| (kind.flat(stats), *kind))
            .filter(|(flat, _)| *flat > 0.0)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match most {
            Some((_, kind)) => self.flat_share(kind) > OTHER_TYPE,
            None => true,
        }
    }

    pub fn job(&self, node: &SkillNode) -> Option<Job> {
        // The attack the player named is the one that is held down, and
        // no other is.
        let named = self.answers.main_attack.as_deref();
        if node.kind == SkillKind::Attack && named.is_some_and(|name| node.name.eq_ignore_ascii_case(name)) {
            return Some(Job::Main);
        }
        let node = &*self.fitted(node, None);
        let top = node.max_level.saturating_sub(1) as usize;
        let stats = node.stats.get(top)?;
        let weapon = node.weapon_damage.get(top).copied().unwrap_or(0.0);
        let heals = stats
            .iter()
            .any(|(field, amount)| amount > 0.0 && field.starts_with("skillLife"));
        let weakens = stats
            .iter()
            .any(|(field, _)| field.starts_with(crate::skills::ENEMY_PREFIX));
        let flat: f32 = DamageType::ALL.iter().map(|kind| kind.flat(stats)).sum();
        match node.kind {
            SkillKind::Attack if node.moves => Some(Job::Movement),
            SkillKind::Attack if weapon <= 0.0 && flat <= 0.0 && weakens => Some(Job::Debuff),
            SkillKind::Attack if weapon <= 0.0 && flat <= 0.0 && heals => Some(Job::Heal),
            SkillKind::Attack => {
                let swings = weapon > 0.0;
                let wanted = match self.answers.source {
                    Source::Melee | Source::Ranged => swings,
                    Source::Spells => !swings,
                    Source::Pets => false,
                };
                // What reaches around its target is for the area, and
                // the attack that is held down deals a type the build
                // names: a skill of another type is an attack beside it.
                let held = named.is_none() && wanted && node.cooldown < 1.0 && node.radius <= 0.0;
                Some(match held && self.named(stats) {
                    true => Job::Main,
                    false => Job::Second,
                })
            }
            SkillKind::Buff if !node.gives.is_empty() => None,
            SkillKind::Buff if node.duration >= KEPT_UP || (node.duration == 0.0 && node.cooldown == 0.0) => {
                None
            }
            SkillKind::Buff if heals || self.alive(stats) > self.damage(stats) => Some(Job::Heal),
            SkillKind::Buff if weakens => Some(Job::Debuff),
            // What deals damage itself is an attack beside the main one.
            SkillKind::Buff if node.summon || flat > 0.0 => Some(Job::Second),
            SkillKind::Buff => Some(Job::Buff),
            _ => None,
        }
    }

    /// True for the skill that lets the build hold its two one-handed
    /// weapons; never for a build with other weapons.
    pub fn holds(&self, node: &SkillNode) -> bool {
        self.answers.weapons == WeaponSetup::Dual
            && match self.answers.source {
                Source::Ranged => node.lets_dual_ranged,
                _ => node.lets_dual,
            }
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

    /// The skill as the gear makes it: with what an item gives this skill
    /// alone, the wait it changes, and the damage it turns into another
    /// type for the skill and for what hangs on it.
    fn fitted<'n>(&self, node: &'n SkillNode, base: Option<&SkillNode>) -> std::borrow::Cow<'n, SkillNode> {
        let own: Vec<&crate::gear::SkillChange> = self
            .gear
            .changes
            .iter()
            .filter(|change| change.record == node.record)
            .collect();
        let turns: Vec<(DamageType, DamageType, f32)> = self
            .gear
            .changes
            .iter()
            .filter(|change| {
                change.record == node.record || base.is_some_and(|base| change.record == base.record)
            })
            .flat_map(|change| change.conversions.iter().copied())
            .collect();
        if own.is_empty() && turns.is_empty() {
            return std::borrow::Cow::Borrowed(node);
        }
        let mut made = node.clone();
        for change in own {
            for stats in &mut made.stats {
                stats.add_all(&change.stats);
            }
            made.cooldown = (made.cooldown + change.cooldown).max(0.0);
        }
        for stats in &mut made.stats {
            for (from, to, percent) in &turns {
                from.turn(*to, percent / 100.0, stats);
            }
        }
        std::borrow::Cow::Owned(made)
    }

    /// How well an attack fits the damage source of the build: one that
    /// swings the weapon, or one that does not.
    fn fit(&self, swings: bool) -> f32 {
        let wanted = |source: Source| match source {
            Source::Melee | Source::Ranged => swings,
            Source::Spells => !swings,
            Source::Pets => false,
        };
        if wanted(self.answers.source) {
            1.0
        } else if self.answers.second_source.is_some_and(wanted) {
            SECOND
        } else {
            OFF_SOURCE
        }
    }

    /// What an attack of these values is worth when it is pressed: its
    /// flat damage and its share of the weapon's damage, by how well it
    /// fits the damage source, the area and the buttons the answers want.
    fn attack(&self, node: &SkillNode, stats: &Stats, weapon: f32) -> f32 {
        self.attack_every(node, node.cooldown, stats, weapon)
    }

    /// The same for an attack that waits `wait` seconds between two uses.
    fn attack_every(&self, node: &SkillNode, wait: f32, stats: &Stats, weapon: f32) -> f32 {
        self.pressed(node, wait, self.flat(stats), weapon)
    }

    /// The same for flat damage that is counted already.
    fn pressed(&self, node: &SkillNode, wait: f32, flat: f32, weapon: f32) -> f32 {
        let fit = self.fit(weapon > 0.0);
        let reach = match (self.answers.focus, node.radius > 0.0) {
            (Focus::Area, true) => 1.0 + node.radius.min(8.0) / 8.0,
            (Focus::Single, false) => 1.25,
            _ => 1.0,
        };
        // Damage counts by how often it is dealt: a skill without a wait
        // is used again and again, one that waits only when it is ready.
        let often = PACE / wait.max(USE);
        fit * reach * often * (ATTACK_FLAT * flat + WEAPON_DAMAGE * weapon.max(0.0))
    }

    /// What `level` points in the skill are worth to the build; 0 for a
    /// skill the build cannot use.
    pub fn skill(&self, node: &SkillNode, level: u32) -> f32 {
        self.parts(node, level).total()
    }

    /// The worth of `level` points in the skill, split into what it comes
    /// from.
    pub fn parts(&self, node: &SkillNode, level: u32) -> Parts {
        self.parts_on(node, None, level)
    }

    /// The same for a skill that hangs on `base`: what a modifier gives an
    /// attack in percent counts for that attack alone.
    pub fn parts_on(&self, node: &SkillNode, base: Option<&SkillNode>, level: u32) -> Parts {
        let node = &*self.fitted(node, base);
        let fitted = base.map(|base| self.fitted(base, None));
        let base = fitted.as_deref();
        let mut parts = self.sized(node, base, level);
        // A heal, an aura or a debuff is there with its first point.
        if level > 0 && level < node.max_level && Self::effect(node) {
            let full = self.sized(node, base, node.max_level);
            parts.presence = PRESENCE * (full.bonus + full.alive + full.saves).max(0.0);
        } else if level > 0 && Self::effect(node) {
            // At its full size the share is part of what it is worth.
            let shift = PRESENCE * (parts.bonus + parts.alive + parts.saves).max(0.0);
            parts.presence = shift;
        }
        parts
    }

    /// True for a skill whose first point brings an effect that is then
    /// there: a heal, an aura, something pressed now and then, a debuff.
    fn effect(node: &SkillNode) -> bool {
        matches!(node.kind, SkillKind::Aura | SkillKind::Buff)
            || node.stats.first().is_some_and(|stats| {
                stats.iter().any(|(field, amount)| {
                    amount != 0.0
                        && (field.starts_with(crate::skills::ENEMY_PREFIX) || field.starts_with("skillLife"))
                })
            })
    }

    /// The worth of `level` points by the size of what the skill gives.
    fn sized(&self, node: &SkillNode, base: Option<&SkillNode>, level: u32) -> Parts {
        let mut parts = Parts::default();
        if level == 0 || !self.usable(node) {
            return parts;
        }
        // The levels of the gear come on top of the points.
        let level = level.saturating_add(self.gear.levels(&node.record));
        let at = (level as usize).min(node.stats.len().max(1)).saturating_sub(1);
        let Some(stats) = node.stats.get(at) else {
            return parts;
        };
        let weapon = node.weapon_damage.get(at).copied().unwrap_or(0.0);
        parts.buttons = match (self.answers.buttons, node.kind) {
            (..=3, SkillKind::Passive | SkillKind::Aura) => 1.2,
            (6.., SkillKind::Attack | SkillKind::Buff) => 1.2,
            _ => 1.0,
        };
        match node.kind {
            // Flat damage of an attack is dealt when it is pressed; what
            // else it has (a debuff, a bonus while it lasts) is simply there.
            // What a summon with the character's damage deals, it deals
            // itself when it is set down: no bonus to the other hits.
            SkillKind::Attack => {
                parts.pressed = self.attack(node, stats, weapon);
                parts.bonus = self.offence(stats);
                parts.alive = self.alive(stats);
            }
            SkillKind::Buff if node.summon => {
                parts.pressed = self.attack(node, stats, weapon);
                parts.bonus = self.offence(stats);
                parts.alive = self.alive(stats);
            }
            // A pet is worth what the build makes of pets: nothing for a
            // build without them.
            // It counts by how many pets it keeps at once.
            SkillKind::Pet => {
                let (worth, kept) = self.pet(node, level);
                parts.pets = self.pet_share() * (kept * worth + self.stats(stats));
            }
            // A modifier that adds pets counts by the pets it adds.
            SkillKind::Modifier
                if !node.pets.is_empty() && base.is_some_and(|base| base.kind == SkillKind::Pet) =>
            {
                let worth = base.map_or(0.0, |base| self.pet(base, base.max_level).0);
                let added = node.pets.get(at).or(node.pets.last()).copied().unwrap_or(0.0);
                parts.pets = self.pet_share() * added * worth;
            }
            // What comes with a hit that takes the place of a weapon hit
            // now and then is there for that share of the hits, and only
            // for a build that hits with weapons.
            SkillKind::Passive if !node.share_of_hits.is_empty() => {
                let share = node.share_of_hits.get(at).or(node.share_of_hits.last());
                let hits = share.copied().unwrap_or(0.0) * self.weapon_share();
                parts.bonus = hits * self.damage(stats);
                parts.alive = hits * self.alive(stats);
                parts.pressed = self.attack(node, &Stats::default(), weapon);
            }
            SkillKind::Passive | SkillKind::Aura | SkillKind::Buff => {
                parts.bonus = self.damage(stats);
                parts.alive = self.alive(stats);
                parts.pressed = self.attack(node, &Stats::default(), weapon);
            }
            // What a pet learns counts by what it does. An aura of the
            // pet the character has as well; what it puts on the enemy
            // helps every hit. All of it is there while the pet lives: a
            // build that does nothing for pets does not count on it.
            SkillKind::PetModifier if self.pet_share() <= 0.0 => {}
            SkillKind::PetModifier => {
                parts.pets =
                    self.pet_share() * (PET_SKILL * level as f32 + self.pet_skill(node, stats, weapon));
                let mut enemy = Stats::default();
                for (field, amount) in stats.iter() {
                    if field.starts_with(crate::skills::ENEMY_PREFIX) {
                        enemy.add(field, amount);
                    }
                }
                let felt = if node.shared { stats } else { &enemy };
                let own =
                    self.main.score(felt) + self.second.as_ref().map_or(0.0, |goal| SECOND * goal.pace(felt));
                parts.bonus = self.pet_share() * (self.own_share() * own + self.weakened(felt));
                parts.alive = self.pet_share() * self.alive(felt);
            }
            // A modifier adds to the skill it hangs on: flat damage and
            // weapon damage count as that skill's do.
            // What it gives an attack in percent and in crit damage, that
            // attack has and no other: it counts by what the attack deals
            // when it is full. What it does to the enemy helps every hit.
            SkillKind::Modifier | SkillKind::Transmuter
                if base.is_some_and(|base| base.kind == SkillKind::Attack) =>
            {
                let full = base.map_or(0.0, |base| {
                    let top = (base.max_level as usize)
                        .min(base.stats.len().max(1))
                        .saturating_sub(1);
                    let weapon = base.weapon_damage.get(top).copied().unwrap_or(0.0);
                    base.stats
                        .get(top)
                        .map_or(0.0, |stats| self.attack(base, stats, weapon))
                });
                let more = self.percent(stats) + stats.get("offensiveCritDamageModifier");
                // What it adds is dealt as often as the attack is used.
                let wait = base.map_or(0.0, |base| base.cooldown) + node.cooldown;
                parts.pressed = self.attack_every(node, wait, stats, weapon) + full * more / 100.0;
                // What else it gives, the character has: speed, offensive
                // ability, attributes, what the enemy loses.
                let mut rest = Stats::default();
                for (field, amount) in stats.iter() {
                    let of_the_attack = field.starts_with("offensive")
                        && ![
                            "ResistanceReduction",
                            "SlowDefensiveAbility",
                            "TotalDamageReduction",
                        ]
                        .iter()
                        .any(|kept| field.contains(kept));
                    if !of_the_attack {
                        rest.add(field, amount);
                    }
                }
                // The character has it while the attack is used: it counts
                // by how the attack fits the build.
                let used = base.map_or(1.0, |base| {
                    let top = (base.max_level as usize)
                        .min(base.weapon_damage.len().max(1))
                        .saturating_sub(1);
                    self.fit(base.weapon_damage.get(top).copied().unwrap_or(0.0) > 0.0)
                });
                parts.bonus = used * self.damage(&rest);
                parts.alive = used * self.alive(stats);
            }
            SkillKind::Modifier | SkillKind::Transmuter => {
                let pressed = self.attack(node, stats, weapon);
                if self.stats(stats) >= pressed {
                    parts.bonus = self.damage(stats);
                    parts.alive = self.alive(stats);
                } else {
                    parts.pressed = pressed;
                }
            }
        }
        // The attack that is held down counts more than anything else,
        // whatever damage type it deals, and so does what hangs on it.
        let held = |attack: &SkillNode| self.job(attack) == Some(Job::Main);
        if node.kind == SkillKind::Attack && held(node) {
            let every: f32 = DamageType::ALL.iter().map(|kind| kind.flat(stats)).sum();
            parts.pressed = MAIN_ATTACK * self.pressed(node, node.cooldown, every, weapon);
        } else if base.is_some_and(held) {
            parts.pressed *= MAIN_ATTACK;
        }
        // What a pressed skill gives while it lasts is there for the share
        // of the time it lasts; what it heals at once is not.
        let pressed = matches!(node.kind, SkillKind::Attack | SkillKind::Buff) && node.gives.is_empty();
        if pressed && !node.low_health && node.duration > 0.0 && node.cooldown > node.duration {
            let lasts = node.duration / node.cooldown;
            let mut heal = Stats::default();
            for (field, amount) in stats.iter() {
                if field.starts_with("skillLife") {
                    heal.add(field, amount);
                }
            }
            let at_once = self.alive(&heal).min(parts.alive);
            parts.alive = at_once + lasts * (parts.alive - at_once);
            parts.bonus *= lasts;
        }
        // What fires when the health is low is on only then, and then it
        // is what keeps the character alive.
        if node.low_health {
            let ready = Self::ready(node);
            parts.saves = EMERGENCY * ready * parts.alive;
            parts.alive = 0.0;
            parts.bonus *= ready;
        }
        // A form is what the attacks it gives do: the best of them counts.
        parts.form = node
            .gives
            .iter()
            .map(|given| self.skill(given, level))
            .fold(0.0, f32::max);
        parts
    }

    /// What keeps the worth of a skill low for this build, in words; empty
    /// when nothing about the skill is at odds with the answers.
    pub fn odds(&self, node: &SkillNode) -> Vec<String> {
        let node = &*self.fitted(node, None);
        let mut odds = Vec::new();
        if !self.usable(node) {
            odds.push("the build cannot use it with its weapons".to_string());
            return odds;
        }
        let top = node.max_level.saturating_sub(1) as usize;
        let stats = node.stats.get(top);
        let weapon = node.weapon_damage.get(top).copied().unwrap_or(0.0);
        match node.kind {
            SkillKind::Pet | SkillKind::PetModifier => {
                if self.pet_share() == 0.0 {
                    odds.push("pets are no damage source of this build".to_string());
                }
                return odds;
            }
            SkillKind::Attack => {
                let swings = weapon > 0.0;
                let wanted = |source: Source| match source {
                    Source::Melee | Source::Ranged => swings,
                    Source::Spells => !swings,
                    Source::Pets => false,
                };
                // A debuff or a way to the enemy is no damage source at all.
                let deals = matches!(self.job(node), Some(Job::Main | Job::Second));
                if deals && !wanted(self.answers.source) && !self.answers.second_source.is_some_and(wanted) {
                    odds.push(match swings {
                        true => {
                            "it hits with the weapon, which is no damage source of this build".to_string()
                        }
                        false => "it is a spell, which is no damage source of this build".to_string(),
                    });
                }
                if node.cooldown >= 4.0 {
                    odds.push(format!("it waits {} s between two uses", node.cooldown.round()));
                }
            }
            _ => {}
        }
        // The damage it deals itself, against the damage the build is about.
        if let Some(stats) = stats {
            let asked: Vec<DamageType> = self
                .answers
                .damage
                .iter()
                .chain(&self.answers.second_damage)
                .copied()
                .collect();
            let own = DamageType::ALL.iter().map(|kind| (kind.flat(stats), *kind)).fold(
                None,
                |best: Option<(f32, DamageType)>, (flat, kind)| match best {
                    Some((most, _)) if most >= flat => best,
                    _ => (flat > 0.0).then_some((flat, kind)),
                },
            );
            if let Some((_, kind)) = own
                && !asked.contains(&kind)
                && self.flat_share(kind) <= OTHER_TYPE
                && asked.iter().all(|kind| kind.flat(stats) <= 0.0)
            {
                odds.push(format!(
                    "it deals {} damage, which counts half: the build is about {}",
                    kind.name(),
                    self.answers.damage_names()
                ));
            }
        }
        odds
    }

    /// What the celestial power of a star is worth: an attack that fires
    /// by itself now and then.
    pub fn power(&self, stats: &Stats, weapon: f32, low_health: bool) -> f32 {
        let alive = match low_health {
            true => EMERGENCY * READY * self.alive(stats),
            false => self.alive(stats),
        };
        let flat = self.flat(stats);
        self.own_share()
            * (SECOND * (ATTACK_FLAT * flat + WEAPON_DAMAGE * weapon.max(0.0))
                + CRIT * stats.get("offensiveCritDamageModifier")
                + self.weakened(stats))
            + alive
    }
}
