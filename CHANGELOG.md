# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.3.0]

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

---

Historical changes have been moved to [OLDER_CHANGES.md](OLDER_CHANGES.md).
