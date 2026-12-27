# Older changes

Sections of earlier versions, newest first.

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
