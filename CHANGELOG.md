# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.4.0]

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

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
