//! Reads the description of a build from a character that is played:
//! what its skills, its devotion and its gear show about the masteries,
//! the damage sources, the damage types, the weapons and the ways of
//! staying alive. Every reading comes with the reason for it, words
//! first, then the numbers.

#![expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "skills and sources numbered by this module; a skill in use has a point"
)]

use crate::character::Character;
use crate::damage::DamageType;
use crate::form::FieldId;
use crate::game::GameData;
use crate::guide::{Standing, Tables};
use crate::item::{ItemKind, Stats};
use crate::optimize::WeaponSetup;
use crate::paths::GamePaths;
use crate::tree::{Mastery, SkillKind, SkillNode};
use crate::wizard::{Questions, Read, Survive};
use crate::{Error, Result};

/// A second damage source counts when it has this share of the points
/// of the main one.
const SECOND_SOURCE: f32 = 0.3;
/// A damage type is a main one with this share of the weight of the
/// strongest type, and a second one with that share.
const MAIN_TYPE: f32 = 0.75;
const SECOND_TYPE: f32 = 0.4;
/// The most damage types that are read as main and as second.
const MOST_TYPES: usize = 3;
/// A second way of staying alive counts with this share of the first.
const SECOND_WAY: f32 = 0.5;

/// How much more a damage type counts that is all the skills deal.
const DEALT: f32 = 2.0;

/// A damage type with what speaks for it: the bonus in percent, its
/// share of what the skills deal, and the two as one weight.
#[derive(Clone, Copy)]
struct Kind {
    kind: DamageType,
    bonus: f32,
    share: f32,
    weight: f32,
}

/// A damage source: its name, the skill points in it, and the skills
/// they are in.
type Source = (&'static str, u32, Vec<(String, u32)>);

/// What was read for one field of the description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub id: FieldId,
    /// The value, as the field holds it.
    pub value: String,
    /// What it was read from, words first, then the numbers.
    pub reason: String,
}

/// What a character shows: all a reading is made from.
#[derive(Debug, Clone, Default)]
pub struct Evidence {
    /// Masteries, skills and stars with points: record and points.
    pub skills: Vec<(String, u32)>,
    /// What the worn items give, summed.
    pub gear: Stats,
    /// What the set in hand holds, by name and kind: main hand, off hand.
    pub hands: [Option<(String, ItemKind)>; 2],
    /// The same for the other weapon set.
    pub other_hands: [Option<(String, ItemKind)>; 2],
}

/// The fields of the description that are read from a character.
pub const READ: [FieldId; 11] = [
    FieldId::BuildMasteries,
    FieldId::BuildSource,
    FieldId::BuildSecondSource,
    FieldId::BuildWeapons,
    FieldId::BuildSecondWeapons,
    FieldId::BuildStance,
    FieldId::BuildMainAttack,
    FieldId::BuildDamage,
    FieldId::BuildSecondDamage,
    FieldId::BuildSurvive,
    FieldId::BuildSecondSurvive,
];

/// The name a field of the description is kept under with its reading.
pub fn key(id: FieldId) -> Option<&'static str> {
    Some(match id {
        FieldId::BuildMasteries => "masteries",
        FieldId::BuildSource => "source",
        FieldId::BuildSecondSource => "second_source",
        FieldId::BuildWeapons => "weapons",
        FieldId::BuildSecondWeapons => "second_weapons",
        FieldId::BuildStance => "stance",
        FieldId::BuildMainAttack => "main_attack",
        FieldId::BuildDamage => "damage",
        FieldId::BuildSecondDamage => "second_damage",
        FieldId::BuildSurvive => "survive",
        FieldId::BuildSecondSurvive => "second_survive",
        _ => return None,
    })
}

impl Questions {
    /// The text of a question that can be read from a character.
    fn question(&mut self, id: FieldId) -> Option<&mut String> {
        Some(match id {
            FieldId::BuildMasteries => &mut self.masteries,
            FieldId::BuildSource => &mut self.source,
            FieldId::BuildSecondSource => &mut self.second_source,
            FieldId::BuildWeapons => &mut self.weapons,
            FieldId::BuildSecondWeapons => &mut self.second_weapons,
            FieldId::BuildDamage => &mut self.damage,
            FieldId::BuildSecondDamage => &mut self.second_damage,
            FieldId::BuildSurvive => &mut self.survive,
            FieldId::BuildSecondSurvive => &mut self.second_survive,
            FieldId::BuildStyle => &mut self.buttons,
            FieldId::BuildFocus => &mut self.focus,
            FieldId::BuildContent => &mut self.content,
            FieldId::BuildKeep => &mut self.keep,
            FieldId::BuildStance => &mut self.stance,
            FieldId::BuildMainAttack => &mut self.main_attack,
            FieldId::BuildAround => &mut self.around,
            _ => return None,
        })
    }

    /// Answers one question of the description.
    pub fn set(&mut self, id: FieldId, value: &str) {
        if let Some(text) = self.question(id) {
            *text = value.to_string();
        }
    }

    /// Fills the questions with what was read, and keeps each reading
    /// with its reason. What was not read stays as it is.
    pub fn take(&mut self, readings: &[Reading]) {
        self.read.clear();
        for reading in readings {
            let (Some(name), Some(text)) = (key(reading.id), self.question(reading.id)) else {
                continue;
            };
            *text = reading.value.clone();
            self.read.insert(
                name.to_string(),
                Read {
                    value: reading.value.clone(),
                    reason: reading.reason.clone(),
                },
            );
        }
        self.described = true;
        self.stance_known = true;
        self.main_attack_known = true;
    }

    /// Takes only these fields of what was read, for answers kept from
    /// before the fields were there; the other answers stay as they are.
    pub fn take_only(&mut self, readings: &[Reading], fields: &[FieldId]) {
        for reading in readings.iter().filter(|reading| fields.contains(&reading.id)) {
            let (Some(name), Some(text)) = (key(reading.id), self.question(reading.id)) else {
                continue;
            };
            *text = reading.value.clone();
            self.read.insert(
                name.to_string(),
                Read {
                    value: reading.value.clone(),
                    reason: reading.reason.clone(),
                },
            );
        }
        self.stance_known |= fields.contains(&FieldId::BuildStance);
        self.main_attack_known |= fields.contains(&FieldId::BuildMainAttack);
    }

    /// The fields that answers kept from an earlier version do not have
    /// yet: each is read once from the character.
    pub fn lacking(&self) -> Vec<FieldId> {
        let kept = self.described || self.planned;
        [
            (FieldId::BuildStance, self.stance_known),
            (FieldId::BuildMainAttack, self.main_attack_known),
        ]
        .into_iter()
        .filter(|(_, known)| kept && !known)
        .map(|(id, _)| id)
        .collect()
    }

    /// The text of a question that can be read from a character.
    /// The answer to a question of the description as it stands.
    pub fn answer(&self, id: FieldId) -> Option<&String> {
        Some(match id {
            FieldId::BuildMasteries => &self.masteries,
            FieldId::BuildSource => &self.source,
            FieldId::BuildSecondSource => &self.second_source,
            FieldId::BuildWeapons => &self.weapons,
            FieldId::BuildSecondWeapons => &self.second_weapons,
            FieldId::BuildStance => &self.stance,
            FieldId::BuildMainAttack => &self.main_attack,
            FieldId::BuildDamage => &self.damage,
            FieldId::BuildSecondDamage => &self.second_damage,
            FieldId::BuildSurvive => &self.survive,
            FieldId::BuildSecondSurvive => &self.second_survive,
            _ => return None,
        })
    }

    /// The reason a field was read with, while it still holds what was
    /// read: a field the player changed is the player's.
    pub fn reason(&self, id: FieldId) -> Option<&str> {
        let read = self.read.get(key(id)?)?;
        (*self.answer(id)? == read.value).then_some(read.reason.as_str())
    }

    /// Forgets the readings of the fields the player changed.
    pub fn forget_changed(&mut self) {
        let gone: Vec<&'static str> = READ
            .iter()
            .filter(|id| self.reason(**id).is_none())
            .filter_map(|id| key(*id))
            .collect();
        for name in gone {
            self.read.remove(name);
        }
    }
}

/// The description the command line works from for the character
/// `name`: the one that is kept for it in `file`, whatever the case of
/// the name; one that has none gets what the character shows. `given`
/// are the answers of this run, which come on top. Nothing is saved.
pub fn described(
    file: Option<&std::path::Path>,
    paths: &GamePaths,
    name: &str,
    given: &[(FieldId, String)],
) -> Result<Questions> {
    let settings = match file {
        Some(file) => crate::settings::Settings::load(file)?,
        None => Default::default(),
    };
    let kept = settings
        .characters
        .iter()
        .find(|(character, _)| character.eq_ignore_ascii_case(name))
        .map(|(_, form)| form.build.clone())
        .unwrap_or_default();
    let mut build = kept;
    // As in the front ends: answers that were neither read nor planned
    // from are those of a character that is seen for the first time.
    if !build.described && !build.planned {
        build.take(&read(paths, name)?);
    } else if !build.lacking().is_empty() {
        let lacking = build.lacking();
        build.take_only(&read(paths, name)?, &lacking);
    }
    for (id, value) in given {
        build.set(*id, value);
    }
    Ok(build)
}

/// Reads the description of the build of the character `name`.
pub fn read(paths: &GamePaths, name: &str) -> Result<Vec<Reading>> {
    let game = GameData::open(paths)?;
    let tables = Tables::read(&game)?;
    let mut found = None;
    for file in paths.character_files() {
        let hero = Character::open(&file)?;
        if hero.name.eq_ignore_ascii_case(name) {
            found = Some(hero);
            break;
        }
    }
    let Some(hero) = found else {
        return Err(Error::Input(format!("no character named {name}")));
    };
    let hand = |saved: &crate::save::SavedItem| -> Result<Option<(String, ItemKind)>> {
        Ok(game.resolve(saved)?.map(|item| (item.name, item.kind)))
    };
    let other = &hero.weapon_sets[1 - hero.active_weapon_set.min(1)];
    let evidence = Evidence {
        skills: Standing::of(&hero)?.skills,
        gear: game.worn(&hero)?.stats,
        hands: [hand(&hero.weapons().main_hand)?, hand(&hero.weapons().off_hand)?],
        other_hands: [hand(&other.main_hand)?, hand(&other.off_hand)?],
    };
    Ok(readings(&tables, &evidence))
}

/// What a build with these points and this gear deals: the flat damage
/// of its skills, and the flat damage of the gear by the weapon damage
/// of its main attack, after what the gear converts. The main attack is
/// the one named, else the attack that is held down with the most
/// points. Nothing is measured when the build deals nothing.
pub fn dealt(
    tables: &Tables,
    skills: &[(String, u32)],
    gear: &crate::gear::Gear,
    named: Option<&str>,
) -> crate::damage::Dealt {
    let spent = |record: &str| {
        skills
            .iter()
            .find(|(have, _)| have == record)
            .map_or(0, |(_, points)| *points)
    };
    let mut all = Stats::default();
    // The main attack: its name, its points, what it deals by itself and
    // its weapon damage in percent.
    let mut main: Option<(&str, u32, &Stats, f32)> = None;
    for node in tables.masteries.iter().flat_map(|mastery| &mastery.skills) {
        let points = spent(&node.record);
        if points == 0 {
            continue;
        }
        let level = points as usize - 1;
        // The attacks a form gives have the level of the form.
        for attack in std::iter::once(node).chain(&node.gives) {
            let Some(stats) = attack.stats.get(level).or(attack.stats.last()) else {
                continue;
            };
            all.add_all(stats);
            let weapon = attack
                .weapon_damage
                .get(level)
                .or(attack.weapon_damage.last())
                .copied()
                .unwrap_or(0.0);
            let flat: f32 = DamageType::ALL.iter().map(|kind| kind.flat(stats)).sum();
            let pressed =
                attack.kind == SkillKind::Attack && attack.cooldown < 1.0 && (weapon > 0.0 || flat > 0.0);
            let better = match (named, &main) {
                (Some(name), _) => attack.kind == SkillKind::Attack && attack.name.eq_ignore_ascii_case(name),
                (None, Some((_, most, ..))) => pressed && points > *most,
                (None, None) => pressed,
            };
            if better {
                main = Some((attack.name.as_str(), points, stats, weapon));
            }
        }
    }
    let kinds = || {
        DamageType::ALL
            .into_iter()
            .filter(|kind| *kind != DamageType::Pets)
    };
    let weapon = main.map_or(0.0, |(.., weapon)| weapon) / 100.0;
    // What every type comes to after the gear turned it.
    let turned = |raw: &dyn Fn(DamageType) -> f32, kind: DamageType| -> f32 {
        kinds()
            .map(|from| match from == kind {
                true => raw(from) * (1.0 - gear.leaves(kind)),
                false => raw(from) * gear.becomes(from, kind),
            })
            .sum::<f32>()
            .max(0.0)
    };
    let whole = |kind: DamageType| kind.flat(&all) + weapon * kind.flat(&gear.stats);
    let own = |kind: DamageType| match main {
        Some((_, _, stats, _)) => kind.flat(stats) + weapon * kind.flat(&gear.stats),
        None => 0.0,
    };
    let total: f32 = kinds().map(|kind| turned(&whole, kind)).sum();
    if total <= 0.0 {
        return crate::damage::Dealt::default();
    }
    let parts = |raw: &dyn Fn(DamageType) -> f32| -> Vec<(DamageType, f32)> {
        kinds()
            .map(|kind| (kind, turned(raw, kind) / total))
            .filter(|(_, share)| *share > 0.0)
            .collect()
    };
    let held = parts(&own);
    crate::damage::Dealt {
        shares: parts(&whole),
        hit: match weapon > 0.0 {
            true => held.iter().map(|(_, part)| part).sum(),
            false => 0.0,
        },
        held,
        attack: main.map(|(name, ..)| name.to_string()),
    }
}

/// The share each damage type has in what a build with these points
/// and this gear deals. Empty when it deals nothing.
pub fn shares(tables: &Tables, skills: &[(String, u32)], gear: &crate::gear::Gear) -> Vec<(DamageType, f32)> {
    dealt(tables, skills, gear, None).shares
}

/// The points the character has in a record.
fn points(evidence: &Evidence, record: &str) -> u32 {
    evidence
        .skills
        .iter()
        .find(|(have, _)| have == record)
        .map_or(0, |(_, points)| *points)
}

/// What the hands of a weapon set hold, as a setup; `None` when they
/// hold nothing that says it.
fn setup(hands: &[Option<(String, ItemKind)>; 2]) -> Option<WeaponSetup> {
    let kind = |hand: &Option<(String, ItemKind)>| hand.as_ref().map(|(_, kind)| *kind);
    match (kind(&hands[0]), kind(&hands[1])) {
        (Some(main), _) if main.two_handed() => Some(WeaponSetup::TwoHand),
        (_, Some(ItemKind::Shield)) => Some(WeaponSetup::Shield),
        (_, Some(ItemKind::Focus)) => Some(WeaponSetup::OffHand),
        (Some(_), Some(_)) => Some(WeaponSetup::Dual),
        _ => None,
    }
}

/// The names of what the hands hold, for a sentence.
fn held(hands: &[Option<(String, ItemKind)>; 2]) -> String {
    let names: Vec<&str> = hands.iter().flatten().map(|(name, _)| name.as_str()).collect();
    match names.is_empty() {
        true => "nothing".to_string(),
        false => names.join(" and "),
    }
}

/// The skill a node hangs on in the end: a modifier belongs to its skill.
fn root(mastery: &Mastery, mut at: usize) -> &SkillNode {
    for _ in 0..mastery.skills.len() {
        match mastery.skills[at].parent {
            Some(parent) if parent < mastery.skills.len() => at = parent,
            _ => break,
        }
    }
    &mastery.skills[at]
}

/// A whole number of percent or points, as it is said.
fn whole(amount: f32) -> String {
    format!("{}", amount.round() as i64)
}

/// The largest entries of a list of names with points, as "A 16, B 10".
fn largest(mut entries: Vec<(String, u32)>) -> String {
    entries.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    entries
        .iter()
        .take(3)
        .map(|(name, points)| format!("{name} {points}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// What is read from the evidence, field by field. A field the evidence
/// says nothing about is left out.
pub fn readings(tables: &Tables, evidence: &Evidence) -> Vec<Reading> {
    let mut readings = Vec::new();
    let mut add = |id: FieldId, value: String, reason: String| readings.push(Reading { id, value, reason });

    // The masteries: the bars with points.
    let taken: Vec<(&Mastery, u32)> = tables
        .masteries
        .iter()
        .map(|mastery| (mastery, points(evidence, &mastery.record)))
        .filter(|(_, points)| *points > 0)
        .collect();
    let (value, reason) = match taken.as_slice() {
        [] => (
            crate::wizard::PROPOSE.to_string(),
            "the character has taken no mastery yet".to_string(),
        ),
        taken => (
            taken
                .iter()
                .map(|(mastery, _)| mastery.name.to_lowercase())
                .collect::<Vec<_>>()
                .join(","),
            format!(
                "the masteries the character has taken: {}",
                taken
                    .iter()
                    .map(|(mastery, points)| format!("{} with {points} points", mastery.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ),
    };
    add(FieldId::BuildMasteries, value, reason);

    // The stance: the form with points, the one with more of them.
    let mut forms: Vec<(&str, u32)> = tables
        .masteries
        .iter()
        .flat_map(|mastery| &mastery.skills)
        .filter(|node| !node.gives.is_empty())
        .map(|node| (node.name.as_str(), points(evidence, &node.record)))
        .filter(|(_, points)| *points > 0)
        .collect();
    forms.sort_by_key(|(_, points)| std::cmp::Reverse(*points));
    match forms.as_slice() {
        [] => add(
            FieldId::BuildStance,
            String::new(),
            "the character has no point in a form".to_string(),
        ),
        [(name, points), rest @ ..] => add(
            FieldId::BuildStance,
            (*name).to_string(),
            match rest.first() {
                None => format!("the form the character has points in: {name} with {points} points"),
                Some((other, less)) => format!(
                    "the form with the most points: {name} with {points} points, before {other} with {less}"
                ),
            },
        ),
    }

    // The main attack: the attack the stance gives that is held down,
    // else the attack that is held down with the most points.
    let pressed = |attack: &SkillNode, level: usize| {
        let at = |list: &[f32]| list.get(level).or(list.last()).copied().unwrap_or(0.0);
        let flat: f32 = attack
            .stats
            .get(level)
            .or(attack.stats.last())
            .map_or(0.0, |stats| {
                DamageType::ALL.iter().map(|kind| kind.flat(stats)).sum()
            });
        attack.kind == SkillKind::Attack
            && attack.cooldown < 1.0
            && (at(&attack.weapon_damage) > 0.0 || flat > 0.0)
    };
    let mut attacks: Vec<(&str, u32, Option<&str>)> = Vec::new();
    for node in tables.masteries.iter().flat_map(|mastery| &mastery.skills) {
        let spent = points(evidence, &node.record);
        if spent == 0 {
            continue;
        }
        let level = spent as usize - 1;
        if pressed(node, level) {
            attacks.push((node.name.as_str(), spent, None));
        }
        for given in node.gives.iter().filter(|given| pressed(given, level)) {
            attacks.push((given.name.as_str(), spent, Some(node.name.as_str())));
        }
    }
    attacks.sort_by_key(|(_, spent, _)| std::cmp::Reverse(*spent));
    let of_stance = forms.first().and_then(|(form, _)| {
        attacks
            .iter()
            .find(|(_, _, from)| *from == Some(*form))
            .map(|(name, _, _)| (*name, *form))
    });
    match (of_stance, attacks.first()) {
        (Some((name, form)), _) => add(
            FieldId::BuildMainAttack,
            name.to_string(),
            format!("the attack the stance gives: {name} of {form}"),
        ),
        (None, Some((name, spent, _))) => add(
            FieldId::BuildMainAttack,
            (*name).to_string(),
            format!("the attack that is held down with the most points: {name} with {spent} points"),
        ),
        (None, None) => add(
            FieldId::BuildMainAttack,
            String::new(),
            "the character has no point in an attack that is held down".to_string(),
        ),
    }

    // What the attack of the stance deals by itself: the attack the form
    // gives that is held down, at the level of the form.
    let mut stance_deals: Vec<(DamageType, f32, String)> = Vec::new();
    if let Some((name, spent)) = forms.first()
        && let Some(form) = tables
            .masteries
            .iter()
            .flat_map(|mastery| &mastery.skills)
            .find(|node| node.name == *name)
        && let Some(attack) = form
            .gives
            .iter()
            .find(|given| given.cooldown < 1.0 && given.weapon_damage.iter().any(|share| *share > 0.0))
        && let Some(stats) = attack.stats.get(*spent as usize - 1).or(attack.stats.last())
    {
        for kind in DamageType::ALL {
            let flat = kind.flat(stats);
            if flat > 0.0 && kind != DamageType::Pets {
                stance_deals.push((
                    kind,
                    flat,
                    format!(
                        "{} deals {} {} damage at level {spent}",
                        attack.name,
                        whole(flat),
                        kind.name()
                    ),
                ));
            }
        }
    }

    // The weapons: what the two sets hold.
    let first = setup(&evidence.hands);
    if let Some(weapons) = first {
        add(
            FieldId::BuildWeapons,
            weapons.name().to_string(),
            format!("the weapon set in hand holds {}", held(&evidence.hands)),
        );
    }
    match setup(&evidence.other_hands) {
        Some(weapons) => add(
            FieldId::BuildSecondWeapons,
            weapons.name().to_string(),
            format!("the other weapon set holds {}", held(&evidence.other_hands)),
        ),
        None => add(
            FieldId::BuildSecondWeapons,
            String::new(),
            format!("the other weapon set holds {}", held(&evidence.other_hands)),
        ),
    }

    // The damage sources: where the skill points for dealing damage are.
    let ranged = evidence.hands[0]
        .as_ref()
        .is_some_and(|(_, kind)| matches!(kind, ItemKind::Ranged1h | ItemKind::Ranged2h));
    // An attack with the weapon is what the main hand holds.
    let weapon = if ranged { 1 } else { 0 };
    let mut sources: Vec<Source> = vec![
        ("melee", 0, Vec::new()),
        ("ranged", 0, Vec::new()),
        ("spells", 0, Vec::new()),
        ("pets", 0, Vec::new()),
    ];
    // Everything the character has, summed: the bars, the skills, the
    // stars and the gear.
    let mut all = evidence.gear.clone();
    // What the skills with points deal by themselves.
    let mut dealt = Stats::default();
    for mastery in &tables.masteries {
        let bar = points(evidence, &mastery.record);
        if let Some(stats) = (bar as usize)
            .checked_sub(1)
            .and_then(|level| mastery.bar.get(level))
        {
            all.add_all(stats);
        }
        for (at, node) in mastery.skills.iter().enumerate() {
            let spent = points(evidence, &node.record);
            if spent == 0 {
                continue;
            }
            let level = (spent as usize - 1).min(node.stats.len().saturating_sub(1));
            if let Some(stats) = node.stats.get(level) {
                all.add_all(stats);
                dealt.add_all(stats);
            }
            // The attacks a form gives have the level of the form.
            for given in &node.gives {
                if let Some(stats) = given.stats.get(level).or(given.stats.last()) {
                    dealt.add_all(stats);
                }
            }
            let skill = root(mastery, at);
            let level = points(evidence, &skill.record).max(1) as usize - 1;
            let swings = |attack: &SkillNode| {
                attack
                    .weapon_damage
                    .get(level)
                    .or(attack.weapon_damage.last())
                    .is_some_and(|share| *share > 0.0)
            };
            let source = match skill.kind {
                SkillKind::Pet => 3,
                SkillKind::Attack if swings(skill) => weapon,
                SkillKind::Attack => 2,
                // A form fights with the attacks it gives, and up close
                // whatever the hands hold.
                _ if skill.gives.iter().any(swings) => 0,
                _ if !skill.gives.is_empty() => 2,
                // A skill that takes the place of a weapon hit now and then.
                _ if skill.share_of_hits.iter().any(|share| *share > 0.0) => weapon,
                _ => continue,
            };
            sources[source].1 += spent;
            match sources[source].2.iter_mut().find(|(name, _)| *name == skill.name) {
                Some((_, sum)) => *sum += spent,
                None => sources[source].2.push((skill.name.clone(), spent)),
            }
        }
    }
    for constellation in &tables.constellations {
        for star in &constellation.stars {
            if points(evidence, &star.record) > 0 {
                all.add_all(&star.stats);
            }
        }
    }
    sources.sort_by_key(|source| std::cmp::Reverse(source.1));
    let words = |name: &str| match name {
        "melee" => "attacks with a melee weapon",
        "ranged" => "attacks with a ranged weapon",
        "spells" => "spells",
        _ => "pets",
    };
    if sources[0].1 > 0 {
        let (name, spent, skills) = sources[0].clone();
        add(
            FieldId::BuildSource,
            name.to_string(),
            format!(
                "most skill points for dealing damage are in {}: {spent} ({})",
                words(name),
                largest(skills)
            ),
        );
        let (next, also, skills) = sources[1].clone();
        if also as f32 >= SECOND_SOURCE * spent as f32 {
            add(
                FieldId::BuildSecondSource,
                next.to_string(),
                format!(
                    "{} come next with {also} skill points ({})",
                    words(next),
                    largest(skills)
                ),
            );
        } else {
            add(
                FieldId::BuildSecondSource,
                String::new(),
                format!(
                    "no other source has a third of the points of the main one; {} come next with {also}",
                    words(next)
                ),
            );
        }
    }

    // The damage types: the bonus in percent the character has gathered
    // for each, without what counts for all of them alike. A type the
    // skills deal counts for more, by its share of what they deal, and
    // only such a type is a main one.
    let every = all.get("offensiveTotalDamageModifier");
    let kinds = || DamageType::ALL.iter().filter(|kind| **kind != DamageType::Pets);
    let total: f32 = kinds().map(|kind| kind.flat(&dealt)).sum();
    let mut types: Vec<Kind> = kinds()
        .map(|kind| {
            let bonus = kind.percent(&all) - every;
            let share = if total > 0.0 {
                kind.flat(&dealt) / total
            } else {
                0.0
            };
            Kind {
                kind: *kind,
                bonus,
                share,
                weight: bonus * (1.0 + DEALT * share),
            }
        })
        .filter(|kind| kind.bonus > 0.0)
        .collect();
    types.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    let top = types
        .iter()
        .find(|kind| total == 0.0 || kind.share > 0.0)
        .map(|kind| kind.weight);
    if let Some(top) = top {
        let said = |list: &[Kind]| {
            list.iter()
                .map(|kind| match kind.share >= 0.005 {
                    true => format!(
                        "{} +{} % and {} % of what the skills deal",
                        kind.kind.name(),
                        whole(kind.bonus),
                        whole(kind.share * 100.0)
                    ),
                    false => format!("{} +{} %", kind.kind.name(), whole(kind.bonus)),
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let names = |list: &[Kind]| {
            list.iter()
                .map(|kind| kind.kind.name())
                .collect::<Vec<_>>()
                .join(",")
        };
        let main: Vec<Kind> = types
            .iter()
            .filter(|kind| (total == 0.0 || kind.share > 0.0) && kind.weight >= MAIN_TYPE * top)
            .take(MOST_TYPES)
            .copied()
            .collect();
        let is_main = |kind: &Kind| main.iter().any(|main| main.kind == kind.kind);
        let others: Vec<Kind> = types.iter().filter(|kind| !is_main(kind)).copied().collect();
        let second: Vec<Kind> = others
            .iter()
            .filter(|kind| kind.weight >= SECOND_TYPE * top)
            .take(MOST_TYPES)
            .copied()
            .collect();
        add(
            FieldId::BuildDamage,
            names(&main),
            format!(
                "the types with the largest bonus of skills, devotion and gear among those the skills deal: {}",
                said(&main)
            ),
        );
        let after = match others.get(second.len()) {
            Some(next) => format!("; next is {}", said(&[*next])),
            None => String::new(),
        };
        // What the attack of the stance deals belongs to the build, also
        // without a bonus gathered for it.
        let named = |kind: DamageType| main.iter().chain(&second).any(|have| have.kind == kind);
        let of_stance: Vec<&(DamageType, f32, String)> =
            stance_deals.iter().filter(|(kind, ..)| !named(*kind)).collect();
        let mut value = names(&second);
        let mut reason = match second.is_empty() {
            false => format!("the types that come next: {}{after}", said(&second)),
            true => format!("no other type comes close to the main ones{after}"),
        };
        for (kind, _, why) in of_stance {
            if !value.is_empty() {
                value.push(',');
            }
            value.push_str(kind.name());
            reason.push_str(&format!("; {}: the attack of the stance, {why}", kind.name()));
        }
        add(FieldId::BuildSecondDamage, value, reason);
    }

    // The ways of staying alive: what the character has gathered for each.
    let shield = first == Some(WeaponSetup::Shield);
    let mut ways: Vec<(Survive, &str, f32)> = [
        (Survive::Armor, "armor"),
        (Survive::Life, "life"),
        (Survive::Regeneration, "regeneration"),
        (Survive::Leech, "leech"),
        (Survive::Dodge, "dodge"),
    ]
    .into_iter()
    .map(|(way, name)| (way, name, crate::rate::way_worth(way, &all, shield)))
    .filter(|(_, _, worth)| *worth > 0.0)
    .collect();
    ways.sort_by(|a, b| b.2.total_cmp(&a.2));
    if let Some((_, name, top)) = ways.first().copied() {
        let said = ways
            .iter()
            .map(|(_, name, worth)| format!("{name} {}", whole(*worth)))
            .collect::<Vec<_>>()
            .join(", ");
        add(
            FieldId::BuildSurvive,
            name.to_string(),
            format!("what skills, devotion and gear give counts most for {name}; rated: {said}"),
        );
        match ways.get(1).copied() {
            Some((_, next, worth)) if worth >= SECOND_WAY * top => add(
                FieldId::BuildSecondSurvive,
                next.to_string(),
                format!(
                    "{next} comes next, rated {} to the {} of {name}",
                    whole(worth),
                    whole(top)
                ),
            ),
            _ => add(
                FieldId::BuildSecondSurvive,
                String::new(),
                format!("no other way is rated half as high as {name}"),
            ),
        }
    }
    readings
}
