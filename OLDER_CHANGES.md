# Older changes

Sections of earlier versions, newest first.

## [0.6.0] - 2026-12-30

### Added
- The description of a build is read from the skills, the devotion and the gear of a character that is seen for the first time, and again with "Read from character" ([gdr-1111](https://github.com/paxel/grimdawnresistor/issues/113)).
- A field of the description that was read from the character is marked and says under it what it was read from ([gdr-1112](https://github.com/paxel/grimdawnresistor/issues/114)).
- The sketches of the shrines show the entrances into caves, cellars and rifts with the area each leads to, bright on the way to an open shrine ([gdr-1118](https://github.com/paxel/grimdawnresistor/issues/120)).
- An entrance in a sketch opens the sketch of the area behind it, with its shrine and its entrances to further areas, and "Back" returns ([gdr-1119](https://github.com/paxel/grimdawnresistor/issues/121)).
- The second weapon set has a mode of its own in the gear search, "Second set mode" or `--second-mode`; without it the mode of the run counts ([gdr-1120](https://github.com/paxel/grimdawnresistor/issues/122)).

### Changed
- The front ends start with one main page: the character and the description of its build on the left, what gdr does on the right; the character is chosen only there, and an entry asks only for what steers its own run ([gdr-1107](https://github.com/paxel/grimdawnresistor/issues/109)).
- The way to a shrine in a cave, a cellar or behind a rift leads through every entrance on the way: from the riftgate to the entrance, the area it leads to, and on to the shrine; the shrine in the Bastion of Chaos has a way now ([gdr-1116](https://github.com/paxel/grimdawnresistor/issues/118)).
- Every way to a shrine names the area the shrine stands in, and every entrance on the way the area it leads to ([gdr-1117](https://github.com/paxel/grimdawnresistor/issues/119)).
- The command line works from the description kept for the character, or from what the character shows when none is kept; a question answered on the command line counts for that run alone ([gdr-1113](https://github.com/paxel/grimdawnresistor/issues/115)).
- What is set for a character is saved as soon as a field changes, not only when the character is left ([gdr-1110](https://github.com/paxel/grimdawnresistor/issues/112)).
- The main and the second damage type of a build may each hold several types; the main ones count full and the second ones half, for skills, devotion and gear ([gdr-1109](https://github.com/paxel/grimdawnresistor/issues/111)).
- The gear search takes the damage types and the weapons from the questions of the build wizard, and proposes the second weapon set when "Second weapons" names one ([gdr-1108](https://github.com/paxel/grimdawnresistor/issues/110)).

### Removed
- The fields "Damage types", "Weapons", "Second set" and "Second weapons" of the gear search are gone, with `--damage`, `--weapons` and `--second-set` ([gdr-1108](https://github.com/paxel/grimdawnresistor/issues/110)).
- The wizard plans only for a character that exists: "New character" is gone, and `--wizard` wants the name of a character ([gdr-1115](https://github.com/paxel/grimdawnresistor/issues/117)).
- The profile file is gone, with `--profile`, `--print-profile` and the field "Profile file"; the weights of the damage and toughness scores are built in ([gdr-1114](https://github.com/paxel/grimdawnresistor/issues/116)).

### Fixed
- The five Crossroads of the devotion sky are named with the affinity they give, such as "Crossroads (Chaos)", so a step says which one it means ([gdr-1106](https://github.com/paxel/grimdawnresistor/issues/108)).
- The build wizard binds a celestial power that fires on hits to the attack that is held down, also when a form gives that attack, and leaves a power the savegame has bound where it is unless another skill carries it clearly better ([gdr-1105](https://github.com/paxel/grimdawnresistor/issues/107), [gdr-1121](https://github.com/paxel/grimdawnresistor/issues/123)).

## [0.5.0] - 2026-12-30

### Added
- A build wizard asks questions about a build: masteries, damage sources and types, weapons, ways of staying alive, play style and area or single target ([gdr-1049](https://github.com/paxel/grimdawnresistor/issues/50)).
- The answers are kept with the character and set the damage types and the weapons of the gear search ([gdr-1050](https://github.com/paxel/grimdawnresistor/issues/51)).
- For a new character the wizard proposes the two masteries, or the second one to a mastery the player names; a character that has masteries keeps them ([gdr-1054](https://github.com/paxel/grimdawnresistor/issues/55)).
- The wizard plans the skill points of the build to level 100, one line for every level, for the bare character without bonus levels from items ([gdr-1052](https://github.com/paxel/grimdawnresistor/issues/53)).
- The wizard plans the devotion points, one line for every point; constellations taken only for their affinity come out again once the others give it ([gdr-1055](https://github.com/paxel/grimdawnresistor/issues/56)).
- For a character that exists the plan shows the steps from the points it has to level 100 ([gdr-1053](https://github.com/paxel/grimdawnresistor/issues/54)).
- Points that are spent move only at turning points of the plan, each one step: "respec now: take out A, put in B" ([gdr-1056](https://github.com/paxel/grimdawnresistor/issues/57)).
- The plan names the skill to bind each celestial power to, and says when a power moves to a better skill ([gdr-1057](https://github.com/paxel/grimdawnresistor/issues/58)).
- Every level of the plan names the attribute its point goes to: physique, cunning or spirit ([gdr-1058](https://github.com/paxel/grimdawnresistor/issues/59)).
- For a character with a plan the gear search shows attribute points it wants moved as a deviation from the plan: what the plan says and what the set needs ([gdr-1059](https://github.com/paxel/grimdawnresistor/issues/60)).
- The wizard is a second mode of gdr next to the gear search: the window and the terminal front end start with a screen that offers both, and `Esc` goes back to it; on the command line it is `--wizard` ([gdr-1060](https://github.com/paxel/grimdawnresistor/issues/61), [gdr-1067](https://github.com/paxel/grimdawnresistor/issues/68)).
- The wizard takes the names of skills to keep: the plan never takes them out and fills them first ([gdr-1069](https://github.com/paxel/grimdawnresistor/issues/70)).
- `--shrines`, and a third entry of the start screen, list the devotion shrines of the game in the order of the story: restored or open on each difficulty, the area, and what an open shrine wants; open shrines are also grouped by riftgate with the distance and direction from it, and the window draws a sketch for each act ([gdr-1070](https://github.com/paxel/grimdawnresistor/issues/71), [gdr-1102](https://github.com/paxel/grimdawnresistor/issues/104)).
- The plan gives a reason for every skill or constellation it takes out and for the first point of each one it takes: in words, then the worth it went by, split into its parts ([gdr-1071](https://github.com/paxel/grimdawnresistor/issues/72)).
- A totem or another summon that fights with the character's own damage counts for the plan by its damage and its heal, in a build without pets too ([gdr-1072](https://github.com/paxel/grimdawnresistor/issues/73)).
- The build wizard counts crit damage and what a skill takes from the enemy's resistances and defensive ability, and speed only for the damage source it serves ([gdr-1073](https://github.com/paxel/grimdawnresistor/issues/74)).
- Every plan of the build wizard counts all ways of staying alive, resistances and the attributes of the mastery bars; the ways the answers name weigh more ([gdr-1074](https://github.com/paxel/grimdawnresistor/issues/75)).
- The build wizard asks whether the build is for farming or for hard content, which weighs staying alive higher, and rates a skill that fires at low health by what it saves ([gdr-1075](https://github.com/paxel/grimdawnresistor/issues/76)).
- The build wizard counts the first point of a heal, an aura or a debuff for the effect being there, so a plan takes skills at one point ([gdr-1076](https://github.com/paxel/grimdawnresistor/issues/77)).
- The build wizard fills jobs with the skills a build presses, one skill each (main attack, second attack, debuff, heal, movement, buff), has one form on at a time, and asks for a number of buttons instead of few or many ([gdr-1077](https://github.com/paxel/grimdawnresistor/issues/78)).
- The build wizard plans with the gear the character wears: damage the gear converts counts as the type it becomes, the levels it adds to skills are added before a skill is rated, and what an item does to a single skill counts for that skill ([gdr-1078](https://github.com/paxel/grimdawnresistor/issues/79), [gdr-1092](https://github.com/paxel/grimdawnresistor/issues/94)).
- The build wizard asks which items or sets a build is made around; they take the place of what is worn, and the menu lists what you own first ([gdr-1079](https://github.com/paxel/grimdawnresistor/issues/80)).
- An item a build is made around counts from the level it can be worn; the plan says from which level on and goes on with it ([gdr-1080](https://github.com/paxel/grimdawnresistor/issues/81)).
- `--duplicates`, and a fourth entry of the start screen, list the blue items that are there more than once, with where each copy lies, the best roll first ([gdr-1095](https://github.com/paxel/grimdawnresistor/issues/97), [gdr-1096](https://github.com/paxel/grimdawnresistor/issues/98)).
- "Copy tasks" and "Copy all" above a proposal put what the player has to do, or all of it, on the clipboard, in the window and the terminal front end ([gdr-1099](https://github.com/paxel/grimdawnresistor/issues/101)).
- `--items QUERY`, and a fifth entry of the start screen, search every epic and legendary item and set of the game by name, kind, level and what it gives, mark what you own, and show an item with all its values; an item remembered there for a character is what "Build around" of that character offers ([gdr-1101](https://github.com/paxel/grimdawnresistor/issues/103)).
- `--quests`, and a sixth entry of the start screen, list the quests of a character that are under way with what the journal says about the step, and the ones not started yet; `--all-quests` shows every quest with its state ([gdr-1103](https://github.com/paxel/grimdawnresistor/issues/105)).
- `--locked`, and a seventh entry of the start screen, list the doors and spots of the game that ask for an item, such as a Skeleton Key, in the order of the story, with the riftgate area each stands in, where you hold the item and what the game says at the door ([gdr-1104](https://github.com/paxel/grimdawnresistor/issues/106)).

### Changed

- The gear search looks first among the best few items and components for each goal and then in the whole pool, so a large pool gives a good set much sooner ([gdr-1100](https://github.com/paxel/grimdawnresistor/issues/102)).

### Fixed

- The game no longer stutters while a search runs next to it: on Linux the search runs at the lowest priority and takes the time the game leaves ([gdr-1093](https://github.com/paxel/grimdawnresistor/issues/95)).

## [0.4.0] - 2026-12-27

### Added
- A window with a form for the character and every option, and the proposal next to it ([gdr-1031](https://github.com/paxel/grimdawnresistor/issues/32)).
- A terminal front end with the same form and proposal, `gdr --tui` ([gdr-1032](https://github.com/paxel/grimdawnresistor/issues/33)).
- Rows of the proposal can lock their slot or rule out their item for the next search ([gdr-1033](https://github.com/paxel/grimdawnresistor/issues/34)).
- The front ends remember the form of each character, ruled-out items included ([gdr-1034](https://github.com/paxel/grimdawnresistor/issues/35)).
- The front ends say when the savegames changed since the search ([gdr-1035](https://github.com/paxel/grimdawnresistor/issues/36)).
- A running search can be stopped in the front ends; the best set found so far is shown as not proven ([gdr-1036](https://github.com/paxel/grimdawnresistor/issues/37)).
- The window writes its menu entry and icon on Linux ([gdr-1037](https://github.com/paxel/grimdawnresistor/issues/38)).
- Damage types, counted resistances, locked slots and mules are ticked in a menu in the front ends ([gdr-1040](https://github.com/paxel/grimdawnresistor/issues/41)).
- Tab completes the profile file and the game and save folder in the terminal front end ([gdr-1041](https://github.com/paxel/grimdawnresistor/issues/42)).
- The terminal front end can be used with the mouse: clicks choose, tick, lock and rule out, the wheel scrolls ([gdr-1042](https://github.com/paxel/grimdawnresistor/issues/43)).
- An auto mode in the front ends that searches when the savegames change and beeps at a better outfit ([gdr-1038](https://github.com/paxel/grimdawnresistor/issues/39), [gdr-1061](https://github.com/paxel/grimdawnresistor/issues/62)).
- Components and gear of the recipes every smith knows from the start are proposed, and a missing ingredient is crafted first ([gdr-1044](https://github.com/paxel/grimdawnresistor/issues/45)).
- Item names are shown in the colour of their rarity, the old and the new item ([gdr-1046](https://github.com/paxel/grimdawnresistor/issues/47)).
- Rows where something is to do are marked in yellow on black and the others are faint, in the front ends and on a terminal; an item that stays and gets a component reads `socket` ([gdr-1045](https://github.com/paxel/grimdawnresistor/issues/46), [gdr-1062](https://github.com/paxel/grimdawnresistor/issues/63)).
- The search runs on several cores, half of them unless `--threads` names another number ([gdr-1047](https://github.com/paxel/grimdawnresistor/issues/48)).
- `--sacrifice` names the share of the damage worn now that may be given up for more resistance, with either resistance goal, 5 percent by default ([gdr-1066](https://github.com/paxel/grimdawnresistor/issues/67)).

### Changed
- As many resistances at the cap as possible now come first, then no resistance falls below what is worn, then the damage up to the share that may be given up, then the remaining resistance points; `--resist-goal balanced` brings back the fewest missing points in total ([gdr-1039](https://github.com/paxel/grimdawnresistor/issues/40), [gdr-1064](https://github.com/paxel/grimdawnresistor/issues/65)).
- The time limit now holds for the whole run, the search with moved attribute points and the second weapon set included ([gdr-1065](https://github.com/paxel/grimdawnresistor/issues/66)).
- `gdr` without a character opens the window instead of listing the characters ([gdr-1031](https://github.com/paxel/grimdawnresistor/issues/32)).
- The best resistances are now found by a solver for integer programs before the search takes over for the other goals, and the search skips the choices that cannot reach them ([gdr-1048](https://github.com/paxel/grimdawnresistor/issues/49)).
- Weapon set 1 is now always the main set and weapon set 2 the second set, whichever is in hand ([gdr-1043](https://github.com/paxel/grimdawnresistor/issues/44)).

## [0.3.0] - 2026-12-25

### Added
- `--target N` says which value is enough for every counted resistance when less than the cap will do, so that more slots go to damage or skills ([gdr-1025](https://github.com/paxel/grimdawnresistor/issues/26)).
- `--respec` lets the set ask for attribute points to be moved: items that need more physique, cunning or spirit than the character has are allowed when moving points makes them wearable, and the report shows the new distribution ([gdr-1027](https://github.com/paxel/grimdawnresistor/issues/28)).
- `--mode tank` rates toughness second and damage third: health, armor, defensive ability and shield block as one weighted sum, with weights in the profile file ([gdr-1028](https://github.com/paxel/grimdawnresistor/issues/29)).
- `--second-set MODE` also proposes the two hands of the weapon set that is not in use, chosen by a mode of its own; `--second-weapons` names its weapon setup ([gdr-1029](https://github.com/paxel/grimdawnresistor/issues/30)).
- `--mules LIST` and `--mules-all` let the set take what other characters wear ([gdr-1030](https://github.com/paxel/grimdawnresistor/issues/31)).

### Changed
- Resistances come first in every mode: `--mode damage` (the default) rates damage second and skills third, `--mode skills` skills second and damage third; `--mode resist` and the orders with damage or skills before resistances are gone ([gdr-1024](https://github.com/paxel/grimdawnresistor/issues/25)).

### Fixed
- Items and loose components are chosen together, so a set no longer gives away resistance points that a component in another item's socket would have brought ([gdr-1026](https://github.com/paxel/grimdawnresistor/issues/27)).

## [0.2.0] - 2026-12-24

### Added
- Mode `--mode skills` builds the set around the skills the character has points in: bonus levels to them come first, then resistances, then damage ([gdr-1022](https://github.com/paxel/grimdawnresistor/issues/23)).
- `--damage pets` rates the bonuses to pets on the gear as the damage score, for characters that fight with pets ([gdr-1023](https://github.com/paxel/grimdawnresistor/issues/24)).

### Fixed
- A set that was put on as advised no longer leads to further swaps in the next run, and `-R` no longer suggests replacing the same component again and again ([gdr-1021](https://github.com/paxel/grimdawnresistor/issues/22)).

## [0.1.0] - 2026-12-24

### Added
- Command `gdr` ([gdr-1000](https://github.com/paxel/grimdawnresistor/issues/1)).
- Reads item values from the game database of the base game and all installed expansions ([gdr-1001](https://github.com/paxel/grimdawnresistor/issues/2)).
- Shows items under their real English names, read from the game's text archives ([gdr-1002](https://github.com/paxel/grimdawnresistor/issues/3)).
- Reads characters from their savegames: equipped items, inventory bags, personal stash, level and attributes ([gdr-1003](https://github.com/paxel/grimdawnresistor/issues/4)).
- Reads the shared stash with all its tabs ([gdr-1004](https://github.com/paxel/grimdawnresistor/issues/5)).
- Finds the game and the savegames on its own on Linux (Steam with Proton) and Windows (Steam, GOG); `--game-dir`, `--save-dir` or the configuration file override it ([gdr-1005](https://github.com/paxel/grimdawnresistor/issues/6)).
- Chooses from everything the character wears, carries and stores, the shared stash, and the bags and personal stashes of the other characters; inserted components and augments count as part of the item ([gdr-1006](https://github.com/paxel/grimdawnresistor/issues/7)).
- Rates how far a set is from capping the resistances: difficulty penalty by `--difficulty`, resistances from skills and devotions by `--base-resist`, counted overcap by `--overcap`, and a free choice of the resistances that count by `--resistances` ([gdr-1007](https://github.com/paxel/grimdawnresistor/issues/8)).
- Rates damage as a weighted sum of the bonuses that fit the damage types named with `--damage`: % damage, flat damage, attack and cast speed, offensive ability; the weights live in an editable profile file given with `--profile`, and `--print-profile` prints the built-in one ([gdr-1008](https://github.com/paxel/grimdawnresistor/issues/9)).
- Finds the best set in two modes, `--mode resist` (resistances first, damage second) and `--mode damage` (the other way round), with an exact search limited by `--time-limit`; a result found when the limit ran out is marked as not proven optimal ([gdr-1009](https://github.com/paxel/grimdawnresistor/issues/10)).
- Suggests only items the character can wear with its level and attributes; attribute bonuses of the chosen items count ([gdr-1010](https://github.com/paxel/grimdawnresistor/issues/11)).
- Keeps the weapon setup: the one held now, or the one given with `--weapons` (shield, offhand, two-hand, dual) ([gdr-1011](https://github.com/paxel/grimdawnresistor/issues/12)).
- Slots named with `--lock` keep their item; it still counts for resistances, damage and set bonuses ([gdr-1012](https://github.com/paxel/grimdawnresistor/issues/13)).
- Set bonuses count, at the tier the number of worn pieces reaches ([gdr-1013](https://github.com/paxel/grimdawnresistor/issues/14)).
- Suggests loose complete components from bags, stashes and the shared material storage for empty sockets of the chosen items ([gdr-1014](https://github.com/paxel/grimdawnresistor/issues/15), [gdr-1017](https://github.com/paxel/grimdawnresistor/issues/18)).
- Components the smith can make from a learned recipe with the materials in the shared material storage are suggested too, with their ingredients ([gdr-1019](https://github.com/paxel/grimdawnresistor/issues/20)).
- Gear the smith can make from a learned recipe takes part with the values of its base item; the report says what to craft from which materials ([gdr-1020](https://github.com/paxel/grimdawnresistor/issues/21)).
- With `-R` / `--replace-components` a better loose component may replace an inserted one ([gdr-1018](https://github.com/paxel/grimdawnresistor/issues/19)).
- `gdr <character>` prints the best set: per slot keep or swap, where the new item lies, the components to insert, and resistances and damage before and after ([gdr-1015](https://github.com/paxel/grimdawnresistor/issues/16)).
- Linux binary as a tar.gz in the GitHub release of each version ([gdr-1016](https://github.com/paxel/grimdawnresistor/issues/17)).
