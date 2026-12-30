/*
 * part: rules
 * battle.start, battle.end and whiteout, as eidos's sdk/mod_event_battle.c.
 */
#include "rules.h"

struct GameEvent;
struct GameSystem;
struct Party;
struct PokemonParam;

struct Setup {
    u32 competitor, rule;
    u8 spare08[0x1A];
    u8 multi; /* 0x22 */
    u8 spare23;
    struct Party *party[4]; /* 0x24 */
    u8 spare34[0x14];
    const u32 *trainers[4]; /* 0x48: each starts with its id */
    u8 spare58[0x34];
    u32 result; /* 0x8C */
    u8 spare90[0x26];
    u8 turns; /* 0xB6 */
};
CHECK(setup_trainers, __builtin_offsetof(struct Setup, trainers) == 0x48);
CHECK(setup_result, __builtin_offsetof(struct Setup, result) == 0x8C);
CHECK(setup_turns, __builtin_offsetof(struct Setup, turns) == 0xB6);

struct Ended {
    void *spare, *game;
    struct Setup *setup;
};

struct Battle battle;
u8 encounterRolled;

extern void EVENT_BATTLE_InitTaskWork(void *task, struct GameSystem *system, struct Setup *setup);
extern void EVENT_BATTLE_NotifyBattleEnd(struct Ended *ended);
extern struct GameEvent *SCRCMD_NETWORK_CreateWhiteOutEvent(struct GameSystem *system);
extern u32 POKEPARTY_GetCount(const struct Party *party);
extern struct PokemonParam *POKEPARTY_GetMember(struct Party *party, u32 slot);
extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 arg);
extern void POKE_TOOL_SetLevelAndRecalc(struct PokemonParam *mon, u32 level);

extern void TrainerTeam(struct Party *party, u32 trainer); /* choices.c */

static void AddLevels(struct Party *party, s32 more)
{
    u32 i;

    for (i = 0; party != 0 && more != 0 && i < POKEPARTY_GetCount(party); i++) {
        struct PokemonParam *mon = POKEPARTY_GetMember(party, i);
        s32 level = POKE_TOOL_GetPartyValue(mon, 0x9E, 0) + more;

        POKE_TOOL_SetLevelAndRecalc(mon, level < 1 ? 1 : level > 100 ? 100 : level);
    }
}

/* leaves: battle_start opponent_party */
/* call: ov010 EVENT_BATTLE_ProcScriptedBattle EVENT_BATTLE_InitTaskWork 1 */
/* call: ov010 EVENT_BATTLE_CreateEncounterTask EVENT_BATTLE_InitTaskWork 1 */
void new_BattleBegins(void *task, struct GameSystem *system, struct Setup *setup)
{
    enum { MULTI = 4 };
    struct Event_battle_start e = {{0}};
    u32 i;

    EVENT_BATTLE_InitTaskWork(task, system, setup);
    battle.on = 1;
    battle.main = 0;
    battle.flow = 0;
    battle.wild = setup->competitor == 0;
    battle.fixed = battle.wild && !encounterRolled;
    encounterRolled = 0;
    MessageBattleStarts();
    for (i = 0; i < 2; i++) {
        const u32 *trainer = setup->trainers[1 + 2 * i];

        battle.trainers[i] = setup->competitor != 0 && trainer != 0 ? *trainer : 0;
        e.trainer_id[i] = battle.trainers[i];
    }
    e.wild = battle.wild;
    e.format = setup->multi != 0 ? MULTI : setup->rule;
    Fire(EVENT_battle_start, &e, sizeof e);
    if (e.format < MULTI) {
        setup->rule = e.format;
    }
    AddLevels(setup->party[1], e.level_adjust);
    if (setup->competitor != 0) {
        TrainerTeam(setup->party[1], battle.trainers[0]);
    }
}

extern int BTL_MAIN_ProcExit(void *proc, u32 *step, void *setup, void *main);

/* The prize, a catch and an evolution come after it, when its memory is another's.
 * wraps: all BTL_MAIN_ProcExit */
int around_BTL_MAIN_ProcExit(void *proc, u32 *step, void *setup, void *main)
{
    battle.main = 0;
    battle.flow = 0;
    return BTL_MAIN_ProcExit(proc, step, setup, main);
}

/* wraps: ov010 EVENT_BATTLE_NotifyBattleEnd */
void around_EVENT_BATTLE_NotifyBattleEnd(struct Ended *ended)
{
    /* eidos's win, loss, fled, caught and draw, by the game's loss, win, draw, caught and fled. */
    static const u8 outcomes[] = {1, 0, 4, 3, 2};
    struct Event_battle_end e = {{0}};
    const struct Setup *setup = ended->setup;

    battle.on = 0;
    e.outcome = setup->result < sizeof outcomes ? outcomes[setup->result] : 1;
    e.wild = setup->competitor == 0;
    e.trainer_id[0] = battle.trainers[0];
    e.trainer_id[1] = battle.trainers[1];
    e.turns = setup->turns;
    Fire(EVENT_battle_end, &e, sizeof e);
    EVENT_BATTLE_NotifyBattleEnd(ended);
}

/* wraps: ov010 SCRCMD_NETWORK_CreateWhiteOutEvent */
struct GameEvent *around_SCRCMD_NETWORK_CreateWhiteOutEvent(struct GameSystem *system)
{
    struct Event_whiteout e = {{0}};

    e.in_battle = 1;
    Fire(EVENT_whiteout, &e, sizeof e);
    return SCRCMD_NETWORK_CreateWhiteOutEvent(system);
}
