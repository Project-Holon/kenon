/*
 * part: rules
 * battle.turn, battle.faint, catch.attempt, catch.result, and what heals in a
 * battle, as eidos's sdk/mod_event_battle.c.
 */
#include "rules.h"

struct BtlPokeParam;
struct BtlSide;

struct Flow {
    void *server, *main;
    struct BtlSide *side;
    void *commands;
    u32 turn;
};

extern int BTL_SERVER_FLOW_ProcFaintedPoke(struct Flow *flow, struct BtlPokeParam *poke);
extern int BTL_SERVER_FLOW_TryThrowBall(struct Flow *flow, struct BtlPokeParam *thrower, u16 ball);
extern int BTL_SERVER_FLOW_GetBallCatchRate(struct Flow *flow, struct BtlPokeParam *thrower, struct BtlPokeParam *target, int ball);
extern int BTL_SERVER_FLOW_ItemEffectRevive(struct Flow *flow, struct BtlPokeParam *poke, u16 item);
extern int BTL_SERVER_FLOW_StartTurn(struct Flow *flow, void *actions);
extern int BTL_SERVER_FLOW_GetEffectiveWeather(struct Flow *flow);
extern int BTL_SERVER_FLOW_CalcCaptureShakes(struct Flow *flow, struct BtlPokeParam *thrower, struct BtlPokeParam *target, u32 ball, u8 *shakes, u8 *critical);
extern void BTL_SERVER_FLOW_ApplyHpRecover(struct Flow *flow, struct BtlPokeParam *poke, int amount);
extern void BTL_SERVER_FLOW_CureSick(struct Flow *flow, struct BtlPokeParam *poke, int sick, void *before);
extern void BTL_SERVER_FLOW_RestoreMovePp(struct Flow *flow, struct BtlPokeParam *poke, int slot, int amount, int real);
extern void BTL_SERVER_CMD_Push(void *commands, u32 id, ...);
extern u8 BTL_MAIN_DecodeMessageCode(void *main, int code, u8 *out);
extern u8 BTL_MAIN_GetTrainerSlotOfPoke(void *main, struct BtlSide *side, u32 id);
extern int BTL_SIDE_FindPokeIndexInClient(struct BtlSide *side, int client, int id);
extern u8 BTL_MAIN_PokeIdToClientId(u32 id);
extern struct BtlPokeParam *BTL_SIDE_GetPokeAtPosThunk(struct BtlSide *side, u8 position);
extern u8 BTL_POKEPARAM_GetPokeId(struct BtlPokeParam *poke);
extern int BTL_POKEPARAM_IsFainted(struct BtlPokeParam *poke);
extern int BTL_POKEPARAM_GetValue(struct BtlPokeParam *poke, int what);
extern u16 BTL_POKEPARAM_GetSpecies(struct BtlPokeParam *poke);
extern void *BTL_POKEPARAM_GetMon(struct BtlPokeParam *poke);
extern u32 POKE_TOOL_IsShiny(void *mon);
extern u32 FILE_UTIL_GetItemParam(u32 item, u32 what, u32 heap);

enum { NOWHERE = 6, HP = 13, MAX_HP = 14, LEVEL = 15, FROM_BAG = 1, IN_A_BATTLE = 1 };

/* Its trainer (the box, which it has none of), and its place in that team as the
 * battle has it now. */
void NameInBattle(struct MonRef *ref, struct BtlPokeParam *poke)
{
    u32 id = BTL_POKEPARAM_GetPokeId(poke);

    ref->place = MON_BATTLE;
    ref->box = BTL_MAIN_PokeIdToClientId(id);
    ref->side = ref->box & 1;
    ref->slot = BTL_SIDE_FindPokeIndexInClient(battle.side, ref->box, id);
}

/* leaves: battle_faint cause cause_move cause_damage */
/* wraps: ov093 BTL_SERVER_FLOW_ProcFaintedPoke */
int around_BTL_SERVER_FLOW_ProcFaintedPoke(struct Flow *flow, struct BtlPokeParam *poke)
{
    int fainted = BTL_SERVER_FLOW_ProcFaintedPoke(flow, poke);

    if (fainted && Wants(EVENT_battle_faint)) {
        struct Event_battle_faint e = {{0}};

        IN_BATTLE(flow);
        NameInBattle(&e.mon, poke);
        e.side = e.mon.side;
        e.turn = flow->turn;
        Fire(EVENT_battle_faint, &e, sizeof e);
    }
    return fainted;
}

/* reads: catch_attempt rate */
/* wraps: ov093 BTL_SERVER_FLOW_TryThrowBall */
int around_BTL_SERVER_FLOW_TryThrowBall(struct Flow *flow, struct BtlPokeParam *thrower, u16 ball)
{
    if (Wants(EVENT_catch_attempt)) {
        struct Event_catch_attempt e = {{0}};
        struct BtlPokeParam *target = 0;
        u32 slot = BTL_MAIN_GetTrainerSlotOfPoke(flow->main, flow->side, BTL_POKEPARAM_GetPokeId(thrower));
        u8 places[8], at = NOWHERE;
        u32 count = BTL_MAIN_DecodeMessageCode(flow->main, NOWHERE << 8 | slot, places), i;

        for (i = 0; i < count && at == NOWHERE; i++) {
            target = BTL_SIDE_GetPokeAtPosThunk(flow->side, places[i]);
            if (target != 0 && !BTL_POKEPARAM_IsFainted(target)) {
                at = places[i];
            }
        }
        if (at != NOWHERE) {
            int rate = (int)((u32)BTL_SERVER_FLOW_GetBallCatchRate(flow, thrower, target, ball) * 100 >> 12);

            IN_BATTLE(flow);
            NameInBattle(&e.target, target);
            e.species = BTL_POKEPARAM_GetSpecies(target);
            e.level = BTL_POKEPARAM_GetValue(target, LEVEL);
            e.shiny = POKE_TOOL_IsShiny(BTL_POKEPARAM_GetMon(target)) != 0;
            e.ball = ball;
            e.rate = rate > 255 ? 255 : rate;
            e.static_ = battle.fixed;
            if (Fire(EVENT_catch_attempt, &e, sizeof e)) {
                BTL_SERVER_CMD_Push(flow->commands, 0x47, (u32)at, (u32)ball); /* it is knocked away */
                return 0;
            }
        }
    }
    return BTL_SERVER_FLOW_TryThrowBall(flow, thrower, ball);
}

/* reads: mon_revive hp
 * leaves: mon_revive move */
/* wraps: ov093 BTL_SERVER_FLOW_ItemEffectRevive */
int around_BTL_SERVER_FLOW_ItemEffectRevive(struct Flow *flow, struct BtlPokeParam *poke, u16 item)
{
    if (BTL_POKEPARAM_IsFainted(poke) && Wants(EVENT_mon_revive)) {
        struct Event_mon_revive e = {{0}};

        IN_BATTLE(flow);
        NameInBattle(&e.mon, poke);
        e.max_hp = BTL_POKEPARAM_GetValue(poke, MAX_HP);
        e.hp = HealedHp(e.max_hp, FILE_UTIL_GetItemParam(item, 0x3A, 3));
        e.item = item;
        e.source = FROM_BAG;
        if (Fire(EVENT_mon_revive, &e, sizeof e)) {
            return 0;
        }
    }
    return BTL_SERVER_FLOW_ItemEffectRevive(flow, poke, item);
}

/* reads: battle_turn turn weather
 * leaves: battle_turn pad */
/* wraps: ov093 BTL_SERVER_FLOW_StartTurn */
int around_BTL_SERVER_FLOW_StartTurn(struct Flow *flow, void *actions)
{
    struct Event_battle_turn e = {{0}};

    IN_BATTLE(flow);
    e.turn = flow->turn;
    e.weather = BTL_SERVER_FLOW_GetEffectiveWeather(flow);
    Fire(EVENT_battle_turn, &e, sizeof e);
    return BTL_SERVER_FLOW_StartTurn(flow, actions);
}

/* wraps: ov093 BTL_SERVER_FLOW_CalcCaptureShakes */
int around_BTL_SERVER_FLOW_CalcCaptureShakes(struct Flow *flow, struct BtlPokeParam *thrower, struct BtlPokeParam *target, u32 ball, u8 *shakes, u8 *critical)
{
    int caught = BTL_SERVER_FLOW_CalcCaptureShakes(flow, thrower, target, ball, shakes, critical);
    struct Event_catch_result e = {{0}};

    IN_BATTLE(flow);
    NameInBattle(&e.target, target);
    e.species = BTL_POKEPARAM_GetSpecies(target);
    e.ball = ball;
    e.caught = caught != 0;
    e.shakes = *shakes;
    Fire(EVENT_catch_result, &e, sizeof e);
    return caught;
}

/* wraps: ov093 BTL_SERVER_FLOW_ApplyHpRecover */
void around_BTL_SERVER_FLOW_ApplyHpRecover(struct Flow *flow, struct BtlPokeParam *poke, int amount)
{
    if (Wants(EVENT_heal_hp)) {
        struct Event_heal_hp e = {{0}};

        IN_BATTLE(flow);
        NameInBattle(&e.mon, poke);
        e.hp = BTL_POKEPARAM_GetValue(poke, HP);
        e.max_hp = BTL_POKEPARAM_GetValue(poke, MAX_HP);
        e.amount = amount < 0 ? 0 : amount;
        e.source = IN_A_BATTLE;
        if (Fire(EVENT_heal_hp, &e, sizeof e)) {
            return;
        }
        amount = e.amount;
    }
    BTL_SERVER_FLOW_ApplyHpRecover(flow, poke, amount);
}

/* wraps: ov093 BTL_SERVER_FLOW_CureSick */
void around_BTL_SERVER_FLOW_CureSick(struct Flow *flow, struct BtlPokeParam *poke, int sick, void *before)
{
    if (sick != 0 && Wants(EVENT_mon_cure)) {
        struct Event_mon_cure e = {{0}};

        IN_BATTLE(flow);
        NameInBattle(&e.mon, poke);
        e.status = sick;
        e.source = IN_A_BATTLE;
        if (Fire(EVENT_mon_cure, &e, sizeof e)) {
            return;
        }
    }
    BTL_SERVER_FLOW_CureSick(flow, poke, sick, before);
}

/* wraps: ov093 BTL_SERVER_FLOW_RestoreMovePp */
void around_BTL_SERVER_FLOW_RestoreMovePp(struct Flow *flow, struct BtlPokeParam *poke, int slot, int amount, int real)
{
    if (Wants(EVENT_mon_pp)) {
        struct Event_mon_pp e = {{0}};

        IN_BATTLE(flow);
        NameInBattle(&e.mon, poke);
        e.slot = slot;
        e.source = IN_A_BATTLE;
        e.amount = amount;
        if (Fire(EVENT_mon_pp, &e, sizeof e)) {
            return;
        }
        amount = e.amount;
    }
    BTL_SERVER_FLOW_RestoreMovePp(flow, poke, slot, amount, real);
}
