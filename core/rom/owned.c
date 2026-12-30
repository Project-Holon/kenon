/*
 * part: rules
 * uses: ov207
 * What happens to the player's Pokemon: mon.receive, mon.nickname, mon.release,
 * mon.helditem, mon.form, move.learn, egg.hatch, party.swap, box.deposit,
 * box.withdraw and trade.ingame, as eidos's sdk/mod_event_mon.c.
 */
#include "rules.h"

struct BoxPokemon;
struct FieldMap;
struct GameData;
struct GameEvent;
struct GameSystem;
struct Party;

enum { FRIENDSHIP = 9, BAD_EGG = 3, SPECIES = 5, ITEM = 6, MOVES = 0x36, EGG = 0x4C, FORM = 0x6F, LEVEL = 0x9E };
enum { PARTY = 0x1A, FULL = 0xFF };

extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 more);
extern u32 POKE_TOOL_GetBoxValue(struct BoxPokemon *mon, u32 field, u32 more);
extern u32 POKE_TOOL_IsShiny(struct PokemonParam *mon);
extern u32 POKEPARTY_GetCount(const struct Party *party);
extern struct PokemonParam *POKEPARTY_GetMember(struct Party *party, u32 slot);

/* mon.receive */
enum { CAUGHT, GIFT, STOOD, EGG_GIVEN, TRADED };

static void Received(struct PokemonParam *mon, u32 slot, u32 source)
{
    struct Event_mon_receive e = {{0}};

    if (!Wants(EVENT_mon_receive)) {
        return;
    }
    e.mon.place = MON_PARTY;
    e.mon.slot = slot;
    e.source = source;
    e.species = source == TRADED ? 0 : POKE_TOOL_GetPartyValue(mon, SPECIES, 0);
    e.level = POKE_TOOL_GetPartyValue(mon, LEVEL, 0);
    e.shiny = POKE_TOOL_IsShiny(mon) != 0;
    e.zone = StateRead(STATE_zone, 0, 0);
    Fire(EVENT_mon_receive, &e, sizeof e);
}

static u32 Size(void)
{
    return POKEPARTY_GetCount(SaveBlock(PARTY));
}

/* The party's last one, when there is one more than before. */
static void Joined(u32 before, u32 source)
{
    if (Size() > before) {
        Received(POKEPARTY_GetMember(SaveBlock(PARTY), Size() - 1), Size() - 1, source);
    }
}

struct Spec {
    u16 heap, spare;
    int species, form, level;
};

extern int SCRCMD_PROC_AddMonToParty(void *game, struct Spec *spec);
extern int SCRCMD_PROC_AddMonToBox(void *game, struct Spec *spec);
extern int SCRCMD_PROC_AddEggToParty(struct ScriptVm *vm, struct ScrcmdWork *work);
extern void SCRCMD_POKEMON_FLD_ReceiveGiftMon(struct ScrcmdWork *work, struct GameData *game, void *card);
extern void SODATEYA_ReceiveEgg(void *work, struct Party *party);

/* wraps: all SCRCMD_PROC_AddMonToParty */
int around_SCRCMD_PROC_AddMonToParty(void *game, struct Spec *spec)
{
    u32 before = Size();
    int done = SCRCMD_PROC_AddMonToParty(game, spec);

    Joined(before, GIFT);
    return done;
}

/* wraps: all SCRCMD_PROC_AddMonToBox */
int around_SCRCMD_PROC_AddMonToBox(void *game, struct Spec *spec)
{
    int done = SCRCMD_PROC_AddMonToBox(game, spec);

    if (done) {
        struct Event_mon_receive e = {{0}};

        e.mon.place = MON_BOX;
        e.source = GIFT;
        e.to_box = 1;
        e.species = spec->species;
        e.level = spec->level;
        e.zone = StateRead(STATE_zone, 0, 0);
        Fire(EVENT_mon_receive, &e, sizeof e);
    }
    return done;
}

/* wraps: all SCRCMD_PROC_AddEggToParty */
int around_SCRCMD_PROC_AddEggToParty(struct ScriptVm *vm, struct ScrcmdWork *work)
{
    u32 before = Size();
    int done = SCRCMD_PROC_AddEggToParty(vm, work);

    Joined(before, EGG_GIVEN);
    return done;
}

/* wraps: all SCRCMD_POKEMON_FLD_ReceiveGiftMon */
void around_SCRCMD_POKEMON_FLD_ReceiveGiftMon(struct ScrcmdWork *work, struct GameData *game, void *card)
{
    u32 before = Size();

    SCRCMD_POKEMON_FLD_ReceiveGiftMon(work, game, card);
    Joined(before, GIFT);
}

/* wraps: all SODATEYA_ReceiveEgg */
void around_SODATEYA_ReceiveEgg(void *work, struct Party *party)
{
    u32 before = Size();

    SODATEYA_ReceiveEgg(work, party);
    Joined(before, EGG_GIVEN);
}

struct Return {
    u8 spare00[8];
    struct PokemonParam *caught; /* 0x08 */
    u8 spare0C[0x20];
    void *boxed; /* 0x2C: the text for a full party */
    u32 box;
};
CHECK(return_box, __builtin_offsetof(struct Return, box) == 0x30);

extern int EVENT_BATTLE_RETURN_Main(void *proc, u32 *step, void *args, struct Return *work);

/* The step that puts a caught one away is the fourth. */
/* wraps: all EVENT_BATTLE_RETURN_Main */
int around_EVENT_BATTLE_RETURN_Main(void *proc, u32 *step, void *args, struct Return *work)
{
    enum { STORES = 3 };
    u32 before = *step;
    int done = EVENT_BATTLE_RETURN_Main(proc, step, args, work);

    if (before == STORES && *step != STORES && work->caught != 0) {
        if (work->boxed == 0) {
            Received(work->caught, Size() - 1, CAUGHT);
        } else if (Wants(EVENT_mon_receive)) {
            struct Event_mon_receive e = {{0}};

            e.mon.place = MON_BOX;
            e.mon.box = work->box;
            e.source = CAUGHT;
            e.to_box = 1;
            e.species = POKE_TOOL_GetPartyValue(work->caught, SPECIES, 0);
            e.level = POKE_TOOL_GetPartyValue(work->caught, LEVEL, 0);
            e.shiny = POKE_TOOL_IsShiny(work->caught) != 0;
            e.zone = StateRead(STATE_zone, 0, 0);
            Fire(EVENT_mon_receive, &e, sizeof e);
        }
    }
    return done;
}

extern struct GameEvent *FLD_TRADE_CreateEvent(struct GameSystem *system, u32 trade, u32 slot);

/* The event is made while the one to give is still there. */
/* wraps: all FLD_TRADE_CreateEvent */
struct GameEvent *around_FLD_TRADE_CreateEvent(struct GameSystem *system, u32 trade, u32 slot)
{
    struct GameEvent *event = FLD_TRADE_CreateEvent(system, trade, slot);

    if (slot < Size()) {
        Received(POKEPARTY_GetMember(SaveBlock(PARTY), slot), slot, TRADED);
    }
    return event;
}

/* mon.nickname */
extern struct GameEvent *EVENT_NAMEIN_Create(struct GameSystem *system, void *map, void *parent, u32 mode, u16 *result);
extern void *ZUKAN_NICKNAME_Create(u32 heap, struct PokemonParam *mon, void *b, void *c, u32 d, void *e, void *f, void *g, void *h);

/* reads: mon_nickname force */
/* wraps: all EVENT_NAMEIN_Create */
struct GameEvent *around_EVENT_NAMEIN_Create(struct GameSystem *system, void *map, void *parent, u32 mode, u16 *result)
{
    struct Event_mon_nickname e = {{0}};

    Fire(EVENT_mon_nickname, &e, sizeof e);
    return EVENT_NAMEIN_Create(system, map, parent, mode, result);
}

/* wraps: all ZUKAN_NICKNAME_Create */
void *around_ZUKAN_NICKNAME_Create(u32 heap, struct PokemonParam *mon, void *b, void *c, u32 d, void *e, void *f, void *g, void *h)
{
    struct Event_mon_nickname event = {{0}};

    Fire(EVENT_mon_nickname, &event, sizeof event);
    return ZUKAN_NICKNAME_Create(heap, mon, b, c, d, e, f, g, h);
}

/* move.learn */
enum { BY_LEVEL, BY_MACHINE, BY_TUTOR, REMEMBERED };

struct LevelMove {
    u16 move, level;
};
#define LEVEL_MOVES 26

extern void POKE_PERSONAL_LoadLevelUpMoves(u32 species, int form, struct LevelMove *out);
extern u32 POKE_TOOL_LearnLevelUpMove(struct PokemonParam *mon, u32 *row, u32 heap);
extern void SODATEYA_LearnMove(struct PokemonParam *mon, u32 move);

static u32 FreeSlot(struct PokemonParam *mon)
{
    u32 i;

    for (i = 0; i < 4; i++) {
        if (POKE_TOOL_GetPartyValue(mon, MOVES + i, 0) == 0) {
            return i;
        }
    }
    return FULL;
}

/* 1 when it does not learn it. */
static int Learns(struct PokemonParam *mon, u32 move, u32 source, u32 slot)
{
    struct Event_move_learn e = {{0}};

    if (!Wants(EVENT_move_learn)) {
        return 0;
    }
    NameInParty(&e.mon, mon);
    e.move = move;
    e.source = source;
    e.slot = slot;
    e.replaced = slot < 4 ? POKE_TOOL_GetPartyValue(mon, MOVES + slot, 0) : 0;
    return Fire(EVENT_move_learn, &e, sizeof e);
}

/* The row of the next move of its level. */
static u32 NextMove(struct PokemonParam *mon, u32 row, u32 *move)
{
    struct LevelMove moves[LEVEL_MOVES];
    u32 level = POKE_TOOL_GetPartyValue(mon, LEVEL, 0);

    POKE_PERSONAL_LoadLevelUpMoves(POKE_TOOL_GetPartyValue(mon, SPECIES, 0), POKE_TOOL_GetPartyValue(mon, FORM, 0), moves);
    for (; row < LEVEL_MOVES && moves[row].move != 0xFFFF; row++) {
        if (moves[row].level == level) {
            *move = moves[row].move;
            return row;
        }
    }
    return FULL;
}

/* A refused one is passed over, as one it already knows. */
/* wraps: all POKE_TOOL_LearnLevelUpMove */
u32 around_POKE_TOOL_LearnLevelUpMove(struct PokemonParam *mon, u32 *row, u32 heap)
{
    enum { KNOWN = 0xFFFE };

    if (Wants(EVENT_move_learn)) {
        u32 move, at = NextMove(mon, *row, &move);

        if (at != FULL && Learns(mon, move, BY_LEVEL, FreeSlot(mon))) {
            *row = at + 1;
            return KNOWN;
        }
    }
    return POKE_TOOL_LearnLevelUpMove(mon, row, heap);
}

/* wraps: all SODATEYA_LearnMove */
void around_SODATEYA_LearnMove(struct PokemonParam *mon, u32 move)
{
    if (!Learns(mon, move, BY_LEVEL, FreeSlot(mon))) {
        SODATEYA_LearnMove(mon, move);
    }
}

struct ScreenArg {
    struct Party *party;
    u8 spare04[0x30];
    int mode; /* 0x34 */
    u8 spare38[0xC];
    u16 item, move; /* 0x44 */
};
struct PartyScreen {
    u8 spare000[0x280];
    struct ScreenArg *arg;
};
CHECK(screen_item, __builtin_offsetof(struct ScreenArg, item) == 0x44);
#define TEACH 6
#define NO_MACHINE 0xFF

extern u32 FILE_UTIL_GetId(u32 item);
extern u32 POKELIST_TryLearnMove(struct PartyScreen *work, struct PokemonParam *mon);
extern void POKELIST_ReplaceMoveSlot(struct PartyScreen *work, struct PokemonParam *mon, u32 slot);
extern void POKELIST_SetHeldItem(struct PartyScreen *work, struct PokemonParam *mon, u32 item);

static u32 Teacher(const struct ScreenArg *arg)
{
    return arg->mode == TEACH && arg->item != 0 && FILE_UTIL_GetId(arg->item) != NO_MACHINE ? BY_MACHINE : BY_LEVEL;
}

/* wraps: ov091 POKELIST_TryLearnMove */
u32 around_POKELIST_TryLearnMove(struct PartyScreen *work, struct PokemonParam *mon)
{
    Learns(mon, work->arg->move, Teacher(work->arg), FreeSlot(mon));
    return POKELIST_TryLearnMove(work, mon);
}

/* wraps: ov091 POKELIST_ReplaceMoveSlot */
void around_POKELIST_ReplaceMoveSlot(struct PartyScreen *work, struct PokemonParam *mon, u32 slot)
{
    Learns(mon, work->arg->move, Teacher(work->arg), slot < 4 ? slot : FULL);
    POKELIST_ReplaceMoveSlot(work, mon, slot);
}

struct Summary {
    struct {
        struct PokemonParam *mon;
        u8 spare04[0xC];
        const u16 *moves; /* 0x10 */
        u16 at, first;
        u8 spare18[3];
        u8 slot; /* 0x1B */
    } *arg;
};

extern int POKE_SUMMARY_MAIN_ApplyMove(struct Summary *work);

/* wraps: ov173 POKE_SUMMARY_MAIN_ApplyMove */
int around_POKE_SUMMARY_MAIN_ApplyMove(struct Summary *work)
{
    if (work->arg != 0 && work->arg->mon != 0 && work->arg->moves != 0) {
        Learns(work->arg->mon, work->arg->moves[work->arg->first + work->arg->at], REMEMBERED, work->arg->slot < 4 ? work->arg->slot : FULL);
    }
    return POKE_SUMMARY_MAIN_ApplyMove(work);
}

extern int SCRCMD_PROC_SetMonMove(struct ScriptVm *vm, struct ScrcmdWork *work);

/* A refused one still reads what follows the command. */
/* wraps: all SCRCMD_PROC_SetMonMove */
int around_SCRCMD_PROC_SetMonMove(struct ScriptVm *vm, struct ScrcmdWork *work)
{
    const u8 *from = vm->at;
    u32 member = SCRIPT_WORK_ReadWorkValue(vm, work), slot = SCRIPT_WORK_ReadWorkValue(vm, work), move = SCRIPT_WORK_ReadWorkValue(vm, work);

    if (member < Size() && Learns(POKEPARTY_GetMember(SaveBlock(PARTY), member), move, BY_LEVEL, slot > 4 ? 3 : slot < 4 ? slot : FULL)) {
        return 0;
    }
    vm->at = from;
    return SCRCMD_PROC_SetMonMove(vm, work);
}

/* wraps: ov091 POKELIST_SetHeldItem */
void around_POKELIST_SetHeldItem(struct PartyScreen *work, struct PokemonParam *mon, u32 item)
{
    struct Event_mon_helditem e = {{0}};

    NameInParty(&e.mon, mon);
    e.item = item;
    e.previous = POKE_TOOL_GetPartyValue(mon, ITEM, 0);
    Fire(EVENT_mon_helditem, &e, sizeof e);
    POKELIST_SetHeldItem(work, mon, item);
}

extern u32 SCRCMD_POKEMON_FLD_StartEggHatch(struct ScriptVm *vm, struct ScrcmdWork *work);

/* wraps: all SCRCMD_POKEMON_FLD_StartEggHatch */
u32 around_SCRCMD_POKEMON_FLD_StartEggHatch(struct ScriptVm *vm, struct ScrcmdWork *work)
{
    u32 i;

    for (i = 0; i < Size() && Wants(EVENT_egg_hatch); i++) {
        struct PokemonParam *mon = POKEPARTY_GetMember(SaveBlock(PARTY), i);

        if (POKE_TOOL_GetPartyValue(mon, EGG, 0) != 0 && POKE_TOOL_GetPartyValue(mon, BAD_EGG, 0) == 0 && POKE_TOOL_GetPartyValue(mon, FRIENDSHIP, 0) == 0) {
            struct Event_egg_hatch e = {{0}};

            e.mon.place = MON_PARTY;
            e.mon.slot = i;
            e.species = POKE_TOOL_GetPartyValue(mon, SPECIES, 0);
            Fire(EVENT_egg_hatch, &e, sizeof e);
            break;
        }
    }
    return SCRCMD_POKEMON_FLD_StartEggHatch(vm, work);
}

extern u32 SCRCMD_POKEMON_FLD_StartTradeEvent(struct ScriptVm *vm, struct ScrcmdWork *work);

/* wraps: all SCRCMD_POKEMON_FLD_StartTradeEvent */
u32 around_SCRCMD_POKEMON_FLD_StartTradeEvent(struct ScriptVm *vm, struct ScrcmdWork *work)
{
    const u8 *from = vm->at;
    struct Event_trade_ingame e = {{0}};

    e.trade_id = SCRIPT_WORK_ReadWorkValue(vm, work);
    e.given.place = MON_PARTY;
    e.given.slot = SCRIPT_WORK_ReadWorkValue(vm, work);
    if (Fire(EVENT_trade_ingame, &e, sizeof e)) {
        return 1;
    }
    vm->at = from;
    return SCRCMD_POKEMON_FLD_StartTradeEvent(vm, work);
}

/* mon.form outside a battle. The one in a battle is in fight.c. */
extern u32 POKE_TOOL_ChangeForm(struct PokemonParam *mon, u32 form);

/* wraps: all POKE_TOOL_ChangeForm */
u32 around_POKE_TOOL_ChangeForm(struct PokemonParam *mon, u32 form)
{
    u32 from = POKE_TOOL_GetPartyValue(mon, FORM, 0);

    if (from != form && Wants(EVENT_mon_form)) {
        struct Event_mon_form e = {{0}};

        NameInParty(&e.mon, mon);
        e.species = POKE_TOOL_GetPartyValue(mon, SPECIES, 0);
        e.from = from;
        e.to = form;
        if (Fire(EVENT_mon_form, &e, sizeof e)) {
            return 0;
        }
        form = e.to;
    }
    return POKE_TOOL_ChangeForm(mon, form);
}

/* The PC. A move into a box empties a slot and shifts the party: only what the
 * player does counts. */
struct BoxMove {
    u8 spare00[0xAC];
    u32 from, to; /* a box's slot, a party's from 0x1E, a box of the list from 0x24 */
};

struct BoxTask {
    struct {
        struct GameData *game;
        void *save;
        struct Party *party;
    } *arg;
    u8 spare04[0x10];
    u8 shown; /* 0x14: the box on the screen */
    u8 spare15[2];
    u8 box; /* 0x17: the one it was picked up in, or the party slot */
    u8 spare18[0x14];
    struct {
        u8 spare00[0x60];
        struct BoxMove *move;
    } *work; /* 0x2C */
};
CHECK(box_task, sizeof(struct BoxTask) == 0x30);
enum { IN_PARTY = 0x1E, IN_LIST = 0x24 };

extern void BOX2_MAIN_UpdateBoxSlots(struct BoxTask *task);
extern void BOX2_MAIN_ClearSlot(struct BoxTask *task, int box, u32 slot);
extern struct BoxPokemon *BOX_SAVEDATA_GetPokemon(void *save, u32 box, u32 slot);
extern u32 POKEPARTY_SwapMembers(struct Party *party, u32 a, u32 b, u32 heap);

static u8 moving;

/* wraps: ov170 BOX2_MAIN_UpdateBoxSlots */
void around_BOX2_MAIN_UpdateBoxSlots(struct BoxTask *task)
{
    const struct BoxMove *m = task->work->move;
    u32 from = m->from, to = m->to, refused = 0;

    if (from < IN_PARTY && to >= IN_PARTY && to < IN_LIST) {
        struct Event_box_withdraw e = {{0}};

        e.mon.place = MON_BOX;
        e.mon.box = e.box = task->box;
        e.mon.slot = e.slot = from;
        refused = Fire(EVENT_box_withdraw, &e, sizeof e);
    } else if (from >= IN_PARTY && from < IN_LIST && (to < IN_PARTY || to >= IN_LIST)) {
        struct Event_box_deposit e = {{0}};

        e.mon.place = MON_PARTY;
        e.mon.slot = from - IN_PARTY;
        e.box = to < IN_PARTY ? task->shown : to - IN_LIST;
        e.slot = to < IN_PARTY ? to : 0;
        refused = Fire(EVENT_box_deposit, &e, sizeof e);
    }
    if (!refused) {
        moving = 1;
        BOX2_MAIN_UpdateBoxSlots(task);
        moving = 0;
    }
}

/* wraps: ov170 BOX2_MAIN_ClearSlot */
void around_BOX2_MAIN_ClearSlot(struct BoxTask *task, int box, u32 slot)
{
    if (!moving && Wants(EVENT_mon_release)) {
        struct Event_mon_release e = {{0}};

        if (slot < IN_PARTY) {
            struct BoxPokemon *mon = BOX_SAVEDATA_GetPokemon(task->arg->save, box, slot);

            e.mon.place = MON_BOX;
            e.mon.box = box;
            e.mon.slot = slot;
            e.species = mon != 0 ? POKE_TOOL_GetBoxValue(mon, SPECIES, 0) : 0;
        } else {
            e.mon.place = MON_PARTY;
            e.mon.slot = slot - IN_PARTY;
            e.species = POKE_TOOL_GetPartyValue(POKEPARTY_GetMember(task->arg->party, slot - IN_PARTY), SPECIES, 0);
        }
        if (Fire(EVENT_mon_release, &e, sizeof e)) {
            return;
        }
    }
    BOX2_MAIN_ClearSlot(task, box, slot);
}

/* wraps: all POKEPARTY_SwapMembers */
u32 around_POKEPARTY_SwapMembers(struct Party *party, u32 a, u32 b, u32 heap)
{
    struct Event_party_swap e = {{0}};

    e.slot_a = a;
    e.slot_b = b;
    if (!moving && Fire(EVENT_party_swap, &e, sizeof e)) {
        return 0;
    }
    return POKEPARTY_SwapMembers(party, a, b, heap);
}
