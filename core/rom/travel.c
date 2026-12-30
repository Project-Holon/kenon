/*
 * part: rules
 * game.new, save.load and route.change, as eidos's sdk/mod_event_v6.c and
 * mod_event_field.c.
 */
#include "rules.h"

struct FieldMap;
struct GameData;
struct GameEvent;
struct GameSystem;

enum { NEW_GAME, CONTINUE };
enum { BY_WARP, ON_FOOT };

extern struct GameEvent *EVENT_MAPCHANGE_CreateByMode(struct GameSystem *system, const u32 *start);
extern void FIELD_MAP_CHANGE_SetupZone(struct GameData *game, u32 zone);
extern void FIELDMAP_ChangeZone(struct FieldMap *map);
extern u8 GAME_DATA_GetSeason(const struct GameData *game);

static u16 last;

/* leaves: save_load state_in_step */
/* wraps: all EVENT_MAPCHANGE_CreateByMode */
struct GameEvent *around_EVENT_MAPCHANGE_CreateByMode(struct GameSystem *system, const u32 *start)
{
    last = 0;
    if (*start == NEW_GAME) {
        struct Event_game_new e = {{0}};

        Fire(EVENT_game_new, &e, sizeof e);
    } else if (*start == CONTINUE) {
        struct Event_save_load e = {{0}};

        e.play_seconds = StateRead(STATE_play_seconds, 0, 0);
        e.zone = StateRead(STATE_zone, 0, 0);
        Fire(EVENT_save_load, &e, sizeof e);
    }
    return EVENT_MAPCHANGE_CreateByMode(system, start);
}

static void Changes(u32 zone, u32 how)
{
    struct Event_route_change e = {{0}};

    e.zone = zone;
    e.prev_zone = last;
    e.season = GAME_DATA_GetSeason(GameNow());
    e.how = how;
    last = zone;
    Fire(EVENT_route_change, &e, sizeof e);
}

/* wraps: all FIELD_MAP_CHANGE_SetupZone */
void around_FIELD_MAP_CHANGE_SetupZone(struct GameData *game, u32 zone)
{
    Changes(zone, BY_WARP);
    FIELD_MAP_CHANGE_SetupZone(game, zone);
}

/* wraps: ov021 FIELDMAP_ChangeZone */
void around_FIELDMAP_ChangeZone(struct FieldMap *map)
{
    FIELDMAP_ChangeZone(map);
    Changes(StateRead(STATE_zone, 0, 0), ON_FOOT);
}
