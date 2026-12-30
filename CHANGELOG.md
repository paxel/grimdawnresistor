# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.6.0]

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

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
