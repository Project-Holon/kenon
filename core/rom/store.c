/*
 * part: dex rules
 * The Pokedex's block when it is larger than the game's, and what a mod's
 * rules and settings keep in the save, at its end.
 *
 * Each number has its name (romrules.rs, `name`) and a key. A name that is not
 * there is 0, and 0 takes no room. So a later export may have other rules, in
 * another order, and reads the same save.
 */
#include "mods.h"

#define DEX_BLOCK 0x37
#define STORE_SIZE 0x1800u /* STORE in romsave.rs, with the four bytes behind the block */
#define ENTRIES (STORE_SIZE / sizeof(struct Entry) - 1)

struct Entry {
    u32 name; /* 0: free */
    s32 key, value;
};

extern void *sMsgSpeedSaveControl;
extern void *SAVE_CONTROL_GetBlock(void *save, u32 block);
extern u32 ZUKAN_SAVE_GetSize(void);
extern void MI_CpuFill8(void *at, u8 value, u32 size);

/* replaces: arm9 ZUKAN_SAVE_Init */
void new_ZUKAN_SAVE_Init(u32 *dex)
{
    MI_CpuFill8(dex, 0, ZUKAN_SAVE_GetSize());
    *dex = 0xBEEFCAFE;
}

void *SaveBlock(u32 block)
{
    return sMsgSpeedSaveControl != 0 ? SAVE_CONTROL_GetBlock(sMsgSpeedSaveControl, block) : 0;
}

static struct Entry *All(void)
{
    u8 *dex = kenon.keepsStore ? SaveBlock(DEX_BLOCK) : 0;

    return dex != 0 ? (struct Entry *)(dex + ZUKAN_SAVE_GetSize() + 4 - STORE_SIZE) : 0;
}

static struct Entry *Find(u32 name, s32 key)
{
    struct Entry *all = All(), *space = 0;
    u32 i;

    for (i = 0; all != 0 && i < ENTRIES; i++) {
        if (all[i].name == name && all[i].key == key) {
            return &all[i];
        }
        if (all[i].name == 0 && space == 0) {
            space = &all[i];
        }
    }
    return space;
}

u32 StoreRoom(u32 name)
{
    const struct Entry *all = All();
    u32 i, room = 0;

    for (i = 0; all != 0 && i < ENTRIES; i++) {
        room += all[i].name == 0 || all[i].name == name;
    }
    return room;
}

s32 StoreRead(u32 name, s32 key)
{
    const struct Entry *e = Find(name, key);

    return e != 0 && e->name != 0 ? e->value : 0;
}

/* 0 when the store is full. */
int StoreWrite(u32 name, s32 key, s32 value)
{
    struct Entry *e = Find(name, key);

    if (e == 0) {
        return value == 0;
    }
    e->name = value != 0 ? name : 0;
    e->key = key;
    e->value = value;
    return 1;
}
