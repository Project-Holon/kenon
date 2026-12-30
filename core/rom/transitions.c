/*
 * part: options
 * Map transitions, as eidos's setting (sdk/field_fade.c): fast steps the fade
 * through a door four times as fast and goes on in the same frame wherever the
 * game's events only wait for the next one, seamless also turns the fades to
 * black into the door's.
 */
#include "kenon.h"

struct FieldMap;
struct GameEvent;
struct GameSystem;
struct Proc;

struct Fade {
    void *system;
    struct FieldMap *map;
    int effect, kind, speed, skipWait, restore;
    int left; /* of 16 */
};
struct Entry {
    void *base, *system, *data;
    struct FieldMap *map;
};
struct Ground {
    struct Entry *entry;
    u8 rest[0x34];
    int chain; /* 0x38: a step that does not wait runs the next one at once */
};
CHECK(ground, __builtin_offsetof(struct Fade, left) == 0x1C && __builtin_offsetof(struct Ground, chain) == 0x38);

enum { ORIGINAL, FAST, SEAMLESS };
enum { FADE_BLEND = 1 };
enum { GROUND_HIDE = 0, GROUND_WAIT_CAMERA = 9 };
enum { BLACK = 0, DOOR = 2 };
#define AGAIN 0x21 /* GAME_EVENT_Control runs the event once more in this frame */
#define LEVELS 4
#define MOST_STEPS 64

extern void *GAME_EVENT_GetWork(struct GameEvent *event);
extern int EVENT_FIELDMAP_CONTROL_RunDefaultFadeIn(struct GameEvent *event, int *step, struct Fade *fade);
extern u32 EVENT_FIELDMAP_CONTROL_LookupExitEffect(int from, int to);
extern u32 EVENT_FIELDMAP_CONTROL_LookupEntranceEffect(int from, int to);
extern int FIELD_GROUND_ANIME_MainA(struct GameEvent *event, int *step, struct Ground *work);
extern struct GameEvent *FIELD_GROUND_ANIME_CreateB(struct Entry *entry);
extern void *FIELDMAP_GetCamera(struct FieldMap *map);
extern void FIELD_CAMERA_StopDelay(void *camera, int unused);
extern int FIELDMAP_ProcMain(struct Proc *proc, int *step, struct GameSystem *system, struct FieldMap **work);
extern int FIELDMAP_IsReady(struct FieldMap *map);

/* What an event gives after a step (warps.c too). */
int SameFrame(int result, int moved)
{
    return result == 0 && moved && OptionValue(OPTION_TRANSITIONS) != ORIGINAL ? AGAIN : result;
}

/* wraps: ov021 EVENT_FIELDMAP_CONTROL_RunDefaultFadeIn */
int around_EVENT_FIELDMAP_CONTROL_RunDefaultFadeIn(struct GameEvent *event, int *step, struct Fade *fade)
{
    int before = *step, result;

    if (before == FADE_BLEND && fade->left > 0 && OptionValue(OPTION_TRANSITIONS) != ORIGINAL) {
        fade->left = fade->left > LEVELS ? fade->left - LEVELS + 1 : 1; /* the game takes one more */
    }
    result = EVENT_FIELDMAP_CONTROL_RunDefaultFadeIn(event, step, fade);
    return SameFrame(result, *step != before && *step > FADE_BLEND);
}

/* Whether a change's two fades are plain and become the door's. */
static int Seamless(int from, int to)
{
    u32 leave = EVENT_FIELDMAP_CONTROL_LookupExitEffect(from, to), enter = EVENT_FIELDMAP_CONTROL_LookupEntranceEffect(from, to);

    return OptionValue(OPTION_TRANSITIONS) == SEAMLESS && (leave == BLACK || leave == DOOR) && (enter == BLACK || enter == DOOR);
}

/* wraps: ov021 EVENT_FIELDMAP_CONTROL_LookupExitEffect */
u32 around_EVENT_FIELDMAP_CONTROL_LookupExitEffect(int from, int to)
{
    return Seamless(from, to) ? DOOR : EVENT_FIELDMAP_CONTROL_LookupExitEffect(from, to);
}

/* wraps: ov021 EVENT_FIELDMAP_CONTROL_LookupEntranceEffect */
u32 around_EVENT_FIELDMAP_CONTROL_LookupEntranceEffect(int from, int to)
{
    return Seamless(from, to) ? DOOR : EVENT_FIELDMAP_CONTROL_LookupEntranceEffect(from, to);
}

/* Coming in: the camera's lag is dropped, not waited for in the dark. The
 * first step hides the player, which takes the frame after it: the fade that
 * follows stops the field. */
/* wraps: ov021 FIELD_GROUND_ANIME_MainA */
int around_FIELD_GROUND_ANIME_MainA(struct GameEvent *event, int *step, struct Ground *work)
{
    int before = *step, result;

    if (before == GROUND_WAIT_CAMERA && OptionValue(OPTION_TRANSITIONS) != ORIGINAL) {
        FIELD_CAMERA_StopDelay(FIELDMAP_GetCamera(work->entry->map), 0);
    }
    result = FIELD_GROUND_ANIME_MainA(event, step, work);
    return SameFrame(result, *step != before && before != GROUND_HIDE);
}

/* wraps: ov021 FIELD_GROUND_ANIME_CreateB */
struct GameEvent *around_FIELD_GROUND_ANIME_CreateB(struct Entry *entry)
{
    struct GameEvent *event = FIELD_GROUND_ANIME_CreateB(entry);

    if (OptionValue(OPTION_TRANSITIONS) != ORIGINAL) {
        ((struct Ground *)GAME_EVENT_GetWork(event))->chain = 1;
    }
    return event;
}

/* A field is built and taken down in one frame, not a step a frame. */
/* wraps: ov021 FIELDMAP_ProcMain */
int around_FIELDMAP_ProcMain(struct Proc *proc, int *step, struct GameSystem *system, struct FieldMap **work)
{
    int steps, result;

    for (steps = 0; steps < MOST_STEPS; steps++) {
        result = FIELDMAP_ProcMain(proc, step, system, work);
        if (result != 0 || FIELDMAP_IsReady(*work) || OptionValue(OPTION_TRANSITIONS) == ORIGINAL) {
            return result;
        }
    }
    return 0;
}
