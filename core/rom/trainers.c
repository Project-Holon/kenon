/*
 * part: trainers rules
 * What a project says of single trainers: numbers for a member of the party
 * (trainer_mons.txt, eidos sdk/trainer_mons.c) and the battle's song
 * (trainer_music.txt).
 */
#include "kenon.h"

struct PokemonParam;
struct Party;
struct FieldMap;

extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 arg);
extern void POKE_TOOL_SetPartyValue(struct PokemonParam *mon, u32 field, u32 value);
extern u32 POKE_TOOL_GetPersonalParam(u16 species, u16 form, u32 field);
extern void POKE_TOOL_RecalcParam(struct PokemonParam *mon);
extern struct PokemonParam *POKEPARTY_GetMember(struct Party *party, u32 slot);
extern u32 POKEPARTY_GetCount(const struct Party *party);
extern void TR_TOOL_BuildParty(u32 trainer, struct Party *party, u16 heap);
extern void ENCEFF_SelectEffectAndBgmForTrainer(int trainer, struct FieldMap *map, int *effect, u16 *song);

enum { PERSONALITY = 0, SPECIES = 5, TRAINER_ID = 7, FRIENDSHIP = 9, ABILITY = 10, FORM = 0x6F, NATURE = 0x70, HIDDEN = 0x71, SPARE = 0x72 };
enum { FIRST_ABILITY = 0x1A, SECOND_ABILITY, HIDDEN_ABILITY };

/* HP, Attack, Defense, Sp. Atk, Sp. Def, Speed */
static const u8 ivFields[6] = {0x46, 0x47, 0x48, 0x4A, 0x4B, 0x49};
static const u8 evFields[6] = {0x0D, 0x0E, 0x0F, 0x11, 0x12, 0x10};

static void SetAbility(struct PokemonParam *mon, u32 which)
{
    u16 species = POKE_TOOL_GetPartyValue(mon, SPECIES, 0), form = POKE_TOOL_GetPartyValue(mon, FORM, 0);
    u32 ability = 0;

    if (which > 1) {
        ability = POKE_TOOL_GetPersonalParam(species, form, which == 3 ? HIDDEN_ABILITY : SECOND_ABILITY);
    }
    POKE_TOOL_SetPartyValue(mon, HIDDEN, which == 3 && ability != 0);
    if (ability == 0) {
        ability = POKE_TOOL_GetPersonalParam(species, form, FIRST_ABILITY);
    }
    POKE_TOOL_SetPartyValue(mon, ABILITY, ability);
}

static void Apply(const struct TrainerMon *row, struct PokemonParam *mon)
{
    u32 i;

    for (i = 0; i < 6; i++) {
        if (row->has & HAS_IVS) {
            POKE_TOOL_SetPartyValue(mon, ivFields[i], row->ivs[i]);
        }
        if (row->has & HAS_EVS) {
            POKE_TOOL_SetPartyValue(mon, evFields[i], row->evs[i]);
        }
    }
    if (row->has & HAS_NATURE) {
        POKE_TOOL_SetPartyValue(mon, NATURE, row->nature);
    }
    if (row->has & HAS_FRIENDSHIP) {
        POKE_TOOL_SetPartyValue(mon, FRIENDSHIP, row->friendship);
    }
    if (row->has & HAS_SHINY) {
        /* The trainer's number makes it shiny, so gender and ability stay. */
        u32 personality = POKE_TOOL_GetPartyValue(mon, PERSONALITY, 0);
        u32 id = (personality >> 16 ^ personality) & 0xFFFF;

        POKE_TOOL_SetPartyValue(mon, TRAINER_ID, row->shiny ? id : id ^ 8);
    }
    if (row->has & HAS_ABILITY) {
        SetAbility(mon, row->ability);
    }
    if (row->has & HAS_GIMMICKS) {
        POKE_TOOL_SetPartyValue(mon, SPARE, row->gimmicks); /* the game keeps it and never reads it */
    }
    POKE_TOOL_RecalcParam(mon);
}

/* call: arm9 BTL_SETUP_SetTrainer TR_TOOL_BuildParty 1 */
void new_BuildTrainerParty(u32 trainer, struct Party *party, u16 heap)
{
    const struct TrainerMon *row = kenon.trainerMons;
    u32 i;

    TR_TOOL_BuildParty(trainer, party, heap);
    for (i = 0; i < kenon.trainerMonCount; i++, row++) {
        if (row->trainer == trainer && row->slot < POKEPARTY_GetCount(party)) {
            Apply(row, POKEPARTY_GetMember(party, row->slot));
        }
    }
}

extern u16 chosenSong; /* world.c: 0 without a rule about it */

/* call: ov010 EVENT_BATTLE_CreateEncounterTask ENCEFF_SelectEffectAndBgmForTrainer 1 */
void new_SelectTrainerSong(int trainer, struct FieldMap *map, int *effect, u16 *song)
{
    const struct TrainerSong *row = kenon.trainerSongs;
    u32 i;

    ENCEFF_SelectEffectAndBgmForTrainer(trainer, map, effect, song);
    for (i = 0; i < kenon.trainerSongCount; i++, row++) {
        if (row->trainer == trainer) {
            *song = row->song;
        }
    }
    if (chosenSong != 0 && song != 0) {
        *song = chosenSong;
        chosenSong = 0;
    }
}
