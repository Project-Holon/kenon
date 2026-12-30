/*
 * part: rules options
 * map.warp, before a map change starts, as eidos's sdk/mod_event_field.c.
 */
#include "rules.h"

struct GameEvent;

#define DIRECT 1

struct Change {
    void *system, *data, *map;
    u16 zone, spare0E;
    u32 type; /* 0x10: where it goes */
    u16 toZone;
    short exit, dir;
    u16 exitOffset;
    u32 positionType;
    s32 x, y, z;
};
CHECK(change, __builtin_offsetof(struct Change, x) == 0x20);

struct Work {
    struct Change *change;
};

extern int EVENT_MAPCHANGE_ChangeFieldEvent(struct GameEvent *event, int *step, struct Work *work);

/* wraps: ov020 EVENT_MAPCHANGE_ChangeFieldEvent */
int around_EVENT_MAPCHANGE_ChangeFieldEvent(struct GameEvent *event, int *step, struct Work *work)
{
    struct Change *c = work->change;
    int before = *step, result;

    if (*step == 0 && Wants(EVENT_map_warp)) {
        struct Event_map_warp warp = {{0}};
        int direct = c->type == DIRECT;

        warp.zone = c->zone;
        warp.dest_zone = c->toZone;
        if (direct) {
            warp.dest_x = CELL(c->x);
            warp.dest_z = CELL(c->z);
        }
        Fire(EVENT_map_warp, &warp, sizeof warp);
        c->toZone = warp.dest_zone;
        if (!direct && (warp.dest_x != 0 || warp.dest_z != 0)) {
            /* The place itself instead of an exit's number. */
            c->type = DIRECT;
            c->exit = -1;
            c->exitOffset = 0;
            c->positionType = 0;
            c->x = warp.dest_x << 16;
            c->y = 0;
            c->z = warp.dest_z << 16;
        } else if (direct) {
            if (CELL(c->x) != warp.dest_x) {
                c->x = warp.dest_x << 16;
            }
            if (CELL(c->z) != warp.dest_z) {
                c->z = warp.dest_z << 16;
            }
        }
    }
    result = EVENT_MAPCHANGE_ChangeFieldEvent(event, step, work);
    return SameFrame(result, *step != before);
}
