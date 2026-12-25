mod common;

use common::{character, game, item, num, text};
use grimdawnresistor::character::Character;
use grimdawnresistor::game::GameData;
use grimdawnresistor::item::{ItemKind, Slot, Stats};
use grimdawnresistor::paths::GamePaths;
use grimdawnresistor::pool::{Location, Mules, Pool};
use grimdawnresistor::recipes::Recipes;
use grimdawnresistor::stash::{Materials, SharedStash};

fn open(game: &common::TestGame) -> GameData {
    game.write();
    let paths = GamePaths {
        game_dir: game.game_dir(),
        save_dir: game.save_dir(),
    };
    GameData::open(&paths).unwrap()
}

fn parse(c: &common::TestCharacter) -> Character {
    Character::parse(&c.bytes(), "test").unwrap()
}

#[test]
fn an_item_is_the_sum_of_base_affixes_component_and_augment() {
    let mut g = game("pool-sum");
    let helm = g.gear(
        "helm",
        "ArmorProtective_Head",
        "Iron Helm",
        &[
            ("defensiveFire", num(10.0)),
            ("levelRequirement", num(20.0)),
            ("itemSetName", text("Records/Sets/Iron.dbr")),
        ],
    );
    let prefix = g.affix(
        "prefix",
        "Sturdy",
        &[("defensiveFire", num(5.0)), ("levelRequirement", num(35.0))],
    );
    let suffix = g.affix("suffix", "of Frost", &[("defensiveCold", num(12.0))]);
    let shell = g.attachment(
        "shell",
        "ItemRelic",
        "Rigid Shell",
        &[("defensiveLightning", num(20.0))],
    );
    let powder = g.attachment(
        "powder",
        "ItemEnchantment",
        "Powder",
        &[("offensiveFireModifier", num(8.0))],
    );
    let data = open(&g);

    let saved = parse(&{
        let mut c = character("Hero");
        c.gear[0] = item(&helm)
            .prefix(&prefix)
            .suffix(&suffix)
            .component(&shell)
            .augment(&powder);
        c
    })
    .gear[0]
        .clone();
    let resolved = data.resolve(&saved).unwrap().unwrap();
    assert_eq!(resolved.name, "Sturdy Iron Helm of Frost");
    assert_eq!(resolved.kind, ItemKind::Head);
    assert_eq!(resolved.stats.get("defensiveFire"), 15.0);
    assert_eq!(resolved.stats.get("defensiveCold"), 12.0);
    assert_eq!(resolved.stats.get("defensiveLightning"), 20.0);
    assert_eq!(resolved.stats.get("offensiveFireModifier"), 8.0);
    assert_eq!(resolved.requirements.level, 35);
    assert_eq!(resolved.set.as_deref(), Some("records/sets/iron.dbr"));
    assert_eq!(resolved.component.as_deref(), Some("Rigid Shell"));
    assert_eq!(resolved.augment.as_deref(), Some("Powder"));
}

#[test]
fn the_pool_takes_mule_bags_but_not_what_mules_wear() {
    let mut g = game("pool-mules");
    let helm = g.gear("helm", "ArmorProtective_Head", "Helm", &[]);
    let ring = g.gear("ring", "ArmorJewelry_Ring", "Ring", &[]);
    let sword = g.gear("sword", "WeaponMelee_Sword", "Sword", &[]);
    let shield = g.gear("shield", "WeaponArmor_Shield", "Shield", &[]);
    let boots = g.gear("boots", "ArmorProtective_Feet", "Boots", &[]);
    let belt = g.gear("belt", "ArmorProtective_Waist", "Belt", &[]);
    let potion = "records/items/potion.dbr";
    g.arz.record(potion, &[("Class", text("OneShot_PotionHealth"))]);
    let data = open(&g);

    let mut hero = character("Hero");
    hero.gear[0] = item(&helm);
    hero.weapons[0] = [item(&sword), item(&shield)];
    hero.weapons[1] = [item(&sword), item("")];
    hero.bags = vec![vec![item(&ring).at(2, 3), item(potion).stack(5)]];
    hero.stash = vec![vec![], vec![item(&boots).at(0, 1)]];
    let mut mule = character("Mule");
    mule.gear[0] = item(&helm);
    mule.weapons[0] = [item(&sword), item("")];
    mule.bags = vec![vec![], vec![item(&belt).at(4, 5)]];
    mule.stash = vec![vec![item(&ring)]];
    let shared = SharedStash::parse(
        &common::shared_stash_bytes(
            &[vec![], vec![item(&helm).at(7, 8), item("records/items/gone.dbr")]],
            11,
        ),
        "test",
    )
    .unwrap();

    let pool = Pool::build(&data, &[parse(&mule), parse(&hero)], &shared, "hero").unwrap();
    let found: Vec<(String, String)> = pool
        .items
        .iter()
        .map(|i| (i.item.name.clone(), i.location.to_string()))
        .collect();
    let expected = [
        ("Helm", "equipped (head)"),
        ("Sword", "equipped (mainhand)"),
        ("Shield", "equipped (offhand)"),
        ("Sword", "second weapon set"),
        ("Ring", "Hero, bag 1, column 3 row 4"),
        ("Boots", "Hero, personal stash tab 2, column 1 row 2"),
        ("Belt", "Mule, bag 2, column 5 row 6"),
        ("Ring", "Mule, personal stash tab 1, column 1 row 1"),
        ("Helm", "shared stash tab 2, column 8 row 9"),
    ];
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    assert_eq!(found, expected);
    assert_eq!(pool.unknown, 1);
    assert_eq!(pool.equipped(Slot::Head).unwrap().item.name, "Helm");
    assert!(pool.equipped(Slot::Ring1).is_none());
    assert!(matches!(pool.items[4].location, Location::Bag { .. }));

    // What the mule wears joins the pool only when the mule is named.
    let characters = [parse(&mule), parse(&hero)];
    let worn_by_mule = |mules: &Mules| -> Vec<(String, String)> {
        let mut with = pool.clone();
        with.add_mules(&data, &characters, "hero", mules).unwrap();
        with.items[pool.items.len()..]
            .iter()
            .map(|i| (i.item.name.clone(), i.location.to_string()))
            .collect()
    };
    assert!(worn_by_mule(&Mules::None).is_empty());
    let expected = vec![
        ("Helm".to_string(), "Mule, equipped (head)".to_string()),
        ("Sword".to_string(), "Mule, weapon set 1 (mainhand)".to_string()),
    ];
    assert_eq!(worn_by_mule(&Mules::All), expected);
    // Blanks around a name and its case do not count; a name counts once.
    assert_eq!(worn_by_mule(&Mules::parse(" mule ,Mule").unwrap()), expected);
    assert_eq!(
        Mules::parse("Bank One, Bank2").unwrap(),
        Mules::Named(vec!["Bank One".to_string(), "Bank2".to_string()])
    );
    assert!(Mules::parse(" , ").is_err());

    let refused = |list: &str| {
        pool.clone()
            .add_mules(&data, &characters, "hero", &Mules::parse(list).unwrap())
            .unwrap_err()
            .to_string()
    };
    assert!(
        refused("Nobody").contains("no other character named Nobody; found: Mule"),
        "{}",
        refused("Nobody")
    );
    assert!(
        refused("Hero").contains("cannot be a mule"),
        "{}",
        refused("Hero")
    );
}

#[test]
fn weapon_set_one_is_the_main_set_whichever_is_in_hand() {
    let mut g = game("pool-main-set");
    let sword = g.gear("sword", "WeaponMelee_Sword", "Sword", &[]);
    let shield = g.gear("shield", "WeaponArmor_Shield", "Shield", &[]);
    let axe = g.gear("axe", "WeaponMelee_Axe", "Axe", &[]);
    let data = open(&g);
    let shared = SharedStash::parse(&common::shared_stash_bytes(&[], 11), "test").unwrap();

    let places = |in_hand_second: bool| {
        let mut hero = character("Hero");
        hero.weapons[0] = [item(&sword), item(&shield)];
        hero.weapons[1] = [item(&axe), item("")];
        hero.alternate_active = in_hand_second;
        let pool = Pool::build(&data, &[parse(&hero)], &shared, "Hero").unwrap();
        pool.items
            .iter()
            .map(|i| (i.item.name.clone(), i.location.clone()))
            .collect::<Vec<_>>()
    };
    let expected = vec![
        ("Sword".to_string(), Location::Equipped(Slot::MainHand)),
        ("Shield".to_string(), Location::Equipped(Slot::OffHand)),
        ("Axe".to_string(), Location::WeaponSwap(Slot::MainHand)),
    ];
    assert_eq!(places(false), expected);
    assert_eq!(places(true), expected);
}

#[test]
fn an_unknown_character_is_an_error() {
    let g = game("pool-unknown");
    let data = open(&g);
    let hero = parse(&character("Hero"));
    assert!(Pool::build(&data, &[hero], &SharedStash::default(), "Nobody").is_err());
}

#[test]
fn builds_a_pool_from_the_installed_game() {
    let (Some(game_dir), Some(save_dir)) = (common::real_game_dir(), common::real_save_dir()) else {
        return;
    };
    let paths = GamePaths { game_dir, save_dir };
    let data = GameData::open(&paths).unwrap();
    let characters: Vec<Character> = paths
        .character_files()
        .iter()
        .map(|f| Character::open(f).unwrap())
        .collect();
    let shared = SharedStash::open(&paths.save_dir.join(SharedStash::file_name(false))).unwrap();
    let pool = Pool::build(&data, &characters, &shared, &characters[0].name).unwrap();
    assert!(pool.items.len() > 20);
    assert_eq!(pool.unknown, 0);
    for entry in &pool.items {
        assert!(!entry.item.name.starts_with("tag"), "{}", entry.item.name);
        assert!(!entry.item.name.starts_with("records/"), "{}", entry.item.name);
    }
}

#[test]
fn attribute_requirements_come_from_the_equations_of_the_item_type() {
    let mut g = game("pool-requirements");
    g.arz.record(
        "records/game/itemcostformulas.dbr",
        &[
            ("headStrengthEquation", text("itemLevel*2+10")),
            ("daggerDexterityEquation", text("(itemLevel^2)/4 - 1.4")),
            ("daggerIntelligenceEquation", text("itemLevel + totalAttCount")),
        ],
    );
    g.arz.record(
        "records/game/heavy.dbr",
        &[("headStrengthEquation", text("itemLevel*5"))],
    );
    let helm = g.gear(
        "helm",
        "ArmorProtective_Head",
        "Helm",
        &[("itemLevel", num(20.0))],
    );
    let heavy = g.gear(
        "heavy",
        "ArmorProtective_Head",
        "Heavy Helm",
        &[
            ("itemLevel", num(20.0)),
            ("itemCostName", text("records/game/heavy.dbr")),
        ],
    );
    let dagger = g.gear(
        "dagger",
        "WeaponMelee_Dagger",
        "Dagger",
        &[("itemLevel", num(10.0)), ("levelRequirement", num(8.0))],
    );
    let relic = g.gear("relic", "ItemArtifact", "Relic", &[("itemLevel", num(30.0))]);
    let data = open(&g);

    let mut c = character("Hero");
    c.gear[0] = item(&helm);
    c.gear[1] = item(&heavy);
    c.gear[2] = item(&dagger);
    c.gear[3] = item(&relic);
    let c = parse(&c);
    let required = |n: usize| data.resolve(&c.gear[n]).unwrap().unwrap().requirements.attributes;
    assert_eq!(required(0), [50.0, 0.0, 0.0]);
    assert_eq!(required(1), [100.0, 0.0, 0.0]);
    // 100/4 - 1.4 = 23.6, rounded; 10 + (8 - 1).
    assert_eq!(required(2), [0.0, 24.0, 17.0]);
    assert_eq!(required(3), [0.0, 0.0, 0.0]);
}

#[test]
fn masteries_and_passives_raise_the_attributes_of_the_savegame() {
    let mut g = game("pool-attributes");
    g.arz.record(
        "records/skills/mastery.dbr",
        &[
            ("Class", text("Skill_Mastery")),
            ("characterStrength", common::Field::Float(vec![5.0, 10.0, 15.0])),
        ],
    );
    g.arz.record(
        "records/skills/star.dbr",
        &[
            ("Class", text("Skill_Passive")),
            ("characterDexterity", num(12.0)),
            ("characterStrengthModifier", num(4.0)),
        ],
    );
    g.arz.record(
        "records/skills/aura.dbr",
        &[
            ("Class", text("Skill_BuffSelfToggled")),
            ("characterStrength", num(500.0)),
        ],
    );
    let data = open(&g);
    let mut c = character("Hero");
    c.physique = 100.0;
    c.cunning = 60.0;
    c.spirit = 50.0;
    c.skills = vec![
        ("records/skills/mastery.dbr".to_string(), 3, true),
        ("records/skills/star.dbr".to_string(), 1, true),
        ("records/skills/aura.dbr".to_string(), 1, true),
        ("records/skills/mastery.dbr".to_string(), 2, false),
    ];
    let c = parse(&c);
    assert_eq!(c.skills.as_ref().unwrap().len(), 3);
    let base = data.attribute_base(&c).unwrap();
    assert_eq!(base.flat, [115.0, 72.0, 50.0]);
    assert_eq!(base.percent, [4.0, 0.0, 0.0]);
    assert_eq!(base.total(), [115.0 * 1.04, 72.0, 50.0]);
}

#[test]
fn every_installed_character_can_wear_what_it_wears() {
    let (Some(game_dir), Some(save_dir)) = (common::real_game_dir(), common::real_save_dir()) else {
        return;
    };
    let paths = GamePaths { game_dir, save_dir };
    let data = GameData::open(&paths).unwrap();
    for file in paths.character_files() {
        let c = Character::open(&file).unwrap();
        assert!(c.skills.is_some(), "{}: skills not read", c.name);
        let mut bonus = data.attribute_base(&c).unwrap();
        let weapons = c.weapons();
        let worn: Vec<_> = c
            .gear
            .iter()
            .chain([&weapons.main_hand, &weapons.off_hand])
            .filter_map(|saved| data.resolve(saved).unwrap())
            .collect();
        for item in &worn {
            bonus.add(&grimdawnresistor::item::AttributeBonus::of(&item.stats));
        }
        let total = bonus.total();
        for item in &worn {
            assert!(
                item.requirements.level <= c.level,
                "{}: {} needs level {}",
                c.name,
                item.name,
                item.requirements.level
            );
            for n in 0..3 {
                assert!(
                    item.requirements.attributes[n] <= total[n] + 0.5,
                    "{}: {} needs {} {}, the character has {}",
                    c.name,
                    item.name,
                    item.requirements.attributes[n],
                    grimdawnresistor::item::ATTRIBUTE_NAMES[n],
                    total[n]
                );
            }
        }
    }
}

#[test]
fn set_bonuses_are_read_per_number_of_pieces() {
    let mut g = game("pool-sets");
    let set = "records/items/lootsets/flame.dbr";
    let helm = g.gear(
        "flamehelm",
        "ArmorProtective_Head",
        "Flame Helm",
        &[("itemSetName", text(set))],
    );
    let boots = g.gear(
        "flameboots",
        "ArmorProtective_Feet",
        "Flame Boots",
        &[("itemSetName", text(set))],
    );
    let belt = g.gear(
        "flamebelt",
        "ArmorProtective_Waist",
        "Flame Belt",
        &[("itemSetName", text(set))],
    );
    g.arz.record(
        set,
        &[
            ("setName", text("tagFlameSet")),
            (
                "setMembers",
                common::Field::Text(vec![helm.clone(), boots.clone(), belt.clone()]),
            ),
            ("defensiveFire", common::Field::Float(vec![0.0, 10.0, 10.0])),
            (
                "offensiveFireModifier",
                common::Field::Float(vec![0.0, 0.0, 50.0]),
            ),
        ],
    );
    g.texts.push_str("tagFlameSet=Flame Regalia\n");
    let data = open(&g);

    let mut c = character("Hero");
    c.gear[0] = item(&helm);
    c.gear[4] = item(&boots);
    c.bags[0].push(item(&belt));
    c.bags[0].push(item(&helm));
    let pool = Pool::build(&data, &[parse(&c)], &SharedStash::default(), "Hero").unwrap();

    let bonus = pool.sets.values().next().unwrap();
    assert_eq!(bonus.name, "Flame Regalia");
    assert_eq!(bonus.tiers.len(), 3);
    assert_eq!(pool.set_stats(&[0]).get("defensiveFire"), 0.0);
    assert_eq!(pool.set_stats(&[0, 1]).get("defensiveFire"), 10.0);
    // The second helm adds no piece.
    assert_eq!(pool.set_stats(&[0, 1, 3]).get("offensiveFireModifier"), 0.0);
    assert_eq!(pool.set_stats(&[0, 1, 2]).get("offensiveFireModifier"), 50.0);
    assert_eq!(pool.worn_sets(&[0, 1, 2])[0].1, 3);
}

#[test]
fn complete_loose_components_are_collected_with_their_targets() {
    let mut g = game("pool-components");
    let ember = g.attachment(
        "ember",
        "ItemRelic",
        "Ember",
        &[
            ("completedRelicLevel", common::int(1)),
            ("levelRequirement", common::int(15)),
            ("head", common::int(1)),
            ("ring", common::int(1)),
            ("chest", common::int(0)),
            ("defensiveFire", num(12.0)),
        ],
    );
    let shard = g.attachment(
        "shard",
        "ItemRelic",
        "Shard",
        &[("completedRelicLevel", common::int(3))],
    );
    let augment = g.attachment("powder", "ItemEnchantment", "Powder", &[("head", common::int(1))]);
    let helm = g.gear("plainhelm", "ArmorProtective_Head", "Helm", &[]);
    let sword = g.gear("plainsword", "WeaponMelee_Sword", "Sword", &[]);
    let data = open(&g);

    let mut c = character("Hero");
    let mut stack = item(&ember);
    stack.stack = 4;
    c.bags[0].push(stack);
    c.bags[0].push(item(&shard));
    c.bags[0].push(item(&augment));
    c.gear[0] = item(&helm);
    c.weapons[0][0] = item(&sword);
    let pool = Pool::build(&data, &[parse(&c)], &SharedStash::default(), "Hero").unwrap();

    assert_eq!(pool.components.len(), 1);
    let loose = &pool.components[0];
    assert_eq!(loose.component.name, "Ember");
    assert_eq!(loose.count, 4);
    assert_eq!(loose.component.level_requirement, 15);
    assert_eq!(loose.component.fits, vec!["head", "ring"]);
    assert_eq!(loose.component.stats.get("defensiveFire"), 12.0);
    assert!(matches!(loose.location, Location::Bag { .. }));
    assert_eq!(pool.equipped(Slot::Head).unwrap().item.component_slot, "head");
    assert_eq!(
        pool.equipped(Slot::MainHand).unwrap().item.component_slot,
        "sword"
    );
}

#[test]
fn components_of_the_material_storage_are_loose_components() {
    let mut g = game("materials");
    let ember = g.attachment(
        "ember",
        "ItemRelic",
        "Ember",
        &[
            ("completedRelicLevel", common::int(3)),
            ("head", common::int(1)),
            ("defensiveFire", num(12.0)),
        ],
    );
    let spent = g.attachment("spent", "ItemRelic", "Spent", &[("head", common::int(1))]);
    let scrap = g.gear("scrap", "ItemNote", "Scrap", &[]);
    let data = open(&g);

    let entries = [
        (ember.as_str(), 318),
        (spent.as_str(), 0),
        (scrap.as_str(), 207),
        ("records/gone.dbr", 3),
    ];
    let materials = Materials::parse(&common::materials_bytes(&entries), "test").unwrap();
    let mut pool = Pool::build(
        &data,
        &[parse(&character("Hero"))],
        &SharedStash::default(),
        "Hero",
    )
    .unwrap();
    pool.add_materials(&data, &materials).unwrap();

    assert_eq!(pool.components.len(), 1);
    let loose = &pool.components[0];
    assert_eq!((loose.component.name.as_str(), loose.count), ("Ember", 318));
    assert_eq!(loose.location, Location::Materials);
    assert_eq!(loose.location.to_string(), "material storage");
}

#[test]
fn a_component_of_a_learned_recipe_is_offered_as_often_as_the_materials_allow() {
    let mut g = game("recipes");
    let silver = g.attachment("silver", "ItemRelic", "Silver", &[("head", common::int(1))]);
    let scrap = g.attachment("scrap", "QuestItem", "Scrap", &[]);
    let steel = g.attachment(
        "steel",
        "ItemRelic",
        "Blessed Steel",
        &[("head", common::int(1)), ("defensiveFire", num(20.0))],
    );
    let salt = g.attachment("salt", "ItemRelic", "Salt", &[("head", common::int(1))]);
    let formula = |g: &mut common::TestGame, id: &str, result: &str, first: &str| {
        g.attachment(
            id,
            "ItemArtifactFormula",
            id,
            &[
                ("artifactName", common::text(result)),
                ("artifactCreationCost", common::text("1500")),
                ("reagentBaseBaseName", common::text(&scrap)),
                ("reagentBaseQuantity", common::int(3)),
                ("reagent1BaseName", common::text(first)),
                ("reagent1Quantity", common::int(3)),
            ],
        )
    };
    let steel_formula = formula(&mut g, "steelformula", &steel, &silver.to_uppercase());
    let salt_formula = formula(&mut g, "saltformula", &salt, "records/items/attach/missing.dbr");
    let data = open(&g);

    let materials = Materials::parse(
        &common::materials_bytes(&[(silver.as_str(), 7), (scrap.as_str(), 100)]),
        "test",
    )
    .unwrap();
    let recipes = Recipes::parse(
        &common::recipes_bytes(&[&steel_formula, &salt_formula, "records/unknown.dbr"]),
        "test",
    )
    .unwrap();
    let mut pool = Pool::build(
        &data,
        &[parse(&character("Hero"))],
        &SharedStash::default(),
        "Hero",
    )
    .unwrap();
    pool.add_materials(&data, &materials).unwrap();
    pool.add_recipes(&data, &recipes).unwrap();

    let crafted: Vec<_> = pool
        .components
        .iter()
        .filter(|c| matches!(c.location, Location::Craft { .. }))
        .collect();
    assert_eq!(crafted.len(), 1);
    assert_eq!(
        (crafted[0].component.name.as_str(), crafted[0].count),
        ("Blessed Steel", 2)
    );
    assert_eq!(crafted[0].needs, vec![(scrap.clone(), 3), (silver.clone(), 3)]);
    assert_eq!(
        crafted[0].location.to_string(),
        "craft from 3 Scrap, 3 Silver, 1500 iron"
    );
}

#[test]
fn gear_of_a_learned_recipe_joins_the_pool_with_its_base_values() {
    let mut g = game("gearrecipes");
    let scrap = g.attachment("scrap", "QuestItem", "Scrap", &[]);
    let boots = g.gear(
        "madeboots",
        "ArmorProtective_Feet",
        "Made Boots",
        &[("defensiveCold", num(18.0))],
    );
    let formula = g.attachment(
        "bootsformula",
        "ItemArtifactFormula",
        "Boots Formula",
        &[
            ("artifactName", common::text("records/items/loottables/boots.dbr")),
            ("forcedRandomArtifactName", common::text(&boots)),
            ("artifactCreationCost", common::text("3000")),
            ("reagentBaseBaseName", common::text(&scrap)),
            ("reagentBaseQuantity", common::int(2)),
        ],
    );
    let data = open(&g);
    let recipes = Recipes::parse(&common::recipes_bytes(&[&formula]), "test").unwrap();
    for (stored, copies) in [(1, 0), (3, 1), (9, 2)] {
        let materials =
            Materials::parse(&common::materials_bytes(&[(scrap.as_str(), stored)]), "test").unwrap();
        let mut pool = Pool::build(
            &data,
            &[parse(&character("Hero"))],
            &SharedStash::default(),
            "Hero",
        )
        .unwrap();
        pool.add_materials(&data, &materials).unwrap();
        pool.add_recipes(&data, &recipes).unwrap();
        assert_eq!(pool.items.len(), copies, "{stored} scrap");
        if let Some(made) = pool.items.first() {
            assert_eq!(made.item.name, "Made Boots");
            assert_eq!(made.item.stats.get("defensiveCold"), 18.0);
            assert_eq!(made.location.to_string(), "craft from 2 Scrap, 3000 iron");
            assert_eq!(made.location.needs(), vec![(scrap.as_str(), 2)]);
        }
    }
}

#[test]
fn a_recipe_every_smith_knows_counts_and_a_missing_ingredient_is_made_first() {
    let mut g = game("startrecipes");
    let ore = g.attachment("ore", "QuestItem", "Ore", &[]);
    let scrap = g.attachment("scrap", "QuestItem", "Scrap", &[]);
    let silver = g.attachment("silver", "ItemRelic", "Silver", &[("head", common::int(1))]);
    let steel = g.attachment(
        "steel",
        "ItemRelic",
        "Blessed Steel",
        &[("head", common::int(1)), ("defensiveFire", num(20.0))],
    );
    let lost = g.attachment("lost", "ItemRelic", "Lost", &[("head", common::int(1))]);
    let formula = |g: &mut common::TestGame, id: &str, result: &str, parts: &[(&str, i32)], cost: &str| {
        let mut fields = vec![
            ("artifactName".to_string(), common::text(result)),
            ("artifactCreationCost".to_string(), common::text(cost)),
        ];
        for (number, (record, count)) in parts.iter().enumerate() {
            let field = if number == 0 {
                "reagentBase".to_string()
            } else {
                format!("reagent{number}")
            };
            fields.push((format!("{field}BaseName"), common::text(record)));
            fields.push((format!("{field}Quantity"), common::int(*count)));
        }
        let fields: Vec<(&str, common::Field)> = fields
            .iter()
            .map(|(name, field)| (name.as_str(), field.clone()))
            .collect();
        g.attachment(id, "ItemArtifactFormula", id, &fields)
    };
    let silver_formula = formula(&mut g, "silverformula", &silver, &[(&ore, 2)], "100");
    let steel_formula = formula(
        &mut g,
        "steelformula",
        &steel,
        &[(&scrap, 3), (&silver, 3)],
        "1500",
    );
    // Its ingredient is neither stored nor made by any recipe.
    let lost_formula = formula(
        &mut g,
        "lostformula",
        &lost,
        &[("records/items/attach/gone.dbr", 1)],
        "1",
    );
    g.arz.record(
        "records/ui/inventor/craftingpanel/crafting_table.dbr",
        &[(
            "craftingDefaultRecipes",
            common::Field::Text(vec![
                silver_formula.to_uppercase(),
                steel_formula.clone(),
                lost_formula,
            ]),
        )],
    );
    let data = open(&g);

    // The steel recipe is learned as well: it counts once.
    let recipes = Recipes::parse(&common::recipes_bytes(&[&steel_formula]), "test").unwrap();
    let crafted = |ore_stored: u32| {
        let materials = Materials::parse(
            &common::materials_bytes(&[
                (silver.as_str(), 1),
                (scrap.as_str(), 100),
                (ore.as_str(), ore_stored),
            ]),
            "test",
        )
        .unwrap();
        let mut pool = Pool::build(
            &data,
            &[parse(&character("Hero"))],
            &SharedStash::default(),
            "Hero",
        )
        .unwrap();
        pool.add_materials(&data, &materials).unwrap();
        pool.add_recipes(&data, &recipes).unwrap();
        pool.components
            .into_iter()
            .filter(|c| matches!(c.location, Location::Craft { .. }))
            .collect::<Vec<_>>()
    };

    // Little ore: the one silver that lies there is taken, two are made
    // from four ore, and that is enough for one steel.
    let few = crafted(5);
    let names: Vec<&str> = few.iter().map(|c| c.component.name.as_str()).collect();
    assert_eq!(names, ["Blessed Steel", "Silver"]);
    assert_eq!(few[0].count, 1);
    assert_eq!(
        few[0].needs,
        vec![(scrap.clone(), 3), (silver.clone(), 1), (ore.clone(), 4)]
    );
    assert_eq!(
        few[0].location.to_string(),
        "craft 2 Silver from 4 Ore, then craft from 3 Scrap, 3 Silver, 1700 iron"
    );
    assert_eq!(few[1].count, 2);
    assert_eq!(few[1].location.to_string(), "craft from 2 Ore, 100 iron");

    // Plenty of ore: all the silver is made, which gives five steel and
    // not the one that the stored silver would end at.
    let plenty = crafted(30);
    assert_eq!(plenty[0].count, 5);
    assert_eq!(plenty[0].needs, vec![(scrap.clone(), 3), (ore.clone(), 6)]);
    assert_eq!(
        plenty[0].location.to_string(),
        "craft 3 Silver from 6 Ore, then craft from 3 Scrap, 3 Silver, 1800 iron"
    );
    assert_eq!(plenty[1].count, 15);
}

/// A set of two pieces whose record carries `fields`; returns the bonus per number of pieces.
fn set_tiers(
    name: &str,
    fields: &[(&str, common::Field)],
    more: &[(&str, &[(&str, common::Field)])],
) -> Vec<Stats> {
    let mut g = game(name);
    let set = "records/items/lootsets/pack.dbr";
    let helm = g.gear(
        "packhelm",
        "ArmorProtective_Head",
        "Pack Helm",
        &[("itemSetName", text(set))],
    );
    let boots = g.gear(
        "packboots",
        "ArmorProtective_Feet",
        "Pack Boots",
        &[("itemSetName", text(set))],
    );
    let mut all = vec![("setMembers", common::Field::Text(vec![helm.clone(), boots]))];
    all.extend(fields.iter().cloned());
    g.arz.record(set, &all);
    for (record, fields) in more {
        g.arz.record(record, fields);
    }
    let data = open(&g);
    let mut c = character("Hero");
    c.gear[0] = item(&helm);
    let pool = Pool::build(&data, &[parse(&c)], &SharedStash::default(), "Hero").unwrap();
    pool.sets.values().next().unwrap().tiers.clone()
}

#[test]
fn a_set_gives_its_skill_levels_from_the_number_of_pieces_its_record_names() {
    let tiers = set_tiers(
        "pool-set-skills",
        &[
            (
                "augmentSkillName1",
                text("Records/Skills/PlayerClass01/Cadence1.dbr"),
            ),
            ("augmentSkillLevel1", common::Field::Int(vec![0, 3])),
            (
                "augmentMasteryName1",
                text("records/skills/playerclass03/_classtraining_class03.dbr"),
            ),
            ("augmentMasteryLevel1", common::Field::Int(vec![1, 1])),
            ("augmentAllLevel", common::Field::Int(vec![0, 1])),
        ],
        &[],
    );
    let skill = "skill:records/skills/playerclass01/cadence1.dbr";
    let mastery = "mastery:records/skills/playerclass03";
    assert_eq!(
        [
            tiers[0].get(skill),
            tiers[0].get(mastery),
            tiers[0].get("skill:*")
        ],
        [0.0, 1.0, 0.0]
    );
    assert_eq!(
        [
            tiers[1].get(skill),
            tiers[1].get(mastery),
            tiers[1].get("skill:*")
        ],
        [3.0, 1.0, 1.0]
    );
}

#[test]
fn a_set_gives_its_pet_bonus_from_the_number_of_pieces_its_record_names() {
    let tiers = set_tiers(
        "pool-set-pets",
        &[
            ("petBonusName", text("records/items/lootsets/pack_petbonus.dbr")),
            ("petBonusLevel", common::Field::Int(vec![0, 1])),
        ],
        &[(
            "records/items/lootsets/pack_petbonus.dbr",
            &[("offensiveTotalDamageModifier", num(30.0))],
        )],
    );
    let field = "pet:offensiveTotalDamageModifier";
    assert_eq!([tiers[0].get(field), tiers[1].get(field)], [0.0, 30.0]);
}
