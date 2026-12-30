/*
 * The Pokedex's save for species past 672, where its flags end.
 *
 * The game's block keeps its place and its meaning. After it comes one
 * halfword per species from 673 on, so a later export with more species adds
 * to the end and moves nothing. The block's size is the export's (romsave.rs).
 */
#include "kenon.h"

#define GAME_SIZE 0x4D4
#define GAME_FLAGS 672u /* 0x54 bytes of bits */

/* The nine rows of bits of the game's block, in its order. In a halfword of
 * ours a row is a bit. */
enum { CAUGHT, SEEN, VIEW = 5, ROWS = 9 };
enum { MALE, FEMALE, NO_GENDER };

struct Dex {
    u32 magic;
    u32 national : 1, obtained : 10, mode : 1;
    u32 lastViewed : 20; /* 10 bits in the game, and 10 it never uses */
    u8 rows[ROWS][0x54];
    u8 seenForms[2][9];
    u8 viewForms[2][9];
    u8 languages[0x1B0];
    u32 spinda;
    u16 more[];
};
CHECK(dex, sizeof(struct Dex) == GAME_SIZE);

struct Forms {
    u16 species, count;
};

extern const struct Forms sZukanFormTable[];
extern u32 ZUKAN_SAVE_IsInvalidSpecies(u32 species);
extern u32 ZUKAN_SAVE_GetFormBitBase(u16 species);
extern u16 ZUKAN_SAVE_GetFormCount(u32 species);
extern void ZUKAN_SAVE_SetLanguageFlag(struct Dex *dex, u32 species, u32 language);
extern void ZUKAN_SAVE_SetSeenFormFlag(struct Dex *dex, u32 species, u32 gender, u32 shiny, u32 form);
extern u32 POKE_TOOL_DecodePartyParam(void *mon);
extern void POKE_TOOL_EncodePartyParam(void *mon, u32 decoded);
extern u32 POKE_TOOL_GetPartyValue(void *mon, int what, void *to);
extern u32 POKE_TOOL_GetGender(void *mon);
extern u32 POKE_TOOL_IsShiny(void *mon);
extern void *POKE_PERSONAL_Create(u16 species, u16 form, u16 heap);
extern u32 POKE_PERSONAL_GetParam(void *personal, int what);
extern void POKE_PERSONAL_Delete(void *personal);

/* Our halfword of a species, or none past the last one. */
static u16 *past(struct Dex *dex, u32 flag)
{
    return flag < kenon.lastSpecies ? &dex->more[flag - GAME_FLAGS] : 0;
}

static u32 test(struct Dex *dex, u32 row, u32 species)
{
    species--;
    if (species >= GAME_FLAGS) {
        u16 *flags = past(dex, species);
        return flags && *flags >> row & 1;
    }
    return dex->rows[row][species >> 3] >> (species & 7) & 1;
}

static void put(struct Dex *dex, u32 row, u32 species, u32 on)
{
    species--;
    if (species >= GAME_FLAGS) {
        u16 *flags = past(dex, species);
        if (flags) {
            *flags = (*flags & ~(1 << row)) | on << row;
        }
    } else {
        u8 *flags = &dex->rows[row][species >> 3];
        *flags = (*flags & ~(1 << (species & 7))) | on << (species & 7);
    }
}

/* Male, female, shiny male, shiny female; no gender counts as male. */
static u32 kind(u32 gender, u32 shiny)
{
    return (gender == FEMALE) + (shiny == 1) * 2;
}

/* replaces: arm9 ZUKAN_SAVE_SetLastViewedSpecies */
void new_ZUKAN_SAVE_SetLastViewedSpecies(struct Dex *dex, u32 species)
{
    dex->lastViewed = species;
}

/* replaces: arm9 ZUKAN_SAVE_GetLastViewedSpecies */
u16 new_ZUKAN_SAVE_GetLastViewedSpecies(struct Dex *dex)
{
    return dex->lastViewed;
}

/* replaces: arm9 ZUKAN_SAVE_SetSeenGenderFlag */
void new_ZUKAN_SAVE_SetSeenGenderFlag(struct Dex *dex, u32 species, int gender, int shiny)
{
    put(dex, SEEN + kind(gender, shiny), species, 1);
}

/* replaces: arm9 ZUKAN_SAVE_UpdateViewFlags */
void new_ZUKAN_SAVE_UpdateViewFlags(struct Dex *dex, u16 species, u32 gender, u32 shiny, u32 form)
{
    u32 first = ZUKAN_SAVE_GetFormBitBase(species), i;

    if (first != ~0u) {
        u32 count = ZUKAN_SAVE_GetFormCount(species);

        for (i = first; i < first + count; i++) {
            dex->viewForms[0][i >> 3] &= ~(1 << (i & 7));
            dex->viewForms[1][i >> 3] &= ~(1 << (i & 7));
        }
        i = first + (form < count ? form : 0);
        dex->viewForms[shiny == 1][i >> 3] |= 1 << (i & 7);
    }
    for (i = 0; i < 4; i++) {
        put(dex, VIEW + i, species, i == kind(gender, shiny));
    }
}

/* replaces: arm9 ZUKAN_SAVE_GetViewGenderAndForm */
void new_ZUKAN_SAVE_GetViewGenderAndForm(struct Dex *dex, u16 species, u32 *gender, u32 *shiny, u32 *form, u16 heap)
{
    u32 first = ZUKAN_SAVE_GetFormBitBase(species), i;
    void *personal;

    if (first != ~0u) {
        u32 count = ZUKAN_SAVE_GetFormCount(species);

        for (i = 0; i < count * 2; i++) {
            u32 bit = first + i / 2;
            if (dex->viewForms[i & 1][bit >> 3] >> (bit & 7) & 1) {
                *form = i / 2;
                *shiny = i & 1;
                break;
            }
        }
    } else {
        *form = 0;
    }
    for (i = 0; i < 4; i++) {
        if (test(dex, VIEW + i, species)) {
            if (first == ~0u) {
                *shiny = i >> 1;
            }
            *gender = i & 1;
        }
    }
    personal = POKE_PERSONAL_Create(species, *form, heap);
    if (POKE_PERSONAL_GetParam(personal, 0x14) == 0xFF) {
        *gender = NO_GENDER;
    }
    POKE_PERSONAL_Delete(personal);
}

/* replaces: arm9 ZUKAN_SAVE_IsCaught */
u32 new_ZUKAN_SAVE_IsCaught(struct Dex *dex, u16 species)
{
    return !ZUKAN_SAVE_IsInvalidSpecies(species) && test(dex, CAUGHT, species);
}

/* replaces: arm9 ZUKAN_SAVE_IsSeen */
u32 new_ZUKAN_SAVE_IsSeen(struct Dex *dex, u16 species)
{
    u32 i;

    if (!ZUKAN_SAVE_IsInvalidSpecies(species)) {
        for (i = 0; i < 4; i++) {
            if (test(dex, SEEN + i, species)) {
                return 1;
            }
        }
    }
    return 0;
}

static void meet(struct Dex *dex, void *mon, int caught)
{
    u32 decoded = POKE_TOOL_DecodePartyParam(mon);
    u32 egg = POKE_TOOL_GetPartyValue(mon, 0x4C, 0);
    u32 species = POKE_TOOL_GetPartyValue(mon, 5, 0);
    u32 personality = POKE_TOOL_GetPartyValue(mon, 0, 0);
    u32 form = POKE_TOOL_GetPartyValue(mon, 0x6F, 0);
    u32 language = POKE_TOOL_GetPartyValue(mon, 0xC, 0);
    u32 gender = POKE_TOOL_GetGender(mon);
    u32 shiny = POKE_TOOL_IsShiny(mon);

    POKE_TOOL_EncodePartyParam(mon, decoded);
    if (egg == 1 || ZUKAN_SAVE_IsInvalidSpecies(species)) {
        return;
    }
    if (!new_ZUKAN_SAVE_IsSeen(dex, species)) {
        new_ZUKAN_SAVE_UpdateViewFlags(dex, species, gender, shiny, form);
    }
    if (species == 327 && dex->spinda == 0) {
        dex->spinda = personality;
    }
    new_ZUKAN_SAVE_SetSeenGenderFlag(dex, species, gender, shiny);
    ZUKAN_SAVE_SetSeenFormFlag(dex, species, gender, shiny, form);
    if (caught) {
        ZUKAN_SAVE_SetLanguageFlag(dex, species, language);
        put(dex, CAUGHT, species, 1);
    }
}

/* replaces: arm9 ZUKAN_SAVE_RegisterCaught */
void new_ZUKAN_SAVE_RegisterCaught(struct Dex *dex, void *mon)
{
    meet(dex, mon, 1);
}

/* replaces: arm9 ZUKAN_SAVE_RegisterSeen */
void new_ZUKAN_SAVE_RegisterSeen(struct Dex *dex, void *mon)
{
    meet(dex, mon, 0);
}

/* replaces: arm9 ZUKAN_SAVE_HasSeenGenderForm */
u32 new_ZUKAN_SAVE_HasSeenGenderForm(struct Dex *dex, u16 species, u32 gender, u32 shiny, u32 form)
{
    u32 bit;

    if (ZUKAN_SAVE_IsInvalidSpecies(species)) {
        return ~0u;
    }
    bit = ZUKAN_SAVE_GetFormBitBase(species);
    if (bit != ~0u) {
        bit = (u16)(bit + form);
        return dex->seenForms[shiny][bit >> 3] >> (bit & 7) & 1;
    }
    if (gender > FEMALE) {
        return test(dex, SEEN + kind(MALE, shiny), species) || test(dex, SEEN + kind(FEMALE, shiny), species);
    }
    return test(dex, SEEN + kind(gender, shiny), species);
}
