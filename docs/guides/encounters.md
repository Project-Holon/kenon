# Wild Pokémon in special places

A Rattata in a trash can, a legendary in a cave, or an ambush on a bridge all
start with a battle from a [script](scripts.md). Each level below adds to the
one before.

## Level 1: something to look at

1. Open `Map` and add a `Person` on the trash can tile.
2. Click `Looks like` and pick `Invisible`. For a Pokémon the player can see,
   pick its sprite instead.
3. Give it this script:

```script
script 1 {
    LockCharacters()
    PlayCry("Rattata")
    Say(0)
    WaitKey()
    CloseSpeech()
    WildBattle("Rattata", 4)
    result = WonWildBattle()
    if result == 1 {
        ReturnFromWildBattle()
    } else {
        WhiteOutFromWildBattle()
    }
    CleanUp()
    ReleaseCharacters()
    end
}
```

This one fights every time the player checks it.

## Level 2: only once

Make a flag for it. In the blocks view, click the `SetFlag` block and press
`New` beside the flag. Pick the same flag under `Here until flag` on the
person. Do not use the same flag for two encounters. Flags 1 to 99 do not last
([flags](flags.md)).

Set it after the battle:

```script
script 1 {
    LockCharacters()
    PlayCry("Zapdos")
    Say(0)
    WaitKey()
    CloseSpeech()
    WildBattle("Zapdos", 50)
    result = WonWildBattle()
    if result == 1 {
        SetFlag(2502)
        RemoveCharacter(speaker)
        ReturnFromWildBattle()
    } else {
        WhiteOutFromWildBattle()
    }
    CleanUp()
    ReleaseCharacters()
    end
}
```

## Level 3: still there when the player runs

`GetBattleResult` says how the battle ended:

| Value | What happened |
|---|---|
| 0 | The Pokémon was caught |
| 1 | The player ran or lost |
| 2 | The player won |

Set the flag only when it is not 1:

```script
script 1 {
    LockCharacters()
    PlayCry("Zapdos")
    Say(0)
    WaitKey()
    CloseSpeech()
    WildBattle("Zapdos", 50)
    result = WonWildBattle()
    if result == 1 {
        temp0 = GetBattleResult()
        if temp0 != 1 {
            SetFlag(2502)
            RemoveCharacter(speaker)
        }
        ReturnFromWildBattle()
    } else {
        WhiteOutFromWildBattle()
    }
    CleanUp()
    ReleaseCharacters()
    end
}
```

For a legendary that stays until it is caught, set the flag only when it is 0.

## Level 4: back every day or every week

- Every day: use a flag from 2765 to 2911. The game turns them off once a day.
- Every week: do the same and check the day.
  [A Pokémon every Monday](scripts.md#a-pokémon-every-monday) has the whole
  script.

## Level 5: an ambush

A `Trigger` starts a script when the player steps on it, with nobody to talk to.

1. Add a `Trigger` and set its area in tiles.
2. Set `Starts when` to `You step on it`.
3. Set `Work variable` to 0. Then it always works. With another variable, it
   only works while that variable equals `Work value`.
4. Give it a script:

```script
script 1 {
    if not flag 2503 {
        LockCharacters()
        SetFlag(2503)
        PlayCry("Aipom")
        WildBattle("Aipom", 10)
        result = WonWildBattle()
        if result == 1 {
            ReturnFromWildBattle()
        } else {
            WhiteOutFromWildBattle()
        }
        CleanUp()
        ReleaseCharacters()
    }
    end
}
```

Without the flag, it starts again every time the player steps there.

Copied triggers keep their `Work variable` and `Work value`. If yours never
starts, look at those two first.

## Level 6: change it with a rule

A rule can change the Pokémon without touching the script. This one makes the
Zapdos stronger after the eighth badge:

```rule
language 1
rule late_zapdos on encounter.static
    when event.species == 145 && badges == 8
    do set event.level 70
```

For a shiny one, see [shiny Pokémon](shiny-and-static.md).
