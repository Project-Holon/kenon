/*
 * New types: the matchups, the icons, and what eidos's screens for them
 * (tools/rom-code.py, EIDOS) ask for. core/src/romtypes.rs makes the files.
 *
 * eidos gives an added type's icon its colours while the game runs. In a ROM
 * the colours are in the icons' palette file, in the places of its third row
 * the game leaves free, so nothing is left to do for a screen.
 */
#include "kenon.h"

#define GAME_TYPES 17
#define ICON_ARCHIVE 0x53
#define ICON_FIRST 0x22
#define ADDED_ROW 2

u32 bw_type_count(void)
{
    return kenon.typeCount ? kenon.typeCount : 17;
}

int bw_types_added(void)
{
    return 1;
}

static u32 cell(u32 attacker, u32 defender)
{
    return kenon.typeChart[attacker * kenon.typeCount + defender];
}

enum { AFFINITY_NONE, AFFINITY_QUARTER, AFFINITY_HALF, AFFINITY_NORMAL, AFFINITY_DOUBLE };

/* replaces: ov093 BTL_CALC_GetTypeAffinity */
int new_BTL_CALC_GetTypeAffinity(u32 attacker, u32 defender)
{
    if (attacker >= kenon.typeCount || defender >= kenon.typeCount) {
        return AFFINITY_NORMAL;
    }
    switch (cell(attacker, defender)) {
    case 2:
        return AFFINITY_HALF;
    case 4:
        return AFFINITY_NORMAL;
    case 8:
        return AFFINITY_DOUBLE;
    }
    return AFFINITY_NONE;
}

/* replaces: ov093 BTL_CALC_ListResistingTypes */
u8 new_BTL_CALC_ListResistingTypes(u32 attacker, u8 *types)
{
    u32 count = 0, defender;

    for (defender = 0; defender < kenon.typeCount; defender++) {
        if (attacker < kenon.typeCount && cell(attacker, defender) <= 2) {
            types[count++] = defender;
        }
    }
    return count;
}

/* both: arm9 APP_ICON_GetTypePaletteOffset APP_ICON_GetTypeCellFileId
 * One function for the two, which are too short for a jump each. */
u32 new_TypeIcon(u32 type, u32 file)
{
    static const u8 rows[GAME_TYPES] = { 0, 0, 1, 1, 0, 0, 2, 1, 0, 0, 1, 2, 0, 1, 1, 2, 0 };

    if (type >= kenon.typeCount) {
        type = 0;
    }
    if (type < GAME_TYPES) {
        return file ? type + ICON_FIRST : rows[type];
    }
    return file ? kenon.typeLooks[type - GAME_TYPES].icon : ADDED_ROW;
}

u32 bw_type_label_member(u32 type)
{
    if (type < GAME_TYPES || type >= kenon.typeCount || kenon.typeLooks[type - GAME_TYPES].label == 0xFFFF) {
        return ~0u;
    }
    return kenon.typeLooks[type - GAME_TYPES].label;
}

/* An added type's icon on an actor the screen made for another type. */
extern void *ARC_TOOL_CreateHandle(u32 archive, u32 heap);
extern void ARC_TOOL_DeleteHandle(void *handle);
extern int CLACT_RegisterCharacter(void *archive, u32 file, u32 packed, u32 screen, u16 heap);
extern void CLACT_ReleaseCharacter(u32 character);

#define PICTURES 16

static struct Picture {
    const void *owner;
    u32 type;
    int character;
} pictures[PICTURES];

int bw_type_icon_char(const void *owner, u32 type, u16 heap, u32 screen)
{
    struct Picture *p, *free = 0;
    void *archive;

    for (p = pictures; p < pictures + PICTURES; p++) {
        if (p->owner == owner && p->type == type) {
            return p->character;
        }
        if (!p->owner && !free) {
            free = p;
        }
    }
    if (!free) {
        return -1;
    }
    archive = ARC_TOOL_CreateHandle(ICON_ARCHIVE, heap);
    free->character = CLACT_RegisterCharacter(archive, new_TypeIcon(type, 1), 0, screen, heap);
    ARC_TOOL_DeleteHandle(archive);
    free->owner = free->character >= 0 ? owner : 0;
    free->type = type;
    return free->character;
}

void bw_type_icon_chars_release(const void *owner)
{
    struct Picture *p;

    for (p = pictures; p < pictures + PICTURES; p++) {
        if (p->owner && p->owner == owner) {
            CLACT_ReleaseCharacter(p->character);
            p->owner = 0;
        }
    }
}

void bw_type_screen_push(const void *owner, int engine, int base, int row, void *fade, int bank, u16 rows)
{
}

void bw_type_screen_ensure(const void *owner, int engine, int base, int row, void *fade, int bank, u16 rows)
{
}

void bw_type_screen_select(const void *owner)
{
}

void bw_type_screen_pop(const void *owner)
{
}

/* TM96 on come after the HMs. */
/* Only eidos's own interface asks. */
void bw_ui_forget_refused(int result)
{
}
