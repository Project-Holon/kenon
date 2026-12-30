/* Plates and drives of new types (types.txt `plate` and `drive`). */
#include "kenon.h"

#define FLAME_PLATE 0x12A
#define IRON_PLATE 0x139
#define DOUSE_DRIVE 0x74

u32 bw_type_of_plate(u32 item)
{
    u32 i;

    for (i = 0; item && i < kenon.typeItemCount; i++) {
        if (kenon.typeItems[i].plate == item) {
            return kenon.typeItems[i].type;
        }
    }
    return 0;
}

int bw_type_of_drive(u32 item, u32 *type, u32 *form)
{
    u32 i;

    for (i = 0; item && i < kenon.typeItemCount; i++) {
        if (kenon.typeItems[i].drive == item) {
            *type = kenon.typeItems[i].type;
            *form = kenon.typeItems[i].driveForm;
            return 1;
        }
    }
    return 0;
}

/* eidos's own effects ask for the Fairy type alone. */
int bw_type_by_name(const char *name, u32 length)
{
    return kenon.fairyType ? (int)kenon.fairyType : -1;
}

/* replaces: arm9 POKE_TOOL_GetPlateType */
u32 new_POKE_TOOL_GetPlateType(u32 item)
{
    static const u8 types[] = { 9, 10, 12, 11, 14, 1, 3, 4, 2, 13, 6, 5, 7, 15, 16, 8 };

    return item - FLAME_PLATE <= IRON_PLATE - FLAME_PLATE ? types[item - FLAME_PLATE] : bw_type_of_plate(item);
}

/* replaces: arm9 POKE_TOOL_GetBoxParamIndex */
u32 new_POKE_TOOL_GetBoxParamIndex(u32 item)
{
    u32 type, form;

    if (item - DOUSE_DRIVE < 4) {
        return item - DOUSE_DRIVE + 1;
    }
    return bw_type_of_drive(item, &type, &form) ? form : 0;
}
