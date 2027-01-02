# grimdawnresistor

[![CI](https://github.com/paxel/grimdawnresistor/actions/workflows/ci.yml/badge.svg?branch=summer)](https://github.com/paxel/grimdawnresistor/actions/workflows/ci.yml)
[![Security](https://github.com/paxel/grimdawnresistor/actions/workflows/security.yml/badge.svg?branch=summer)](https://github.com/paxel/grimdawnresistor/actions/workflows/security.yml)
[![CodeQL](https://github.com/paxel/grimdawnresistor/actions/workflows/codeql.yml/badge.svg?branch=summer)](https://github.com/paxel/grimdawnresistor/actions/workflows/codeql.yml)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/paxel/grimdawnresistor/badge)](https://scorecard.dev/viewer/?uri=github.com/paxel/grimdawnresistor)
[![Quality Gate Status](https://sonarcloud.io/api/project_badges/measure?project=paxel_grimdawnresistor&metric=alert_status)](https://sonarcloud.io/summary/new_code?id=paxel_grimdawnresistor)
[![Coverage](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Fpaxel%2Fgrimdawnresistor%2Fsummer%2F.github%2Fbadges%2Fcoverage-rust.json)](coverage-floors.toml)
[![Fuzz](https://github.com/paxel/grimdawnresistor/actions/workflows/fuzz.yml/badge.svg?branch=summer)](https://github.com/paxel/grimdawnresistor/actions/workflows/fuzz.yml)
[![Release](https://img.shields.io/github/v/release/paxel/grimdawnresistor)](https://github.com/paxel/grimdawnresistor/releases)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![panic-free](https://img.shields.io/badge/panic--free-linted-success)](Cargo.toml)
[![unsafe](https://img.shields.io/badge/unsafe-forbidden-success)](Cargo.toml)
[![platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20Windows-informational)](https://github.com/paxel/grimdawnresistor/releases)

`gdr` picks the best equipment for a Grim Dawn character. It reads the savegames and the game
database, looks at everything the characters and stashes hold, and says what to swap:
resistances always come first, then damage or the character's skills.

It only reads. Nothing in the game or the savegames is changed.

New here? The [guide with pictures](https://paxel.github.io/grimdawnresistor/) shows how to install
it and find your first set. This page describes every option.

## Install

On Linux (x86_64) with [Homebrew](https://brew.sh):

```sh
brew install paxel/tap/gdr
```

This puts the command `gdr` on your `PATH` and "Grim Dawn Resistor" into your application menu.
`gdr-install-icon --uninstall` takes the menu entry out again before `brew uninstall`.

On Windows (x86_64) with [Scoop](https://scoop.sh):

```powershell
scoop install git
scoop bucket add paxel https://github.com/paxel/scoop-bucket
scoop install paxel/gdr
```

This gives you the command `gdr` and "Grim Dawn Resistor" in the Start menu. Scoop needs git to add
a bucket. The Windows version is built and tested on GitHub's Windows machines, but nobody has
run it on a player's computer yet.
If something does not work there, please [say so](https://github.com/paxel/grimdawnresistor/issues).

Without either, download the archive for your system from the
[releases](https://github.com/paxel/grimdawnresistor/releases), unpack it and start `gdr`. Or
build it yourself:

```sh
cargo install --git https://github.com/paxel/grimdawnresistor
```

## Usage

```sh
gdr                              # open the window
gdr --tui                        # open the terminal front end
gdr Hero                         # the best set for Hero: resistances first, the damage of its build second
gdr Hero --mode skills           # resistances first, Hero's own skills second
gdr Hero --main-damage fire,burn # the same search, for fire and burn damage this once
```

Without a character `gdr` opens a front end; with one it prints its answer and ends. The
[front ends](#the-front-ends) offer every option of the command line in a form.

The answer names, per slot, whether to keep or swap the item and where the new one lies, the
loose components to put into empty sockets (`socket` is an item that stays and gets one), and
the resistances and the damage score before and after:

```text
Hero, level 30: resistances first, damage second, skills third; difficulty ultimate
Chosen from 4 items and 1 loose components.

Slot       Do      Item                             Where
head       swap    Fire Helm (instead of Old Helm)  shared stash tab 2, column 1 row 1
amulet     -       empty
feet       socket  Good Boots
ring1      swap    Hot Ring                         Mule, bag 1, column 3 row 4
...

Components to insert:
  feet  Ember  shared stash tab 2, column 1 row 1

Resistance  Before  After  Cap
fire        -45     8      80
cold        -20     -20    80
...

No better set exists among these items.
```

On a terminal and in the front ends the names of the items carry the colour of their rarity as
in the game: white, yellow, green, blue, purple. A crafted item shows the colour of its base
item. What you have to do stands out in yellow on black: the action of a row that moves an item
or gets a component, the slot of a component to insert, the attribute whose points move. Rows
with nothing to do are faint. Output that goes to a file or a pipe is plain text.

### What it chooses from

- what the chosen character wears, carries and keeps in its personal stash,
- the shared stash, and for components also the shared material storage,
- components and gear the smith can make with what the material storage holds, from a learned
  recipe or from one every smith knows from the start; an ingredient that is missing is made
  first when there is a recipe for it, and the proposal names each of these crafts; crafted
  gear counts with the values of its base item, without the random affixes,
- the bags and personal stashes of the other characters, but not what they wear, unless
  `--mules` or `--mules-all` says so.

Softcore and hardcore are kept apart. Only items the character can wear with its level and
attributes are suggested. Set bonuses count; components and augments that sit in an item count
as part of it.

### Options

| Option                   | Meaning                                                                      | Default                     |
|--------------------------|------------------------------------------------------------------------------|-----------------------------|
| `--mode damage`          | Resistances first, then damage, then the levels of the character's skills    | yes                         |
| `--mode skills`          | Resistances first, then the levels of the character's skills, then damage    |                             |
| `--mode tank`            | Resistances first, then toughness, then damage; skills are not rated         |                             |
| `--second-mode MODE`     | The mode the second weapon set of the build is chosen by                     | the mode of the run         |
| `--difficulty NAME`      | `normal`, `elite` or `ultimate`: the resistance penalty that applies         | `ultimate`                  |
| `--resist-goal NAME`     | `capped`: as many resistances at the cap as possible; `balanced`: see below  | `capped`                    |
| `--base-resist LIST`     | Resistances from skills and devotions, e.g. `fire=20,cold=15`                | none                        |
| `--overcap N`            | Points above the cap that still count, against resistance reduction          | `0`                         |
| `--sacrifice PERCENT`    | The share of the damage worn now that may be given up for more resistance    | `5`                         |
| `--target N`             | The value that is enough for every counted resistance, e.g. `70`             | the cap                     |
| `--resistances LIST`     | The resistances that count, e.g. `fire,cold,stun`                            | the nine damage resistances |
| `--mules LIST`           | Other characters whose worn items may be taken too, e.g. `"Bank One, Bank2"` | none                        |
| `--mules-all`            | What every other character wears may be taken too                            | off                         |
| `--lock LIST`            | Slots that keep their item, e.g. `ring1,relic`                               | none                        |
| `-R`                     | Long `--replace-components`: loose components may replace inserted ones      | off                         |
| `--respec`               | The set may ask for attribute points to be moved, so that more items fit     | off                         |
| `--time-limit SECONDS`   | How long the search may take                                                 | `30`                        |
| `--threads N`            | How many cores the search uses                                               | half the cores              |
| `--game-dir DIR`         | The game installation, the folder with `database` and `resources`            | found on its own            |
| `--save-dir DIR`         | The savegame folder, the one with `main` and `transfer.gst`                  | found on its own            |

What the build deals and what it holds in its hands is not an option of the search: it comes
from the description of the build, the questions of the [build wizard](#the-build-wizard).

The command line works from the description that the front ends keep for the character. A
character that has none gets what its skills, devotion and gear show, as on the main page.
A question that is answered on the command line, such as `--main-damage fire`,
`--build-weapons dual` or `--source pets`, counts for this run alone and before what is kept;
nothing is saved.

Damage types: `physical`, `pierce`, `fire`, `cold`, `lightning`, `acid`, `vitality`, `aether`,
`chaos`, `internal-trauma`, `bleeding`, `burn`, `frostburn`, `electrocute`, `poison`,
`vitality-decay`; `elemental` is short for fire, cold and lightning.

When gdr compares gear or skills, a main damage type of your build weighs 200 %, a second type
150 % and every other type 100 %. The others weigh in too, because an enemy that resists your main
type still takes them. A bonus in percent, such as +50 % fire damage, weighs only as much as fire
has a share in your damage. The gear search works that share out from the skills your character has
points in and the gear it wears.

Resistances: `fire`, `cold`, `lightning`, `poison`, `pierce`, `bleeding`, `vitality`, `aether`,
`chaos` (the default nine), and `physical`, `stun`, `freeze`, `slow`, `entrapment`, `petrify`,
`disruption`, `reflect`, `lifeleech`.

Slots: `head`, `amulet`, `chest`, `legs`, `feet`, `hands`, `ring1`, `ring2`, `waist`,
`shoulders`, `medal`, `relic`, `mainhand`, `offhand`.

### The damage score

"Damage" is a weighted sum of what the items give for the build's damage types: % damage, flat
damage, attack and cast speed, offensive ability. The weights are built in.

### Capped or balanced

Among the resistances, as many as possible at the cap of 80 come first: a set with five capped
resistances beats one with four, however many points the four have. A resistance counts as
capped at 80, or at `--target` when that is lower.

Among sets with as many capped, no resistance falls below what the character wears now. After
that a set has to keep the damage of what is worn now, less the share `--sacrifice` names, 5
percent unless told otherwise. Among the sets that do, the one with the most resistance points
wins, then the one with the most damage. So a few points on a resistance that stays below the cap
cost a little damage at most, and a set with far more damage loses against one that keeps
today's damage and has more points. In the modes `skills` and `tank` the share is taken from the
skills or the toughness, the goal that comes second there.

```sh
gdr Hero --main-damage fire --sacrifice 10
```

`--sacrifice 0` gives up nothing of what is worn now, and `--sacrifice 100` puts every
resistance point before the damage.

`--resist-goal balanced` does not count the capped resistances and holds no resistance where it
is: after the damage that `--sacrifice` protects, the set with the fewest missing points in total
wins. It gives up a capped resistance when that fills a larger hole somewhere else:

```sh
gdr Hero --main-damage fire --resist-goal balanced
```

### Less than the cap

Capped resistances always come first, up to the cap of 80. When less will do, say so with `--target`:
with `--target 70` every counted resistance counts up to 70 and no further, so slots that only
added the last points are free for damage or skills.

```sh
gdr Hero --main-damage fire --target 70
```

### Pets

For a build whose main damage source is the pets, `--source pets`, the search rates what the
items give to the pets instead of what they give to the character: % to all damage, attack and
total speed, offensive ability, with the same weights. The damage types of the build do not
count then.

```sh
gdr Hero --source pets --mode skills
```

### The tank mode

`--mode tank` puts toughness second, after the resistances, and damage third; skills are not
rated. Toughness is a weighted sum of what the items give to health, armor, defensive ability
and shield block. Built in,
a point of health counts 0.05 and 1 % health 3, a point of armor 0.02 and 1 % armor 1, a point
of defensive ability 0.2 and 1 % of it 3, a point of blocked damage 0.01 and 1 % chance to
block 1.

```sh
gdr Hero --main-damage fire --mode tank
```

### The second weapon set

`gdr` chooses weapon set 1, whichever set the character has in hand when the game saves. When
the description of the build names the weapons of a second set, "Second weapons" or
`--second-weapons SETUP`, it also proposes the two hands of weapon set 2, for example a shield
set to fall back on. The rest of the gear stays as proposed for the main set, and the main set
chooses first. The second set is chosen by the mode of the run, or by a mode of its own:
"Second set mode" in the gear search, `--second-mode` on the command line.

```sh
gdr Hero --main-damage fire --build-weapons dual --second-weapons shield --second-mode tank
```

### The skills mode

Resistances come first in every mode. `--mode skills` puts the skills the character has points
in second, before damage; `--mode damage` puts them last. Every bonus level
an item gives to such a skill counts, weighted by the points in that skill: "+1" to a skill
with 16 points is worth 16, to a skill with one point 1. "+N to all skills" of a mastery counts
for each of its skills with points. Levels above the highest level a skill can reach count
nothing, and neither do bonuses to skills without points. Masteries and devotions are left out.

The report lists the bonus levels per skill before and after. Items that change a skill without
raising it ("100% of physical damage converted to fire") are not rated; the report names those
of the chosen set.

### Resistances from skills and devotions

The tool does not know what skills and devotions add to the resistances. Give it by hand with
`--base-resist`, otherwise the "before" and "after" values are those of the items alone, minus
the penalty of the difficulty.

### The front ends

The window (`gdr`) and the terminal front end (`gdr --tui`) start with the main page. Its left
half holds the character and the description of its build: the questions of the
[build wizard](#the-build-wizard), and the game and save folder. The character is chosen
here and nowhere else, and everything gdr does reads this one description. Its right half
offers what gdr does as large entries: the gear search, the build wizard, the
[shrines](#the-shrines), the [duplicates](#the-duplicates), the
[item database](#the-item-database), the [quests](#the-quests) and the
[locked places](#the-locked-places). An entry is opened with a click, or in the terminal with
`Tab` to the right half, the arrow keys and `Enter`; `Esc` goes back to the main page. An entry
names the character it works for and asks only for what steers its own run.

A character that gdr sees for the first time has its description read from what it shows: the
masteries with points, the damage source from where the skill points for dealing damage are,
the damage types from the bonus that skills, devotion and gear add up to, where a type the
skills deal counts for more and only such a type is a main one, the weapons from
what the two weapon sets hold, and the ways of staying alive from what skills, devotion and
gear give for each. A field that was read is marked, and a line under it says what it was read
from, in words and then in numbers; both go when the field is changed. "Read from character"
reads it again and overwrites those fields. Buttons,
area or single target, content and the skills to keep are not in a savegame; they keep what
they hold.

In the gear search both do the same: set the options in the form, search. The form has a field
for every option of the table above. Counted resistances, locked slots and mules are ticked
in a menu instead of typed. The proposal then shows the same rows and details as the command
line prints.

- **Stop**: a running search can be stopped. The best set found so far is shown, marked as not
  proven.
- **Lock** a row to leave that slot as it is worn now, **rule out** a row's item to keep the
  search from choosing it; then search again. A ruled-out item stays ruled out until it is taken
  off the list in the form ("Restore").
- **Copy tasks** and **Copy all** above the proposal put what you have to do, or the whole
  proposal, on the clipboard: paste it into an editor, then choose the next character and search.
- **Changed savegames**: when the game writes the savegames after a search, the front end says
  so; the search is run again when asked.
- **Auto mode**: with this switch of the form on, a change of the savegames starts a search by
  itself, and a beep sounds when that search proposes an outfit that is better than every
  proposal before it. Another set of the same worth, as a search without proof may give from
  run to run, is shown without a beep. The beep is played with `pw-play`, `paplay` or `aplay`,
  whichever is there; the terminal front end rings the terminal bell as well.

The form of each character, with the description of its build, is remembered in
`characters.toml` next to the configuration file (`~/.config/gdr/characters.toml` on Linux),
ruled-out items included. It is written as soon as a field changes, and choosing a character
loads what was kept for it. The game and save folder
set in the form are written to the configuration file.

| Key in `gdr --tui`     | Does                                                |
|------------------------|-----------------------------------------------------|
| `Tab`                  | switch between the left and the right half          |
| `Up`, `Down`           | move to another line or row                         |
| `Enter`                | edit a text, `Enter` again ends it; open a menu     |
| space                  | tick a name in a menu; `Esc` closes the menu        |
| `Tab` while typing     | complete a path: game or save folder                |
| `Left`, `Right`, space | change a choice or a switch, or the character       |
| `s`                    | search; in the build wizard: plan                   |
| `Esc`                  | back to the main page                               |
| `x`                    | stop the search                                     |
| `l`                    | lock or unlock the slot of the row                  |
| `o`                    | rule out the item of the row                        |
| `c`, `C`               | copy the tasks, or all, of what is shown            |
| `Del`                  | take a ruled-out item off the list (in the form)    |
| `PgUp`, `PgDn`         | scroll the proposal                                 |
| `q`                    | quit                                                |

The terminal front end also takes the mouse: a click chooses a line of the form or a row of the
proposal, and a second click on a chosen line acts like `Enter`. The wheel scrolls what is under
the pointer. In a menu a click ticks a name, and a click beside the menu closes it. In front of
each row, `[ ]` locks the slot and `[o]` rules out the item; `search`, `stop`, `start screen`,
`other half` and `quit` on the bottom line can be clicked, and so can `Copy tasks` and `Copy all`
in the top border of the proposal. The terminal front end copies through the terminal (OSC 52)
and, for a terminal that ignores that, through `wl-copy`, `xclip` or `xsel` when one of them is
installed.

On Linux the window writes a menu entry, "Grim Dawn Resistor", and its icon into `~/.local/share` on every start, so
it can be started from the application menu wherever `gdr` was unpacked.

### The build wizard

The wizard is the second mode of gdr, next to the gear search. It asks questions about a
build and plans the skill points and the devotion points from the answers. The plan is shown;
nothing is written into a savegame.

```sh
gdr "My Character" --wizard                    # the description kept for the character
gdr "My Character" --wizard --main-damage pierce --build-weapons dual   # with other answers, this once
```

In the window and the terminal front end the questions are answered on the main page, and the
wizard is the second entry there: "Plan" (`s`) makes the plan for the chosen character. The
wizard plans for a character that exists: create it in the game first.

| Question              | Option             | Answers                                            |
|-----------------------|--------------------|----------------------------------------------------|
| Masteries             | `--masteries`      | one or two names, or `propose`; no mastery yet     |
| Main damage source    | `--source`         | `melee`, `ranged`, `spells`, `pets`                |
| Second damage source  | `--second-source`  | the same, or none                                  |
| Build weapons         | `--build-weapons`  | `two-hand`, `shield`, `dual`, `offhand`            |
| Second weapons        | `--second-weapons` | the same for the second weapon set, or none        |
| Stance                | `--stance`         | the form the character fights in, or `none`        |
| Main attack           | `--main-attack`    | the attack the build holds down, or `propose`      |
| Main damage types     | `--main-damage`    | one or more damage types, e.g. `fire,burn`         |
| Second damage types   | `--second-damage`  | the same, or none                                  |
| Staying alive         | `--survive`        | `armor`, `life`, `regeneration`, `leech`, `dodge`  |
| Staying alive, second | `--second-survive` | the same, or none                                  |
| Buttons               | `--buttons`        | how many skills the build presses, `2` to `8`      |
| Area or single target | `--focus`          | `area` or `single`                                 |
| Content               | `--content`        | `farming`, or `hard` content                       |
| Skills to keep        | `--keep`           | names of skills, e.g. `"Werewolf,Voracity"`        |
| Build around          | `--build-around`   | names of items or sets, e.g. `"Sincarver"`         |

The skills a build presses have jobs, and a build has one skill for each: a main attack, a
debuff, a heal or shield, a way to get to the enemy, a buff that is pressed now and then, and
as many second attacks as the buttons leave (one with five buttons). The attacks of a form
fill their jobs, and only one form is on.
A buff that lasts half a minute or longer is kept up and takes no button.

The plan of a character counts the gear it wears: damage that the gear converts counts as the
type it becomes, so a skill with physical damage serves a pierce build that holds weapons
turning physical into pierce, and the levels the gear adds to a skill are added before the
skill is rated. What an item does to a single skill (more damage, another damage type, a
shorter wait) counts for that skill. The plan names what it counted in a line under the masteries.

"Build around" names epic or legendary items or sets the build is made for, owned or not. Each
takes the place of what is worn in its slot, a set name stands for all its pieces, and named
weapons decide the weapons of the build; one weapon for one hand fills both hands of a build
with two. In the front ends the menu is searched by typing and lists what a character or the
shared stash holds first, marked with `*`.

A named item counts from the level it can be worn. Up to that level the plan is made with what
the character wears; a line "From level 94: wear ..." marks where the plan goes on with the
item, and what it converts and adds.

Every plan counts all ways of staying alive, healing included; the main one named weighs
twice and the second one and a half times what any other way does. "Content" says how much
staying alive counts against damage: `hard` is for Shattered Realm and bosses, where a skill
that fires when the health is low counts most.

"Stance" says how the build attacks: in a form, such as a werewolf, or with its weapons (`none`).
With a form as the stance, the plan puts at least one point into it, more when they bring more than
elsewhere, and none into another form. With `none` it puts no point into any form and takes out
those already there. In a form the plan also leaves out skills that only work when you hit with
your weapon's normal attack, because a form has no such attack.

"Main attack" names the attack you hold down. With `propose` the plan picks one that deals one of
the damage types you gave the build; an attack you name yourself is taken whatever it deals. "Read
from character" fills in the attack of the form your character fights in, or without a form the
attack it has the most points in. The top of the plan names the main attack. A build that deals its
damage through pets has none and ignores the field.

When gdr compares gear or skills, whatever makes the main attack stronger weighs the most, 250 %:
points in the attack and in the skills that branch off it in the skill tree, items that add levels
to it, and, if the attack hits with the weapon, flat damage and attack speed. A bonus to one damage
type weighs that much only for the part of the attack that deals this type, counted after your gear
has converted damage from one type to another.

A skill named under "Skills to keep" is never taken out and is filled as early as its mastery
allows, with the skill it hangs on; the rest of the plan is made around it. Name the skills the
build is about when the wizard would spend their points elsewhere. In the front ends the names
are ticked in a menu. For a character without a mastery the mastery of these skills is taken
first.

The plan has these parts:

- **Masteries**: a character keeps the ones it has. For one it has not taken yet the wizard proposes
  the pair that serves the answers best, or the second one to a mastery that is named.
- **Skills at level 100**: where the points end. The list shows the points spent; the levels
  the gear adds are counted in the rating, not shown.
- **Devotion at 55 points**: the constellations the build ends with.
- **Skill points, level by level**: one line for every level, with the attribute its point goes
  to. A character that exists gets the steps from the points it has; its points stay where they
  are unless the build is worth clearly more with them elsewhere.
- **Devotion points, point by point**: one line for every point, with the level it is expected
  around. Shrines give these points, so the level is an estimate.
- **Turning points** are marked like the tasks of a proposal: `respec now: take out A; put in
  B`. A helper skill or a constellation taken for its affinity comes out when its points do
  more elsewhere. An exclusive skill stays until the one that replaces it gets its first point.
- **Celestial powers**: the line that brings a power names the skill to bind it to, and a later
  line says when it moves to a better skill. A power that fires on hits goes to the attack
  that is held down, or to the form that gives it. A power the savegame has bound stays on its
  skill, without a line, unless another skill carries it clearly better.
- **Reasons**: under a step, a line for every skill or constellation that loses points and for
  every one that gets its first point. Words first, then the numbers the plan went by:

  ```
  why Wendigo Totem goes: it deals vitality-decay damage, the build is about physical. Its 4
      points are worth 1.9 (staying alive 1.9), 0.5 a point.
  why Bat goes: the plan does not end with it. Its 5 stars are worth 43.2 (damage bonuses 1.5,
      staying alive 3.0, its power 38.8), 8.6 a point; the stars the plan ends with bring 19.3
      a point.
  why Upheaval: for its bonuses to the damage. At 10 points it is worth 234.0 (damage when
      pressed 90.0, damage bonuses 144.0), 23.4 a point.
  ```

  The worth is the weighted sum described below, split into what it comes from: the damage
  when the skill is pressed, bonuses to the damage, staying alive, pets, the attacks of a form,
  and for a star its celestial power. A reason shows what the plan thinks of a skill; when that
  is wrong for the build, "Skills to keep" overrules it.

Skills and stars are rated by weighted sums, the way the gear search rates items: every value a
skill gives times a weight the answers decide. Nothing is simulated, so the plan is a sound
starting point, not a proven best build. A totem or another summon that fights with the
character's own damage counts by what it does itself, its damage and its heal; only a pet with
damage of its own counts as a pet. Two limits to know: a star's value does not look at
the weapon its constellation asks for, and skill points from quests are not counted.

For a character with a plan the answers set the damage types and the weapons of the gear
search. When the gear search then wants attribute points moved (`--respec`), it shows the move
as a deviation from the plan: what the plan says and what the set needs. On the command line a
gear search counts as one for a character with a plan when it is given answers of the wizard,
for example `gdr "My Character" --respec --main-damage pierce`.

### The shrines

`gdr "My Character" --shrines` lists the devotion shrines of the game with what the character
has done with them. In the window and the terminal front end it is the third entry of the start
screen; the list is made as soon as a character is chosen.

```
 N E U  part    area                 wants
 x x .  Act 1   Burial Hill          1 Aether Shard
 x . .  Act 1   Foggy Bank           fight
 ! . .  Act 1   East Marsh           1 Chipped Claw
```

- One row for each shrine, in the order of the story: the acts first, then shrines the game
  added later ("Later"), secret ones and the one of a quest.
- `N`, `E` and `U` are normal, elite and ultimate: `x` is restored, `.` is open, and `!` is
  missed: open although a later shrine is restored on that difficulty, in the acts the
  character has restored shrines in without a gap.
- "wants" names what the shrine asks for on the first difficulty it is still open on: the
  items to offer, or a fight.
- A few shrines are not placed on the game's world map; the list cannot name them and only
  counts the restored ones among them.

Below the list are the ways to the open shrines, those of one riftgate together, so that one
trip clears several:

```
Ways to the open shrines, by riftgate

Old Arkovia Rift
   - E -  Act 2   Rocky Coast         160 m south-east, in the area of Old Arkovia Rift

Broken Hills Rift
   N E -  Act 2   Arkovian Undercity  through 3 entrances:
            80 m north-east: Ruin Entrance -> to Ruins Old Arkovia
            150 m north-west: Ruin Entrance -> to Ruins Old Arkovia
            90 m north: Ruin Entrance -> to Arkovian Undercity
            50 m west: the shrine, in Arkovian Undercity

Twin Falls Rift
   - E -  Act 2   Old Arkovia         130 m south-east, in the area of Old Arkovia Rift
```

- A shrine is open here when it is not restored on a difficulty the character plays on: normal,
  and every difficulty it has restored a shrine on. `N`, `E` and `U` say on which.
- A shrine that stands in the area of a riftgate stands under the nearest one, with the metres
  and the direction from it in a straight line: walls are not known.
- Every way names the area the shrine stands in: below the ground its name, above the ground
  the riftgate the game counts the area to. When that is another riftgate than the nearest,
  it can be the better start.
- A shrine behind entrances, in a cave, a cellar or behind a rift, has the whole way: from
  the riftgate the metres and the direction to the entrance, what the entrance is called and
  the area it leads to, then from where it lets out to the next one, and at the end to the
  shrine. The way with the fewest entrances is told, and a way around a locked entrance when
  there is one.
- An entrance the game puts at one of several places is told with all of them. A leg the world
  map does not tell says so, and the way goes on behind it. "locked" stands at an entrance that
  the story, a key or its other side opens.
- An area with a shrine is called like the shrine; another one below the ground is called by
  the name its piece of the world has in the files of the game, which is not always the name
  on the map.
- North is the top of the map of the game. The direction was measured against the riftgate map
  of acts 1 to 4; in the later acts that map is drawn more freely and the direction is not
  checked.
- The window also draws a sketch for each part of the story with a shrine above the ground:
  riftgates as squares, restored shrines grey, open ones bright with the legs of their way.
  A way to an open shrine below the ground whose entrance lies apart from those has a sketch
  of its own. The entrances that stand at one fixed place are rings with the
  area they lead to: bright on the way to an open shrine, faint otherwise.
- An entrance of a sketch, by its ring or by its link under the sketch, opens the sketch of the
  area behind it: where the entrance lets out, the shrine, and the entrances to further areas,
  which open their areas in turn. "Back" returns to the sketch before. The terminal front end
  and the command line tell the same way as text.

Nothing is written into a savegame.

### The duplicates

`gdr --duplicates` lists the blue (Epic) items that are there more than once, with where each
copy lies. It looks everywhere: in the shared stash, and at what every character wears, carries
and keeps in its personal stash. Softcore and hardcore are listed apart. In the window and the
terminal front end it is the fourth entry of the start screen; it needs no character.

```
Dreadmaker Footpads: 3 copies
  1.  81 %  shared stash, tab 4
  2.  64 %  Bank One, bag 2; holds Mark of the Traveler
  3.  40 %  worn by My Character; no better in any stat than copy 1
     character life: 212 / 190 / 187
     defensive fire: 24 / 26 / 22
```

- Two items are the same when base item, prefix and suffix are the same.
- The best roll comes first. The number is how good a copy rolled: where each of its values
  lies between the lowest and the highest it could have rolled, averaged; 100 % is the best
  there is.
- A copy that is no better in any stat than another one says so.
- Below the copies are the stats in which they differ, by the name of the game's database,
  with the value of each copy in the order of the list.
- The values are computed from the seed the savegame keeps for an item, the way the game
  draws them; the order of the draws is described in the project
  [GrimDawnItemStats](https://github.com/marius00/GrimDawnItemStats). A copy with a bonus of
  the smith has no computed values; it shows `?` and comes last.
- The list says nothing about which copy to keep, and nothing is written into a savegame: you
  drop what is too much in the game.

### The item database

`gdr --items QUERY` searches every Epic and Legendary item and every set of the game, whether
you own it or not. In the window and the terminal front end it is the fifth entry of the start
screen.

```
$ gdr --items "ring fire level<=50"
Items and sets: 2 found
Ember Band  (epic ring, level 30)  * owned
Pack Band  (legendary ring, level 50)
```

The query is a line of words, and an item has to fit every one of them:

| Word                                       | Finds                                                    |
|--------------------------------------------|----------------------------------------------------------|
| `ring`, `amulet`, `head`, `two-hand`, …    | items of that kind; `set` finds sets                     |
| `epic`, `legendary`                        | items of that rarity                                     |
| `level<50`, `level<=50`                    | what a character below, or up to, that level can wear    |
| `owned`                                    | what a character or the shared stash holds               |
| `fire`, `cold`, `vitality`, …              | resistance to that damage type, or damage of it          |
| `fire-resistance`, `fire-res`              | resistance to that damage type only                      |
| `fire-damage`, `fire-dmg`                  | damage of that type only                                 |
| `pets`, `life`, `armor`, `speed`, `skills` | bonuses to pets, life, armor, attack speed, or skills    |
| `sort:level`, `sort:feature`               | the lowest level first, or the most of the first feature |
| anything else                              | a part of the name                                       |

- A query that finds one item or set shows its card: what it asks for, every value by the name
  of the game's database, the skills it adds to, the pieces and bonuses of a set, and where the
  copies you own lie.
- A set counts with all its pieces and its whole bonus, and is owned when every piece is.
- In the front ends the same filters stand side by side in the form, beside a line for the
  words: kind, rarity, the highest level to wear it, only owned, the features to tick, and the
  order. An empty level means the level of the chosen character; `0` lets every level in.
- Choosing a name opens its card. "Remember" on the card (`r` in the terminal) keeps the item
  for the chosen character. "Build around" of the [build wizard](#the-build-wizard) then
  offers only the remembered items of that character; with nothing remembered it offers all.

### The quests

`gdr NAME --quests` lists the quests of a character that are open. In the window and the
terminal front end it is the sixth entry of the start screen.

```console
$ gdr Hero --quests
$ gdr Hero --quests elite --all-quests
```

- The list is for one difficulty: the highest one the character has quests on, or the one
  named behind `--quests` (`normal`, `elite`, `ultimate`).
- "Under way" are the quests the character has taken: the heading the journal of the game
  files it under, its title, whether it belongs to the main story, the step it is at, what
  the journal says about that step, and what it lists to do there.
- "Not started" are the quests under the headings the character has begun, each with the name
  of its first step. The headings are those of the journal: mostly a region or a faction, for
  the main story a chapter.
- `--all-quests` ("Show all" in the front ends) lists every quest with its state, the done
  ones and the bounties of the factions too.
- gdr shows only what the savegame and the quest files of the game tell. They do not tell the
  level of a quest or where on the map it is.

### The locked places

`gdr --locked` lists the doors and spots of the game that ask for an item, such as the gates
that take a Skeleton Key. In the window and the terminal front end it is the seventh entry of the start
screen.

```console
$ gdr --locked
```

- For each: its name, where it stands (above or below the ground, and the riftgate whose
  area it is in), what the game writes on it while it is locked, each item it takes
  or needs, where you hold that item (which character and bag, which stash tab), and what the
  game tells you when you use the door, which often says what to expect behind it.
- The list follows the story: the acts are the pages of the riftgate map of the game, in
  their order; within an act the list goes by the area. A place whose piece of the world has
  no area on that map comes last.
- Finding the places reads the whole map of the game, which takes some seconds.
- The list comes from the scripts of the game: a door, a lever or a spot to walk into is
  listed when its script asks the player for an item. A spot that the game gives no name is
  shown with the name of its file.
- What a conversation or a quest asks for, and a door that opens by a quest alone, is not
  listed. What waits behind a door beyond the words of the game is not told.

### Where the game is

The game and the savegames are found on their own on Linux (Steam with Proton) and Windows
(Steam, GOG). `--game-dir` and `--save-dir` override that, and so does a configuration file,
`~/.config/gdr/config.toml` on Linux:

```toml
game_dir = "/path/to/Grim Dawn"
save_dir = "/path/to/save"
```

The base game and the installed official expansions are read; mods are not.

### When the search runs out of time

The search is exact: it ends when no better set can exist. If it reaches `--time-limit` first,
the best set found so far is printed and marked as not proven optimal.

The resistances come first and are searched alone. A solver for integer programs
([microlp](https://github.com/Specy/microlp/)) has the first try at them, for a quarter of the
limit; for most characters it proves the best resistances sooner than the search. `gdr` rates the
solver's set once more itself and takes it only when the numbers agree. When the solver does not
get there, the search goes on from the best set the solver has. The other goals are always left to
the search. With the best resistances proven, the same program tells the search beforehand which
choices for its first three slots cannot reach them any more, and the search leaves those out.

With the goal `capped`, far more sets are equal in the resistances, because the points above what
is worn do not come first. The search for the other goals is then seldom through within the
time limit and says so. To give no worse a set for it, `gdr` first searches the set with every
resistance point first, for half the time at most, and goes on from that one. What is worn is
a set to beat as well, so a search that runs out of time proposes nothing that is worse.

The search runs on half the cores and, on Linux, at the lowest priority: the game next to it
comes first and the search takes the time the game leaves. `--threads` names another number. A search that ends on its own gives the same answer with any
number of threads. One that runs out of time gives the best set its threads found until then,
which can differ from run to run.

After the search `gdr` checks whether an item that is worn or owned does as well as one it
would swap in or craft. Each of these checks is a small search of its own; together they get
what the search left of its time; a fifth of it is kept for them.

Every search has two stages. The first one looks only at a shortlist: of each kind of item and
component the best three for each goal, and what is worn. It takes a third of the time limit at
most and finds a good set much sooner than a search among everything. The second stage searches
the whole pool from that set; only it can prove a set.

The time limit holds for the whole run. With `--respec` the search with the attribute points
where they are has half of it at most, and with a second weapon set the main set has three quarters
and the second weapon set the rest.

## Licence

[MIT](LICENSE)
