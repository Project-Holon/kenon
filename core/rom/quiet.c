/*
 * part: rules
 * What waits for a quiet moment in the field, where the player stands still and
 * nothing else runs: rules' texts (message.c) and the Pokemon they release or
 * move (moves.c). As eidos's EVENT_MOD_MESSAGE. And its two events of moving
 * around, player.step and map.warp.
 */
#include "rules.h"

struct FieldMap;
struct FieldPlayer;
struct GameEvent;
struct GameSystem;
struct Mmdl;
struct MmdlSys;
struct MsgBg {
    u16 heap;
};
struct Strbuf;

extern struct GameEvent *FIELD_EVENT_CHECK_RunGrid(struct GameSystem *system, struct FieldMap *map);
extern struct GameEvent *FIELD_EVENT_CHECK_RunRail(struct GameSystem *system, struct FieldMap *map);
extern struct GameEvent *GAME_EVENT_Create(struct GameSystem *system, struct GameEvent *parent, int (*run)(struct GameEvent *, int *, void *), u32 size);
extern struct GameSystem *GAME_EVENT_GetGameSystem(struct GameEvent *event);
extern struct FieldMap *GAMESYSTEM_GetFieldMap(struct GameSystem *system);
extern struct MmdlSys *FIELDMAP_GetMmdlSys(struct FieldMap *map);
extern struct MsgBg *FIELDMAP_GetMsgBg(struct FieldMap *map);
extern struct Mmdl *FLDMMDL_SysSearchPlayer(struct MmdlSys *models);
extern void FLDMMDL_SysPauseMove(struct MmdlSys *models);
extern void FLDMMDL_SysResumeMove(struct MmdlSys *models);
extern int FLDMMDL_CheckEndAcmd(struct Mmdl *model);
extern int FLDMMDL_CheckMoveBitMove(struct Mmdl *model);
extern struct GfFont *FIELD_MSGBG_GetFont(struct MsgBg *background);
extern void *FIELD_MSGBG_CreatePlainWin(struct MsgBg *background, void *texts, u32 type, u16 x, u16 y, u16 width, u16 height);
extern int FIELD_MSGBG_DeletePlainWin(void *window);
extern void FIELD_MSGBG_ClearPlainWin(void *window);
extern void FIELD_MSGBG_PlainWinPrintStream(void *window, u32 x, u16 y, struct Strbuf *text);
extern u32 FIELD_MSGBG_PlainWinMain(void *window);
extern void FIELD_MSGBG_PlainWinDrawCursor(void *window);
extern struct Strbuf *STRBUF_Create(u32 capacity, u32 heap);
extern void STRBUF_SetStringN(struct Strbuf *text, const u16 *from, u32 count);
extern void STRBUF_Delete(struct Strbuf *text);
extern struct FieldMenuFunc *FIELD_MSGBG_CreateYesNoMenu(struct MsgBg *background, u32 cursor);
extern int FIELD_MSGBG_YesNoMenuMain(struct FieldMenuFunc *menu);
extern int FIELD_MSGBG_DeleteMenuFunc(struct FieldMenuFunc *menu);
extern u32 KEY_GetTrg(void);
extern void GFL_USE_PlaySeDefaultVolume(u32 sound);

enum { X = 1, Y = 0x13, WIDTH = 0x1E, HEIGHT = 4, MARGIN = 8, A_OR_B = 3, NEXT = 0x547 };
enum { BEFORE_CHOICE = 8, YES = 0, OPEN_STILL = 2 }; /* as a script's question */
enum { LOCK, OPEN, PRINT, KEY, WAIT, CHOICE };

struct Shown {
    void *window;
    struct Strbuf *text;
    struct FieldMenuFunc *choice;
    u32 wait;
};

static int Show(struct GameEvent *event, int *step, void *work)
{
    int answer;
    struct Shown *s = work;
    struct FieldMap *map = GAMESYSTEM_GetFieldMap(GAME_EVENT_GetGameSystem(event));
    struct MsgBg *background = FIELDMAP_GetMsgBg(map);
    u16 units[MESSAGE];

    switch (*step) {
    case LOCK:
        FLDMMDL_SysPauseMove(FIELDMAP_GetMmdlSys(map));
        s->text = STRBUF_Create(MESSAGE, background->heap);
        s->window = FIELD_MSGBG_CreatePlainWin(background, 0, 0, X, Y, WIDTH, HEIGHT);
        *step = OPEN;
        break;
    case OPEN:
        if (!MessageWaits(ANY_STEP)) {
            FIELD_MSGBG_DeletePlainWin(s->window);
            STRBUF_Delete(s->text);
            FLDMMDL_SysResumeMove(FIELDMAP_GetMmdlSys(map));
            return 1;
        }
        MessageTake(FIELD_MSGBG_GetFont(background), WIDTH * 8 - MARGIN, units);
        STRBUF_SetStringN(s->text, units, MESSAGE);
        FIELD_MSGBG_ClearPlainWin(s->window);
        FIELD_MSGBG_PlainWinPrintStream(s->window, MARGIN, 0, s->text);
        *step = PRINT;
        break;
    case PRINT:
        if (FIELD_MSGBG_PlainWinMain(s->window) == 1) {
            *step = MessageAsked() ? WAIT : KEY;
            s->wait = BEFORE_CHOICE;
        }
        break;
    case WAIT:
        if (s->wait-- == 0) {
            s->choice = FIELD_MSGBG_CreateYesNoMenu(background, 0);
            *step = CHOICE;
        }
        break;
    case CHOICE:
        answer = FIELD_MSGBG_YesNoMenuMain(s->choice);
        if (answer != OPEN_STILL) {
            FIELD_MSGBG_DeleteMenuFunc(s->choice);
            MessageAnswer(answer == YES);
            *step = OPEN;
        }
        break;
    case KEY:
        if (KEY_GetTrg() & A_OR_B) {
            GFL_USE_PlaySeDefaultVolume(NEXT);
            *step = OPEN;
        } else {
            FIELD_MSGBG_PlainWinDrawCursor(s->window);
        }
        break;
    }
    return 0;
}

/* What starts after the game had nothing to start. */
static struct GameEvent *Quiet(struct GameEvent *event, struct GameSystem *system, struct FieldMap *map)
{
    struct Mmdl *player;

    if (event != 0) {
        return event;
    }
    MovesNow();
    if (!MessageWaits(ANY_STEP)) {
        return 0;
    }
    player = FLDMMDL_SysSearchPlayer(FIELDMAP_GetMmdlSys(map));
    if (player == 0 || !FLDMMDL_CheckEndAcmd(player) || FLDMMDL_CheckMoveBitMove(player)) {
        return 0;
    }
    return GAME_EVENT_Create(system, 0, Show, sizeof(struct Shown));
}

/* A map walked on tiles, and one walked on rails. A map with both asks one of
 * the two. */
/* wraps: ov021 FIELD_EVENT_CHECK_RunGrid */
struct GameEvent *around_FIELD_EVENT_CHECK_RunGrid(struct GameSystem *system, struct FieldMap *map)
{
    return Quiet(FIELD_EVENT_CHECK_RunGrid(system, map), system, map);
}

/* wraps: ov021 FIELD_EVENT_CHECK_RunRail */
struct GameEvent *around_FIELD_EVENT_CHECK_RunRail(struct GameSystem *system, struct FieldMap *map)
{
    return Quiet(FIELD_EVENT_CHECK_RunRail(system, map), system, map);
}

struct Input {
    u8 spare00[0x10];
    u16 zone;
    u8 spare12[6];
    struct FieldPlayer *player; /* 0x18 */
    u8 spare1C[8];
    u16 dir; /* 0x24 */
    u8 spare26[0x16];
    u32 flags; /* 0x3C */
};
CHECK(input, sizeof(struct Input) == 0x40);
#define WALKED 4

extern struct GameEvent *FIELD_EVENT_CHECK_CheckStepEvents(struct Input *input, struct FieldMap *map);
extern void FIELD_PLAYER_GetPos(struct FieldPlayer *player, s32 *position);

/* The game asks in every frame. An event is one step.
 * leaves: player_step mode */
/* wraps: ov021 FIELD_EVENT_CHECK_CheckStepEvents */
struct GameEvent *around_FIELD_EVENT_CHECK_CheckStepEvents(struct Input *input, struct FieldMap *map)
{
    if (input->flags & WALKED && Wants(EVENT_player_step)) {
        struct Event_player_step step = {{0}};
        s32 at[3];

        FIELD_PLAYER_GetPos(input->player, at);
        step.zone = input->zone;
        step.x = CELL(at[0]);
        step.y = CELL(at[1]);
        step.z = CELL(at[2]);
        step.dir = input->dir;
        Fire(EVENT_player_step, &step, sizeof step);
    }
    return FIELD_EVENT_CHECK_CheckStepEvents(input, map);
}
