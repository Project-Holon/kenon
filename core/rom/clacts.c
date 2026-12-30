/*
 * Move animations with a fifth and a sixth cell actor. Their commands name a
 * slot of four words in the script's work and check nothing: slot 4 would be
 * the attacker's position after them, slot 5 the target's. A battle has room
 * and palettes for six, so the two more have words here, lent to the game's
 * own command while it runs (as eidos does it, stubs/ov/patch_ov094_btlv_effvm.c).
 * A command with a slot past those does nothing.
 */
#include "kenon.h"

struct ScriptVm {
    u32 state[5];
    u8 *next; /* the command's first value */
};

typedef int Command(struct ScriptVm *vm, u8 *work);

extern void *BTLV_EFFECT_GetClact(void);
extern void BTLV_CLACT_ReleaseActor(void *actors, int actor);
extern int BTLV_EFFVM_ReleaseScriptResources(struct ScriptVm *vm, u8 *work);
extern Command BTLV_EFFVM_CmdLoadClactAtPoke, BTLV_EFFVM_CmdStartClactPosTween, BTLV_EFFVM_CmdStartClactScaleTween,
    BTLV_EFFVM_CmdSetClactAnim, BTLV_EFFVM_CmdFadeClactPalette, BTLV_EFFVM_CmdReleaseClact, BTLV_EFFVM_CmdLoadClactFromPoke;

#define GAME 4
#define MORE 2
#define ACTORS(work) ((int *)((work) + 0xCC))
#define RESULT(work) *(int *)((work) + 0x23C)

/* One more than the actor's number, 0 for none. */
static int more[MORE];

static int Run(struct ScriptVm *vm, u8 *work, Command *command, u32 values, u32 loads)
{
    const u8 *b = vm->next;
    u32 slot = b[0] | b[1] << 8 | b[2] << 16 | (u32)b[3] << 24;
    int *word = &ACTORS(work)[slot], *own = &more[slot - GAME], lent, result;

    if (slot < GAME) {
        return command(vm, work);
    }
    if (slot >= GAME + MORE) {
        vm->next += 4 * values;
        return RESULT(work);
    }
    lent = *word;
    if (!loads) { /* a loading one reads the two positions first */
        *word = *own - 1;
    }
    result = command(vm, work);
    *own = *word + 1;
    *word = lent;
    return result;
}

/* wraps: ov094 BTLV_EFFVM_CmdLoadClactAtPoke */
int around_BTLV_EFFVM_CmdLoadClactAtPoke(struct ScriptVm *vm, u8 *work)
{
    return Run(vm, work, BTLV_EFFVM_CmdLoadClactAtPoke, 7, 1);
}

/* wraps: ov094 BTLV_EFFVM_CmdStartClactPosTween */
int around_BTLV_EFFVM_CmdStartClactPosTween(struct ScriptVm *vm, u8 *work)
{
    return Run(vm, work, BTLV_EFFVM_CmdStartClactPosTween, 7, 0);
}

/* wraps: ov094 BTLV_EFFVM_CmdStartClactScaleTween */
int around_BTLV_EFFVM_CmdStartClactScaleTween(struct ScriptVm *vm, u8 *work)
{
    return Run(vm, work, BTLV_EFFVM_CmdStartClactScaleTween, 7, 0);
}

/* wraps: ov094 BTLV_EFFVM_CmdSetClactAnim */
int around_BTLV_EFFVM_CmdSetClactAnim(struct ScriptVm *vm, u8 *work)
{
    return Run(vm, work, BTLV_EFFVM_CmdSetClactAnim, 2, 0);
}

/* wraps: ov094 BTLV_EFFVM_CmdFadeClactPalette */
int around_BTLV_EFFVM_CmdFadeClactPalette(struct ScriptVm *vm, u8 *work)
{
    return Run(vm, work, BTLV_EFFVM_CmdFadeClactPalette, 5, 0);
}

/* wraps: ov094 BTLV_EFFVM_CmdReleaseClact */
int around_BTLV_EFFVM_CmdReleaseClact(struct ScriptVm *vm, u8 *work)
{
    return Run(vm, work, BTLV_EFFVM_CmdReleaseClact, 1, 0);
}

/* wraps: ov094 BTLV_EFFVM_CmdLoadClactFromPoke */
int around_BTLV_EFFVM_CmdLoadClactFromPoke(struct ScriptVm *vm, u8 *work)
{
    return Run(vm, work, BTLV_EFFVM_CmdLoadClactFromPoke, 6, 1);
}

/* wraps: ov094 BTLV_EFFVM_ReleaseScriptResources */
int around_BTLV_EFFVM_ReleaseScriptResources(struct ScriptVm *vm, u8 *work)
{
    u32 i;

    for (i = 0; i < MORE; i++) {
        if (more[i] != 0) {
            BTLV_CLACT_ReleaseActor(BTLV_EFFECT_GetClact(), more[i] - 1);
            more[i] = 0;
        }
    }
    return BTLV_EFFVM_ReleaseScriptResources(vm, work);
}
