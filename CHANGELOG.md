# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.2.0]

### Added
- Mode `--mode skills` builds the set around the skills the character has points in: bonus levels to them come first, then resistances, then damage ([gdr-1022](https://github.com/paxel/grimdawnresistor/issues/23)).
- `--damage pets` rates the bonuses to pets on the gear as the damage score, for characters that fight with pets ([gdr-1023](https://github.com/paxel/grimdawnresistor/issues/24)).

### Fixed
- A set that was put on as advised no longer leads to further swaps in the next run, and `-R` no longer suggests replacing the same component again and again ([gdr-1021](https://github.com/paxel/grimdawnresistor/issues/22)).

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
