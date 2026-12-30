/*
 * part: rules
 * Pokemon that rules release or move to and from the boxes. They go once
 * nothing holds the party, by their personality: a battle has its own order.
 */
#include "rules.h"

#define PARTY 0x1A
#define EGG 0x4C
#define BOXES 24
#define HEAP 3
#define QUEUE 6

struct PokemonParam;
struct BoxPokemon;
struct GameData;
struct Party;

extern u32 POKEPARTY_GetCount(const struct Party *party);
extern struct PokemonParam *POKEPARTY_GetMember(struct Party *party, u32 slot);
extern u32 POKEPARTY_RemoveMember(struct Party *party, s32 slot);
extern u32 POKEPARTY_Add(struct Party *party, const struct PokemonParam *mon);
extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 arg);
extern struct BoxPokemon *POKE_TOOL_CastToBoxParam(struct PokemonParam *mon);
extern struct PokemonParam *POKE_TOOL_CreateFromBoxParam(struct BoxPokemon *mon, u16 heap);
extern int BOX_SAVEDATA_AddPokemonToBox(struct GameData *game, u32 box, const struct BoxPokemon *mon);
extern struct BoxPokemon *BOX_SAVEDATA_GetPokemon(struct GameData *game, u32 box, u32 slot);
extern int BOX_SAVEDATA_GetPokemonValue(struct GameData *game, u32 box, u32 slot, int field, int arg);
extern u8 BOX_SAVEDATA_GetUsableBoxCount(struct GameData *game);
extern u8 BOX_SAVEDATA_UnlockBoxes(struct GameData *game);
extern void BOX_SAVEDATA_ClearPokemon(struct GameData *game, u32 box, u32 slot);
extern void GFL_HEAP_Free(void *at);

static struct {
    u8 kind, box, slot;
    u32 personality;
} queue[QUEUE];
static u32 waiting;

/* 0 when it cannot be done. */
int MoveAdd(u32 kind, u32 personality, u32 box, u32 slot)
{
    if (waiting == QUEUE || (kind != ACT_RELEASE && box >= BOXES)) {
        return 0;
    }
    if (kind == ACT_WITHDRAW) {
        personality = BOX_SAVEDATA_GetPokemonValue(GameNow(), box, slot, 0, 0);
    }
    if (personality == 0) {
        return 0;
    }
    queue[waiting].kind = kind;
    queue[waiting].box = box;
    queue[waiting].slot = slot;
    queue[waiting++].personality = personality;
    return 1;
}

static void Withdraw(struct GameData *game, struct Party *party, u32 box, u32 slot, u32 personality)
{
    struct PokemonParam *mon;

    if (POKEPARTY_GetCount(party) >= 6 || (u32)BOX_SAVEDATA_GetPokemonValue(game, box, slot, 0, 0) != personality) {
        return;
    }
    mon = POKE_TOOL_CreateFromBoxParam(BOX_SAVEDATA_GetPokemon(game, box, slot), HEAP);
    if (POKEPARTY_Add(party, mon)) {
        BOX_SAVEDATA_ClearPokemon(game, box, slot);
    }
    GFL_HEAP_Free(mon);
}

/* A game starts with 8 of its boxes and stops at one that is not open yet. */
static int ToBox(struct GameData *game, u32 box, struct PokemonParam *mon)
{
    while (box >= BOX_SAVEDATA_GetUsableBoxCount(game)) {
        BOX_SAVEDATA_UnlockBoxes(game);
    }
    return BOX_SAVEDATA_AddPokemonToBox(game, box, POKE_TOOL_CastToBoxParam(mon));
}

void MovesNow(void)
{
    struct Party *party = SaveBlock(PARTY);
    struct GameData *game = GameNow();
    u32 i, j;

    for (i = 0; i < waiting; i++) {
        s32 found = -1;
        u32 others = 0;

        if (queue[i].kind == ACT_WITHDRAW) {
            Withdraw(game, party, queue[i].box, queue[i].slot, queue[i].personality);
            continue;
        }
        for (j = 0; j < POKEPARTY_GetCount(party); j++) {
            struct PokemonParam *mon = POKEPARTY_GetMember(party, j);

            if (found < 0 && POKE_TOOL_GetPartyValue(mon, 0, 0) == queue[i].personality) {
                found = j;
            } else {
                others += POKE_TOOL_GetPartyValue(mon, EGG, 0) == 0;
            }
        }
        /* The last one stays with the player. */
        if (found >= 0 && others != 0 &&
            (queue[i].kind == ACT_RELEASE ||
             ToBox(game, queue[i].box, POKEPARTY_GetMember(party, found)))) {
            POKEPARTY_RemoveMember(party, found);
        }
    }
    waiting = 0;
}
