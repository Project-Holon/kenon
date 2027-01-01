# Short answers

## My script says that the flag does not exist

You have to make the flag first. In the blocks view, click the `SetFlag` block,
press `New` beside the flag and type the name. After that, the name works in the
text view too.

## My Pokémon comes back every time I enter the map

Its flag is missing, or it is from 1 to 99. The same flag goes in the script and
under `Here until flag` ([example](encounters.md#level-2-only-once)).

## My trigger does nothing

Its `Work value` has to equal its `Work variable`. Set the variable to 0 to make
it always work ([example](encounters.md#level-5-an-ambush)).

## Can a status stay until the Pokémon Center?

Yes. This blocks cures for paralysis, sleep, freeze, burn and poison, except
when the whole party is healed:

```rule
language 1
rule no_cure on mon.cure
    when event.status >= 1 && event.status <= 5 && event.source != 2
    do refuse
```

In a battle, the game may still say that the Pokémon was cured.

## Can Repel be a switch?

Yes, with an option and one rule ([example](options.md#on-or-off)).

## Can a Pokémon use Surf without knowing it?

Yes ([example](field-moves.md)).

## Can I add a move like Leech Seed that also does damage?

Yes ([example](effects.md#damage-and-leech-seed-in-one-move)).
