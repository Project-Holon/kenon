/*
 * part: rules gimmicks
 * mon.levelup and mon.evolve, as eidos's sdk/mod_event_mon.c and
 * mod_event_items.c.
 */
#include "rules.h"

#define PARTY 0x1A
#define LEVEL 0x9E
#define SPECIES 5
#define BATTLE_LEVEL 15

enum { UP_BATTLE, UP_ITEM };
enum { BY_LEVEL, BY_ITEM, BY_TRADE, BY_FRIENDSHIP };

struct BtlPokeParam;
struct Party;
struct PokemonParam;

extern int BTL_POKEPARAM_AddExp(struct BtlPokeParam *poke, u32 *left, void *result);
extern int BTL_POKEPARAM_GetValue(struct BtlPokeParam *poke, int what);
extern int PLIST_DEMO_UseItemOnMon(struct PokemonParam *mon, u32 item, u32 move, u32 more, int heap);
extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 more);
extern void POKE_TOOL_SetPartyValue(struct PokemonParam *mon, u32 field, u32 value);
extern u32 SHINKA_CHECK_CheckEvolution(struct Party *party, struct PokemonParam *mon, u32 mode, u32 more, u32 season, u32 *method, u32 heap);

/* call: ov093 BTL_SERVER_FLOW_ApplyPartyExp BTL_POKEPARAM_AddExp 1 */
int new_LevelsInBattle(struct BtlPokeParam *poke, u32 *left, void *result)
{
    struct Event_mon_levelup e = {{0}};
    int more;

    e.from = BTL_POKEPARAM_GetValue(poke, BATTLE_LEVEL);
    more = BTL_POKEPARAM_AddExp(poke, left, result);
    e.to = BTL_POKEPARAM_GetValue(poke, BATTLE_LEVEL);
    if (e.to > e.from) {
        NameInBattle(&e.mon, poke);
        e.source = UP_BATTLE;
        Fire(EVENT_mon_levelup, &e, sizeof e);
    }
    return more;
}

/* wraps: ov091 PLIST_DEMO_UseItemOnMon */
int around_PLIST_DEMO_UseItemOnMon(struct PokemonParam *mon, u32 item, u32 move, u32 more, int heap)
{
    struct Event_mon_levelup e = {{0}};
    int used;

    if (bw_gimmick_item(item)) {
        u32 before = POKE_TOOL_GetPartyValue(mon, GIMMICKS, 0), after = bw_gimmick_item_apply(item, before);

        POKE_TOOL_SetPartyValue(mon, GIMMICKS, after);
        return after != before;
    }
    e.from = POKE_TOOL_GetPartyValue(mon, LEVEL, 0);
    used = PLIST_DEMO_UseItemOnMon(mon, item, move, more, heap);
    e.to = POKE_TOOL_GetPartyValue(mon, LEVEL, 0);
    if (e.to > e.from) {
        NameInParty(&e.mon, mon);
        e.source = UP_ITEM;
        e.item = item;
        Fire(EVENT_mon_levelup, &e, sizeof e);
    }
    return used;
}

/* wraps: all SHINKA_CHECK_CheckEvolution */
u32 around_SHINKA_CHECK_CheckEvolution(struct Party *party, struct PokemonParam *mon, u32 mode, u32 more, u32 season, u32 *method, u32 heap)
{
    struct Event_mon_evolve e = {{0}};
    u32 how = 0;

    e.to = SHINKA_CHECK_CheckEvolution(party, mon, mode, more, season, &how, heap);
    if (method != 0) {
        *method = how;
    }
    if (e.to == 0 || !Wants(EVENT_mon_evolve)) {
        return e.to;
    }
    NameInParty(&e.mon, mon);
    e.from = POKE_TOOL_GetPartyValue(mon, SPECIES, 0);
    e.method = mode == 1 ? BY_TRADE : mode == 2 || mode == 3 || how == 19 || how == 20 ? BY_ITEM : how >= 1 && how <= 3 ? BY_FRIENDSHIP : BY_LEVEL;
    return Fire(EVENT_mon_evolve, &e, sizeof e) ? 0 : e.to;
}
