# Shiny Pokémon and one-time encounters

These use [rules](../rules.md). For the battle itself, see
[your first scripts](scripts.md#a-battle-once).

## Always shiny

Every time the game makes a Snorlax, it is shiny:

```rule
language 1
rule shiny_snorlax on mon.create
    when event.species == 143
    do set event.shiny 1
```

That includes a trainer's Snorlax. In `Pick`, choose the Pokémon by name.

Only wild Pokémon from fishing:

```rule
language 1
rule shiny_fishing on encounter.wild
    when event.method == 3
    do set event.shiny 1
```

A gift can be shiny without a rule: `GivePokemonWith` in a script has a value
for it.

## Better odds

One in 512 instead of one in 8192:

```rule
language 1
rule shiny_odds on mon.create
    when event.shiny_mode == 2
    do set event.shiny_odds 512
```

## Shiny locks

The game decides for each Pokémon it makes: never shiny, always shiny, or normal
odds. `event.shiny_mode` holds that as 0, 1, or 2. A shiny lock is 0.

To remove every lock, with a `no_locks` option for the player:

```rule
language 1
rule no_shiny_locks on mon.create
    when setting.no_locks == 1 && event.shiny_mode == 0
    do set event.shiny_mode 2
```

To lock a Pokémon, set it to 0.

## When nothing changes

- The Pokémon was made before you added the rule. One the player already has, or
  a legendary already in battle, does not change.
- The player changes options on the game's settings screen. Changing a default
  in kenon does not change a value already in a save.
- The wrong event. `mon.create` is every Pokémon the game makes.
  `encounter.wild` is only grass, water, and fishing, not scripted battles.

## Change a legendary

`encounter.static` runs before a story or legendary battle. It can change the
Pokémon and its level:

```rule
language 1
rule stronger_cobalion on encounter.static
    when event.species == 638
    do set event.level 60
```
