# Rules

A rule changes what happens in the game without code: *when* something happens,
*only if* some conditions hold, *then* do this. Lose money when a Pokémon
faints, allow one catch per route, cap levels by badge.

Rules run in eidos. `Export` to a ROM (`.nds`) keeps the ones it can and lists
the ones it leaves out.

## Your first rule

This one takes 1000 from the player each time one of their Pokémon faints.

1. Open `Rules` under `Mod` and press `New`.
2. Type a name, `faint_penalty`, and pick the event `Battle: A Pokémon faints`.
   Press `Create`.
3. Under `Only if`, press `Add a condition` and make it say that the side is
   the player's. Without it, the opponent's Pokémon cost money too.
4. Under `Then`, press `Add an action`, pick `Subtract from`, then `Money` and
   1000.
5. Press `Save`. The line at the bottom says `No problems.`
6. Press `Test in game`. To get there faster, `Options` beside it starts the
   game in a battle.

`Text` shows the same rule as it is written:

```rule
language 1
rule faint_penalty on battle.faint
    when event.side == 0
    do sub money 1000
```

Both views edit the same file, so you can switch at any time. `Pick` shows
what it cannot offer as a line of text, and keeps it.

## What a rule is made of

| Line | `Pick` | Meaning |
|---|---|---|
| `language 1` | | The version of the language. Always the first line |
| `rule <name> on <event>` | `When` | What the rule waits for. One rule has one event |
| `when <condition>` | `Only if` | Must be true. With several, all of them. With none, the rule runs every time |
| `do <action>` | `Then` | What happens, from top to bottom |

`Docs` on the Rules page lists every event, what it knows, what it can change,
and the ready-made examples.

### What a condition can look at

| Written | What it is |
|---|---|
| `event.level` | Something about what just happened. Each event has its own list |
| `money`, `badges`, `area` | The game now |
| `level[event.mon]`, `hp[0]` | One Pokémon: the event's, or a place in the party, 0 to 5 |
| `state.lives` | A number of your own, kept in the save |
| `setting.hard` | An option the player sets (`Settings`, `Options`) |
| `table.caps[badges]` | A number from one of the mod's tables (`Tables`) |

Compare with `==`, `!=`, `<`, `<=`, `>` and `>=`. Join with `&&` (and) and `||`
(or). Calculate with `+`, `-`, `*`, `/` and `%`. Numbers are whole, so `5 / 2`
is 2.

### What an action can do

| Action | What it does |
|---|---|
| `refuse` | Stops it from happening. Only some events can be stopped |
| `set`, `add`, `sub` | Changes a value |
| `message "..."` | Shows a line of text |
| `give <item> <count>` | Puts items in the Bag |
| `release <pokemon>` | Releases a party Pokémon for good |
| `box <pokemon> <n>` | Moves a party Pokémon to a box, 0 for the first |
| `withdraw <box> <slot>` | Moves a Pokémon from a box to the party |
| `ask <text> <tag>` | Asks a yes or no question. The answer is the event `confirm.done` |
| `gift "<file>"` | Puts a Wonder Card in the album, once per save |
| `send <number>` | Sends a number to the other players |
| `battle ...` | Changes the battle, in a `battle.code` rule only |

What `set`, `add` and `sub` can change:

- `event.<field>`, when the event's page marks the field as writable.
- `money`, `hp[...]`, `work[...]`, `national_dex` (to 1 only), `tera_type[...]`,
  `dynamax_level[...]` and `gigantamax[...]`.
- Your own `state.<name>`, always.

## Remembering something

`state.<name>` is a number that is saved with the game. It starts at 0. With
square brackets it is a list, one number for each key.

One catch per route takes two rules. The first remembers the catch:

```rule
language 1
rule mark_route on catch.result
    when event.caught == 1
    do set state.caught_in[area] 1
```

The second looks at it before the next ball:

```rule
language 1
rule one_per_route on catch.attempt
    when state.caught_in[area] == 1
    do refuse
    do message "You already caught a Pokémon here."
```

`area` is the place name the game shows, so every floor of a cave counts as
one. `zone` is each map on its own.

A reset without saving also takes these numbers back to the last save.

## Only with a full party

Someone who only talks to a player with six Pokémon. The numbers of the map and
the character are in the map editor:

```rule
language 1
rule full_party on npc.talk
    when event.zone == 389 && event.object_id == 2 && party_count < 6
    do refuse
    do message "Come back with six Pokémon."
```

This is for people the player talks to. A trainer who walks up to the player is
the event `trainer.spotted`, which can be stopped the same way.

## Letting the player choose

Add an option in `Settings`, `Options`, with the key `hard`. The rule reads it:

```rule
language 1
rule half_money on battle.end
    when setting.hard == 1 && event.outcome == 1
    do set money money / 2
```

## Numbers that change over the game

Put them in a table instead of writing one rule for each. With a table `caps`
whose key is the number of badges:

```rule
language 1
rule level_cap on mon.exp
    when level[event.mon] >= table.caps[badges]
    do set event.amount 0
```

## When a rule does nothing

- **It is the wrong side.** Battle events happen for both sides. Check
  `event.side`: 0 is the player's.
- **It is the wrong moment.** The game often works a value out again. Change it
  in the event it comes from: to stop experience, set `event.amount` in
  `mon.exp`, not the level afterwards.
- **The event cannot be stopped.** `Stop it from happening` is only offered
  for events that can be. For the others, change a value: an item cannot be
  refused, but its count can be set to 0.
- **The number means something else.** `event.outcome == 1` is a loss, not a
  win. `Pick` shows names in place of numbers.
- **A list needs its key.** `level` alone is an error. `level[event.mon]` is a
  Pokémon's level.
- **It is for another Pokémon.** `hp[0]` is always the first in the party.
  `hp[event.mon]` is the one the event is about.
- **Another mod does the same.** All rules run, in the order of the mods. If
  one refuses, it is refused.
- **It is not saved, or the mod is off.** `edited` beside the rule's name means
  it is not saved yet.

To see whether a rule runs at all, add `do message "here"` and take the
conditions out one at a time.

## What a rule cannot do

A rule has no loops, so it cannot go through the party or a box one by one.
Ready-made answers cover the usual cases: `party_alive`, `party_max_level`,
`party_has_type[...]` and `owned[...]`. Anything beyond that needs a code mod
(`Code`). A mod can have both.

One run of a rule stops after 256 steps, which ordinary rules never reach.

## Related documents

- [bw-format.md](bw-format.md): the mod folder. A rule is a text file and a
  `rule = <event> <path>` line in `eidos_mod.txt`, which kenon writes.
- eidos's
  [mod-rules-language.md](https://github.com/Project-Holon/eidos/blob/main/docs/mod-rules-language.md):
  the whole language.
