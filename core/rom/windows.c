/*
 * The code for battles and the code for the overworld take turns in one
 * place, as the game's own do (its overlays 93 and 21 share their memory).
 * Each is an overlay of ours that comes with the game's.
 */
#include "kenon.h"

extern int FS_LoadOverlay(int target, u32 id);

#define BATTLE 1
#define FIELD 2

/* place: windows */
u8 windows; /* which of the two the project has */
static u8 shown;

/* call: arm9 GF_OVERLAY_Load FS_LoadOverlay 1 */
int new_LoadOverlayAndOurs(int target, u32 id)
{
    int loaded = FS_LoadOverlay(target, id);
    /* overlay 98 takes the battle's 94 without 93 */
    u8 want = id == 93 || id == 94 ? BATTLE : id == 21 ? FIELD : 0;

    if (loaded && (windows & want) && shown != want) {
        loaded = FS_LoadOverlay(0, want == BATTLE ? 233 : 234);
        shown = loaded ? want : 0;
    }
    return loaded;
}
