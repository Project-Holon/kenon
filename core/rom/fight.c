/*
 * part: rules
 * What happens in a battle: battle.move, battle.damage, battle.stat,
 * battle.status, battle.switch, battle.escape, battle.ability,
 * battle.held_item, battle.type_effect and a battle's mon.form, as eidos's
 * sdk/mod_event_battle.c and mod_event_v6.c. What the rules say about faints,
 * catches and turns is in inbattle.c.
 */
#include "rules.h"

struct BtlSlot;
struct Flow {
    void *server, *main, *side;
    const u32 *commands;
    u32 turn;
};
struct MoveRecord {
    u16 move;
};

enum { HP = 13, MAX_HP = 14, ABILITY = 16, FORM = 0x13, USED_ITEM = 0x14 };

extern int BTL_POKEPARAM_GetValue(struct BtlPokeParam *poke, int what);
extern u16 BTL_POKEPARAM_GetSpecies(struct BtlPokeParam *poke);
extern u16 BTL_POKEPARAM_GetItem(struct BtlPokeParam *poke);
extern int BTL_POKEPARAM_IsFainted(struct BtlPokeParam *poke);
extern struct BtlSlot *BTL_SIDE_GetSlotOfClient(void *side, int client);
extern struct BtlPokeParam *BTL_SLOT_GetPokeParam(struct BtlSlot *slot, u32 member);
extern struct BtlPokeParam *BTL_SIDE_GetPokeByIdThunk(void *side, int id);

/* uses the names of the battle that runs, for one that may not be there */
static void Name(struct MonRef *ref, struct BtlPokeParam *poke)
{
    if (poke != 0) {
        NameInBattle(ref, poke);
    }
}

extern int BTL_SERVER_FLOW_TryEscape(struct Flow *flow, struct BtlPokeParam *poke, u32 always);

/* wraps: all BTL_SERVER_FLOW_TryEscape */
int around_BTL_SERVER_FLOW_TryEscape(struct Flow *flow, struct BtlPokeParam *poke, u32 always)
{
    struct Event_battle_escape e = {{0}};

    IN_BATTLE(flow);
    Name(&e.mon, poke);
    return Fire(EVENT_battle_escape, &e, sizeof e) ? 0 : BTL_SERVER_FLOW_TryEscape(flow, poke, always);
}

extern void BTL_SERVER_FLOW_RunMoveUsedEvent(struct Flow *flow, struct BtlPokeParam *user, struct MoveRecord *move);

/* wraps: all BTL_SERVER_FLOW_RunMoveUsedEvent */
void around_BTL_SERVER_FLOW_RunMoveUsedEvent(struct Flow *flow, struct BtlPokeParam *user, struct MoveRecord *move)
{
    struct Event_battle_move e = {{0}};

    IN_BATTLE(flow);
    Name(&e.user, user);
    e.move = move->move;
    e.turn = flow->turn;
    Fire(EVENT_battle_move, &e, sizeof e);
    BTL_SERVER_FLOW_RunMoveUsedEvent(flow, user, move);
}

extern int BTL_SERVER_FLOW_CalcMoveDamage(struct Flow *flow, struct BtlPokeParam *attacker, struct BtlPokeParam *target, const struct MoveRecord *move, u32 matchup, u32 range, u32 critical, int fixed, u16 *out);

/* What the game only works out for its trainers is not a hit. */
/* reads: battle_damage target_hp target_max_hp */
/* call: ov093 BTL_SERVER_FLOW_BuildDamageList BTL_SERVER_FLOW_CalcMoveDamage 1 */
int new_Damage(struct Flow *flow, struct BtlPokeParam *attacker, struct BtlPokeParam *target, const struct MoveRecord *move, u32 matchup, u32 range, u32 critical, int fixed, u16 *out)
{
    static const u8 effects[6] = {0, 1, 1, 2, 3, 3};
    int done = BTL_SERVER_FLOW_CalcMoveDamage(flow, attacker, target, move, matchup, range, critical, fixed, out);
    struct Event_battle_damage e = {{0}};

    if (!Wants(EVENT_battle_damage)) {
        return done;
    }
    IN_BATTLE(flow);
    Name(&e.attacker, attacker);
    Name(&e.target, target);
    e.move = move->move;
    e.amount = *out;
    e.target_hp = BTL_POKEPARAM_GetValue(target, HP);
    e.target_max_hp = BTL_POKEPARAM_GetValue(target, MAX_HP);
    e.critical = critical != 0;
    e.effectiveness = matchup < 6 ? effects[matchup] : 2;
    Fire(EVENT_battle_damage, &e, sizeof e);
    if (e.amount != 0) {
        *out = e.amount > 0xFFFF ? 0xFFFF : e.amount;
    }
    return done;
}

extern void BTL_SERVER_FLOW_ChangeStatStage(struct Flow *flow, struct BtlPokeParam *poke, int stat, int delta, u32 text, int shows);

/* wraps: all BTL_SERVER_FLOW_ChangeStatStage */
void around_BTL_SERVER_FLOW_ChangeStatStage(struct Flow *flow, struct BtlPokeParam *poke, int stat, int delta, u32 text, int shows)
{
    struct Event_battle_stat e = {{0}};

    IN_BATTLE(flow);
    Name(&e.mon, poke);
    e.side = e.mon.side;
    e.stat = stat;
    e.delta = delta;
    Fire(EVENT_battle_stat, &e, sizeof e);
    BTL_SERVER_FLOW_ChangeStatStage(flow, poke, stat, delta, text, shows);
}

extern int BTL_SERVER_FLOW_TryApplySick(struct Flow *flow, struct BtlPokeParam *poke, struct BtlPokeParam *source, int sick, u32 lasts, u32 mode, u32 shows);

/* wraps: all BTL_SERVER_FLOW_TryApplySick */
int around_BTL_SERVER_FLOW_TryApplySick(struct Flow *flow, struct BtlPokeParam *poke, struct BtlPokeParam *source, int sick, u32 lasts, u32 mode, u32 shows)
{
    int done = BTL_SERVER_FLOW_TryApplySick(flow, poke, source, sick, lasts, mode, shows);
    struct Event_battle_status e = {{0}};

    IN_BATTLE(flow);
    Name(&e.mon, poke);
    Name(&e.source, source);
    e.side = e.mon.side;
    e.status = sick;
    e.applied = done != 0;
    Fire(EVENT_battle_status, &e, sizeof e);
    return done;
}

extern void BTL_SERVER_FLOW_ProcMemberIn(struct Flow *flow, u32 client, u32 out, u32 in, int more);

/* wraps: all BTL_SERVER_FLOW_ProcMemberIn */
void around_BTL_SERVER_FLOW_ProcMemberIn(struct Flow *flow, u32 client, u32 out, u32 in, int more)
{
    struct Event_battle_switch e = {{0}};
    struct BtlSlot *slot = BTL_SIDE_GetSlotOfClient(flow->side, client);
    struct BtlPokeParam *leaves = BTL_SLOT_GetPokeParam(slot, out);

    IN_BATTLE(flow);
    Name(&e.out, leaves);
    Name(&e.in, BTL_SLOT_GetPokeParam(slot, in));
    e.forced = leaves != 0 && BTL_POKEPARAM_IsFainted(leaves);
    Fire(EVENT_battle_switch, &e, sizeof e);
    BTL_SERVER_FLOW_ProcMemberIn(flow, client, out, in, more);
}

extern void BTL_SERVER_FLOW_PushAbilityPopupIn(struct Flow *flow, struct BtlPokeParam *poke);

/* wraps: all BTL_SERVER_FLOW_PushAbilityPopupIn */
void around_BTL_SERVER_FLOW_PushAbilityPopupIn(struct Flow *flow, struct BtlPokeParam *poke)
{
    struct Event_battle_ability e = {{0}};

    IN_BATTLE(flow);
    Name(&e.mon, poke);
    e.side = e.mon.side;
    e.ability = BTL_POKEPARAM_GetValue(poke, ABILITY);
    Fire(EVENT_battle_ability, &e, sizeof e);
    BTL_SERVER_FLOW_PushAbilityPopupIn(flow, poke);
}

extern int BTL_SERVER_FLOW_ProcHeldItemActivate(struct Flow *flow, struct BtlPokeParam *poke);

/* wraps: all BTL_SERVER_FLOW_ProcHeldItemActivate */
int around_BTL_SERVER_FLOW_ProcHeldItemActivate(struct Flow *flow, struct BtlPokeParam *poke)
{
    int done = BTL_SERVER_FLOW_ProcHeldItemActivate(flow, poke);

    if (done) {
        struct Event_battle_held_item e = {{0}};

        IN_BATTLE(flow);
        Name(&e.mon, poke);
        e.side = e.mon.side;
        e.item = BTL_POKEPARAM_GetItem(poke);
        if (e.item == 0) {
            e.item = *(const u16 *)((const u8 *)poke + USED_ITEM);
        }
        Fire(EVENT_battle_held_item, &e, sizeof e);
    }
    return done;
}

extern int BTL_CALC_GetTypeAffinity(int attacker, int defender);

/* wraps: all BTL_CALC_GetTypeAffinity */
int around_BTL_CALC_GetTypeAffinity(int attacker, int defender)
{
    enum { MOST = 5 };
    int effect = BTL_CALC_GetTypeAffinity(attacker, defender);

    if (Wants(EVENT_battle_type_effect)) {
        struct Event_battle_type_effect e = {{0}};

        e.atk_type = attacker;
        e.def_type = defender;
        e.effect = effect;
        Fire(EVENT_battle_type_effect, &e, sizeof e);
        return e.effect <= MOST ? e.effect : effect;
    }
    return effect;
}

struct FormChange {
    u32 head;
    u8 poke, form;
};

extern u32 BTL_SERVER_FLOW_ProcHandExChangeForm(struct Flow *flow, struct FormChange *change);

/* wraps: all BTL_SERVER_FLOW_ProcHandExChangeForm */
u32 around_BTL_SERVER_FLOW_ProcHandExChangeForm(struct Flow *flow, struct FormChange *change)
{
    enum { IN_A_BATTLE = 1 };
    struct Event_mon_form e = {{0}};
    struct BtlPokeParam *poke = BTL_SIDE_GetPokeByIdThunk(flow->side, change->poke);

    IN_BATTLE(flow);
    Name(&e.mon, poke);
    e.species = BTL_POKEPARAM_GetSpecies(poke);
    e.from = BTL_POKEPARAM_GetValue(poke, FORM);
    e.to = change->form;
    e.source = IN_A_BATTLE;
    if (Fire(EVENT_mon_form, &e, sizeof e)) {
        return 0;
    }
    change->form = e.to;
    return BTL_SERVER_FLOW_ProcHandExChangeForm(flow, change);
}
