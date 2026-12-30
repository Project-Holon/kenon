/* What a mod's own code gives the ROM's (mods.c), and takes from it. */
#ifndef MODS_H
#define MODS_H

#include "rules.h"

#define MOD_COMMAND 1000
#define MOD_HAS_COMMAND 1001

struct Mods {
    /* 1 when one of its handlers refused */
    int (*event)(u32 kind, void *event);
    int (*wants)(u32 kind);
    void (*frame)(void);
    /* 1 when the script goes on in the next frame. `at` is past the command's number. */
    int (*command)(void *vm, const u8 **at, u32 command, void *user);
};
extern const struct Mods *mods;

/* How many numbers fit in the save under a name, with the ones it has. */
extern u32 StoreRoom(u32 name);

#endif
