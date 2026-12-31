//! The skill goal: bonus levels to the skills a character has points in.
//!
//! Items raise skills in three ways: one skill, all skills of a mastery, or
//! all skills. These bonuses are kept among the summed item values under
//! names of their own, so that affixes, components and set bonuses carry
//! them like any other value. The bonuses to pets are kept the same way.

use std::collections::BTreeMap;

use crate::Result;
use crate::arz::{Record, normalize};
use crate::character::Character;
use crate::game::GameData;
use crate::item::Stats;

/// The field of the bonus levels to all skills.
const ALL_SKILLS: &str = "skill:*";

/// Where the skills of the masteries lie in the database.
const MASTERY_SKILLS: &str = "records/skills/playerclass";

/// How many records a skill may point through to the one with its name and levels.
const MAX_HOPS: usize = 4;

/// The field of the bonus levels to one skill.
fn skill_field(record: &str) -> String {
    format!("skill:{}", normalize(record))
}

/// The field of the bonus levels to all skills of the mastery that the
/// record of a skill or mastery belongs to.
fn mastery_field(record: &str) -> String {
    let record = normalize(record);
    let folder = record.rsplit_once('/').map_or("", |(folder, _)| folder);
    format!("mastery:{folder}")
}

/// The bonus levels summed item values give to the skill of a record:
/// to it alone, to its mastery and to all skills.
pub fn bonus_levels(stats: &Stats, record: &str) -> f32 {
    stats.get(&skill_field(record)) + stats.get(&mastery_field(record)) + stats.get(ALL_SKILLS)
}

/// A skill of the character that bonus levels can still raise.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillTarget {
    pub name: String,
    /// The field with the bonus levels to this skill alone.
    field: String,
    /// The field with the bonus levels to all skills of its mastery.
    mastery: String,
    /// The points the character put into the skill; one bonus level counts this much.
    pub weight: f32,
    /// The bonus levels that count: up to the highest level the skill can reach.
    pub room: f32,
    /// True for a form: a skill that gives attacks of its own.
    pub form: bool,
    /// True for a skill that fires with a default weapon attack.
    pub pool: bool,
}

/// What "skills" means for one run.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkillGoal {
    /// The skills that count.
    pub skills: Vec<SkillTarget>,
    /// The name of every skill the character has points in, by its record.
    pub names: BTreeMap<String, String>,
}

/// The goal of a run that does not look at skills.
pub static NO_SKILLS: SkillGoal = SkillGoal {
    skills: Vec::new(),
    names: BTreeMap::new(),
};

impl SkillGoal {
    /// The goal for a build that holds this attack down: a level to it
    /// counts 250 % where a level to another skill counts 200 %.
    pub fn holding(mut self, attack: Option<&str>) -> Self {
        for skill in &mut self.skills {
            if attack.is_some_and(|name| skill.name.eq_ignore_ascii_case(name)) {
                skill.weight *= crate::damage::MAIN_ATTACK;
            }
        }
        self
    }

    /// The goal for a build in this stance: a form has no default weapon
    /// attack, so what fires with one counts for nothing in a form, and a
    /// build that fights with its weapons has nothing of a form.
    pub fn in_stance(mut self, stance: Option<&str>) -> Self {
        self.skills.retain(|skill| match stance {
            Some(_) => !skill.pool,
            None => !skill.form,
        });
        self
    }

    /// A goal with the given skills as `(record, name, points, room)`.
    pub fn of(skills: &[(&str, &str, u32, u32)]) -> Self {
        let mut goal = Self::default();
        for (record, name, points, room) in skills {
            goal.names.insert(normalize(record), name.to_string());
            if *room > 0 {
                goal.skills.push(SkillTarget {
                    name: name.to_string(),
                    field: skill_field(record),
                    mastery: mastery_field(record),
                    weight: *points as f32,
                    room: *room as f32,
                    form: false,
                    pool: false,
                });
            }
        }
        goal
    }

    /// The bonus levels the summed item values give to each skill that
    /// counts, before any limit.
    pub fn levels(&self, stats: &Stats) -> Vec<f32> {
        let all = stats.get(ALL_SKILLS);
        self.skills
            .iter()
            .map(|skill| stats.get(&skill.field) + stats.get(&skill.mastery) + all)
            .collect()
    }

    /// The weighted sum of the bonus levels of a whole set, each skill up to
    /// its highest level; higher is better.
    pub fn score(&self, levels: &[f32]) -> f32 {
        self.skills
            .iter()
            .zip(levels)
            .map(|(skill, level)| skill.weight * level.min(skill.room))
            .sum()
    }
}

/// The fields of damage a skill absorbs: a share of every hit, and points.
pub const ABSORPTION: [&str; 2] = ["damageAbsorptionPercent", "damageAbsorption"];

/// Before the field of a value that a skill puts on the enemy, not on the
/// character: what a debuff takes from resistances and defensive ability.
pub const ENEMY_PREFIX: &str = "enemy:";

impl GameData {
    /// Adds what a skill record gives, like [`Self::add_stats`]; the values
    /// of a debuff go to the enemy, under [`ENEMY_PREFIX`].
    pub fn add_skill_stats(&self, stats: &mut Stats, record: &Record, index: usize) -> Result<()> {
        let debuff = record.number("debufSkill") > 0.0
            || record.text("Class").is_some_and(|class| class.contains("Debuf"));
        if !debuff {
            // What a skill takes off every hit the character suffers has
            // no stat prefix of its own.
            for field in ABSORPTION {
                let values = record.numbers(field);
                stats.add(field, values.get(index).or(values.last()).copied().unwrap_or(0.0));
            }
            return self.add_stats_at(stats, record, index, index);
        }
        let mut enemy = Stats::default();
        self.add_stats_at(&mut enemy, record, index, index)?;
        for (field, value) in enemy.iter() {
            stats.add(&format!("{ENEMY_PREFIX}{field}"), value);
        }
        Ok(())
    }

    /// Adds what a record gives to summed item values: its own values, its
    /// bonus levels to skills and its bonuses to pets. `index` is the number
    /// of the value to take where a field has several.
    pub fn add_stats(&self, stats: &mut Stats, record: &Record, index: usize) -> Result<()> {
        self.add_stats_at(stats, record, index, 0)
    }

    /// The same; `pet_level` is the number of the value to take from a bonus
    /// to pets that names no level: a skill gives its pets more with
    /// every level of its own, an item has one value.
    fn add_stats_at(&self, stats: &mut Stats, record: &Record, index: usize, pet_level: usize) -> Result<()> {
        stats.add_record(record, index);
        let level = |field: String| {
            let values = record.numbers(&field);
            values.get(index).or(values.last()).copied().unwrap_or(0.0)
        };
        for n in 1..=5 {
            if let Some(skill) = record.text(&format!("augmentSkillName{n}")) {
                stats.add(&skill_field(skill), level(format!("augmentSkillLevel{n}")));
            }
        }
        for n in 1..=3 {
            if let Some(mastery) = record.text(&format!("augmentMasteryName{n}")) {
                stats.add(&mastery_field(mastery), level(format!("augmentMasteryLevel{n}")));
            }
        }
        stats.add(ALL_SKILLS, level("augmentAllLevel".to_string()));
        // A set names from how many pieces on its pets get the bonus: 0 is
        // not yet, 1 the first value of the bonus record. Items name nothing.
        let granted = record
            .get("petBonusLevel")
            .map(|_| level("petBonusLevel".to_string()));
        if granted != Some(0.0)
            && let Some(name) = record.text("petBonusName")
            && let Some(pets) = self.db.record(name)?
        {
            let mut bonus = Stats::default();
            bonus.add_record(
                &pets,
                granted.map_or(pet_level, |level| (level as usize).saturating_sub(1)),
            );
            for (field, amount) in bonus.iter() {
                stats.add(&format!("{}{field}", crate::damage::PET_PREFIX), amount);
            }
        }
        Ok(())
    }

    /// The skill goal of a character: every skill of a mastery it has points
    /// in. `None` when the savegame does not tell the skills.
    pub fn skill_goal(&self, character: &Character) -> Result<Option<SkillGoal>> {
        let Some(skills) = &character.skills else {
            return Ok(None);
        };
        let mut goal = SkillGoal::default();
        for skill in skills {
            let key = normalize(&skill.record);
            if !key.starts_with(MASTERY_SKILLS) {
                continue;
            }
            let Some((name, highest)) = self.skill_levels(&key)? else {
                continue;
            };
            goal.names.insert(key.clone(), name.clone());
            let room = highest.saturating_sub(skill.level);
            if room > 0 {
                let record = self.db.record(&key)?;
                let class = record.as_ref().and_then(|record| record.text("Class"));
                goal.skills.push(SkillTarget {
                    name,
                    field: skill_field(&key),
                    mastery: mastery_field(&key),
                    weight: skill.level as f32,
                    room: room as f32,
                    form: record
                        .as_ref()
                        .is_some_and(|record| !record.texts("grantedSkills").is_empty()),
                    pool: class.is_some_and(|class| class.starts_with("Skill_WPAttack")),
                });
            }
        }
        Ok(Some(goal))
    }

    /// The name of a skill and the highest level bonuses can bring it to.
    /// Buffs and pet skills keep both in a record the skill points to.
    /// `None` for a mastery or a record that is no skill.
    fn skill_levels(&self, record: &str) -> Result<Option<(String, u32)>> {
        let mut name = record.to_string();
        for _ in 0..MAX_HOPS {
            let Some(skill) = self.db.record(&name)? else {
                return Ok(None);
            };
            if skill.text("Class") == Some("Skill_Mastery") {
                return Ok(None);
            }
            if let Some(tag) = skill.text("skillDisplayName") {
                return Ok(Some((self.text(tag), skill.number("skillUltimateLevel") as u32)));
            }
            match skill.text("buffSkillName").or(skill.text("petSkillName")) {
                Some(next) => name = next.to_string(),
                None => return Ok(None),
            }
        }
        Ok(None)
    }
}
