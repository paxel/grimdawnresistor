use grimdawnresistor::damage::DamageType;
use grimdawnresistor::form::{FieldId, Form, Kind, WIZARD_FIELDS};
use grimdawnresistor::optimize::WeaponSetup;
use grimdawnresistor::wizard::{Focus, Questions, Source, Style, Survive};

#[test]
fn the_wizard_asks_ten_questions_and_the_default_answers_are_a_build() {
    assert_eq!(WIZARD_FIELDS.len(), 10);
    let answers = Questions::default().answers().unwrap();
    assert!(answers.masteries.is_empty());
    assert_eq!(answers.source, Source::Melee);
    assert_eq!(answers.second_source, None);
    assert_eq!(answers.weapons, WeaponSetup::TwoHand);
    assert_eq!(answers.damage, DamageType::Physical);
    assert_eq!(answers.second_damage, None);
    assert_eq!(answers.survive, Survive::Armor);
    assert_eq!(answers.second_survive, None);
    assert_eq!(answers.style, Style::Few);
    assert_eq!(answers.focus, Focus::Area);
}

#[test]
fn every_choice_of_every_question_is_an_answer() {
    for field in &WIZARD_FIELDS {
        let Kind::Choice(values) = field.kind else {
            assert_eq!(field.id, FieldId::BuildMasteries);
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
        style: "many".to_string(),
        focus: "single".to_string(),
    };
    let answers = questions.answers().unwrap();
    assert_eq!(answers.masteries, ["Soldier", "occultist"]);
    assert_eq!(answers.source, Source::Pets);
    assert_eq!(answers.second_source, None);
    assert_eq!(answers.weapons, WeaponSetup::OffHand);
    assert_eq!(answers.damage, DamageType::VitalityDecay);
    assert_eq!(answers.second_damage, Some(DamageType::Chaos));
    assert_eq!(answers.survive, Survive::Leech);
    assert_eq!(answers.second_survive, None);
    assert_eq!(answers.style, Style::Many);
    assert_eq!(answers.focus, Focus::Single);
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
