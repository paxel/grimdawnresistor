# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.6.0]

### Removed
- The wizard plans only for a character that exists: "New character" is gone, and `--wizard` wants the name of a character ([gdr-1115](https://github.com/paxel/grimdawnresistor/issues/117)).
- The profile file is gone, with `--profile`, `--print-profile` and the field "Profile file"; the weights of the damage and toughness scores are built in ([gdr-1114](https://github.com/paxel/grimdawnresistor/issues/116)).

### Fixed
- The five Crossroads of the devotion sky are named with the affinity they give, such as "Crossroads (Chaos)", so a step says which one it means ([gdr-1106](https://github.com/paxel/grimdawnresistor/issues/108)).
- The build wizard binds a celestial power that fires on hits to the attack that is held down, or to the form that gives it, and leaves a power the savegame has bound where it is unless another skill carries it clearly better ([gdr-1105](https://github.com/paxel/grimdawnresistor/issues/107)).

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
