# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.7.0]

### Added
- The description of a build has a stance: the form the character fights in, or none. The plan keeps a point in that form, takes no other, and with none moves the points out of a form; on the command line it is `--stance` ([gdr-1126](https://github.com/paxel/grimdawnresistor/issues/128)).
- The stance is read from the character: the form it has points in. A description kept from an earlier version has it read once ([gdr-1127](https://github.com/paxel/grimdawnresistor/issues/129)).
- With a form as the stance, the damage its attack deals is read as a damage type of the build ([gdr-1129](https://github.com/paxel/grimdawnresistor/issues/131)).
- A field "Main attack" in the description of the build names the attack the build holds down; it is read from the character, and on the command line it is `--main-attack` ([gdr-1135](https://github.com/paxel/grimdawnresistor/issues/137)).
- In mode `skills` the gear search counts no levels for skills the stance switches off: none for a skill that fires with a default weapon attack in a form, none for a form without one ([gdr-1128](https://github.com/paxel/grimdawnresistor/issues/130)).
- Install with Homebrew on Linux: `brew install paxel/tap/gdr` ([gdr-1148](https://github.com/paxel/grimdawnresistor/issues/150)).
- A version for Windows, installed with Scoop, with an entry in the Start menu ([gdr-1148](https://github.com/paxel/grimdawnresistor/issues/150), [gdr-1145](https://github.com/paxel/grimdawnresistor/issues/147)).
- A [guide with pictures](https://paxel.github.io/grimdawnresistor/) shows how to install the program and find your first set ([gdr-1137](https://github.com/paxel/grimdawnresistor/issues/139)).

### Changed
- Damage of a type the build does not name counts too: main types 200 %, second types 150 %, every other type 100 % ([gdr-1130](https://github.com/paxel/grimdawnresistor/issues/132)).
- A bonus in percent to a damage type counts by the share that type has in what the build deals; the gear search measures it from the character's skills and the set it wears ([gdr-1131](https://github.com/paxel/grimdawnresistor/issues/133)).
- The build plan is measured by the build it ends with: it is made twice, the second time with what the first one deals ([gdr-1132](https://github.com/paxel/grimdawnresistor/issues/134)).
- A skill that deals a damage type the build does not name can be taken for any job except the main attack ([gdr-1133](https://github.com/paxel/grimdawnresistor/issues/135)).
- What makes the main attack stronger counts 250 %, in the build plan and in the gear search ([gdr-1136](https://github.com/paxel/grimdawnresistor/issues/138)).
- The build plan, the shrines, the duplicates, the quests, the locked places and the item database are made in the background: the page opens at once and counts the seconds it waits, and going back works at any time ([gdr-1123](https://github.com/paxel/grimdawnresistor/issues/125)).
- The build of a character is read in the background, with the seconds counting on the main page ([gdr-1124](https://github.com/paxel/grimdawnresistor/issues/126)).
- In the terminal front end the build wizard, the shrines, the duplicates and the locked places take the full width ([gdr-1122](https://github.com/paxel/grimdawnresistor/issues/124)).
- The entry in the application menu is called "Grim Dawn Resistor" ([gdr-1146](https://github.com/paxel/grimdawnresistor/issues/148)).

### Fixed
- A proposal no longer has two components change places between two items for no gain ([gdr-1140](https://github.com/paxel/grimdawnresistor/issues/142)).
- Copying in the terminal front end also works in a terminal that ignores the copy sequence, when `wl-copy`, `xclip` or `xsel` is installed ([gdr-1139](https://github.com/paxel/grimdawnresistor/issues/141)).
- The devotion plan no longer offers a star with a celestial power that the character holds ([gdr-1138](https://github.com/paxel/grimdawnresistor/issues/140)).
- The build wizard takes no skill that fires with a default weapon attack for a build in a form, which has no such attack ([gdr-1125](https://github.com/paxel/grimdawnresistor/issues/127)).

### Security
- The library behind the window's screen reader support is updated past three known vulnerabilities ([gdr-1143](https://github.com/paxel/grimdawnresistor/issues/145)).

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
