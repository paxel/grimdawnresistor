use grimdawnresistor::damage::DamageType;
use grimdawnresistor::form::{FIELDS, FieldId, Form, Kind, QUEST_FIELDS, SHOP_FIELDS, WIZARD_FIELDS};
use grimdawnresistor::optimize::{Mode, WeaponSetup};
use grimdawnresistor::pool::Mules;

fn field(id: FieldId) -> &'static grimdawnresistor::form::Field {
    FIELDS.iter().find(|f| f.id == id).expect("the field")
}

#[test]
fn the_default_form_asks_for_what_the_command_line_does_by_default() {
    let mut form = Form::default();
    let options = form.options("Hero").unwrap();
    assert_eq!(options.character, "Hero");
    assert_eq!(options.mode, Mode::Damage);
    assert_eq!(options.resist.overcap, 0.0);
    assert_eq!(options.resist.sacrifice, Some(5.0));
    assert_eq!(options.resist.target, None);
    // The description of the build says what the damage is and what the
    // hands hold.
    assert_eq!(options.damage.types, [DamageType::Physical]);
    assert_eq!(options.weapons, Some(WeaponSetup::TwoHand));
    assert_eq!(options.second_set, None);
    assert_eq!(options.mules, Mules::None);
    assert!(options.locked.is_empty());
    assert!(options.excluded.is_empty());
    assert_eq!(options.time_limit.as_secs(), 30);
    assert_eq!(options.threads, grimdawnresistor::report::default_threads());
    assert!(options.threads >= 1);

    // A second set the description names is proposed too, by the mode of
    // the run; pets are rated alone.
    form.mode = "tank".to_string();
    form.build.damage = "fire".to_string();
    form.build.second_damage = "burn".to_string();
    form.build.weapons = "dual".to_string();
    form.build.second_weapons = "shield".to_string();
    let options = form.options("Hero").unwrap();
    assert_eq!(options.damage.types, [DamageType::Fire]);
    assert_eq!(options.damage.second, [DamageType::Burn]);
    assert_eq!(options.weapons, Some(WeaponSetup::Dual));
    // The second set is chosen by the mode of the run, or by its own.
    assert_eq!(options.second_set, Some(Mode::Tank));
    assert_eq!(options.second_weapons, Some(WeaponSetup::Shield));
    form.second_mode = "skills".to_string();
    let options = form.options("Hero").unwrap();
    assert_eq!(
        (options.mode, options.second_set),
        (Mode::Tank, Some(Mode::Skills))
    );
    form.second_mode = "heavy".to_string();
    assert!(form.options("Hero").is_err());
    // Without a second set its mode counts for nothing.
    form.second_mode = "skills".to_string();
    form.build.second_weapons = String::new();
    assert_eq!(form.options("Hero").unwrap().second_set, None);
    form.build.second_weapons = "shield".to_string();
    form.second_mode = String::new();
    form.build.source = "pets".to_string();
    assert_eq!(form.options("Hero").unwrap().damage.types, [DamageType::Pets]);
    // An answer that is none is said.
    form.build.second_weapons = "three".to_string();
    let error = form.options("Hero").unwrap_err().to_string();
    assert!(
        error.starts_with("second weapons: unknown answer three"),
        "{error}"
    );
}

#[test]
fn every_value_a_choice_offers_is_one_the_search_takes() {
    for field in FIELDS.iter().chain(&WIZARD_FIELDS) {
        let Kind::Choice(values) = field.kind else {
            continue;
        };
        for (value, label) in values {
            let mut form = Form::default();
            *form.text_mut(field.id).expect("a text") = (*value).to_string();
            assert!(
                form.options("Hero").is_ok(),
                "{}: {value:?} is refused: {:?}",
                field.label,
                form.options("Hero").err()
            );
            assert_eq!(form.shown(field), *label);
        }
    }
}

#[test]
fn stepping_goes_round_the_values_of_a_choice_and_switches_a_flag() {
    let mut form = Form::default();
    let mode = field(FieldId::Mode);
    assert_eq!(form.shown(mode), "damage");
    form.step(mode, true);
    assert_eq!(form.mode, "skills");
    form.step(mode, false);
    form.step(mode, false);
    assert_eq!(form.mode, "tank");
    form.step(mode, true);
    assert_eq!(form.mode, "damage");
    let second = WIZARD_FIELDS
        .iter()
        .find(|field| field.id == FieldId::BuildSecondWeapons)
        .expect("the field");
    assert_eq!(form.shown(second), "none");
    form.step(second, false);
    assert_eq!(form.build.second_weapons, "offhand");

    let respec = field(FieldId::Respec);
    assert_eq!(form.shown(respec), "no");
    form.step(respec, true);
    assert!(form.respec);
    assert!(form.flag(FieldId::Respec));
    assert_eq!(form.shown(respec), "yes");
    // A text field does not step.
    form.step(field(FieldId::Target), true);
    assert_eq!(form.target, "");
}

#[test]
fn every_field_reads_and_writes_its_own_part_of_the_form() {
    let mut form = Form::default();
    // The fields of the gear search, the questions of the build wizard and
    // the filters of the item database.
    let fields: Vec<_> = FIELDS
        .iter()
        .chain(&WIZARD_FIELDS)
        .chain(&SHOP_FIELDS)
        .chain(&QUEST_FIELDS)
        .collect();
    for (n, field) in fields.iter().enumerate() {
        match field.kind {
            Kind::Flag => {
                assert!(form.text_mut(field.id).is_none());
                *form.flag_mut(field.id).expect("a flag") = true;
            }
            Kind::Text | Kind::Choice(_) | Kind::Pick(_) => {
                assert!(form.flag_mut(field.id).is_none());
                *form.text_mut(field.id).expect("a text") = format!("value {n}");
            }
        }
    }
    // Nothing overwrote anything else.
    for (n, field) in fields.iter().enumerate() {
        match field.kind {
            Kind::Flag => assert!(form.flag(field.id), "{}", field.label),
            Kind::Text | Kind::Choice(_) | Kind::Pick(_) => {
                assert_eq!(form.text(field.id), format!("value {n}"));
            }
        }
    }
    // And no option of the form is missing from the list.
    let written = toml::to_string(&form).unwrap();
    assert!(!written.contains("= \"\""), "{written}");
    assert!(!written.contains("= false"), "{written}");
}

#[test]
fn every_kind_the_item_database_offers_is_one_its_items_have() {
    use grimdawnresistor::itemdb::{KINDS, kind_name};
    let field = SHOP_FIELDS.iter().find(|field| field.label == "Kind").unwrap();
    let Kind::Choice(values) = field.kind else {
        panic!("the kind is no choice");
    };
    let known: Vec<&str> = KINDS.iter().map(|kind| kind_name(*kind)).collect();
    for (value, _) in values
        .iter()
        .filter(|(value, _)| !value.is_empty() && *value != "set")
    {
        assert!(known.contains(value), "{value} is no kind of item");
    }
    // And every kind can be chosen.
    for kind in known {
        assert!(
            values.iter().any(|(value, _)| *value == kind),
            "{kind} is not offered"
        );
    }
    // What the choices and the ticked features hold is a filter.
    let mut form = Form::default();
    for (value, _) in values {
        form.shop.kind = value.to_string();
        form.shop.filter(None).unwrap();
    }
    form.shop.features = "fire-resistance,pets".to_string();
    form.shop.sort = "feature".to_string();
    form.shop.rarity = "epic".to_string();
    let filter = form.shop.filter(Some(40)).unwrap();
    assert_eq!((filter.level, filter.features.len()), (Some(40), 2));
}

#[test]
fn what_makes_no_sense_is_said_in_words() {
    let form = |change: fn(&mut Form)| {
        let mut form = Form::default();
        change(&mut form);
        form.options("Hero").unwrap_err().to_string()
    };
    assert_eq!(
        form(|f| f.overcap = "-1".to_string()),
        "--overcap cannot be negative"
    );
    assert_eq!(
        form(|f| f.target = "high".to_string()),
        "target: high is not a number"
    );
    assert_eq!(
        form(|f| f.time_limit = "soon".to_string()),
        "time limit: soon is not a number"
    );
    assert_eq!(
        form(|f| f.threads = "many".to_string()),
        "threads: many is not a number"
    );
    assert_eq!(
        form(|f| f.threads = "0".to_string()),
        "--threads needs at least 1"
    );
    assert_eq!(
        form(|f| {
            f.mules = "Bank".to_string();
            f.mules_all = true;
        }),
        "name the mules or take all of them, not both"
    );
}

#[test]
fn a_pick_field_keeps_the_ticked_names_as_a_list_the_options_understand() {
    use grimdawnresistor::form::List;
    let mut form = Form::default();
    form.toggle(FieldId::Lock, "ring1");
    form.toggle(FieldId::Lock, "relic");
    assert_eq!(form.lock, "ring1,relic");
    assert_eq!(form.picked(FieldId::Lock), ["ring1", "relic"]);
    assert_eq!(form.shown(field(FieldId::Lock)), "ring1, relic");
    // Ticking a name again takes it off, however it was written.
    form.lock = "Ring1 , relic".to_string();
    form.toggle(FieldId::Lock, "ring1");
    assert_eq!(form.lock, "relic");
    form.toggle(FieldId::Resistances, "stun");
    form.toggle(FieldId::Mules, "Bank One");
    form.toggle(FieldId::Mules, "Bank2");
    assert_eq!(form.mules, "Bank One,Bank2");
    // Every name a menu offers is one the options take.
    for (id, list) in [
        (FieldId::Resistances, List::Resistances),
        (FieldId::Lock, List::Slots),
    ] {
        assert_eq!(field(id).kind, Kind::Pick(list));
        for name in list.names() {
            let mut one = Form::default();
            one.toggle(id, &name);
            one.options("Hero")
                .unwrap_or_else(|e| panic!("{id:?} {name}: {e}"));
        }
    }
    form.options("Hero").unwrap();
}

#[test]
fn the_stance_of_the_build_decides_which_skill_levels_the_gear_search_counts() {
    use grimdawnresistor::skills::SkillGoal;
    // The gear search is told the stance of the description.
    let mut form = Form::default();
    assert_eq!(form.options("Hero").unwrap().stance, None);
    form.build.stance = "Wolf".to_string();
    assert_eq!(form.options("Hero").unwrap().stance.as_deref(), Some("Wolf"));
    // A form, a skill that fires with a default weapon attack, and one
    // that is neither.
    let mut goal = SkillGoal::of(&[
        ("records/skills/wolf.dbr", "Wolf", 10, 4),
        ("records/skills/bite.dbr", "Bite", 10, 4),
        ("records/skills/howl.dbr", "Howl", 10, 4),
    ]);
    goal.skills[0].form = true;
    goal.skills[1].pool = true;
    let names =
        |goal: SkillGoal| -> Vec<String> { goal.skills.into_iter().map(|skill| skill.name).collect() };
    // In a form nothing fires with a default weapon attack.
    assert_eq!(names(goal.clone().in_stance(Some("Wolf"))), ["Wolf", "Howl"]);
    // A build that fights with its weapons has nothing of a form.
    assert_eq!(names(goal.in_stance(None)), ["Bite", "Howl"]);
}
