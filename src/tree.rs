//! The skill trees of the masteries, as the game database has them.

use crate::Result;
use crate::arz::Record;
use crate::game::GameData;
use crate::item::Stats;

/// The mastery level each tier of skills asks for; tier 1 comes first.
pub const TIER_LEVELS: [u32; 9] = [1, 5, 10, 15, 20, 25, 32, 40, 50];

/// The weapon flags a skill record can carry: with one or more of them
/// set, the skill works only with such a weapon.
pub const WEAPON_FLAGS: [&str; 14] = [
    "Axe", "Mace", "Sword", "Dagger", "Scepter", "Axe2h", "Mace2h", "Sword2h", "Spear2h", "Ranged1h",
    "Ranged2h", "Shield", "Offhand", "Spear",
];

/// What kind of thing a skill is for a build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkillKind {
    /// Pressed to deal damage.
    #[default]
    Attack,
    /// Always on once it has a point.
    Passive,
    /// Switched on once and left on.
    Aura,
    /// Pressed now and then for a buff or a debuff.
    Buff,
    /// Summons a pet.
    Pet,
    /// Changes the skill it hangs on, at no cost of its own to use.
    Modifier,
    /// Changes how the skill it hangs on works; one point, on or off.
    Transmuter,
    /// Gives the pet it hangs on a skill of its own.
    PetModifier,
}

/// True for a skill that gives nothing but values on the enemy.
fn on_enemy(node: &SkillNode) -> bool {
    node.stats.first().is_some_and(|stats| {
        let mut fields = stats.iter().peekable();
        fields.peek().is_some() && fields.all(|(field, _)| field.starts_with(crate::skills::ENEMY_PREFIX))
    })
}

impl SkillKind {
    /// The kind behind the class of a skill record.
    pub fn of(class: &str) -> Self {
        // An attack that leaves something behind for a while is an attack.
        if class.starts_with("Skill_BuffAttack") {
            Self::Attack
        } else if class.contains("Transmuter") {
            Self::Transmuter
        } else if class.contains("PetModifier") {
            Self::PetModifier
        } else if class == "Skill_Modifier"
            || class == "Skill_ProjectileModifier"
            || class.starts_with("SkillSecondary_")
        {
            Self::Modifier
        } else if class.contains("SpawnPet") {
            Self::Pet
        } else if class.starts_with("Skill_Passive")
            || class.starts_with("Skill_WPAttack")
            || class == "SkillBuff_Passive"
        {
            Self::Passive
        } else if class.ends_with("Toggled") {
            Self::Aura
        } else if class.starts_with("Skill_Buff")
            || class.starts_with("SkillBuff_")
            || class == "Skill_DispelMagic"
            || class == "Skill_Shapeshift"
        {
            Self::Buff
        } else {
            Self::Attack
        }
    }
}

/// One skill of a mastery.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkillNode {
    /// The database record of the skill.
    pub record: String,
    pub name: String,
    pub kind: SkillKind,
    /// 1 to 9; [`TIER_LEVELS`] says which mastery level that asks for.
    pub tier: u32,
    /// The most points the skill takes.
    pub max_level: u32,
    /// The skill this one hangs on and that needs a point first, as an
    /// index into the skills of the mastery.
    pub parent: Option<usize>,
    /// What the skill gives at each level, the first level first; with the
    /// values of its buff and of what it gives to pets.
    pub stats: Vec<Stats>,
    /// The share of the weapon's damage an attack deals, in percent, by level.
    pub weapon_damage: Vec<f32>,
    /// The seconds between two uses.
    pub cooldown: f32,
    /// How far around its target the skill reaches, in metres.
    pub radius: f32,
    /// The weapon flags of the record that are set; empty: any weapon.
    pub weapons: Vec<&'static str>,
    /// Works only with two one-handed weapons.
    pub dual_only: bool,
    /// Lets the character hold two one-handed melee weapons: the passive
    /// skill of a mastery that works only with them.
    pub lets_dual: bool,
    /// The same for two one-handed ranged weapons.
    pub lets_dual_ranged: bool,
    /// Only one skill of this kind can be on at a time.
    pub exclusive: bool,
    /// The attacks a form gives for no point; they have the form's level.
    pub gives: Vec<SkillNode>,
    /// Fires by itself when the health of the character falls low.
    pub low_health: bool,
    /// For a skill that takes the place of a weapon hit now and then:
    /// the share of the hits it takes at each level, of 1. Empty for
    /// every other skill.
    pub share_of_hits: Vec<f32>,
    /// The seconds it lasts once it is on; 0 when it has no end.
    pub duration: f32,
    /// Carries the character to the enemy: a charge, a leap, a blink.
    pub moves: bool,
    /// Other skills it can hang on instead of `parent`: a modifier of
    /// two forms hangs on the one that is on.
    pub also: Vec<usize>,
    /// Sets something down that fights with the character's damage: a
    /// totem, a trap, a guardian. Its values are what that deals.
    pub summon: bool,
    /// How many pets a summoning skill keeps at once at each level, or
    /// how many a modifier adds to them. Empty for every other skill.
    pub pets: Vec<f32>,
    /// For a summoning skill: what the creature's own passives give it
    /// at each level of the skill. Empty when it has none.
    pub creature: Vec<Stats>,
    /// The seconds a pet lasts; 0 when it stays until it dies.
    pub lasts: f32,
    /// For a skill of a pet: an aura, which the character and the other
    /// pets around it have as well.
    pub shared: bool,
}

impl SkillNode {
    /// The mastery level the skill asks for.
    pub fn mastery_level(&self) -> u32 {
        let tier = self.tier.clamp(1, TIER_LEVELS.len() as u32);
        TIER_LEVELS
            .get((tier as usize).saturating_sub(1))
            .copied()
            .unwrap_or(1)
    }
}

/// A mastery with its skills.
#[derive(Debug, Clone, PartialEq)]
pub struct Mastery {
    /// The database record of the mastery bar.
    pub record: String,
    pub name: String,
    /// The most points the bar takes.
    pub max_level: u32,
    /// What the bar gives at each level, the first level first.
    pub bar: Vec<Stats>,
    /// The skills in the order of the game's tree.
    pub skills: Vec<SkillNode>,
}

fn at(values: &[f32], index: usize) -> f32 {
    values.get(index).or(values.last()).copied().unwrap_or(0.0)
}

impl GameData {
    /// The skill points a character gets on reaching each level; the first
    /// entry is for level 2.
    pub fn skill_points(&self) -> Result<Vec<u32>> {
        let levels = self.db.record("records/creatures/pc/playerlevels.dbr")?;
        Ok(levels
            .map(|levels| levels.numbers("skillModifierPoints"))
            .unwrap_or_default()
            .iter()
            .map(|points| *points as u32)
            .collect())
    }

    /// The masteries of the game with their skills.
    pub fn masteries(&self) -> Result<Vec<Mastery>> {
        let mut masteries = Vec::new();
        for number in 1..=30 {
            let tree = format!("records/skills/playerclass{number:02}/_classtree_class{number:02}.dbr");
            let Some(tree) = self.db.record(&tree)? else {
                continue;
            };
            let mut mastery: Option<Mastery> = None;
            let mut skills: Vec<SkillNode> = Vec::new();
            // The skills among them that are summons with the character's damage.
            let mut summons: Vec<usize> = Vec::new();
            // The modifiers that name the skills they hang on, by their place.
            let mut hangs: Vec<(usize, Vec<String>)> = Vec::new();
            // The skills a form brings along: they follow its level.
            let mut granted: Vec<String> = Vec::new();
            for slot in 1..=99 {
                if let Some(name) = tree.text(&format!("skillName{slot}"))
                    && let Some(record) = self.db.record(name)?
                {
                    granted.extend(
                        record
                            .texts("grantedSkills")
                            .into_iter()
                            .map(crate::arz::normalize),
                    );
                }
            }
            for slot in 1..=99 {
                let Some(name) = tree.text(&format!("skillName{slot}")) else {
                    continue;
                };
                // The game's trees name some records more than once, and
                // name skills that another skill gives for no point.
                let known = crate::arz::normalize(name);
                if skills.iter().any(|skill: &SkillNode| skill.record == known) || granted.contains(&known) {
                    continue;
                }
                let Some(record) = self.db.record(name)? else {
                    continue;
                };
                let class = record.text("Class").unwrap_or_default();
                // An aura can keep its name and its levels with its buff,
                // a modifier of a pet with the skill it gives the pet.
                let behind = self.behind(&record)?;
                let of_both = |field: &str| {
                    let own = record.get(field).map(|_| &record);
                    own.or(behind.iter().find(|other| other.get(field).is_some()))
                };
                let max_level =
                    of_both("skillMaxLevel").map_or(1.0, |r| r.number("skillMaxLevel").max(1.0)) as u32;
                let shown = of_both("skillDisplayName")
                    .and_then(|r| r.text("skillDisplayName"))
                    .map(|tag| self.text(tag));
                if class == "Skill_Mastery" {
                    let mut bar = Vec::new();
                    for level in 0..max_level as usize {
                        let mut stats = Stats::default();
                        stats.add_record(&record, level);
                        bar.push(stats);
                    }
                    mastery = Some(Mastery {
                        record: crate::arz::normalize(name),
                        name: shown.unwrap_or_else(|| name.to_string()),
                        max_level,
                        bar,
                        skills: Vec::new(),
                    });
                    continue;
                }
                let Some(shown) = shown else {
                    continue;
                };
                let kind = SkillKind::of(class);
                let parent = match kind {
                    SkillKind::Modifier | SkillKind::Transmuter | SkillKind::PetModifier => {
                        self.parent(&record, &skills)?
                    }
                    _ => None,
                };
                let mut node = self.node(name, shown, kind, parent, &record, max_level)?;
                // What a modifier adds to a debuff is on the enemy, like
                // the debuff itself.
                if matches!(kind, SkillKind::Modifier | SkillKind::Transmuter)
                    && parent.and_then(|at| skills.get(at)).is_some_and(on_enemy)
                {
                    for stats in &mut node.stats {
                        let mut enemy = Stats::default();
                        for (field, amount) in stats.iter() {
                            match field.starts_with(crate::skills::ENEMY_PREFIX) {
                                true => enemy.add(field, amount),
                                false => {
                                    enemy.add(&format!("{}{field}", crate::skills::ENEMY_PREFIX), amount)
                                }
                            }
                        }
                        *stats = enemy;
                    }
                }
                // The other skills it can hang on can come later in the
                // tree: they are looked up when all are read.
                if parent.is_some() {
                    hangs.push((
                        skills.len(),
                        record
                            .texts("skillDependancy")
                            .iter()
                            .map(|named| crate::arz::normalize(named))
                            .collect(),
                    ));
                }
                // A pet grows with the level of its skill by its own passives.
                if kind == SkillKind::Pet {
                    node.creature = self.creature(&record, self.top(&record, &[], max_level))?;
                }
                // A summon that fights with the character's own damage is
                // no pet: it is what its own skills do, pressed now and then.
                if kind == SkillKind::Pet
                    && let Some((stats, radius)) = self.summon(&record, self.top(&record, &[], max_level))?
                {
                    node.kind = SkillKind::Buff;
                    node.creature = Vec::new();
                    node.summon = true;
                    node.stats = stats;
                    node.radius = radius;
                    summons.push(skills.len());
                }
                // What a modifier gives such a summon counts like a
                // modifier of a skill of the character.
                if kind == SkillKind::PetModifier && parent.is_some_and(|parent| summons.contains(&parent)) {
                    node.kind = SkillKind::Modifier;
                }
                for given in record.texts("grantedSkills") {
                    if let Some(record) = self.db.record(given)? {
                        let shown = record
                            .text("skillDisplayName")
                            .map_or_else(|| given.to_string(), |tag| self.text(tag));
                        node.gives.push(self.node(
                            given,
                            shown,
                            SkillKind::Attack,
                            None,
                            &record,
                            max_level,
                        )?);
                    }
                }
                skills.push(node);
            }
            for (at, named) in hangs {
                let parent = skills.get(at).and_then(|skill| skill.parent);
                let also = named
                    .iter()
                    .filter_map(|named| skills.iter().position(|skill| skill.record == *named))
                    .filter(|other| Some(*other) != parent && *other != at)
                    .collect();
                if let Some(skill) = skills.get_mut(at) {
                    skill.also = also;
                }
            }
            if let Some(mut mastery) = mastery {
                mastery.skills = skills;
                masteries.push(mastery);
            }
        }
        Ok(masteries)
    }

    /// What a summon does at each level of its skill, and how far it
    /// reaches, when it fights with the character's damage; `None` for a
    /// pet with damage of its own. Every level has an object of its own,
    /// which names its skills and their levels.
    fn summon(&self, record: &Record, max_level: u32) -> Result<Option<(Vec<Stats>, f32)>> {
        let objects = record.texts("spawnObjects");
        let mut all = Vec::new();
        let mut radius: f32 = 0.0;
        for level in 0..max_level as usize {
            let Some(name) = objects.get(level).or(objects.last()) else {
                return Ok(None);
            };
            let Some(object) = self.db.record(name)? else {
                return Ok(None);
            };
            if object.text("Class") != Some("PetPlayerScaling") {
                return Ok(None);
            }
            let mut stats = Stats::default();
            for slot in 1..=40 {
                let Some(skill) = object.text(&format!("skillName{slot}")) else {
                    continue;
                };
                let field = format!("skillLevel{slot}");
                let points = object
                    .text(&field)
                    .and_then(|text| text.trim().parse::<f32>().ok())
                    .unwrap_or_else(|| object.number(&field));
                if points < 1.0 {
                    continue;
                }
                let Some(skill) = self.db.record(skill)? else {
                    continue;
                };
                // A passive of the summon is the summon's own: what makes
                // a totem immune protects the totem, not the character.
                if skill
                    .text("Class")
                    .is_some_and(|class| class.starts_with("Skill_Passive"))
                {
                    continue;
                }
                let at_level = (points as usize).saturating_sub(1);
                self.add_skill_stats(&mut stats, &skill, at_level)?;
                radius = radius.max(skill.number("skillTargetRadius"));
                if let Some(buff) = skill.text("buffSkillName")
                    && let Some(buff) = self.db.record(buff)?
                {
                    self.add_skill_stats(&mut stats, &buff, at_level)?;
                    radius = radius.max(buff.number("skillTargetRadius"));
                }
            }
            all.push(stats);
        }
        Ok(Some((all, radius)))
    }

    /// What the passives of a pet give it at each level of its skill:
    /// the ones the creature names with a level of their own. Empty when
    /// no level has any.
    fn creature(&self, record: &Record, max_level: u32) -> Result<Vec<Stats>> {
        let objects = record.texts("spawnObjects");
        let mut all = Vec::new();
        for level in 0..max_level as usize {
            let mut stats = Stats::default();
            let object = match objects.get(level).or(objects.last()) {
                Some(name) => self.db.record(name)?,
                None => None,
            };
            for slot in 1..=40 {
                let Some(object) = &object else {
                    break;
                };
                let Some(skill) = object.text(&format!("skillName{slot}")) else {
                    continue;
                };
                // A level that follows the character is no level of the skill.
                let points = object
                    .text(&format!("skillLevel{slot}"))
                    .and_then(|text| text.trim().parse::<f32>().ok())
                    .unwrap_or(0.0);
                if points < 1.0 {
                    continue;
                }
                let Some(skill) = self.db.record(skill)? else {
                    continue;
                };
                if skill
                    .text("Class")
                    .is_some_and(|class| class.starts_with("Skill_Passive"))
                {
                    stats.add_record(&skill, (points as usize).saturating_sub(1));
                }
            }
            all.push(stats);
        }
        match all.iter().all(Stats::is_empty) {
            true => Ok(Vec::new()),
            false => Ok(all),
        }
    }

    /// The highest level a skill reaches with the levels of items.
    fn top(&self, record: &Record, behind: &[Record], max_level: u32) -> u32 {
        std::iter::once(record)
            .chain(behind)
            .map(|record| record.number("skillUltimateLevel") as u32)
            .max()
            .unwrap_or(0)
            .max(max_level)
    }

    /// The records a skill keeps part of itself in: its buff, the skill
    /// it gives a pet, and that skill's buff.
    fn behind(&self, record: &Record) -> Result<Vec<Record>> {
        let mut behind = Vec::new();
        let next = |name: Option<&str>| -> Result<Option<Record>> {
            match name {
                Some(name) => self.db.record(name),
                None => Ok(None),
            }
        };
        let buff = next(record.text("buffSkillName"))?;
        let pet = next(record.text("petSkillName"))?;
        let pet_buff = next(pet.as_ref().and_then(|pet| pet.text("buffSkillName")))?;
        behind.extend(buff);
        behind.extend(pet);
        behind.extend(pet_buff);
        Ok(behind)
    }

    /// The skill a modifier hangs on: the one its record names, or the last
    /// skill before it in the tree that is no modifier itself.
    fn parent(&self, record: &Record, before: &[SkillNode]) -> Result<Option<usize>> {
        if let Some(named) = record.text("skillDependancy") {
            let named = crate::arz::normalize(named);
            if let Some(at) = before.iter().position(|skill| skill.record == named) {
                return Ok(Some(at));
            }
        }
        Ok(before.iter().rposition(|skill| {
            !matches!(
                skill.kind,
                SkillKind::Modifier | SkillKind::Transmuter | SkillKind::PetModifier
            )
        }))
    }

    fn node(
        &self,
        name: &str,
        shown: String,
        kind: SkillKind,
        parent: Option<usize>,
        record: &Record,
        max_level: u32,
    ) -> Result<SkillNode> {
        // An aura or a buff keeps what it gives in a record of its own;
        // a modifier of a pet in the skill it gives the pet, and its buff.
        let behind = self.behind(record)?;
        let given = match kind {
            SkillKind::PetModifier => &behind[..],
            _ => behind.get(..1).unwrap_or_default(),
        };
        // Items raise a skill past its points, up to its ultimate level.
        let top = self.top(record, &behind, max_level);
        let mut stats = Vec::new();
        for level in 0..top as usize {
            let mut sum = Stats::default();
            self.add_skill_stats(&mut sum, record, level)?;
            for other in given {
                self.add_skill_stats(&mut sum, other, level)?;
            }
            stats.push(sum);
        }
        let own = |field: &str| {
            let values = record.numbers(field);
            match values.is_empty() {
                true => behind
                    .iter()
                    .map(|other| other.numbers(field))
                    .find(|values| !values.is_empty())
                    .unwrap_or_default(),
                false => values,
            }
        };
        let weapon = own("weaponDamagePct");
        let radius = at(&own("skillTargetRadius"), max_level as usize)
            .max(at(&own("projectileExplosionRadius"), max_level as usize));
        let passive = record.text("Class") == Some("Skill_Passive");
        Ok(SkillNode {
            record: crate::arz::normalize(name),
            name: shown,
            kind,
            tier: at(&own("skillTier"), 0).max(1.0) as u32,
            max_level,
            parent,
            stats,
            weapon_damage: (0..top as usize).map(|level| at(&weapon, level)).collect(),
            cooldown: at(&own("skillCooldownTime"), 0),
            radius,
            weapons: WEAPON_FLAGS
                .iter()
                .copied()
                .filter(|flag| record.number(flag) > 0.0)
                .collect(),
            dual_only: record.number("dualWieldOnly") > 0.0,
            lets_dual: passive && record.number("dualWieldOnly") > 0.0,
            lets_dual_ranged: passive
                && ["dualRangedOnly", "dualRangedOrAllRangedOnly"]
                    .iter()
                    .any(|field| record.number(field) > 0.0),
            exclusive: own("exclusiveSkill").first().is_some_and(|flag| *flag > 0.0),
            gives: Vec::new(),
            low_health: !own("lifeMonitorPercent").is_empty(),
            share_of_hits: match record.text("Class") {
                Some(class) if class.starts_with("Skill_WPAttack") => record
                    .numbers("skillChanceWeight")
                    .iter()
                    .map(|chance| (chance / 100.0).clamp(0.0, 1.0))
                    .collect(),
                _ => Vec::new(),
            },
            duration: at(&own("skillActiveDuration"), max_level as usize),
            // An attack that builds up charges is no charge at the enemy.
            moves: record.text("Class").is_some_and(|class| {
                !class.contains("Charged")
                    && ["Charge", "Leap", "Blink"].iter().any(|way| class.contains(way))
            }),
            also: Vec::new(),
            summon: false,
            creature: Vec::new(),
            pets: match record.numbers("petLimit") {
                limit if limit.is_empty() => Vec::new(),
                limit => (0..top as usize).map(|level| at(&limit, level)).collect(),
            },
            lasts: at(&record.numbers("spawnObjectsTimeToLive"), 0),
            shared: kind == SkillKind::PetModifier
                && behind.iter().any(|other| {
                    other
                        .text("Class")
                        .is_some_and(|class| class.starts_with("Skill_BuffRadius"))
                }),
        })
    }
}
