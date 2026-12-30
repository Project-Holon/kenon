/*
 * ParticleColor, a command eidos adds to battle animations: what a loaded
 * particle file draws takes a color, from then until the file goes. The ROM
 * has it as the game's empty command 38, NoOp4Words, with MARK first
 * (core/src/effscript.rs `for_rom`).
 */
#include "kenon.h"

struct ScriptVm;

extern u32 VM_GetU32(struct ScriptVm *vm);
extern u32 BTLV_EFFVM_ResolveParticleKey(u8 *work, u32 key);
extern int BTLV_EFFVM_FindEmitterSlot(u8 *work, int key);
extern u32 WAZA_TOOL_GetParam(u32 move, u32 param);
extern u8 *PARTICLE_StartEffectWithCallback(void *system, int effect, void (*callback)(void *), void *argument);
extern void PARTICLE_DeleteSystem(void *system);

#define MARK 0x544E4954u
#define SYSTEMS 16
#define MOVE_END 0x231
#define TYPE 0
#define SYSTEM(work, slot) *(void **)((work) + 0x0C + 4 * (slot))
#define VARIANT(work) (work)[0x249]
#define EFFECT(work) *(u16 *)((work) + 0x258)
#define RESULT(work) *(int *)((work) + 0x23C)
#define FIRST(system) (*(struct Manager **)(system))->first
#define COLOR(emitter) *(u16 *)((emitter) + 0x72)

struct Manager {
    void *alloc;
    u8 *first; /* each emitter begins with the next one's address */
};

static struct {
    void *system;
    u16 color;
} tints[SYSTEMS];

/* replaces: ov094 BTLV_EFFVM_CmdNop4 */
int new_BTLV_EFFVM_CmdNop4(struct ScriptVm *vm, u8 *work)
{
    u32 mark = VM_GetU32(vm), key = VM_GetU32(vm), source = VM_GetU32(vm), value = VM_GetU32(vm);
    int slot;
    u8 *emitter;

    if (mark != MARK || source > 3) {
        return RESULT(work);
    }
    slot = BTLV_EFFVM_FindEmitterSlot(work, BTLV_EFFVM_ResolveParticleKey(work, key));
    if (slot < 0 || slot >= SYSTEMS || SYSTEM(work, slot) == 0) {
        return RESULT(work);
    }
    if (source != 0) {
        if (source == 1) {
            value = VARIANT(work);
        } else if (source == 3) {
            value = EFFECT(work) < MOVE_END ? WAZA_TOOL_GetParam(shownMove, TYPE) : 0;
        }
        value = value < kenon.tintCount ? kenon.tints[value] : 0x7FFF;
    }
    tints[slot].system = SYSTEM(work, slot);
    tints[slot].color = value & 0x7FFF;
    for (emitter = FIRST(SYSTEM(work, slot)); emitter != 0; emitter = *(u8 **)emitter) {
        COLOR(emitter) = tints[slot].color;
    }
    return RESULT(work);
}

/* The new emitter is the first. The game returns none for one that ends by
 * itself. */
/* wraps: ov094 PARTICLE_StartEffectWithCallback */
u8 *around_PARTICLE_StartEffectWithCallback(void *system, int effect, void (*callback)(void *), void *argument)
{
    u8 *emitter = PARTICLE_StartEffectWithCallback(system, effect, callback, argument);
    u32 i;

    for (i = 0; i < SYSTEMS; i++) {
        if (tints[i].system == system && FIRST(system) != 0) {
            COLOR(FIRST(system)) = tints[i].color;
        }
    }
    return emitter;
}

/* wraps: ov094 PARTICLE_DeleteSystem */
void around_PARTICLE_DeleteSystem(void *system)
{
    u32 i;

    for (i = 0; i < SYSTEMS; i++) {
        if (tints[i].system == system) {
            tints[i].system = 0;
        }
    }
    PARTICLE_DeleteSystem(system);
}
