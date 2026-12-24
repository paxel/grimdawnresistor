# Older changes

Sections of earlier versions, newest first.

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
