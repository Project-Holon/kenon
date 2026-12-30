/*
 * A mod's own battle effects: `code` in the tables of moves, abilities and
 * items, with rules on battle.code. What runs them is eidos's, as effects.c
 * says. The rules' code is always in memory and this is not, so it hands them
 * what they can do while one runs.
 */
#pragma clang diagnostic ignored "-Weverything"
#include "battle_code.c"
#include "rules.h"

/* place: g_fields g_work */
typedef char check_field[sizeof(Field) == 220 && sizeof(Work) == 20 ? 1 : -1];

void *memset(void *to, int value, size_t n)
{
    volatile char *p = to; /* or the compiler calls memset for it */

    while (n-- != 0) {
        *p++ = value;
    }
    return to;
}

struct Flow {
    void *server, *main, *side;
    const u32 *commands;
};

/* The ROM has one mod. */
int bw_mod_loader_owner_at(u32 root, const char **ns, u32 *owner)
{
    *ns = "";
    *owner = 0;
    return 0;
}

static s32 CodeRead(u32 state, s32 sub)
{
    s32 value = 0, turns = 0;

    switch (state) {
    case STATE_battle_terrain:
    case STATE_battle_terrain_turns:
        bw_bc_terrain_get(&value, &turns);
        return state == STATE_battle_terrain ? value : turns;
    case STATE_battle_weather:
    case STATE_battle_weather_turns:
        bw_bc_weather_get(&value, &turns);
        return state == STATE_battle_weather ? value : turns;
    }
    if (sub < 0) {
        return 0;
    }
    if (state == STATE_battle_work) {
        bw_bc_work(sub, &value);
    } else if (state == STATE_battle_grounded) {
        bw_bc_grounded(sub, &value);
    } else {
        bw_bc_var(sub, &value);
    }
    return value;
}

static int CodeWrite(u32 state, s32 sub, s32 value)
{
    if (sub < 0) {
        return 0;
    }
    switch (state) {
    case STATE_battle_work:
        return bw_bc_work_set(sub, value) == 0;
    case STATE_battle_ratio:
        return value >= 0 && bw_bc_var_mul(sub, value) == 0;
    }
    return bw_bc_var_set(sub, value) == 0;
}

static int CodeDo(u32 verb, const s32 *v, u32 count)
{
    s32 x = v[0], y = v[1], z = v[2], w = v[3];
    u16 points[MAX_ROWS];
    u32 i;

    if (x < 0 || y < 0 || w < 0 || (z < 0 && verb != DO_STAT)) {
        return 0; /* only a stat goes down */
    }
    switch (verb) {
    case DO_HEAL:
        return bw_bc_heal(x, y) == 0;
    case DO_DAMAGE:
        return bw_bc_damage(x, y) == 0;
    case DO_STAT:
        return bw_bc_stat(x, y, z) == 0;
    case DO_STATUS:
        return bw_bc_status(x, y, z) == 0;
    case DO_CURE:
        return bw_bc_cure(x, y) == 0;
    case DO_TYPES:
        return bw_bc_types(x, y, z) == 0;
    case DO_WEATHER:
        return bw_bc_weather(x, y) == 0;
    case DO_FLINCH:
        return bw_bc_flinch(x, y) == 0;
    case DO_COUNTER:
        return bw_bc_counter(x, y, z) == 0;
    case DO_ITEM:
        return bw_bc_item(x, y) == 0;
    case DO_LINE:
        return bw_bc_line(x, y, z) == 0;
    case DO_BANNER:
        return bw_bc_banner(x, y) == 0;
    case DO_FIELD_ADD:
        for (i = 3; i < count; i++) {
            points[i - 3] = v[i];
        }
        return bw_bc_field_add(x, y, z, points, count - 3) == 0;
    case DO_FIELD_REMOVE:
        return bw_bc_field_remove(x, y, z) == 0;
    case DO_TERRAIN:
        return bw_bc_terrain_start(x, y, z, w) == 0;
    }
    return bw_bc_terrain_end() == 0;
}

static const struct BattleCode services = {CodeRead, CodeWrite, CodeDo};

void bw_mod_battle_ref(void *flow, void *poke, BwMonRef *out)
{
    IN_BATTLE((struct Flow *)flow);
    NameInBattle((struct MonRef *)out, poke);
}

int bw_mod_battle_code(void *flow, void *poke, u32 battle_id, u32 point, u32 kind, u32 id, u32 side, u32 owner, const char *ns)
{
    const struct BattleCode *before = battle.code; /* one can start another */
    struct Event_battle_code e = {{0}};

    IN_BATTLE((struct Flow *)flow);
    NameInBattle(&e.mon, poke);
    e.point = point;
    e.id = id;
    e.kind = kind;
    e.owner = battle_id;
    e.side = side;
    battle.code = &services;
    Fire(EVENT_battle_code, &e, sizeof e);
    battle.code = before;
    return 0;
}

/* For the first effect after the moves' own (here a new move's is not a number,
 * small.c), and for the last item. */
#define LAST_ITEM 0
#define GAME_ITEMS 638
u32 bw_limit_get(int id)
{
    return id != LAST_ITEM ? 0x231 : kenon.lastItem != 0 ? kenon.lastItem : GAME_ITEMS;
}
