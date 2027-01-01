# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.7.0]

### Added
- You can tell the program your stance: the form your character fights in, such as a werewolf, or none. The build plan then keeps that form and puts no points into another one. On the command line it is `--stance` ([gdr-1126](https://github.com/paxel/grimdawnresistor/issues/128)).
- The stance is filled in from your character ([gdr-1127](https://github.com/paxel/grimdawnresistor/issues/129)).
- If your character fights in a form, the damage of that form's attack is filled in as one of your damage types ([gdr-1129](https://github.com/paxel/grimdawnresistor/issues/131)).
- You can name your main attack, the one you hold down all the time. It is filled in from your character, and on the command line it is `--main-attack` ([gdr-1135](https://github.com/paxel/grimdawnresistor/issues/137)).
- A gear search set to favour your skills (mode `skills`) no longer counts bonuses to skills you cannot use in your stance ([gdr-1128](https://github.com/paxel/grimdawnresistor/issues/130)).
- There is a Windows version, as a download or through Scoop, a program that installs other programs ([gdr-1148](https://github.com/paxel/grimdawnresistor/issues/150), [gdr-1145](https://github.com/paxel/grimdawnresistor/issues/147)).
- On Linux you can install the program with Homebrew, a program that installs other programs: `brew install paxel/tap/gdr` ([gdr-1148](https://github.com/paxel/grimdawnresistor/issues/150)).
- A guide with pictures on the web shows how to install the program and find your first set ([gdr-1137](https://github.com/paxel/grimdawnresistor/issues/139)).

### Changed
- The gear search and the build plan now count all the damage you do, not only the types you named. The main damage types you chose count twice as much as a type you did not choose ([gdr-1130](https://github.com/paxel/grimdawnresistor/issues/132)).
- A bonus such as "+50% fire damage" now counts only as far as your character really does fire damage ([gdr-1131](https://github.com/paxel/grimdawnresistor/issues/133)).
- The build plan now judges each skill by the damage you will do once the plan is finished ([gdr-1132](https://github.com/paxel/grimdawnresistor/issues/134)).
- The build plan can now pick a helpful skill even if it does a type of damage you did not name. Only your main attack has to do a type you named ([gdr-1133](https://github.com/paxel/grimdawnresistor/issues/135)).
- Gear and skills that make your main attack stronger now count the most ([gdr-1136](https://github.com/paxel/grimdawnresistor/issues/138)).
- Lists and plans that take a while, such as the shrines or the build plan, now open at once and load while you wait. You can go back at any time ([gdr-1123](https://github.com/paxel/grimdawnresistor/issues/125)).
- The window no longer freezes while it reads the build of the character you chose ([gdr-1124](https://github.com/paxel/grimdawnresistor/issues/126)).
- In the terminal version, the build wizard, the shrines, the duplicates and the locked places now use the full width ([gdr-1122](https://github.com/paxel/grimdawnresistor/issues/124)).
- In your application menu the program is now called "Grim Dawn Resistor" ([gdr-1146](https://github.com/paxel/grimdawnresistor/issues/148)).
- The program has a new icon: a shield with a rising sun ([gdr-1147](https://github.com/paxel/grimdawnresistor/issues/149)).

### Fixed
- The gear search no longer tells you to swap two components between two items when that gains nothing ([gdr-1140](https://github.com/paxel/grimdawnresistor/issues/142)).
- Copying now works in more terminals when you use the terminal version, if `wl-copy`, `xclip` or `xsel` is installed ([gdr-1139](https://github.com/paxel/grimdawnresistor/issues/141)).
- The devotion plan no longer offers you a star you already have when that star gives a celestial power ([gdr-1138](https://github.com/paxel/grimdawnresistor/issues/140)).
- The build plan now keeps your old exclusive skill until the level where the new one gets its first point ([gdr-1149](https://github.com/paxel/grimdawnresistor/issues/152)).
- The build wizard no longer picks skills that only work with normal weapon attacks when your character fights in a form ([gdr-1125](https://github.com/paxel/grimdawnresistor/issues/127)).

### Security
- Four known security holes in libraries the window uses are closed ([gdr-1143](https://github.com/paxel/grimdawnresistor/issues/145)).

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
