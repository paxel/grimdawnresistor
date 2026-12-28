use grimdawnresistor::damage::DamageType;
use grimdawnresistor::form::{FieldId, Form, Kind, WIZARD_FIELDS};
use grimdawnresistor::optimize::WeaponSetup;
use grimdawnresistor::wizard::{Focus, Questions, Source, Survive};

#[test]
fn the_wizard_asks_its_questions_and_the_default_answers_are_a_build() {
    assert_eq!(WIZARD_FIELDS.len(), 13);
    let answers = Questions::default().answers().unwrap();
    assert!(answers.masteries.is_empty());
    assert_eq!(answers.source, Source::Melee);
    assert_eq!(answers.second_source, None);
    assert_eq!(answers.weapons, WeaponSetup::TwoHand);
    assert_eq!(answers.damage, DamageType::Physical);
    assert_eq!(answers.second_damage, None);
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
                FieldId::BuildMasteries | FieldId::BuildKeep | FieldId::BuildAround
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
        damage: "vitality decay".to_string(),
        second_damage: "chaos".to_string(),
        survive: "leech".to_string(),
        second_survive: "leech".to_string(),
        buttons: "many".to_string(),
        focus: "single".to_string(),
        content: "Hard".to_string(),
        keep: " Werewolf ,, blood of dreeg".to_string(),
        around: "* Carver , Wolf Set,".to_string(),
        planned: false,
    };
    let answers = questions.answers().unwrap();
    assert_eq!(answers.keep, ["Werewolf", "blood of dreeg"]);
    // The mark of an owned item is no part of its name.
    assert_eq!(answers.around, ["Carver", "Wolf Set"]);
    assert_eq!(answers.masteries, ["Soldier", "occultist"]);
    assert_eq!(answers.source, Source::Pets);
    assert_eq!(answers.second_source, None);
    assert_eq!(answers.weapons, WeaponSetup::OffHand);
    assert_eq!(answers.damage, DamageType::VitalityDecay);
    assert_eq!(answers.second_damage, Some(DamageType::Chaos));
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
}

#[test]
fn the_answers_are_kept_with_the_form_and_set_the_gear_search() {
    let mut form = Form::default();
    form.build.damage = "fire".to_string();
    form.build.second_damage = "burn".to_string();
    form.build.weapons = "dual".to_string();
    form.take_build().unwrap();
    assert_eq!(form.damage, "fire,burn");
    assert_eq!(form.weapons, "dual");
    let options = form.options("Hero").unwrap();
    assert_eq!(options.weapons, Some(WeaponSetup::Dual));
    // Pets as the main source: the gear is rated by what it gives them.
    form.build.source = "pets".to_string();
    form.take_build().unwrap();
    assert_eq!(form.damage, "pets");
    // The form is what the front ends store for a character.
    let stored = toml::to_string(&form).unwrap();
    let read: Form = toml::from_str(&stored).unwrap();
    assert_eq!(read, form);
    assert_eq!(read.build.source, "pets");
    // A form stored before the wizard was there has the default answers.
    let old: Form = toml::from_str("damage = \"fire\"").unwrap();
    assert_eq!(old.build, Questions::default());
    // A wrong answer changes nothing.
    form.build.focus = "everything".to_string();
    assert!(form.take_build().is_err());
    assert_eq!(form.damage, "pets");
}

#[test]
fn a_form_with_a_plan_tells_the_gear_search_the_plan_for_the_attributes() {
    let mut form = Form::default();
    form.take_build().unwrap();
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
