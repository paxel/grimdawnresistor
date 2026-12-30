# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.5.0]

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

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
