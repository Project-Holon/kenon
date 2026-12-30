/*
 * part: rules
 * encounter.wild, once the game has picked what appears, and mon.exp of the
 * Day Care, as eidos's sdk/mod_event_field.c and mod_event_mon.c.
 */
#include "rules.h"

#define REROLLS 16
#define ALWAYS 1

struct Slot {
    u16 species : 11, form : 5;
    u8 least, most;
};

struct Param {
    u8 spare00[8];
    int type; /* 0x08 */
    int trigger;
    u32 table; /* 0x10 */
    u8 slots, mons; /* 0x14 */
    u8 spare16[0x12];
    u32 flags; /* 0x28 */
};
CHECK(param, sizeof(struct Param) == 0x2C);
#define DOUBLE 0x20

struct Found {
    u16 species, item;
    u8 level, form, shiny, ability;
    u8 spare08[12];
};
CHECK(found, sizeof(struct Found) == 0x14);

struct PokemonParam;

extern int FIELD_ENCOUNT_CreateZoneWildMons(void *tables, struct Param *param, u16 zone, struct Found *mons);
extern void *FIELD_ENCOUNT_PickRoamer(void *tables, struct Param *param, u32 zone);
extern u32 MOVE_POKEMON_SAVE_GetEntryField(const void *roamer, u32 field);
extern void MOVE_POKEMON_SAVE_SetEntryField(void *roamer, u32 field, u32 value);
extern void SODATEYA_GrantExp(struct PokemonParam *mon, u32 gain);
extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 arg);

/* eidos's methods, by the game's: grass, dark grass, shaking, surf, rippling, fishing twice. */
static const u8 methods[] = {0, 1, 4, 2, 5, 3, 3};

static void Begin(struct Event_encounter_wild *e, const struct Param *param, u32 zone)
{
    static const struct Event_encounter_wild none;

    *e = none;
    e->zone = zone;
    e->method = (u32)param->type < sizeof methods ? methods[param->type] : 0;
    encounterRolled = 1;
}

/* leaves: encounter_wild slot */
/* wraps: ov021 FIELD_ENCOUNT_CreateZoneWildMons */
int around_FIELD_ENCOUNT_CreateZoneWildMons(void *tables, struct Param *param, u16 zone, struct Found *mons)
{
    struct Event_encounter_wild e;
    u32 tries = 0;
    int count;

    do {
        count = FIELD_ENCOUNT_CreateZoneWildMons(tables, param, zone, mons);
        if (count <= 0) {
            return count;
        }
        Begin(&e, param, zone);
        e.double_ = (param->flags & DOUBLE) != 0;
        e.species = mons[0].species;
        e.level = mons[0].level;
        e.shiny = mons[0].shiny == ALWAYS;
        if (count > 1) {
            e.species2 = mons[1].species;
            e.level2 = mons[1].level;
        }
        if (Fire(EVENT_encounter_wild, &e, sizeof e)) {
            return 0;
        }
    } while (e.reroll && ++tries <= REROLLS);
    if (e.species != 0 && e.species != mons[0].species) {
        mons[0].species = e.species;
        mons[0].form = 0;
    }
    if (e.level != 0) {
        mons[0].level = e.level;
    }
    if (e.shiny) {
        mons[0].shiny = ALWAYS;
    }
    if (count > 1) {
        if (e.species2 != 0 && e.species2 != mons[1].species) {
            mons[1].species = e.species2;
            mons[1].form = 0;
        }
        if (e.level2 != 0) {
            mons[1].level = e.level2;
        }
    }
    return count;
}

/* wraps: ov021 FIELD_ENCOUNT_PickRoamer */
void *around_FIELD_ENCOUNT_PickRoamer(void *tables, struct Param *param, u32 zone)
{
    enum { SPECIES = 4, LEVEL = 6 };
    void *roamer = FIELD_ENCOUNT_PickRoamer(tables, param, zone);
    struct Event_encounter_wild e;

    if (roamer == 0) {
        return 0;
    }
    Begin(&e, param, zone);
    e.species = MOVE_POKEMON_SAVE_GetEntryField(roamer, SPECIES);
    e.level = MOVE_POKEMON_SAVE_GetEntryField(roamer, LEVEL);
    if (Fire(EVENT_encounter_wild, &e, sizeof e)) {
        return 0;
    }
    if (e.species != 0) {
        MOVE_POKEMON_SAVE_SetEntryField(roamer, SPECIES, e.species);
    }
    if (e.level != 0) {
        MOVE_POKEMON_SAVE_SetEntryField(roamer, LEVEL, e.level);
    }
    return roamer;
}

/* wraps: ov021 SODATEYA_GrantExp */
void around_SODATEYA_GrantExp(struct PokemonParam *mon, u32 gain)
{
    enum { DAY_CARE = 1, EXP = 8, LEVEL = 0x9E };
    struct Event_mon_exp e = {{0}};

    e.amount = gain;
    e.exp = POKE_TOOL_GetPartyValue(mon, EXP, 0);
    e.level = POKE_TOOL_GetPartyValue(mon, LEVEL, 0);
    e.source = DAY_CARE;
    Fire(EVENT_mon_exp, &e, sizeof e);
    SODATEYA_GrantExp(mon, e.amount);
}
