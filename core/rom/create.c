/*
 * part: rules
 * mon.create and mon.shiny, as eidos's sdk/mod_event_mon.c and mod_event_v6.c.
 */
#include "rules.h"

struct PokemonParam;

enum { NEVER, ALWAYS, ROLL };
#define ANY_NATURE 0xFF
#define GAME_ODDS 8192u
#define THRESHOLD 8u

/* The personality is 64 bits, not aligned: two words. */
extern struct PokemonParam *POKE_TOOL_CreateEx(u32 species, u32 level, unsigned long long owner, u32 ivs, u32 personality, u32 high, u32 heap);
extern u32 POKE_TOOL_CreatePersonalRnd(u32 owner, int species, u32 form, int ratio, int wanted, int mode);
extern u32 POKE_TOOL_IsShinyOtIdPersonality(u32 owner, u32 personality);
extern u32 GFL_USE_GetRandom(u32 range);

/* reads: mon_create personality nature */
/* wraps: all POKE_TOOL_CreateEx */
struct PokemonParam *around_POKE_TOOL_CreateEx(u32 species, u32 level, unsigned long long owner, u32 ivs, u32 personality, u32 high, u32 heap)
{
    if (Wants(EVENT_mon_create)) {
        struct Event_mon_create e = {{0}};

        e.species = species;
        e.level = level;
        e.personality = personality;
        e.nature = ANY_NATURE;
        e.shiny_mode = ROLL;
        Fire(EVENT_mon_create, &e, sizeof e);
        species = e.species;
        level = e.level;
    }
    return POKE_TOOL_CreateEx(species, level, owner, ivs, personality, high, heap);
}

/* The game rolls 1 in 8192 after this: together they are 1 in `odds`. */
static int Hit(u32 odds)
{
    return odds != 0 && odds < GAME_ODDS && GFL_USE_GetRandom((GAME_ODDS - 1) * odds) < GAME_ODDS - odds;
}

/* Grass, water and fishing write the lowest bit of owner ^ personality over the
 * highest (FIELD_ENCOUNT_CreatePersonality). A shiny one stays shiny when that
 * is the bit it has: half of them. */
#define TRIES 32

static u32 Shiny(u32 owner, int species, u32 form, int ratio, int wanted)
{
    u32 personality, i;

    for (i = 0; i < TRIES; i++) {
        personality = POKE_TOOL_CreatePersonalRnd(owner, species, form, ratio, wanted, ALWAYS);
        if (((owner >> 16 ^ owner ^ personality) & 1) == personality >> 31) {
            break;
        }
    }
    return personality;
}

/* wraps: all POKE_TOOL_CreatePersonalRnd */
u32 around_POKE_TOOL_CreatePersonalRnd(u32 owner, int species, u32 form, int ratio, int wanted, int mode)
{
    if (Wants(EVENT_mon_create)) {
        struct Event_mon_create e = {{0}};
        u32 asked = (u32)mode <= ROLL ? mode : ROLL;

        e.species = species;
        e.shiny = asked == ALWAYS;
        e.nature = ANY_NATURE;
        e.shiny_mode = asked;
        Fire(EVENT_mon_create, &e, sizeof e);
        if (e.shiny == 1) {
            return Shiny(owner, species, form, ratio, wanted);
        }
        if (e.shiny_mode <= ROLL && e.shiny_mode != asked) {
            mode = asked = e.shiny_mode;
        }
        if (asked == ROLL && Hit(e.shiny_odds)) {
            return Shiny(owner, species, form, ratio, wanted);
        }
    }
    return POKE_TOOL_CreatePersonalRnd(owner, species, form, ratio, wanted, mode);
}

/* reads: mon_shiny ot_id personality value */
/* wraps: all POKE_TOOL_IsShinyOtIdPersonality */
u32 around_POKE_TOOL_IsShinyOtIdPersonality(u32 owner, u32 personality)
{
    if (Wants(EVENT_mon_shiny)) {
        struct Event_mon_shiny e = {{0}};

        e.ot_id = owner;
        e.personality = personality;
        e.value = (owner >> 16 ^ owner ^ personality >> 16 ^ personality) & 0xFFFF;
        e.threshold = THRESHOLD;
        Fire(EVENT_mon_shiny, &e, sizeof e);
        return e.value < e.threshold;
    }
    return POKE_TOOL_IsShinyOtIdPersonality(owner, personality);
}
