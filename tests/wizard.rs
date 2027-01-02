use grimdawnresistor::damage::DamageType;
use grimdawnresistor::form::{FieldId, Form, Kind, WIZARD_FIELDS};
use grimdawnresistor::optimize::WeaponSetup;
use grimdawnresistor::wizard::{Focus, Questions, Source, Survive};

#[test]
fn the_wizard_asks_its_questions_and_the_default_answers_are_a_build() {
    assert_eq!(WIZARD_FIELDS.len(), 16);
    let answers = Questions::default().answers().unwrap();
    assert!(answers.masteries.is_empty());
    assert_eq!(answers.source, Source::Melee);
    assert_eq!(answers.second_source, None);
    assert_eq!(answers.weapons, WeaponSetup::TwoHand);
    assert_eq!(answers.damage, [DamageType::Physical]);
    assert!(answers.second_damage.is_empty());
    assert_eq!(answers.survive, Survive::Armor);
    assert_eq!(answers.second_survive, None);
    assert_eq!(answers.buttons, 5);
    assert_eq!(answers.focus, Focus::Area);
    assert!(answers.keep.is_empty());
}

#[test]
fn every_choice_of_every_question_is_an_answer() {
    for field in &WIZARD_FIELDS {
        let Kind::Choice(values) = field.kind else {
            assert!(matches!(
                field.id,
                FieldId::BuildMasteries
                    | FieldId::BuildDamage
                    | FieldId::BuildSecondDamage
                    | FieldId::BuildKeep
                    | FieldId::BuildStance
                    | FieldId::BuildMainAttack
                    | FieldId::BuildAround
            ));
            continue;
        };
        for (value, _) in values {
            let mut form = Form::default();
            *form.text_mut(field.id).unwrap() = (*value).to_string();
            form.build
                .answers()
                .unwrap_or_else(|error| panic!("{}: {value}: {error}", field.label));
        }
    }
}

#[test]
fn the_answers_are_read_as_typed_and_a_second_answer_like_the_first_is_none() {
    let questions = Questions {
        masteries: " Soldier , occultist ".to_string(),
        source: "Pets".to_string(),
        second_source: "pets".to_string(),
        weapons: "offhand".to_string(),
        second_weapons: "Two Hand".to_string(),
        damage: "vitality decay".to_string(),
        second_damage: "chaos".to_string(),
        survive: "leech".to_string(),
        second_survive: "leech".to_string(),
        buttons: "many".to_string(),
        focus: "single".to_string(),
        content: "Hard".to_string(),
        keep: " Werewolf ,, blood of dreeg".to_string(),
        around: "* Carver , Wolf Set,".to_string(),
        ..Questions::default()
    };
    let answers = questions.answers().unwrap();
    assert_eq!(answers.keep, ["Werewolf", "blood of dreeg"]);
    // The mark of an owned item is no part of its name.
    assert_eq!(answers.around, ["Carver", "Wolf Set"]);
    assert_eq!(answers.masteries, ["Soldier", "occultist"]);
    assert_eq!(answers.source, Source::Pets);
    assert_eq!(answers.second_source, None);
    assert_eq!(answers.weapons, WeaponSetup::OffHand);
    assert_eq!(answers.second_weapons, Some(WeaponSetup::TwoHand));
    assert_eq!(answers.damage, [DamageType::VitalityDecay]);
    assert_eq!(answers.second_damage, [DamageType::Chaos]);
    assert_eq!(answers.survive, Survive::Leech);
    assert_eq!(answers.second_survive, None);
    // An answer from before the buttons had a number still reads.
    assert_eq!(answers.buttons, 6);
    let typed = Questions {
        buttons: "4".to_string(),
        ..Questions::default()
    };
    assert_eq!(typed.answers().unwrap().buttons, 4);
    let wrong = Questions {
        buttons: "40".to_string(),
        ..Questions::default()
    };
    assert!(
        wrong
            .answers()
            .unwrap_err()
            .to_string()
            .starts_with("buttons: unknown answer 40")
    );
    assert_eq!(answers.focus, Focus::Single);
    assert_eq!(answers.content, grimdawnresistor::wizard::Content::Hard);
    assert_eq!(
        Questions::default().answers().unwrap().content,
        grimdawnresistor::wizard::Content::Farming
    );
}

#[test]
fn a_wrong_answer_names_the_question_and_what_is_known() {
    let wrong = |change: fn(&mut Questions)| {
        let mut questions = Questions::default();
        change(&mut questions);
        questions.answers().unwrap_err().to_string()
    };
    assert_eq!(
        wrong(|q| q.source = "luck".to_string()),
        "main damage source: unknown answer luck; known: melee, ranged, spells, pets"
    );
    assert_eq!(
        wrong(|q| q.second_survive = "luck".to_string()),
        "second way of staying alive: unknown answer luck; known: none, armor, life, regeneration, leech, dodge"
    );
    assert_eq!(
        wrong(|q| q.masteries = "a,b,c".to_string()),
        "masteries: a character has two masteries at most"
    );
    // The pets are a source of damage, not a type of it.
    assert!(wrong(|q| q.damage = "pets".to_string()).starts_with("main damage type: unknown answer pets"));
    assert_eq!(
        wrong(|q| q.damage = " , ".to_string()),
        "main damage type: name at least one damage type"
    );
}

#[test]
fn main_and_second_damage_hold_several_types_and_the_second_count_less() {
    use grimdawnresistor::form::List;
    use grimdawnresistor::item::Stats;
    let mut form = Form::default();
    // Every name the menu offers is a damage type of a build.
    let names = List::BuildDamage.names();
    assert_eq!(names[0], "elemental");
    assert!(!names.contains(&"pets".to_string()));
    for name in &names {
        form.build.damage = name.clone();
        form.build.answers().unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    form.build.damage.clear();
    form.toggle(FieldId::BuildDamage, "fire");
    form.toggle(FieldId::BuildDamage, "burn");
    form.toggle(FieldId::BuildSecondDamage, "elemental");
    form.toggle(FieldId::BuildSecondDamage, "chaos");
    assert_eq!(form.build.damage, "fire,burn");
    let answers = form.build.answers().unwrap();
    assert_eq!(answers.damage, [DamageType::Fire, DamageType::Burn]);
    // A type that is a main one is no second one.
    assert_eq!(
        answers.second_damage,
        [DamageType::Cold, DamageType::Lightning, DamageType::Chaos]
    );
    assert_eq!(answers.damage_names(), "fire and burn");
    // The gear search counts the main types full and the second three
    // quarters; a bonus in percent to any other type counts for nothing,
    // flat damage of it half.
    let goal = form.options("Hero").unwrap().damage;
    let only = |field: &str| {
        let mut stats = Stats::default();
        stats.add(field, 10.0);
        goal.score(&stats)
    };
    // In percent each by its share: 2 parts for each of the two main
    // types, 1.5 for each of the three second ones; a bonus to all
    // damage counts 2 + 3 times 0.75.
    assert!((only("offensiveFireModifier") - 4.25 * 10.0 * 2.0 / 8.5).abs() < 1e-3);
    assert!((only("offensiveChaosModifier") - 4.25 * 7.5 * 1.5 / 8.5).abs() < 1e-3);
    assert_eq!(only("offensiveAetherModifier"), 0.0);
    assert_eq!(only("offensiveAetherMin"), only("offensiveFireMin") / 2.0);
}

#[test]
fn the_answers_are_kept_with_the_form_and_tell_the_gear_search_the_build() {
    let mut form = Form::default();
    form.build.damage = "fire".to_string();
    form.build.second_damage = "burn".to_string();
    form.build.weapons = "dual".to_string();
    let options = form.options("Hero").unwrap();
    assert_eq!(options.weapons, Some(WeaponSetup::Dual));
    // Pets as the main source: the gear is rated by what it gives them.
    form.build.source = "pets".to_string();
    assert_eq!(form.options("Hero").unwrap().damage.types, [DamageType::Pets]);
    // The form is what the front ends store for a character.
    let stored = toml::to_string(&form).unwrap();
    let read: Form = toml::from_str(&stored).unwrap();
    assert_eq!(read, form);
    assert_eq!(read.build.source, "pets");
    // A form stored before the wizard was there has the default answers.
    let old: Form = toml::from_str("mode = \"tank\"").unwrap();
    assert_eq!(old.build, Questions::default());
    // A wrong answer is said.
    form.build.focus = "everything".to_string();
    assert!(form.options("Hero").is_err());
}

#[test]
fn a_form_with_a_plan_tells_the_gear_search_the_plan_for_the_attributes() {
    let mut form = Form::default();
    assert_eq!(form.options("hero").unwrap().plan, None);
    form.build.planned = true;
    let shares = form.options("hero").unwrap().plan.unwrap();
    // Physical melee: physique and cunning, no spirit.
    assert!(shares[0] > shares[1] && shares[1] > 0.0);
    assert_eq!(shares[2], 0.0);
    assert!((shares.iter().sum::<f32>() - 1.0).abs() < 0.001);
    // The mark is kept with the form, and left out while there is no plan.
    let written = toml::to_string(&form).unwrap();
    assert!(written.contains("planned = true"), "{written}");
    assert_eq!(toml::from_str::<Form>(&written).unwrap(), form);
    form.build.planned = false;
    assert!(!toml::to_string(&form).unwrap().contains("planned"));
}

#[test]
fn a_build_has_one_stance_or_none() {
    let stance = |text: &str| {
        Questions {
            stance: text.to_string(),
            ..Questions::default()
        }
        .answers()
    };
    assert_eq!(stance("").unwrap().stance, None);
    assert_eq!(stance(" None ").unwrap().stance, None);
    assert_eq!(stance(" Wolf ").unwrap().stance.as_deref(), Some("Wolf"));
    assert!(stance("Wolf,Raven").is_err());
    // A name ticked in the menu takes the place of the one before.
    let mut form = Form::default();
    form.toggle(FieldId::BuildStance, "Wolf");
    form.toggle(FieldId::BuildStance, "Raven");
    assert_eq!(form.build.stance, "Raven");
    form.toggle(FieldId::BuildStance, "Raven");
    assert_eq!(form.build.stance, "");
}
