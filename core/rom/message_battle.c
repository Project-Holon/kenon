/*
 * part: rules
 * A rule's text in the battle's box (message.c). The battle's next message
 * waits until it is read, as in eidos. A question ends with the battle's own
 * yes/no choice, so it waits while the touch screen has a menu.
 */
#include "rules.h"

struct Strbuf;

struct Scu {
    void *window;
    u8 spare04[0x20];
    struct GfFont *font; /* 0x24 */
    u8 spare28[8];
    void *stream; /* 0x30 */
    u8 spare34[0xFC];
    struct {
        u8 spare00[4];
        struct {
            u8 spare00[0x134];
            const u32 *steps; /* how many there are, and how many are done */
        } *client;
        u8 spare08[0x178];
        struct {
            u8 spare00[0xB0];
            void *input; /* 0xB0 */
        } *touch; /* 0x180 */
    } *core; /* 0x130 */
    void *main; /* 0x134 */
    u8 spare138[4];
    u16 heap; /* 0x13C */
    u8 spare13E[3];
    u8 ended; /* 0x141 */
};
CHECK(scu_stream, __builtin_offsetof(struct Scu, stream) == 0x30);
CHECK(scu_core, __builtin_offsetof(struct Scu, core) == 0x130);
CHECK(scu_heap, __builtin_offsetof(struct Scu, heap) == 0x13C);
CHECK(scu_ended, __builtin_offsetof(struct Scu, ended) == 0x141);

extern void BTLV_SCU_StartMessage(struct Scu *scu, struct Strbuf *text, u16 wait, void *callback);
extern void BTLV_SCU_PrintMessageInstant(struct Scu *scu, struct Strbuf *text);
extern int BTLV_SCU_UpdateMessage(struct Scu *scu);
struct Line {
    u16 id;
    u8 spare02[2];
    u32 values[8];
};
extern void BTLV_SCU_InitMessage(struct Line *line, int kind, int id);
extern void BTLV_CORE_StartYesNoMenu(void *core, struct Line *yes, struct Line *no, u32 mode);
extern int BTLV_CORE_PollYesNoMenu(void *core, int *answer);
extern int BTLV_INPUT_GetScreen(void *input);
extern int BTLV_INPUT_IsInputBlocked(void *input);
extern u8 BTL_MAIN_GetCommPos(void *main);
extern struct Strbuf *STRBUF_Create(u32 capacity, u32 heap);
extern void STRBUF_SetStringN(struct Strbuf *text, const u16 *from, u32 count);
extern void STRBUF_Delete(struct Strbuf *text);

#define WAIT 0x50
#define NO_KEY 0xFF /* the text of a question waits for none */
enum { UI = 3, YES_LINE = 8, NO_LINE = 9 };
#define WIDTH 240

/* The battle's message that waits, and ours. `ours` is of the battle `scu` is
 * in: one battle ends with its heap, and with what waits. */
static struct {
    struct Scu *scu;
    struct Strbuf *text, *ours;
    void *callback;
    u16 wait;
    u8 instant, choice;
} held;

/* As the game's own questions: no menu is open, and the player is the one who plays. */
static int CanAsk(struct Scu *scu)
{
    return BTL_MAIN_GetCommPos(scu->main) == 0 && scu->core->touch != 0 && scu->core->touch->input != 0 &&
           BTLV_INPUT_GetScreen(scu->core->touch->input) == 0 && !BTLV_INPUT_IsInputBlocked(scu->core->touch->input);
}

/* The choice after a question: 1 while it is open. */
static int Choice(struct Scu *scu)
{
    struct Line yes, no;
    int answer;

    if (!held.choice) {
        BTLV_SCU_InitMessage(&yes, UI, YES_LINE);
        BTLV_SCU_InitMessage(&no, UI, NO_LINE);
        BTLV_CORE_StartYesNoMenu(scu->core, &yes, &no, 1);
        held.choice = 1;
        return 1;
    }
    if (!BTLV_CORE_PollYesNoMenu(scu->core, &answer)) {
        return 1;
    }
    held.choice = 0;
    MessageAnswer(answer == 0);
    return 0;
}

static int Start(struct Scu *scu)
{
    u16 units[MESSAGE];

    if (!MessageWaits(scu->core->client->steps[1]) || scu->window == 0 || (MessageAsks() && !CanAsk(scu))) {
        return 0;
    }
    MessageTake(scu->font, WIDTH, units);
    held.ours = STRBUF_Create(MESSAGE, scu->heap);
    STRBUF_SetStringN(held.ours, units, MESSAGE);
    BTLV_SCU_StartMessage(scu, held.ours, MessageAsked() ? NO_KEY : WAIT, 0);
    return 1;
}

/* Keeps the battle's message when a text of ours comes first. */
static int Hold(struct Scu *scu, struct Strbuf *text, u16 wait, void *callback, int instant)
{
    if (held.scu != scu && !Start(scu)) {
        return 0;
    }
    held.scu = scu;
    held.text = text;
    held.wait = wait;
    held.callback = callback;
    held.instant = instant;
    return 1;
}

/* A new battle has nothing that waits. */
void MessageBattleStarts(void)
{
    held.scu = 0;
    held.choice = 0;
}

/* wraps: ov093 BTLV_SCU_StartMessage */
void around_BTLV_SCU_StartMessage(struct Scu *scu, struct Strbuf *text, u16 wait, void *callback)
{
    if (!Hold(scu, text, wait, callback, 0)) {
        BTLV_SCU_StartMessage(scu, text, wait, callback);
    }
}

/* wraps: ov093 BTLV_SCU_PrintMessageInstant */
void around_BTLV_SCU_PrintMessageInstant(struct Scu *scu, struct Strbuf *text)
{
    if (!Hold(scu, text, 0, 0, 1)) {
        BTLV_SCU_PrintMessageInstant(scu, text);
    }
}

/* wraps: ov093 BTLV_SCU_UpdateMessage */
int around_BTLV_SCU_UpdateMessage(struct Scu *scu)
{
    int done = BTLV_SCU_UpdateMessage(scu);

    if (held.scu != scu) {
        return done;
    }
    scu->ended = 0; /* ours is not the battle's message */
    if (!done || (MessageAsked() && Choice(scu))) {
        return 0;
    }
    STRBUF_Delete(held.ours);
    if (Start(scu)) {
        return 0;
    }
    held.scu = 0;
    if (held.instant) {
        BTLV_SCU_PrintMessageInstant(scu, held.text);
    } else {
        BTLV_SCU_StartMessage(scu, held.text, held.wait, held.callback);
    }
    return 0;
}
