/*
 * TMs a project adds (machine_items.txt, eidos sdk/machines.c). TM96 and up
 * are items past the game's. Their place in a Pokemon's list of machines is
 * after HM06.
 */
#include "kenon.h"

struct BagSlot {
    u16 item, count;
};

extern const u16 g_0209EAA0[MACHINES];
extern void MYITEM_SAVEDATA_ClearEmptyQuantities(struct BagSlot *slots, u32 count);
extern void MYITEM_SAVEDATA_SwapSlots(struct BagSlot *a, struct BagSlot *b);

#define NOT_ONE 0xFF

static u32 Machine(u32 item)
{
    u32 i;

    if (item >= 328 && item <= 425) { /* TM01 to TM92, HM01 to HM06 */
        return item < 420 ? item - 328 : item - 420 + 95;
    }
    if (item >= 618 && item <= 620) { /* TM93 to TM95 */
        return item - 618 + 92;
    }
    for (i = 0; i < kenon.machineCount; i++) {
        if (item != 0 && kenon.machines[i].item == item) {
            return MACHINES + i;
        }
    }
    return NOT_ONE;
}

/* replaces: arm9 FILE_UTIL_GetId */
u32 new_FILE_UTIL_GetId(u32 item)
{
    return Machine(item);
}

/* replaces: arm9 FILE_UTIL_IsMachineItem */
u32 new_FILE_UTIL_IsMachineItem(u32 item)
{
    return Machine(item) != NOT_ONE;
}

/* replaces: arm9 FILE_UTIL_GetMachineMove */
u16 new_FILE_UTIL_GetMachineMove(u16 item)
{
    u32 machine = Machine(item);

    if (machine >= MACHINES) {
        return machine == NOT_ONE ? 0 : kenon.machines[machine - MACHINES].move;
    }
    /* The game's table is in the order of the items. */
    return g_0209EAA0[item >= 618 ? item - 618 + 98 : item - 328];
}

/* The Bag's order: the TMs by number, then the HMs, then the rest. */
static u32 Order(u32 item)
{
    u32 machine = Machine(item);

    return machine >= 95 && machine < MACHINES ? machine + 100 : machine == NOT_ONE ? 0x1000 : machine;
}

/* replaces: arm9 MYITEM_SAVEDATA_SortPocketByItemOrder */
void new_MYITEM_SAVEDATA_SortPocketByItemOrder(struct BagSlot *slots, u32 count)
{
    u32 i, j;

    MYITEM_SAVEDATA_ClearEmptyQuantities(slots, count);
    for (i = 0; i + 1 < count; i++) {
        for (j = i + 1; j < count; j++) {
            if (slots[i].count == 0 || (slots[j].count != 0 && Order(slots[i].item) > Order(slots[j].item))) {
                MYITEM_SAVEDATA_SwapSlots(&slots[i], &slots[j]);
            }
        }
    }
}

/* The number of a TM in the Bag, and in a shop. */
u32 bw_machine_bag_number(u32 machine)
{
    return machine >= MACHINES ? machine - 5 : machine + 1;
}

u32 bw_machine_shop_number(u32 item)
{
    u32 machine = Machine(item);

    return item > 626 && machine != NOT_ONE ? machine - 5 : item - 327;
}
