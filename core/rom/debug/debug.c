/*
 * Commands for tests, named after eidos's test switches. Only the test build
 * of this code has them (tools/rom-code.py --debug). tools/rom-debug.py writes
 * one into `mailbox` in a running game; the field does it once nothing else
 * goes on, then clears it.
 * uses: ov010
 * uses: ov020
 */
#include "kenon.h"

typedef unsigned long long u64;

extern int FIELDMAP_Main(void *system, void *field);
extern int FIELDMAP_IsReady(void *field);
extern void *FIELDMAP_GetEncount(void *field);
extern void *FIELD_ENCOUNT_StartScriptedWild(void *encount, u16 species, u8 level, u32 flags);
extern void *FIELD_ENCOUNT_CheckWildEncount(void *encount, int trigger);
extern void *EVENT_BATTLE_CreateEncounterTask(void *system, void *field, int rule, int partner, int trainer, int trainer2, int a);
extern int EVENT_TRAINER_GetBattleType(int trainer);
extern void *EVENT_MAPCHANGE_CreateWarpEventPlain(void *system, void *field, u16 zone, const int *pos, short dir);
extern void *GAMESYSTEM_GetEvent(const void *system);
extern void GAMESYSTEM_SetEvent(void *system, void *event);
extern void *GAMESYSTEM_GetGameData(const void *system);
extern void *GAME_EVENT_GetWork(void *event);
extern void *GAME_DATA_GetMyParty(const void *data);
extern void *GAME_DATA_GetMyItem(const void *data);
extern void *GAME_DATA_GetMyStatus(const void *data);
extern void *GAME_DATA_GetMiscSave(void *data);
extern void GAME_DATA_SetWeatherId(void *data, u8 weather);
extern void GAME_DATA_SetSeason(void *data, u8 season);
extern void MISC_SetBadge(void *misc, u32 badge);
extern u32 MYSTATUS_GetId(const void *status);
extern u32 MYITEM_SAVEDATA_AddItem(void *bag, u16 item, u16 count, u16 heap);
extern u32 POKEPARTY_GetCount(const void *party);
extern void *POKEPARTY_GetMember(void *party, u32 at);
extern u32 POKEPARTY_Add(void *party, const void *mon);
extern void *POKE_TOOL_Create(u16 species, u16 level, u64 trainer, u16 heap);
extern void POKE_TOOL_SetupPartyParam(void *mon, u16 species, u16 level, u64 trainer);
extern void POKE_TOOL_SetMoveSlot(void *mon, u16 move, u32 slot);
extern void POKE_TOOL_SetPartyValue(void *mon, u32 param, u32 value);
extern void POKE_TOOL_CalcParam(void *mon);

#define FIELD_HEAP 0x15
#define PARAM_FORM 0x6F
#define QUIET 30 /* frames without an event */
static int quiet;

enum { NOTHING, WILD, TRAINER, PARTY, MOVES, ITEM, UNLOCK, WARP, MON, SKY };

/* place: mailbox turns drawn */
int mailbox[8];
/* The moves to use, one a turn: four bits each with the slot from 1, the next
 * one lowest. Then whether the battle waits at its menu. */
u32 turns[2];

/* What the battle's last picture took of the DS's 2,048 polygons and 6,144
 * corners, and the most so far. */
u32 drawn[4];
extern void G3D_SYSTEM_DrawEnd(void);

/* call: ov094 BTLV_EFFECT_Main G3D_SYSTEM_DrawEnd 1 */
void new_CountDrawn(void)
{
    volatile u32 *status = (volatile u32 *)0x04000600;
    u32 count;

    while (*status & 1 << 27) {
        ;
    }
    count = *(volatile u32 *)0x04000604;
    drawn[0] = count & 0xFFF;
    drawn[1] = count >> 16 & 0x1FFF;
    drawn[2] = drawn[0] > drawn[2] ? drawn[0] : drawn[2];
    drawn[3] = drawn[1] > drawn[3] ? drawn[1] : drawn[3];
    G3D_SYSTEM_DrawEnd();
}

extern int BTL_CLIENT_PollTimeLimitAndSetSub(void *client, void *step);
extern void BTL_CLIENT_SetSubFn(void *client, void *step);
extern u32 BTL_CLIENT_BuildUsableMoveMask(void *client, void *mon, u8 *usable);

/* The menu closes as when the time for a turn is over, and the game chooses. */
/* call: ov093 BTL_CLIENT_StepSelectAction BTL_CLIENT_PollTimeLimitAndSetSub 1 */
int new_MenuOrNextTurn(void *client, void *step)
{
    turns[1] = turns[0] == 0;
    if (turns[0] != 0) {
        BTL_CLIENT_SetSubFn(client, step);
        return 1;
    }
    return BTL_CLIENT_PollTimeLimitAndSetSub(client, step);
}

/* call: ov093 BTL_CLIENT_StepAutoSelectActions BTL_CLIENT_BuildUsableMoveMask 1 */
u32 new_NextTurnsMove(void *client, void *mon, u8 *usable)
{
    u32 slot = turns[0] & 15;

    turns[0] >>= 4;
    return slot != 0 ? slot - 1 : BTL_CLIENT_BuildUsableMoveMask(client, mon, usable);
}

static void Moves(void *mon, const int *moves)
{
    u32 slot;

    for (slot = 0; slot < 4; slot++) {
        if (moves[slot] != 0) {
            POKE_TOOL_SetMoveSlot(mon, moves[slot], slot);
        }
    }
}

static void Value(void *mon, u32 param, u32 value)
{
    POKE_TOOL_SetPartyValue(mon, param, value);
    POKE_TOOL_CalcParam(mon);
}

static void *Do(void *system, void *field, const int *a)
{
    void *data = GAMESYSTEM_GetGameData(system), *party = GAME_DATA_GetMyParty(data), *mon = 0, *event = 0;
    int i;

    if (a[0] == PARTY && (u32)a[1] >= POKEPARTY_GetCount(party)) {
        a[1] == (int)POKEPARTY_GetCount(party) ? POKEPARTY_Add(party, POKE_TOOL_Create(a[2], a[3], 0, FIELD_HEAP)) : 0;
    }
    if ((u32)a[1] < POKEPARTY_GetCount(party)) {
        mon = POKEPARTY_GetMember(party, a[1]);
    }
    switch (a[0]) {
    case WILD: /* species, level, form, moves; none: what lives in the grass here */
        if (a[1] == 0) {
            event = FIELD_ENCOUNT_CheckWildEncount(FIELDMAP_GetEncount(field), 2);
            break;
        }
        event = FIELD_ENCOUNT_StartScriptedWild(FIELDMAP_GetEncount(field), a[1], a[2], a[3] < 32 ? a[3] << 9 : 0);
        if (event != 0) {
            /* its battle setup, and the foes in that */
            void *foe = POKEPARTY_GetMember(*(void **)(*(u8 **)((u8 *)GAME_EVENT_GetWork(event) + 4) + 0x28), 0);

            if (a[3] >= 32) {
                Value(foe, PARAM_FORM, a[3]);
            }
            Moves(foe, a + 4);
            ((u32 *)GAME_EVENT_GetWork(event))[2] = 0; /* no script waits for the end: a loss, the way back */
        }
        break;
    case TRAINER:
        event = EVENT_BATTLE_CreateEncounterTask(system, field, EVENT_TRAINER_GetBattleType(a[1]), 0, a[1], 0, 0);
        if (event != 0) {
            ((u32 *)GAME_EVENT_GetWork(event))[5] = 0; /* no script waits for the end */
        }
        break;
    case PARTY: /* slot, species, level, form */
        if (mon != 0) {
            POKE_TOOL_SetupPartyParam(mon, a[2], a[3], MYSTATUS_GetId(GAME_DATA_GetMyStatus(data)));
            if (a[4] != 0) {
                Value(mon, PARAM_FORM, a[4]);
            }
        }
        break;
    case MOVES: /* slot, moves */
        if (mon != 0) {
            Moves(mon, a + 2);
        }
        break;
    case MON: /* slot, param, value */
        if (mon != 0) {
            Value(mon, a[2], a[3]);
        }
        break;
    case ITEM:
        MYITEM_SAVEDATA_AddItem(GAME_DATA_GetMyItem(data), a[1], a[2], FIELD_HEAP);
        break;
    case UNLOCK:
        for (i = 0; i < 8; i++) {
            MISC_SetBadge(GAME_DATA_GetMiscSave(data), i);
        }
        break;
    case WARP: /* zone, x, y, z in 1/4096 units, direction */
        event = EVENT_MAPCHANGE_CreateWarpEventPlain(system, field, a[1], a + 2, a[5]);
        break;
    case SKY: /* the weather and the season battles see, until the next map; -1: as it is */
        if (a[1] >= 0) {
            GAME_DATA_SetWeatherId(data, a[1]);
        }
        if (a[2] >= 0) {
            GAME_DATA_SetSeason(data, a[2]);
        }
        break;
    }
    return event;
}

/* call: ov021 FIELDMAP_ProcMain FIELDMAP_Main 1 */
int new_FieldMainAndCommands(void *system, void *field)
{
    int done = FIELDMAP_Main(system, field);
    void *event = 0;

    if (done || GAMESYSTEM_GetEvent(system) != 0 || !FIELDMAP_IsReady(field)) {
        quiet = 0;
        return done;
    }
    if (++quiet >= QUIET && mailbox[0] != NOTHING) {
        event = Do(system, field, mailbox);
        mailbox[0] = NOTHING;
    }
    if (event != 0) {
        GAMESYSTEM_SetEvent(system, event);
    }
    return done;
}
