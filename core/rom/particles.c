/*
 * Particle files of battle effects past the game's sizes. The game gives
 * every file a buffer of 0x4800 bytes with 24 emitters and 200 particles, and
 * checks nothing. The exporter works out what each of the project's files
 * needs (eidos sdk/move_anims.c). A file the battle has no room for does not
 * play.
 */
#include "kenon.h"

extern int BTLV_EFFVM_AllocEmitterSlot(void *work, int file, int *slot);
extern void *GFL_HEAP_Alloc(u16 heap, u32 size, u32 clear, const char *name, u16 line);
extern u32 GFL_HEAP_GetAllocatableSize(u32 heap);
extern void *PARTICLE_CreateSystem(void *buffer, u32 size, u32 camera, u32 a, u32 b, u32 c, u32 heap);
extern void *SPL_EMITTER_CreateManager(void *(*alloc)(u32), u16 emitters, u16 particles, u16 a, u16 b, u16 c);

/* What the game's allocator adds to each of the four blocks a file takes. */
#define HEAD 0x30
#define HEAP(work) *(u16 *)((char *)(work) + 0x238)

static const struct Particles *loading;

/* call: ov094 BTLV_EFFVM_CmdLoadParticleResource BTLV_EFFVM_AllocEmitterSlot 1 */
int new_ParticleSlot(void *work, int file, int *slot)
{
    u32 i;

    loading = 0;
    for (i = 0; i < kenon.particleCount; i++) {
        if (kenon.particles[i].file == file) {
            loading = &kenon.particles[i];
            if (GFL_HEAP_GetAllocatableSize((HEAP(work) & 0x7FFF) | 0x8000) < loading->size + loading->more + HEAD * 4) {
                loading = 0;
                return 0; /* the script's other commands pass over a file that is not there */
            }
        }
    }
    i = BTLV_EFFVM_AllocEmitterSlot(work, file, slot);
    if (i != 1) {
        loading = 0;
    }
    return i;
}

/* call: ov094 BTLV_EFFVM_CmdLoadParticleResource GFL_HEAP_Alloc 1 */
void *new_ParticleBuffer(u16 heap, u32 size, u32 clear, const char *name, u16 line)
{
    return GFL_HEAP_Alloc(heap, loading ? loading->size : size, clear, name, line);
}

/* call: ov094 BTLV_EFFVM_CmdLoadParticleResource PARTICLE_CreateSystem 1 */
void *new_ParticleSystem(void *buffer, u32 size, u32 camera, u32 a, u32 b, u32 c, u32 heap)
{
    void *system = PARTICLE_CreateSystem(buffer, loading ? loading->size : size, camera, a, b, c, heap);

    loading = 0;
    return system;
}

/* call: arm9 PARTICLE_CreateSystem SPL_EMITTER_CreateManager 1 */
void *new_ParticlePools(void *(*alloc)(u32), u16 emitters, u16 particles, u16 a, u16 b, u16 c)
{
    if (loading) {
        emitters = loading->emitters;
        particles = loading->particles;
    }
    return SPL_EMITTER_CreateManager(alloc, emitters, particles, a, b, c);
}
