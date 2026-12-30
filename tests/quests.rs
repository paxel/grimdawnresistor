mod common;

use common::{character, game, quest_file_with, saved_quests, write_quests};
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::quests::{
    State, Step, difficulty, listing, parse_quest, parse_saved, plain, report, run,
};

fn setup(name: &str) -> GamePaths {
    let g = game(name);
    g.quest_records();
    g.write();
    let file = character("Hero").write(&g.save_dir());
    write_quests(
        &file,
        "Normal",
        &[
            (100, &[3, 3]),
            (200, &[3, 2, 1]),
            (300, &[2]),
            (400, &[1]),
            (500, &[1]),
        ],
    );
    // On elite only the gate is under way, at its first step.
    write_quests(&file, "Elite", &[(100, &[2, 1]), (200, &[1, 1, 1])]);
    character("Second").write(&g.save_dir());
    GamePaths {
        game_dir: g.game_dir(),
        save_dir: g.save_dir(),
    }
}

#[test]
fn a_quest_file_names_its_heading_its_title_and_its_steps() {
    let file = quest_file_with(
        7,
        true,
        "Old Town",
        "The Gate",
        &[
            (
                "Find the key",
                "The gate is {^n}shut. ^yAsk the smith.",
                &["Ask the smith", ""],
            ),
            ("Open the gate", "Turn the key.", &[]),
        ],
    );
    let quest = parse_quest(&file).unwrap();
    assert_eq!((quest.id, quest.main, quest.steps), (7, true, 2));
    assert_eq!(
        (quest.heading.as_str(), quest.title.as_str()),
        ("Old Town", "The Gate")
    );
    // The marks of the game for line breaks and colours are gone, and a
    // goal without a text is left out.
    assert_eq!(
        quest.tasks,
        [
            Step {
                name: "Find the key".to_string(),
                text: "The gate is shut. Ask the smith.".to_string(),
                goals: vec!["Ask the smith".to_string()],
            },
            Step {
                name: "Open the gate".to_string(),
                text: "Turn the key.".to_string(),
                goals: Vec::new(),
            },
        ]
    );
    assert_eq!(plain("a{^n}{^n}b ^rc"), "a b c");
    // A file of another layout, or one that is cut off, is no quest.
    assert_eq!(parse_quest(b"QST1\x09\0\0\0"), None);
    assert_eq!(parse_quest(&file[..40]), None);
    let mut other = file.clone();
    other[4] = 8;
    assert_eq!(parse_quest(&other), None);
    // A part of a kind that is not known: the quest is told without its
    // steps. The first block of the first step holds an action of kind 9.
    let mut strange = file.clone();
    assert_eq!(strange[48], 9);
    strange[48] = 99;
    let quest = parse_quest(&strange).unwrap();
    assert_eq!((quest.title.as_str(), quest.steps), ("The Gate", 2));
    assert!(quest.tasks.is_empty());
    // So is a quest whose parts own another number of texts than it has.
    let mut short = file.clone();
    let count = short.windows(4).position(|w| w == b"enUS").unwrap() + 4;
    short[count] -= 1;
    assert!(parse_quest(&short).unwrap().tasks.is_empty());
}

#[test]
fn the_savegame_tells_the_state_of_every_step() {
    let data = saved_quests(&[(100, &[3, 3]), (200, &[3, 2, 1]), (300, &[])]);
    assert_eq!(
        parse_saved(&data, "quests.gdd").unwrap(),
        vec![(100, vec![3, 3]), (200, vec![3, 2, 1]), (300, vec![])]
    );
    let error = parse_saved(&data[..40], "quests.gdd").unwrap_err().to_string();
    assert!(error.contains("quests.gdd"), "{error}");
    assert!(parse_saved(b"\0\0\0\0\0\0\0\0", "quests.gdd").is_err());
}

#[test]
fn the_quests_of_a_character_come_with_their_states() {
    let paths = setup("quests-list");
    // Without a difficulty it is the highest one with quests.
    let elite = listing(&paths, "hero", None).unwrap();
    assert_eq!(elite.difficulty, 1);
    let normal = listing(&paths, "Hero", Some(0)).unwrap();
    let rows: Vec<(&str, &str, State)> = normal
        .entries
        .iter()
        .map(|entry| {
            (
                entry.quest.heading.as_str(),
                entry.quest.title.as_str(),
                entry.state,
            )
        })
        .collect();
    // By heading, the main story first, then by title; the file of
    // another layout is not there.
    assert_eq!(
        rows,
        [
            ("Bounties", "Rats", State::NotStarted),
            ("Far Hills", "The Hill", State::NotStarted),
            ("Old Town", "The Gate", State::Done),
            ("Old Town", "The Road", State::Active(2)),
            ("Old Town", "The Well", State::Active(1)),
        ]
    );
    // A character without quests has started none, and nobody is nobody.
    let second = listing(&paths, "Second", None).unwrap();
    assert_eq!(second.difficulty, 0);
    assert!(
        second
            .entries
            .iter()
            .all(|entry| entry.state == State::NotStarted)
    );
    let error = listing(&paths, "Nobody", None).unwrap_err().to_string();
    assert!(error.contains("no character named Nobody"), "{error}");
    assert_eq!(difficulty("").unwrap(), None);
    assert_eq!(difficulty("Ultimate").unwrap(), Some(2));
    assert!(difficulty("hard").is_err());
}

#[test]
fn the_list_shows_what_is_open_or_everything() {
    let paths = setup("quests-report");
    let normal = listing(&paths, "Hero", Some(0)).unwrap();
    assert_eq!(
        report("Hero", &normal, false),
        "Quests of Hero, normal\n\
         \n\
         Under way: 2\n  \
         Old Town: The Road (main story), step 2 of 3: Cross the river\n      \
         The bridge is down.\n      \
         - Find planks\n      \
         - Mend the bridge\n  \
         Old Town: The Well (side quest), step 1 of 1: Clean the well\n      \
         It stinks.\n\
         \n\
         Not started, under the headings of the journal that are begun: 0\n\
         \n\
         The quests that are done, the headings not begun and the bounties are left out.\n"
    );
    assert_eq!(
        report("Hero", &normal, true),
        "Quests of Hero, normal\n\
         \n\
         Under way: 2\n  \
         Old Town: The Road (main story), step 2 of 3: Cross the river\n      \
         The bridge is down.\n      \
         - Find planks\n      \
         - Mend the bridge\n  \
         Old Town: The Well (side quest), step 1 of 1: Clean the well\n      \
         It stinks.\n\
         \n\
         Not started: 2\n  \
         Bounties: Rats (side quest); starts with: Kill rats\n  \
         Far Hills: The Hill (side quest); starts with: Climb\n\
         \n\
         Done: 1\n  \
         Old Town: The Gate (main story)\n"
    );
    // On elite the gate is under way: the rest of its heading is open,
    // the other heading is not begun.
    let text = run(&paths, "hero", None, false).unwrap();
    assert!(text.starts_with("Quests of Hero, elite\n"), "{text}");
    assert!(
        text.contains("Old Town: The Gate (main story), step 1 of 2: Find the key\n      The gate is shut. Ask the smith.\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "begun: 2\n  Old Town: The Road (main story); starts with: Leave town\n  Old Town: The Well"
        ),
        "{text}"
    );
    assert!(!text.contains("Far Hills"), "{text}");
}
