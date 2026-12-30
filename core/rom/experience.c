/*
 * part: rules
 * The events of experience in battle: battle.exp once for a Pokemon that
 * fainted, then mon.exp for each member that gains (eidos
 * sdk/mod_event_mon.c).
 */
#include "rules.h"

struct BtlPokeParam;
struct BtlSideSlot;

struct BtlServerFlow {
    void *server, *main, *side;
    const u32 *commands;
};

struct Share {
    u32 exp;
    u8 bonus, effort[7];
};
CHECK(share, sizeof(struct Share) == 12);

extern void BTL_SERVER_FLOW_CalcPartyExpShares(struct BtlServerFlow *flow, struct BtlSideSlot *party, struct BtlPokeParam *fainted, struct Share *shares);
extern u32 BTL_SERVER_FLOW_CalcLevelScaledExp(struct BtlPokeParam *poke, u32 exp, u16 level, u16 faintedLevel);
extern void BTL_SERVER_FLOW_AddDefeatEffortValues(struct BtlPokeParam *poke, struct BtlPokeParam *fainted, void *share);
extern u32 BTL_CALC_CalcDefeatExp(struct BtlPokeParam *poke);
extern u32 BTL_CALC_MulRatio(u32 value, u32 ratio);
extern u8 BTL_SLOT_GetCount(struct BtlSideSlot *party);
extern struct BtlPokeParam *BTL_SLOT_GetPokeParam(struct BtlSideSlot *party, u8 slot);
extern int BTL_POKEPARAM_IsAbleToBattle(struct BtlPokeParam *poke);
extern int BTL_POKEPARAM_GetValue(struct BtlPokeParam *poke, int what);
extern u16 BTL_POKEPARAM_GetItem(struct BtlPokeParam *poke);
extern void *BTL_POKEPARAM_GetMon(struct BtlPokeParam *poke);
extern int BTL_MAIN_GetCompetitor(void *main);
extern void *BTL_MAIN_GetPlayerStatus(void *main);
extern int POKE_TOOL_IsOwnedByPlayer(void *mon, void *player);
extern u32 POKE_TOOL_GetPartyValue(void *mon, u32 field, u32 arg);
extern u32 MYSTATUS_GetLanguage(void *player);
extern u32 GPOWER_ApplyExpRate(u32 exp);

enum { WILD, TRAINER, LEVEL = 15, EXP = 20, LANGUAGE = 12, LUCKY_EGG = 0xE7, FROM_BATTLE = 0, MEMBERS = 6 };

/* Members that gained nothing get `percent` of what fighting would have given. */
static void ShareWithBench(struct BtlServerFlow *flow, struct BtlSideSlot *party, struct BtlPokeParam *fainted, struct Share *shares, u32 percent)
{
    void *player = BTL_MAIN_GetPlayerStatus(flow->main);
    u32 base = BTL_CALC_CalcDefeatExp(fainted), count = BTL_SLOT_GetCount(party), i;

    if (BTL_MAIN_GetCompetitor(flow->main) == TRAINER) {
        base = base * 15 / 10;
    }
    base = base * percent / 100;
    if (base == 0) {
        base = 1;
    }
    for (i = 0; i < count && i < MEMBERS; i++) {
        struct BtlPokeParam *poke = BTL_SLOT_GetPokeParam(party, i);
        void *mon;
        u32 exp;

        if (shares[i].exp != 0 || !BTL_POKEPARAM_IsAbleToBattle(poke)) {
            continue;
        }
        mon = BTL_POKEPARAM_GetMon(poke);
        exp = BTL_SERVER_FLOW_CalcLevelScaledExp(poke, base, BTL_POKEPARAM_GetValue(poke, LEVEL), BTL_POKEPARAM_GetValue(fainted, LEVEL));
        if (!POKE_TOOL_IsOwnedByPlayer(mon, player)) {
            exp = BTL_CALC_MulRatio(exp, POKE_TOOL_GetPartyValue(mon, LANGUAGE, 0) != MYSTATUS_GetLanguage(player) ? 0x1B33 : 0x1800);
            shares[i].bonus = 1;
        }
        if (BTL_POKEPARAM_GetItem(poke) == LUCKY_EGG) {
            exp = BTL_CALC_MulRatio(exp, 0x1800);
            shares[i].bonus = 1;
        }
        shares[i].exp = GPOWER_ApplyExpRate(exp);
        if (shares[i].exp != 0) {
            BTL_SERVER_FLOW_AddDefeatEffortValues(poke, fainted, &shares[i]);
        }
    }
}

/* call: ov093 BTL_SERVER_FLOW_ProcExpForFaintedPoke BTL_SERVER_FLOW_CalcPartyExpShares 1 */
void new_CalcSharesAndTell(struct BtlServerFlow *flow, struct BtlSideSlot *party, struct BtlPokeParam *fainted, struct Share *shares)
{
    int wild = BTL_MAIN_GetCompetitor(flow->main) == WILD, refused;
    struct Event_battle_exp all = {{0}};
    u32 i;

    BTL_SERVER_FLOW_CalcPartyExpShares(flow, party, fainted, shares);
    IN_BATTLE(flow);
    all.scale = 100;
    all.wild = wild;
    for (i = 0; i < MEMBERS; i++) {
        if (shares[i].exp != 0) {
            all.members |= 1 << i;
            all.total += shares[i].exp;
        }
    }
    refused = Fire(EVENT_battle_exp, &all, sizeof all);
    if (!refused && all.share != 0) {
        ShareWithBench(flow, party, fainted, shares, all.share);
    }
    for (i = 0; i < MEMBERS; i++) {
        struct Event_mon_exp one = {{0}};
        u32 exp = shares[i].exp;

        shares[i].exp = refused ? 0 : exp / 100 * all.scale + exp % 100 * all.scale / 100;
        if (shares[i].exp == 0) {
            continue;
        }
        one.mon.place = MON_BATTLE;
        one.mon.slot = i;
        one.amount = shares[i].exp;
        one.exp = BTL_POKEPARAM_GetValue(BTL_SLOT_GetPokeParam(party, i), EXP);
        one.level = BTL_POKEPARAM_GetValue(BTL_SLOT_GetPokeParam(party, i), LEVEL);
        one.source = FROM_BATTLE;
        one.wild = wild;
        Fire(EVENT_mon_exp, &one, sizeof one);
        shares[i].exp = one.amount;
    }
}
