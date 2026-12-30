/*
 * The form of a wild slot from wild_forms.txt: a slot's own field has no
 * number past 30, and none by season. eidos's three functions
 * (patch_ov021_field_encount_form.c) ask the two below.
 */
#include "kenon.h"

#define NONE (-1)
#define SLOTS 12

/* The slots copied last. They are in the caller's frame, and it rolls the
 * Pokemon from them before it returns. */
static const u8 *noted;
static int notedForms[SLOTS];

static int Form(int table, int season, int group, int slot)
{
    const struct WildForm *row = kenon.wildForms;
    int any = NONE;
    u32 i;

    for (i = 0; i < kenon.wildFormCount; i++, row++) {
        if (row->table == table && row->group == group && row->slot == slot) {
            if (row->season == season) {
                return row->form;
            }
            if (row->season == ANY_SEASON) {
                any = row->form;
            }
        }
    }
    return any;
}

void bw_wild_slots_note(const void *slots, int count, int table, int season, int group, int swarm)
{
    int i;

    noted = slots;
    for (i = 0; i < SLOTS; i++) {
        notedForms[i] = i >= count ? NONE : swarm >= 0 ? (i == 0 ? swarm : NONE) : Form(table, season, group, i);
    }
}

int bw_wild_slot_form(const void *slot)
{
    u32 at = (const u8 *)slot - noted;

    return noted != 0 && at < SLOTS * 4 ? notedForms[at / 4] : NONE;
}

/*
 * A wild Pokemon, or one a script gives, is made in form 0, which settles its
 * ability, and gets its form afterwards. In a form a mod adds it has that
 * form's ability (eidos, sdk/mon_form.c); the game's own forms stay as they
 * are.
 */
#define FORM 0x6F
#define SPECIES 5
#define GAME_RECORDS 668 /* the game's own stats records, forms with them */

struct PokemonParam;
struct BoxPokemon;
struct FieldEncount;
struct FieldEncountParam;
struct BattleSetupParam;
struct GameEvent;
struct WildMon { /* EncountMon, 0x14 bytes */
    u16 species, item;
    u8 level, form;
    u8 rest[14];
};
CHECK(wild_mon, sizeof(struct WildMon) == 0x14);
extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 more);
extern void POKE_TOOL_SetPartyValue(struct PokemonParam *mon, u32 field, u32 value);
extern void POKE_TOOL_UpdateAbilityForSpecies(struct BoxPokemon *mon, int species, int before);
extern u32 POKE_PERSONAL_GetFormDataId(u32 species, int form);
extern struct GameEvent *FIELD_ENCOUNT_StartScriptedWild(struct FieldEncount *encount, u16 species, u8 level, u32 flags);
extern void FIELD_ENCOUNT_SetupWildBattle(struct FieldEncount *encount, struct FieldEncountParam *param, struct BattleSetupParam *setup, u16 heap, struct WildMon *mons);

/* call: ov021 FIELD_ENCOUNT_InitWildPokemon POKE_TOOL_SetPartyValue 1 */
/* call: ov010 SCRCMD_PROC_CreateMonFromSpec POKE_TOOL_SetPartyValue 1 */
void new_SetForm(struct PokemonParam *mon, u32 field, u32 form)
{
    POKE_TOOL_SetPartyValue(mon, field, form);
    if (field == FORM && form != 0) {
        u32 species = POKE_TOOL_GetPartyValue(mon, SPECIES, 0);
        u32 record = POKE_PERSONAL_GetFormDataId(species, form);

        if (record != species && record >= GAME_RECORDS) {
            POKE_TOOL_UpdateAbilityForSpecies((struct BoxPokemon *)mon, species, species);
        }
    }
}

/* The script command WildBattle: its form is in bits 9 to 13 of the flags,
 * which the game leaves at 0 (eidos, patch_ov021_field_encount_ability.c). */
static u8 scriptForm;

/* wraps: ov021 FIELD_ENCOUNT_StartScriptedWild */
struct GameEvent *around_FIELD_ENCOUNT_StartScriptedWild(struct FieldEncount *encount, u16 species, u8 level, u32 flags)
{
    scriptForm = flags >> 9 & 0x1F;
    return FIELD_ENCOUNT_StartScriptedWild(encount, species, level, flags);
}

/* call: ov021 FIELD_ENCOUNT_StartScriptedWild FIELD_ENCOUNT_SetupWildBattle 1 */
void new_ScriptedForm(struct FieldEncount *encount, struct FieldEncountParam *param, struct BattleSetupParam *setup, u16 heap, struct WildMon *mons)
{
    mons->form = scriptForm;
    FIELD_ENCOUNT_SetupWildBattle(encount, param, setup, heap, mons);
}
