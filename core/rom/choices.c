/*
 * part: rules
 * uses: ov096
 * uses: ov223
 * What is chosen: battle.action, battle.item, battle.ai, battle.ai_replace and
 * battle.trainer_mon, as eidos's sdk/mod_event_battle.c, and move.known,
 * starter.choices and menu.build, as its mod_event_v6.c and mod_event_field.c.
 */
#include "rules.h"

struct BtlMessage;
struct Client {
    void *main, *side;
    struct BtlPokeParam *active;
};
struct Party;
struct PickList;

enum { FIGHT, SWITCH, RUN };
enum { NO_MEMBER = 6, NO_MOVE = 4 };

extern u8 BTL_POKEPARAM_GetPokeId(struct BtlPokeParam *poke);
extern int BTL_POKEPARAM_GetValue(struct BtlPokeParam *poke, int what);
extern u32 BTL_CALC_GetItemParam(u32 item, u32 what);
extern void BTLV_SCU_InitMessage(struct BtlMessage *message, int kind, int text);
extern void BTLV_SCU_AppendMessageArg(struct BtlMessage *message, u32 value);

/* A choice is made in the menus: the battle's own part has not seen it yet. */
static void Asks(struct MonRef *ref, const struct Client *client, struct BtlPokeParam *poke)
{
    if (battle.main != client->main) {
        battle.steps = 0; /* the first turn is not worked out yet */
    }
    battle.main = client->main;
    battle.side = client->side;
    if (poke != 0) {
        NameInBattle(ref, poke);
    }
}

extern int BTL_CLIENT_IsMoveSelectionBlocked(struct Client *client, struct BtlPokeParam *poke, u32 move, struct BtlMessage *why);

/* The game also asks about every move, without a message, to grey it out. */
/* wraps: ov093 BTL_CLIENT_IsMoveSelectionBlocked */
int around_BTL_CLIENT_IsMoveSelectionBlocked(struct Client *client, struct BtlPokeParam *poke, u32 move, struct BtlMessage *why)
{
    enum { TWO_VALUES = 2, CANNOT_USE = 0x23B };

    if (why != 0 && Wants(EVENT_battle_action)) {
        struct Event_battle_action e = {{0}};

        Asks(&e.mon, client, poke);
        e.side = e.mon.side;
        e.action = FIGHT;
        e.move = move;
        if (Fire(EVENT_battle_action, &e, sizeof e)) {
            BTLV_SCU_InitMessage(why, TWO_VALUES, CANNOT_USE);
            BTLV_SCU_AppendMessageArg(why, BTL_POKEPARAM_GetPokeId(poke));
            BTLV_SCU_AppendMessageArg(why, move);
            return 1;
        }
    }
    return BTL_CLIENT_IsMoveSelectionBlocked(client, poke, move, why);
}

extern u32 BTL_CLIENT_GetEscapeBlockerForSide(struct Client *client, u8 *who, u16 *ability);

/* wraps: ov093 BTL_CLIENT_GetEscapeBlockerForSide */
u32 around_BTL_CLIENT_GetEscapeBlockerForSide(struct Client *client, u8 *who, u16 *ability)
{
    enum { FREE = 4, NOBODY = 0x1F };

    if (Wants(EVENT_battle_action)) {
        struct Event_battle_action e = {{0}};

        Asks(&e.mon, client, client->active);
        e.side = e.mon.side;
        e.action = RUN;
        if (Fire(EVENT_battle_action, &e, sizeof e)) {
            *who = NOBODY;
            *ability = 0;
            return FREE;
        }
    }
    return BTL_CLIENT_GetEscapeBlockerForSide(client, who, ability);
}

extern int BTL_PICK_GetLast(struct PickList *list);

/* call: ov093 BTL_CLIENT_StepSelectSwitchTarget BTL_PICK_GetLast 1 */
int new_SwitchChosen(struct PickList *list)
{
    int member = BTL_PICK_GetLast(list);
    struct Event_battle_action e = {{0}};

    e.action = SWITCH;
    e.switch_to = member;
    return Fire(EVENT_battle_action, &e, sizeof e) ? NO_MEMBER : member;
}

struct Core {
    void *context;
    struct Client *client;
};

extern u16 BTLV_CORE_GetSelectedItem(struct Core *core);

/* call: ov093 BTL_CLIENT_StepSelectItem BTLV_CORE_GetSelectedItem 1 */
u32 new_ItemChosen(struct Core *core)
{
    enum { POCKET = 15, BALLS = 4, REVIVES = 26, REVIVES_FULL };
    u32 item = BTLV_CORE_GetSelectedItem(core);

    if (Wants(EVENT_battle_item)) {
        struct Event_battle_item e = {{0}};

        e.item = item;
        if (item != 0) {
            e.ball = BTL_CALC_GetItemParam(item, POCKET) == BALLS;
            e.revive = BTL_CALC_GetItemParam(item, REVIVES) != 0 || BTL_CALC_GetItemParam(item, REVIVES_FULL) != 0;
        }
        Asks(&e.mon, core->client, core->client->active);
        if (Fire(EVENT_battle_item, &e, sizeof e)) {
            return 0;
        }
    }
    return item;
}

/* What a trainer does. */
enum { AI_ITEM, AI_SWITCH, AI_MOVE };

extern int BTL_CLIENT_ChooseAiSwitchTarget(struct Client *client, struct BtlPokeParam *poke, u32 order, u8 *member);
extern u32 BTL_CLIENT_TakeTrainerItemToUse(struct Client *client, struct BtlPokeParam *poke, void *party);
extern void BTL_CLIENT_SortMonsByMovePower(struct Client *client, u8 *order, u32 count, struct BtlPokeParam *foe);

/* wraps: ov093 BTL_CLIENT_ChooseAiSwitchTarget */
int around_BTL_CLIENT_ChooseAiSwitchTarget(struct Client *client, struct BtlPokeParam *poke, u32 order, u8 *member)
{
    int switches = BTL_CLIENT_ChooseAiSwitchTarget(client, poke, order, member);

    if (Wants(EVENT_battle_ai)) {
        struct Event_battle_ai e = {{0}};
        u32 to = switches ? *member : NO_MEMBER;

        e.stage = AI_SWITCH;
        e.move = NO_MOVE;
        e.switch_to = to;
        Asks(&e.mon, client, poke);
        Fire(EVENT_battle_ai, &e, sizeof e);
        if (e.switch_to >= NO_MEMBER) {
            return 0;
        }
        if (e.switch_to != to && e.switch_to != e.mon.slot && StateRead(STATE_hp, MON(MON_BATTLE, e.mon.side, e.mon.box, e.switch_to), 1) > 0) {
            *member = e.switch_to;
            return 1;
        }
    }
    return switches;
}

/* wraps: ov093 BTL_CLIENT_TakeTrainerItemToUse */
u32 around_BTL_CLIENT_TakeTrainerItemToUse(struct Client *client, struct BtlPokeParam *poke, void *party)
{
    struct Event_battle_ai e = {{0}};

    e.item = BTL_CLIENT_TakeTrainerItemToUse(client, poke, party);
    e.stage = AI_ITEM;
    e.switch_to = NO_MEMBER;
    e.move = NO_MOVE;
    Asks(&e.mon, client, poke);
    Fire(EVENT_battle_ai, &e, sizeof e);
    return e.item;
}

struct Mind {
    u8 spare00[4];
    s32 scores[4];
    u8 spare14[0x32];
    u8 move, target; /* 0x46 */
    u8 spare48[0x68];
    void *main; /* 0xB0 */
    void *flow, *side;
    struct BtlPokeParam *self, *foe; /* 0xBC */
};
CHECK(mind_foe, __builtin_offsetof(struct Mind, foe) == 0xC0);

extern u8 TR_AI_GetChosenMove(void *vm);
extern struct Mind *VM_GetContext(void *vm);

/* The client asks for the target right after, from the same place. */
/* wraps: ov093 TR_AI_GetChosenMove */
u32 around_TR_AI_GetChosenMove(void *vm)
{
    struct Mind *mind = VM_GetContext(vm);
    u32 move = TR_AI_GetChosenMove(vm), i;

    if (Wants(EVENT_battle_ai)) {
        struct Event_battle_ai e = {{0}};
        const struct Client client = {mind->main, mind->side, 0};

        e.stage = AI_MOVE;
        e.switch_to = NO_MEMBER;
        e.move = move;
        e.target_pos = mind->target;
        for (i = 0; i < 4; i++) {
            e.scores[i] = mind->scores[i];
        }
        Asks(&e.mon, &client, mind->self);
        Asks(&e.target, &client, mind->foe);
        Fire(EVENT_battle_ai, &e, sizeof e);
        if (e.move <= NO_MOVE) {
            mind->move = move = e.move;
            if (e.target_pos < NO_MEMBER) {
                mind->target = e.target_pos;
            }
        }
    }
    return move;
}

/* The order must be the same members in another one. */
static int SameMembers(const u8 *a, const u8 *b, u32 count)
{
    u32 i, in = 0, out = 0;

    for (i = 0; i < count; i++) {
        if (b[i] >= NO_MEMBER || in >> b[i] & 1) {
            return 0;
        }
        in |= 1u << b[i];
        out |= 1u << a[i];
    }
    return in == out;
}

/* call: ov093 BTL_CLIENT_ChooseReplacementsAuto BTL_CLIENT_SortMonsByMovePower 1 */
void new_ReplacementOrder(struct Client *client, u8 *order, u32 count, struct BtlPokeParam *foe)
{
    BTL_CLIENT_SortMonsByMovePower(client, order, count, foe);
    if (count <= NO_MEMBER && Wants(EVENT_battle_ai_replace)) {
        struct Event_battle_ai_replace e = {{0}};
        u32 i;

        e.count = count;
        for (i = 0; i < NO_MEMBER; i++) {
            e.order[i] = i < count ? order[i] : NO_MEMBER;
        }
        Asks(&e.foe, client, foe);
        Fire(EVENT_battle_ai_replace, &e, sizeof e);
        for (i = 0; SameMembers(order, e.order, count) && i < count; i++) {
            order[i] = e.order[i];
        }
    }
}

/* battle.trainer_mon, from battles.c */
enum { SPECIES = 5, ITEM = 6, ABILITY = 10, MOVES = 0x36, EGG = 0x4C, FORM = 0x6F, LEVEL = 0x9E };

extern u32 POKEPARTY_GetCount(const struct Party *party);
extern struct PokemonParam *POKEPARTY_GetMember(struct Party *party, u32 slot);
extern u32 POKEPARTY_RemoveMember(struct Party *party, s32 slot);
extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 more);
extern void POKE_TOOL_SetPartyValue(struct PokemonParam *mon, u32 field, u32 value);
extern void POKE_TOOL_SetLevelAndRecalc(struct PokemonParam *mon, u32 level);
extern void POKE_TOOL_SetMoveSlot(struct PokemonParam *mon, u32 move, u32 slot);

void TrainerTeam(struct Party *party, u32 trainer)
{
    u32 i, k;

    if (party == 0 || !Wants(EVENT_battle_trainer_mon)) {
        return;
    }
    for (i = 0; i < POKEPARTY_GetCount(party); i++) {
        struct PokemonParam *mon = POKEPARTY_GetMember(party, i);
        struct Event_battle_trainer_mon e = {{0}}, was;
        u16 *moves[4] = {&e.move1, &e.move2, &e.move3, &e.move4};
        const u16 *had[4] = {&was.move1, &was.move2, &was.move3, &was.move4};

        e.trainer_id = trainer;
        e.index = i;
        e.level = POKE_TOOL_GetPartyValue(mon, LEVEL, 0);
        e.species = POKE_TOOL_GetPartyValue(mon, SPECIES, 0);
        e.item = POKE_TOOL_GetPartyValue(mon, ITEM, 0);
        e.ability = POKE_TOOL_GetPartyValue(mon, ABILITY, 0);
        e.form = POKE_TOOL_GetPartyValue(mon, FORM, 0);
        for (k = 0; k < 4; k++) {
            *moves[k] = POKE_TOOL_GetPartyValue(mon, MOVES + k, 0);
        }
        was = e;
        /* A trainer keeps the last one. */
        if (Fire(EVENT_battle_trainer_mon, &e, sizeof e) && POKEPARTY_GetCount(party) > 1) {
            POKEPARTY_RemoveMember(party, i--);
            continue;
        }
        e.species = e.species == 0 ? was.species : e.species;
        e.level = e.level == 0 ? was.level : e.level;
        if (e.species != was.species) {
            POKE_TOOL_SetPartyValue(mon, SPECIES, e.species);
        }
        if (e.species != was.species || e.form != was.form) {
            POKE_TOOL_SetPartyValue(mon, FORM, e.form);
        }
        if (e.ability != 0 && e.ability != was.ability) {
            POKE_TOOL_SetPartyValue(mon, ABILITY, e.ability);
        }
        if (e.item != was.item) {
            POKE_TOOL_SetPartyValue(mon, ITEM, e.item);
        }
        for (k = 0; k < 4; k++) {
            if (*moves[k] != *had[k]) {
                POKE_TOOL_SetMoveSlot(mon, *moves[k], k);
            }
        }
        if (e.species != was.species || e.form != was.form || e.level != was.level) {
            POKE_TOOL_SetLevelAndRecalc(mon, e.level);
        }
    }
}

/* move.known: who can Cut, Surf and so on. */
enum { FRONT_TILE, IN_SCRIPT, PARTY = 0x1A, NOBODY_KNOWS = 6 };

extern int FIELD_EVENT_CHECK_FindPartyMemberWithMove(void *game, u32 move);
extern int SCRCMD_PROC_CheckMonKnowsMove(struct PokemonParam *mon, int move);

int KnowsMove(struct PokemonParam *mon, u32 slot, u32 move, u32 site)
{
    struct Event_move_known e = {{0}};

    if (POKE_TOOL_GetPartyValue(mon, EGG, 0) != 0) {
        return 0;
    }
    e.slot = slot;
    e.site = site;
    e.species = POKE_TOOL_GetPartyValue(mon, SPECIES, 0);
    e.move = move;
    e.known = SCRCMD_PROC_CheckMonKnowsMove(mon, move) == 1;
    Fire(EVENT_move_known, &e, sizeof e);
    return e.known != 0;
}

/* wraps: ov021 FIELD_EVENT_CHECK_FindPartyMemberWithMove */
int around_FIELD_EVENT_CHECK_FindPartyMemberWithMove(void *game, u32 move)
{
    struct Party *party = SaveBlock(PARTY);
    u32 i;

    if (!Wants(EVENT_move_known)) {
        return FIELD_EVENT_CHECK_FindPartyMemberWithMove(game, move);
    }
    for (i = 0; i < POKEPARTY_GetCount(party); i++) {
        if (KnowsMove(POKEPARTY_GetMember(party, i), i, move, FRONT_TILE)) {
            return i;
        }
    }
    return NOBODY_KNOWS;
}

/* wraps: ov010 SCRCMD_PROC_CheckMonKnowsMove */
int around_SCRCMD_PROC_CheckMonKnowsMove(struct PokemonParam *mon, int move)
{
    struct MonRef ref = {0, MON_PARTY, 0, 0, 0xFF};

    NameInParty(&ref, mon);
    return KnowsMove(mon, ref.slot, move, IN_SCRIPT);
}

extern u16 sPselIds[3];
extern void PSEL_CreateUnits(void *work);

/* The overlay is loaded again for each visit, with the game's three. */
/* leaves: starter_choices pad */
/* wraps: ov223 PSEL_CreateUnits */
void around_PSEL_CreateUnits(void *work)
{
    struct Event_starter_choices e = {{0}};
    u32 i;

    for (i = 0; i < 3; i++) {
        e.species[i] = sPselIds[i];
    }
    Fire(EVENT_starter_choices, &e, sizeof e);
    for (i = 0; i < 3; i++) {
        if (e.species[i] != 0) {
            sPselIds[i] = e.species[i];
        }
    }
    PSEL_CreateUnits(work);
}

struct Menu {
    u8 spare00[0x34];
    struct {
        int used;
        void *window;
        int button; /* 0x08 */
        u8 spare0C[0xC];
        struct ClactActor *actor; /* 0x18 */
    } items[7];
};
CHECK(menu_items, sizeof(struct Menu) == 0x34 + 7 * 0x1C);

extern struct Menu *FIELD_MENU_Create(u32 heap, u32 sub, void *parent, void *map, int slides);
extern void CLACT_SetActorDrawEnable(struct ClactActor *actor, u32 shown);

/* wraps: ov021 FIELD_MENU_Create */
struct Menu *around_FIELD_MENU_Create(u32 heap, u32 sub, void *parent, void *map, int slides)
{
    enum { EMPTY = 7 };
    struct Menu *menu = FIELD_MENU_Create(heap, sub, parent, map, slides);
    struct Event_menu_build e = {{0}};
    u32 i;

    for (i = 0; i < 7; i++) {
        e.entries |= (menu->items[i].used != 0 && menu->items[i].button != EMPTY) << i;
    }
    Fire(EVENT_menu_build, &e, sizeof e);
    for (i = 0; i < 7; i++) {
        if (!(e.entries >> i & 1)) {
            menu->items[i].button = EMPTY;
            if (menu->items[i].actor != 0) {
                CLACT_SetActorDrawEnable(menu->items[i].actor, 0);
            }
        }
    }
    return menu;
}
