# Your first scripts

A script is what happens when the player talks to someone, checks a sign,
steps on a trigger or enters a map.

## Add someone to talk to

1. Open `Map` and click a place.
2. Under `Add`, press `Person` and click the map.
3. Pick what they look like under `Looks like`.
4. Press `Add script`. The script opens with one line to say.
5. Type the line in the block and press `Save`.

`Blocks` and `Text` are two views of the same script. The examples below are in
the text view. You can paste them there.

`Say(0)` shows line 0 of the map's own text. In the block view you type the
text itself and kenon finds the number.

## A gift, once

```script
script 1 {
    LockCharacters()
    RunScript("Give an item once", "Rare Candy", 3, 2500, 8, 9, 10, ownText)
    CleanUp()
    ReleaseCharacters()
    end
}
```

The values are the item, how many, a flag, and three lines: before the gift,
right after it, and every time after that. `ownText` means the lines are in this
map's text. The flag remembers that the gift was given, so use a free one
([flags](flags.md)).

## A battle, once

```script
script 1 {
    LockCharacters()
    PlayCry("Snorlax")
    Say(0)
    WaitKey()
    CloseSpeech()
    WildBattle("Snorlax", 30)
    result = WonWildBattle()
    if result == 1 {
        SetFlag(2501)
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

`RemoveCharacter` takes Snorlax off the map now. To keep it gone later, set the
same flag (2501) as the person's flag in the map editor. A person does not
appear while their flag is on.

`WonWildBattle` is 1 after a win, a catch or running away. To leave Snorlax
there when the player runs, look at `GetBattleResult` as well.

## A Pokémon every Monday

```script
script 1 {
    LockCharacters()
    temp0 = GetWeekday()
    if temp0 == 1 and not flag 2765 {
        PlayCry("Ekans")
        Say(0)
        WaitKey()
        CloseSpeech()
        SetFlag(2765)
        WildBattle("Ekans", 12)
        result = WonWildBattle()
        if result == 1 {
            ReturnFromWildBattle()
        } else {
            WhiteOutFromWildBattle()
        }
    } else {
        Say(1)
        WaitKey()
        CloseSpeech()
    }
    CleanUp()
    ReleaseCharacters()
    end
}
```

`GetWeekday` is 0 on Sunday and 6 on Saturday. Flag 2765 is one of the flags
the game turns off every day, so Ekans fights once on Monday and is back the
next Monday.

## One of several Pokémon

```script
script 1 {
    LockCharacters()
    temp0 = Random(3)
    if temp0 == 0 {
        WildBattle("Pikachu", 20)
    } else if temp0 == 1 {
        WildBattle("Eevee", 20)
    } else {
        WildBattle("Riolu", 20)
    }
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

`Random(3)` gives 0, 1 or 2.

## Only with six Pokémon

```script
script 1 {
    LockCharacters()
    temp0 = GetPartyCount(1)
    if temp0 < 6 {
        Say(0)
    } else {
        Say(1)
    }
    WaitKey()
    CloseSpeech()
    CleanUp()
    ReleaseCharacters()
    end
}
```

The 1 leaves Eggs out of the count.

## Mistakes that stop the game

- Every way through a script needs an `end`.
- `LockCharacters` needs `ReleaseCharacters` before the end, or the player
  cannot move.
- After `WildBattle`, call `ReturnFromWildBattle` or `WhiteOutFromWildBattle`.
  Without one, the screen stays black.

The whole language is in [script-editor.md](../script-editor.md).
